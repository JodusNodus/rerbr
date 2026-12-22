//! Pure math the physics ports share: scalar/x87/SSE primitives from `rbr_math::math`, plus the physics vector (`vec`)
//! and quaternion (`quat`) types whose game-memory loads and stores live in `crate::mem`.

pub mod quat;
pub mod vec;

pub use rbr_math::math::{abs_by_subtraction, ftol, le_or_unordered, rcp, rsqrt, sign, sse, table, trig, Mat3};
