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

use crate::{Binding, Ctx, Decline, Host, Regs, Return};

pub const TABLE_BLEND: u32 = 0x536950;
pub(crate) const SET_DIRTY: u32 = 0x52f450; // NTweak::CBase::SetDirty (the gear block's +0x564)
pub const LOOKUP_PAIR_TABLE: u32 = 0x536880;
pub const LOCK_MAX: u32 = 0x5376e0;
pub const CHECK_SLIP: u32 = 0x537110;

const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("vcu", addr, name, run)
}

pub static BINDINGS: [Binding; 1] = [bind(0x537c90, "CScratchSim::CopyDef", copy_def)];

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

/// Runs `run` on the unit at `scratch` (in the typed storage the host holds, [`crate::Host::typed`]) with its
/// callees and NGP's tuning.
fn with_unit<T>(
    host: &dyn Host,
    mem: &mut Mem,
    scratch: u32,
    run: impl FnOnce(&mut VcuView, &mut VcuCallees, &layout::Tuning) -> T,
) -> T {
    let tuning = tuning_in(mem);
    let tuning = if host.models().is_some_and(|m| m.engine_is_set()) { at_model_idle(tuning) } else { tuning };
    let mut calls = VcuCallees { host, scratch, held: (host.typed(), mem.clone()) };
    let typed = host.typed();
    assert!(typed.car.vcu.is(scratch), "the VCU at {scratch:#x} is not the car's");
    run(&mut typed.car.vcu.view(mem, Some(&typed.car.drive)).with_defs(Some(&typed.defs)), &mut calls, &tuning)
}

/// `CScratchSim::Step` (0x537f50) on the unit at `scratch`: the car step's call, counted as a run.
pub(crate) fn step(host: &dyn Host, mem: &mut Mem, scratch: u32, dt: f32) {
    host.ran_direct();
    with_unit(host, mem, scratch, |vcu, calls, tuning| layout::step(vcu, calls, dt, true, *tuning));
}

/// `CScratchSim::ReadPacket` (0x537f20) on the unit at `scratch`: the packet's copy, then its flag dispatch. The
/// seed's call, counted as a run.
pub(crate) fn read_packet(host: &dyn Host, mem: &mut Mem, scratch: u32, packet: layout::Packet) {
    host.ran_direct();
    with_unit(host, mem, scratch, |vcu, calls, tuning| {
        layout::read_packet(vcu, packet);
        layout::apply_packet(vcu, calls, packet, tuning);
    });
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

/// thiscall `(setup)`, `ret 4`: `CScratchSim::CopyDef` (0x537c90), the VCU setup into the scratch's definition, then
/// the setup's flags into the scratch (`rbr_physics::vcu::layout::copy_def`).
fn copy_def(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let flags = layout::copy_def(&mut ctx.mem, r.ecx, r.stack[0]);
    on_vcu(ctx, r.ecx, |vcu| layout::copy_flags(vcu, flags));
    Ok(Return::void(0, 4))
}

// NGP's per-car tuning words: the VCU's shift and launch words.

/// Where NGP's launch clutch band starts: 0.85 of the car's `IdleRPM_NGP` (`ngp::layout::car_init`), at NGP's own idle.
const NGP_BAND_FROM: f32 = 0.85;

/// With an engine model set (ours, experimental): the launch clutch band moved up to start at `IdleRPM_NGP`, where
/// the model idles (NGP's own idle model sits near 0.85 of it), its width kept, so the clutch help opens at the
/// model's idle as it does at NGP's (`notes/engine-model.md`, "clutch help's band").
fn at_model_idle(t: layout::Tuning) -> layout::Tuning {
    let clutch_from = t.clutch_from / NGP_BAND_FROM;
    layout::Tuning { clutch_from, clutch_to: clutch_from + (t.clutch_to - t.clutch_from), ..t }
}

/// The VCU's shift cooldown, launch rpm and launch clutch band: NGP's per-car `10172db0`, `10172db4`, `10171ae4`,
/// `10172338` and `101767c4`.
fn tuning_in(mem: &Mem) -> layout::Tuning {
    let d = |a| mem.f32(crate::ngp::at(a).expect("hooked only with NGP"));
    layout::Tuning {
        cooldown: d(0x1017_2db0),
        launch_rpm: d(0x1017_2db4),
        clutch_from: d(0x1017_1ae4),
        clutch_to: d(0x1017_2338),
        clutch_slope: d(0x1017_67c4),
        cut_margin: d(0x1017_1ab4),
    }
}

#[cfg(test)]
mod band_tests {
    use super::*;

    /// The Golf's band (`IdleRPM_NGP` 1000): NGP's 89.0-99.5 rad/s moves to start at 104.7, the same 10.5 wide.
    #[test]
    fn the_band_starts_at_the_model_idle() {
        let idle = 1000.0 * std::f32::consts::PI / 30.0;
        let ngp = layout::Tuning {
            cooldown: 0.05,
            launch_rpm: 5000.0,
            clutch_from: idle * 0.85,
            clutch_to: idle * 0.95,
            clutch_slope: -1.0 / (idle * 0.1),
            cut_margin: 300.0,
        };
        let ours = at_model_idle(ngp);
        assert!((ours.clutch_from - idle).abs() < 1e-4, "{}", ours.clutch_from);
        assert!((ours.clutch_to - ours.clutch_from - (ngp.clutch_to - ngp.clutch_from)).abs() < 1e-4);
        assert_eq!(ours.clutch_slope, ngp.clutch_slope);
        assert_eq!((ours.cooldown, ours.launch_rpm, ours.cut_margin), (0.05, 5000.0, 300.0));
    }
}
