//! The car's body transform. The original's call is `compose(a, t, b)` on the car, where `t` is the body (its identity
//! getter) and `b` is the output; the reconstructed C++ passes `b` as the first argument, which the original's
//! recorded calls disproved.
//!
//! The four per-step transforms (`to_world`, `world_compose`, `body_to_world_pair`, `body_compose`) follow it: the
//! identity getters make the car its own entity and the body the entity at the car's body slot, and each walks or
//! composes against the world frame (the global at `FRAME`) or the car. The vector walk and the compose are externals
//! the caller answers (`FrameWalk`, `FrameCompose`).

use crate::car_body::store::CarStore;
use crate::math::vec::{Vec3, Vec4};

/// Walks `a` against `b` on `entity` and returns the walked vector. The walk is the entities port's (`entities::walk`);
/// here it is an external the caller answers.
pub trait FrameWalk {
    fn walk_vector(&mut self, entity: u32, a: Vec3, b: u32) -> Vec3;
}

/// Composes the frame row `a` with `t`: the original copies `a` to its output `out`, then walks the car's tree against
/// `t`. The walk is the entities port's (`entities::walk`); here it is an external the caller answers. `out` names the
/// original's output only (the walk's passage test takes its range).
pub trait FrameCompose {
    /// `compose(a, t, out)` on the entity `entity`: the composed row.
    fn compose_frames(&mut self, entity: u32, a: Vec4, t: u32, out: u32) -> Vec4;
}

/// The world frame global, which the original asserts is set (it logs and traps when it is zero).
fn frame() -> u32 {
    let frame = crate::entities::layout::identity_root();
    assert_ne!(frame, 0, "to_world: the world frame is unset (the original halts here)");
    frame
}

/// The car-frame vector `a` walked against the world frame; returns the walked vector. The walk is on the car.
pub fn to_world(walk: &mut impl FrameWalk, car: u32, a: Vec3) -> Vec3 {
    walk.walk_vector(car, a, frame())
}

/// Walks `a` from the body against the car. Returns the walked vector.
pub fn body_to_world_pair<S: CarStore>(walk: &mut impl FrameWalk, mem: &S, car: u32, a: Vec3) -> Vec3 {
    let body = mem.body(car);
    assert_ne!(body, 0, "body_to_world_pair: the body is unset (the original halts here)");
    walk.walk_vector(body, a, car)
}

/// Composes the car's frame row `a` with the world frame (the original's output at `b`). Returns the row.
pub fn world_compose(compose: &mut impl FrameCompose, car: u32, a: Vec4, b: u32) -> Vec4 {
    compose.compose_frames(car, a, frame(), b)
}

/// Composes the row `a` from the body's frame against the car (the original's output at `b`). Returns the row.
pub fn body_compose<S: CarStore>(compose: &mut impl FrameCompose, mem: &S, car: u32, a: Vec4, b: u32) -> Vec4 {
    let body = mem.body(car);
    assert_ne!(body, 0, "body_compose: the body is unset (the original halts here)");
    compose.compose_frames(body, a, car, b)
}
