//! `CPhysics::StepForward` (0x5273a0) and its call sites' stack pointers.

pub use crate::physics_core::step::step_forward;
use crate::physics_core::store::CoreStore;

/// The stack pointers of the calls `CPhysics::StepForward` (0x5273a0) makes; the step's own frame words are not
/// staged. The depths are from the original's `sub esp, 0x1c`, saved registers, and the `push ebp` around its loop.
#[derive(Clone, Copy, Debug)]
pub struct StepStack {
    entry: u32,
}

impl StepStack {
    pub fn new(entry: u32) -> Self {
        Self { entry }
    }

    fn below(self, bytes: u32) -> u32 {
        self.entry.wrapping_sub(bytes)
    }

    pub fn first_init_pass(self) -> u32 {
        self.below(0x38)
    }

    pub fn loop_void(self) -> u32 {
        self.below(0x3c)
    }

    pub fn loop_arg(self) -> u32 {
        self.below(0x40)
    }

    pub fn work_slot_void(self) -> u32 {
        self.below(0x4c)
    }

    pub fn work_slot_arg(self) -> u32 {
        self.below(0x54)
    }
}

pub(super) const STEP_STATE_AT: u32 = 0x20;
pub(super) const STEP_SCRATCH_AT: u32 = 0x28;
pub(super) const STEP_NODE_NEXT_AT: u32 = 0x10;

/// The vtable slots `StepForward` calls on the nodes of the state's lists (names ours, by when the step calls them):
/// S20 before the body pass (`CSolid`'s is the substep child walk), S24 after it (`CSolid`'s returns at once), S48
/// on the first step and after the contacts (the entities' init walk), S54 after the contacts, S98 at the end of the
/// step on the second list. Then the solver's slot 2 (`solver_post`).
pub const PRE_STEP_SLOT: u32 = 0x20;
pub const POST_BODIES_SLOT: u32 = 0x24;
pub const INIT_PASS_SLOT: u32 = 0x48;
pub const POST_CONTACT_SLOT: u32 = 0x54;
pub const END_STEP_SLOT: u32 = 0x98;
pub const SOLVER_POST_SLOT: u32 = 0x08;

/// The current event-list head passed to `Telem70`, reloaded from the physics scratch after `PenCheck`.
pub fn step_scratch_events(store: &impl CoreStore, physics: u32) -> u32 {
    store.scratch_events(physics)
}
