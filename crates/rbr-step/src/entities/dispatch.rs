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
        Kind::World(World::Ground | World::Wall | World::Dummy) => rbr_physics::entities::layout::zero_hook(),
    }
}
