//! The light system's pieces: the light block's reset and the sub-block's init.

use super::layout::lights as mem_at;
use crate::car_body::store::CarStore;

/// Zeroes the sub-block's two words and its float.
pub fn sub_block_init<S: CarStore>(mem: &mut S, at: u32) {
    mem.set_u32(at + mem_at::SUB_BLOCK_FIRST, 0);
    mem.set_u32(at + mem_at::SUB_BLOCK_SECOND, 0);
    mem.set_f32(at + mem_at::SUB_BLOCK_WEIGHT, 0.0);
}

/// Sets the four groups of words to 1, in the original's order, then the flag word.
pub fn block_reset<S: CarStore>(mem: &mut S, block: u32) {
    for group in 0..mem_at::RESET_GROUPS {
        let base = mem_at::reset_group_base(block, group);
        for offset in mem_at::RESET_WORDS {
            mem.set_u32(base.wrapping_add_signed(offset), 1);
        }
    }
    mem.set_u32(block + mem_at::RESET_FLAG, 1);
}
