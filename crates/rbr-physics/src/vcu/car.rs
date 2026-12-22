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
    on_direct: F,
    run: impl FnOnce(&mut VcuView, &mut VcuCallees<'_, F>, &Tuning) -> T,
) -> T {
    let tuning = typed.defs.ngp().vcu;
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
pub fn step(typed: &Typed, mem: &mut Mem, scratch: u32, dt: f32, mut on_direct: impl FnMut()) {
    on_direct();
    with_unit(typed, mem, scratch, on_direct, |vcu, calls, tuning| {
        layout::step(vcu, calls, dt, true, *tuning);
    });
}

/// `CScratchSim::ReadPacket` (0x537f20) on the held unit at `scratch`: the packet's copy, then its flag dispatch.
pub fn read_packet(typed: &Typed, mem: &mut Mem, scratch: u32, packet: Packet, mut on_direct: impl FnMut()) {
    on_direct();
    with_unit(typed, mem, scratch, on_direct, |vcu, calls, tuning| {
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

