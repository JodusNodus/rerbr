//! The frame hooks of the current and old frames (`crate::entities::frame`, 0x519530-0x5197c0).

use crate::entities::frame::{Form, Hook, Owner};
use crate::entities::layout;
use crate::entities::store::EntityStore;
use crate::mem::Mem;

use super::{
    ENTITY_VF9C, ENTITY_VFA0, ENTITY_VFB0, FRAME_VF04, FRAME_VF08, FRAME_VF0C, FRAME_VF10, FRAME_VF14, OLD_FRAME_VF04,
    OLD_FRAME_VF08, OLD_FRAME_VF0C, OLD_FRAME_VF10,
};
use crate::entities::layout::Entities;
use crate::rigid_body::store::RigidStore;
use crate::step::rigid_body::{held_entities, E43VFAC, E43VFB0};
use crate::step::Host;

/// The call depth of a frame hook's owner slot: the original pushes its arguments after the saved esi.
const FRAME_CALL_DEPTH: u32 = 16;
const SOLID_SCALE_ADD_ROWS: u32 = 0x52ac80;

/// The frame's calls on its owner, through the host: the owner's hook slot with `this` the owner.
pub(super) struct FrameOwner<'a> {
    pub(super) mem: &'a mut Mem,
    pub(super) host: &'a dyn Host,
    pub(super) esp: u32,
}

impl Owner for FrameOwner<'_> {
    fn hook(&mut self, owner: u32, hook: Hook, form: Form, a: u32, b: u32) -> u32 {
        let sp = self.esp.wrapping_sub(FRAME_CALL_DEPTH);
        let target = layout::vtable_target(self.mem, owner, layout::frame_slot(hook, form));
        // `CSolid::E43Vf9C`, `E43VfAC` and `E43VfB0` (their bindings in `rigid_body` make no call) run here on the pure
        // host, on the solids' store (the owner's matrix and position, and rows that may be a solid's).
        use crate::rigid_body::layout as solid;
        if matches!(target, SOLID_SCALE_ADD_ROWS | E43VFAC | E43VFB0) && sp != 0 {
            let entities = held_entities(self.host);
            not_kept_on_held(self.host, &entities, owner + solid::POSITION, (0..b).map(|k| a + 16 * k));
            return solid_rows_in_place(
                &mut crate::rigid_body::layout::SolidView::new(self.mem, &entities),
                target,
                owner,
                a,
                b,
            );
        }
        // `CEntity::E43Vf9C`, `E43VfA0` and `E43VfB0`, which return `a` (`entity_echo`), likewise.
        if matches!(target, ENTITY_VF9C | ENTITY_VFA0 | ENTITY_VFB0) && sp != 0 {
            self.host.ran_direct();
            return crate::entities::frame::entity_result(owner, a, b);
        }
        crate::step::rigid_body::dispatch(self.host, self.mem, sp, target, owner, &[a, b])
            .or_else(|| super::dispatch_entity(self.host, self.mem, sp, target, owner, &[a, b]))
            .or_else(|| crate::step::car_body::dispatch(self.host, self.mem, sp, target, owner, &[a, b]))
            .unwrap_or_else(|| panic!("unknown entity frame owner hook {target:#x} at {owner:#x}"))
    }

    fn gate(&mut self, owner: u32) -> u32 {
        super::dispatch::takes_part(self.host, self.mem, owner)
    }

    fn frame_of(&mut self, _ent: u32) -> u32 {
        unreachable!("a frame hook asks no entity for its frame")
    }

    fn old_frame_of(&mut self, _ent: u32) -> u32 {
        unreachable!("a frame hook asks no entity for its old frame")
    }
}

/// `CSolid::E43Vf9C`, `E43VfAC` or `E43VfB0` (`target`) on the solid `owner` with `(a, b)`, on `store`; their eax.
fn solid_rows_in_place<S: RigidStore>(store: &mut S, target: u32, owner: u32, a: u32, b: u32) -> u32 {
    use crate::rigid_body::layout as solid;
    match target {
        SOLID_SCALE_ADD_ROWS => solid::scale_add_rows(store, owner, a, b),
        E43VFAC => {
            solid::transform_body_rows(store, owner, a, b);
            0
        }
        _ => {
            solid::transform_body_rows3(store, owner, a, b);
            0
        }
    }
}

/// Counts a run in place that reads or writes a held solid's words (at `first` or one of `rest`) as a run through the
/// host ([`Host::ran_direct`]), so the call memo, which sees only the image, keeps no call around it
/// (`crate::step::call_memo`).
fn not_kept_on_held(host: &dyn Host, entities: &Entities, first: u32, rest: impl IntoIterator<Item = u32>) {
    if entities.read(first).is_some() || rest.into_iter().any(|at| entities.read(at).is_some()) {
        host.ran_direct();
    }
}

/// `CEntityFrame::Vf04..Vf14` (`hook`) entered at `sp` on `this` with `(a, b)`: the owner's hook when the depth is
/// set; returns `a`.
pub(super) fn frame_hook_direct(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, a: u32, b: u32, hook: Hook) -> u32 {
    let esp = crate::step::enter(host, sp);
    let host_frame = crate::step::car_body::Frame::new(host, esp);
    let frame = mem.load_entity_frame(this);
    let mut owner = FrameOwner { mem, host: &host_frame, esp };
    crate::entities::frame::entity_hook(&frame, hook, a, b, &mut owner)
}

/// The hook of the `CEntityFrame` slot at `addr`.
pub(super) fn frame_hook_at(addr: u32) -> Option<Hook> {
    match addr {
        FRAME_VF04 => Some(Hook::One),
        FRAME_VF08 => Some(Hook::Two),
        FRAME_VF0C => Some(Hook::Three),
        FRAME_VF10 => Some(Hook::Four),
        FRAME_VF14 => Some(Hook::Five),
        _ => None,
    }
}

/// The hook of the `CEntityOldFrame` slot at `addr`.
pub(super) fn old_frame_hook_at(addr: u32) -> Option<Hook> {
    match addr {
        OLD_FRAME_VF04 => Some(Hook::One),
        OLD_FRAME_VF08 => Some(Hook::Two),
        OLD_FRAME_VF0C => Some(Hook::Three),
        OLD_FRAME_VF10 => Some(Hook::Four),
        _ => None,
    }
}

/// `CEntityOldFrame::Vf04..Vf10` (`hook`) entered at `sp` on `this` with `(a, b)`: chooses form X or Y from its
/// owner's gate; returns `a`.
pub(super) fn old_frame_hook_direct(
    host: &dyn Host,
    mem: &mut Mem,
    sp: u32,
    this: u32,
    a: u32,
    b: u32,
    hook: Hook,
) -> u32 {
    let esp = crate::step::enter(host, sp);
    let host_frame = crate::step::car_body::Frame::new(host, esp);
    let frame = mem.load_entity_frame(this);
    let mut owner = FrameOwner { mem, host: &host_frame, esp };
    crate::entities::frame::old_hook(&frame, hook, a, b, &mut owner)
}
