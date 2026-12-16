//! Load-time setup of the physics core (`src/rbr/RBR_E46_Small.cpp`, group D of the README). These run once, not per step.

use super::construct::{Heap, PhysicsDefHost};
use super::entity_lists::EntityListStore;
use crate::mem::Mem;

/// `CPhysics::CDef`'s size, the block `E46_CreateDef` allocates.
pub const DEF_SIZE: u32 = 0x16160;

/// The calls `E46_CreateDef` makes into code outside this port, after the def's own constructor.
pub trait CreateHost: Heap + PhysicsDefHost {
    /// The def's slot 2 (0x52f0c0), the `StepForward` the original casts the def to. It initialises the def's
    /// sub-objects, so the caller runs it.
    fn step_forward(&mut self, mem: &mut Mem, def: u32, arg: u32);
}

/// The calls `E46_InitPhysics` makes into the script reader (`NTweak`), which the caller runs.
pub trait TokenHost {
    /// `NTweak::CTokenCursor::Tokenize` (0x52ec80) on the cursor at `cursor`, over `script`.
    fn tokenize(&mut self, mem: &mut Mem, cursor: u32, script: u32);
}

/// The calls `E46_AppInit` makes into other subsystems, which the caller runs.
pub trait AppHost {
    /// `E09Vec4::Clear` (0x465d80) on the vector at `at`.
    fn vec4_clear(&mut self, mem: &mut Mem, at: u32);
}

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
