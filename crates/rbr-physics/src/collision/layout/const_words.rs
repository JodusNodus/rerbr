//! The collision's boot-built words a step reads and no held block covers ([`crate::store::const_blocks`]): NGP's
//! three copies of the stage's collision system (the car probe's and the queries' system), the wall manager's wall
//! tree where it lies outside the `.col` image the stage blocks hold, and the collect object's extents.

use std::ops::Range;

use crate::mem::Mem;
use crate::store::defs::Blocks;

/// A wall tree node: its box (`+0`), item count (`+0x10`) and link (`+0x14`, its two children or its leaf's faces); a
/// wall's root node is at `+0x64` and a leaf face is 0x12 bytes.
const WALL_ROOT: u32 = 0x64;
const NODE_SIZE: u32 = 0x18;
const NODE_ITEMS: u32 = 0x10;
const NODE_LINK: u32 = 0x14;
const FACE_SIZE: u32 = 0x12;
/// The collect object's entry box (`exe_view::COLLECT_OBJECT + 0x10`) and its extents (`+0x20`, three floats): the
/// boot writes them (the rest of the frame is the exe's file data).
const COLLECT_EXTENTS: Range<u32> = crate::exe_view::COLLECT_OBJECT + 0x30..crate::exe_view::COLLECT_OBJECT + 0x3c;

/// The ranges: the system copies (`systems`, each `system_size` bytes), the tree of the wall at `wall` outside
/// `held`, and the collect object's extents.
pub fn const_ranges(
    mem: &Mem,
    systems: &[u32],
    system_size: u32,
    wall: u32,
    held: &Blocks,
) -> Vec<(Range<u32>, &'static str)> {
    let mut ranges: Vec<_> =
        systems.iter().filter(|&&s| s != 0).map(|&s| (s..s + system_size, "NGP collision system copy")).collect();
    let mut push = |range: Range<u32>, name| {
        if !held.owns(range.start, (range.end - range.start) as usize) {
            ranges.push((range, name));
        }
    };
    if wall != 0 {
        let mut stack = vec![wall + WALL_ROOT];
        while let Some(node) = stack.pop() {
            push(node..node + NODE_SIZE, "wall tree node");
            let (items, link) = (mem.u32(node + NODE_ITEMS), mem.u32(node + NODE_LINK));
            match (items, link) {
                (_, 0) => {}
                (0, link) => stack.extend([link, link + NODE_SIZE]),
                (items, link) => push(link..link + items * FACE_SIZE, "wall tree leaf faces"),
            }
        }
    }
    ranges.push((COLLECT_EXTENTS, "collect object extents"));
    ranges
}
