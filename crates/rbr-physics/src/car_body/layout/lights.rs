//! The light system's memory: the words of its flag block's reset and of the sub-block.

/// The words the reset sets to 1 in each group, relative to the group's base (the block + 0x20, which the next group
/// moves 8 bytes on), in the original's order; then the flag word.
pub const RESET_WORDS: [i32; 12] = [-4, 0, 0x1C, 0x20, 0x3C, 0x40, 0x5C, 0x60, 0x7C, 0x80, 0x9C, 0xA0];
pub const RESET_GROUPS: u32 = 4;
pub const RESET_BASE: u32 = 0x20;
pub const RESET_FLAG: u32 = 0xDC;

/// The base of reset group `group`: `RESET_BASE`, 8 bytes on per group.
pub fn reset_group_base(block: u32, group: u32) -> u32 {
    block + RESET_BASE + 8 * group
}

/// The sub-block's words: two integers and a float.
pub const SUB_BLOCK_FIRST: u32 = 0;
pub const SUB_BLOCK_SECOND: u32 = 4;
pub const SUB_BLOCK_WEIGHT: u32 = 8;
