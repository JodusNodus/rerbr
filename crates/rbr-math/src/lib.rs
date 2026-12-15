//! Bit-exact x87/SSE math and car collision-mesh transforms shared across the workspace without dragging in the full
//! physics simulation (`rbr-physics`).

// The ports follow the asm's comparisons, so a NaN takes the same branch as in the original: `!(a > b)` is not
// `a <= b`, and `f32::clamp` would change NaN results. Constants keep the exe's exact bit patterns.
#![allow(
    clippy::neg_cmp_op_on_partial_ord,
    clippy::manual_clamp,
    clippy::excessive_precision,
    clippy::too_many_arguments
)]

pub mod car_grids;
pub mod fpu;
pub mod math;
