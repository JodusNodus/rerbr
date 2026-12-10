//! The entities' virtual slots as plain functions: each matches the receiver's kind
//! (`crate::entities::layout::kind_of`) and runs what that class's slot holds, with values, in place of a call
//! by address. Each counts as a run (`Host::ran_direct`), as the call did. Which class holds what is from the vtables
//! (`data/entity-dispatch.md` lists only the receivers the recorded drives called by address).

use crate::collision::layout as collision;
use crate::entities::layout::{kind_of, zero_hook, Body, Kind, World};
use crate::mem::Mem;
use crate::physics_core::store::CoreStore;

use crate::step::Host;

/// Slot 0x80, whether the entity takes part: the solid's word (`CSolid::E43Vf80`) for the car, a solid, a hinged or
/// mounted body and a wheel; always for the car body (`CCarBody::Vf80x`); never for the world's entities
/// (`CEntity::E43Vf80`).
pub fn takes_part(host: &dyn Host, mem: &mut Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(Body::CarBody) => 1,
        Kind::Body(_) => {
            crate::step::rigid_body::with_solids(host, mem, |s| crate::physics_core::layout::takes_part_word(s, entity))
        }
        Kind::World(_) => zero_hook(),
    }
}

/// Slot 0x10c, whether a body has a collision grid (`CBody::Vf10C`). The world's entities hold no function there.
pub fn has_grid(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => {
            let grid = host.typed().entities.grid_at(entity).unwrap_or_else(|| collision::Body::new(entity).grid(mem));
            (grid != 0) as u32
        }
        kind => panic!("slot 0x10c (has grid) on {kind:?} at {entity:#x}"),
    }
}

/// Slot 0x110, whether the entity collides now: a body's flag (`CBody::Vf110`); always for the ground, a brake
/// wall, a dummy object and a mesh.
pub fn grid_active(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => {
            let grid = host.typed().entities.grid_at(entity).unwrap_or_else(|| collision::Body::new(entity).grid(mem));
            (grid != 0 && collision::ColGrid::new(grid).active(mem) != 0) as u32
        }
        Kind::World(World::Ground) => crate::entities::ground::present() as u32,
        Kind::World(World::Wall) => collision::wall_tree::is_active(),
        Kind::World(World::Dummy) => crate::entities::dummy::present() as u32,
        Kind::World(World::Mesh) => collision::solver_hosts::mesh_is_active(),
    }
}

/// Slot 0x118, the entity's collision grid: a body's (`CBody::Vf118`); none for the world's entities
/// (`CEntity::Vf118`).
pub fn entity_grid(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => {
            host.typed().entities.grid_at(entity).unwrap_or_else(|| collision::Body::new(entity).grid(mem))
        }
        Kind::World(_) => zero_hook(),
    }
}

/// Slot 0x114, the contact check of `CEntity::E43VfD4`: whether a body has a grid (`CBody::Vf114`); always for the
/// ground; never for a brake wall, a dummy object or a mesh (`CEntity::Vf114`).
pub fn contact_check(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => {
            let grid = host.typed().entities.grid_at(entity).unwrap_or_else(|| collision::Body::new(entity).grid(mem));
            (grid != 0) as u32
        }
        Kind::World(World::Ground) => crate::entities::ground::present() as u32,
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
            crate::step::rigid_body::with_solids(host, mem, |s| crate::physics_core::layout::end_step_word(s, entity))
        }
    }
}

/// Slot 0x88, whether the entity is filed with the walls (`CPhysics::CState::RegWall`): the ground and a brake wall
/// are; nothing else is (`CEntity::E43Vf88`).
pub fn is_wall(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::World(World::Ground) => crate::entities::ground::present() as u32,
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
    crate::entities::layout::old_frame_of(entity)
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
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::step::collision::body_box_test_at(host, mem, this, entry, a, b, record, last),
        Kind::World(World::Ground) => crate::step::entities::ground_box_test_at(host, mem, this, entry, a, b, record),
        Kind::World(World::Wall) => {
            crate::step::collision::wall_box_test_at(host, mem, this, entry, [a, b, c, record, last])
        }
        Kind::World(World::Dummy) | Kind::World(World::Mesh) => zero_hook(),
    }
}

/// Slot 0xf4, the edge test on the body's grid (`CBody::VfF4`). Only bodies hold it; the world's entities hold
/// functions the step has no port of.
pub fn edge_test(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, args: [u32; 8]) -> u32 {
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::step::collision::body_edge_test_at(host, mem, this, entry, args),
        kind => panic!("slot 0xf4 (edge test) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0xf0, the contact query: a brake wall's segment contact (`CBrakeWall::VfF0`); none for a dummy object or
/// a mesh (`CEntity::VfF0`, 0). Bodies and the ground hold functions the step has no port of.
pub fn contact_query(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, args: [u32; 8]) -> u32 {
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::World(World::Wall) => crate::step::collision::wall_contact_at(host, mem, this, entry, args),
        Kind::World(World::Dummy) | Kind::World(World::Mesh) => zero_hook(),
        kind => panic!("slot 0xf0 (contact query) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0xd8, the edge-hit pass: the car's tail jump to the body's (`CCar::VfD8x` to `CBody::VfD8`) and the
/// body's (`CBody::VfD8`) for every other body. The world's entities hold functions the step has no port of.
#[allow(clippy::too_many_arguments)]
pub fn edge_hits(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, a: u32, b: u32, other: u32, list: u32) -> u32 {
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::step::collision::body_d8_at(host, mem, this, entry, a, b, other, list),
        kind => panic!("slot 0xd8 (edge hits) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0xdc, the pair pass (`CBody::VfDC`) for every body. The world's entities hold functions the step has
/// no port of.
#[allow(clippy::too_many_arguments)]
pub fn pair_pass(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, a: u32, b: u32, other: u32, list: u32) -> u32 {
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::step::collision::body_dc_at(host, mem, this, entry, a, b, other, list),
        kind => panic!("slot 0xdc (pair pass) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0x140, the velocity at a point: the solid's response (`CSolid::E43Vf140`) for the car, a solid, a hinged
/// or mounted body and a wheel; a clear of the output (`CEntity::E43Vf140`) for the car body and the world's
/// entities (ground, wall, dummy, mesh).
pub fn response(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, point: u32, output: u32) -> u32 {
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(Body::CarBody)
        | Kind::World(World::Ground)
        | Kind::World(World::Wall)
        | Kind::World(World::Dummy)
        | Kind::World(World::Mesh) => {
            crate::math::vec::clear_vec4().store(mem, output);
            output
        }
        Kind::Body(_) => crate::step::rigid_body::response_at(host, mem, this, entry, point, output),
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
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => crate::step::collision::body_d0_at(host, mem, this, entry, pair, other, extra),
        Kind::World(_) => crate::entities::layout::penetration_response(),
    }
}

/// Slot 0x11c, the box corners: a body's (`CBody::Vf11C`, the in-place copies); a dummy object's
/// (`CDummyObject::Vf11C`); a mesh's bounds copy (`CCollisionMeshOpen::CopyBounds`). The ground and a brake wall
/// hold functions the step has no port of.
pub fn box_corners(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, lo: u32, hi: u32) -> u32 {
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(_) => {
            let done = crate::step::collision::body_box_direct(host, mem, entry, this, lo, hi);
            debug_assert!(done, "body box without a frame");
            hi
        }
        Kind::World(World::Dummy) => {
            if let Some(crate::entities::layout::HeldWorld::Dummy(d)) = host.typed().entities.world_at(this) {
                let c = crate::math::vec::Vec3 {
                    x: f32::from_bits(d.center[0]),
                    y: f32::from_bits(d.center[1]),
                    z: f32::from_bits(d.center[2]),
                };
                let h = crate::math::vec::Vec3 {
                    x: f32::from_bits(d.half[0]),
                    y: f32::from_bits(d.half[1]),
                    z: f32::from_bits(d.half[2]),
                };
                let (low, high) = crate::entities::dummy::box_corners(c, h);
                low.store(mem, lo);
                high.store(mem, hi);
            } else {
                crate::entities::layout::dummy_box(mem, this, lo, hi);
            }
            0
        }
        Kind::World(World::Mesh) => {
            if let Some(crate::entities::layout::HeldWorld::Mesh(m)) = host.typed().entities.world_at(this) {
                mem.set_u32s(lo, &m.lower);
                mem.set_u32s(hi, &m.upper);
                hi
            } else {
                collision::mesh_copy_bounds(mem, this, lo, hi)
            }
        }
        kind => panic!("slot 0x11c (box) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0xcc, whether the entity overlaps the box between pair objects `lo` and `hi`: a body's AABB test
/// (`CBody::VfCC`, reusing `last` corners in the probe kernel), a brake wall's (`E34WallVf::VfCC`), a dummy object's
/// (`CDummyObject::VfCC`), always for the ground (`CGround::VfCC`) and a mesh (`CEntity::VfCC`).
pub fn overlaps_box(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    sp: u32,
    lo: u32,
    hi: u32,
    last: &mut Option<crate::step::collision::VfCcCorners>,
) -> u32 {
    match kind_of(mem, this) {
        Kind::Body(_) => crate::step::collision::body_vf_cc_direct(host, mem, sp, this, lo, hi, last)
            .expect("body overlaps with a frame"),
        Kind::World(World::Wall) => {
            let entry = crate::step::enter(host, sp);
            crate::step::collision::wall_overlaps_at(host, mem, this, entry, lo, hi)
        }
        Kind::World(World::Dummy) => {
            let entry = crate::step::enter(host, sp);
            crate::step::entities::dummy_overlaps_at(host, mem, this, entry, lo, hi)
        }
        Kind::World(World::Ground) => {
            host.ran_direct();
            crate::entities::ground::present() as u32
        }
        Kind::World(World::Mesh) => {
            host.ran_direct();
            crate::entities::layout::overlaps_box()
        }
    }
}

/// Slot 0x13c, the body's inverse mass: `CSolid::E43Vf13C` for solid-derived bodies, 0 for car bodies and world
/// entities.
pub fn inverse_mass(host: &dyn Host, mem: &mut Mem, this: u32) -> f64 {
    host.ran_direct();
    match kind_of(mem, this) {
        Kind::Body(Body::CarBody) | Kind::World(_) => 0.0,
        Kind::Body(_) => crate::step::rigid_body::with_solids(host, mem, |s| {
            f64::from(crate::rigid_body::layout::solid_inverse_mass(s, this))
        }),
    }
}

/// Slot 0x138, the six-word dot-product response query on `this`: `CHingedRigidBody::SimE4F0` /
/// `CMountedRigidBody::Vf138` for hinged and mounted bodies, `CSolid::E43Vf138` for car/solid/wheel, and a no-op
/// (`ret 0x18`, `0x519e10`) for car bodies and world entities.
pub fn dot_products(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, args: [u32; 6]) -> u32 {
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(Body::Hinged) | Kind::Body(Body::Mounted) => {
            crate::step::entities::sim_e4f0_at(host, mem, entry, this, args)
        }
        Kind::Body(Body::Car) | Kind::Body(Body::Solid) | Kind::Body(Body::Wheel) => {
            crate::step::rigid_body::dot_products_at(host, mem, this, args)
        }
        Kind::Body(Body::CarBody) | Kind::World(_) => 0,
    }
}

/// Slot 0x128, the eight-word impulse application on `this`: `CCar::Vf128x` for the car, `CHingedRigidBody::SimF350`
/// for hinged bodies, `CMountedRigidBody::Vf128` for mounted bodies (no-op when owned, else `CSolid::E43Vf128`),
/// `CSolid::E43Vf128` for solids and wheels, and a no-op (`ret 0x20`, `0x519dd0`) for car bodies and world entities.
pub fn apply_impulse(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, args: [u32; 8]) -> u32 {
    let entry = crate::step::enter(host, sp);
    match kind_of(mem, this) {
        Kind::Body(Body::Car) => {
            crate::step::car_body::car_impulse_at(host, mem, entry, this, args);
            0
        }
        Kind::Body(Body::Hinged) => crate::step::entities::sim_f350_at(host, mem, entry, this, args),
        Kind::Body(Body::Mounted) => {
            let body = host.typed().entities.id(this).expect("a mounted body is in the entity table");
            let owner = crate::step::physics_core::on_core_in(host, mem, |core| core.mounted_owner(body));
            if owner == 0 {
                crate::step::rigid_body::solid_impulse_at(host, mem, entry, this, args);
                0
            } else {
                owner
            }
        }
        Kind::Body(Body::Solid) | Kind::Body(Body::Wheel) => {
            crate::step::rigid_body::solid_impulse_at(host, mem, entry, this, args);
            0
        }
        Kind::Body(Body::CarBody) | Kind::World(_) => 0,
    }
}

/// Slot 0x120, the entity's box: the jump to the entity's slot 0x11c (`CEntity::Vf120`). A brake wall holds
/// its own function the step has no port of.
pub fn entity_box(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, lo: u32, hi: u32) -> u32 {
    match kind_of(mem, this) {
        Kind::World(World::Wall) => panic!("slot 0x120 (entity box) on a brake wall at {this:#x}"),
        _ => box_corners(host, mem, this, sp, lo, hi),
    }
}
