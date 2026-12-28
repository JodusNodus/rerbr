//! The E33/E37/E38 vector helpers on memory (`E38Vec`, `E09Vec4`, `E21Vec3`, `E01Vec4`, `E37Vec16`, `E33Vec4`).

use crate::mem::Mem;

use crate::entities::layout::solid_words::SolidWords;
use crate::math::vec::Vec4;

/// E01Vec4::CopyFrom (0x43c5b0, thiscall on `dst`, `(src*)`, ret 4): the sixteen bytes at `src` go to `dst`, read whole
/// before the store (`movups`), so the two may overlap. Returns `dst`. On the solids' store: a solid's vector at times
/// (the mounted body's pose update).
pub fn vec4_copy_from<W: SolidWords + ?Sized>(mem: &mut W, dst: u32, src: u32) -> u32 {
    let words = mem.words::<4>(src);
    mem.set_words4(dst, words);
    dst
}

/// Two adjacent vectors used as a four-dimensional lower and upper bound.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec4Pair {
    pub lower: Vec4,
    pub upper: Vec4,
}

impl Vec4Pair {
    /// Loads a bound pair from game memory.
    pub fn load(mem: &Mem, at: u32) -> Self {
        Self { lower: Vec4::load(mem, at), upper: Vec4::load(mem, at + 16) }
    }
}
