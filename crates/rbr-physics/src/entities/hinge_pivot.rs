//! The acceleration of the hinge point in the car's frame and the car's angular acceleration along the hinge axis, which
//! the hinge solve ([`super::hinge_solve`]) uses. The names are by use: the terms have the form of a rotating frame's
//! `a + w x (w x r)` and `alpha . axis` (the car's words are read as an acceleration with gravity added to z, an angular
//! velocity and an angular acceleration), but the original does not name them. The carries
//! (frame transforms of a vector) and the pose composition are the caller's ([`PivotCalls`]); the arithmetic is the
//! original's, in its order.
//!
//! The original's source differs from its code here, and the code is the reference: the first cross product takes the
//! angular velocity with itself, so it is zero, and the result is the second cross plus the carried acceleration. The
//! model keeps that.

use super::hinge_solve::cross;
use crate::math::vec::Vec4;

/// Gravity added to the car's z word before it is carried, m/s^2 (f32).
const GRAVITY: f32 = 9.81;

/// The inputs read from the hinged body, its car and its definition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PivotInput {
    /// The identity frame (the root), as an object handle: the receiver of the carries.
    pub identity: u32,
    /// The body's car, as an object handle: the frame the carries go into, and the receiver of the pose composition.
    pub car: u32,
    /// The car's x and y words of the acceleration vector (copied as bits into the first carry's vector).
    pub car_acceleration_xy: [u32; 2],
    /// The car's z word; the first carry's vector gets this plus gravity.
    pub car_acceleration_z: f32,
    /// The car's angular acceleration vector, as a handle: the second carry's input.
    pub car_angular_acceleration: u32,
    /// The car's angular velocity vector, as a handle (0 when its gate is unset): the third carry's input.
    pub car_angular_velocity: u32,
    /// The hinge point in the reference frame (`None` when its gate is unset): the pose composition's input.
    pub hinge_point_rf: Option<[f32; 4]>,
    /// The hinge axis in the reference frame: the weights of the angular acceleration.
    pub hinge_axis_rf: [f32; 3],
}

/// The original's frame slots the carries and the composition write (their outputs come back as values; the slots
/// name the destinations only, for the walks' passage test).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PivotHandles {
    /// The first carry's output.
    pub acceleration: u32,
    /// The second carry's output: the body's carried angular acceleration (the hinged body's own words).
    pub angular_acceleration: u32,
    /// The third carry's output: the car's carried angular velocity.
    pub angular_velocity: u32,
    /// The pose composition's output.
    pub lever: u32,
}

/// What the caller stores in the hinged body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pivot {
    /// The body's angular acceleration carried into the car's frame (its four lanes).
    pub angular_acceleration: Vec4,
    /// The acceleration of the hinge point in the car's frame.
    pub hinge_point_acceleration: [f32; 3],
    /// The car's angular acceleration along the hinge axis.
    pub frame_angular_acceleration: f32,
}

/// What the pivot needs from the game: the carries and the pose composition.
pub trait PivotCalls {
    /// Carries the row `vector` from the `identity` frame into `car`'s frame (the original's output at `out`).
    fn carry(&mut self, identity: u32, vector: Vec4, car: u32, out: u32) -> Vec4;
    /// The row at `at` (a handle of the inputs).
    fn row(&mut self, at: u32) -> Vec4;
    /// Composes `input` (`None` when its gate is unset) with `car`'s pose (the original's output at `out`); returns the
    /// output's three floats.
    fn compose_with_car(&mut self, car: u32, input: Option<[f32; 4]>, out: u32) -> [f32; 3];
}

/// The first carry's vector: the car's acceleration words and gravity; its fourth lane is a stack word the original
/// never writes (`RESIDUE`, 0.0; the carry's three lanes do not take it).
fn acceleration_vector(input: &PivotInput) -> Vec4 {
    let z = input.car_acceleration_z + GRAVITY;
    Vec4 { x: f32::from_bits(input.car_acceleration_xy[0]), y: f32::from_bits(input.car_acceleration_xy[1]), z, w: 0.0 }
}

/// The hinge point's acceleration and the frame's angular acceleration along the hinge axis.
pub fn pivot_terms<C: PivotCalls>(calls: &mut C, input: &PivotInput, handles: &PivotHandles) -> Pivot {
    let xyz = |v: Vec4| [v.x, v.y, v.z];
    let acceleration = xyz(calls.carry(input.identity, acceleration_vector(input), input.car, handles.acceleration));
    let row = calls.row(input.car_angular_acceleration);
    let carried = calls.carry(input.identity, row, input.car, handles.angular_acceleration);
    let angular_acceleration = xyz(carried);
    let row = calls.row(input.car_angular_velocity);
    let angular_velocity = xyz(calls.carry(input.identity, row, input.car, handles.angular_velocity));
    let lever = calls.compose_with_car(input.car, input.hinge_point_rf, handles.lever);

    let first = cross(angular_velocity, angular_velocity);
    let second = cross(first, lever);
    let hinge_point_acceleration = [0, 1, 2].map(|i| second[i] + acceleration[i]);
    let w = input.hinge_axis_rf;
    let frame_angular_acceleration =
        (w[2] * angular_acceleration[2] + w[1] * angular_acceleration[1]) + w[0] * angular_acceleration[0];
    Pivot { angular_acceleration: carried, hinge_point_acceleration, frame_angular_acceleration }
}
