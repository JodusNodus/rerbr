//! `CPhysics::StepForward` (0x5273a0) and its call sites' stack pointers.

pub use crate::physics_core::step::step_forward;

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
pub(super) const STEP_NODE_NEXT_AT: u32 = 0x10;

/// The vtable slots `StepForward` calls on the nodes of the state's lists that a detach calls too (names ours, by when
/// the step calls them): S48 on the first step and after the contacts (the entities' init walk), S54 after the
/// contacts. Then the solver's slot 2 (`solver_post`).
pub const INIT_PASS_SLOT: u32 = 0x48;
pub const POST_CONTACT_SLOT: u32 = 0x54;
pub const SOLVER_POST_SLOT: u32 = 0x08;
