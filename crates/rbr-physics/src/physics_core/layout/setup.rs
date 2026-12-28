//! Load-time setup of the physics core (`src/rbr/RBR_E46_Small.cpp`, group D of the README). These run once, not per step.

use super::entity_lists::EntityListStore;

/// `CPhysics::CDef`'s size, the block `E46_CreateDef` allocates.
pub const DEF_SIZE: u32 = 0x16160;

/// The calls `E43HostRel::WallRel` makes into other code, which the caller runs.
/// The list words go through the store (held in a step, the image in the boot and per call).
pub trait WallHost<S: EntityListStore> {
    /// `E34Link10::UnlinkA` (0x4e41a0) on the relay's link at `link`.
    fn unlink(&mut self, store: &mut S, link: u32);
    /// `CPhysics::CState::RegWall` (0x5263d0) on the state at `state`, with the relay as the wall.
    fn register(&mut self, store: &mut S, state: u32, wall: u32);
}

/// `E43HostRel::WallRel` (0x5276a0): with a target list, lowers its count, unlinks the relay and registers the relay
/// as a wall with the physics' state. `physics` is the host (`this`), `relay` the wall (the argument).
pub fn relink_wall<S: EntityListStore>(store: &mut S, host: &mut impl WallHost<S>, physics: u32, relay: u32) {
    let target = store.list_word(relay + 0x18);
    if target == 0 {
        return;
    }
    store.set_list_word(target + 8, store.list_word(target + 8).wrapping_sub(1));
    host.unlink(store, relay + 0x10);
    let state = crate::exe_view::physics_word(store, physics, crate::exe_view::PHYSICS_STATE_AT);
    host.register(store, state, relay);
}
