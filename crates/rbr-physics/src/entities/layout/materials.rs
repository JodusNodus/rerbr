//! `E44MatTable`: the stores and the slot lookups.

use crate::entities::material_table::MaterialTable;
use crate::mem::Mem;

pub use rbr_world::stage::store::{SLOT_SIZE, TABLE_COUNT, TABLE_SELF};

/// The stores of `E44MatTable::Build` (0x520190): the table at `at`.
pub fn store_material_table(mem: &mut Mem, at: u32, table: &MaterialTable) {
    mem.set_u32(at + TABLE_COUNT, table.count);
    mem.set_u32(at + TABLE_SELF, table.self_ref);
    for (tag, slot) in &table.slots {
        mem.set_u32(at + 8 * *tag as u32, slot.low);
        mem.set_u32(at + 8 * *tag as u32 + 4, slot.high);
    }
}

/// `E44_FillOnes` (0x51cd60): the three words at `at` become 1.
pub fn fill_ones(mem: &mut Mem, at: u32) {
    // the words' meaning is not known
    for k in 0..3 {
        mem.set_u32(at + 4 * k, 1);
    }
}

pub use rbr_world::stage::store::sample_indexed;
