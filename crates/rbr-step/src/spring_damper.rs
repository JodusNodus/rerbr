//! Bindings of the spring-damper ports (`rbr_physics::spring_damper`, exe 0x52dd70-0x52e8a0). The ABIs are the
//! original's: the leaves are cdecl, the `CSpringDamper` methods thiscall.
//! eax is the residue the original leaves where it is an argument or `this` field; elsewhere it is a scratch value
//! no caller reads, given as 0.

use rbr_physics::spring_damper as sd;
use rbr_physics::spring_damper::layout::{self, StrutView};
use rbr_physics::spring_damper::layout as damper_layout;
use rbr_physics::spring_damper::store::StrutStore;
use rbr_physics::spring_damper::strut::StrutId;
use rbr_physics::spring_damper::suspension::{self, Environment};
use rbr_physics::spring_damper::{StepInput, StepOutput};

use crate::engine_driveline::SIGNALS;
use crate::ngp::{at, data_f32, f, SETTINGS};
use rbr_physics::mem::Mem;

use crate::{Binding, Ctx, Decline, Host, Regs, Return};

const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("spring_damper", addr, name, run)
}

pub static BINDINGS: [Binding; 3] = [
    bind(0x52e010, "CSpringDamper::ResetOutputs", reset_outputs),
    bind(0x52e060, "CSpringDamper::UpdateAndReset", update_and_reset),
    bind(0x52dbd0, "CSpringDamper::CopyStateToDef", copy_state_to_def),
];

/// Runs `run` on the strut whose controller is `controller` (the original's `ecx`): in the typed storage the host
/// holds ([`crate::Host::typed`]).
pub(crate) fn on_strut<T>(ctx: &mut Ctx, controller: u32, run: impl FnOnce(&mut StrutView, StrutId) -> T) -> T {
    on_strut_in(ctx.host, &mut ctx.mem, controller, run)
}

/// [`on_strut`] on `host` and `mem`.
pub(crate) fn on_strut_in<T>(
    host: &dyn Host,
    mem: &mut Mem,
    controller: u32,
    run: impl FnOnce(&mut StrutView, StrutId) -> T,
) -> T {
    let typed = host.typed();
    let mut struts = typed.car.struts.borrow_mut();
    let id = struts.id_of(controller).unwrap_or_else(|| panic!("the strut at {controller:#x} is not the car's"));
    run(&mut struts.view(mem).with_defs(Some(&typed.defs)), id)
}

/// Whether the step holds the strut whose controller is `controller`.
pub(crate) fn holds_strut(host: &dyn Host, controller: u32) -> bool {
    host.typed().car.struts.borrow().id_of(controller).is_some()
}

/// thiscall `()`: emits the payload at `this+0x1c` through the original's signal manager, then resets it. eax is
/// the state pointer. The payload is also handed to the host as a typed damper event for the game.
fn reset_outputs(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    // The signal manager's damper signal.
    let signal = ctx.mem.u32(SIGNALS) + 0xc2b8;
    let target = crate::ngp::Call::DamperSignal.address();
    ctx.host.call(target, signal, &[r.ecx + 0x1c]);
    let emitted = on_strut(ctx, r.ecx, |store, strut| sd::strut::reset_outputs(store, strut));
    ctx.host.emit_damper(r.ecx, emitted);
    Ok(Return::void(ctx.mem.u32(r.ecx + 8), 0))
}

/// thiscall `()`: `UpdateForces`, then `ResetOutputs`' reset without the emit. The wheel's setup update
/// (`E51Wheel::M3D030`) tail-jumps here. eax is the owner wheel's id (the reset signal's).
fn update_and_reset(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let owner_id = on_strut(ctx, r.ecx, |store, strut| {
        sd::strut::update_forces(store, strut);
        sd::strut::reset_outputs(store, strut);
        store.controller(strut).signal.owner_id
    });
    Ok(Return::void(owner_id, 0))
}

/// thiscall `(setup)`, `ret 4`: `CSpringDamper::CopyStateToDef` (0x52dbd0), the setup into the strut's definition
/// (`layout::apply_setup`).
fn copy_state_to_def(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    layout::apply_setup(&mut ctx.mem, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

// NGP's spring and damper wrappers (from `ngp/damper.rs` and `ngp/tuning.rs`): the wrapper of
// `CSpringDamper::Step` around the ported `Step` and `UpdateForces`, the pressure-limited `DamperSolve`,
// and the per-car fade words it tunes itself with.

/// NGP's game object (`*(*10174ba0)`, `0x10011cb0`), whose `+0x69c` bit 1 enables the progressive bump stop with the
/// settings' bit `0x20000`.
const GAME: u32 = 0x1017_4ba0;

/// `0x10059f70` (thiscall on the strut, 1.02's six words, `ret 0x18`): NGP's wrapper of `CSpringDamper::Step`
/// (`rbr_physics::spring_damper::bump_stop`) around the ported `Step` and `UpdateForces`. eax is the strut's `+8`.
pub(crate) fn spring_step(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let strut = r.ecx;
    let [a0, a1, a2, a3, a4, a5, ..] = r.stack;
    let input = StepInput { travel: f(a0), coordinate: f(a1), velocity: f(a2) };
    let forces = spring(ctx.host, &mut ctx.mem, strut, input)?;
    let mem = &mut ctx.mem;
    mem.set_f32(a3, forces.spring_stop_force);
    mem.set_f32(a4, forces.breakpoint_offset);
    mem.set_f32(a5, forces.damping_coefficient);
    Ok(Return::void(mem.u32(strut + 8), 0x18))
}

/// [`spring_step`]'s body on `host` and `mem` but the outputs' writes through its pointers: the three outputs. Also the
/// wheel step's direct call.
pub(crate) fn spring(host: &dyn Host, mem: &mut Mem, strut: u32, input: StepInput) -> Result<StepOutput, Decline> {
    let m = &*mem;
    let settings = m.u32(m.u32(at(SETTINGS).expect("hooked only with NGP")));
    let game = m.u32(m.u32(at(GAME).unwrap()));
    if settings == 0 || game == 0 {
        return Err(Decline::Unsupported("NGP's settings or game object is not made yet"));
    }
    let obj = m.u32(strut + 8);
    let car = m.u32(obj + 0x18);
    let car_def = m.u32(car + 0x34);
    let environment = Environment {
        progressive: m.u32(settings + 0xe38) & 0x20000 != 0 && m.u32(game + 0x69c) & 1 != 0,
        gap_offset: m.f32(car_def + 0x41c),
        rebound_ratio: m.f32(car_def + 0x1fc),
    };
    let ngp = damper_step(m);
    // The owned suspension runs the wrapper's logic on the strut's store.
    let out = on_strut_in(host, mem, strut, |store, id| {
        let mut suspension = suspension::Suspension::load(store, id);
        let out = suspension.step(input, environment, ngp);
        suspension.store_state(store, id);
        out
    });
    // The strut's scratch words and the owner's copies stay in the image.
    mem.set_f32(strut + 0x30, out.diagnostics.bump_ratio);
    mem.set_f32(strut + 0x34, out.diagnostics.bump_stiffness);
    mem.set_f32(strut + 0x38, out.diagnostics.bump_damping);
    mem.set_u32(car + 0xe80, out.diagnostics.effective_damping[0].to_bits());
    mem.set_u32(car + 0xe84, out.diagnostics.effective_damping[1].to_bits());
    mem.set_u32(car + 0xe88, out.diagnostics.break_speeds[0].to_bits());
    mem.set_u32(car + 0xe8c, out.diagnostics.break_speeds[1].to_bits());
    Ok(out.forces)
}

/// `0x10060230` (cdecl: state, input, limit, divisor): 1.02's `DamperSolve` with the air pressure as the limit.
pub(crate) fn damper_solve(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [state, input, _, divisor, ..] = r.stack;
    let pressure = data_f32(ctx, 0x1017_1ad8);
    let st0 = damper_layout::solve(&mut ctx.mem, state, f(input), pressure, f(divisor));
    Ok(Return::float_with_eax(state, f64::from(st0), 0))
}

/// NGP's edits to 1.02's `CSpringDamper::Step` (0x52e090) with its per-car fade words.
pub(crate) fn damper_step(mem: &Mem) -> rbr_physics::spring_damper::NgpStep {
    let word = |addr| mem.f32(at(addr).expect("hooked only with NGP"));
    rbr_physics::spring_damper::NgpStep { fade_threshold: word(0x1017_2ca8), fade_scale: word(0x1017_2cac) }
}
