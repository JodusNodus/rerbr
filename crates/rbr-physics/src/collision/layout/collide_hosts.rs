//! The host calls of the body-contact walks (`grid_contacts`, `pair_contacts`).

use crate::collision::grid_contact::ContactKind;
use crate::collision::grid_copy::{ContactEnd, GridCopy};
use crate::collision::grid_edge::EdgeEdgeHit;
use crate::math::vec::{Vec3, Vec4};

/// Calls out of CBody::VfD0 (0x4e1eb0). The ones taking `sp` are entered there (the matrix ops, the contact query,
/// the grid copy and the events); the implementation places `collide_init` (VfD0 only, at its grid walk's
/// `call_sp(4)`), `grid_active` and `active` (VfD0 only, `call_sp(1)`), and `second_transform` (VfDC only, at its
/// pair walk's `call_sp(1)`) from the binding's entry esp; the rest run at their own placement.
/// The vectors they take and return are values; the ones the original's callees take by address are staged by the
/// implementation in VfD0's frame. The slot calls are on the entity's vtable.
pub trait GridContactHost {
    /// `E38RaySeeds` (0x4f6550) on a grid in the frame.
    fn ray_seeds(&mut self, grid: u32);
    /// `E38RayClear` (0x4f6740) on a grid in the frame.
    fn ray_clear(&mut self, grid: u32);
    /// `E33Mat34::CollideInit` (0x51bd30), thiscall on the other entity with `(body, 0, list)`: eax. VfD0's
    /// grid walk only; the implementation places it at its `call_sp(4)`.
    fn collide_init(&mut self, other: u32, body: u32, list: u32) -> u32;
    /// Slot 0x30 (`CEntity::Vf30`), thiscall on an entity: its transform.
    fn transform(&mut self, entity: u32) -> u32;
    /// Slot 0x110 (`CBody::Vf110` for a body), thiscall on an entity: eax, non-zero when its grid is active.
    /// VfD0's grid walk only; the implementation places it at its `call_sp(1)`.
    fn grid_active(&mut self, entity: u32) -> u32;
    /// Slot 0x118 (`CBody::Vf118` for a body): its grid. The step dispatches it on the entity's kind,
    /// without the call.
    fn grid(&mut self, entity: u32) -> u32;
    /// Slot 0x80 (`E43Vf80`), thiscall on an entity: eax. VfD0's grid walk only; the implementation places it
    /// at its `call_sp(1)`.
    fn active(&mut self, entity: u32) -> u32;
    /// Slot 0xf0, thiscall on the other entity with the descriptors `[a, b]` (and the frame's output words): the
    /// contact's hit and normal, or `None` for no contact.
    fn contact_query(&mut self, sp: u32, entity: u32, descs: [ContactEnd; 2]) -> Option<[Vec4; 2]>;
    /// Slot 1 (`Append`), thiscall on the event list with the event.
    fn append(&mut self, list: u32, event: u32);
    /// `E33Mat34::FetchY` (0x51b780), thiscall on `matrix` with `(out, transform)`.
    fn fetch_y(&mut self, sp: u32, matrix: u32, out: u32, transform: u32);
    /// `ComposeA` (0x51b4c0), thiscall on `transform` with `(point, other, out)`: the composed row (`out` is its
    /// placement).
    fn compose(&mut self, transform: u32, point: Vec4, other: u32, out: u32) -> Vec4;
    /// `ComposeB` (0x51b600), thiscall on `transform` with `(point, other, out)`; name ours, by use (the walks pass
    /// normals).
    fn compose_normal(&mut self, transform: u32, point: Vec4, other: u32, out: u32) -> Vec4;
    /// `E37GridOps::M6610` (0x4f6610), thiscall on the frame's grid with `(src, a, b)`.
    fn grid_copy(&mut self, sp: u32, grid: u32, src: u32, a: u32, b: u32);
    /// `E38RaySeeds` (0x4f6550) on a grid of the point/edge walk's frame, which the walk holds as a value.
    fn seeded(&mut self);
    /// `E38RayClear` (0x4f6740) on a grid of the point/edge walk's frame.
    fn cleared(&mut self);
    /// `E33Mat34::FetchY` (0x51b780), thiscall on `matrix` with `(out, transform)`: the grid it fills as a value.
    fn fetch_grid(&mut self, sp: u32, matrix: u32, transform: u32) -> GridCopy;
    /// `E37GridOps::M6610` (0x4f6610), thiscall on a grid of the frame with `(src, a, b)`: the copy as a value.
    fn copy_grid(&mut self, sp: u32, src: u32, a: u32, b: u32) -> GridCopy;
    /// `E37GridOps::EdgeEdge` (0x4f8280) on the walk's grid with `(from, to, hit, t, normal, material)`: the hit, or
    /// `None` for a miss. A hit leaves the grid's hit bytes.
    fn edge_edge(&mut self, grid: &mut GridCopy, from: Vec4, to: Vec3) -> Option<EdgeEdgeHit>;
    /// `E01Vec4::Normalize` (0x43c6a0), thiscall on the vector: all four lanes.
    fn normalize(&mut self, vector: Vec4) -> Vec4;
    /// `E21Vec3::Add` (0x4a19e0), thiscall on `a` with `(out, b)`: `b + a` on x, y and z, w the stale word.
    fn add(&mut self, a: Vec4, b: Vec4) -> Vec4;
    /// `E09Vec4::Sub` (0x465da0), thiscall on `a` with `(out, b)`: `a - b` on x, y and z, w the stale word.
    fn sub(&mut self, a: Vec4, b: Vec4) -> Vec4;
    /// `E33MakeEvent` (0x4e0d00), cdecl `(kind, hit, 0, body, other, at, &g_8ef7e0, normal, 0)`: the event. The
    /// vectors are staged in the frame (`at` in the point walk's or the edge walk's slot, by `kind`).
    #[allow(clippy::too_many_arguments)]
    fn make_event(
        &mut self,
        sp: u32,
        kind: ContactKind,
        hit: Vec4,
        body: u32,
        other: u32,
        at: Vec4,
        normal: Vec4,
    ) -> u32;
    /// `CColGrid::SampleB` (0x4e0950), thiscall on the walk's grid with `(index, out_a, out_b)`.
    fn vertex_sample(&mut self, grid: &GridCopy, index: u32, out_a: u32, out_b: u32);
    /// `CColGrid::SampleA` (0x4e0840), thiscall on the walk's grid with `(index, t, out_a, out_b)`.
    fn edge_sample(&mut self, grid: &GridCopy, index: u32, t: f32, out_a: u32, out_b: u32);
}

/// The calls CBody::VfDC (0x4e2850) makes beyond VfD0's, each entered at `sp` as the original's.
pub trait PairContactHost: GridContactHost {
    /// Slot 0x34 (`Vf34`), thiscall on an entity: its second transform. VfDC's pair walk only; the
    /// implementation places it at its `call_sp(1)`.
    fn second_transform(&mut self, entity: u32) -> u32;
    /// `E37GridOps::EdgePair` (0x4f8560), thiscall on the frame's grid with the two edges' ends: `t` (always written)
    /// and, on a hit, the hit and the normal.
    fn edge_pair(&mut self, grid: u32, ends: [Vec4; 4]) -> (f32, Option<[Vec4; 2]>);
    /// `E33MakeEvent` (0x4e0d00), cdecl `(1, hit, t, body, other, at, &g_8ef7e0, normal, 0)`: the event. `t` is the
    /// word EdgePair left; the vectors are staged in the frame.
    #[allow(clippy::too_many_arguments)]
    fn pair_event(&mut self, sp: u32, hit: Vec4, t: u32, body: u32, other: u32, at: Vec4, normal: Vec4) -> u32;
}
