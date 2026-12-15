//! `CPhysics::StepForward` (0x5273a0) and the stack words its call sites leave.

use crate::mem::Mem;
pub use crate::physics_core::step::step_forward;
use crate::physics_core::store::CoreStore;
use crate::store::Raw;

/// Stack slots at the call sites in `CPhysics::StepForward` (0x5273a0). These depths are from the original's
/// `sub esp, 0x1c`, saved registers, and the single `push ebp` around its substep loop.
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

    pub fn argument(self) -> u32 {
        self.entry.wrapping_add(4)
    }

    pub fn outer_channel(self) -> u32 {
        self.below(0x14)
    }

    pub fn outer_prof_local(self) -> u32 {
        self.below(0x34)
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

    pub fn work_entry(self) -> u32 {
        self.below(0x40)
    }

    pub fn work_slot_void(self) -> u32 {
        self.below(0x4c)
    }

    pub fn work_slot_arg(self) -> u32 {
        self.below(0x54)
    }

    pub fn work_saved_ebx(self) -> u32 {
        self.below(0x44)
    }

    pub fn work_saved_esi(self) -> u32 {
        self.below(0x48)
    }

    pub fn work_saved_edi(self) -> u32 {
        self.below(0x4c)
    }

    pub fn penetration_channel(self) -> u32 {
        self.below(0x1c)
    }

    pub fn penetration_prof_local(self) -> u32 {
        self.below(0x44)
    }

    pub fn reset_drive_part(self) -> u32 {
        self.below(0x2c)
    }

    fn base_local(self) -> u32 {
        self.below(0x24)
    }

    fn scaled_local(self) -> u32 {
        self.below(0x20)
    }

    fn step_local(self) -> u32 {
        self.below(0x28)
    }

    fn loop_saved_ebp(self) -> u32 {
        self.below(0x38)
    }

    fn exception_state(self) -> u32 {
        self.below(4)
    }

    fn outer_prof_return(self) -> u32 {
        self.below(0x2c)
    }

    fn penetration_prof_return(self) -> u32 {
        self.below(0x3c)
    }

    /// The SEH state at entry: clear. The frame's words are stack scratch by construction (the deepest
    /// slot is `below(0x54)`, the argument slot at `entry + 4`), registered as such for the survey
    /// summary so its reads and writes classify as scratch, not persistent state.
    pub(crate) fn enter(self, store: &mut impl Raw) {
        #[cfg(feature = "image-survey")]
        store.mem_mut().survey_scratch(std::slice::from_ref(&(self.below(0x54)..self.entry + 8)));
        store.set_u32(self.exception_state(), 0);
    }

    /// The step count the loop runs, which the original keeps in its argument slot.
    pub(crate) fn record_count(self, store: &mut impl Raw, count: u32) {
        store.set_u32(self.argument(), count);
    }

    /// The base step time and the collision window in the original's locals.
    pub(crate) fn record_interval(self, store: &mut impl Raw, base: f32, scaled: f32) {
        store.set_f32(self.base_local(), base);
        store.set_f32(self.scaled_local(), scaled);
    }

    /// The caller's `ebp`, which the original pushes around its substep loop.
    pub(crate) fn record_saved_frame(self, store: &mut impl Raw, ebp: u32) {
        store.set_u32(self.loop_saved_ebp(), ebp);
    }

    pub(crate) fn record_step(self, store: &mut impl Raw, step: u32) {
        store.set_u32(self.step_local(), step);
    }

    /// The return address of the loop's calls.
    pub(crate) fn seed_substep(self, store: &mut impl Raw) {
        store.set_u32(self.loop_void(), 0x0052_7482);
    }

    /// `Work5500`'s frame: its return address, the step time it is given, and the registers it saves.
    pub(crate) fn seed_integrate(self, store: &mut impl Raw, base: f32, physics: u32) {
        let work = self.work_entry();
        store.set_u32(work, 0x0052_74cf);
        store.set_u32(work + 4, base.to_bits());
        store.set_u32(self.work_saved_ebx(), 0);
        store.set_u32(self.work_saved_esi(), physics);
    }

    /// The return address and SEH state left by StepForward's final profiler exit.
    pub(crate) fn seed_exit(self, store: &mut impl Raw) {
        store.set_u32(self.exception_state(), u32::MAX);
        store.set_u32(self.outer_prof_return(), 0x0052_7687);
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

/// Mirrors the StepForward prologue and its direct profiler `Enter` call. The exception link at `entry-0xc` is left as
/// captured by the emulator; every other saved/local word below is set or initialized by the original instructions.
pub fn seed_step_forward_entry(mem: &mut Mem, stack: StepStack, ebx: u32, esi: u32, edi: u32, sample: u32, name: u32) {
    mem.set_u32(stack.exception_state(), u32::MAX);
    mem.set_u32(stack.below(8), 0x0071_7080);
    mem.set_u32(stack.below(0x2c), ebx);
    mem.set_u32(stack.below(0x30), esi);
    mem.set_u32(stack.below(0x34), edi);
    mem.set_u32(stack.below(0x38), 0);
    mem.set_u32(stack.below(0x3c), name);
    mem.set_u32(stack.below(0x40), sample);
    mem.set_u32(stack.below(0x44), 0x0052_73d3);
}

/// Mirrors the `Enter` call made for the nested penetration profiler sample.
pub fn seed_penetration_entry(mem: &mut Mem, stack: StepStack, sample: u32, name: u32) {
    mem.set_u32(stack.below(0x3c), 0);
    mem.set_u32(stack.below(0x40), name);
    mem.set_u32(stack.below(0x44), sample);
    mem.set_u32(stack.below(0x48), 0x0052_754e);
}

/// The return addresses and SEH state left by the original's two profiler exits.
pub fn seed_penetration_exit(mem: &mut Mem, stack: StepStack) {
    mem.set_u32(stack.penetration_prof_return(), 0x0052_7579);
}

/// The saved `EDI` word written by the body pass `Work5500` when its S6c/S58 pass has at least one node. StepForward has `EDI == 0`
/// when it enters Work5500 because its preceding list walk ended at the null link.
pub fn seed_body_pass_edi(mem: &mut Mem, stack: StepStack) {
    mem.set_u32(stack.work_saved_edi(), 0);
}

/// The current event-list head passed to `Telem70`, reloaded from the physics scratch after `PenCheck`.
pub fn step_scratch_events(store: &impl CoreStore, physics: u32) -> u32 {
    store.scratch_events(physics)
}
