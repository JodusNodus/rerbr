//! The E33/E37/E38 vector helpers on memory (`E38Vec`, `E09Vec4`, `E21Vec3`, `E01Vec4`, `E37Vec16`, `E33Vec4`).

use crate::math::vec::Vec3;
use crate::mem::Mem;

use crate::math::vec::Vec4;
use crate::rigid_body::layout::SolidWords;

/// E09Vec4::Sub (0x465da0, thiscall on `a` with `(out, b)`, ret 8): `out = a - b` on x, y and z (`subss`, all read
/// before `out` is written), w the stale scratch word `w` (`stale_lane`). Returns `out`.
pub fn vec4_sub_stale(mem: &mut Mem, a: u32, out: u32, b: u32, w: u32) -> u32 {
    (Vec3::load(mem, a) - Vec3::load(mem, b)).store(mem, out);
    mem.set_u32(out + 0xc, w);
    out
}

/// E21Vec3::Add (0x4a19e0, thiscall on `a` with `(out, b)`, ret 8): `out = b + a` on x, y and z (`addss` into `b`'s
/// lane), w the stale scratch word `w` (`stale_lane`). Returns `out`.
pub fn vec3_add_stale(mem: &mut Mem, a: u32, out: u32, b: u32, w: u32) -> u32 {
    (Vec3::load(mem, b) + Vec3::load(mem, a)).store(mem, out);
    mem.set_u32(out + 0xc, w);
    out
}

/// E01Vec4::Normalize (0x43c6a0): the vector at `this` scaled in place by `Vec4::normalize`, all four lanes. Returns
/// `this`.
pub fn vec4_normalize(mem: &mut Mem, this: u32) -> u32 {
    Vec4::load(mem, this).normalize().store(mem, this);
    this
}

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

/// `E33Vec4::MinMaxA(src, lo, hi)` (0x4e0ae0) (name ours) on the pair at `this`: the union of two bounds.
/// `E33Vec4::Min` of the lower vectors to `lo`, then
/// `E33Vec4::Max` of the upper ones (+0x10) to `hi`, read after the first store as the two calls do. Returns `hi`, the
/// second call's eax.
pub fn bounds_union(mem: &mut Mem, this: u32, src: u32, lo: u32, hi: u32) -> u32 {
    Vec4::load(mem, this).min_lanes(Vec4::load(mem, src)).store(mem, lo);
    Vec4::load(mem, this + 0x10).max_lanes(Vec4::load(mem, src + 0x10)).store(mem, hi);
    hi
}

/// E33Vec4::Scaled (0x4e0700): stores the input vector times `scale` at `output`. `this` is the input and the scale is
/// the second stack word, after the output pointer. Either vector may be a solid's (`CFloat3::Scale` on the hinged
/// body's angular velocity): `solids` resolves a held one.
pub fn scaled<W: SolidWords + ?Sized>(solids: &mut W, input: u32, output: u32, scale: f32) {
    let v = Vec4::from(solids.words::<4>(input).map(f32::from_bits)).scale(scale);
    solids.set_words4(output, [v.x, v.y, v.z, v.w].map(f32::to_bits));
}

impl Vec4Pair {
    /// Loads a bound pair from game memory.
    pub fn load(mem: &Mem, at: u32) -> Self {
        Self { lower: Vec4::load(mem, at), upper: Vec4::load(mem, at + 16) }
    }

    /// Stores a bound pair to game memory.
    pub fn store(self, mem: &mut Mem, at: u32) {
        self.lower.store(mem, at);
        self.upper.store(mem, at + 16);
    }
}
