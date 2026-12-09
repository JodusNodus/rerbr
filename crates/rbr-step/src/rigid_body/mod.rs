//! Bindings of the rigid-body ports (`rbr_physics::rigid_body`, exe 0x529200-0x52d700). The ABIs are the original's
//! (`src/rbr/RBR_E47_Math.cpp`, `src/rbr/RBR_E47_Def.cpp`, `src/rbr/RBR_E47_Slots.cpp`). The original callees the
//! ports leave to the caller are called through the host.

use rbr_physics::mem::Mem;
use rbr_physics::rigid_body::host::{EntityWalkHost, HostUnavailable};
use rbr_physics::rigid_body::rotation::MulHost;

use crate::Host;
use rbr_physics::entities::layout::Entities;
use rbr_physics::rigid_body::layout::SolidView;
use std::cell::Ref;

mod contact;
mod force_pass;
mod pose;
pub(crate) use quats::{load_quat, store_quat};
mod quats;
mod slots;
mod window;

use crate::entities::{EntityWalk, COPY16_WALK};
pub(crate) use contact::{contact_vote_at, e43vf70_at};
pub(crate) use force_pass::{e43vf64_at, response_at};
pub(crate) use pose::e43vf6c_at;
use rbr_physics::entities::tree::ChildCall;
pub(crate) use slots::{
    accumulate_direct, clamp_velocity_along_at, dot_products_at, solid_impulse_at, step76_at, step77_at, vf20_jump_at,
};
use slots::{
    e43vf74_at, e43vfa0_at, fold_rows_at, quat_diff_rows_at, quat_plus_rows_at, quat_rows_b8_at,
    quat_transform_rows_at, scale_add_rows_at, transform_rows3_at, transform_rows_at, vf85_at,
};
pub(crate) use window::{
    advance_rest_at, back_step_at, e43vf158_at, scratch_reset_after_entity_at, vf16_helper_at, vf17x_at,
};
use window::{e43vf90_at, e43vf94_at, window_start_at};

/// Runs `run` on the entity table as a step leaves it ([`with_solids`] on the binding's memory).
pub(crate) fn on_solids<T>(ctx: &mut crate::Ctx, run: impl FnOnce(&mut SolidView) -> T) -> T {
    with_solids(ctx.host, &mut ctx.mem, run)
}

/// Runs `run` on the entity table over `mem` as a step leaves it: held while the runner holds it, else every word on
/// the image (the per-call path, the boot's). The held words are borrowed one word at a time, so `run` may call the
/// host: a nested run reads and writes the same words.
pub(crate) fn with_solids<T>(host: &dyn Host, mem: &mut Mem, run: impl FnOnce(&mut SolidView) -> T) -> T {
    let t = host.typed();
    run(&mut SolidView::new(mem, &t.entities))
}

/// The word at `at` as a step leaves it: a held entity's if one names it, else the image's. For readers of a solid's
/// words outside the rigid body's bindings.
pub(crate) fn solid_word(host: &dyn Host, mem: &Mem, at: u32) -> u32 {
    host.typed().entities.read(at).unwrap_or_else(|| mem.u32(at))
}

/// The f32 at `at` as a step leaves it ([`solid_word`]).
pub(crate) fn solid_f32(host: &dyn Host, mem: &Mem, at: u32) -> f32 {
    f32::from_bits(solid_word(host, mem, at))
}

/// Stores the word at `at`: into a held entity if one names it, else the image.
pub(crate) fn set_solid_word(host: &dyn Host, mem: &mut Mem, at: u32, value: u32) {
    if !host.typed().entities.write(at, value) {
        mem.set_u32(at, value);
    }
}

/// The entity table the runner holds ([`on_solids`]).
pub(crate) fn held_solids(host: &dyn Host) -> Ref<'_, Entities> {
    Ref::map(host.typed(), |t| &t.entities)
}

/// The entity table the runner holds, by its new name.
pub(crate) fn held_entities(host: &dyn Host) -> Ref<'_, Entities> {
    held_solids(host)
}

pub const VF20_JUMP: u32 = 0x529200;
pub const VF16_HELPER: u32 = 0x52b6d0;
pub const VF17X: u32 = 0x529a50;
pub const E43VF74: u32 = 0x529ea0;
pub const E43VFAC: u32 = 0x52ad40;
pub const E43VFB0: u32 = 0x52add0;
pub const E43VFA4: u32 = 0x52b110;
pub const E43VFA8: u32 = 0x52b1f0;
pub const E43VFB4: u32 = 0x52b2e0;
pub const E43VFB8: u32 = 0x52b380;
pub const E43VFBC: u32 = 0x52aec0;
pub const E43VF70: u32 = 0x529340;
pub const E43VF64: u32 = 0x52cb20;
pub const E43VF6C: u32 = 0x52cc30;
pub const E43VFA0: u32 = 0x52ad10;
pub const E43VF90: u32 = 0x52bf30;
pub const E43VF94: u32 = 0x52c130;
pub const VF54_HELPER: u32 = 0x52b6b0;

/// The original callees the bindings call.
pub(crate) const OPERATOR_NEW: u32 = 0x70bec2; // operator new (cdecl: size)
const CELL_GRID: u32 = 0x8eb794; // the grid global `LookupTwin` reads
pub(crate) const DRIVE: u32 = 0x1659184; // the drive global `SampleBig` reads
pub(crate) const WALKER: u32 = 0x7cbb00; // the identity-node pointer global used by E43PairWalk
const COLLECT_OBJECT: u32 = 0x7c7040; // the E36 object `BigB` collects on (its content is ecx)
const SCRATCH_RESET: u32 = 0x529af0; // E47SolidScratch::Vf04 (thiscall: the scratch block), its slot 1
const VF85: u32 = 0x52b870; // CSolid::Vf85 (fastcall: the definition's word at +0x1ec is nonzero)
const SLOT_SAMPLE_HOOK: u32 = 0x8; // slot 2 of the hook at the body's +0x3cc (BigA's sample sink)
const SLOT_HOOK: u32 = 0x4; // slot 1 of the hook at the body's +0x3cc (E43Vf128's)

/// `E46Mat::Mul`'s operands live this far below the call's return address slot: the original's frame is there, and
/// the nested calls' frames are below (as in `collision`).
const SCRATCH_BELOW_ESP: u32 = 0x800;

/// Dispatch a rigid-body (`CSolid` / `E47*`) vtable call directly when `target` is one of its methods.
pub(crate) fn dispatch(host: &dyn Host, mem: &mut Mem, sp: u32, target: u32, this: u32, args: &[u32]) -> Option<u32> {
    match target {
        E43VFA0 => Some(e43vfa0_at(host, mem, this, args[0], args[1])),
        VF20_JUMP => Some(vf20_jump_at(host, mem, this, args[0])),
        VF16_HELPER => Some(vf16_helper_at(host, mem, this)),
        VF17X => {
            vf17x_at(host, mem, this);
            Some(0)
        }
        E43VF74 => {
            e43vf74_at(host, mem, this, args[0]);
            Some(0)
        }
        E43VFAC => {
            transform_rows_at(host, mem, this, args[0], args[1]);
            Some(0)
        }
        E43VFB0 => {
            transform_rows3_at(host, mem, this, args[0], args[1]);
            Some(0)
        }
        E43VFA4 => Some(quat_plus_rows_at(host, mem, this, args[0], args[1])),
        E43VFA8 => Some(quat_diff_rows_at(host, mem, this, args[0], args[1])),
        E43VFB4 => Some(quat_transform_rows_at(host, mem, this, args[0], args[1])),
        E43VFB8 => Some(quat_rows_b8_at(host, mem, this, args[0], args[1])),
        E43VFBC => Some(fold_rows_at(host, mem, this, args[0], args[1])),
        E43VF90 => Some(e43vf90_at(host, mem, sp, this)),
        E43VF94 => Some(e43vf94_at(host, mem, sp, this)),
        0x52c030 => Some(e43vf158_at(host, mem, sp, this)),
        VF54_HELPER => Some(scratch_reset_after_entity_at(host, mem, sp, this)),
        0x529dc0 => Some(window_start_at(host, mem, sp, this)),
        0x52ac80 => Some(scale_add_rows_at(host, mem, this, args[0], args[1])),
        E43VF6C => {
            e43vf6c_at(host, mem, sp, this, f32::from_bits(args[0]));
            Some(0)
        }
        E43VF70 => Some(e43vf70_at(host, mem, this, args[0])),
        E43VF64 => {
            let esp = crate::enter(host, sp);
            e43vf64_at(host, mem, esp, this);
            Some(0)
        }
        VF85 => Some(vf85_at(host, mem, this)),
        _ => None,
    }
}

/// `CSolid::E43Vf20`'s jump to the entity walk, on the image `mem`.
struct Walks<'a>(&'a dyn Host, &'a Mem);

impl EntityWalkHost for Walks<'_> {
    fn walk_entity(&mut self, body: u32, arg: u32) -> u32 {
        crate::entities::walk_at(self.0, self.1, 0, body, EntityWalk::Gated(ChildCall::Substep(arg)))
    }
}

/// `E46Mat::Mul` and the `CBody::Vf40` callees, through the host.
struct Callees<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl MulHost for Callees<'_> {
    fn mul(&mut self, m: [f32; 9], b: [f32; 9]) -> Result<[f32; 9], HostUnavailable> {
        self.host.ran_direct();
        Ok(rbr_physics::rigid_body::rotation::mul_rows(m, b))
    }
}

impl rbr_physics::collision::layout::body_hosts::BodyResetHost for Callees<'_> {
    fn reset_state(&mut self, state: u32) -> u32 {
        crate::collision::reset_state_at(self.host, &self.mem, 0, state)
    }

    fn reset_entity(&mut self, body: u32) -> u32 {
        crate::entities::walk_at(self.host, &self.mem, 0, body, EntityWalk::Name)
    }
}
