//! The entities' virtual slots as plain functions: each matches the receiver's kind
//! (`crate::entities::layout::kind_of`) and runs what that class's slot holds, with values, in place of a call
//! by address. Each counts as a run (`Host::ran_direct`), as the call did. Which class holds what is from the vtables
//! (`data/entity-dispatch.md` lists only the receivers the recorded drives called by address).

use crate::collision::grid_copy::{ContactEnd, FramedGrid};
use crate::collision::layout as collision;
use crate::entities::layout::{zero_hook, Body, Kind, World};
use crate::entities::tree::ChildCall;
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::store::CoreStore;
use crate::rigid_body::impulse::ImpulseArgs;

use crate::step::Host;

use super::{kind_at, walk_at, EntityWalk};

/// Slot 0, the name pointer (`CEntity::Vf00`) for every entity kind.
pub fn name(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    kind_at(host, mem, entity);
    crate::step::physics_core::entity_vf00_at(host, mem, entity)
}

/// Slot 0x20, the pre-step: the car's edge refresh, the wheel's clear and forward, or the entity's child walk
/// (through the solid's counted jump for solid-derived bodies).
pub fn pre_step(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32, dt: f32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Car) => {
            crate::step::car_body::refresh_edge_at(host, mem, entity, dt.to_bits());
        }
        Kind::Body(Body::Wheel) => crate::step::wheel::clear_and_forward_at(host, mem, entity, dt.to_bits()),
        Kind::Body(Body::CarBody) | Kind::World(_) => {
            walk_at(host, mem, call_sp, entity, EntityWalk::Gated(ChildCall::Substep(dt.to_bits())));
        }
        Kind::Body(_) => {
            crate::step::rigid_body::vf20_jump_at(host, mem, entity, dt.to_bits());
        }
    }
}

/// Slot 0x24, the post-bodies hook: the car's drive forwarder, or `CEntity::E43Vf24` (`ret 4`). The wheel's
/// override has no port.
pub fn post_bodies(host: &dyn Host, mem: &Mem, entity: u32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Car) => {
            crate::step::car_body::vf24x_at(host, entity);
        }
        Kind::Body(Body::Wheel) => panic!("slot 0x24 (post bodies) on a wheel at {entity:#x}"),
        _ => host.ran_direct(),
    }
}

/// Slot 0x48, the init pass: the solid's window start or the entity's child walk.
pub fn init_pass(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::CarBody) | Kind::World(_) => {
            walk_at(host, mem, call_sp, entity, EntityWalk::Gated(ChildCall::Init));
        }
        Kind::Body(_) => {
            crate::step::rigid_body::window_start_at(host, mem, call_sp, entity);
        }
    }
}

/// Slot 0x54, the post-contact scratch reset of a solid or a car. The other kinds' overrides have no standalone
/// port.
pub fn post_contact(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Car) => {
            crate::step::car_body::reset_scratch_and_dispatch_at(host, mem, entity);
        }
        Kind::Body(Body::Solid | Body::Hinged | Body::Mounted) => {
            crate::step::rigid_body::scratch_reset_after_entity_at(host, mem, call_sp, entity);
        }
        kind => panic!("slot 0x54 (post contact) on {kind:?} at {entity:#x}"),
    }
}

/// Slot 0x98, the car's end-step countdown. The other kinds' overrides have no port.
pub fn finish_step(host: &dyn Host, mem: &mut Mem, entity: u32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Car) => crate::step::car_body::run_countdown_at(host, mem, entity),
        kind => panic!("slot 0x98 (finish step) on {kind:?} at {entity:#x}"),
    }
}

/// Slot 0x5c, the force-input pass: the wheel's forward and clear, the entity's walk, or the solid's walk and
/// gravity accumulate (also the car's override).
pub fn force_input(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Wheel) => {
            crate::step::wheel::forward_to_car_and_clear_at(host, mem, entity);
        }
        Kind::Body(Body::CarBody) | Kind::World(_) => {
            walk_at(host, mem, call_sp, entity, EntityWalk::Gated(ChildCall::Force));
        }
        Kind::Body(_) => {
            crate::step::physics_core::dispatch_vf5c_at(host, mem, call_sp, entity);
        }
    }
}

/// Slot 0x64, the force-to-acceleration pass.
pub fn force_to_accel(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Car) => crate::step::car_body::apply_forces_at(host, mem, entity),
        Kind::Body(Body::Hinged) => {
            super::hinge::sim_ead0_at(host, mem, call_sp, entity);
        }
        Kind::Body(Body::Mounted) => crate::step::physics_core::mounted_vf64_at(host, mem, call_sp, entity),
        Kind::Body(Body::Solid | Body::Wheel) => {
            host.ran_direct();
            let entry = host.call_esp(call_sp);
            crate::step::rigid_body::e43vf64_at(host, mem, entry, entity);
        }
        Kind::Body(Body::CarBody) | Kind::World(_) => {
            walk_at(host, mem, call_sp, entity, EntityWalk::Gated(ChildCall::Torque));
        }
    }
}

/// Slot 0x6c, the integration pass.
pub fn integrate(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32, dt: f32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Car) => crate::step::car_body::step_car_at(host, mem, entity, dt),
        Kind::Body(Body::Hinged) => {
            super::hinge::sim_f950_at(host, mem, call_sp, entity, dt);
        }
        Kind::Body(Body::Mounted) => crate::step::physics_core::mounted_vf6c_at(host, mem, call_sp, entity, dt),
        Kind::Body(Body::Wheel) => crate::step::wheel::forward_vf6c_at(host, mem, entity, dt),
        Kind::Body(Body::Solid) => crate::step::rigid_body::e43vf6c_at(host, mem, call_sp, entity, dt),
        Kind::Body(Body::CarBody) | Kind::World(_) => {
            walk_at(host, mem, call_sp, entity, EntityWalk::Integrate(dt.to_bits()));
        }
    }
}

/// Slot 0x58, the child walk after integration: the car's controls, the wheel's profiled hook, or the entity walk.
pub fn child_walk(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32, dt: f32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Car) => {
            crate::step::car_body::step_controls_at(host, mem, entity, dt);
        }
        Kind::Body(Body::Wheel) => {
            crate::step::wheel::hook_at(host, mem, entity, dt.to_bits());
        }
        _ => {
            walk_at(host, mem, call_sp, entity, EntityWalk::Gated(ChildCall::CarHook(dt.to_bits())));
        }
    }
}

/// Slot 0x40, refresh after a window step: the car's, car body's or wheel's helper, the solid's rotation refresh,
/// or the world's name walk.
pub fn refresh_state(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Car) => {
            crate::step::car_body::car_vf40x_at(host, mem, entity);
        }
        Kind::Body(Body::CarBody) => {
            crate::step::car_body::body_vf40x_at(host, mem, entity);
        }
        Kind::Body(Body::Wheel) => {
            crate::step::wheel::refresh_solid_at(host, mem, entity);
        }
        Kind::Body(_) => {
            crate::step::rigid_body::vf16_helper_at(host, mem, entity);
        }
        Kind::World(_) => {
            walk_at(host, mem, call_sp, entity, EntityWalk::Name);
        }
    }
}

/// Slot 0x94, the solid's sleep. The entity's non-solid override has no standalone port.
pub fn sleep(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::CarBody) | Kind::World(_) => panic!("slot 0x94 (sleep) on a non-solid at {entity:#x}"),
        Kind::Body(_) => {
            crate::step::rigid_body::e43vf94_at(host, mem, call_sp, entity);
        }
    }
}

/// Slot 0x90, the solid's wake. The entity's non-solid override has no standalone port.
pub fn wake(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::CarBody) | Kind::World(_) => panic!("slot 0x90 (wake) on a non-solid at {entity:#x}"),
        Kind::Body(_) => {
            crate::step::rigid_body::e43vf90_at(host, mem, call_sp, entity);
        }
    }
}

/// Slot 0x158, refile or soften: the car's name and soften, the solid's soften, or the entity's parent forwarding.
pub fn refile(host: &dyn Host, mem: &mut Mem, call_sp: u32, entity: u32) -> u32 {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::Car) => crate::step::car_body::vf158x_at(host, mem, entity),
        Kind::Body(Body::CarBody) | Kind::World(_) => {
            crate::step::physics_core::entity_vf158_at(host, mem, call_sp, entity)
        }
        Kind::Body(_) => crate::step::rigid_body::e43vf158_at(host, mem, call_sp, entity),
    }
}

/// Slot 0x70, the solid's force accumulate. The entity's non-solid override has no standalone port.
pub fn apply_force(host: &dyn Host, mem: &mut Mem, entity: u32, force: Vec4) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::CarBody) | Kind::World(_) => panic!("slot 0x70 (force) on a non-solid at {entity:#x}"),
        Kind::Body(_) => {
            crate::step::rigid_body::e43vf70_at(host, mem, entity, force);
        }
    }
}

/// Slot 0x74, the solid's torque accumulate. The entity's non-solid override has no standalone port.
pub fn apply_torque(host: &dyn Host, mem: &mut Mem, entity: u32, torque: Vec4) {
    match kind_at(host, mem, entity) {
        Kind::Body(Body::CarBody) | Kind::World(_) => panic!("slot 0x74 (torque) on a non-solid at {entity:#x}"),
        Kind::Body(_) => crate::step::rigid_body::e43vf74_at(host, mem, entity, torque),
    }
}

/// Slot 0x80, whether the entity takes part: the solid's word (`CSolid::E43Vf80`) for the car, a solid, a hinged or
/// mounted body and a wheel; always for the car body (`CCarBody::Vf80x`); never for the world's entities
/// (`CEntity::E43Vf80`).
pub fn takes_part(host: &dyn Host, mem: &mut Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_at(host, mem, entity) {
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
    match kind_at(host, mem, entity) {
        Kind::Body(_) => {
            let grid = crate::step::collision::body_grid_of(host, mem, entity);
            (grid != 0) as u32
        }
        kind => panic!("slot 0x10c (has grid) on {kind:?} at {entity:#x}"),
    }
}

/// Slot 0x110, whether the entity collides now: a body's flag (`CBody::Vf110`); always for the ground, a brake
/// wall, a dummy object and a mesh.
pub fn grid_active(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_at(host, mem, entity) {
        Kind::Body(_) => {
            let grid = crate::step::collision::body_grid_of(host, mem, entity);
            // The grid's active byte (`+0x68b`) through the collision store.
            (grid != 0 && crate::step::collision::grid_byte_at(host, mem, grid, 0x68b) != 0) as u32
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
    match kind_at(host, mem, entity) {
        Kind::Body(_) => crate::step::collision::body_grid_of(host, mem, entity),
        Kind::World(_) => zero_hook(),
    }
}

/// Slot 0x114, the contact check of `CEntity::E43VfD4`: whether a body has a grid (`CBody::Vf114`); always for the
/// ground; never for a brake wall, a dummy object or a mesh (`CEntity::Vf114`).
pub fn contact_check(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_at(host, mem, entity) {
        Kind::Body(_) => {
            let grid = crate::step::collision::body_grid_of(host, mem, entity);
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
    match kind_at(host, mem, entity) {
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
    match kind_at(host, mem, entity) {
        Kind::World(World::Ground) => crate::entities::ground::present() as u32,
        Kind::World(World::Wall) => collision::wall_tree::is_available(),
        _ => zero_hook(),
    }
}

/// Slot 0x30, the frame: every class holds the identity getter (`E43PairWalk::MFc00`), which returns the entity.
/// The call's words are never read after it, so the dispatch takes none.
pub fn frame_of(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    kind_at(host, mem, entity);
    entity
}

/// Slot 0x34, the second frame: every class holds the old-frame getter (`E43PairWalk::MFc10`), which returns
/// the entity's old frame (`entity + 0x1c`).
pub fn second_frame_of(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    kind_at(host, mem, entity);
    crate::entities::layout::old_frame_of(entity)
}

/// Slot 0xe8, the box test on a query's two ends: a body's (`CBody::VfE8`); the ground's probe (`CGround::VfE8`); a
/// brake wall's segment hit (`CBrakeWall::VfE8`); none for a dummy object or a mesh (`CEntity::VfE8`, 0).
pub fn ends_test(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    sp: u32,
    ends: [ContactEnd; 2],
    record: &mut crate::collision::layout::ContactRecord,
    last: u32,
) -> u32 {
    host.ran_direct();
    let entry = host.call_esp(sp);
    match kind_at(host, mem, this) {
        Kind::Body(_) => crate::step::collision::body_box_test_at(host, mem, this, entry, ends, record, last),
        Kind::World(World::Ground) => crate::step::entities::ground_box_test_at(host, mem, this, entry, ends, record),
        Kind::World(World::Wall) => crate::step::collision::wall_ends_test_at(host, mem, this, ends, record, last),
        Kind::World(World::Dummy) | Kind::World(World::Mesh) => zero_hook(),
    }
}

/// Slot 0xf4, the edge test on the body's grid (`CBody::VfF4`) with the two ends and the contact record (its six
/// other words). Only bodies hold it; the world's entities hold functions the step has no port of.
pub fn edge_test(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    sp: u32,
    ends: [ContactEnd; 2],
    record: &mut crate::collision::layout::ContactRecord,
) -> u32 {
    host.ran_direct();
    let entry = host.call_esp(sp);
    match kind_at(host, mem, this) {
        Kind::Body(_) => crate::step::collision::body_edge_test_at(host, mem, this, entry, ends, record),
        kind => panic!("slot 0xf4 (edge test) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0xf0, the contact query: a brake wall's segment contact (`CBrakeWall::VfF0`); none for a dummy object or
/// a mesh (`CEntity::VfF0`, 0). Bodies and the ground hold functions the step has no port of.
pub fn contact_query(host: &dyn Host, mem: &mut Mem, this: u32, _sp: u32, descs: [ContactEnd; 2]) -> Option<[Vec4; 2]> {
    host.ran_direct();
    match kind_at(host, mem, this) {
        Kind::World(World::Wall) => crate::step::collision::wall_contact_at(host, mem, this, descs),
        Kind::World(World::Dummy) | Kind::World(World::Mesh) => {
            zero_hook();
            None
        }
        kind => panic!("slot 0xf0 (contact query) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0xd8, the edge-hit pass: the car's tail jump to the body's (`CCar::VfD8x` to `CBody::VfD8`) and the
/// body's (`CBody::VfD8`) for every other body. The world's entities hold functions the step has no port of.
#[allow(clippy::too_many_arguments)]
pub fn edge_hits(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    sp: u32,
    a: FramedGrid<'_>,
    b: FramedGrid<'_>,
    other: u32,
    list: u32,
) -> u32 {
    host.ran_direct();
    let entry = host.call_esp(sp);
    match kind_at(host, mem, this) {
        Kind::Body(_) => crate::step::collision::body_d8_at(host, mem, this, entry, a, b, other, list),
        kind => panic!("slot 0xd8 (edge hits) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0xdc, the pair pass (`CBody::VfDC`) for every body. The world's entities hold functions the step has
/// no port of.
#[allow(clippy::too_many_arguments)]
pub fn pair_pass(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    sp: u32,
    a: FramedGrid<'_>,
    b: FramedGrid<'_>,
    other: u32,
    list: u32,
) -> u32 {
    host.ran_direct();
    let entry = host.call_esp(sp);
    match kind_at(host, mem, this) {
        Kind::Body(_) => crate::step::collision::body_dc_at(host, mem, this, entry, a, b, other, list),
        kind => panic!("slot 0xdc (pair pass) on {kind:?} at {this:#x}"),
    }
}

/// Slot 0x140, the velocity at a point: the solid's response (`CSolid::E43Vf140`) for the car, a solid, a hinged
/// or mounted body and a wheel, whose three lanes the original writes to its output (`None` for the fourth: the
/// output's own); a clear of the output (`CEntity::E43Vf140`) for the car body and the world's entities (ground,
/// wall, dummy, mesh), whose fourth lane is cleared too (`Some(0.0)`).
pub fn response(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, point: Vec4) -> (Vec3, Option<f32>) {
    host.ran_direct();
    let entry = host.call_esp(sp);
    match kind_at(host, mem, this) {
        Kind::Body(Body::CarBody)
        | Kind::World(World::Ground)
        | Kind::World(World::Wall)
        | Kind::World(World::Dummy)
        | Kind::World(World::Mesh) => (Vec3::default(), Some(0.0)),
        Kind::Body(_) => (crate::step::rigid_body::response_at(host, mem, this, entry, point), None),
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
    pair: FramedGrid<'_>,
    other: u32,
    extra: u32,
) -> u32 {
    host.ran_direct();
    let entry = host.call_esp(sp);
    match kind_at(host, mem, this) {
        Kind::Body(_) => crate::step::collision::body_d0_at(host, mem, this, entry, pair, other, extra),
        Kind::World(_) => crate::entities::layout::penetration_response(),
    }
}

/// Slot 0x11c, the box corners: a body's (`CBody::Vf11C`, the in-place copies); a dummy object's
/// (`CDummyObject::Vf11C`); a mesh's bounds copy (`CCollisionMeshOpen::CopyBounds`). The ground and a brake wall
/// hold functions the step has no port of. The corners as values; `lo` and `hi` are where the original writes them
/// (its three-lane stores leave lane w as the stack has it).
pub fn box_corners(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, lo: u32, hi: u32) -> (Vec4, Vec4) {
    host.ran_direct();
    let entry = host.call_esp(sp);
    match kind_at(host, mem, this) {
        Kind::Body(_) => {
            crate::step::collision::body_box_direct(host, mem, entry, this).expect("body box without a frame")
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
                (low.extend(f32::from_bits(crate::step::RESIDUE)), high.extend(f32::from_bits(crate::step::RESIDUE)))
            } else {
                crate::entities::layout::dummy_box(mem, this, lo, hi);
                (
                    Vec4::load(mem, lo).xyz().extend(f32::from_bits(crate::step::RESIDUE)),
                    Vec4::load(mem, hi).xyz().extend(f32::from_bits(crate::step::RESIDUE)),
                )
            }
        }
        Kind::World(World::Mesh) => {
            if let Some(crate::entities::layout::HeldWorld::Mesh(m)) = host.typed().entities.world_at(this) {
                (Vec4::from(m.lower.map(f32::from_bits)), Vec4::from(m.upper.map(f32::from_bits)))
            } else {
                collision::mesh_copy_bounds(mem, this, lo, hi);
                (Vec4::load(mem, lo), Vec4::load(mem, hi))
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
    lo: ContactEnd,
    hi: ContactEnd,
    last: &mut Option<crate::step::collision::VfCcCorners>,
) -> u32 {
    match kind_at(host, mem, this) {
        Kind::Body(_) => crate::step::collision::body_vf_cc_direct(host, mem, sp, this, lo, hi, last)
            .expect("body overlaps with a frame"),
        Kind::World(World::Wall) => {
            host.ran_direct();
            crate::step::collision::wall_overlaps_at(host, mem, this, lo, hi)
        }
        Kind::World(World::Dummy) => {
            host.ran_direct();
            let entry = host.call_esp(sp);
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
    match kind_at(host, mem, this) {
        Kind::Body(Body::CarBody) | Kind::World(_) => 0.0,
        Kind::Body(_) => crate::step::rigid_body::with_solids(host, mem, |s| {
            f64::from(crate::rigid_body::layout::solid_inverse_mass(s, this))
        }),
    }
}

/// Slot 0x138, the dot-product response query on `this` (its vectors, gate and the two floats it updates): `CHingedRigidBody::SimE4F0` /
/// `CMountedRigidBody::Vf138` for hinged and mounted bodies, `CSolid::E43Vf138` for car/solid/wheel, and a no-op
/// (`ret 0x18`, `0x519e10`) for car bodies and world entities.
pub fn dot_products(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    sp: u32,
    vectors: [Vec4; 3],
    gate: u32,
    acc: [f32; 2],
) -> [f32; 2] {
    host.ran_direct();
    let entry = host.call_esp(sp);
    match kind_at(host, mem, this) {
        Kind::Body(Body::Hinged) | Kind::Body(Body::Mounted) => {
            crate::step::entities::sim_e4f0_at(host, mem, entry, this, vectors, gate, acc)
        }
        Kind::Body(Body::Car) | Kind::Body(Body::Solid) | Kind::Body(Body::Wheel) => {
            crate::step::rigid_body::dot_products_at(host, mem, this, vectors, gate, acc)
        }
        Kind::Body(Body::CarBody) | Kind::World(_) => acc,
    }
}

/// Slot 0x128, the eight-word impulse application on `this`: `CCar::Vf128x` for the car, `CHingedRigidBody::SimF350`
/// for hinged bodies, `CMountedRigidBody::Vf128` for mounted bodies (no-op when owned, else `CSolid::E43Vf128`),
/// `CSolid::E43Vf128` for solids and wheels, and a no-op (`ret 0x20`, `0x519dd0`) for car bodies and world entities.
pub fn apply_impulse(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, args: ImpulseArgs) -> u32 {
    host.ran_direct();
    let entry = host.call_esp(sp);
    match kind_at(host, mem, this) {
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
pub fn entity_box(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, lo: u32, hi: u32) -> (Vec4, Vec4) {
    match kind_at(host, mem, this) {
        Kind::World(World::Wall) => panic!("slot 0x120 (entity box) on a brake wall at {this:#x}"),
        _ => box_corners(host, mem, this, sp, lo, hi),
    }
}
