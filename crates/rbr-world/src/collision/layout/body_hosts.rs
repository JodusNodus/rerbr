//! CBody accessors shared by the collision and contact paths.

use crate::collision::grid_copy::ContactEnd;
use crate::math::vec::Vec4;

/// Calls outside CBody::VfCC (0x4e1230): `E33Mat34::FetchX` (0x51b6c0) on a corner matrix: the corner (the original
/// writes it to `out` in the caller's frame, which is the call's placement). The worker is the identity object.
pub trait CornerHost {
    fn fetch_x(&mut self, end: ContactEnd, out: u32, worker: u32) -> Vec4;
}

/// Where `CBody::VfCC` (`aabb_pretest`) fetches its two corners in the scratch at `scratch`: the first, then the
/// second.
pub(in crate::collision) fn pretest_corners(scratch: u32) -> [u32; 2] {
    [scratch, scratch + 0x10]
}

/// Calls outside CBody::Vf40 (0x4e1120): its E33 state reset and E43 base walk. The host owns the memory it touches.
pub trait BodyResetHost {
    /// `CBody::CState::Unk44` (0x4e33e0) on the state at `state`.
    fn reset_state(&mut self, state: u32) -> u32;
    /// `CEntity::Vf40` (0x51a4b0) on the body.
    fn reset_entity(&mut self, body: u32) -> u32;
}
