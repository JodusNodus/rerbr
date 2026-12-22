//! The drive line table in memory, re-exported from `rbr-world` (where the drive line lives with the
//! world): the table's layout arithmetic and its sampling over a [`StageStore`](rbr_world::stage::store::StageStore).

pub use rbr_world::drive_line::{
    block_size, entries_held, entry_at, last_distance, sample, spline_at, COUNT_AT, MAX_ENTRIES, STRIDE,
};
