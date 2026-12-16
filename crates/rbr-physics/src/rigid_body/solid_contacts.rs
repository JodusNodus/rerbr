//! The body's contact calls over the store: the contact worker, the vote, the impulse tail and the ring append.

use super::contact::{self, Contact, ContactHost, Impulse};
use super::host::HostUnavailable;
use super::impulse::{self, ImpulseArgs};
use super::layout;
use super::store::RigidStore;
use super::vote::{self, ContactVoteHost};
use crate::math::vec::Vec4;
use crate::mem::Mem;

/// The contact `contact` (its record's words) with the range `range`. The body's inverse mass, the world's maximum
/// time step and the sample test (the hook and the contact-list flag) are read first. The pair on a hit (the
/// original's depth and force outputs, and the torque's fourth lane, are read by no caller).
pub fn contact_worker<S: RigidStore>(
    store: &S,
    this: u32,
    contact: Contact,
    range: f32,
    host: &mut impl ContactHost,
) -> Result<Option<Impulse>, HostUnavailable> {
    let input = store.contact_input(this, contact, range);
    Ok(contact::contact_step(&input, host)?.impulse)
}

/// The vote over the body's `count` contacts (`None`: the body has no list): the summed force and torque when a
/// record hit (the original writes its outputs whenever there is a list; its callers read them only on a hit).
pub fn contact_vote(
    count: Option<u32>,
    host: &mut impl ContactVoteHost,
) -> Result<Option<(Vec4, Vec4)>, HostUnavailable> {
    Ok(vote::vote(count, host)?.filter(|v| v.hit).map(|v| (v.force, v.torque)))
}

/// The bit of the physics definition's debug word that lets the impulse tail append to a ring tail.
const RING_BIT: u32 = 0x0100_0000;

/// The impulse tail's callees, at their frame pointers.
pub trait ImpulseTailCalls<S = Mem> {
    /// The body's pose query on `body`: returns the body's pose.
    fn pose(&mut self, store: &mut S, body: u32) -> u32;
    /// Composes `point` with the walker's `matrix`: the composed point.
    fn compose(&mut self, store: &mut S, sp: u32, point: Vec4, matrix: u32) -> Vec4;
    /// The hook's call with the impulse's words, the pair's word and the composed point (the original's frame
    /// holds it at `out`).
    fn hook(&mut self, store: &mut S, sp: u32, hook: u32, call: HookCall);
    /// Appends to the ring tail.
    fn ring_append(&mut self, store: &mut S, ring: u32, args: [u32; 4]);
}

/// What the impulse tail gives the hook: the impulse's words, the pair's chosen word, and the point composed with the
/// body's pose, which the original's frame holds at `out`.
#[derive(Clone, Copy, Debug)]
pub struct HookCall {
    pub args: ImpulseArgs,
    pub pair: u32,
    pub composed: Vec4,
    pub out: u32,
}

/// The impulse tail, after the velocities. With a hook, the hook gets the point composed with the body's pose and
/// the call's other arguments. With the physics global's ring bit and a ring tail, the ring gets the point composed
/// with the body. Both composes write the same scratch word.
pub fn impulse_tail<S: RigidStore>(
    store: &mut S,
    this: u32,
    args: ImpulseArgs,
    frame: u32,
    calls: &mut impl ImpulseTailCalls<S>,
) {
    let point = args.point;
    let frame = layout::impulse_tail_frame(frame);
    let out = frame.composed;
    if store.hook(this) != 0 {
        let pose = calls.pose(store, this);
        let composed = calls.compose(store, frame.compose_sp, point, pose);
        let pair = store.hook_pair(args.materials);
        let word = if impulse::hook_takes_first(pair.third, pair.half) { pair.first } else { pair.second };
        let hook = store.hook(this);
        calls.hook(store, frame.hook_sp, hook, HookCall { args, pair: word, composed, out });
    }
    if store.debug_flags() & RING_BIT != 0 && store.ring_tail(this) != 0 {
        let composed = calls.compose(store, frame.compose_sp, point, this);
        store.store_row(out, composed);
        let ring = store.ring_tail(this);
        calls.ring_append(store, ring, [out, 0, 1.0f32.to_bits(), 0]);
    }
}

/// Appends to the ring at `ring`: the three words and the vector at `src` go in at the index, which then steps (see
/// [`impulse::ring_step`]). A full ring that does not wrap is left as it is. Returns the new index plus one
/// (wrapping), the new count, or the index (full).
pub fn ring_append<S: RigidStore>(store: &mut S, ring: u32, src: u32, words: [u32; 3]) -> u32 {
    let header = store.ring_header(ring);
    let Some((next, count)) = impulse::ring_step(header.wraps, header.index, header.count) else {
        return header.index;
    };
    store.store_ring_entry(ring, header.index, words, src);
    store.store_ring_cursor(ring, next, count);
    if header.wraps {
        next + 1
    } else {
        count
    }
}
