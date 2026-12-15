//! The collision event pool and `MakeEvent`'s payload. The calls on the event and its bodies (`E37EvOps`, `PlaneDiff`,
//! `InitFull`, `E33MakeEvent`) are `collision::events`, generic over `CollisionStore`.

use crate::store::Raw;

use super::event_pool::FREE_LIST_HEAD;

pub use crate::collision::events::{
    apply_event_impulse, init_full, make_event_at, query_event_bodies, relative_point_velocity, EventBodyHost,
};

/// `E37EvOps`'s body query (`query_event_bodies`, entered at `sp`): the two walks' outputs and the composed point in
/// its frame, and the entry stack pointers of the transforms, of the pair walks and the compose, and of the body's
/// six-word query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventQueryFrame {
    pub walk_a: u32,
    pub walk_b: u32,
    pub composed: u32,
    pub transform_sp: u32,
    pub walk_sp: u32,
    pub query_sp: u32,
}

pub fn event_query_frame(sp: u32) -> EventQueryFrame {
    let base = super::aligned(sp);
    EventQueryFrame {
        walk_a: base - 0x20,
        walk_b: base - 0x30,
        composed: base - 0x10,
        transform_sp: base - 0x48,
        walk_sp: base - 0x50,
        query_sp: base - 0x5c,
    }
}

/// `E37EvOps`'s impulse (`apply_event_impulse`, entered at `sp`): the entry stack pointer of the bodies' impulse
/// calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventImpulseFrame {
    pub impulse_sp: u32,
}

pub fn event_impulse_frame(sp: u32) -> EventImpulseFrame {
    let base = super::aligned(sp);
    EventImpulseFrame { impulse_sp: base - 0x54 }
}

/// `PlaneDiff` (`relative_point_velocity`, entered at `sp`): the entry stack pointer of the two sides' queries (their
/// velocities are values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointVelocityFrame {
    pub velocity_sp: u32,
}

pub fn point_velocity_frame(sp: u32) -> PointVelocityFrame {
    let base = super::aligned(sp) - 0x30;
    PointVelocityFrame { velocity_sp: base - 0xc }
}

/// The entry stack pointer of `InitFull`'s calls (`init_full`, entered at `sp`).
pub fn init_event_sp(sp: u32) -> u32 {
    super::aligned(sp) - 0x90
}

/// `E33MakeEvent`'s frame aligned from its entry stack pointer `sp`: the payload the initializer copies starts after
/// the header words, and its last word is never written.
pub fn make_event_frame(sp: u32) -> u32 {
    super::aligned(sp) - 0x60
}

/// The pool's events: 0x80 `CCollisionEvent`s (0xf0 bytes each) in `.data` from 0x8ef810, which `E37Flush5010`
/// (0x4f5010) keeps (it deletes only events outside them).
pub(crate) const POOL_EVENTS: u32 = 0x008e_f810;
const POOL_EVENT_COUNT: u32 = 0x80;
/// The size of a `CCollisionEvent` (`E36AllocEvent`'s argument).
pub const EVENT_SIZE: u32 = 0xf0;

/// Whether `event` is one of the pool's (its body and partner words are the held collision state's alone).
pub(crate) fn is_pool_event(event: u32) -> bool {
    let off = event.wrapping_sub(POOL_EVENTS);
    off < POOL_EVENT_COUNT * EVENT_SIZE && off.is_multiple_of(EVENT_SIZE)
}

/// The pool's events' addresses.
pub(crate) fn pool_events() -> impl Iterator<Item = u32> {
    (0..POOL_EVENT_COUNT).map(|k| POOL_EVENTS + EVENT_SIZE * k)
}

/// The pool's event records and its global words (the event count, the free list's head, tail and count), named:
/// retired from the image.
pub(crate) fn pool_ranges() -> impl Iterator<Item = (std::ops::Range<u32>, String)> {
    pool_events().map(|at| (at..at + EVENT_SIZE, format!("pool event {at:#x}"))).chain(std::iter::once((
        super::event_pool::EVENT_COUNT..super::event_pool::EVENT_COUNT + 16,
        "event pool lists".to_string(),
    )))
}

/// E37Prefill5340 (0x4f5340): `E37Flush5010`, then the pool's events pushed at the free list's head in address order
/// (`list::insert`'s stores; the asm keeps the head in a register and stores it last). The load (`CPhysics::CPhysics`)
/// finds the free list empty, where the flush does nothing; flushing a non-empty list is not ported.
pub fn prefill_pool<W: Raw + ?Sized>(mem: &mut W) {
    assert_eq!(mem.u32(FREE_LIST_HEAD), 0, "E37Flush5010 on a non-empty event pool is not ported");
    for k in 0..POOL_EVENT_COUNT {
        super::list::insert(mem, FREE_LIST_HEAD, POOL_EVENTS + EVENT_SIZE * k);
    }
}
