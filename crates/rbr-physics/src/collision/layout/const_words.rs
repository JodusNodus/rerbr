//! The collision's boot-built words a step reads and no held block covers ([`crate::store::const_blocks`]): the
//! collect object's extents. (NGP's collision system copies and the wall's root node are stage blocks,
//! `crate::stage::blocks`.)

use std::ops::Range;

/// The collect object's entry box (`exe_view::COLLECT_OBJECT + 0x10`) and its extents (`+0x20`, three floats): the
/// boot writes them (the rest of the frame is the exe's file data).
const COLLECT_EXTENTS: Range<u32> = crate::exe_view::COLLECT_OBJECT + 0x30..crate::exe_view::COLLECT_OBJECT + 0x3c;

/// The ranges: the collect object's extents.
pub fn const_ranges() -> Vec<(Range<u32>, &'static str)> {
    vec![(COLLECT_EXTENTS, "collect object extents")]
}
