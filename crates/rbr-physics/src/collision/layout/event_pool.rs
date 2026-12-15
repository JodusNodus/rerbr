//! E33 collision event creation around the E37 event builder.

use crate::store::Raw;

use super::{BODY_GRID, GRID_TAG};

/// The partner slot E37EvOps::Emit4DC0 (0x4f4dc0) passes for the first body: the second slot's id and word (+0xa8,
/// +0xa4), or the first slot's (+0x8c, +0x90) when the second word is 0. Returns `(id, word)`.
pub fn partner_slot(second_word: u32, second_id: u32, first_id: u32, first_word: u32) -> (u32, u32) {
    if second_word == 0 {
        (first_id, first_word)
    } else {
        (second_id, second_word)
    }
}

pub(super) const EVENT_BASE_VTABLE: u32 = 0x0073_9558;
pub(crate) const EVENT_COUNT: u32 = 0x008e_f7f0;
pub(crate) const FREE_LIST_HEAD: u32 = 0x008e_f7f4;
pub(crate) const FREE_LIST_COUNT: u32 = 0x008e_f7fc;

/// The `CCollisionEvent` members the collision code reads and writes (rbr-recomp `notes/physics/contacts.md` 2a).
pub(crate) const EVENT_NEXT: u32 = 0x0c;
pub(crate) const EVENT_MATERIAL_A: u32 = 0x80;
pub(crate) const EVENT_PARTNER: u32 = 0x98;
pub(crate) const EVENT_BODY: u32 = 0xa0;
pub(crate) const EVENT_MATERIAL_B: u32 = 0xac;
pub(crate) const EVENT_FLAGS: u32 = 0xe4;
/// The event's contact points, plane, time and the walked point.
pub(crate) const EVENT_POINT_PARTNER: u32 = 0x60;
pub(crate) const EVENT_POINT_BODY: u32 = 0xc0;
pub(crate) const EVENT_PLANE: u32 = 0x70;
pub(crate) const EVENT_TIME: u32 = 0x94;
pub(crate) const EVENT_WALKED: u32 = 0xd0;
/// `CCollisionEvent::Vf1Cx` (0x4f52f0), the release `list::drain` runs on each event.
pub(crate) const EVENT_RELEASE: u32 = 0x4f52f0;
/// The words of a `CCollisionEvent`.
pub(crate) const EVENT_WORDS: usize = (super::events::EVENT_SIZE / 4) as usize;

/// `CCollisionEvent::InitFull`'s words: the links cleared, the handle on the root identity (the count one more than
/// the root's), the base table, the vectors and ids cleared, the tag, the payload (its word 14 is the partner at
/// +0x98), the body (+0xa0) and the kind in the flags.
pub fn init_event_words<W: Raw + ?Sized>(
    w: &mut W,
    event: u32,
    kind: u32,
    tag: u32,
    payload: &[u32; 16],
    body: u32,
    root_depth: impl FnOnce(&W, u32) -> u32,
) {
    for offset in [0x10, 0xc, 0x14] {
        w.set_u32(event + offset, 0);
    }
    // M_AFA0: the handle on the root identity, the count one more than the root's (two vtable stores, both
    // replaced).
    let root = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
    w.set_u32(event + 4, root);
    let count = if root == 0 { 0 } else { root_depth(w, root).wrapping_add(1) };
    w.set_u32(event + 8, count);
    w.set_u32(event, EVENT_BASE_VTABLE);
    for offset in [0x40, 0x44, 0x48, 0x4c, 0x50, 0x54, 0x58, 0x5c] {
        w.set_u32(event + offset, 0);
    }
    for offset in [0x80, 0x84, 0x88, 0xac, 0xb0, 0xb4] {
        w.set_u32(event + offset, 0);
    }
    w.set_u32(event + 0xe0, tag);
    w.set_u32(event + 0xa8, 0);
    w.set_u32(event + 0xa4, 0);
    for (k, word) in payload.iter().enumerate() {
        w.set_u32(event + 0x60 + 4 * k as u32, *word);
    }
    w.set_u32(event + EVENT_BODY, body);
    w.set_u32(event + EVENT_FLAGS, kind);
}

fn refresh_side<W: Raw + ?Sized>(
    mem: &mut W,
    event: u32,
    id0: u32,
    id1: u32,
    time: u32,
    body: u32,
    flags: u8,
    grid: u32,
) {
    // Retail's branch is `time < 0.5 ? id0 : id1`; reconstructed C++ uses the inverse.
    let selected_id = if mem.f32(event + time) < 0.5 { mem.u32(event + id0) } else { mem.u32(event + id1) };
    if selected_id == 0 && body != 0 && flags & 2 != 0 {
        mem.set_u32(event + id0, u32::from(mem.u8(grid + GRID_TAG)));
        mem.set_u32(event + id1, 0);
        mem.set_u32(event + time, 0.0f32.to_bits());
    }
}

/// E37Refresh4A20 (0x4f4a20) (name ours): refresh both material ids from their owning body's active grid tag,
/// taking the event's body (`+0xa0`) and partner (`+0x98`) with their flags and grids from the caller's typed store.
#[allow(clippy::too_many_arguments)]
pub fn refresh_materials_for<W: Raw + ?Sized>(
    mem: &mut W,
    event: u32,
    body: u32,
    body_flags: u8,
    body_grid: u32,
    partner: u32,
    partner_flags: u8,
    partner_grid: u32,
) {
    refresh_side(
        mem,
        event,
        EVENT_MATERIAL_A,
        EVENT_MATERIAL_A + 4,
        EVENT_MATERIAL_A + 8,
        partner,
        partner_flags,
        partner_grid,
    );
    refresh_side(mem, event, EVENT_MATERIAL_B, EVENT_MATERIAL_B + 4, EVENT_MATERIAL_B + 8, body, body_flags, body_grid);
}

/// E37Refresh4A20 (0x4f4a20) (name ours): refresh both material ids from their owning body's active grid tag.
pub fn refresh_materials<W: Raw + ?Sized>(mem: &mut W, event: u32) {
    let body = mem.u32(event + EVENT_BODY);
    let partner = mem.u32(event + EVENT_PARTNER);
    let (body_flags, body_grid) = if body != 0 { (mem.u8(body + 0x60), mem.u32(body + BODY_GRID)) } else { (0, 0) };
    let (partner_flags, partner_grid) =
        if partner != 0 { (mem.u8(partner + 0x60), mem.u32(partner + BODY_GRID)) } else { (0, 0) };
    refresh_materials_for(mem, event, body, body_flags, body_grid, partner, partner_flags, partner_grid);
}

/// E37Test4B20 (0x4f4b20): test for either of the event's two material flags.
pub fn is_suppressed<W: Raw + ?Sized>(mem: &W, event: u32) -> bool {
    mem.u32(event + EVENT_FLAGS) & 0x6000 != 0
}

/// CCollisionEvent::DtorBody (0x4f52c0): demote the vtable, release its count, and unlink its owner.
pub fn dtor_body<W: Raw + ?Sized>(mem: &mut W, event: u32) {
    mem.set_u32(event, EVENT_BASE_VTABLE);
    mem.set_u32(EVENT_COUNT, mem.u32(EVENT_COUNT).wrapping_sub(1));

    let link = event + 0x0c;
    let owner = mem.u32(link + 8);
    if owner != 0 {
        mem.set_u32(owner + 8, mem.u32(owner + 8).wrapping_sub(1));
        super::list::unlink(mem, link);
    }
}

/// CCollisionEvent::Vf1Cx (0x4f52f0) (name ours): demote and unlink, then with `flags` bit 0 return the event to the
/// free list. Returns `event`.
pub fn release_event<W: Raw + ?Sized>(mem: &mut W, event: u32, flags: u32) -> u32 {
    dtor_body(mem, event);
    if flags & 1 != 0 {
        // Retail stores the event pointer in the free-list node fields; the reconstructed C++'s
        // `this + 0xc` argument disagrees with the direct-call memory recordings.
        super::list::push_front(mem, event);
    }
    event
}

pub use crate::collision::events::{
    alloc_event, make_event, payload, AllocEventHost, MakeEventArgs, MakeEventHost, PlaneDiffHost,
};
