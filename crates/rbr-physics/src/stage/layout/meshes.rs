//! The collision meshes: the water mesh array, `CCollisionMeshOpen` and `CCollisionMeshWater`, and
//! `LoadCollisionMeshes` with its placement and shape records.

use rbr_formats::trk;

use super::files::{NoParent, StageHost};
use super::images::MESH_RECORD;
use super::{MESH_COUNT, MESH_SLOTS};
use crate::collision::layout::{
    alloc_collision_id, cell_link_at, col_grid_bytes, mesh_grid, move_to_cell, unlink, Vec4,
};
use crate::collision::mesh_grid::MeshDesc;
use crate::entities::layout::{construct_entity, BootEntity, EntityArgs, HeldMesh, HeldWorld, World};
use crate::mem::Mem;
use crate::physics_core::layout::Filing;
use crate::physics_core::layout::{self as physics, setup};
use crate::rigid_body::layout::HALF;
use crate::stage::{self, Placement};

/// `CCollisionMeshOpen` (vtable 0x7395e4) and `CCollisionMeshWater` (0xc0 bytes, vtable 0x73974c): the bounds, the
/// cell link (next, previous, owner), the self word, the record and the four words after it.
const WATER_SIZE: u32 = 0xC0;
const OPEN_VTABLE: u32 = 0x0073_95E4;
const WATER_VTABLE: u32 = 0x0073_974C;
const LOW: u32 = 0x70;
const HIGH: u32 = 0x80;
const LINK: u32 = 0x90;
const SELF: u32 = 0x9C;
const RECORD: u32 = 0xA0;
const LEVEL: u32 = 0xB0;

/// An entity's parent (`CEntity+0x44`), and its link in the physics state's list (`+0x10`: next, previous, the list),
/// whose count is the list's `+8`.
const PARENT: u32 = 0x44;
const ENTITY_LINK: u32 = 0x10;
const ENTITY_LIST: u32 = 0x18;
const LIST_COUNT: u32 = 0x8;

/// A collision-mesh descriptor (`CSigCollisionMesh`): the id, flags, name, vertex and face counts and arrays, the
/// shape record and the material byte.
const DESC_SIZE: u32 = 0x34;
const DESC_FLAGS: u32 = 0x4;
const DESC_NAME: u32 = 0x8;
const DESC_VERTEX_COUNT: u32 = 0xC;
const DESC_FACE_COUNT: u32 = 0xE;
const DESC_VERTICES: u32 = 0x10;
const DESC_FACES: u32 = 0x14;
const DESC_SHAPE: u32 = 0x2C;
const DESC_MATERIAL: u32 = 0x30;

/// The exe's 1.0 (`CtorWater`'s `+0xb8`) and the x87 half `Vf15CW` multiplies by.
const ONE: u32 = 0x0079_5E14;

/// `E38_004FAFA0` (0x4fafa0) on the mesh array: each mesh leaves its physics-state list and is deleted; the count
/// becomes 0.
pub fn clear_meshes(mem: &mut Mem, host: &mut impl StageHost, array: u32) {
    for i in 0..MESH_SLOTS {
        let mesh = mem.u32(array + 4 * i);
        if mesh == 0 {
            continue;
        }
        let list = mem.u32(mesh + ENTITY_LIST);
        if list != 0 {
            mem.set_u32(list + LIST_COUNT, mem.u32(list + LIST_COUNT).wrapping_sub(1));
            unlink(mem, mesh + ENTITY_LINK);
        }
        let mesh = mem.u32(array + 4 * i);
        if mesh != 0 {
            host.delete(mem, mesh);
        }
        mem.set_u32(array + 4 * i, 0);
    }
    mem.set_u32(array + MESH_COUNT, 0);
}

/// `E38Ops::M_B220` (0x4fb220) on the mesh array: a water mesh for each of the `n` records at `records`, while the
/// array has room, each filed (its slot 87, `Vf15CW`) as it is added.
pub fn add_meshes(mem: &mut Mem, host: &mut impl StageHost, array: u32, n: u32, records: u32) {
    for i in 0..n {
        let count = mem.u32(array + MESH_COUNT);
        if count >= MESH_SLOTS {
            return;
        }
        let at = host.alloc(mem, WATER_SIZE);
        if at != 0 {
            let mesh = construct_water(mem, at, records + i * MESH_RECORD);
            host.built_entity(BootEntity::world(at, World::Mesh, 0x301, 0, HeldWorld::Mesh(mesh)));
        }
        mem.set_u32(array + 4 * count, at);
        attach_water(mem, host, mem.u32(array + 4 * count));
        mem.set_u32(array + MESH_COUNT, count + 1);
    }
}

/// `CCollisionMeshOpen::CtorOpen(flags)` (0x4fb010) at `at`: the entity (options `flags | 0x100`), a cleared link
/// and bounds, and the self word.
pub fn construct_open(mem: &mut Mem, at: u32, flags: u32) {
    let args = EntityArgs { definition: 0, sort_key: 0, parent: 0, options: flags | 0x100 };
    construct_entity(mem, at, &args, &mut NoParent);
    mem.set_u32(at, OPEN_VTABLE);
    mem.set_u32(at + LINK + 4, 0);
    mem.set_u32(at + LINK, 0);
    mem.set_u32(at + LINK + 8, 0);
    mem.set_u32(at + SELF, at);
    Vec4::default().store(mem, at + LOW);
    Vec4::default().store(mem, at + HIGH);
}

/// `CCollisionMeshWater::CtorWater(record)` (0x4fb110) at `at`: the open mesh (flags 0x200), the record, the corners'
/// bounds and the four words after the record (`+0xb8` is the exe's 1.0).
pub fn construct_water(mem: &mut Mem, at: u32, record: u32) -> HeldMesh {
    construct_open(mem, at, 0x200);
    mem.set_u32(at, WATER_VTABLE);
    mem.set_u32(at + RECORD, record);
    let corners = std::array::from_fn(|i| Vec4::load(mem, record + 0x10 * i as u32));
    let (low, high, level) = stage::water_box(corners);
    low.store(mem, at + LOW);
    high.store(mem, at + HIGH);
    mem.set_f32(at + LEVEL, 0.0);
    mem.set_f32(at + LEVEL + 4, 0.0);
    mem.set_u32(at + LEVEL + 8, mem.u32(ONE));
    mem.set_f32(at + LEVEL + 0xc, level);
    let words = |v: Vec4| [v.x, v.y, v.z, v.w].map(f32::to_bits);
    let tags = [0.0f32.to_bits(), 0.0f32.to_bits(), mem.u32(at + LEVEL + 8), level.to_bits()];
    HeldMesh { lower: words(low), upper: words(high), vertices: record, tags }
}

/// `CCollisionMeshWater::Vf15CW` (0x4faf00) on `water`: its link goes to the head of the grid cell under its centre
/// (`CCellGrid::LookupTwin`, 0x4e03b0, leaving its old cell first), then it is filed with the physics state, and
/// `CEntity::E43Vf94` (0x519a80) runs.
pub fn attach_water(mem: &mut Mem, host: &mut impl StageHost, water: u32) {
    let (x, y) = stage::water_centre(Vec4::load(mem, water + LOW), Vec4::load(mem, water + HIGH), mem.f32(HALF));
    let cell = cell_link_at(host, mem, physics::cell_grid(mem), x, y);
    move_to_cell(mem, water + LINK, cell);
    file_with_state(mem, water, WATER_FILING);
    if mem.u32(water + PARENT) == 0 {
        let physics = physics::physics(mem);
        setup::relink_wall(mem, &mut physics::Filer(WATER_FILING), physics, water);
    }
}

/// How `CState::RegWall` (0x5263d0) files the wall and the waters: the wall's slot 0x88 is `CBrakeWall::Vf88`
/// (0x4e38e0, 1); the rest of the wall's and the water's are `CEntity`'s (0x519a50, 0x519a20, 0x519a40: 0).
pub(super) const WALL_FILING: Filing = (false, false, true);
const WATER_FILING: Filing = (false, false, false);

/// `CPhysics::RegWall` (0x526470) on `[0x1659b70]`: `CState::RegWall` on its state, which files `entity` in the list
/// `filing` picks.
pub(super) fn file_with_state(mem: &mut Mem, entity: u32, filing: Filing) {
    let state = physics::state_of(mem, physics::physics(mem));
    physics::push_item(mem, physics::entity_list(state, filing.0, filing.1, filing.2), entity);
}

/// `CPC_TrackLoaderDaemon::LoadCollisionMeshes` (0x46e300): per mesh a zeroed descriptor with the mesh's name (a copy,
/// `_strdup`), material byte, shape record (a box, 0x50 bytes, or a sphere, 0x20), vertices (16 bytes apart, `w`
/// unset) and faces (the tag in byte 3, each index word's low byte in bytes 0-2, bytes 4-6 unset). A static mesh
/// takes the next free collision id, its grid is built (`CSigCollisionMesh`, whose receiver is
/// `E37SigFactory720`) and its placements are emitted as they are read; a dynamic mesh's placements name its
/// descriptor and are emitted after the last mesh with their values `(0, 0, 0, 1)`. Each descriptor goes on the
/// track state's list.
pub fn load_collision_meshes(mem: &mut Mem, host: &mut impl StageHost, data: &trk::CollisionMeshData) {
    if !host.send_shape_collision_meshes() {
        return;
    }
    let mut id = alloc_collision_id(mem);
    let mut dynamic = Vec::new();
    for mesh in &data.meshes {
        let desc = host.alloc(mem, DESC_SIZE);
        mem.map(desc, &[0; DESC_SIZE as usize]);
        host.keep_mesh_name(&mesh.name);
        let name = host.alloc(mem, mesh.name.len() as u32 + 1);
        mem.map(name, &[&mesh.name[..], &[0]].concat());
        mem.set_u32(desc + DESC_NAME, name);
        mem.set_u8(desc + DESC_MATERIAL, mesh.unknown_byte);
        if mesh.is_static() {
            mem.set_u32(desc, id);
        }
        store_shape(mem, host, desc, &mesh.shape);
        let vertex_count = mesh.vertex_count_word as u16;
        mem.map(desc + DESC_VERTEX_COUNT, &vertex_count.to_le_bytes());
        let vertices = host.alloc(mem, u32::from(vertex_count) << 4);
        mem.set_u32(desc + DESC_VERTICES, vertices);
        for (at, v) in (vertices..).step_by(0x10).zip(&mesh.vertices) {
            store_xyz(mem, at, v);
        }
        let face_count = mesh.face_count_word as u16;
        mem.map(desc + DESC_FACE_COUNT, &face_count.to_le_bytes());
        let faces = host.alloc(mem, u32::from(face_count) * 7);
        mem.set_u32(desc + DESC_FACES, faces);
        let face_rows = face_rows(&mem.read(faces, usize::from(face_count) * 7), &mesh.faces);
        host.hold(mem, faces, face_rows.as_flattened(), "grid faces");
        if mesh.is_static() {
            let rows = |d: &MeshDesc| {
                let xyz = |v: &trk::Vec3| Vec4 { x: v.x, y: v.y, z: v.z, w: 0.0 };
                let mut vertices: Vec<_> = mesh.vertices.iter().map(xyz).collect();
                vertices.resize(usize::from(d.vertex_count as u8), Vec4::default());
                (vertices, face_rows.clone())
            };
            if let Some((at, grid)) = mesh_grid(mem, desc, |_, d| rows(d)) {
                host.hold(mem, at, &col_grid_bytes(&grid), "collision grid");
            }
        }
        let collision = if mesh.is_static() { id } else { desc };
        for object in &mesh.objects {
            let mut placement = stage::placement(mesh, object, collision);
            if stage::wants_handle(mesh) {
                placement.handle = host.interactive_handle(object.interactive_id).unwrap_or(0);
            }
            if mesh.is_static() {
                host.emit_placement(mem, &placement);
            } else {
                dynamic.push(placement);
            }
        }
        if mesh.is_static() {
            id = alloc_collision_id(mem);
        }
        host.push_mesh(mem, desc);
    }
    for mut placement in dynamic {
        placement.values = [0.0, 0.0, 0.0, mem.f32(ONE)];
        host.emit_placement(mem, &placement);
    }
}

/// A placement (`CSigStuff`, 0x50 bytes, zeroed when made): the position, the values (the orientation), the extent, the
/// collision id or descriptor, the object type, the handle and the flags. `E46_Notify67d0` keeps the object at `+0x3c`.
pub(super) const PLACEMENT_SIZE: u32 = 0x50;
const PLACEMENT_VALUES: u32 = 0x10;
const PLACEMENT_EXTENT: u32 = 0x20;
const PLACEMENT_COLLISION: u32 = 0x34;
const PLACEMENT_OBJECT_TYPE: u32 = 0x38;
const PLACEMENT_HANDLE: u32 = 0x40;
const PLACEMENT_FLAGS: u32 = 0x44;

pub(super) fn store_placement(mem: &mut Mem, at: u32, placement: &Placement) {
    mem.map(at, &[0; PLACEMENT_SIZE as usize]);
    placement.position.store(mem, at);
    for (i, value) in (0..).zip(placement.values) {
        mem.set_f32(at + PLACEMENT_VALUES + 4 * i, value);
    }
    placement.extent.store(mem, at + PLACEMENT_EXTENT);
    mem.set_u32(at + PLACEMENT_COLLISION, placement.collision);
    mem.set_u32(at + PLACEMENT_OBJECT_TYPE, placement.object_type);
    mem.set_u32(at + PLACEMENT_HANDLE, placement.handle);
    mem.set_u32(at + PLACEMENT_FLAGS, placement.flags);
}

/// `LoadCollisionMeshes`'s shape record: a box (`min` at +0, `max` at +0x10, then the identity rows the exe's 1.0
/// gives, flag 0x20000) or a sphere (centre at +0, radius at +0x10, flag 0x10000). The words between are unset.
fn store_shape(mem: &mut Mem, host: &mut impl StageHost, desc: u32, shape: &trk::CollisionShape) {
    let (size, flag) = match shape {
        trk::CollisionShape::Bounds { .. } => (0x50, 0x20000),
        trk::CollisionShape::Sphere { .. } => (0x20, 0x10000),
        trk::CollisionShape::None | trk::CollisionShape::Unknown { .. } => return,
    };
    let record = host.alloc(mem, size);
    let mut bytes = mem.read(record, size as usize);
    let mut put = |word: usize, value: u32| bytes[4 * word..4 * word + 4].copy_from_slice(&value.to_le_bytes());
    let xyz = |put: &mut dyn FnMut(usize, u32), word: usize, v: &trk::Vec3| {
        for (k, c) in [v.x, v.y, v.z].into_iter().enumerate() {
            put(word + k, c.to_bits());
        }
    };
    match shape {
        trk::CollisionShape::Bounds { min, max } => {
            xyz(&mut put, 0, min);
            xyz(&mut put, 4, max);
            let one = mem.u32(ONE);
            for (word, value) in [(8, one), (9, 0), (10, 0), (12, 0), (13, 0), (14, one), (16, 0), (17, one), (18, 0)] {
                put(word, value);
            }
        }
        trk::CollisionShape::Sphere { center, radius } => {
            xyz(&mut put, 0, center);
            put(4, radius.to_bits());
        }
        _ => unreachable!(),
    }
    host.hold(mem, record, &bytes, "grid shape");
    mem.set_u32(desc + DESC_SHAPE, record);
    mem.set_u32(desc + DESC_FLAGS, mem.u32(desc + DESC_FLAGS) | flag);
}

/// The faces' rows as the loader stores them over the block's bytes (`block`): the tag in byte 3, each index word's
/// low byte in bytes 0-2, bytes 4-6 unset (the block's).
fn face_rows(block: &[u8], faces: &[trk::CollisionFace]) -> Vec<[u8; 7]> {
    let mut rows: Vec<[u8; 7]> = block.chunks_exact(7).map(|row| row.try_into().expect("a row")).collect();
    for (row, f) in rows.iter_mut().zip(faces) {
        row[3] = f.tag;
        for (k, &index) in f.indices.iter().enumerate() {
            row[k] = index as u8;
        }
    }
    rows
}

/// A loader vector's three floats at `at`; the word after is not touched.
fn store_xyz(mem: &mut Mem, at: u32, v: &trk::Vec3) {
    mem.set_f32(at, v.x);
    mem.set_f32(at + 4, v.y);
    mem.set_f32(at + 8, v.z);
}
