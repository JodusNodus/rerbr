//! Read API for code outside the physics: plain structs of values (`f32`, arrays,
//! small enums) and functions taking `&Runner` that return them. No addresses,
//! no `Mem`, no offsets in signatures or fields.
//!
//! Inside, a value comes from the held typed state when it has it
//! (`Runner::with_held`, the typed fields and the existing accessors), with the
//! fallback "nothing is held yet, read the image" staying inside `read` only.
//! Words the typed state does not hold (entity world, pointers, definitions)
//! are still read from the image, inside `read`, through reader functions and
//! constants that live in the owning subsystem's `layout` module in
//! `rbr-physics` (offsets only in `layout`, per `AGENTS.md`). This module
//! introduces no new numeric offsets: it uses the layout helpers, `Slot::at`,
//! `DriveStateObj`, `TyreDef`, `CarStore` methods and the recording constants
//! that already name the words.

mod car;
mod engine;
mod ffb;
mod picture;
mod telemetry;
mod tyre;
mod world;

pub use car::*;
pub use engine::*;
pub use ffb::*;
pub use picture::*;
#[allow(unused_imports)]
pub use telemetry::*;
pub use tyre::*;
pub use world::*;
