//! The entities' small virtual slots: `CEntity`, `CDummyObject`, `CGround`, the exclusion test and the limit update.

use rbr_physics::entities::exclusion::{exclusion_test, ParentTest};
use rbr_physics::entities::ground;
use rbr_physics::entities::hinge_stops;
use rbr_physics::entities::layout;
use rbr_physics::entities::layout::DummyCalls;
use rbr_physics::entities::slots::{self, FlagDispatch};
use rbr_physics::entities::store::EntityStore;
use rbr_physics::math::vec::Vec3;
use rbr_physics::mem::Mem;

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

/// The parent's test `CEntity::E43_ExclF80` makes first, directly on the image.
struct ParentCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl ParentTest for ParentCalls<'_> {
    fn parent_test(&mut self, parent: u32, other: u32) -> u32 {
        exclusion_test_at(self.host, &mut self.mem, parent, other)
    }
}

/// `CEntity::E43_ExclF80` (0x519f80) on `this` with `other`: 0 when the entity excludes `other`.
pub(crate) fn exclusion_test_at(host: &dyn Host, mem: &mut Mem, this: u32, other: u32) -> u32 {
    host.ran_direct();
    let mut calls = ParentCalls { mem: mem.clone(), host };
    exclusion_test(&mut calls, &layout::load_excluder(mem, this), &layout::load_excluder(mem, other))
}

/// thiscall: `E43PairWalk::MFc10`, the old frame (eax).
pub(super) fn old_frame_of_run(_ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::old_frame_of(r.ecx), 0))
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

/// `CDummyObject::VfCC` (0x6009b0) on `dummy` entered at `entry` with `(a, b)`: the overlap of the dummy's box with
/// the span of the two origins. Returns 0 on every path.
pub(crate) fn dummy_overlaps_at(host: &dyn Host, mem: &mut Mem, dummy: u32, entry: u32, a: u32, b: u32) -> u32 {
    let frame = aligned_frame(entry).wrapping_sub(0x3c);
    let mut calls = DummyCallsAt { host, mem: mem.clone(), frame };
    layout::dummy_span_test(mem, dummy, a, b, &mut calls);
    0
}

/// The host calls of `CEntity::E43VfD4`: the flags are read from the game's memory, and the slots are called at the depths
/// the original pushes them (`VfD8` and `VfDC` with five arguments enter 40 bytes below the entry esp, `Vf114` with none
/// enters 20 below).
struct FlagDispatchAt<'a> {
    mem: &'a Mem,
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

/// `CEntity::E43VfD4` (0x519ae0) on `this` entered at `entry` with its seven arguments: the two gated dispatches on
/// the entity. `a`..`d` are staged at `entry + 4`..`entry + 0x10` so `a` and `c` can be passed by address.
pub(crate) fn body_pair_response_at(host: &dyn Host, mem: &mut Mem, this: u32, sp: u32, args: [u32; 7]) -> u32 {
    let entry = crate::enter(host, sp);
    for (i, word) in args[..4].iter().enumerate() {
        mem.set_u32(entry + 4 + 4 * i as u32, *word);
    }
    let [_, _, _, _, e, f, g] = args;
    let mut calls = FlagDispatchAt { mem, host, this, esp: entry };
    slots::dispatch_by_flags(&mut calls, [entry + 4, entry + 0xc, e, f, g])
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
        let target = layout::vtable_target(&self.mem, host, 0);
        let hit = if target == 0x4fe810 {
            crate::collision::system_vf00_at(
                self.host,
                &mut self.mem,
                self.frame - 0x80,
                host,
                first_at,
                second_at,
                out,
            )
        } else {
            self.host.call_at(self.frame - 0x80, target, host, &[first_at, second_at, out]).eax
        };
        (hit != 0).then(|| self.mem.f32s::<13>(out))
    }

    fn copy_hit(&mut self, to: u32) {
        // `E01Vec4::CopyFrom`, a leaf binding: the copy here, counted as its run.
        crate::collision::copy_vec4(self.host, &mut self.mem, to, self.frame - 0x40);
    }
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

/// `CSolid::E43ClearAcc` (0x529e60), the two accumulators cleared.
pub(crate) fn clear_acc(host: &dyn Host, mem: &mut Mem, this: u32) -> u32 {
    with_solids(host, mem, |s| layout::clear_solid_accumulators(s, this))
}

/// thiscall `(a, b)`, `ret 8`: `CEntity::E43VfAC` (0x51a740), returns `a`.
pub(super) fn vf_ac(_: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(r.stack[0], 8))
}
