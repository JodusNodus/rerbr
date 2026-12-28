//! The collision mesh's memory: the mesh queries are `collision::mesh`, generic over `CollisionStore`; here are the
//! views and small copies they and the other layout files use.

use crate::math::vec::Vec3;
use crate::mem::Mem;
use crate::store::Raw;

use super::vec_ops::vec4_copy_from;
use crate::collision::contact_solver::MaterialPair;
use crate::collision::overlap::SatBox;

pub use crate::collision::mesh::{
    face_hit, mesh_ray_query, mesh_ray_worklist, mesh_test, node_walk, ray_seeds, seg_test, segment_hit, segment_sweep,
    segment_test,
};

/// Loads a separating-axis box: the centre at +0 and the half extents at +12.
pub fn load_sat_box<R: Raw + ?Sized>(mem: &R, at: u32) -> SatBox {
    let [x, y, z, hx, hy, hz] = mem.f32s(at);
    SatBox { center: Vec3 { x, y, z }, half_extent: Vec3 { x: hx, y: hy, z: hz } }
}

/// Loads the two tags and the weight that E38_004FB720 picks from. The table is at +0xac, or at +0x80 when bit 0x800 of
/// the flags word at +0xe4 is set.
pub fn load_material_pair<R: Raw + ?Sized>(mem: &R, object: u32) -> MaterialPair {
    let table = if mem.u32(object + 0xe4) & 0x800 == 0 { 0xac } else { 0x80 };
    MaterialPair {
        low: mem.u32(object + table),
        high: mem.u32(object + table + 4),
        weight: mem.f32(object + table + 8),
    }
}

/// The material manager that `Tag520940` is called on: the application's +0x24 pointer, plus 0x18.
pub fn material_manager<R: Raw + ?Sized>(mem: &R) -> u32 {
    crate::exe_view::keeper(mem) + 0x18
}

/// CCollisionMeshOpen::CopyBounds (0x4fb070), thiscall on the mesh with `(a, b)`: its lower bound (+0x70) is copied to
/// `a` and its upper bound (+0x80) to `b`, each by `vec4_copy_from`. Returns the second copy's eax, `b`.
pub fn mesh_copy_bounds(mem: &mut Mem, mesh: u32, a: u32, b: u32) -> u32 {
    vec4_copy_from(mem, a, mesh + 0x70);
    vec4_copy_from(mem, b, mesh + 0x80)
}
