//! The read API for code outside the physics: functions on `&Runner` that return plain values and structs, with no
//! addresses, `Mem` or offsets in their signatures. A value comes from the held typed state where the runner holds it,
//! else from the image through the owning subsystem's `layout` readers in `rbr-physics`.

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
pub use telemetry::*;
pub use tyre::*;
pub use world::*;
