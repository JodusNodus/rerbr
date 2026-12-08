//! Bindings of the tyre ports (`rbr_physics::tyre`, exe 0x528980 and 0x531ba0-0x535d60). The ABIs are the
//! original's: the `CScratch` methods are thiscall, `TyreClamp`, `FloorS32`
//! and `TyreFrictionCurve` stdcall, `Locate` cdecl. Their callees are vector and CRT helpers the ports compute
//! (they write only the caller's stack), so no binding calls the host. eax is given where the original returns
//! a value; elsewhere it is a scratch value no caller reads, given as 0.
//!
//! Each binding decodes the registers, reads the blocks its pointers name, runs its entry's sequence
//! (`rbr_physics::tyre::layout::entries`) on the tyre ([`on_tyre`]) and writes the entry's outputs through the
//! pointers after the tyre's state, so a pointer into the tyre's own words keeps its write. An entry that declines
//! with `Outside` leaves the tyre as it was, so the original runs.

use rbr_physics::car_body::layout::slot as car_slot;
use rbr_physics::mem::Mem;
use rbr_physics::physics_core::layout::signal_emit;
use rbr_physics::tyre::end_slips as outputs;
use rbr_physics::tyre::heat_transfer::{self as heat, Airflow, TyreShape, TyreThermal};
use rbr_physics::tyre::layout::{
    self, entries, material_word, TyreView, DEF_CARCASS_RADIUS, DEF_CARCASS_THICKNESS, DEF_DEBUG_ID,
    DEF_SIDEWALL_HEIGHT, DEF_TREAD_DEPTH, DEF_TREAD_WIDTH,
};
use rbr_physics::tyre::step_scale::{self as step_wrapper, SurfaceHeatPercent};
use rbr_physics::tyre::tyres::{Tyre, TyreId};
use rbr_physics::wheel::layout::slot as wheel_slot;

use crate::ngp::{at, data_f32, SETTINGS};
use crate::{Binding, Ctx, Decline, Host, Regs, Return, SignalCallees};

const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("tyre", addr, name, run)
}

pub static BINDINGS: [Binding; 10] = [
    bind(0x532470, "CScratch::SetStateField", set_state_field),
    bind(0x533490, "CScratch::SetState48", set_state48),
    bind(0x534e70, "CScratch::BlendTable", blend_table),
    bind(0x534f80, "CMultiSignal1<CSigTyreNoise>::Emit", signal_emit::<0x534f80>),
    bind(0x535890, "CScratch::EmitNoise", emit_noise),
    bind(0x5358c0, "CScratch::RelaxCount", relax_count),
    bind(0x52db10, "NTweak::CBase::GetName", name_object),
    bind(0x5326b0, "TyreTail_Get10", tyre_tail10),
    bind(0x5326c0, "TyreTail_Get14", tyre_tail14),
    bind(0x534760, "CScratch::CopyDefFrom", copy_def_from),
];

fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}

/// A frame port's `Outside` declines, so the original runs on memory as it was.
fn frame<T>(r: Result<T, layout::Outside>) -> Result<T, Decline> {
    r.map_err(|_| Decline::Unsupported("index outside the frame"))
}

/// Runs `run` on the tyre whose scratch is at `scratch` and its store, the typed storage's (`Host::typed`).
pub(crate) fn on_tyre<T>(ctx: &mut Ctx, scratch: u32, run: impl FnOnce(&mut TyreView, TyreId) -> T) -> T {
    on_tyre_in(ctx.host, &mut ctx.mem, scratch, run)
}

/// [`on_tyre`] on `host` and `mem`.
fn on_tyre_in<T>(host: &dyn Host, mem: &mut Mem, scratch: u32, run: impl FnOnce(&mut TyreView, TyreId) -> T) -> T {
    let typed = host.typed();
    let mut tyres = typed.car.tyres.borrow_mut();
    let id = tyres.id_of(scratch).unwrap_or_else(|| panic!("the tyre at {scratch:#x} is not the car's"));
    run(&mut tyres.view(mem).with_defs(Some(&typed.defs)), id)
}

/// `read` of the tyre whose scratch is at `scratch` as a step leaves it at this point. For the readers outside the tyre's bindings (NGP's step wrapper and thermal words,
/// the ground probe, the runner's tyre term).
pub(crate) fn read_tyre<T>(host: &dyn Host, scratch: u32, read: impl FnOnce(&Tyre) -> T) -> T {
    let typed = host.typed();
    let tyres = typed.car.tyres.borrow();
    let id = tyres.id_of(scratch).unwrap_or_else(|| panic!("the tyre at {scratch:#x} is not the car's"));
    read(tyres.tyres.get(id))
}

/// Whether the step holds the tyre whose scratch is at `scratch`.
pub(crate) fn holds_tyre(host: &dyn Host, scratch: u32) -> bool {
    host.typed().car.tyres.borrow().id_of(scratch).is_some()
}

/// Runs `run` (a call whose callees read the tyre's words at their addresses) with the tyre whose scratch is at
/// `scratch` on the image: a held tyre is lowered before it and lifted after it, through memory without poison (the
/// words are the tyre's).
fn on_image<T>(ctx: &mut Ctx, scratch: u32, run: impl FnOnce(&mut Ctx) -> T) -> T {
    let Some(id) = ctx.host.typed().car.tyres.borrow().id_of(scratch) else {
        return run(ctx);
    };
    let mut image = unpoisoned(&ctx.mem);
    ctx.host.typed().car.tyres.borrow().lower_tyre(id, &mut image);
    let out = run(ctx);
    ctx.host.typed().car.tyres.borrow_mut().lift_tyre(id, &unpoisoned(&ctx.mem));
    out
}

/// `mem` sharing its storage, without the poison of a check build.
fn unpoisoned(mem: &Mem) -> Mem {
    #[cfg(feature = "poison")]
    return mem.unpoisoned();
    #[cfg(not(feature = "poison"))]
    mem.clone()
}

/// The stiffnesses `ComputeOutputs` passes through from its record `src`: `None` when the record is the scratch's own
/// words (`this+0x20`), which the tyre's state holds.
pub(crate) fn limit_stiffnesses(ctx: &Ctx, scratch: u32, src: u32) -> Option<[f32; 2]> {
    (src != scratch + 0x20).then(|| layout::load_limit_stiffnesses(&ctx.mem, src))
}

/// thiscall `(flag)`.
fn set_state_field(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    on_tyre(ctx, r.ecx, |v, t| entries::set_active(v, t, r.stack[0]));
    Ok(Return::void(0, 4))
}

/// thiscall `(v)`.
fn set_state48(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    on_tyre(ctx, r.ecx, |v, t| entries::set_penetration_depth(v, t, f(r.stack[0])));
    Ok(Return::void(0, 4))
}

/// thiscall `(i, j, a, b, o1, o2)`, eax 1.
fn blend_table(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [i, j, a, b, o1, o2, ..] = r.stack;
    let out = frame(on_tyre(ctx, r.ecx, |v, t| entries::surface_friction(v, t, [i, j], [f(a), f(b)])))?;
    layout::store_surface_friction(&mut ctx.mem, o1, o2, out);
    Ok(Return::void(1, 0x18))
}

/// thiscall `(dt)`: RelaxStep, then the counter at state+0x1c.
fn relax_count(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let ngp = thermal(ctx, r.ecx);
    on_tyre(ctx, r.ecx, |v, t| entries::relax_and_count(v, t, f(r.stack[0]), &ngp));
    Ok(Return::void(0, 4))
}

/// thiscall `()`: the name object (eax).
fn name_object(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::load_name_object(&ctx.mem, r.ecx), 0))
}

/// thiscall `()`: the setup pointer at +0x10 (eax).
fn tyre_tail10(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::load_def_pointer(&ctx.mem, r.ecx), 0))
}

/// thiscall `()`: the state pointer at +0x14 (eax).
fn tyre_tail14(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::load_state_pointer(&ctx.mem, r.ecx), 0))
}

/// `Step` on the tyre whose scratch is at `scratch`, with its sixteen stack words `stack`, on `host` and `mem`: the
/// arguments are loaded once, `Step` runs on the tyre, and its outputs are stored after the tyre.
pub(crate) fn step_in(host: &dyn Host, mem: &mut Mem, scratch: u32, stack: &[u32]) -> Result<(), Decline> {
    let ngp = thermal_in(host, mem, scratch);
    // A tyre model also reads the wheel's surface classes (read only).
    let surface = if host.models().is_some_and(|m| m.tyre_is_set()) {
        rbr_physics::wheel::layout::surface_classes(mem, scratch)
    } else {
        ([rbr_physics::tyre::model::UNKNOWN_CLASS; 2], 0.0)
    };
    let (args, ptrs) = layout::load_step(mem, stack);
    let out = match host.models() {
        Some(m) => m.with_tyre(scratch, surface, |model| {
            frame(on_tyre_in(host, mem, scratch, |v, t| entries::step(v, t, &args, &ngp, model)))
        })?,
        None => frame(on_tyre_in(host, mem, scratch, |v, t| entries::step(v, t, &args, &ngp, None)))?,
    };
    layout::store_step(mem, &ptrs, &out);
    Ok(())
}

/// thiscall `(src)`: the setup copied into the def, the state's copies, and `DamperUpdateB` (in the port).
fn copy_def_from(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let copies = layout::copy_setup_into_def(&mut ctx.mem, r.ecx, r.stack[0]);
    on_tyre(ctx, r.ecx, |v, t| entries::adopt_setup(v, t, copies));
    Ok(Return::void(0, 4))
}

/// thiscall `(sig)`: `CMultiSignal1<CSigTyreNoise>::Emit` and the other instances of the template (the tire-particle one),
/// the physics core's emit with the connections through the host; `EMIT` is the instance. A count out of range
/// declines (the original traps).
pub(crate) fn signal_emit<const EMIT: u32>(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    crate::decline_emit_trap(&ctx.mem, r.ecx)?;
    signal_emit::emit(&mut ctx.mem, &mut SignalCallees(ctx.host, crate::emit_name(EMIT)), r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// thiscall: `CScratch::EmitNoise`, the tyre-noise signal emitted with the scratch's signal block, which the emit's
/// connections read at its address (so a held tyre is on the image around it, [`on_image`]). Declines like
/// `signal_emit` when the emit would trap. Under NGP the emit is NGP's wrapper (`ngp::original_for`), which the host
/// runs; eax is what it leaves.
fn emit_noise(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    crate::decline_emit_trap(&ctx.mem, layout::noise_signal(&ctx.mem))?;
    on_image(ctx, r.ecx, |ctx| {
        let target = crate::ngp::Call::TyreNoise.address();
        if target != 0x534F80 {
            // NGP's emit wrapper (0x100ee970): the host runs it, as `layout::emit_noise` runs the emit.
            let signal = layout::noise_signal(&ctx.mem);
            let called = ctx.host.call(target, signal, &[r.ecx + 0x420]);
            ctx.mem.set_u32(r.ecx + 0x424, 0);
            return Ok(Return::void(called.eax, 0));
        }
        layout::emit_noise(&mut ctx.mem, &mut SignalCallees(ctx.host, crate::emit_name(0x534f80)), r.ecx);
        Ok(Return::void(0, 0))
    })
}

// NGP's thermal words and wrapper steps (from `ngp/damper.rs`, `ngp/tuning.rs` and `ngp/steps.rs`): the heat
// bindings that call `rbr_physics::tyre::heat_transfer`, the tyre's thermal words, and the step wrapper
// around the ported `Step`.

/// The tread segment's area (`0x1004d340`) of the scratch in `esi`, and the word it leaves in eax (`*(scratch+0x10)`).
fn tread_segment_area(ctx: &Ctx, r: &Regs) -> (f32, u32) {
    let def = ctx.mem.u32(r.esi + 0x10);
    (tyre_shape(&ctx.mem, def).tread_segment_area(), def)
}

/// `0x1004d2f0` (cdecl: a, b, c, d): [`heat::heat_flow_to_air`].
pub(crate) fn damper_step1(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, c, d, ..] = r.stack;
    let air = data_f32(ctx, 0x1017_1adc);
    let st0 = heat::heat_flow_to_air(f(a), f(b), f(c), f(d), air);
    Ok(Return::float_with_eax(r.eax, f64::from(st0), 0))
}

/// `0x1004d3c0` (cdecl: a, b, c; the scratch in esi): `DamperStep1` with the tread segment's area as d.
pub(crate) fn damper_step1_scratch(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, c, ..] = r.stack;
    let (area, eax) = tread_segment_area(ctx, r);
    let air = data_f32(ctx, 0x1017_1adc);
    let st0 = heat::heat_flow_to_air(f(a), f(b), f(c), area, air);
    Ok(Return::float_with_eax(eax, f64::from(st0), 0))
}

/// `0x1004d380` (cdecl: a, b, unused c; the scratch in esi): [`heat::conduction`] through the tread segment.
pub(crate) fn damper_step2(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, ..] = r.stack;
    let (area, eax) = tread_segment_area(ctx, r);
    Ok(Return::float_with_eax(eax, heat::conduction(f(a), f(b), area), 0))
}

/// `0x1004d410` (cdecl `(a, b, c, _)`, the scratch in esi): `DamperStep1` with NGP's convection term. Its eax (the
/// CRT `pow`'s leftovers) isn't modelled.
pub(crate) fn convection(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, c, ..] = r.stack;
    let n = thermal(ctx, r.esi);
    let st0 = heat::sidewall_convection(f(a), f(b), f(c), &n.shape, &n.airflow, n.air_temperature);
    Ok(Return::float_with_eax(0, f64::from(st0), 0))
}

/// The tyre's heat-exchanging dimensions from its definition `def` (`*(scratch+0x10)`).
pub(crate) fn tyre_shape(m: &Mem, def: u32) -> TyreShape {
    TyreShape {
        carcass_radius: m.f32(def + DEF_CARCASS_RADIUS),
        tread_depth: m.f32(def + DEF_TREAD_DEPTH),
        carcass_thickness: m.f32(def + DEF_CARCASS_THICKNESS),
        tread_width: m.f32(def + DEF_TREAD_WIDTH),
        sidewall_height: m.f32(def + DEF_SIDEWALL_HEIGHT),
    }
}

/// What the tyre thermal steps of `scratch` read.
pub(crate) fn thermal(ctx: &Ctx, scratch: u32) -> TyreThermal {
    thermal_in(ctx.host, &ctx.mem, scratch)
}

/// [`thermal`] on `host` and `m` (the wheel's direct call of `RelaxCount`).
pub(crate) fn thermal_in(host: &dyn Host, m: &Mem, scratch: u32) -> TyreThermal {
    let data_f32 = |addr| m.f32(at(addr).expect("hooked only with NGP"));
    let (def, wheel) = (m.u32(scratch + 0x10), m.u32(scratch + 0x410));
    let (in_contact, material) =
        crate::tyre::read_tyre(host, scratch, |t| (t.scratch.in_contact, material_word(&t.scratch, 0x0A)));
    TyreThermal {
        air_temperature: data_f32(0x1017_1adc),
        relax_rate: data_f32(0x1017_1478),
        shape: tyre_shape(m, def),
        airflow: Airflow {
            // NGP reads the definition's `DebugId` word as the tyre's kind.
            kind: m.u32(def + DEF_DEBUG_ID),
            spin: crate::wheel::read_wheel(host, m, wheel, wheel_slot::end_spin_rate),
            car_speed: crate::car_body::read_car(host, m, m.u32(wheel + 0x7f4), car_slot::forward_speed),
            // The boost is the material block's word 10 (`+0x1c8`) while in contact (`+0x480`).
            boost: (in_contact != 0).then(|| f32::from_bits(material)),
            factors: [data_f32(0x1017_1470), data_f32(0x1017_1474)],
        },
    }
}

/// `0x1005b660` (thiscall on the scratch, 16 words, `ret 0x40`): NGP's wrapper of `CScratch::Step`
/// (`rbr_physics::tyre::step_scale`) around the ported `Step`: [`tyre_step`].
pub(crate) fn step_wrapper(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    tyre_step(ctx.host, &mut ctx.mem, r.ecx, &r.stack[..16])?;
    Ok(Return::void(0, 0x40))
}

/// [`step_wrapper`]'s body on `host` and `mem` for the tyre whose scratch is at `scratch`, with the wrapper's sixteen
/// stack words `stack`. Also the wheel step's direct call. On a decline the memory is as it was.
pub(crate) fn tyre_step(host: &dyn Host, mem: &mut Mem, scratch: u32, stack: &[u32]) -> Result<(), Decline> {
    let m = &*mem;
    let settings = m.u32(m.u32(at(SETTINGS).expect("hooked only with NGP")));
    if settings == 0 {
        return Err(Decline::Unsupported("NGP's settings object is not made yet"));
    }
    let def = m.u32(scratch + 0x10);
    let saved: [u32; 0x20] = m.u32s(def + 0x204);
    let p = stack[4];
    let k = step_wrapper::speed_factor(crate::tyre::read_tyre(host, scratch, |t| t.scratch.speed));
    let percent = SurfaceHeatPercent {
        class_2: m.u32(settings + 0xe98),
        class_1: m.u32(settings + 0xea8),
        class_3: m.u32(settings + 0xeb8),
    };
    let scale = step_wrapper::surface_scale(m.u32(p + 0x148), m.u32(def + 0xc), percent);
    let words = [0x48, 0x58, 0x78].map(|o| m.u32(p + o));
    for o in [0x48, 0x58, 0x78] {
        mem.set_f32(p + o, k * mem.f32(p + o));
    }
    if let Some(s) = scale {
        for o in (0x204..0x244).step_by(4) {
            mem.set_f32(def + o, mem.f32(def + o) * s);
        }
    }
    let ret = crate::tyre::step_in(host, mem, scratch, stack);
    for (o, w) in (0x204..0x284).step_by(4).zip(saved) {
        mem.set_u32(def + o, w);
    }
    if ret.is_err() {
        // `Step` declined before writing: undo the speed factor too, so the original runs on the entry state.
        for (o, w) in [0x48, 0x58, 0x78].into_iter().zip(words) {
            mem.set_u32(p + o, w);
        }
    }
    ret
}

/// `0x1005b4a0` (thiscall, `CScratch::ComputeOutputs`'s 17 stack words): the 1.02 function through NGP's call of the
/// original, then its edits of the lateral and longitudinal end slips.
pub(crate) fn compute_outputs(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let s = &r.stack;
    let stiffnesses = crate::tyre::limit_stiffnesses(ctx, r.ecx, s[6]);
    let (shares, scales) = ([f(s[1]), f(s[2])], [f(s[4]), f(s[5])]);
    let input =
        crate::tyre::on_tyre(ctx, r.ecx, |v, t| entries::friction_limits_input(v, t, stiffnesses, shares, scales))
            .map_err(|_| Decline::Unsupported("index outside the frame"))?;
    let out = outputs::friction_limits(&input);
    layout::store_friction_limits(&mut ctx.mem, std::array::from_fn(|i| s[7 + i]), &out);
    Ok(Return::void(0, 0x44))
}
