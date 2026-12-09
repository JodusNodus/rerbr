use rbr_physics::car_body::layout::drive_line_position_at;
use rbr_physics::car_body::layout::slot as car_slot;
use rbr_physics::rigid_body::layout::{LINEAR_VELOCITY, POSITION};

use crate::runner::{Runner, CAR_PTR};

/// The car's state after a step, independent of its backend storage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarState {
    pub driveline_parameter: f32,
    pub velocity: [f32; 3],
    pub position: [f32; 3],
    pub notify_a_speed: f32,
}

/// The car's state as the step left it, without lowering the typed state held
/// across steps: the drive line parameter, position and velocity are the car's
/// solid's words, `+0x15f8` the car's own (`forward_speed`); each is the
/// image's where nothing holds it. Same value semantics as the standalone's
/// previous `car_state` (unheld image, no lowering).
pub fn car_state(runner: &Runner) -> CarState {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let image = |addr: u32| mem.f32(addr);
    // Addresses via layout helpers / constants, not new offsets.
    let driveline_at = drive_line_position_at(car);
    let position_at = |lane: u32| car + POSITION + 4 * lane;
    let velocity_at = |lane: u32| car + LINEAR_VELOCITY + 4 * lane;
    let notify_at = car + car_slot::forward_speed.at;
    runner
        .with_held(|t| CarState {
            driveline_parameter: t.solids.read(driveline_at).map_or_else(|| image(driveline_at), f32::from_bits),
            velocity: std::array::from_fn(|lane| {
                let at = velocity_at(lane as u32);
                t.solids.read(at).map_or_else(|| image(at), f32::from_bits)
            }),
            position: std::array::from_fn(|lane| {
                let at = position_at(lane as u32);
                t.solids.read(at).map_or_else(|| image(at), f32::from_bits)
            }),
            notify_a_speed: t.car.own.read(car, car_slot::forward_speed).unwrap_or_else(|| image(notify_at)),
        })
        .unwrap_or_else(|| CarState {
            driveline_parameter: image(driveline_at),
            velocity: std::array::from_fn(|lane| image(velocity_at(lane as u32))),
            position: std::array::from_fn(|lane| image(position_at(lane as u32))),
            notify_a_speed: image(notify_at),
        })
}

/// `CDriveLine::Sample` (0x50b180) on the physics' drive line at `distance`: its xyz.
pub fn drive_line_point(runner: &Runner, distance: f32) -> [f32; 3] {
    use rbr_physics::stage::layout::StageView;
    let mem = runner.unheld_image();
    let line = mem.u32(rbr_physics::car_body::layout::DRIVE_LINE);
    let p = runner
        .with_held(|t| {
            let view = StageView::new(Some(&*t.stage), mem);
            rbr_physics::engine_driveline::layout::sample(&view, line, distance)
        })
        .unwrap_or_else(|| rbr_physics::engine_driveline::layout::sample(mem, line, distance));
    [p.x, p.y, p.z]
}

/// The car's speed after the step (m/s), via `CarStore`.
pub fn car_speed(runner: &Runner) -> f32 {
    use rbr_physics::car_body::layout::CarView;
    use rbr_physics::car_body::store::CarStore;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    runner
        .with_held(|t| {
            CarView::new(&mut mem, Some(&t.car.own), Some(&t.car.wheels))
                .with_defs(Some(&t.defs))
                .with_core(Some(&t.core))
                .with_solids(Some(&t.solids))
                .speed(car)
        })
        .unwrap_or_else(|| mem.speed(car))
}

/// The wheels' rim speeds `|ωR|` (m/s, FL FR RL RR), as the FMOD block reads
/// them after the step. The held wheels' where held, else the image's.
pub fn wheel_speeds(runner: &Runner) -> [f32; 4] {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    crate::wheel::wheel_speeds(runner, mem, car)
}

/// The poll's image inputs: whether the car is missing, the VCU's enable
/// word and the drive's gear in use, each already resolved with the held
/// typed state where it holds them (same `with_held` semantics as the
/// standalone's previous `poll`: unheld image, no lowering).
pub struct PollState {
    pub car_missing: bool,
    pub vcu_enabled: u32,
    pub gear_in_use: u32,
}

/// The VCU and drive words for the input poll. Uses the unheld image, as
/// before, with no new offsets (all addresses via layout helpers).
pub fn poll_state(runner: &Runner) -> PollState {
    use rbr_physics::car_body::layout::{drive_at, scratch_at};
    use rbr_physics::engine_driveline::layout::{DriveObjects, DriveState};
    use rbr_physics::vcu::layout::ScratchObj;
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    if car == 0 {
        return PollState { car_missing: true, vcu_enabled: 0, gear_in_use: 0 };
    }
    let scratch = scratch_at(car);
    let vcu_enabled = runner
        .with_held(|t| t.car.vcu.is(scratch).then(|| t.car.vcu.unit.get().scratch.vcu_enabled))
        .flatten()
        .unwrap_or_else(|| ScratchObj::vcu_enabled.load(mem, scratch));
    let state = DriveObjects::at(mem, drive_at(car)).state;
    let gear_in_use = runner
        .with_held(|t| (t.car.drive.image.state == state).then_some(t.car.drive.typed.borrow().state.gear))
        .flatten()
        .unwrap_or_else(|| DriveState::load(mem, state).gear as u32);
    PollState { car_missing: false, vcu_enabled, gear_in_use }
}
