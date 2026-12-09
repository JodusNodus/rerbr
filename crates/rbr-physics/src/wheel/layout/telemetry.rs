//! A wheel's strut words for NGP's UDP telemetry, in the image's units.

use crate::mem::Mem;

use super::fields::{DAMPER_FORCE, ROLL_BAR_FORCE, SPRING_FORCE, STRUT_FORCE, STRUT_LENGTH, STRUT_VEL};

/// A wheel's strut figures in the image's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelStrut {
    pub deflection: f32,
    pub rollbar: f32,
    pub spring: f32,
    pub damper: f32,
    pub strut: f32,
    pub piston_velocity: f32,
}

/// The strut figures of `wheel`.
pub fn wheel_strut(mem: &Mem, wheel: u32) -> WheelStrut {
    WheelStrut {
        deflection: mem.f32(wheel + STRUT_LENGTH),
        rollbar: mem.f32(wheel + ROLL_BAR_FORCE),
        spring: mem.f32(wheel + SPRING_FORCE),
        damper: mem.f32(wheel + DAMPER_FORCE),
        strut: mem.f32(wheel + STRUT_FORCE),
        piston_velocity: mem.f32(wheel + STRUT_VEL),
    }
}
