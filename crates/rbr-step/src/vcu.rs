//! Bindings of the VCU ports (`rbr_physics::vcu`, exe 0x536880-0x5380a0). The ABIs are the original's
//! (thiscall `this` in ecx, the bytes `ret` pops). Each binding decodes the
//! registers and runs its entry's sequence (`rbr_physics::vcu::layout`). The accessors and setters on the drive, the
//! engine, the car and the lights, and the slip query, run on the typed state the step holds (`VcuCallees`).

use std::cell::Ref;

use rbr_physics::car_body::layout::{self as car_layout, slot as car_slot};
use rbr_physics::engine_driveline::layout::{self as driveline, DriveView, EngineView};
use rbr_physics::engine_driveline::{drive, store::DriveStore};
use rbr_physics::mem::Mem;
use rbr_physics::store::typed::Typed;
use rbr_physics::vcu::layout::{self, Unit, VcuCalls, VcuView};
use rbr_physics::vcu::store::VcuStore;

use crate::ngp::data_f32;
use crate::{Binding, Ctx, Decline, Host, Regs, Return};

pub const TABLE_BLEND: u32 = 0x536950;
pub const M6840: u32 = 0x506840;
pub(crate) const SET_DIRTY: u32 = 0x52f450; // NTweak::CBase::SetDirty (the gear block's +0x564)
pub const LOOKUP_PAIR_TABLE: u32 = 0x536880;
pub const LOCK_MAX: u32 = 0x5376e0;
pub const DIFF_LOCKS: u32 = 0x537b70;
pub const REV_LIMIT_CUT: u32 = 0x536ee0;
pub const CHECK_SLIP: u32 = 0x537110;
pub const GEARBOX_UPDATE: u32 = 0x537160;
pub const LAUNCH_CLUTCH: u32 = 0x5375b0;
pub const STEP: u32 = 0x537f50;
pub const STEP_BASIC: u32 = 0x5380a0;
pub const FLAG_DISPATCH: u32 = 0x537a80;
pub const READ_PACKET: u32 = 0x537f20;

pub const QUERY_SLIP: u32 = 0x536fe0; // E50_QuerySlip (fastcall on the scratch)

const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("vcu", addr, name, run)
}

pub static BINDINGS: [Binding; 16] = [
    bind(TABLE_BLEND, "E49Proxy::VcuTableBlend", table_blend),
    bind(M6840, "CDrive::M6840", set_commanded_gear),
    bind(LOOKUP_PAIR_TABLE, "NPhysics::LookupPairTable", lookup_pair_table),
    bind(LOCK_MAX, "CScratchSim::LockMax", lock_max),
    bind(DIFF_LOCKS, "CScratchSim::DiffLocks", diff_locks),
    bind(REV_LIMIT_CUT, "CScratchSim::RevLimitCut", rev_limit_cut),
    bind(CHECK_SLIP, "CScratchSim::CheckSlip", check_slip),
    bind(GEARBOX_UPDATE, "CScratchSim::GearboxUpdate", gearbox_update),
    bind(LAUNCH_CLUTCH, "CScratchSim::LaunchClutch", launch_clutch),
    bind(STEP, "CScratchSim::Step", step_full),
    bind(STEP_BASIC, "CScratchSim::StepBasic", step_basic),
    bind(0x536f70, "CScratchSim::NopA", nop_a),
    bind(FLAG_DISPATCH, "CScratchSim::FlagDispatch", flag_dispatch),
    bind(READ_PACKET, "CScratchSim::ReadPacket", read_packet),
    bind(QUERY_SLIP, "CVehicleControlUnit::E50_QuerySlip", query_slip),
    bind(0x537c90, "CScratchSim::CopyDef", copy_def),
];

/// `CScratchSim::NopA(dt)` (0x536f70, thiscall, `ret 4`): does nothing; eax is the caller's.
fn nop_a(_ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(r.eax, 4))
}

/// The VCU's callees on the typed state the step holds: the held drive's, engine's and car's run here, on their
/// typed state with the values as arguments, each counted as a run ([`Host::ran_direct`]). They read nothing of the
/// stack but their arguments, and no later code reads the words a host call would leave on the stack
/// (`notes/physics.md` "Store seam", direct calls). The light setters run on the image (their words are no typed
/// state's), the slip query on the held unit with its getters here ([`HELD`]).
pub(crate) struct VcuCallees<'a> {
    host: &'a dyn Host,
    scratch: u32,
    held: (Ref<'a, Typed>, Mem),
}

/// The step holds the car's state for the VCU's callees: its drive, engine and unit.
const HELD: &str = "the VCU runs on the held car";

impl VcuCallees<'_> {
    /// `run` on the held drive at `drive`.
    fn drive<T>(&mut self, drive: u32, run: impl FnOnce(&mut DriveView) -> T) -> T {
        let (typed, mem) = &mut self.held;
        assert!(typed.car.drive.is(drive), "{HELD}");
        self.host.ran_direct();
        run(&mut typed.car.drive.view(mem).with_defs(Some(&typed.defs)))
    }

    /// `run` on the held engine at `engine`.
    fn engine<T>(&mut self, engine: u32, run: impl FnOnce(&mut EngineView) -> T) -> T {
        let (typed, mem) = &mut self.held;
        assert!(typed.car.engine.is(engine), "{HELD}");
        self.host.ran_direct();
        run(&mut typed.car.engine.view(mem).with_defs(Some(&typed.defs)))
    }

    /// `run` on the image (the step holds this unit, so `lights` is its car's): the light setters' words (the light
    /// block, its value headers and change words) are no typed state's, written where the binding writes them.
    fn lights<T>(&mut self, run: impl FnOnce(&mut Mem) -> T) -> T {
        let (typed, mem) = &mut self.held;
        assert!(typed.car.vcu.is(self.scratch), "{HELD}");
        self.host.ran_direct();
        run(mem)
    }
}

impl VcuCalls for VcuCallees<'_> {
    fn engine_speed(&mut self, drive: u32) -> f32 {
        self.drive(drive, |d| drive::engine_speed(&d.state()))
    }

    fn lock_speed(&mut self, drive: u32) -> f32 {
        self.drive(drive, |d| drive::drive_speed_key(&d.state()))
    }

    fn car_speed(&mut self, car: u32) -> f32 {
        let speed = self.held.0.car.own.read(car, car_slot::forward_speed).expect(HELD);
        self.host.ran_direct();
        speed
    }

    fn set_diff_lock(&mut self, drive: u32, channel: u32, value: f32) -> u32 {
        self.drive(drive, |d| driveline::set_diff_lock(d, channel, value))
    }

    fn set_clutch_slip(&mut self, drive: u32, value: f32) -> u32 {
        self.drive(drive, |d| crate::engine_driveline::clutch_slip(d, value));
        0
    }

    fn set_cut_flags(&mut self, engine: u32, flags: [u32; 4]) -> u32 {
        self.engine(engine, |e| driveline::set_cut_flags(e, engine, flags))
    }

    fn set_engine_pedal(&mut self, engine: u32, value: f32) {
        self.engine(engine, |e| crate::engine_driveline::engine_pedal(e, engine, value.to_bits()));
    }

    fn set_brake_light(&mut self, lights: u32, on: bool) {
        self.lights(|mem| car_layout::set_brake_light(mem, lights, on as u32));
    }

    fn set_neutral_light(&mut self, lights: u32, on: bool) {
        self.lights(|mem| car_layout::set_neutral_light(mem, lights, on as u32));
    }

    /// The VCU's own query on the held unit (a second view of its `Cell`, the outer FlagDispatch's still open), its
    /// getters through `self`, as the binding runs it.
    fn query_slip(&mut self) -> bool {
        let (typed, mem) = &self.held;
        assert!(typed.car.vcu.is(self.scratch), "{HELD}");
        let (typed, mut mem) = (Ref::clone(typed), mem.clone());
        self.host.ran_direct();
        let view = typed.car.vcu.view(&mut mem, Some(&typed.car.drive)).with_defs(Some(&typed.defs));
        layout::query_slip(&view, self)
    }
}

/// The callees of the VCU binding entered with `r`: on the typed state the host holds ([`HELD`]).
fn calls<'a>(ctx: &Ctx<'a>, r: &Regs) -> VcuCallees<'a> {
    let host = ctx.host;
    VcuCallees { host, scratch: r.ecx, held: (host.typed(), ctx.mem.clone()) }
}

fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}

/// `CScratchSim::Step` (0x537f50) on `scratch` as a direct call from another binding (e.g. `CCar::StepEngine`):
/// the same port and `VcuCallees` its binding runs, counted as its run did. Both share this implementation.
pub(crate) fn step_direct(host: &dyn Host, mem: &mut Mem, scratch: u32, dt: f32) {
    use crate::ngp::at;
    // `vcu_tuning`'s six NGP words, read from `mem` (the image), as `data_f32` reads them.
    let d = |a: u32| mem.f32(at(a).expect("hooked only with NGP"));
    let tuning = layout::Tuning {
        cooldown: d(0x1017_2db0),
        launch_rpm: d(0x1017_2db4),
        clutch_from: d(0x1017_1ae4),
        clutch_to: d(0x1017_2338),
        clutch_slope: d(0x1017_67c4),
        cut_margin: d(0x1017_1ab4),
    };
    let held_mem = mem.clone();
    let mut calls = VcuCallees { host, scratch, held: (host.typed(), held_mem) };
    let typed = host.typed();
    assert!(typed.car.vcu.is(scratch), "the VCU at {scratch:#x} is not the car's");
    // The view borrows `mem` (the image) for the words no typed state holds, with the held definitions.
    // Borrow ends before `ran_direct`, as the runner counts.
    {
        let mut view = typed.car.vcu.view(mem, Some(&typed.car.drive)).with_defs(Some(&typed.defs));
        layout::step(&mut view, &mut calls, dt, true, tuning);
    }
    host.ran_direct();
}

/// Runs `run` on the unit whose scratch is `scratch` (the original's `ecx`), in the typed storage the host holds
/// ([`crate::Host::typed`]).
pub(crate) fn on_vcu<T>(ctx: &mut Ctx, scratch: u32, run: impl FnOnce(&mut VcuView) -> T) -> T {
    let typed = ctx.host.typed();
    assert!(typed.car.vcu.is(scratch), "the VCU at {scratch:#x} is not the car's");
    run(&mut typed.car.vcu.view(&mut ctx.mem, Some(&typed.car.drive)).with_defs(Some(&typed.defs)))
}

/// The car at `car`'s VCU state as a step leaves it at this point. For the readers outside the VCU's bindings (NGP's engine and drive wrappers).
pub(crate) fn unit_of(host: &dyn Host, car: u32) -> Unit {
    let scratch = rbr_physics::car_body::layout::scratch_at(car);
    let typed = host.typed();
    assert!(typed.car.vcu.is(scratch), "the VCU at {scratch:#x} is not the car's");
    typed.car.vcu.unit.get()
}

/// stdcall `(table, x, lo, hi, n)`, st0. The VCU always passes 11 knots; the port's index math is checked for
/// counts from 2.
fn table_blend(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [table, x, lo, hi, n, ..] = r.stack;
    if !(2..=64).contains(&n) {
        return Err(Decline::Unsupported("knot count outside 2..=64"));
    }
    Ok(Return::float(layout::table_blend(&ctx.mem, table, f(x), f(lo), f(hi), n), 0x14))
}

/// stdcall `(table, x, n)`, st0.
fn lookup_pair_table(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [table, x, n, ..] = r.stack;
    if !(1..=64).contains(&n) {
        return Err(Decline::Unsupported("record count outside 1..=64"));
    }
    Ok(Return::float(layout::lookup_pair_table(&ctx.mem, table, f(x), n), 0xc))
}

/// thiscall `(t1, t2, t3, f)`, st0: the largest of the throttle, brake and speed maps.
fn lock_max(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [t1, t2, t3, x, ..] = r.stack;
    let pedals = on_vcu(ctx, r.ecx, |vcu| vcu.scratch().pedals);
    Ok(Return::float(layout::lock_max(&ctx.mem, pedals, [t1, t2, t3], f(x)) as f64, 0x10))
}

/// thiscall `()`: the three diff locks, sent to the drive's `Set4570`.
fn diff_locks(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = calls(ctx, r);
    let eax = on_vcu(ctx, r.ecx, |vcu| layout::diff_locks(vcu, &mut calls));
    Ok(Return::void(eax, 0))
}

/// fastcall `()`, `ret 0`: `E50_QuerySlip` (0x536fe0), the slip query before a downshift.
fn query_slip(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = calls(ctx, r);
    let on = on_vcu(ctx, r.ecx, |vcu| layout::query_slip(vcu, &mut calls));
    Ok(Return::void(on as u32, 0))
}

/// thiscall `()`: the rev-limit cut flags, sent to the engine's `SetState4`.
fn rev_limit_cut(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let margin = vcu_tuning(ctx).cut_margin;
    let mut calls = calls(ctx, r);
    let eax = on_vcu(ctx, r.ecx, |vcu| layout::rev_limit_cut(vcu, &mut calls, margin));
    Ok(Return::void(eax, 0))
}

/// thiscall `(x)`, eax: the slip gate.
fn check_slip(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let on = on_vcu(ctx, r.ecx, |vcu| layout::check_slip(vcu, f(r.stack[0])));
    Ok(Return::void(on as u32, 4))
}

/// thiscall `(dt)`: the gear logic. eax is 0 only on the flag-off return; Step, the one caller, reloads it at once, so
/// the other exits' residue is not modelled.
fn gearbox_update(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let tuning = vcu_tuning(ctx);
    let mut calls = calls(ctx, r);
    on_vcu(ctx, r.ecx, |vcu| layout::gearbox_update(vcu, &mut calls, f(r.stack[0]), tuning));
    Ok(Return::void(0, 4))
}

/// thiscall `(dt)`: the launch clutch, sent to the drive's `Set4820` (nothing with the launch mode off).
fn launch_clutch(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let tuning = vcu_tuning(ctx);
    let mut calls = calls(ctx, r);
    let eax = on_vcu(ctx, r.ecx, |vcu| layout::launch_clutch(vcu, &mut calls, f(r.stack[0]), tuning));
    Ok(Return::void(eax, 4))
}

/// thiscall `(packet)`, `ret 4`: the packet's flags as gear requests. eax is whether anything was requested.
fn flag_dispatch(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let packet = layout::packet(&ctx.mem, r.stack[0]);
    apply_packet(ctx, r, packet)
}

/// `CScratchSim::ReadPacket` (0x537f20) on `scratch` as a direct call: the packet copy and its flag dispatch
/// (`layout::read_packet`, then `layout::apply_packet` with `VcuCallees`), counted as the binding's run did.
/// Returns whether anything was requested (the binding's eax). Both share this implementation.
pub(crate) fn read_packet_direct(
    host: &dyn Host,
    mem: &mut Mem,
    scratch: u32,
    packet: layout::Packet,
) -> u32 {
    use crate::ngp::at;
    let d = |a: u32| mem.f32(at(a).expect("hooked only with NGP"));
    let tuning = layout::Tuning {
        cooldown: d(0x1017_2db0),
        launch_rpm: d(0x1017_2db4),
        clutch_from: d(0x1017_1ae4),
        clutch_to: d(0x1017_2338),
        clutch_slope: d(0x1017_67c4),
        cut_margin: d(0x1017_1ab4),
    };
    let held_mem = mem.clone();
    let mut calls = VcuCallees { host, scratch, held: (host.typed(), held_mem) };
    let typed = host.typed();
    assert!(typed.car.vcu.is(scratch), "the VCU at {scratch:#x} is not the car's");
    let on = {
        let mut view = typed.car.vcu.view(mem, Some(&typed.car.drive)).with_defs(Some(&typed.defs));
        layout::read_packet(&mut view, packet);
        layout::apply_packet(&mut view, &mut calls, packet, &tuning)
    };
    host.ran_direct();
    u32::from(on)
}

/// thiscall `(packet)`, `ret 4`: copies the packet into the scratch, then tail-jumps to FlagDispatch with the stack
/// as it entered (the asm stores the packet pointer back into its own argument slot, the same word).
fn read_packet(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let packet = layout::packet(&ctx.mem, r.stack[0]);
    let on = read_packet_direct(ctx.host, &mut ctx.mem, r.ecx, packet);
    Ok(Return::void(on, 4))
}

/// FlagDispatch on `packet`. Its slip query runs on the held unit with the getters here ([`HELD`]).
fn apply_packet(ctx: &mut Ctx, r: &Regs, packet: rbr_physics::vcu::layout::Packet) -> Result<Return, Decline> {
    let tuning = vcu_tuning(ctx);
    let mut calls = calls(ctx, r);
    let on = on_vcu(ctx, r.ecx, |vcu| layout::apply_packet(vcu, &mut calls, packet, &tuning));
    Ok(Return::void(on as u32, 4))
}

/// thiscall `(value)`, `ret 4`: `CDrive::M6840` (0x506840), the drive's own. Its `SetDirty` on the gear request,
/// entered two words below its entry, never runs: the step holds the drive, so it is skipped (its word is the typed
/// state's) and the port sets the flag ([`HELD`]).
fn set_commanded_gear(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let (drive, value) = (r.ecx, r.stack[0]);
    assert!(crate::engine_driveline::is_held(ctx.host, drive), "{HELD}");
    crate::engine_driveline::on_drive(ctx, drive, |d| layout::set_commanded_gear(d, drive, value));
    Ok(Return::void(0, 4))
}

fn step_full(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    step_direct(ctx.host, &mut ctx.mem, r.ecx, f(r.stack[0]));
    Ok(Return::void(layout::state_of(&ctx.mem, r.ecx), 4))
}

fn step_basic(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    run_step(ctx, r, false)
}

/// thiscall `(dt)`: Step (`gear`, with the gear logic) or StepBasic; eax is the state pointer.
fn run_step(ctx: &mut Ctx, r: &Regs, gear: bool) -> Result<Return, Decline> {
    let tuning = vcu_tuning(ctx);
    let mut calls = calls(ctx, r);
    on_vcu(ctx, r.ecx, |vcu| layout::step(vcu, &mut calls, f(r.stack[0]), gear, tuning));
    Ok(Return::void(layout::state_of(&ctx.mem, r.ecx), 4))
}

/// thiscall `(setup)`, `ret 4`: `CScratchSim::CopyDef` (0x537c90), the VCU setup into the scratch's definition, then
/// the setup's flags into the scratch (`rbr_physics::vcu::layout::copy_def`).
fn copy_def(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let flags = layout::copy_def(&mut ctx.mem, r.ecx, r.stack[0]);
    on_vcu(ctx, r.ecx, |vcu| layout::copy_flags(vcu, flags));
    Ok(Return::void(0, 4))
}

// NGP's per-car tuning words: the VCU's shift and launch words.

/// The VCU's shift cooldown, launch rpm and launch clutch band: NGP's per-car `10172db0`, `10172db4`, `10171ae4`,
/// `10172338` and `101767c4`.
pub(crate) fn vcu_tuning(ctx: &Ctx) -> rbr_physics::vcu::layout::Tuning {
    let d = |a| data_f32(ctx, a);
    rbr_physics::vcu::layout::Tuning {
        cooldown: d(0x1017_2db0),
        launch_rpm: d(0x1017_2db4),
        clutch_from: d(0x1017_1ae4),
        clutch_to: d(0x1017_2338),
        clutch_slope: d(0x1017_67c4),
        cut_margin: d(0x1017_1ab4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Script;

    fn regs(ecx: u32, stack: &[u32]) -> Regs {
        let mut r = Regs { ecx, ..Regs::default() };
        r.stack[..stack.len()].copy_from_slice(stack);
        r
    }

    /// Eleven knots at `at`, 0x10 apart, value at +0x0c: knot k is k * 0.25.
    fn knots(mem: &mut Mem, at: u32) {
        for k in 0..11 {
            mem.map(at + 0x10 * k, &[0; 0x10]);
            mem.set_f32(at + 0x10 * k + 0x0c, k as f32 * 0.25);
        }
    }

    #[test]
    fn table_blend_runs_on_game_memory() {
        let host = Script::default();
        let mut ctx = Ctx { mem: Mem::new(), host: &host };
        knots(&mut ctx.mem, 0x1000);
        let r = regs(0, &[0x1000, 0.25f32.to_bits(), 0, 1f32.to_bits(), 11]);
        assert_eq!(table_blend(&mut ctx, &r), Ok(Return::float(0.625, 0x14)));
        let r = regs(0, &[0x1000, 0, 0, 1f32.to_bits(), 0]);
        assert!(table_blend(&mut ctx, &r).is_err());
    }
}
