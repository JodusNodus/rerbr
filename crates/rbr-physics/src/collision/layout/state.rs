//! E33 body definition, state, and scratch leaf helpers.

pub use crate::entities::layout::ENTITY_DEF_VTABLE;
use crate::mem::Mem;
pub use crate::ntweak::layout::{BASE_VTABLE, REAL_NAME, REAL_VTABLE};
use crate::store::records::Words;

pub const BODY_DEF_VTABLE: u32 = 0x737bc4;
pub const BODY_STATE_VTABLE: u32 = 0x737c34;
pub const BODY_SCRATCH_VTABLE: u32 = 0x737c8c;
pub const BODY_DEF_SIZE: usize = 0x20;
pub const STATE_OWNER: u32 = 0x30;
pub const STATE_REAL: u32 = 0x34;

/// CBody::CDef::CDef (0x4e0fd0).
pub fn body_def_ctor<W: Words + ?Sized>(mem: &mut W, this: u32, name: u32) -> u32 {
    mem.set_u32(this + 4, name);
    mem.set_u32(this + 8, 0);
    for offset in (0x0c..=0x18).step_by(4) {
        mem.set_u32(this + offset, 0);
    }
    mem.set_u32(this, BODY_DEF_VTABLE);
    this
}

/// CBody::CScratch::CScratch (0x4e3440).
pub fn scratch_ctor(mem: &mut Mem, scratch: u32) -> u32 {
    mem.set_u32(scratch, BODY_SCRATCH_VTABLE);
    scratch
}

/// CBody::CState::GetOwner (0x4e1100).
pub fn state_owner(mem: &Mem, state: u32) -> u32 {
    mem.u32(state + STATE_OWNER)
}

/// Calls outside CState::Unk44 (0x4e33e0, `reset_bounds`): the owner's slot-12 transform (`CEntity::Vf30`, slot 0x30)
/// and the grid's bound sync (`CColGrid::SyncGrid`, thiscall on the grid with `(transform, lower, upper)`). `lower` and
/// `upper` are addresses in game memory that the host reads and writes.
pub trait StateHost {
    /// The state object's owner back-pointer (`state + 0x30`): the image's, or the entity table's held word
    /// where a step holds it.
    fn state_owner(&mut self, mem: &Mem, state: u32) -> u32 {
        mem.u32(state + STATE_OWNER)
    }
    fn owner_transform(&mut self, owner: u32) -> u32;
    fn owner_grid(&mut self, mem: &Mem, owner: u32) -> u32 {
        mem.u32(owner + super::BODY_GRID)
    }
    /// Writes the empty-bounds sentinels into `lower` and `upper` (a body's state bounds at `+0x80/+0x90`, held in
    /// `Entities` when active).
    fn reset_bounds_words(&mut self, mem: &mut Mem, lower: u32, upper: u32, lower_val: u32, upper_val: u32) {
        for lane in 0..3 {
            mem.set_u32(lower + lane * 4, lower_val);
            mem.set_u32(upper + lane * 4, upper_val);
        }
    }
    fn sync_grid(&mut self, grid: u32, transform: u32, lower: u32, upper: u32) -> u32;
}
