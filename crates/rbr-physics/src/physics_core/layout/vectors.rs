//! The calls of the force accumulate (`E46_Accum250`) and two of the body's words.

use crate::physics_core::math::Vec4;
use crate::rigid_body::layout::SolidWords;

/// The calls `E46_Accum250` (`CSolid::E43Vf60`) makes: the hook `S00` (vtable 0, when the log flag 0x4000 is set), the
/// base `CEntity::E43Vf60`, the point `S30` (vtable 0x30, given the out pointer the original pushes), the walk
/// `E43PairWalk::MB560` on the walker (the copy's row against the point, the original's output at `out`: the walked
/// row) and the accumulate `S70` (vtable 0x70, the scaled force).
pub trait AccumHost {
    fn hook(&mut self, body: u32);
    fn base(&mut self, body: u32);
    fn point(&mut self, body: u32, out: u32) -> u32;
    fn walk(&mut self, copy: Vec4, point: u32, out: u32) -> Vec4;
    fn accumulate(&mut self, body: u32, force: Vec4);
}

/// The word at `+0x1dc` (`CSolid::E43Vf80`), a solid's word (held or the image's). Cleared with the body's dirty flags;
/// its meaning is not known.
pub fn takes_part_word<W: SolidWords + ?Sized>(solids: &W, body: u32) -> u32 {
    solids.word(body + 0x1dc)
}

/// The word at `+0x1ec` (`CSolid::E43Vf8C`), a solid's word. Cleared with the body's dirty flags; its meaning is not
/// known.
pub fn end_step_word<W: SolidWords + ?Sized>(solids: &W, body: u32) -> u32 {
    solids.word(body + 0x1ec)
}

pub use crate::physics_core::accumulate::accumulate_forces;
