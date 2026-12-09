//! The car's solid motion for NGP's UDP telemetry: the solids' words where a store holds them, else the image's.

use super::SolidWords;

use super::{ACCEL_ANGULAR_EST, ACCEL_LINEAR_EST, ANGULAR_VELOCITY, LINEAR_VELOCITY, ORIENTATION, POSITION};

/// The car's solid motion in the image's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarMotion {
    pub position: [f32; 3],
    pub orientation: [f32; 4],
    pub linear_velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub linear_acceleration: [f32; 3],
    pub angular_acceleration: [f32; 3],
}

/// The motion of the car at `car`.
pub fn car_motion<S: SolidWords>(store: &S, car: u32) -> CarMotion {
    let f = |at: u32| f32::from_bits(store.word(at));
    CarMotion {
        position: [f(car + POSITION), f(car + POSITION + 4), f(car + POSITION + 8)],
        orientation: [
            f(car + ORIENTATION),
            f(car + ORIENTATION + 4),
            f(car + ORIENTATION + 8),
            f(car + ORIENTATION + 12),
        ],
        linear_velocity: [
            f(car + LINEAR_VELOCITY),
            f(car + LINEAR_VELOCITY + 4),
            f(car + LINEAR_VELOCITY + 8),
        ],
        angular_velocity: [
            f(car + ANGULAR_VELOCITY),
            f(car + ANGULAR_VELOCITY + 4),
            f(car + ANGULAR_VELOCITY + 8),
        ],
        linear_acceleration: [
            f(car + ACCEL_LINEAR_EST),
            f(car + ACCEL_LINEAR_EST + 4),
            f(car + ACCEL_LINEAR_EST + 8),
        ],
        angular_acceleration: [
            f(car + ACCEL_ANGULAR_EST),
            f(car + ACCEL_ANGULAR_EST + 4),
            f(car + ACCEL_ANGULAR_EST + 8),
        ],
    }
}
