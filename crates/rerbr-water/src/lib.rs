//! Water on the stage's roads (ours, `notes/water.md`): how wet each spot of a road is and how much water stands on
//! it, one map per stage and weather, built from the stage's collision mesh (`.col`, its `.mat` surfaces) and its
//! `.trk` (the drive line, the trees) alone, so the physics process and the viewer build the same map from the same
//! files and nothing passes between them.
//!
//! - [`build`]: the map ([`Field`]) for a stage under a [`Setting`], along its [`driveline`], under its trees; `None` in dry weather
//!   (nothing changes there).
//! - [`Field::sample`]: the [`Water`] at a point of the physics frame (z up), for a wheel's contact.
//! - [`Field::tiles`]: the map's cells, for the renderer's upload.
//! - [`family`]: a road material's dry, damp and wet records, and [`Family::at`] the two records and their weights a
//!   wetness falls between, so a wheel's surface takes its friction at the map's wetness.
//!
//! Only roads take the map (tarmac, gravel, dirt: [`Kind`]); every other surface keeps its `.mat` entry's record, as
//! before. The 1.02 and NGP physics never read it: a run sets it only for our tyre models.

mod build;
mod family;
mod field;
mod noise;

pub use build::{build, driveline};
pub use family::{family, Family, Kind};
pub use field::{Cell, Field, Level, Setting, Tile, Water, Wear, CELL, TILE, WET_RAIN_MM_H};
