//! The car's solid motion for NGP's UDP telemetry, in the image's units.

use crate::mem::Mem;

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
pub fn car_motion(mem: &Mem, car: u32) -> CarMotion {
    CarMotion {
        position: [mem.f32(car + POSITION), mem.f32(car + POSITION + 4), mem.f32(car + POSITION + 8)],
        orientation: [
            mem.f32(car + ORIENTATION),
            mem.f32(car + ORIENTATION + 4),
            mem.f32(car + ORIENTATION + 8),
            mem.f32(car + ORIENTATION + 12),
        ],
        linear_velocity: [
            mem.f32(car + LINEAR_VELOCITY),
            mem.f32(car + LINEAR_VELOCITY + 4),
            mem.f32(car + LINEAR_VELOCITY + 8),
        ],
        angular_velocity: [
            mem.f32(car + ANGULAR_VELOCITY),
            mem.f32(car + ANGULAR_VELOCITY + 4),
            mem.f32(car + ANGULAR_VELOCITY + 8),
        ],
        linear_acceleration: [
            mem.f32(car + ACCEL_LINEAR_EST),
            mem.f32(car + ACCEL_LINEAR_EST + 4),
            mem.f32(car + ACCEL_LINEAR_EST + 8),
        ],
        angular_acceleration: [
            mem.f32(car + ACCEL_ANGULAR_EST),
            mem.f32(car + ACCEL_ANGULAR_EST + 4),
            mem.f32(car + ACCEL_ANGULAR_EST + 8),
        ],
    }
}
