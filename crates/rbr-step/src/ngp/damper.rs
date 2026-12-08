//! NGP's damper and spring wrappers with its heat steps.

use rbr_physics::mem::Mem;
use rbr_physics::spring_damper::layout as damper_layout;
use rbr_physics::spring_damper::suspension::{self, Environment};
use rbr_physics::spring_damper::{StepInput, StepOutput};
use crate::spring_damper::on_strut_in;
use crate::{Ctx, Decline, Host, Regs, Return};

use super::address::at;
use super::tuning::damper_step;
use super::{data_f32, f, SETTINGS};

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
