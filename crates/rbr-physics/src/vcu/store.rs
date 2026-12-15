//! The drive's blocks the VCU reads and writes ([`DriveBlocks`]): words of the drive's typed state
//! (`engine_driveline::layout::DriveRef`, on `VcuView` and on `DriveView`). The unit's own state is
//! `VcuView`'s inherent methods (`layout.rs`); it has no second store.

use super::layout::{GearRatios, Gearbox, Outputs};

/// The drive's blocks, by the drive's address: its gear fields, its gear count and ratios, and the outputs the
/// step's drive setters write.
pub trait DriveBlocks {
    fn gearbox(&self, drive: u32) -> Gearbox;
    fn store_gearbox(&mut self, drive: u32, value: &Gearbox);
    /// Gear count of the drive's own definition, which the gear setter clamps to.
    fn gear_count(&self, drive: u32) -> u32;
    fn gear_ratios(&self, drive: u32) -> GearRatios;
    fn outputs(&self, drive: u32) -> Outputs;
    /// Writes the outputs back. Of the locks only the torques change; the ratios and the maximum torques are inputs.
    fn store_outputs(&mut self, drive: u32, value: &Outputs);
}
