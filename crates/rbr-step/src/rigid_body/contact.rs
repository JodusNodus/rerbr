//! The contacts: the vote and `BigA` (`rbr_physics::rigid_body::{vote, contact}`), and the contact list step `BigB` and
//! the force accumulate.

use rbr_physics::mem::Mem;
use rbr_physics::rigid_body::contact::{ContactHost, Impulse, SampleHook};
use rbr_physics::rigid_body::contact_list::{contact_list_step, Event, ListHost, Record};
use rbr_physics::rigid_body::force::accumulate_force;
use rbr_physics::rigid_body::host::{BodyCalls, HostUnavailable};
use rbr_physics::rigid_body::layout::{self, Vec4};
use rbr_physics::rigid_body::store::RigidStore;
use rbr_physics::rigid_body::vote::ContactVoteHost;

use super::force_pass::{s30_at, SLOT_RESPONSE};
use super::slots::{flush_gate, Flush};
use super::{
    held_solids, on_solids, unavailable, with_solids, COLLECT_OBJECT, RETIRE_A, SAMPLE,
    SCRATCH_BELOW_ESP, SIGNALS, SLOT_SAMPLE_HOOK, WALKER,
};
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
    let mut calls =
        ContactCalls { mem: mem.clone(), host, this, frame: aligned_frame(esp) - 0x70, e, a };
    let out = layout::ContactOut { force_out: a, torque_out: b, force, depth };
    let contact = crate::collision::read_contact(host, mem, e);
    let range = f32::from_bits(range);
    with_solids(host, mem, |s| layout::contact_worker(s, this, out, contact, range, &mut calls))
        .expect("the host answers every call")
}

/// The calls the contact list step makes outside the body (`BodyCalls`, `ListHost`), as the original makes them. The
/// body is not changed by the step, so the calls read it in memory. The list and the other temps are in scratch memory
/// below the call.
struct ListCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
    scratch: u32,
}

impl BodyCalls for ListCalls<'_> {
    fn response(&mut self, point: Vec4) -> Vec4 {
        let (at, out) = (self.scratch + 0x50, self.scratch + 0x40);
        point.store(&mut self.mem, at);
        let slot80 = self.mem.u32(self.mem.u32(self.this) + 4 * 80);
        self.host.call(slot80, self.this, &[at, out]);
        Vec4::load(&self.mem, out)
    }

    fn transform(&mut self, src: Vec4) -> Vec4 {
        let (a, c) = (self.scratch + 0x60, self.scratch + 0x70);
        src.store(&mut self.mem, a);
        let slot12 = self.mem.u32(self.mem.u32(self.this) + 4 * 12);
        self.host.call(slot12, self.this, &[]);
        crate::entities::op(self.host, 0, self.mem.u32(WALKER), Op::Mb560 { a, b: self.this, c });
        Vec4::load(&self.mem, c)
    }
}

impl ListHost for ListCalls<'_> {
    fn collect(&mut self) -> Result<Option<Vec<Record>>, HostUnavailable> {
        let (list, count) = (self.scratch + 0xe0, self.scratch + 0xe4);
        let object = self.mem.u32(COLLECT_OBJECT);
        // `E36Collect`'s port, counted as its run.
        let esp = crate::enter(self.host, &mut self.mem, 0, &[self.this, list, count]);
        let found = crate::collision::collect_at(self.host, &mut self.mem, esp, object, self.this, list, count);
        if found == 0 {
            return Ok(None);
        }
        let records = layout::contact_records(&self.mem, self.mem.u32(list), self.mem.u32(count));
        Ok(Some(records))
    }

    fn retire(&mut self) -> Result<(), HostUnavailable> {
        self.host.call(RETIRE_A, self.this, &[]);
        Ok(())
    }

    fn apply_force(&mut self, force: Vec4) -> Result<(), HostUnavailable> {
        self.apply(28, force, 0x80);
        Ok(())
    }

    fn apply_torque(&mut self, torque: Vec4) -> Result<(), HostUnavailable> {
        self.apply(29, torque, 0x90);
        Ok(())
    }

    fn emit(&mut self, event: &Event) -> Result<(), HostUnavailable> {
        let at = self.scratch + 0xa0;
        layout::store_event(&mut self.mem, at, event);
        let signal = self.mem.u32(SIGNALS) + 0xadc8;
        // BigB's call (0x52c500) of the emit, which NGP retargets (to 0x100edbf0)
        let target = crate::ngp::Call::BodyEvent.address();
        self.host.call(target, signal, &[at]);
        Ok(())
    }
}

impl ListCalls<'_> {
    /// The body's slot `slot` with the vector at scratch `at` (the applies: the accumulator's, and the flush's).
    fn apply(&mut self, slot: u32, v: Vec4, at: u32) {
        let at = self.scratch + at;
        v.store(&mut self.mem, at);
        let target = self.mem.u32(self.mem.u32(self.this) + 4 * slot);
        self.host.call(target, self.this, &[at]);
    }
}

/// thiscall, no stack arguments: the contact list step (`CSolid::BigB`). The list comes from `E36Collect` (collision's
/// binding, when it is bound); the step's calls on the body go through the original.
pub(super) fn big_b(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let body = on_solids(ctx, |s| s.body(r.ecx));
    let mut calls = ListCalls { mem: ctx.mem.clone(), host: ctx.host, this: r.ecx, scratch: r.esp - SCRATCH_BELOW_ESP };
    contact_list_step(&body, &mut calls).map_err(unavailable)?;
    Ok(Return::void(0, 0))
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
