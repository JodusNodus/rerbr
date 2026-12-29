//! Pure scalar math shared across the workspace: the reference CPU's `rsqrtss` (`rsqrt`) and `rcpss` (`rcp`), its
//! scalar SSE operations (`sse`), the CRT float-to-int (`ftol`), the x87 sine and cosine (`trig`), the sorted-table
//! segment search (`table`), and the absolute value, compare and sign forms (`abs_by_subtraction`, `le_or_unordered`,
//! `sign`). They follow the operation order; `notes/physics.md` "x87 and float rules" has the x87 and SSE model.
//! `smooth` and `smoothstep` are ours, for the rendering and the sound.

pub mod ftol;
pub mod rcp;
pub mod rsqrt;
pub mod sse;
pub mod table;
pub mod trig;

/// A 3x3 matrix, `m[row][col]`. It reads as the nine words `v[3 * row + col]`.
pub type Mat3 = [[f32; 3]; 3];

/// `|v|` formed by a compare and a subtraction: `v` when `v > 0`, else `0 - v`. So `-0.0` gives `+0.0` and a NaN takes
/// `0 - v`, unlike `f32::abs`, which clears the sign bit.
pub fn abs_by_subtraction(v: f32) -> f32 {
    if v > 0.0 {
        v
    } else {
        0.0 - v
    }
}

/// `a <= b` as the below-or-equal compare (`jbe`, or `ja` not taken) takes it: a NaN on either side counts as
/// less or equal.
pub fn le_or_unordered(a: f32, b: f32) -> bool {
    a.partial_cmp(&b) != Some(std::cmp::Ordering::Greater)
}

/// 1 above 0, -1 below 0, 0 otherwise: the sign the SSE compare gives (a NaN gives 0).
pub fn sign(v: f32) -> i32 {
    if v > 0.0 {
        1
    } else if 0.0 > v {
        -1
    } else {
        0
    }
}

/// 0 up to 0, 1 from 1 on, and between them `t`'s cubic that leaves and arrives flat.
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// [`smooth`] over `x` from `from` to `to` (falling where `to` is the lower).
pub fn smoothstep([from, to]: [f32; 2], x: f32) -> f32 {
    smooth((x - from) / (to - from))
}
