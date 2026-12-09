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
