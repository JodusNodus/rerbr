//! The read API for code outside the physics: functions on `&Runner` that return plain values and structs, with no
//! addresses, `Mem` or offsets in their signatures. A value comes from the held typed state where the runner holds it,
//! else from the image through the owning subsystem's `layout` readers in `rbr-physics`.

use crate::runner::Runner;
use rbr_physics::mem::Mem;
use rbr_physics::store::typed::Typed;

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

/// The held typed state's answer where the runner holds one and `held` has it, else the unheld image's. `held` gets
/// the unheld image for the pointers and addresses its words are found by.
pub(crate) fn held_or<T>(
    runner: &Runner,
    held: impl FnOnce(&Mem, &Typed) -> Option<T>,
    image: impl FnOnce(&Mem) -> T,
) -> T {
    let mem = runner.unheld_image();
    runner.with_held(|t| held(mem, t)).flatten().unwrap_or_else(|| image(mem))
}

/// A `CarView` over `mem` with the held car, wheels, definitions, core and solids where `held` holds them: every
/// `CarStore` word reads the held state, else `mem`.
pub(crate) fn car_view<'a>(
    mem: &'a mut Mem,
    held: Option<&'a Typed>,
) -> rbr_physics::car_body::layout::CarView<'a> {
    rbr_physics::car_body::layout::CarView::new(mem, held.map(|t| &t.car.own), held.map(|t| &t.car.wheels))
        .with_defs(held.map(|t| &t.defs))
        .with_core(held.map(|t| &t.core))
        .with_solids(held.map(|t| &t.solids))
}

/// The tyre frame of the scratch at `scratch`: the held tyre's where held, else the image's.
pub(crate) fn tyre_frame(
    mem: &Mem,
    held: Option<&Typed>,
    scratch: u32,
) -> rbr_physics::tyre::layout::Frame {
    held
        .and_then(|t| {
            let tyres = t.car.tyres.borrow();
            tyres.id_of(scratch).map(|id| tyres.frame(mem, id))
        })
        .unwrap_or_else(|| rbr_physics::tyre::layout::frame_of(mem, scratch))
}
