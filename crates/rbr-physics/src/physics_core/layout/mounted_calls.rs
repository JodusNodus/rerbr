//! `CMountedRigidBody::Vf64` (0x521740) and `Vf6c` (0x521d90): `physics_core::mounted` over the store. The calls they make
//! into the original are the host's.

use crate::math::vec::Vec4;

pub use crate::physics_core::mounted::{mounted_position_step, mounted_pull};

/// The calls `CMountedRigidBody::Vf64` makes, each entered at the stack pointer `sp` the original's call has.
pub trait MountedPullHost {
    /// `CSolid::E43Vf64` (0x52cb20) on the body: the path of a body without an owner. Returns its eax.
    fn solid_pull(&mut self, body: u32) -> u32;
    /// `CCar::WorldCompose` (0x4e6950) on the owner: the point at `point` into the owner's frame (`out` names the
    /// original's destination).
    fn world_compose(&mut self, owner: u32, point: Vec4, out: u32) -> Vec4;
    /// `E43PairWalk::MB560` on the walker: `row` through the owner (`out` names the original's destination).
    fn walk(&mut self, row: Vec4, owner: u32, out: u32) -> Vec4;
}

/// The calls `CMountedRigidBody::Vf6c` makes, each entered at the stack pointer `sp` the original's call has. Each
/// returns its eax.
pub trait MountedStepHost {
    /// `CSolid::E43Vf6C(dt)` (0x52cc30) on the body: the path of a body without an owner.
    fn solid_position_step(&mut self, body: u32, dt: f32) -> u32;
    /// `CMultiSignal1<const CSigMrRBodyEvent&>::Emit` (0x51f7c0) on the signal at `signal` (its payload unread).
    fn emit_event(&mut self, sp: u32, signal: u32) -> u32;
    /// `CMultiSignal1<const CSigMrRBodyState&>::Emit` (0x51f700) on the signal at `signal` (its payload unread).
    fn emit_state(&mut self, sp: u32, signal: u32) -> u32;
}

/// The frame of `Vf64` (0x521740): the esp its solid call is entered at, and the addresses naming its compose's and its
/// walk's outputs.
#[derive(Clone, Copy, Debug)]
pub struct PullFrame(u32);

impl PullFrame {
    pub fn new(frame: u32) -> Self {
        Self(frame)
    }

    pub fn solid_sp(self) -> u32 {
        self.0 - 4
    }

    /// The mount point composed into the owner's frame.
    pub fn composed(self) -> u32 {
        self.0 + 0x50
    }

    /// The walk's output.
    pub fn walked(self) -> u32 {
        self.0 + 0x60
    }
}

/// The frame of `Vf6c` (0x521d90): the esp its calls are entered at.
#[derive(Clone, Copy, Debug)]
pub struct StepFrame(u32);

impl StepFrame {
    pub fn new(frame: u32) -> Self {
        Self(frame)
    }

    pub fn solid_sp(self) -> u32 {
        self.0 - 8
    }

    pub fn emit_sp(self) -> u32 {
        self.0 - 8
    }
}
