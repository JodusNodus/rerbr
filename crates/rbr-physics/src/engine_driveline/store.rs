//! The tables the engine and drive ports read and write at any address (`crate::store`): the definitions' curves
//! and tables, the table manager's words, the stage's drive line, and the records the callers' pointers name.
//! Every word store has them (the blanket impl below), so the engine's view (`layout/engine_typed.rs`) serves
//! them from its typed state where it holds the words. The engine's records load and store through `Raw` on any
//! store (their words), and the drive has no store trait: one drive, its view (`layout/drive_typed.rs`).

use super::drive_line::DriveLinePoint;
use super::layout::{entries_held, entry_at, BlendKnot, CurveKnot, UnitSplit, COUNT_AT, EXHAUST_ROWS};
use super::sim::BlendRec;
use crate::math::vec::Vec4;
use crate::store::Raw;

/// The tables and records the engine and drive ports read and write at any address: the definitions' curves and
/// tables, the table manager's words, the stage's drive line, and the records the callers' pointers name. Every word
/// store has them (the blanket impl below).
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

impl<R: Raw> EngineTables for R {
    /// Writes the record at `at` (the four words; the rest of the object is left alone).
    fn store_unit_split(&mut self, at: u32, value: &UnitSplit) {
        self.set_f32(at + 0x08, value.at_zero);
        self.set_f32(at + 0x0c, value.w_low);
        self.set_f32(at + 0x10, value.w_mid);
        self.set_f32(at + 0x14, value.w_high);
    }

    /// `E39_MgrB` (0x501fa0, name ours): the word at `manager + 8`.
    fn table_manager_word(&self, manager: u32) -> u32 {
        self.u32(manager + 8)
    }

    /// `E39_MgrB` (0x501fb0, name ours): entry `idx` (20 bytes each) of the table the word at `manager + 0xc` points to.
    fn table_manager_entry(&self, manager: u32, idx: u32) -> u32 {
        self.u32(manager + 0xc).wrapping_add(idx.wrapping_mul(20))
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

    /// One row of the exhaust table (`SimEC40`): eight floats at `+0x1fc + 0x20 * i` of the definition.
    fn exhaust_row(&self, def: u32, i: u32) -> [f32; 8] {
        self.f32s(def + EXHAUST_ROWS + 0x20 * i)
    }

    /// The `n` knots of a curve at `at`.
    fn curve_knots(&self, at: u32, n: usize) -> Vec<CurveKnot> {
        (0..n as u32)
            .map(|k| CurveKnot { key: self.f32(at + 0x20 * k + 0x0c), value: self.f32(at + 0x20 * k + 0x1c) })
            .collect()
    }

    /// The knots of a two-level blend table at `at`: the outer count at +0 and the records' pointer at +4, each record 0xc
    /// bytes (key, sub-table count, sub-table pointer). Each sub-table is read with its own count.
    fn blend_table(&self, at: u32) -> Vec<BlendKnot> {
        let count = self.u32(at) as usize;
        let records = self.u32(at + 4);
        (0..count as u32)
            .map(|k| {
                let row = records + 0xC * k;
                BlendKnot { key: self.f32(row), records: self.blend_records(row, self.u32(row + 4) as usize) }
            })
            .collect()
    }

    /// `n` consecutive floats at `at`.
    fn f32_table(&self, at: u32, n: usize) -> Vec<f32> {
        (0..n as u32).map(|k| self.f32(at + 4 * k)).collect()
    }

    /// The `count` records of a blend table (`E41_BlendX`/`BlendY`'s argument `desc`): the table's pointer is at
    /// `desc + 8`.
    /// The count is the first table's (at its `+4`), and the second table is read with the same count.
    fn blend_records(&self, desc: u32, count: usize) -> Vec<BlendRec> {
        let base = self.u32(desc + 8);
        (0..count as u32)
            .map(|k| BlendRec {
                key: self.f32(base + 0xc * k),
                y1: self.f32(base + 0xc * k + 4),
                y2: self.f32(base + 0xc * k + 8),
            })
            .collect()
    }

    fn store_entry(&mut self, at: u32, e: DriveLinePoint) {
        e.position.store(self, at);
        e.tangent.store(self, at + 0x10);
        self.set_f32(at + 0x20, e.distance);
        self.set_u32(at + 0x24, e.tag);
    }
}
