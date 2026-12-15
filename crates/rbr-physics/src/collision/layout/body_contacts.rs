//! `CBody::VfD0` (0x4e1eb0) and `CBody::VfDC` (0x4e2850): the point, edge and pair contacts against another entity,
//! are `collision::body_contact`, generic over `CollisionStore`. Here are their frames.

pub use crate::collision::body_contact::{grid_contacts, pair_contacts};

/// The scratch frame of the point/edge walk (`VfD0`), addressed from its base `s`. Its two grids (at `+0x110` and
/// `+0x7c0`, 0x6b0 bytes each) and the slot walk's descriptors and centre are values of the walk.
pub struct GridWalkFrame {
    s: u32,
}

/// The point/edge walk's frame below its entry stack pointer `sp`.
pub fn grid_walk_frame(sp: u32) -> GridWalkFrame {
    GridWalkFrame { s: super::aligned(sp) - 0xe90 }
}

impl GridWalkFrame {
    /// The query slot's output words: the material (twice: the original passes it for two), the hit, the distance
    /// words `U` and `T`, and the normal.
    pub const MATERIAL: u32 = 0x1c;
    pub const HIT: u32 = 0x20;
    pub const NORMAL: u32 = 0x40;
    pub const U: u32 = 0x64;
    pub const T: u32 = 0x6c;
    /// The edge contact's midpoint (its w lane the stack's until its compose writes it).
    pub const EDGE_MID: u32 = 0x90;
    pub const AT: u32 = 0xc0;

    pub fn at(&self, offset: u32) -> u32 {
        self.s + offset
    }

    /// The entry stack pointer of a call with `words` words pushed below the frame.
    pub fn call_sp(&self, words: u32) -> u32 {
        self.s - 4 * words
    }
}

/// The scratch frame of the pair walk (`VfDC`), addressed from its base `s`.
pub struct PairWalkFrame {
    s: u32,
}

/// The pair walk's frame below its entry stack pointer `sp`.
pub fn pair_walk_frame(sp: u32) -> PairWalkFrame {
    PairWalkFrame { s: super::aligned(sp) - PairWalkFrame::SIZE }
}

impl PairWalkFrame {
    const SIZE: u32 = 0x14e0;
    pub const HIT: u32 = 0x50;
    pub const NORMAL: u32 = 0x70;
    pub const AT: u32 = 0xa0;
    /// This body's grid fetched through `b` and through `a`, and the other entity's copied grid.
    pub const GRID_B: u32 = 0xb0;
    pub const GRID_A: u32 = 0x760;
    pub const OTHER_GRID: u32 = 0xe10;

    pub fn at(&self, offset: u32) -> u32 {
        self.s + offset
    }

    /// The entry stack pointer of a call with `words` words pushed below the frame.
    pub fn call_sp(&self, words: u32) -> u32 {
        self.s - 4 * words
    }
}
