//! A wheel's strut words for NGP's UDP telemetry: the wheel's typed state where a store holds it, else the image's.

use super::typed::slot;
use super::WheelStore;

use super::fields::STRUT_LENGTH;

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
pub fn wheel_strut<S: WheelStore>(store: &S, wheel: u32) -> WheelStrut {
    WheelStrut {
        deflection: store.f32(wheel + STRUT_LENGTH),
        rollbar: store.get(wheel, slot::roll_bar_force),
        spring: store.get(wheel, slot::spring_force),
        damper: store.get(wheel, slot::damper_force),
        strut: store.get(wheel, slot::strut_force),
        piston_velocity: store.get(wheel, slot::strut_velocity),
    }
}
