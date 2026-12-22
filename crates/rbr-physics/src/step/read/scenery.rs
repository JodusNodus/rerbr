//! The stage's scenery solids, read on the runner (the snapshot handle's, `rbr_world::WorldHandle::scenery`).

use crate::step::runner::Runner;

pub use rbr_world::SceneryObject;

/// The stage's solids with a collision grid, other than the car's own, at their boot poses: read once from
/// the held typed state (the boot's, where the runner is never stepped) or the stage a car-less boot holds.
pub fn scenery(runner: &Runner) -> Vec<SceneryObject> {
    runner.world_handle().scenery()
}
