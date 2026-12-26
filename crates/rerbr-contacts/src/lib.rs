//! Body contacts (ours, contract item 5; `notes/physical-car.md` "Body contacts"): a car's collision shape (the convex
//! hull of its model's body, else a box) against the world's triangles and convex hulls, and the impulses that resolve
//! the contacts. Pure functions over plain
//! shapes: the world reads its geometry (`rbr-physics`' read side) and the glue (`rbr-standalone`'s
//! `physics/contacts.rs`) hands it here and applies the impulses through `CarPhysics::apply_impulse`; this crate
//! knows no image, no stage and no car model.
//!
//! - [`find`](fn@find): the shape's sample points ([`BodyTemplate`]: a box's 26 lattice points, a hull's vertices and points on
//!   its edges and faces) against the ground triangles (behind a face, inside its prism, either shallow or having
//!   crossed it since the last step; the nearest face per point) and against the hulls (inside every plane, or having
//!   crossed one since the last step); the triangles' and hulls' vertices, and their edges clipped to the shape,
//!   inside the shape, pushed out through its nearest plane subject to the ground's supporting normals.
//!   Props use one separating normal.
//! - [`solve`](fn@solve): sequential impulses on a copy of the body's velocities: a non-negative normal impulse, restitution by
//!   closing speed ([`restitution`]), Coulomb friction per contact ([`ground_friction`], [`SCENERY_FRICTION`]), and
//!   the penetration worked off in time, not in steps, by a [`Push`] on the pose alone (split impulse), not by
//!   velocity.
//! - [`Give`]: the most a contact pushes in a step, by what the body carries where it is hit, and each hit whole and once
//!   for what wears and sounds.
//!
//! - [`crush`](fn@crush): how deep the step's impulses crush the body, over the part of it the object reaches.
//! - [`wheel::against`]: what stands against a wheel beside its ground, for the car's own step to push it by.
//! - [`slope::under`]: what a wheel touches of the ground where that is not one plane, a bank's or a sloped kerb's edges.
//! - [`Props`] (`props`): the movable props as bodies of their own, stepped with the car's contacts in one solve.
//!
//! Material values: `notes/vehicle-dynamics-evidence.md` (source ids there); the solver's own settings are labelled
//! as such.

use glam::{DMat3, DQuat, Mat3};

mod body;
mod crush;
mod find;
#[cfg(test)]
mod fixtures;
mod give;
mod manifold;
mod props;
mod scenery;
pub mod slope;
mod solve;
pub mod wheel;
pub use body::{BodyShape, BodyTemplate, SAMPLE_SPACING};
pub use crush::{crush, Crush, Objects, POLE_STIFFNESS, SPRINGBACK};
pub use find::{find, find_held, ground_friction, ground_frictions, held, query_bounds, Contact, Held, Source};
pub use give::Give;
pub use props::{CarSolve, PropObject, PropPose, Props, PropsStats};
pub use scenery::{Hull, Placement, Scenery};
pub use solve::{push_speed, restitution, solve, Body, Push};

/// The body's sliding friction on the scenery (trees, rocks, posts, walls): concrete by the side-slide analogy
/// 0.3-0.4 (`tn:warner-1983-sae830612`); bark and rock are not measured there, so the upper end stands for them, a
/// guess.
pub const SCENERY_FRICTION: f32 = 0.4;

/// A pose's orientation, normalised in `DQuat`: plain arithmetic on every system, where glam's `Quat` rounds one way on
/// x86 and another on ARM.
fn rotation(orientation: [f32; 4]) -> DQuat {
    DQuat::from_array(orientation.map(f64::from)).normalize()
}

fn matrix(q: DQuat) -> Mat3 {
    DMat3::from_quat(q).as_mat3()
}

/// The box's query margin, m.
const MARGIN: f32 = 0.1;
