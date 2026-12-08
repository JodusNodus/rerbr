//! Plain-Rust dispatch of the pilot's entity slots on the receiver kind (`rbr_physics::entities::layout::kind`).
//! Each function matches the entity's kind and calls the Rust code its slot's binding runs today, directly with
//! values: no `host.call_at`, no `Regs`. Constant and field getters are the constant or the field read through the
//! existing typed accessors and stores the binding uses, so held typed state is still read from where it is held.
//! Each call counts as a run (`Host::ran_direct`), as the direct-call helpers do. An arm for a kind that never
//! receives the slot panics with the kind and the slot: a class the pilot missed must be loud, never a silent
//! fallback.

use rbr_physics::entities::layout::{kind_of, Body, Kind, World};
use rbr_physics::mem::Mem;

use crate::Host;

/// `CCarBody::Vf80x` (0x4eb7b0): the car body always takes part. The binding and the dispatch share this.
pub(crate) fn car_body_takes_part() -> u32 {
    1
}

/// Slot 0x80 "takes part": `CSolid::E43Vf80`'s word at `+0x1dc` on a solid's store for the car, a solid, a
/// hinged or a mounted body or a wheel (a wheel's slot is the solid's: the old gate helper took it without a
/// call, so the survey's by-address rows show no wheel); 1 for the car body; 0 (`CEntity::E43Vf80`) for the
/// ground, a wall or a dummy object (their slot, from their vtables).
pub fn takes_part(host: &dyn Host, mem: &mut Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(Body::Car | Body::Solid | Body::Hinged | Body::Mounted | Body::Wheel) => {
            crate::rigid_body::with_solids(host, mem, |s| rbr_physics::physics_core::layout::takes_part_word(s, entity))
        }
        Kind::Body(Body::CarBody) => car_body_takes_part(),
        Kind::World(World::Ground | World::Wall | World::Dummy | World::Water) => {
            rbr_physics::entities::layout::zero_hook()
        }
    }
}

/// Slot 0x110 "grid active": `CBody::Vf110`'s flag for a body (the car, a solid, the car body, a hinged
/// or a mounted body or a wheel: theirs, from their vtables, through the store the binding uses); 1 for the
/// ground, a wall or a dummy object (`CGround::Vf110`, `CBrakeWall::Vf110`, `CDummyObject::Vf110`).
pub fn grid_active(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => rbr_physics::collision::layout::body_grid_active(mem, entity) as u32,
        Kind::World(World::Ground) => rbr_physics::entities::ground::present() as u32,
        Kind::World(World::Wall) => rbr_physics::collision::layout::wall_tree::is_active(),
        Kind::World(World::Dummy) => rbr_physics::entities::dummy::present() as u32,
        Kind::World(World::Water) => rbr_physics::collision::layout::solver_hosts::mesh_is_active(),
    }
}

/// Slot 0x118 "grid": `CBody::Vf118`'s pointer at `+0x64` for a body (the car, a solid, the car body, a
/// hinged or a mounted body or a wheel: theirs, from their vtables); 0 (`CEntity::Vf118`) for the ground, a
/// wall or a dummy object.
pub fn entity_grid(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => rbr_physics::collision::layout::Body::new(entity).grid(mem),
        Kind::World(World::Ground | World::Wall | World::Dummy | World::Water) => {
            rbr_physics::entities::layout::zero_hook()
        }
    }
}

/// Slot 0x10c "has grid": `CBody::Vf10C`'s flag for a body (the car, a solid, the car body, a hinged or a
/// mounted body or a wheel: theirs, from their vtables, through the store the binding uses). The ground, a
/// wall and a dummy object never receive this slot (their word is an unbound function): loud panic, never a
/// silent fallback. Slot 0x114 stays by address: its call sites are the flag dispatch (`CEntity::E43VfD4`),
/// not these gate helpers.
pub fn has_grid(host: &dyn Host, mem: &Mem, entity: u32) -> u32 {
    host.ran_direct();
    match kind_of(mem, entity) {
        Kind::Body(_) => rbr_physics::collision::layout::body_has_grid(mem, entity) as u32,
        kind => panic!("has grid (slot 0x10c) on {kind:?} entity {entity:#x}"),
    }
}
