//! The vector helpers the collision code calls (`E01Vec4`, `E09Vec4`, `E21Vec3`, `E33Vec4`, `CFloat3`).

use crate::collision::layout::{self};
use crate::mem::Mem;
use crate::rigid_body::layout::SolidWords;

use crate::step::rigid_body::with_solids;
use crate::step::Host;

/// `E01Vec4::CopyFrom` of `src` to `dst` as a call makes it, its eax (`dst`), counted as a run ([`Host::ran_direct`]):
/// its binding makes no call and reads nothing of the stack but its argument, and its callers read none of the call's
/// words (residue audit, notes/physics.md "Store seam").
pub(crate) fn copy_vec4(host: &dyn Host, mem: &mut Mem, dst: u32, src: u32) -> u32 {
    host.ran_direct();
    with_solids(host, mem, |s| layout::vec4_copy_from(s, dst, src))
}

/// [`copy_vec4`] whose destination is a value: the 16 bytes at `src`, counted as the copy's run.
pub(crate) fn copy_vec4_of(host: &dyn Host, mem: &mut Mem, src: u32) -> crate::math::vec::Vec4 {
    host.ran_direct();
    let [x, y, z, w] = with_solids(host, mem, |s| s.words::<4>(src)).map(f32::from_bits);
    crate::math::vec::Vec4 { x, y, z, w }
}

/// [`copy_vec4`] of a vector already in hand (the source's words as the caller holds them).
pub(crate) fn copy_vec4_value(host: &dyn Host, mem: &mut Mem, dst: u32, value: crate::math::vec::Vec4) {
    host.ran_direct();
    with_solids(host, mem, |s| s.set_words4(dst, [value.x, value.y, value.z, value.w].map(f32::to_bits)));
}
