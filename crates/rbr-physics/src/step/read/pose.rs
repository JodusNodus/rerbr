//! The car's and wheels' poses as the contract reads them (`rerbr_car_contract::{CarPose, WheelPose}`): from the
//! held typed state where it holds the word (the car and wheel solids' pose words), else from the image words the
//! typed state does not hold (the wheel's axle, angle and strut travel, whose values stay in the image,
//! `wheel::layout::typed`). Bit-identical to the recording parse (`rbr_recording::pose` over `frame_bytes`): the
//! same words, and `hub_offset` 0 as a recording carries none (the real offsets are [`hub_offsets`](super::hub_offsets)).

use rerbr_car_contract::{CarPose, WheelPose};

use super::state;
use crate::step::runner::Runner;

/// The car's pose after the step: position, orientation and velocity of its solid.
pub fn car_pose(runner: &Runner) -> CarPose {
    state(runner, |s| {
        let motion = s.car(crate::rigid_body::layout::car_motion);
        CarPose { position: motion.position, orientation: motion.orientation, velocity: motion.linear_velocity }
    })
}

/// The wheels' poses after the step (FL FR RL RR); a wheel not built reads as the zero pose a null wheel's block
/// parses to.
pub fn wheel_poses(runner: &Runner) -> [WheelPose; 4] {
    use crate::rigid_body::layout::{ORIENTATION, POSITION};
    use crate::wheel::layout::{AXLE, STRUT_LENGTH, WHEEL_ANGLE};
    state(runner, |s| {
        let floats = |at: u32, n: usize| -> Vec<f32> { (0..n).map(|k| s.solid_f32(at + 4 * k as u32)).collect() };
        s.wheels().map(|wheel| {
            if wheel == 0 {
                return WheelPose {
                    anchor: [0.0; 3],
                    orientation: [0.0; 4],
                    axle: [0.0; 3],
                    hub_offset: 0.0,
                    roll: 0.0,
                    strut_travel: 0.0,
                };
            }
            let anchor = floats(wheel + POSITION, 3);
            let orientation = floats(wheel + ORIENTATION, 4);
            let axle = [0, 4, 8].map(|k| s.mem.f32(wheel + AXLE + k));
            WheelPose {
                anchor: [anchor[0], anchor[1], anchor[2]],
                orientation: [orientation[0], orientation[1], orientation[2], orientation[3]],
                axle,
                hub_offset: 0.0,
                roll: s.mem.f32(wheel + WHEEL_ANGLE),
                strut_travel: s.mem.f32(wheel + STRUT_LENGTH),
            }
        })
    })
}
