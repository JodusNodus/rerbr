use crate::car_body::layout::drive_line_position_at;
use crate::car_body::store::CarStore;
use crate::rigid_body::layout::car_motion;

use super::state;
pub use rbr_recording::input::PollState;

use crate::step::runner::Runner;

/// The car's state after a step, independent of its backend storage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarState {
    pub driveline_parameter: f32,
    pub velocity: [f32; 3],
    pub position: [f32; 3],
    pub notify_a_speed: f32,
}

/// The car's state as the step left it: the drive line parameter, position and velocity of its solid, and its
/// forward speed.
pub fn car_state(runner: &Runner) -> CarState {
    state(runner, |s| {
        let driveline_parameter = s.solid_f32(drive_line_position_at(s.car));
        s.car(|view, car| {
            let motion = car_motion(view, car);
            CarState {
                driveline_parameter,
                velocity: motion.linear_velocity,
                position: motion.position,
                notify_a_speed: view.forward_speed(car),
            }
        })
    })
}

/// The car model's origin in the car's frame, `-vecCenterOfGravity` (the body definition's), where
/// `CCar::Xform8130` (0x4e8130) of zero puts the drawn car.
pub fn model_root(runner: &Runner) -> [f32; 3] {
    let centre = state(runner, |s| s.car(|view, car| view.body_base(view.body(car)))).expect("the body's definition");
    [-centre.x, -centre.y, -centre.z]
}

/// `CDriveLine::Sample` (0x50b180) on the physics' drive line at `distance`: its xyz.
pub fn drive_line_point(runner: &Runner, distance: f32) -> [f32; 3] {
    use crate::stage::layout::StageView;
    if let (false, Some(world)) = (runner.has_typed(), runner.world()) {
        let p = crate::engine_driveline::layout::sample(runner.unheld_image(), world.drive_line, distance);
        return [p.x, p.y, p.z];
    }
    state(runner, |s| {
        let line = s.held.map(|t| t.drive_line).expect("the held Typed holds the lifted drive line");
        let view = StageView::new(s.held.map(|t| &*t.stage), &s.consts).with_drive_line(line).typed_only();
        let p = crate::engine_driveline::layout::sample(&view, line, distance);
        [p.x, p.y, p.z]
    })
}

/// The car's speed after the step (m/s).
pub fn car_speed(runner: &Runner) -> f32 {
    state(runner, |s| s.car(|view, car| view.speed(car)))
}

/// The car's mass after the step (kg): the reciprocal of its solid definition's inverse mass (`def +0x16c`);
/// 0 with no inverse mass.
pub fn car_mass(runner: &Runner) -> f32 {
    state(runner, |s| {
        s.car(|view, car| {
            let inverse = view.inverse_mass(car);
            if inverse == 0.0 {
                0.0
            } else {
                1.0 / inverse
            }
        })
    })
}

/// The car's angular velocity after the step (rad/s, the solid's words at `+0x190`, world-frame components as
/// the pose step turns the orientation by them).
pub fn car_angular_velocity(runner: &Runner) -> [f32; 3] {
    state(runner, |s| {
        s.car(|view, car| {
            let w = view.angular_velocity(car);
            [w.x, w.y, w.z]
        })
    })
}

/// The wheels' rim speeds `|ωR|` (m/s, FL FR RL RR), as the FMOD block reads them after the step: each wheel's
/// speed scale times its spin rate (the held wheels' while held, else the image's), 0 for a wheel not built.
pub fn wheel_speeds(runner: &Runner) -> [f32; 4] {
    use crate::wheel::layout::{slot as wheel_slot, WheelStore};
    state(runner, |s| {
        let wheels = s.wheels();
        let view = s.wheel_view();
        wheels.map(|wheel| {
            if wheel == 0 {
                0.0
            } else {
                view.get(wheel, wheel_slot::speed_scale) * view.get(wheel, wheel_slot::spin_rate)
            }
        })
    })
}

/// The VCU and drive words for the input poll.
pub fn poll_state(runner: &Runner) -> PollState {
    use crate::car_body::layout::scratch_at;
    use crate::vcu::layout::ScratchObj;
    state(runner, |s| {
        if s.car == 0 {
            return PollState { car_missing: true, vcu_enabled: 0, gear_in_use: 0 };
        }
        let scratch = scratch_at(s.car);
        let vcu_enabled = match s.held.filter(|t| t.car.vcu.is(scratch)) {
            Some(t) => t.car.vcu.unit.get().scratch.vcu_enabled,
            None => ScratchObj::vcu_enabled.load(&s.consts, scratch),
        };
        PollState { car_missing: false, vcu_enabled, gear_in_use: s.drive().gear as u32 }
    })
}
