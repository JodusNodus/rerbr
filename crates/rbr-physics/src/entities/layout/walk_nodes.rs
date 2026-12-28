//! The walked nodes (`E43PairWalk`): the node and pair words, the copies the walks make, the name list and the
//! virtual-slot targets.

use super::construct::OLD_FRAME;
pub use crate::physics_core::layout::vtable_target;

/// `E43PairWalk::MFc00` (0x519c00): the node itself (`return this`).
pub fn node_of(this: u32) -> u32 {
    this
}

/// `E43PairWalk::MFc10` (0x519c10): the node's old frame.
pub fn old_frame_of(this: u32) -> u32 {
    this + OLD_FRAME
}

/// The contact grids' stride (`CColGrid`, 0x6b0 bytes) and the two box tables the grid hooks get: the first pass's (+0x40)
/// and the second's (+0x220).
pub const GRID_STRIDE: u32 = 0x6B0;
pub const GRID_FIRST_BOXES: u32 = 0x40;
pub const GRID_SECOND_BOXES: u32 = 0x220;
