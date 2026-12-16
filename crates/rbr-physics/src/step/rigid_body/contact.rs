//! The contacts: the vote and `BigA` (`crate::rigid_body::{vote, contact}`), and the force accumulate. The
//! contact list step (`BigB`) runs in the force pass (`force_pass`).

use crate::mem::Mem;
use crate::rigid_body::contact::{ContactHost, Impulse, SampleHook};
use crate::rigid_body::force::accumulate_force;
use crate::rigid_body::host::{BodyCalls, HostUnavailable};
use crate::rigid_body::layout::{self, Vec4};
use crate::rigid_body::store::RigidStore;
use crate::rigid_body::vote::ContactVoteHost;

use super::slots::{flush_gate, Flush};
use super::{with_solids, SLOT_SAMPLE_HOOK};
use crate::step::timekeeper::layout::APP;
use crate::step::{aligned_frame, Host};

/// The vote's `BigA` calls, at the original's stack: `frame` is the vote's aligned locals after its callee-saves (the
/// pair's first output, `BigA`'s transform placement, at +0x20), `range` its third argument.
struct VoteCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
    scratch: u32,
    range: f32,
}

impl ContactVoteHost for VoteCalls<'_> {
    fn contact(&mut self, k: u32) -> Result<Option<Impulse>, HostUnavailable> {
        let this = self.this;
        let e = with_solids(self.host, &mut self.mem, |s| layout::contact_record(s, this, k));
        // `BigA`'s port, counted as its run.
        self.host.ran_direct();
        let esp = self.host.call_esp(self.scratch - 0x1c);
        Ok(big_a_at(self.host, &mut self.mem, esp, self.this, self.scratch + 0x20, e, self.range))
    }
}

/// `CSolid::Vf81x` (0x52c510) on `this`, entered at `sp` with its outputs and `range`: the contact vote over the
/// body's list, the summed force and torque when a record hit.
pub(crate) fn contact_vote_at(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, range: f32) -> Option<(Vec4, Vec4)> {
    host.ran_direct();
    let esp = host.call_esp(sp);
    let mut calls = VoteCalls { mem: mem.clone(), host, this, scratch: aligned_frame(esp) - 0x40, range };
    let count = crate::step::collision::contact_count(host, mem, this);
    layout::contact_vote(count, &mut calls).expect("the host answers every call")
}

/// `BigA`'s callees at the original's stack: `frame` is its aligned locals after its callee-saves (the frame point at
/// +0x40, the response at +0x20, the transform's source at +0x60, the offset at +0x30, the sample's words at +0x14 and
/// +0x18), `e` the contact and `a` the pair's first output.
struct ContactCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
    scratch: u32,
    e: u32,
    a: u32,
    /// The frame point `compose` made (the original's slot at `scratch + 0x40`).
    point: Vec4,
    /// The contact's composed point (the row's `+0x40`).
    composed: Vec4,
}

impl BodyCalls for ContactCalls<'_> {
    /// Slot 80 `(frame point*, out*)`: the response through the kind dispatch.
    fn response(&mut self, point: Vec4) -> Vec4 {
        // The fourth lane is `RESIDUE`: nothing reads it (NaN-fill verdict, notes/physics.md).
        let (velocity, w) =
            crate::step::entities::dispatch::response(self.host, &mut self.mem, self.this, self.scratch - 0xc, point);
        velocity.extend(w.unwrap_or(f32::from_bits(crate::step::RESIDUE)))
    }

    /// Slot 12 (`S30`, `(a*)`), then `MB560 (src*, the body, a*)` on the walker (the source slot, `scratch + 0x60`,
    /// and `a`, which the pair's force overwrites, are values).
    fn transform(&mut self, src: Vec4) -> Vec4 {
        let body = crate::step::entities::dispatch::frame_of(self.host, &self.mem, self.this);
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        crate::step::entities::mb560(self.host, &mut self.mem, walker, src, body, self.a)
    }
}

impl ContactHost for ContactCalls<'_> {
    /// `ComposeA (e+0x40, walker, frame point*)` on the body.
    fn compose(&mut self, _vector: Vec4) -> Vec4 {
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        let done = crate::step::entities::compose_a(
            self.host,
            &mut self.mem,
            self.this,
            self.composed,
            walker,
            self.scratch + 0x40,
        );
        self.point = done;
        done
    }

    fn sample(&mut self) -> Result<(u32, u32), HostUnavailable> {
        let [second, first] = crate::step::car_body::collide6000_at(self.host, &mut self.mem, self.this, self.composed);
        Ok((first, second))
    }

    /// The offset's lanes x, y, z go to `frame + 0x30` (its lane w is the stack's, as the original's).
    fn sample_hook(&mut self, h: &SampleHook) -> Result<(), HostUnavailable> {
        let hook = super::solid_word(self.host, &self.mem, self.this + 0x3cc);
        let target = layout::vtable_target(&self.mem, hook, SLOT_SAMPLE_HOOK);
        // The hook's eighth word (the offset's address) is never read by the damage handler's slots.
        let at = self.composed;
        let impact = crate::car_body::layout::Impact {
            first: h.first,
            second: h.second,
            id: h.id,
            length: h.length.to_bits(),
            word: h.reach.to_bits(),
            at,
            point: self.point,
        };
        if target == 0x4ec140 {
            crate::step::car_body::damage_impact_scale_at(self.host, &mut self.mem, hook, impact);
            return Ok(());
        }
        if target == 0x4f12a0 {
            crate::step::car_body::damage_slot1_at(self.host, &mut self.mem, hook, impact);
            return Ok(());
        }
        // Another hook is called by address, with the words it would find on the stack.
        let offset = self.scratch + 0x30;
        for (k, v) in [h.offset.x, h.offset.y, h.offset.z].into_iter().enumerate() {
            self.mem.set_f32(offset + 4 * k as u32, v);
        }
        crate::step::fill_residue(&mut self.mem, offset + 0xc, 1);
        self.point.store(&mut self.mem, self.scratch + 0x40);
        let args = [
            h.first,
            h.second,
            h.id,
            h.length.to_bits(),
            h.reach.to_bits(),
            self.e + 0x40,
            self.scratch + 0x40,
            offset,
        ];
        self.host.call_at(self.scratch - 0x24, target, hook, &args);
        Ok(())
    }
}

/// `CSolid::BigA` entered at `esp` on the contact `e` with `range` (`a`, its first output, placed): the pair on a hit.
pub(crate) fn big_a_at(
    host: &dyn Host,
    mem: &mut Mem,
    esp: u32,
    this: u32,
    a: u32,
    e: u32,
    range: f32,
) -> Option<Impulse> {
    let contact = crate::step::collision::read_contact(host, mem, e);
    let mut calls = ContactCalls {
        mem: mem.clone(),
        host,
        this,
        scratch: aligned_frame(esp) - 0x70,
        e,
        a,
        point: Vec4::default(),
        composed: contact.vector,
    };
    with_solids(host, mem, |s| layout::contact_worker(s, this, contact, range, &mut calls))
        .expect("the host answers every call")
}

/// `CSolid::E43Vf70` (0x529340, slot 28) on `this` with `pp`, then the flush under `E43Vf74`'s gate.
pub(crate) fn e43vf70_at(host: &dyn Host, mem: &mut Mem, this: u32, force: Vec4) -> u32 {
    host.ran_direct();
    let (app, flags) = (mem.u32(APP), flush_gate(host, mem));
    let mut body = with_solids(host, mem, |s| s.body(this));
    let mut flush = Flush { mem: mem.clone(), host, this, eax: None };
    accumulate_force(&mut body, force, flags, &mut flush).expect("an original callee is unavailable");
    with_solids(host, mem, |s| s.store_body(this, &body));
    flush.eax.unwrap_or(app)
}

// The quaternion helpers.
