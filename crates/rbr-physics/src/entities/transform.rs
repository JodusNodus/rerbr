//! The transform fetch: blocks copied, then walked through the frames of a node.

use super::walk::{Walk, Walker};

/// The `n` 16-byte blocks at `src` are copied to `dst`, block by block, then `RoutePairOneTwo` walks `receiver` against `o2`
/// with `dst` as its `a` and `n` as its `b`. Returns `dst`.
pub fn copy_blocks_and_walk_one_two<W: Walk>(w: &mut W, receiver: u32, o2: u32, src: u32, dst: u32, n: u32) -> u32 {
    copy_blocks_then(w, Walker::RoutePairOneTwo, receiver, o2, src, dst, n)
}

fn copy_blocks_then<W: Walk>(w: &mut W, walker: Walker, receiver: u32, o2: u32, src: u32, dst: u32, n: u32) -> u32 {
    for k in 0..n {
        w.copy_vec4(dst + 16 * k, src + 16 * k);
    }
    w.walk(walker, receiver, o2, dst, n);
    dst
}
