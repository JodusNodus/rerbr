//! The stage's store (`crate::store`): the step's reads of the tables the load builds and the step never writes, the
//! drive line and the material table with its sheets. `Mem` implements it in `layout/queries.rs` (the image, the
//! per-call path; its `drive_line` has no home there — the lifted word rides the step's `StageView`);
//! `layout::StageView` on the typed stage ([`super::typed::Stage`]) a step holds. The rest of the stage is the
//! load's construction and stays on `&mut Mem`.

use crate::drive_line::{entry_at, COUNT_AT};
use crate::math::vec::Vec4;
use crate::mem::Mem;

use super::material::{SIDE, SLOT_DATA};

/// The material table's own address and count words, at +0x800 and +0x804; the slots are `SLOT_SIZE` bytes each.
pub const TABLE_SELF: u32 = 0x800;
pub const TABLE_COUNT: u32 = 0x804;
pub const SLOT_SIZE: u32 = 8;

/// What the material table's indexed lookup finds at an index (`layout::sample_indexed` samples the slot).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotLookup {
    /// No table.
    NoTable,
    OutOfRange,
    /// The slot's address.
    At(u32),
}

pub trait StageStore {
    /// The drive line `DRIVE_LINE` names.
    fn drive_line(&self) -> u32;
    /// The entry count of the drive line at `line`.
    fn line_count(&self, line: u32) -> u32;
    /// Entry `k`'s position, tangent and distance of the drive line at `line` (`k` wraps as the original's 32-bit
    /// index does, `engine_driveline::layout::entry_at`).
    fn line_position(&self, line: u32, k: u32) -> Vec4;
    fn line_tangent(&self, line: u32, k: u32) -> Vec4;
    fn line_distance(&self, line: u32, k: u32) -> f32;
    /// Entry `k`'s tag word, the one the `.trk`'s two words make (zero in every retail stage).
    fn line_tag(&self, line: u32, k: u32) -> u32;
    /// Ours: the drive line is closed (a circuit's), marked by its first entry's tag
    /// ([`rbr_formats::trk::CLOSED_LINE_WORDS`]) with at least two segments, the last entry the first's copy.
    fn line_closed(&self, line: u32) -> bool {
        let [high, low] = rbr_formats::trk::CLOSED_LINE_WORDS;
        self.line_count(line) >= 3 && self.line_tag(line, 0) == u32::from(high) << 16 | u32::from(low)
    }
    /// Slot `index` of the material table at `table`.
    fn material_slot(&self, table: u32, index: u8) -> SlotLookup;
    /// The byte at `column`, `row` (16 a row) of the sheet of the material slot at `slot`, 0 when it has none.
    fn material_texel(&self, slot: u32, column: u32, row: u32) -> u32;
}

impl StageStore for Mem {
    fn drive_line(&self) -> u32 {
        panic!("the Mem stage store has no lifted drive line; the step's StageView holds Typed's")
    }

    fn line_count(&self, line: u32) -> u32 {
        self.u32(line + COUNT_AT)
    }

    fn line_position(&self, line: u32, k: u32) -> Vec4 {
        Vec4::load(self, entry_at(line, k))
    }

    fn line_tangent(&self, line: u32, k: u32) -> Vec4 {
        Vec4::load(self, entry_at(line, k).wrapping_add(0x10))
    }

    fn line_distance(&self, line: u32, k: u32) -> f32 {
        self.f32(entry_at(line, k).wrapping_add(0x20))
    }

    fn line_tag(&self, line: u32, k: u32) -> u32 {
        self.u32(entry_at(line, k).wrapping_add(0x24))
    }

    fn material_slot(&self, table: u32, index: u8) -> SlotLookup {
        let slots = self.u32(table + TABLE_SELF);
        if slots == 0 {
            return SlotLookup::NoTable;
        }
        if index as u32 >= self.u32(table + TABLE_COUNT) {
            return SlotLookup::OutOfRange;
        }
        SlotLookup::At(slots + SLOT_SIZE * index as u32)
    }

    fn material_texel(&self, slot: u32, column: u32, row: u32) -> u32 {
        let data = self.u32(slot + SLOT_DATA);
        if data == 0 {
            return 0;
        }
        self.u8(data + row * SIDE + column) as u32
    }
}

/// The material table's lookup by index: slot `index` of the table at `this`, if it has one.
pub fn sample_indexed<S: StageStore + ?Sized>(
    store: &S,
    this: u32,
    index: u8,
    f: f32,
    b: f32,
) -> crate::entities::material_table::Indexed {
    use crate::entities::material_table::Indexed;
    match store.material_slot(this, index) {
        SlotLookup::NoTable => Indexed::NoTable,
        SlotLookup::OutOfRange => Indexed::OutOfRange,
        SlotLookup::At(slot) => {
            Indexed::Texel(store.material_texel(slot, super::material::cell(f), super::material::cell(b)))
        }
    }
}
