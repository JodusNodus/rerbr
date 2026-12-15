//! The body's contact calls over the store: the contact worker, the vote, the impulse tail and the ring append.

use super::contact::{self, Contact, ContactHost};
use super::host::HostUnavailable;
use super::impulse::{self, ImpulseArgs};
use super::layout;
use super::store::RigidStore;
use super::vote::{self, ContactVoteHost};
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::physics_core::layout as core_layout;

/// The contact worker's outputs: the impulse pair's addresses (the force vector and the torque), and the force and
/// depth floats' addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactOut {
    pub force_out: u32,
    pub torque_out: u32,
    pub force: u32,
    pub depth: u32,
}

/// The contact `contact` (its record's words) with the range `range`. The body's inverse mass, the world's maximum
/// time step and the sample test (the hook and the contact-list flag) are read first; the writes are the depth, the force when it is
/// computed, and the pair on a hit. Returns 1 on a hit.
pub fn contact_worker<S: RigidStore>(
    store: &mut S,
    this: u32,
    out: ContactOut,
    contact: Contact,
    range: f32,
    host: &mut impl ContactHost,
) -> Result<u32, HostUnavailable> {
    let input = store.contact_input(this, contact, range);
    let r = contact::contact_step(&input, host)?;
    store.set_f32(out.depth, r.depth);
    if let Some(force) = r.force {
        store.set_f32(out.force, force);
    }
    let Some(i) = r.impulse else {
        return Ok(0);
    };
    store.store_row(out.force_out, i.force);
    for (k, v) in [i.torque.x, i.torque.y, i.torque.z].into_iter().enumerate() {
        store.set_f32(out.torque_out + 4 * k as u32, v);
    }
    Ok(1)
}

/// The vote over the body's `count` contacts into the force and torque outputs (written only when the body has a
/// list, `count` not `None`). Returns whether it hit.
pub fn contact_vote<S: RigidStore>(
    store: &mut S,
    count: Option<u32>,
    a: u32,
    b: u32,
    host: &mut impl ContactVoteHost,
) -> Result<u32, HostUnavailable> {
    let Some(v) = vote::vote(count, host)? else {
        return Ok(0);
    };
    store.store_row(a, v.force);
    store.store_row(b, v.torque);
    Ok(u32::from(v.hit))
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
    if core_layout::def_debug_flags(store.mem()) & RING_BIT != 0 && store.ring_tail(this) != 0 {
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
