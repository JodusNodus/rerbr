//! The car's VCU on the step's held typed state (`Step`, `ReadPacket`, `CopyDef`, `unit_of` and `VcuCallees`).

use crate::car_body::layout::{self as car_layout, slot as car_slot};
use crate::engine_driveline::drive;
use crate::engine_driveline::layout::car::engine_pedal;
use crate::engine_driveline::layout::{self as driveline, DriveView, EngineView};
use crate::mem::Mem;
use crate::store::typed::Typed;
use crate::vcu::layout::{self, Packet, ScratchObj, Tuning, Unit, VcuCalls, VcuView};

/// The step holds the car's state for the VCU's callees: its drive, engine and unit.
const HELD: &str = "the VCU runs on the held car";

/// Where NGP's launch clutch band starts: 0.85 of the car's `IdleRPM_NGP` (`ngp::layout::car_init`), at NGP's own idle.
const NGP_BAND_FROM: f32 = 0.85;

/// With an engine model set (ours, experimental): the launch clutch band moved up to start at `IdleRPM_NGP`, where
/// the model idles (NGP's own idle model sits near 0.85 of it), its width kept, so the clutch help opens at the
/// model's idle as it does at NGP's (`notes/engine-model.md`, "clutch help's band").
pub fn at_model_idle(t: Tuning) -> Tuning {
    let clutch_from = t.clutch_from / NGP_BAND_FROM;
    Tuning { clutch_from, clutch_to: clutch_from + (t.clutch_to - t.clutch_from), ..t }
}

/// The VCU's callees on the typed state the step holds: the held drive's, engine's and car's run here, on their
/// typed state with the values as arguments, each notifying `on_direct` so the runner counts it as a run. The light
/// setters run on the car's view (their words are the car state's), the slip query on the held unit with its getters here.
struct VcuCallees<'a, F> {
    typed: &'a Typed,
    mem: Mem,
    scratch: u32,
    on_direct: F,
}

impl<F: FnMut()> VcuCallees<'_, F> {
    fn drive<T>(&mut self, drive: u32, run: impl FnOnce(&mut DriveView) -> T) -> T {
        assert!(self.typed.car.drive.is(drive), "{HELD}");
        (self.on_direct)();
        run(&mut self.typed.car.drive.view(&mut self.mem, &self.typed.damage_options).with_defs(Some(&self.typed.defs)))
    }

    fn engine<T>(&mut self, engine: u32, run: impl FnOnce(&mut EngineView) -> T) -> T {
        assert!(self.typed.car.engine.is(engine), "{HELD}");
        (self.on_direct)();
        run(&mut self
            .typed
            .car
            .engine
            .view(&mut self.mem)
            .with_defs(Some(&self.typed.defs))
            .with_damage(Some(&self.typed.damage_options)))
    }

    /// A light setter on the car's light system at `lights`, with its block pointers from the held car.
    fn lights<T>(
        &mut self,
        lights: u32,
        run: impl FnOnce(&mut crate::car_body::layout::CarView, crate::car_body::layout::LightPointers) -> T,
    ) -> T {
        assert!(self.typed.car.vcu.is(self.scratch), "{HELD}");
        let own = &self.typed.car.own;
        assert_eq!(lights, own.at + crate::car_body::layout::LightPointers::SYSTEM, "the held car's light system");
        let pointers = own.lights;
        (self.on_direct)();
        run(&mut self.typed.car_view(&mut self.mem), pointers)
    }
}

impl<F: FnMut()> VcuCalls for VcuCallees<'_, F> {
    fn engine_speed(&mut self, drive: u32) -> f32 {
        self.drive(drive, |d| drive::engine_speed(&d.state()))
    }

    fn lock_speed(&mut self, drive: u32) -> f32 {
        self.drive(drive, |d| drive::drive_speed_key(&d.state()))
    }

    fn car_speed(&mut self, car: u32) -> f32 {
        let speed = self.typed.car.own.read(car, car_slot::forward_speed).expect(HELD);
        (self.on_direct)();
        speed
    }

    fn set_cut_flags(&mut self, engine: u32, flags: [u32; 4]) -> u32 {
        self.engine(engine, |e| driveline::set_cut_flags(e, engine, flags))
    }

    fn set_engine_pedal(&mut self, engine: u32, value: f32) {
        self.engine(engine, |e| engine_pedal(e, engine, value.to_bits()));
    }

    fn set_brake_light(&mut self, lights: u32, on: bool) {
        self.lights(lights, |mem, p| car_layout::set_brake_light(mem, p, on as u32));
    }

    fn set_neutral_light(&mut self, lights: u32, on: bool) {
        self.lights(lights, |mem, p| car_layout::set_neutral_light(mem, p, on as u32));
    }

    /// The VCU's own query on the held unit (a second view of its `Cell`, the outer FlagDispatch's still open), its
    /// getters through `self`, as the binding runs it.
    fn query_slip(&mut self) -> bool {
        assert!(self.typed.car.vcu.is(self.scratch), "{HELD}");
        let mut mem = self.mem.clone();
        (self.on_direct)();
        let view = self
            .typed
            .car
            .vcu
            .view(&mut mem, Some(&self.typed.car.drive))
            .with_defs(Some(&self.typed.defs))
            .with_damage(Some(&self.typed.damage_options));
        layout::query_slip(&view, self)
    }
}

fn with_unit<T, F: FnMut()>(
    typed: &Typed,
    mem: &mut Mem,
    scratch: u32,
    engine_model: bool,
    on_direct: F,
    run: impl FnOnce(&mut VcuView, &mut VcuCallees<'_, F>, &Tuning) -> T,
) -> T {
    let tuning = typed.defs.ngp().vcu;
    let tuning = if engine_model { at_model_idle(tuning) } else { tuning };
    let mut calls = VcuCallees { typed, mem: mem.clone(), scratch, on_direct };
    assert!(typed.car.vcu.is(scratch), "the VCU at {scratch:#x} is not the car's");
    run(
        &mut typed
            .car
            .vcu
            .view(mem, Some(&typed.car.drive))
            .with_defs(Some(&typed.defs))
            .with_damage(Some(&typed.damage_options)),
        &mut calls,
        &tuning,
    )
}

/// `CScratchSim::Step` (0x537f50) on the held unit at `scratch`.
pub fn step(typed: &Typed, mem: &mut Mem, scratch: u32, dt: f32, engine_model: bool, mut on_direct: impl FnMut()) {
    on_direct();
    with_unit(typed, mem, scratch, engine_model, on_direct, |vcu, calls, tuning| {
        layout::step(vcu, calls, dt, true, *tuning);
    });
}

/// `CScratchSim::ReadPacket` (0x537f20) on the held unit at `scratch`: the packet's copy, then its flag dispatch.
pub fn read_packet(
    typed: &Typed,
    mem: &mut Mem,
    scratch: u32,
    packet: Packet,
    engine_model: bool,
    mut on_direct: impl FnMut(),
) {
    on_direct();
    with_unit(typed, mem, scratch, engine_model, on_direct, |vcu, calls, tuning| {
        layout::read_packet(vcu, packet);
        layout::apply_packet(vcu, calls, packet, tuning);
    });
}

/// The car at `car`'s VCU state as a step leaves it at this point.
pub fn unit_of(typed: &Typed, car: u32) -> Unit {
    let scratch = car_layout::scratch_at(car);
    assert!(typed.car.vcu.is(scratch), "the VCU at {scratch:#x} is not the car's");
    typed.car.vcu.unit.get()
}

/// `CScratchSim::CopyDef` (0x537c90) on `scratch` with `setup`: the VCU setup into the scratch's definition, then the
/// setup's flags into the scratch. Runs directly on the image during `CCar::UpdateA720` construction so it does not
/// trigger a premature typed lift of the car.
pub fn copy_def(mem: &mut Mem, scratch: u32, setup: u32) {
    let flags = layout::copy_def(mem, scratch, setup);
    ScratchObj::launch_enabled.store(mem, scratch, flags.launch);
    ScratchObj::slip_gate_rpm.store(mem, scratch, flags.slip_gate_rpm);
    ScratchObj::slip_gate_speed.store(mem, scratch, flags.slip_gate_speed);
    ScratchObj::launch_mode.store(mem, scratch, flags.launch_mode());
    ScratchObj::vcu_enabled.store(mem, scratch, flags.launch);
}

#[cfg(test)]
mod band_tests {
    use super::*;

    /// The Golf's band (`IdleRPM_NGP` 1000): NGP's 89.0-99.5 rad/s moves to start at 104.7, the same 10.5 wide.
    #[test]
    fn the_band_starts_at_the_model_idle() {
        let idle = 1000.0 * std::f32::consts::PI / 30.0;
        let ngp = Tuning {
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
