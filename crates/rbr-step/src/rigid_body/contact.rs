//! The contacts: the vote and `BigA` (`rbr_physics::rigid_body::{vote, contact}`), and the force accumulate. The
//! contact list step (`BigB`) runs in the force pass (`force_pass`).

use rbr_physics::mem::Mem;
use rbr_physics::rigid_body::contact::{ContactHost, Impulse, SampleHook};
use rbr_physics::rigid_body::force::accumulate_force;
use rbr_physics::rigid_body::host::{BodyCalls, HostUnavailable};
use rbr_physics::rigid_body::layout::{self, Vec4};
use rbr_physics::rigid_body::store::RigidStore;
use rbr_physics::rigid_body::vote::ContactVoteHost;

use super::force_pass::{s30_at, SLOT_RESPONSE};
use super::slots::{flush_gate, Flush};
use super::{held_solids, on_solids, unavailable, with_solids, SAMPLE, SLOT_SAMPLE_HOOK, WALKER};
use crate::entities::Op;
use crate::timekeeper::layout::APP;
use crate::{aligned_frame, Ctx, Decline, Host, Regs, Return};

/// The vote's `BigA` calls, at the original's stack: `frame` is the vote's aligned locals after its callee-saves (the pair
/// at +0x20 and +0x30, the force at +0x1c, the depth at +0x18), `range` its third argument.
struct VoteCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
    frame: u32,
    range: u32,
}

impl ContactVoteHost for VoteCalls<'_> {
    fn contact(&mut self, k: u32) -> Result<Option<Impulse>, HostUnavailable> {
        let this = self.this;
        let e = with_solids(self.host, &mut self.mem, |s| layout::contact_record(s, this, k));
        let (a, b) = (self.frame + 0x20, self.frame + 0x30);
        let args = [a, b, self.frame + 0x1c, self.frame + 0x18, e, self.range];
        // `BigA`'s port, counted as its run. The call's words stay, as the call left them.
        let esp = crate::enter(self.host, &mut self.mem, self.frame - 0x1c, &args);
        let hit = big_a_at(self.host, &mut self.mem, esp, self.this, args) != 0;
        Ok(hit.then(|| Impulse { force: Vec4::load(&self.mem, a), torque: Vec4::load(&self.mem, b) }))
    }
}

/// thiscall `(a, b, range)`, eax: the contact vote over the body's list (`BigA` per record, at the original's stack).
pub(super) fn vf81x(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, range, ..] = r.stack;
    Ok(Return::void(contact_vote_at(ctx.host, &mut ctx.mem, r.ecx, r.esp, a, b, range), 12))
}

/// `Vf81x` on the held solid `this`, entered where a call at `sp` enters (its calls placed from there), counted as a run
/// ([`Host::ran_direct`]): it reads nothing of the stack but its arguments, and its callers (the force pass's and the
/// hinge solve's votes) read only its outputs. `None` per call and for another body, where the caller calls the host.
pub(crate) fn contact_vote_direct(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, args: [u32; 3]) -> Option<u32> {
    held_solids(host).held(this)?;
    host.ran_direct();
    let [a, b, range] = args;
    Some(contact_vote_at(host, mem, this, sp, a, b, range))
}

/// `Vf81x`'s body on `this` entered at `esp` (its calls placed from there).
fn contact_vote_at(host: &dyn Host, mem: &mut Mem, this: u32, esp: u32, a: u32, b: u32, range: u32) -> u32 {
    let mut calls = VoteCalls { mem: mem.clone(), host, this, frame: aligned_frame(esp) - 0x40, range };
    let count = crate::collision::contact_count(host, mem, this);
    with_solids(host, mem, |s| layout::contact_vote(s, count, a, b, &mut calls)).expect("the host answers every call")
}

/// `BigA`'s callees at the original's stack: `frame` is its aligned locals after its callee-saves (the frame point at
/// +0x40, the response at +0x20, the transform's source at +0x60, the offset at +0x30, the sample's words at +0x14 and
/// +0x18), `e` the contact and `a` the pair's first output.
struct ContactCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
    frame: u32,
    e: u32,
    a: u32,
}

impl BodyCalls for ContactCalls<'_> {
    /// Slot 80 `(frame point*, out*)`.
    fn response(&mut self, _point: Vec4) -> Vec4 {
        let target = layout::vtable_target(&self.mem, self.this, SLOT_RESPONSE);
        let args = [self.frame + 0x40, self.frame + 0x20];
        self.host.call_at(self.frame - 0xc, target, self.this, &args);
        Vec4::load(&self.mem, self.frame + 0x20)
    }

    /// Slot 12 (`S30`, `(a*)`), then `MB560 (src*, the body, a*)` on the walker.
    fn transform(&mut self, src: Vec4) -> Vec4 {
        let at = self.frame + 0x60;
        src.store(&mut self.mem, at);
        let body = s30_at(&self.mem, self.host, self.frame - 8, self.this, &[self.a]);
        let walker = self.mem.u32(WALKER);
        crate::entities::op(self.host, self.frame - 0x10, walker, Op::Mb560 { a: at, b: body, c: self.a });
        Vec4::load(&self.mem, self.a)
    }
}

impl ContactHost for ContactCalls<'_> {
    /// `ComposeA (e+0x40, walker, frame point*)` on the body.
    fn compose(&mut self, _vector: Vec4) -> Vec4 {
        let walker = self.mem.u32(WALKER);
        let op = Op::ComposeA { src: self.e + 0x40, o2: walker, out: self.frame + 0x40 };
        crate::entities::op(self.host, self.frame - 0x10, self.this, op);
        Vec4::load(&self.mem, self.frame + 0x40)
    }

    fn sample(&mut self) -> Result<(u32, u32), HostUnavailable> {
        let (first, second) = (self.frame + 0x14, self.frame + 0x18);
        self.host.call_at(self.frame - 0x10, SAMPLE, self.this, &[self.e + 0x40, first, second]);
        Ok((self.mem.u32(first), self.mem.u32(second)))
    }

    /// The offset's lanes x, y, z go to `frame + 0x30` (its lane w is the stack's, as the original's).
    fn sample_hook(&mut self, h: &SampleHook) -> Result<(), HostUnavailable> {
        let offset = self.frame + 0x30;
        for (k, v) in [h.offset.x, h.offset.y, h.offset.z].into_iter().enumerate() {
            self.mem.set_f32(offset + 4 * k as u32, v);
        }
        crate::fill_residue(&mut self.mem, offset + 0xc, 1);
        let hook = self.mem.u32(self.this + 0x3cc);
        let target = layout::vtable_target(&self.mem, hook, SLOT_SAMPLE_HOOK);
        let args =
            [h.first, h.second, h.id, h.length.to_bits(), h.reach.to_bits(), self.e + 0x40, self.frame + 0x40, offset];
        self.host.call_at(self.frame - 0x24, target, hook, &args);
        Ok(())
    }
}

/// thiscall `(a, b, force, depth, e, range)`, eax: the contact worker (`CSolid::BigA`), its calls at the original's stack.
pub(super) fn big_a(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let args = std::array::from_fn(|i| r.stack[i]);
    let eax = big_a_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, args);
    Ok(Return::void(eax, 0x18))
}

/// `CSolid::BigA` entered at `esp` with `(a, b, force, depth, e, range)`, as the binding runs it: eax.
pub(crate) fn big_a_at(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32, args: [u32; 6]) -> u32 {
    let [a, b, force, depth, e, range] = args;
    let mut calls = ContactCalls { mem: mem.clone(), host, this, frame: aligned_frame(esp) - 0x70, e, a };
    let out = layout::ContactOut { force_out: a, torque_out: b, force, depth };
    let contact = crate::collision::read_contact(host, mem, e);
    let range = f32::from_bits(range);
    with_solids(host, mem, |s| layout::contact_worker(s, this, out, contact, range, &mut calls))
        .expect("the host answers every call")
}

/// thiscall `(pp)`: the force accumulate (`CSolid::E43Vf70`, slot 28), then the flush under `E43Vf74`'s gate. eax is the
/// flush's result when it runs, else the app pointer the gate test left.
pub(super) fn e43vf70(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let (app, flags) = (ctx.mem.u32(APP), flush_gate(&ctx.mem));
    let (pp, mut body) = on_solids(ctx, |s| (s.row(r.stack[0]), s.body(r.ecx)));
    let mut flush = Flush { mem: ctx.mem.clone(), host: ctx.host, this: r.ecx, eax: None };
    accumulate_force(&mut body, pp, flags, &mut flush).map_err(unavailable)?;
    on_solids(ctx, |s| s.store_body(r.ecx, &body));
    Ok(Return::void(flush.eax.unwrap_or(app), 4))
}

// The quaternion helpers.
