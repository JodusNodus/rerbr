//! The car's and wheels' poses as the contract reads them (`rerbr_car_contract::{CarPose, WheelPose}`): from the
//! held typed state where it holds the word (the car and wheel solids' pose words and the wheel's axle, angle
//! and strut travel), else from the image (`wheel::layout::typed`). Bit-identical to the recording parse
//! (`rbr_recording::pose` over `frame_bytes`): the same words, and `hub_offset` 0 as a recording carries none
//! (the real offsets are [`hub_offsets`](super::hub_offsets)).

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
    use crate::wheel::layout::{slot as wheel_slot, WheelStore};
    state(runner, |s| {
        let floats = |at: u32, n: usize| -> Vec<f32> { (0..n).map(|k| s.solid_f32(at + 4 * k as u32)).collect() };
        // The solids' words first (the wheel store below borrows the state mutably).
        let solids: [(u32, Vec<f32>, Vec<f32>); 4] = s.wheels().map(|wheel| {
            if wheel == 0 {
                (wheel, Vec::new(), Vec::new())
            } else {
                (wheel, floats(wheel + POSITION, 3), floats(wheel + ORIENTATION, 4))
            }
        });
        let view = s.wheel_view();
        solids.map(|(wheel, anchor, orientation)| {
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
            let axle = view.get(wheel, wheel_slot::axle);
            WheelPose {
                anchor: [anchor[0], anchor[1], anchor[2]],
                orientation: [orientation[0], orientation[1], orientation[2], orientation[3]],
                axle: [axle.x, axle.y, axle.z],
                hub_offset: 0.0,
                roll: view.get(wheel, wheel_slot::wheel_angle),
                strut_travel: view.get(wheel, wheel_slot::strut_length),
            }
        })
    })
}
