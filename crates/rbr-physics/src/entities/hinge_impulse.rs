//! A hinged body's response to an impulse applied at a point: the torque it puts about the hinge axis changes the hinge
//! rate (divided by the definition's inertia term), and the impulse's component along the axis, clamped to the
//! definition's bounds, is what the car is given and what decides whether the hinge breaks off.

use crate::math::vec::Vec4;
use crate::rigid_body::impulse::ImpulseArgs;

/// The arguments sent to the car's impulse call: the hinge's own arguments with the axial vector, the magnitude as the
/// size, and zeros for the ids and the slip speed (part of the original call).
pub fn car_impulse_args(args: ImpulseArgs, axial_impulse: Vec4, magnitude: f32) -> ImpulseArgs {
    ImpulseArgs { vector: axial_impulse, ids: [0, 0], size: magnitude, slip_speed: 0.0, ..args }
}

/// The torque's component about the hinge axis: `axis . torque`, summed `z*z + y*y` first, then `x*x`, as the original does.
pub fn torque_about_axis(axis: Vec4, torque: Vec4) -> f32 {
    let z_y = axis.z * torque.z + axis.y * torque.y;
    z_y + axis.x * torque.x
}

/// The impulse's component along the axis against its bounds: the upper bound is checked first, then the lower; a value
/// past either is replaced by it (`true`). NaNs pass through both tests.
pub fn clamp_axial_impulse(axial: f32, high: f32, low: f32) -> (f32, bool) {
    if high < axial {
        (high, true)
    } else if axial < low {
        (low, true)
    } else {
        (axial, false)
    }
}

/// The magnitude the car is given: the value when it is positive, else `0 - value`. Non-positive values, including NaN,
/// take the second form.
pub fn car_magnitude(axial: f32) -> f32 {
    if axial > 0.0 {
        axial
    } else {
        0.0 - axial
    }
}
