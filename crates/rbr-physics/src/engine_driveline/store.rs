//! The engine's stores (`crate::store`). The drive has no store trait: one drive, its view
//! (`layout/drive_typed.rs`'s `DriveView`, over typed storage or per access on the image). [`EngineStore`] is the
//! engine's records, [`EngineTables`] the tables and the callers' records at any address; every word store has
//! them (`layout/mem_store.rs`), so the engine's view (`layout/engine_typed.rs`) serves them from its typed state
//! where it holds the words.

use super::drive_line::DriveLinePoint;
use super::layout::{
    BlendKnot, CurveKnot, EngineDef, EngineObjects, EngineOptions, EngineOwn, EngineState, LoadDef, UnitSplit,
};
use super::sim::BlendRec;
use crate::spring_damper::store::DamperBlocks;
use crate::store::Raw;

/// The engine's records, at the addresses of the engine and its objects (the definition, the state, the option block).
/// Every word store has them (`layout/mem_store.rs`): a typed engine's view (`EngineView`) routes the words it holds
/// to its typed state, the rest to the image.
pub trait EngineStore: DamperBlocks + EngineTables {
    fn engine_objects(&self, engine: u32) -> EngineObjects;
    fn load_load_def(&self, at: u32) -> LoadDef;
    fn load_engine_def(&self, at: u32) -> EngineDef;
    fn load_engine_own(&self, engine: u32) -> EngineOwn;
    fn store_engine_own(&mut self, engine: u32, value: &EngineOwn);
    fn load_engine_state(&self, at: u32) -> EngineState;
    /// Writes every field back (the ones a kernel did not change keep their bytes).
    fn store_engine_state(&mut self, at: u32, value: &EngineState);
    fn load_engine_options(&self, at: u32) -> EngineOptions;
    /// Writes the words the stall roll changes (the stall terms); the rest of the block keeps its bytes.
    fn store_stall_terms(&mut self, at: u32, value: &EngineOptions);
}

/// The tables and records the engine and drive ports read and write at any address: the definitions' curves and
/// tables, the table manager's words, the stage's drive line, and the records the callers' pointers name. Every word
/// store has them (`layout/mem_store.rs`).
pub trait EngineTables: Raw {
    /// Writes the record at `at` (the four words; the rest of the object is left alone).
    fn store_unit_split(&mut self, at: u32, value: &UnitSplit);
    /// The table manager's word after its header (named by use).
    fn table_manager_word(&self, manager: u32) -> u32;
    /// Entry `idx` of the table the manager points to.
    fn table_manager_entry(&self, manager: u32, idx: u32) -> u32;
    /// The drive line's stores: the entries, the count, and the held entries past `n` (`layout::entries_held`: up to
    /// 10000, or one past a longer line, ours) with zero position and tangent and distance -1. The tags of the filled
    /// entries are left as they were. The log lines are skipped; a count over 10000 traps in the original.
    fn store_drive_line(&mut self, this: u32, entries: &[DriveLinePoint]);
    /// Row `i` of the definition's exhaust table: eight floats.
    fn exhaust_row(&self, def: u32, i: u32) -> [f32; 8];
    /// The `n` knots of a curve at `at`.
    fn curve_knots(&self, at: u32, n: usize) -> Vec<CurveKnot>;
    /// The knots of a two-level blend table at `at`: each outer record has a key and a sub-table, which is read with its
    /// own count.
    fn blend_table(&self, at: u32) -> Vec<BlendKnot>;
    /// `n` consecutive floats at `at`.
    fn f32_table(&self, at: u32, n: usize) -> Vec<f32>;
    /// The `count` records of a blend table (the argument of `blend_tables`), described at `desc`. The count is the first
    /// table's, and the second table is read with the same count.
    fn blend_records(&self, desc: u32, count: usize) -> Vec<BlendRec>;
    fn store_entry(&mut self, at: u32, e: DriveLinePoint);
}
