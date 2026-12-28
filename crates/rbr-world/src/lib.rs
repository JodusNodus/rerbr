//! The world of Richard Burns Rally: the stage, its entities and collision, the drive line, and the
//! foundation (memory, storage, the exe view) the physics ports share. Split out of `rbr-physics`
//! (`notes/physics.md` "Crates and dependency rules"): `rbr-physics` is NGP's frozen car port and
//! depends on this crate; the physical car (`rbr-standalone`'s `physics/physical`) depends on this
//! crate and not on `rbr-physics`.

//! The ported code keeps the original's forms the lints below would rewrite (a negated comparison
//! keeps its NaN side, transcribed constants keep their precision): the ports are bit-exact, so the
//! rewrites are refused here.
#![allow(clippy::neg_cmp_op_on_partial_ord)]
#![allow(clippy::excessive_precision)]
#![allow(clippy::manual_clamp)]
#![allow(clippy::too_many_arguments)]

pub use rbr_math::fpu;

pub mod bumps;
pub mod collision;
pub mod drive_line;
pub mod entities;
pub mod exe_view;
pub mod ffb_curve;
pub mod handle;
pub mod line_search;
pub mod material;
pub mod math;
pub mod mem;
pub mod ntweak;
pub mod stage;
pub mod store;

pub use handle::{SceneryObject, StageWorld, WorldHandle};
