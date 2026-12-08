//! Brake-wall query helpers from E33.

use crate::math::vec::Vec4;
use crate::mem::Mem;

/// CBrakeWall::Vf88 (0x4e38e0) (name ours): the wall reports itself as available.
pub const fn is_available() -> u32 {
    1
}

/// CBrakeWall::Vf110 (0x4e3860) (name ours): the wall reports itself as active.
pub const fn is_active() -> u32 {
    1
}

pub use crate::collision::wall::{query_box, query_point, query_xy_box};

/// CBrakeWall::AddCount (0x4e3810): relocate the relative pointers in a
/// serialized wall quadtree using the data block's base address as the delta.
pub fn add_count(mem: &mut Mem, wall: u32, node: u32, delta: u32) {
    let _ = wall;
    let mut current = node;
    let mut items = mem.u32(current + 0x10);
    loop {
        if items != 0 {
            let relative = mem.u32(current + 0x14);
            mem.set_u32(current + 0x14, relative.wrapping_add(delta));
            return;
        }
        let relative_child = mem.u32(current + 0x14);
        if relative_child == 0 {
            break;
        }
        let child = relative_child.wrapping_add(delta);
        mem.set_u32(current + 0x14, child);
        add_count(mem, wall, child, delta);
        items = mem.u32(child + 0x28);
        current = child + 0x18;
    }
}

/// The calls `E34WallVf::VfCC` (0x4e42f0) makes: the wall's slot 12 (`Vf30`, its frame), `E33Mat34::FetchX`
/// (0x51b6c0, thiscall on a corner with `(out, frame)`) and `CBrakeWall::QueryBox` (0x4e3f10, thiscall on the wall
/// with `(bounds, collector)`). The implementation holds the query's entry esp and places the frame lookup where it
/// was; the fetches and the box query run at the original's stack pointer.
///
/// `fetch_x` is the corner's matrix row in the frame's coordinates; `query_box` takes the queried box as a value.
pub trait WallQueryHost {
    fn frame(&mut self, wall: u32) -> u32;
    fn fetch_x(&mut self, matrix: u32, frame: u32) -> Vec4;
    fn query_box(&mut self, wall: u32, bounds: Vec4, collector: u32) -> u32;
}

/// The call `CBrakeWall::VfF0` (0x4e3970) makes: the wall's slot 0xe8 (`VfE8`) with `(a, b)`, which answers the
/// four vectors on a hit. The implementation holds `VfF0`'s entry esp for the sub-block init and places the call
/// where it was.
pub trait WallSegmentHost {
    fn segment_hit(&mut self, wall: u32, a: u32, b: u32) -> Option<[Vec4; 4]>;
}

/// The original's call out of `E34WallVf::Raycast` (0x4e4570): the penetration signal's emit (0x4e4490, thiscall on
/// the signal manager's emit object, one stack word: the buffer).
pub trait RaycastCalls {
    /// `CMultiSignal1<const CSigCarBrakeWallPenetration&>::Emit` (0x4e4490) on `this`, with the 28-byte buffer at
    /// `out`.
    fn emit_penetration(&mut self, this: u32, out: u32);
}

/// The calls `CBrakeWall::VfE8` (0x4e3a10) makes: `E33Mat34::FetchX` (0x51b6c0) on each end point's matrix,
/// with the identity worker. The implementation holds the segment test's entry esp and places each fetch where it
/// was. Each fetch is the end's matrix row.
pub trait WallEndsHost {
    fn fetch_x(&mut self, matrix: u32, worker: u32) -> Vec4;
}
