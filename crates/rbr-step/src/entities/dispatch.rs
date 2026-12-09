//! The entities' virtual slots as plain functions: each matches the receiver's kind
//! (`rbr_physics::entities::layout::kind_of`) and runs what that class's slot holds, with values, in place of a call
//! by address. Each counts as a run (`Host::ran_direct`), as the call did. Which class holds what is from the vtables
//! (`data/entity-dispatch.md` lists only the receivers the recorded drives called by address).

use rbr_physics::collision::layout as collision;
use rbr_physics::entities::layout::{kind_of, zero_hook, Body, Kind, World};
use rbr_physics::mem::Mem;

use crate::Host;

/// Slot 0x80, whether the entity takes part: the solid's word (`CSolid::E43Vf80`) for the car, a solid, a hinged or
/// mounted body and a wheel; always for the car body (`CCarBody::Vf80x`); never for the world's entities
/// (`CEntity::E43Vf80`).
pub fn takes_part(host: &dyn Host, mem: &mut Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(Body::CarBody) => 1,
        Kind::Body(_) => {
            crate::rigid_body::with_solids(host, mem, |s| rbr_physics::physics_core::layout::takes_part_word(s, entity))
        }
        Kind::World(_) => zero_hook(),
    }
}

/// Slot 0x10c, whether a body has a collision grid (`CBody::Vf10C`). The world's entities hold no function there.
pub fn has_grid(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => collision::body_has_grid(mem, entity) as u32,
        kind => panic!("slot 0x10c (has grid) on {kind:?} at {entity:#x}"),
    }
}

/// Slot 0x110, whether the entity collides now: a body's flag (`CBody::Vf110`); always for the ground, a brake
/// wall, a dummy object and a mesh.
pub fn grid_active(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => collision::body_grid_active(mem, entity) as u32,
        Kind::World(World::Ground) => rbr_physics::entities::ground::present() as u32,
        Kind::World(World::Wall) => collision::wall_tree::is_active(),
        Kind::World(World::Dummy) => rbr_physics::entities::dummy::present() as u32,
        Kind::World(World::Mesh) => collision::solver_hosts::mesh_is_active(),
    }
}

/// Slot 0x118, the entity's collision grid: a body's (`CBody::Vf118`); none for the world's entities
/// (`CEntity::Vf118`).
pub fn entity_grid(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => collision::Body::new(entity).grid(mem),
        Kind::World(_) => zero_hook(),
    }
}

/// Slot 0x114, the contact check of `CEntity::E43VfD4`: whether a body has a grid (`CBody::Vf114`); always for the
/// ground; never for a brake wall, a dummy object or a mesh (`CEntity::Vf114`).
pub fn contact_check(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => collision::body_has_grid(mem, entity) as u32,
        Kind::World(World::Ground) => rbr_physics::entities::ground::present() as u32,
        Kind::World(_) => zero_hook(),
    }
}

/// Slot 0x8c, the solid's end-step word (`CSolid::E43Vf8C`, the solver's very-soft test) for the car, a solid, a
/// hinged or mounted body and a wheel; 0 for the car body and the world's entities (`CEntity`'s).
pub fn end_step(host: &dyn Host, mem: &mut Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(Body::CarBody) | Kind::World(_) => zero_hook(),
        Kind::Body(_) => {
            crate::rigid_body::with_solids(host, mem, |s| rbr_physics::physics_core::layout::end_step_word(s, entity))
        }
    }
}

/// Slot 0x88, whether the entity is filed with the walls (`CPhysics::CState::RegWall`): the ground and a brake wall
/// are; nothing else is (`CEntity::E43Vf88`).
pub fn is_wall(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::World(World::Ground) => rbr_physics::entities::ground::present() as u32,
        Kind::World(World::Wall) => collision::wall_tree::is_available(),
        _ => zero_hook(),
    }
}

/// Slot 0x30, the frame: every class holds the identity getter (`E43PairWalk::MFc00`), which returns the entity.
/// The call's words are never read after it, so the dispatch takes none.
pub fn frame_of(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    kind_of(mem, entity);
    entity
}

/// Slot 0x34, the second frame: every class holds the old-frame getter (`E43PairWalk::MFc10`), which returns
/// the entity's old frame (`entity + 0x1c`).
pub fn second_frame_of(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    kind_of(mem, entity);
    rbr_physics::entities::layout::old_frame_of(entity)
}

/// Slot 0xe8, the box test: a body's (`CBody::VfE8`); the ground's probe (`CGround::VfE8`); a brake wall's
/// segment hit (`CBrakeWall::VfE8`); none for a dummy object or a mesh (`CEntity::VfE8`, 0).
#[allow(clippy::too_many_arguments)]
pub fn box_test(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    sp: u32,
    a: u32,
    b: u32,
    c: u32,
    record: u32,
    last: u32,
) -> u32 {
    let entry = crate::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::collision::body_box_test_at(host, mem, this, entry, a, b, record, last),
        Kind::World(World::Ground) => ground_box_test_at(host, mem, this, entry, a, b, record),
        Kind::World(World::Wall) => wall_box_test_at(host, mem, this, entry, a, b, c, record, last),
        Kind::World(World::Dummy) | Kind::World(World::Mesh) => zero_hook(),
    }
}

/// `CGround::VfE8` on the ground entered at `entry` with `(a, b, record)`, as the binding runs it.
fn ground_box_test_at(host: &dyn Host, mem: &mut Mem, ground: u32, entry: u32, a: u32, b: u32, record: u32) -> u32 {
    let frame = crate::aligned_frame(entry);
    let mut calls = GroundProbe { mem: mem.clone(), host, frame };
    rbr_physics::entities::layout::box_probe(mem, ground, a, b, record, &mut calls)
}

/// The calls of `CGround::VfE8`, holding its frame: the two points fetched into `-0x50` and `-0x60` at `-0x7c`, the
/// query at `-0x80` with its 13 floats at `-0x40`, the copy at `-0x78`.
struct GroundProbe<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl rbr_physics::entities::ground::ProbeCalls for GroundProbe<'_> {
    fn transforms(&mut self, a: u32, b: u32, arg: u32) -> [rbr_physics::math::vec::Vec3; 2] {
        use rbr_physics::math::vec::Vec3;
        [(a, self.frame - 0x50), (b, self.frame - 0x60)].map(|(this, out)| {
            crate::entities::op(self.host, self.frame - 0x7c, this, crate::entities::Op::FetchX { out, arg });
            Vec3::load(&self.mem, out)
        })
    }

    fn query(&mut self, host: u32, [first, second]: [rbr_physics::math::vec::Vec3; 2]) -> Option<[f32; 13]> {
        let (first_at, second_at, out) = (self.frame - 0x50, self.frame - 0x60, self.frame - 0x40);
        first.store(&mut self.mem, first_at);
        second.store(&mut self.mem, second_at);
        let target = rbr_physics::entities::layout::vtable_target(&self.mem, host, 0);
        let hit = self.host.call_at(self.frame - 0x80, target, host, &[first_at, second_at, out]).eax;
        (hit != 0).then(|| self.mem.f32s::<13>(out))
    }

    fn copy_hit(&mut self, to: u32) {
        crate::collision::copy_vec4(self.host, &mut self.mem, to, self.frame - 0x40);
    }
}

/// `CBrakeWall::VfE8` on the wall entered at `entry` with its five words, as the binding runs it.
#[allow(clippy::too_many_arguments)]
fn wall_box_test_at(
    host: &dyn Host,
    mem: &mut Mem,
    wall: u32,
    entry: u32,
    a: u32,
    b: u32,
    c: u32,
    record: u32,
    last: u32,
) -> u32 {
    let mut calls = WallEnds { host, mem: mem.clone(), esp: entry };
    collision::wall_segment_hit(&mut calls, mem, wall, [a, b, c, record, last])
}

/// The fetches of `CBrakeWall::VfE8`, holding its entry esp.
struct WallEnds<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl collision::wall_tree::WallEndsHost for WallEnds<'_> {
    fn fetch_x(&mut self, matrix: u32, worker: u32) -> rbr_physics::math::vec::Vec4 {
        use rbr_physics::math::vec::Vec4;
        let f = collision::wall_ends_frame(self.esp);
        crate::entities::op(self.host, f.fetch_sp, matrix, crate::entities::Op::FetchX { out: f.first, arg: worker });
        Vec4::load(&self.mem, f.first)
    }
}

/// Slot 0xf4, the edge test on the body's grid (`CBody::VfF4`). Only bodies hold it; the world's entities hold
/// functions the step has no port of.
pub fn edge_test(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, args: [u32; 8]) -> u32 {
    let entry = crate::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::collision::body_edge_test_at(host, mem, this, entry, args),
        kind => panic!("slot 0xf4 (edge test) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0xf0, the contact query: a brake wall's segment contact (`CBrakeWall::VfF0`); none for a dummy object or
/// a mesh (`CEntity::VfF0`, 0). Bodies and the ground hold functions the step has no port of.
pub fn contact_query(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, args: [u32; 8]) -> u32 {
    let entry = crate::enter(host, sp);
    match kind_of(mem, this) {
        Kind::World(World::Wall) => {
            let mut calls = WallQuery { host, mem: mem.clone(), esp: entry };
            collision::brake_wall_contact(&mut calls, mem, this, args)
        }
        Kind::World(World::Dummy) | Kind::World(World::Mesh) => zero_hook(),
        kind => panic!("slot 0xf0 (contact query) on {kind:?} at {this:#x}"),
    }
}

/// `CBrakeWall::VfF0`'s call of the wall's slot 0xe8: the sub-block init, then the box test through the kind dispatch.
struct WallQuery<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl collision::wall_tree::WallSegmentHost for WallQuery<'_> {
    fn segment_hit(&mut self, wall: u32, a: u32, b: u32) -> Option<[rbr_physics::math::vec::Vec4; 4]> {
        use rbr_physics::math::vec::Vec4;
        let frame = ((self.esp - 4) & !0xF) - 0x4c;
        let out = frame + 0xc;
        rbr_physics::car_body::light::sub_block_init(&mut self.mem, frame + 0x2c);
        let hit = box_test(self.host, &mut self.mem, wall, frame - 0x1c, a, b, 0, out, 1);
        (hit != 0).then(|| [0, 0x10, 0x20, 0x30].map(|k| Vec4::load(&self.mem, out + k)))
    }
}

/// Slot 0xd8, the edge-hit pass: the car's tail jump to the body's (`CCar::VfD8x` to `CBody::VfD8`) and the
/// body's (`CBody::VfD8`) for every other body. The world's entities hold functions the step has no port of.
#[allow(clippy::too_many_arguments)]
pub fn edge_hits(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, a: u32, b: u32, other: u32, list: u32) -> u32 {
    let entry = crate::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::collision::body_d8_at(host, mem, this, entry, a, b, other, list),
        kind => panic!("slot 0xd8 (edge hits) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0xdc, the pair pass (`CBody::VfDC`) for every body. The world's entities hold functions the step has
/// no port of.
#[allow(clippy::too_many_arguments)]
pub fn pair_pass(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, a: u32, b: u32, other: u32, list: u32) -> u32 {
    let entry = crate::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::collision::body_dc_at(host, mem, this, entry, a, b, other, list),
        kind => panic!("slot 0xdc (pair pass) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0x140, the velocity at a point: the solid's response (`CSolid::E43Vf140`) for the car, a solid, a hinged
/// or mounted body and a wheel; a clear of the output (`CEntity::E43Vf140`) for the car body and the world's
/// entities (ground, wall, dummy, mesh).
pub fn response(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, point: u32, output: u32) -> u32 {
    let entry = crate::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(Body::CarBody)
        | Kind::World(World::Ground)
        | Kind::World(World::Wall)
        | Kind::World(World::Dummy)
        | Kind::World(World::Mesh) => {
            rbr_physics::math::vec::clear_vec4().store(mem, output);
            output
        }
        Kind::Body(_) => crate::rigid_body::response_at(host, mem, this, entry, point, output),
    }
}

/// Slot 0xd0, the penetration response: a body's grid contacts (`CBody::VfD0`); none for the world's entities
/// (`CEntity::VfD0`, 0).
#[allow(clippy::too_many_arguments)]
pub fn penetration_response(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    sp: u32,
    pair: u32,
    other: u32,
    extra: u32,
) -> u32 {
    let entry = crate::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::collision::body_d0_at(host, mem, this, entry, pair, other, extra),
        Kind::World(_) => rbr_physics::entities::layout::penetration_response(),
    }
}

/// Slot 0x11c, the box corners: a body's (`CBody::Vf11C`, the in-place copies); a dummy object's
/// (`CDummyObject::Vf11C`); a mesh's bounds copy (`CCollisionMeshOpen::CopyBounds`). The ground and a brake wall
/// hold functions the step has no port of.
pub fn box_corners(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, lo: u32, hi: u32) -> u32 {
    let entry = crate::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => {
            let done = crate::collision::body_box_direct(mem, entry, this, lo, hi);
            debug_assert!(done, "body box without a frame");
            hi
        }
        Kind::World(World::Dummy) => {
            rbr_physics::entities::layout::dummy_box(mem, this, lo, hi);
            0
        }
        Kind::World(World::Mesh) => collision::mesh_copy_bounds(mem, this, lo, hi),
        kind => panic!("slot 0x11c (box) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0x120, the entity's box: the jump to the entity's slot 0x11c (`CEntity::Vf120`). A brake wall holds
/// its own function the step has no port of.
pub fn entity_box(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, lo: u32, hi: u32) -> u32 {
    let entry = crate::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) | Kind::World(World::Ground) | Kind::World(World::Dummy) | Kind::World(World::Mesh) => {
            box_corners(host, mem, this, entry, lo, hi)
        }
        kind => panic!("slot 0x120 (entity box) on {kind:?} at {this:#x}"),
    }
}
