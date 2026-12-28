//! The car body's point shift: the body's base subtracted from or added to each point (lanes 0 to 2; lane 3 is not
//! written).

use crate::math::vec::{Vec3, Vec4};

/// `base` subtracted from (`sub`) or added to each point's `x, y, z`; `w` is left.
pub fn shift_points(base: Vec3, points: &mut [Vec4], sub: bool) {
    let apply = |a: f32, b: f32| if sub { a - b } else { a + b };
    for p in points.iter_mut() {
        p.x = apply(p.x, base.x);
        p.y = apply(p.y, base.y);
        p.z = apply(p.z, base.z);
    }
}
