//! The damage handler's functors, impacts and ops (`rbr_physics::car_body::damage`, `layout::dmg_*`).

use rbr_physics::car_body::damage;
use rbr_physics::car_body::layout;
use rbr_physics::mem::Mem;

use super::car_calls::scratch;
use crate::{Ctx, Decline, Host, Regs, Return};

/// thiscall `(a1..a8)`, `ret 0x20`: `CCarDamageHandler::ImpactScale` (slot 2) calls slot 1 with the length scaled by 0.08.
pub(super) fn damage_impact_scale(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = ImpactHost { host: ctx.host, sp: r.esp - 0x24 };
    let eax = layout::impact_scale(&mut calls, &ctx.mem, r.ecx, r.stack[..8].try_into().unwrap());
    Ok(Return::void(eax, 0x20))
}

/// thiscall `(a, b, c, tag)` (or `(a, b, tag)`), `ret 0x10`: a damage functor (`layout::dmg_*`) on the handler (`ecx`).
fn damage_functor(ctx: &mut Ctx, r: &Regs, run: fn(&mut Mem, u32, [u32; 4]) -> u32) -> Result<Return, Decline> {
    let eax = run(&mut ctx.mem, r.ecx, r.stack[..4].try_into().unwrap());
    Ok(Return::void(eax, 0x10))
}

pub(super) fn gearbox_wear(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::damage_radiator)
}

pub(super) fn grow_cooling_wear(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::grow_cooling_wear)
}

pub(super) fn grow_zone(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::bend_top_mount)
}

pub(super) fn clear_triple(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::fail_driveshaft)
}

pub(super) fn clear_head_gasket(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::crack_windshield)
}

pub(super) fn clear_windshield(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::chip_windshield)
}

pub(super) fn dmg_9a0(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::fail_brake_circuit)
}

pub(super) fn dmg_7b0(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::fail_differential)
}

pub(super) fn dmg_aa0(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::break_hinged_body)
}

pub(super) fn dmg_b20(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::break_hinged_lock)
}

pub(super) fn drain_word(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::drain_oil_pressure)
}

pub(super) fn dmg_930(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::fail_water_pump)
}

pub(super) fn dmg_820(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::fail_starter)
}

pub(super) fn cap_word(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::cap_clutch)
}

pub(super) fn dmg_bb0(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::break_lamps_kind_2)
}

pub(super) fn dmg_cc30(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::break_lamps_kind_1)
}

pub(super) fn fail_suspension_arm(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::break_lamps_kind_4)
}

pub(super) fn fail_steering_rod(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::break_lamps_kind_3)
}

pub(super) fn fail_hub(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::break_lamps_kind_5)
}

pub(super) fn fail_brake_disc(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::break_lamps_kind_6)
}

pub(super) fn fail_water_pump(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::fail_hydraulics)
}

pub(super) fn grow_intercooler_wear(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::leak_oil_cooler)
}

pub(super) fn dmg_d020(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::wear_gearbox)
}

pub(super) fn set_body_state(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::set_body_state)
}

pub(super) fn zero2f0(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::second_zero)
}

pub(super) fn dmg_d300(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    damage_functor(ctx, r, layout::always_zero)
}

/// The handler's slot 1 at the impact's stack: the callee's return slot is the thunk's arguments' end (`sp`).
struct ImpactHost<'a> {
    host: &'a dyn Host,
    sp: u32,
}

impl layout::ImpactCalls for ImpactHost<'_> {
    fn call(&mut self, target: u32, this: u32, args: [u32; 8]) -> u32 {
        self.host.call_at(self.sp, target, this, &args).eax
    }
}

/// The impact path's calls (`layout::DamageHitCalls`), each at the original's stack. Pure functors and the vector
/// copy run directly on the image (shared pages) with no host call and no stack words, counted as their runs did;
/// emits and the speech functor go through the host. Both the binding and direct callers share this.
struct DamageHit<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

/// A pure damage functor: `this` and the four words `args`, returning the impact's running value.
type DamageFunctor = fn(&mut Mem, u32, [u32; 4]) -> u32;

/// A pure damage functor (`layout::dmg_*`, no host call) for `function`, or `None` for the speech functor and
/// anything else, which goes through the host.
fn direct_functor(function: u32) -> Option<DamageFunctor> {
    use rbr_physics::car_body::layout;
    Some(match function {
        0x4ec660 => layout::damage_radiator,
        0x4ec720 => layout::grow_cooling_wear,
        0x4eca00 => layout::bend_top_mount,
        0x4ecf20 => layout::fail_driveshaft,
        0x4ecfa0 => layout::crack_windshield,
        0x4ecfe0 => layout::chip_windshield,
        0x4ec9a0 => layout::fail_brake_circuit,
        0x4ec7b0 => layout::fail_differential,
        0x4ecaa0 => layout::break_hinged_body,
        0x4ecb20 => layout::break_hinged_lock,
        0x4ec890 => layout::drain_oil_pressure,
        0x4ec930 => layout::fail_water_pump,
        0x4ec820 => layout::fail_starter,
        0x4eceb0 => layout::cap_clutch,
        0x4ecbb0 => layout::break_lamps_kind_2,
        0x4ecc30 => layout::break_lamps_kind_1,
        0x4eccb0 => layout::break_lamps_kind_4,
        0x4ecd30 => layout::break_lamps_kind_3,
        0x4ecdb0 => layout::break_lamps_kind_5,
        0x4ece30 => layout::break_lamps_kind_6,
        0x4ed020 => layout::wear_gearbox,
        0x4ed0f0 => layout::fail_hydraulics,
        0x4ed160 => layout::leak_oil_cooler,
        0x4ed200 => layout::set_body_state,
        0x4ed2f0 => layout::second_zero,
        0x4ed300 => layout::always_zero,
        _ => return None,
    })
}

impl layout::DamageHitCalls for DamageHit<'_> {
    fn functor(&mut self, sp: u32, function: u32, this: u32, args: [u32; 4]) -> u32 {
        if let Some(run) = direct_functor(function) {
            // Pure functor on the image, counted as its run did; no stack word is written and none is read after it.
            self.host.ran_direct();
            return run(&mut self.mem, this, args);
        }
        self.host.call_at(sp, function, this, &args).eax
    }

    fn copy_vec4(&mut self, _sp: u32, dst: u32, src: u32) {
        // `E01Vec4::CopyFrom` direct on held solids else the image, counted as its run did; no stack words.
        crate::collision::copy_vec4(self.host, &mut self.mem, dst, src);
    }

    fn emit(&mut self, sp: u32, emit: u32, emitter: u32, signal: u32) {
        self.host.call_at(sp, emit, emitter, &[signal]);
    }
}

/// thiscall `(a1, a2, a3, dmg, a5, src_a, src_b, _)`, `ret 0x20`: `E36DamageOps::Slot1`, the impact on a zone.
pub(super) fn damage_slot1(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let args = r.stack[..8].try_into().unwrap();
    let tuning = damage_tuning(ctx);
    let eax = layout::apply_impact(
        &mut DamageHit { host: ctx.host, mem: ctx.mem.clone() },
        &mut ctx.mem,
        r.ecx,
        r.esp,
        args,
        tuning,
    );
    Ok(Return::void(eax, 0x20))
}

/// thiscall `(a, b, c, tag)`, `ret 0x10`: `RingStore`, the speech functor.
pub(super) fn ring_store(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let args = r.stack[..4].try_into().unwrap();
    let eax =
        layout::ring_store(&mut DamageHit { host: ctx.host, mem: ctx.mem.clone() }, &mut ctx.mem, r.ecx, r.esp, args);
    Ok(Return::void(eax, 0x10))
}

/// The calls `E36DamageOps::InitTables` and `Slot4` make to the original signal and vector helpers.
struct DamageOps<'a>(&'a dyn Host);

impl layout::DamageOpsCalls for DamageOps<'_> {
    fn call(&mut self, _mem: &mut Mem, callee: u32, this: u32, args: &[u32]) {
        self.0.call(callee, this, args);
    }
}

/// thiscall `(index, scale, value, tag)`, `ret 0x10`: append an entry to the selected table.
pub(super) fn add_damage_functor(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [index, scale, value, tag, ..] = r.stack;
    let added = damage::add_functor(&mut ctx.mem, r.ecx, index as i32, scale, value, tag);
    Ok(Return::void(u32::from(added), 0x10))
}

/// thiscall `()`: rebuild the fixed E36 functor tables.
pub(super) fn damage_ops_init_tables(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = DamageOps(ctx.host);
    layout::init_damage_ops_tables(&mut calls, &mut ctx.mem, r.ecx);
    Ok(Return::void(0, 0))
}

/// thiscall `()`: `CCar::UpdateMrr`'s damage slot 4.
pub(super) fn damage_level_fractions(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = DamageOps(ctx.host);
    layout::damage_level_fractions(&mut calls, &mut ctx.mem, r.ecx, scratch(r));
    Ok(Return::void(0, 0))
}

/// Per-car damage thresholds. The boot's runtime holds the gate (NGP patches it into the immediate at 0x4f13a7). The
/// impact threshold is NGP's data word 0x1017130c.
pub(crate) fn damage_tuning(ctx: &Ctx) -> rbr_physics::car_body::damage::DamageTuning {
    rbr_physics::car_body::damage::DamageTuning {
        engine_gate_limit: ctx.mem.ngp_runtime().expect("an NGP image has the boot's runtime").damage_gate_limit(),
        emit_impact: crate::ngp::data_f32(ctx, 0x1017_130c),
    }
}
