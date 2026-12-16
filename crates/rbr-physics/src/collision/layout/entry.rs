//! The collision entry's memory (E36): its accessors and initializer, the collect's transforms and frame.

pub use crate::collision::entry::{collect, CollectHost};

/// The collect's transforms through the receiver the body's slot 12 answers: the compose (`ComposeA`, 0x51b4c0) for
/// the entry's centre and the shapes' positions, and the pair walk (`E43PairWalk::MB560`, 0x51b560) for the axes.
pub const COMPOSE: u32 = 0x51B4C0;
pub const PAIR_WALK: u32 = 0x51B560;

/// The collect's frame words at `frame` that name its compose outputs (range ids only: the composes return their
/// rows): the cells' slot and, in the box input's words, the three axes' placements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollectFrame {
    pub cells: u32,
    pub axes: [u32; 3],
}

pub fn collect_frame(frame: u32) -> CollectFrame {
    let box_input = frame.wrapping_add(0x50);
    CollectFrame { cells: frame.wrapping_add(0x40), axes: [box_input + 0x20, box_input + 0x30, box_input + 0x40] }
}
