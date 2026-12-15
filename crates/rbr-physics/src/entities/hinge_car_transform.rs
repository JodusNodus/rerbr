//! A hinged body's six-argument call forwarded through its owner car. With no car the call goes straight to the plain
//! solid body. With a car, for each of the first three arguments `a`, `b` and `c` (vectors) in turn: the car's frame goes
//! into a buffer, the body's frame is taken from `(vector, car frame)`, and the vector is then carried in that frame, in the
//! pose form for `a` and the plain form for `b` and `c`; last, the car gets the six arguments. What the call does to the car is
//! not known, so its pieces are named by use.
//!
//! The calls are the caller's ([`CarPathCalls`]), in the original's order. The buffers are the caller's (three 16-byte
//! scratch vectors).

use crate::math::vec::Vec4;

/// The calls on the car path. Each takes the object as the original does (the car, the body or the frame taken from it).
pub trait CarPathCalls {
    /// The car's frame, placed at the buffer `buf`; returns the handle the next call uses.
    fn car_frame(&mut self, buf: u32) -> u32;
    /// The body's frame for `(vector, car_frame)`; returns the frame the carry runs on. Slot 12 is trivial on every
    /// body, so the vector's handle is never read.
    fn body_frame(&mut self, car_frame: u32) -> u32;
    /// Carries the vector `a` through `frame` in the pose form (the first leg): `(a, car_frame, out)`, the result
    /// placed at `out`.
    fn carry_pose(&mut self, frame: u32, a: Vec4, car_frame: u32, out: u32) -> Vec4;
    /// Carries the vector `a` through `frame` (the other legs): `(a, car_frame, out)`.
    fn carry(&mut self, frame: u32, a: Vec4, car_frame: u32, out: u32) -> Vec4;
    /// The car's call (named by use) with the three vectors, the gate and the two floats: their new values.
    fn car_forward(&mut self, vectors: [Vec4; 3], gate: u32, acc: [f32; 2]) -> [f32; 2];
}

/// The car path. `vectors` are the three vectors, `buffers` the placements of the compose's and the carries' three
/// 16-byte outputs (the car gets the vectors as they were, not the carried ones). Returns the car's floats.
pub fn forward_through_car<C: CarPathCalls>(
    calls: &mut C,
    vectors: [Vec4; 3],
    gate: u32,
    acc: [f32; 2],
    buffers: [u32; 3],
) -> [f32; 2] {
    let [a, b, c] = vectors;
    let [buf_a, buf_b, buf_c] = buffers;
    let car_frame = calls.car_frame(buf_a);
    let frame = calls.body_frame(car_frame);
    calls.carry_pose(frame, a, car_frame, buf_a);
    carry_at(calls, b, buf_b);
    carry_at(calls, c, buf_c);
    calls.car_forward(vectors, gate, acc)
}

/// One carried leg of the car path: the car's frame into `buf`, the body's frame, then the carry.
fn carry_at<C: CarPathCalls>(calls: &mut C, vector: Vec4, buf: u32) {
    let car_frame = calls.car_frame(buf);
    let frame = calls.body_frame(car_frame);
    calls.carry(frame, vector, car_frame, buf);
}
