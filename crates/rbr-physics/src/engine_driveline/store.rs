//! The tables the engine and drive ports read and write at any address (`crate::store`): the definitions' curves
//! and tables, the table manager's words, the stage's drive line, and the records the callers' pointers name.
//! Every word store has them (the blanket impl below), so the engine's view (`layout/engine_typed.rs`) serves
//! them from its typed state where it holds the words. The engine's records load and store through `Raw` on any
//! store (their words), and the drive has no store trait: one drive, its view (`layout/drive_typed.rs`).

use super::drive_line::DriveLinePoint;
use super::layout::{entries_held, entry_at, UnitSplit, COUNT_AT};
use crate::math::vec::Vec4;
use crate::store::Raw;

/// The tables and records the engine and drive ports read and write at any address: the definitions' curves and
/// tables, the table manager's words, the stage's drive line, and the records the callers' pointers name. Every word
/// store has them (the blanket impl below).
pub trait EngineTables: Raw {
    /// Writes the record at `at` (the four words; the rest of the object is left alone).
    fn store_unit_split(&mut self, at: u32, value: &UnitSplit);
    /// The drive line's stores: the entries, the count, and the held entries past `n` (`layout::entries_held`: up to
    /// 10000, or one past a longer line, ours) with zero position and tangent and distance -1. The tags of the filled
    /// entries are left as they were. The log lines are skipped; a count over 10000 traps in the original.
    fn store_drive_line(&mut self, this: u32, entries: &[DriveLinePoint]);
    fn store_entry(&mut self, at: u32, e: DriveLinePoint);
}

impl<R: Raw> EngineTables for R {
    /// Writes the record at `at` (the four words; the rest of the object is left alone).
    fn store_unit_split(&mut self, at: u32, value: &UnitSplit) {
        self.set_f32(at + 0x08, value.at_zero);
        self.set_f32(at + 0x0c, value.w_low);
        self.set_f32(at + 0x10, value.w_mid);
        self.set_f32(at + 0x14, value.w_high);
    }

    /// `SetDriveLine`'s stores: the entries, the count, and the held entries past `n` (`entries_held`) with zero `q`
    /// and `v` and `s = -1`. The tags of the filled entries are left as they were. The log lines are skipped; a count
    /// over 10000 traps in the original, and is a longer line here (ours, `layout::drive_line`).
    fn store_drive_line(&mut self, this: u32, entries: &[DriveLinePoint]) {
        let n = entries.len() as u32;
        for (k, e) in (0..).zip(entries) {
            self.store_entry(entry_at(this, k), *e);
        }
        self.set_u32(this + COUNT_AT, n);
        for k in n..entries_held(n) {
            let at = entry_at(this, k);
            Vec4::default().store(self, at);
            Vec4::default().store(self, at + 0x10);
            self.set_f32(at + 0x20, -1.0);
        }
    }

    fn store_entry(&mut self, at: u32, e: DriveLinePoint) {
        e.position.store(self, at);
        e.tangent.store(self, at + 0x10);
        self.set_f32(at + 0x20, e.distance);
        self.set_u32(at + 0x24, e.tag);
    }
}
