//! Brake-wall query helpers from E33.

use crate::collision::grid_copy::ContactEnd;
use crate::math::vec::Vec4;

/// CBrakeWall::Vf88 (0x4e38e0) (name ours): the wall reports itself as available.
pub const fn is_available() -> u32 {
    1
}

/// CBrakeWall::Vf110 (0x4e3860) (name ours): the wall reports itself as active.
pub const fn is_active() -> u32 {
    1
}

pub use crate::collision::wall::{query_box, query_point};

/// CBrakeWall::AddCount (0x4e3810): relocate the relative pointers in a serialized wall quadtree using the data
/// block's base address as the delta, on the block's bytes (`image`, at address `base`) from the node at `node`.
pub fn add_count(image: &mut [u8], base: u32, node: u32, delta: u32) {
    let at = |a: u32| (a - base) as usize;
    let word = |image: &[u8], a: u32| u32::from_le_bytes(image[at(a)..at(a) + 4].try_into().expect("a word"));
    let mut current = node;
    let mut items = word(image, current + 0x10);
    loop {
        if items != 0 {
            let relative = word(image, current + 0x14);
            image[at(current + 0x14)..at(current + 0x14) + 4]
                .copy_from_slice(&relative.wrapping_add(delta).to_le_bytes());
            return;
        }
        let relative_child = word(image, current + 0x14);
        if relative_child == 0 {
            break;
        }
        let child = relative_child.wrapping_add(delta);
        image[at(current + 0x14)..at(current + 0x14) + 4].copy_from_slice(&child.to_le_bytes());
        add_count(image, base, child, delta);
        items = word(image, child + 0x28);
        current = child + 0x18;
    }
}

/// The calls `E34WallVf::VfCC` (0x4e42f0) makes: the wall's slot 12 (`Vf30`, its frame), `E33Mat34::FetchX`
/// (0x51b6c0, thiscall on a corner with `(out, frame)`) and `CBrakeWall::QueryBox` (0x4e3f10, thiscall on the wall
/// with `(bounds, collector)`), as values. The implementation holds the query's entry esp and places each call where
/// the original makes it.
pub trait WallQueryHost {
    fn frame(&mut self, wall: u32) -> u32;
    /// The corner's matrix row in `frame`'s coordinates.
    fn fetch_x(&mut self, end: ContactEnd, frame: u32) -> Vec4;
    /// The query of the box `[cx, cy, hx, hy]` against the wall's leaves.
    fn query_box(&mut self, wall: u32, bounds: [f32; 4], collector: u32) -> u32;
}

/// The call `CBrakeWall::VfF0` (0x4e3970) makes: the wall's slot 0xe8 (`VfE8`) with `(a, b, 0, out, 1)`, the first
/// two of the four vectors it fills at `out` on a hit (eax non-zero), the hit and the normal. In the original's
/// `and esp, -0x10` frame `CE36SubBlock::Init` clears a block at +0x2c (the third vector's lanes), then `VfE8` fills
/// the vectors at +0xc; nothing reads the block, the third and fourth vectors or the hit's `w` (a stack leftover:
/// `RESIDUE`).
pub trait WallSegmentHost<E = u32> {
    fn segment_hit(&mut self, wall: u32, a: E, b: E) -> Option<[Vec4; 2]>;
}

/// The original's call out of `E34WallVf::Raycast` (0x4e4570): the penetration signal's emit (0x4e4490, thiscall on
/// the signal manager's emit object, one stack word: the buffer).
pub trait RaycastCalls {
    /// `CMultiSignal1<const CSigCarBrakeWallPenetration&>::Emit` (0x4e4490) on `this`, with the 28-byte buffer, of
    /// which the emit reads the flags word (+0x18).
    fn emit_penetration(&mut self, this: u32, flags: u32);
}

/// The calls `CBrakeWall::VfE8` (0x4e3a10) makes: `E33Mat34::FetchX` (0x51b6c0) on each end point's matrix with the
/// identity worker, the row it fetches. The implementation holds the segment test's entry esp.
pub trait WallEndsHost<E = u32> {
    fn fetch_x(&mut self, end: E, worker: u32) -> Vec4;
}
