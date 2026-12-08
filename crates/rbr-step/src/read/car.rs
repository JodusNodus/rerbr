use rbr_physics::car_body::layout::slot as car_slot;
use rbr_physics::car_body::layout::drive_line_position_at;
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

/// `CDriveLine::Sample` (0x50b180) on the physics' drive line at `distance`:
/// its xyz. Lowers once, as before.
pub fn drive_line_point(runner: &Runner, distance: f32) -> [f32; 3] {
    let mem = runner.image();
    let line = rbr_physics::car_body::layout::DRIVE_LINE;
    let p = rbr_physics::engine_driveline::layout::sample(mem, mem.u32(line), distance);
    [p.x, p.y, p.z]
}

/// The car's speed after the step (m/s), via `CarStore`. Lowers once.
pub fn car_speed(runner: &Runner) -> f32 {
    use rbr_physics::car_body::store::CarStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    mem.speed(car)
}

/// The wheels' rim speeds `|ωR|` (m/s, FL FR RL RR), as the FMOD block reads
/// them after the step. The held wheels' where held, else the image's.
pub fn wheel_speeds(runner: &Runner) -> [f32; 4] {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    crate::wheel::wheel_speeds(runner, mem, car)
}
