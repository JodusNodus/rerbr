//! The quaternion helpers (`E46Quat`), on the solids' store (their operands may be a solid's words).

use rbr_physics::math::quat::Quat;
use rbr_physics::rigid_body::layout::{SolidView, Vec4};
use rbr_physics::rigid_body::store::RigidStore;

pub(crate) fn load_quat(s: &SolidView, at: u32) -> Quat {
    let v = s.row(at);
    Quat { x: v.x, y: v.y, z: v.z, w: v.w }
}

pub(crate) fn store_quat(s: &mut SolidView, at: u32, q: Quat) {
    s.store_row(at, Vec4 { x: q.x, y: q.y, z: q.z, w: q.w });
}
