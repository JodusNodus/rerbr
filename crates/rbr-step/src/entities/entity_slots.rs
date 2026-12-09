//! The entities' small virtual slots: `CEntity`, `CDummyObject`, `CGround`, the exclusion test and the limit update.

use rbr_physics::entities::exclusion::{exclusion_test, ParentTest};
use rbr_physics::entities::ground;
use rbr_physics::entities::hinge_stops;
use rbr_physics::entities::layout;
use rbr_physics::entities::layout::DummyCalls;
use rbr_physics::entities::slots::{self, FlagDispatch};
use rbr_physics::entities::store::EntityStore;
use rbr_physics::math::vec::{clear_vec4, Vec3};
use rbr_physics::mem::Mem;
use rbr_physics::stage::layout::on_stage;

use super::EXCLUSION_TEST;
use crate::entities::Op;
use crate::rigid_body::with_solids;
use crate::{aligned_frame, Ctx, Decline, Host, Regs, Return};

fn entity_echo(_ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(rbr_physics::entities::frame::entity_result(r.ecx, r.stack[0], r.stack[1]), 8))
}

pub(super) fn entity_vf9c_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    entity_echo(ctx, r)
}

pub(super) fn entity_vfa0_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    entity_echo(ctx, r)
}

pub(super) fn entity_vfb0_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    entity_echo(ctx, r)
}

/// thiscall `(a, b, c, d, e)`, ret 0x14: `CEntity::VfE8` (0x519970, slot 58), `xor eax, eax`: no hit.
pub(super) fn entity_vf_e8(_ctx: &mut Ctx, _r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::zero_hook(), 0x14))
}

/// The parent's test `CEntity::E43_ExclF80` makes first, through the host: it enters 16 bytes below the entry (the saved
/// esi and edi and the pushed `other`).
struct ParentCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    sp: u32,
}

impl ParentTest for ParentCalls<'_> {
    fn parent_test(&mut self, parent: u32, other: u32) -> u32 {
        match exclusion_test_direct(self.host, &mut self.mem, self.sp, parent, other) {
            Some(eax) => eax,
            None => self.host.call_at(self.sp, EXCLUSION_TEST, parent, &[other]).eax,
        }
    }
}

/// thiscall `(other)`: `CEntity::E43_ExclF80`, 0 when the entity excludes `other` (eax).
pub(super) fn exclusion_test_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = ParentCalls { mem: ctx.mem.clone(), host: ctx.host, sp: r.esp - 0x10 };
    Ok(Return::void(exclusion_test_at(&mut calls, &ctx.mem, r.ecx, r.stack[0]), 4))
}

fn exclusion_test_at(calls: &mut ParentCalls, mem: &Mem, this: u32, other: u32) -> u32 {
    exclusion_test(calls, &layout::load_excluder(mem, this), &layout::load_excluder(mem, other))
}

/// `CEntity::E43_ExclF80` on `this` with `other` entered at `sp`, run here on the runner as its binding
/// (`exclusion_test_run`) would, the call's words written as the call writes them; `None` (nothing written) on a host
/// that runs the original.
pub(crate) fn exclusion_test_direct(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, other: u32) -> Option<u32> {
    if sp == 0 {
        return None;
    }
    let mut calls = ParentCalls { mem: mem.clone(), host, sp: sp - 0x10 };
    Some(exclusion_test_at(&mut calls, mem, this, other))
}

/// thiscall: `E43PairWalk::MFc10`, the old frame (eax).
pub(super) fn old_frame_of_run(_ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::old_frame_of(r.ecx), 0))
}

/// thiscall `(lo, hi)`: `CEntity::Vf120`, the jump to the entity's slot 0x11c with the same stack: the slot enters at
/// this entry's esp and pops the two words; eax is its.
pub(crate) const ENTITY_VF120: u32 = 0x519db0;

pub(super) fn vf120_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [lo, hi, ..] = r.stack;
    let eax = super::dispatch::entity_box(ctx.host, &mut ctx.mem, r.ecx, r.esp, lo, hi);
    Ok(Return::void(eax, 8))
}

/// thiscall `(lo, hi)`: `CDummyObject::Vf11C`, the dummy's box corners.
pub(super) fn dummy_vf11c(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [lo, hi, ..] = r.stack;
    layout::dummy_box(&mut ctx.mem, r.ecx, lo, hi);
    Ok(Return::void(0, 8))
}

/// The host calls of `CDummyObject::VfCC`, holding its frame (`frame`, its base): the origins fetched into `+0x1c`
/// and `+0xc` at `-0x10`, the hit handler at `-0x8`.
struct DummyCallsAt<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: u32,
}

impl DummyCalls for DummyCallsAt<'_> {
    fn origins(&mut self, a: u32, b: u32, arg: u32) -> [Vec3; 2] {
        [(a, self.frame + 0x1c), (b, self.frame + 0xc)].map(|(this, out)| {
            crate::entities::op(self.host, self.frame - 0x10, this, Op::FetchX { out, arg });
            Vec3::load(&self.mem, out)
        })
    }

    fn group_on_hit(&mut self, group: u32) {
        super::e90::build(self.host, &mut self.mem, self.frame - 0x8, group);
    }
}

/// `CDummyObject::VfCC` on the dummy entered at `entry` with `(a, b)`, as the binding runs it: the overlap of
/// the dummy's box with the span of the two origins. It returns 0 on every path, as the binding leaves it.
pub(crate) fn dummy_vf_cc_at(host: &dyn Host, mem: &mut Mem, dummy: u32, entry: u32, a: u32, b: u32) -> u32 {
    let frame = aligned_frame(entry).wrapping_sub(0x3c);
    let mut calls = DummyCallsAt { host, mem: mem.clone(), frame };
    layout::dummy_span_test(mem, dummy, a, b, &mut calls);
    0
}

/// thiscall `(a, b)`: `CDummyObject::VfCC` (0x6009b0), the overlap of the dummy's box with the span of the two origins.
/// It returns 0 on every path.
pub(super) fn dummy_vf_cc(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, ..] = r.stack;
    Ok(Return::void(dummy_vf_cc_at(ctx.host, &mut ctx.mem, r.ecx, r.esp, a, b), 8))
}

/// thiscall `(a, b)`, ret 8: `CEntity::VfCC` (0x519e90), eax 1.
pub(super) fn entity_vf_cc(_ctx: &mut Ctx, _r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::overlaps_box(), 8))
}

/// thiscall with eight arguments, ret 0x20: `CEntity::VfF0` (0x519eb0), `xor eax, eax`.
pub(super) fn entity_vf_f0(_ctx: &mut Ctx, _r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::zero_hook(), 0x20))
}

/// thiscall `(a, out)`, ret 8: `CEntity::E43Vf140` (0x519e20), `E09Vec4::Clear` of `out`. Eax is `out`.
pub(super) fn entity_vf140(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [_, out, ..] = r.stack;
    clear_vec4().store(&mut ctx.mem, out);
    Ok(Return::void(out, 8))
}

/// thiscall `(a, b, c)`, ret 12: `CEntity::VfD0` (0x519ea0), eax 0.
pub(super) fn entity_vf_d0(_ctx: &mut Ctx, _r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::penetration_response(), 12))
}

/// The host calls of `CEntity::E43VfD4`: the flags are read from the game's memory, and the slots are called at the depths
/// the original pushes them (`VfD8` and `VfDC` with five arguments enter 40 bytes below the entry esp, `Vf114` with none
/// enters 20 below).
struct FlagDispatchAt<'a> {
    mem: &'a mut Mem,
    host: &'a dyn Host,
    this: u32,
    esp: u32,
}

impl FlagDispatch for FlagDispatchAt<'_> {
    fn flags(&mut self) -> (u32, u8) {
        self.mem.entity_flags()
    }

    fn first_call(&mut self, args: [u32; 5]) -> u32 {
        let [a, b, other, _, list] = args;
        crate::entities::dispatch::edge_hits(
            self.host,
            &mut self.mem.clone(),
            self.this,
            self.esp.wrapping_sub(40),
            a,
            b,
            other,
            list,
        )
    }

    fn check(&mut self, e: u32) -> u32 {
        // Slot 0x114 goes to the kind dispatch, so its targets are never reached by address.
        crate::entities::dispatch::contact_check(self.host, self.mem, e)
    }

    fn second_call(&mut self, args: [u32; 5]) -> u32 {
        let [a, b, other, _, list] = args;
        crate::entities::dispatch::pair_pass(
            self.host,
            &mut self.mem.clone(),
            self.this,
            self.esp.wrapping_sub(40),
            a,
            b,
            other,
            list,
        )
    }
}

/// `CEntity::E43VfD4` on `this` entered at `entry` with its seven words, as the binding runs it: the two gated
/// dispatches on the entity. The words are staged where the call put them: the first two blocks are read by
/// address.
pub(crate) fn e43_vf_d4_at(host: &dyn Host, mem: &mut Mem, this: u32, entry: u32, args: [u32; 7]) -> u32 {
    let at = entry + 4;
    for (k, word) in args.into_iter().enumerate() {
        mem.set_u32(at + 4 * k as u32, word);
    }
    let mut calls = FlagDispatchAt { mem, host, this, esp: entry };
    slots::dispatch_by_flags(&mut calls, [at, at + 8, args[4], args[5], args[6]])
}

/// thiscall `(a, b, c, d, e, f, g)`: `CEntity::E43VfD4` (0x519ae0), the two gated dispatches on the entity. `a` and `c` are
/// passed to the callees as the addresses of the caller's argument slots.
pub(super) fn e43_vf_d4(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let args: [u32; 7] = r.stack[..7].try_into().expect("E43VfD4 has seven stack words");
    Ok(Return::void(e43_vf_d4_at(ctx.host, &mut ctx.mem, r.ecx, r.esp, args), 0x1c))
}

/// thiscall `(a, b)`: `CGround::VfCC`, which ignores its arguments: present (eax 1).
pub(super) fn ground_vf_cc(_ctx: &mut Ctx, _r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(ground::present() as u32, 8))
}

/// thiscall `(a, b, c, d, e)`, ret 0x14: `CGround::VfE8` (0x51c6f0), the ground's box probe (`layout::box_probe`).
pub(super) fn ground_vf_e8(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, _, record, ..] = r.stack;
    let eax = ground_box_test_at(ctx.host, &mut ctx.mem, r.ecx, r.esp, a, b, record);
    Ok(Return::void(eax, 0x14))
}

/// `CGround::VfE8` on the ground entered at `entry` with `(a, b, record)`.
pub(crate) fn ground_box_test_at(
    host: &dyn Host,
    mem: &mut Mem,
    ground: u32,
    entry: u32,
    a: u32,
    b: u32,
    record: u32,
) -> u32 {
    let mut calls = ProbeCallsAt { mem: mem.clone(), host, frame: aligned_frame(entry) };
    layout::box_probe(mem, ground, a, b, record, &mut calls)
}

/// The calls of `CGround::VfE8`, holding its frame: the two points fetched into `-0x50` and `-0x60` at `-0x7c`, the
/// query at `-0x80` with its 13 floats at `-0x40`, the copy at `-0x78`.
struct ProbeCallsAt<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl ground::ProbeCalls for ProbeCallsAt<'_> {
    fn transforms(&mut self, a: u32, b: u32, arg: u32) -> [Vec3; 2] {
        [(a, self.frame - 0x50), (b, self.frame - 0x60)].map(|(this, out)| {
            crate::entities::op(self.host, self.frame - 0x7c, this, Op::FetchX { out, arg });
            Vec3::load(&self.mem, out)
        })
    }

    fn query(&mut self, host: u32, [first, second]: [Vec3; 2]) -> Option<[f32; 13]> {
        let (first_at, second_at, out) = (self.frame - 0x50, self.frame - 0x60, self.frame - 0x40);
        first.store(&mut self.mem, first_at);
        second.store(&mut self.mem, second_at);
        // The collision system's slot 0 is a direct call with a vtable check, not an entity: no kind match.
        let entry = crate::enter(self.host, self.frame - 0x80);
        let hit = crate::collision::system_vf00_at(self.host, &mut self.mem, host, entry, first_at, second_at, out);
        (hit != 0).then(|| self.mem.f32s::<13>(out))
    }

    fn copy_hit(&mut self, to: u32) {
        // `E01Vec4::CopyFrom`, a leaf binding: the copy here, counted as its run.
        crate::collision::copy_vec4(self.host, &mut self.mem, to, self.frame - 0x40);
    }
}

/// thiscall: the empty hook (`ret`); eax is the caller's.
pub(crate) fn empty_hook_run(_ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(r.eax, 0))
}

/// The limit update's call on the limit object (0x52f450).
struct FlagCall<'a> {
    mem: Mem,
    host: &'a dyn Host,
    object: u32,
}

impl hinge_stops::Calls for FlagCall<'_> {
    fn mark_dirty(&mut self) {
        super::hinge::set_dirty(self.host, &mut self.mem, self.object);
    }
}

/// `CEntity` 0x51f280, the limit update (see `rbr_physics::entities::hinge_stops`).
pub(super) fn limit_update(host: &dyn Host, mem: &mut Mem, this: u32) {
    let mut flag = FlagCall { mem: mem.clone(), host, object: layout::limit_object(this) };
    with_solids(host, mem, |s| layout::limit_update_at(s, this, &mut flag));
}

/// thiscall `(index, f, b)`: the material table lookup by index (0x520240). A missing table clears only al of eax.
pub(super) fn sample_indexed_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [index, f, b, ..] = r.stack;
    let (f, b) = (f32::from_bits(f), f32::from_bits(b));
    let found = on_stage(&ctx.host.typed(), &ctx.mem, |stage| layout::sample_indexed(stage, r.ecx, index as u8, f, b));
    let eax = match found {
        layout::Indexed::Texel(texel) => texel,
        layout::Indexed::NoTable => r.eax & !0xff,
        layout::Indexed::OutOfRange => 0,
    };
    Ok(Return::void(eax, 12))
}

/// thiscall `(value)`: `CEntity::E43_ExclA060` (0x51a060).
pub(super) fn remove_exclusion_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    layout::remove_exclusion(&mut ctx.mem, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// `CSolid::E43ClearAcc` (0x529e60), the two accumulators cleared.
pub(super) fn clear_acc(host: &dyn Host, mem: &mut Mem, this: u32) -> u32 {
    with_solids(host, mem, |s| layout::clear_solid_accumulators(s, this))
}

/// thiscall, no stack arguments: `CSolid::E43ClearAcc` (0x529e60).
pub(super) fn clear_acc_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(clear_acc(ctx.host, &mut ctx.mem, r.ecx), 0))
}

/// thiscall `(a, b)`, `ret 8`: `CEntity::E43VfAC` (0x51a740), returns `a`.
pub(super) fn vf_ac(_: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(r.stack[0], 8))
}
