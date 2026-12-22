//! Two small helpers the light system and the damage tables use: a normalised cross product and the pick of a surface
//! pair by blend weight.

pub use rbr_world::math::vec::cross_normalized;

/// Two surface ids and the blend weight between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceBlend {
    pub first: i32,
    pub second: i32,
    pub weight: f32,
}

/// The first surface when the weight is below 0.5, else the second. An unordered weight (NaN) gives the second, as the
/// original's compare-and-branch does.
pub fn dominant_surface(blend: SurfaceBlend) -> i32 {
    if blend.weight < 0.5 {
        blend.first
    } else {
        blend.second
    }
}
