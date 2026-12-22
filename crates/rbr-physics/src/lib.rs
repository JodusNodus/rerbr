//! Bit-exact ports of Richard Burns Rally 1.02 physics functions.
//!
//! See `notes/physics.md` "x87 and float rules" for the x87 precision model. The recorded drives check the ports
//! (`scripts/gate.sh`).

// The ports follow the asm's comparisons, so a NaN takes the same branch as in the original: `!(a > b)` is not
// `a <= b`, and `f32::clamp` would change NaN results. Constants keep the exe's exact bit patterns, and some ports
// take the original's argument list.
#![allow(
    clippy::neg_cmp_op_on_partial_ord,
    clippy::manual_clamp,
    clippy::excessive_precision,
    clippy::too_many_arguments
)]

pub mod car_body;
pub use rbr_world::collision;
pub mod engine_driveline;
pub mod entities;
pub use rbr_math::fpu;
pub use rbr_world::exe_view;
pub mod game_log;
pub mod graph;
pub mod load;
pub use rbr_world::math;
pub use rbr_world::mem;
pub use rbr_world::object;
pub mod ngp;
pub use rbr_world::ntweak;
pub mod physics_core;
pub mod rigid_body;
pub mod spring_damper;
pub mod stage;
pub mod step;
pub mod store;
pub mod tyre;
pub mod vcu;
pub mod wheel;
