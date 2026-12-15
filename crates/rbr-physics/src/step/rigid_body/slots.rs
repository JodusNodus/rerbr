//! `CSolid`'s small slots: the point velocity and accessors, the impulse (`E43Vf128`), the ring append, the damping
//! emit, the definition and state constructors, the scratch flush and sleep test, and the row transforms.

use crate::mem::Mem;
use crate::rigid_body::host::HostUnavailable;
use crate::rigid_body::impulse::{self, ImpulseArgs, ImpulseHost};
use crate::rigid_body::layout::{self, Def, SolidView, Vec4};
use crate::rigid_body::scratch::FlushHost;
use crate::rigid_body::store::RigidStore;
use crate::rigid_body::vote::{probe_ground, Vote, VoteHost};
use crate::stage::layout as stage_layout;
use crate::store::Raw;

use super::force_pass::vcall_at;
use super::{with_solids, SLOT_HOOK};
use crate::step::timekeeper::layout::APP;
use crate::step::{aligned_frame, Host};

/// `CSolid::Vf85` (0x52b870): the definition's flag as eax (0 or 1), on the held definitions.
pub(crate) fn vf85_at(host: &dyn Host, mem: &mut Mem, this: u32) -> u32 {
    host.ran_direct();
    with_solids(host, mem, |s| u32::from(layout::def_flag(s, this)))
}

/// `CSolid::E43Vf138` (0x52b990) on `this` with `(a, b, c, dp, e*, f*)`: the two dot products, on the vectors, the
/// gate and the two floats `e`, `f` held: their new values.
pub(crate) fn dot_products_at(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    vectors: [Vec4; 3],
    gate: u32,
    acc: [f32; 2],
) -> [f32; 2] {
    with_solids(host, mem, |s| layout::response_combine_at(s, this, vectors, gate, acc))
}

/// The original callees of `E43Vf128`, through the host, at the original's stack: the two transforms (`S30`, the body's
/// pose, and `MB560`), then the tail's (`layout::impulse_tail`). `frame` is the original's esp after its prologue.
struct ImpulseCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    body: u32,
    scratch: u32,
}

impl ImpulseHost for ImpulseCalls<'_> {
    /// `S30 (out*)`, then `MB560 (src*, pose, out*)` with the walker as ecx.
    fn transform_by_body(&mut self, v: Vec4) -> Vec4 {
        let (src, out) = (self.scratch + 0x40, self.scratch + 0x30);
        v.store(&mut self.mem, src);
        let pose = crate::step::entities::dispatch::frame_of(self.host, &self.mem, self.body);
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        let done = crate::step::entities::mb560(self.host, &mut self.mem, walker, v, pose, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
        done
    }

    /// `S30 (src*, walker, out*)`, then `MB560 (src*, walker, out*)` with the pose as ecx.
    fn transform_by_walker(&mut self, v: Vec4) -> Vec4 {
        let (src, out) = (self.scratch + 0x50, self.scratch + 0x60);
        v.store(&mut self.mem, src);
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        let pose = crate::step::entities::dispatch::frame_of(self.host, &self.mem, self.body);
        let done = crate::step::entities::mb560(self.host, &mut self.mem, pose, v, walker, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
        done
    }
}

impl layout::ImpulseTailCalls<SolidView<'_>> for ImpulseCalls<'_> {
    fn pose(&mut self, store: &mut SolidView, body: u32) -> u32 {
        crate::step::entities::dispatch::frame_of(self.host, store.mem(), body)
    }

    fn compose(&mut self, store: &mut SolidView, _sp: u32, point: Vec4, matrix: u32) -> Vec4 {
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        let row = point;
        // The composed point is written at the frame's out word; the hook takes it by value.
        let out = self.scratch + 0x70;
        crate::step::entities::compose_a(self.host, store.mem_mut(), walker, row, matrix, out)
    }

    fn hook(&mut self, store: &mut SolidView, sp: u32, hook: u32, call: layout::HookCall) {
        let target = layout::vtable_target(store.mem(), hook, SLOT_HOOK);
        if target == 0x4f12a0 || target == 0x4ec140 {
            // The damage handler reads the composed point and the event's point by value (it never reads the slip).
            let a = call.args;
            let impact = crate::car_body::layout::Impact {
                first: a.ids[0],
                second: a.ids[1],
                id: call.pair,
                length: a.size.to_bits(),
                word: a.slip_speed.to_bits(),
                at: call.composed,
                point: a.point,
            };
            if target == 0x4f12a0 {
                crate::step::car_body::damage_slot1_at(self.host, store.mem_mut(), hook, impact);
            } else {
                crate::step::car_body::damage_impact_scale_at(self.host, store.mem_mut(), hook, impact);
            }
            return;
        }
        // Another hook is called by address: the composed point and the slip are staged in the frame.
        let a = call.args;
        let (slip, point) = (call.out - 0x10, call.out - 0x20);
        crate::step::entities::store_row(self.host, store.mem_mut(), call.out, call.composed);
        crate::step::entities::store_row(self.host, store.mem_mut(), slip, a.slip);
        crate::step::entities::store_row(self.host, store.mem_mut(), point, a.point);
        let words = [a.ids[0], a.ids[1], call.pair, a.size.to_bits(), a.slip_speed.to_bits(), call.out, point, slip];
        vcall_at(store.mem(), self.host, sp, hook, SLOT_HOOK, &words);
    }

    fn ring_append(&mut self, store: &mut SolidView, ring: u32, args: [u32; 4]) {
        self.host.ran_direct();
        let [src, a, b, c] = args;
        layout::ring_append(store, ring, src, [a, b, c]);
    }
}

/// `CSolid::E43Vf128` (0x52a0e0) on `this` entered at `sp` with eight words: the impulse at the point, then the hook
/// and the ring tail (`layout::impulse_tail`).
pub(crate) fn solid_impulse_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, args: ImpulseArgs) {
    host.ran_direct();
    let esp = host.call_esp(sp);
    // The callee's own frame: its calls placed by the host (sp 0) land below it.
    let host = &crate::step::car_body::Frame::new(host, esp);
    let def = Def::load(&host.typed().defs.blocks, super::solid_word(host, mem, this + 0x34));
    let (mut body, point) = with_solids(host, mem, |s| (s.body(this), args.point));
    let mut calls = ImpulseCalls { mem: mem.clone(), host, body: this, scratch: aligned_frame(esp) - 0x80 };
    impulse::impulse(&mut body, &def, point, args.vector, &mut calls);
    let frame = calls.scratch;
    with_solids(host, mem, |s| {
        s.store_body(this, &body);
        layout::impulse_tail(s, this, args, frame, &mut calls)
    });
}

/// `CSolid::E43VfA0` (0x52ad10): subtract the current position, then transform the rows by the current matrix.
pub(super) fn e43vfa0_at(host: &dyn Host, mem: &mut Mem, this: u32, rows: u32, count: u32) -> u32 {
    host.ran_direct();
    with_solids(host, mem, |s| layout::rows_to_body(s, this, rows, count))
}

/// `E46Impulse::Impulse640` (0x529640) on `this` with `(dir*, penetration, mu)`: the brake-wall impulse's four-lane
/// accumulation.
pub(crate) fn clamp_velocity_along_at(host: &dyn Host, mem: &mut Mem, this: u32, dir: Vec4, penetration: f32, mu: f32) {
    host.ran_direct();
    with_solids(host, mem, |s| layout::clamp_velocity_along(s, this, dir, penetration, mu));
}

/// `CSolid::E43Vf20` (0x529200) on `this` with `arg`: the slot-8 jump to the entity walk on the body.
pub(crate) fn vf20_jump_at(host: &dyn Host, mem: &Mem, this: u32, arg: u32) -> u32 {
    host.ran_direct();
    layout::walk_children(this, arg, &mut super::Walks(host, mem))
}

/// The flush `E43Vf74` makes: the body's slot 0 (`E34Call0_0::S00`), a thiscall on the body through its vtable.
/// `eax` is the slot's result when it runs.
pub(super) struct Flush<'a> {
    pub(super) mem: Mem,
    pub(super) host: &'a dyn Host,
    pub(super) this: u32,
    pub(super) eax: Option<u32>,
}

impl FlushHost for Flush<'_> {
    fn flush(&mut self) -> Result<(), HostUnavailable> {
        self.eax = Some(crate::step::entities::dispatch::name(self.host, &self.mem, self.this));
        Ok(())
    }
}

/// The flush gate of `E43Vf70` and `E43Vf74`: the app's flags (the flush runs with bit 0x4000).
pub(super) fn flush_gate(host: &dyn Host, mem: &Mem) -> u32 {
    let app = mem.u32(APP);
    host.typed().core.drag_flags() | host.typed().defs.blocks.word(mem.u32(app + 0x24) + 0x160f4)
}

/// `CSolid::E43Vf74` (0x529ea0): the scratch accumulate, then the flush when the app's flags have bit 0x4000.
pub(crate) fn e43vf74_at(host: &dyn Host, mem: &mut Mem, this: u32, torque: Vec4) {
    host.ran_direct();
    let flags = flush_gate(host, mem);
    let mut flush = Flush { mem: mem.clone(), host, this, eax: None };
    with_solids(host, mem, |s| layout::scratch_accumulate(s, this, torque, flags, &mut flush))
        .expect("an original callee is unavailable");
}

/// `CSolid::E43VfAC` (0x52ad40): the body's matrix times the rows, stored back in place.
pub(super) fn transform_rows_at(host: &dyn Host, mem: &mut Mem, this: u32, rows: u32, count: u32) {
    host.ran_direct();
    with_solids(host, mem, |s| layout::transform_body_rows(s, this, rows, count));
}

/// `CSolid::E43VfB0` (0x52add0): the three-lane variant.
pub(super) fn transform_rows3_at(host: &dyn Host, mem: &mut Mem, this: u32, rows: u32, count: u32) {
    host.ran_direct();
    with_solids(host, mem, |s| layout::transform_body_rows3(s, this, rows, count));
}

/// `CSolid::E43VfA4` (0x52b110): the start quaternion plus the start position.
pub(super) fn quat_plus_rows_at(host: &dyn Host, mem: &mut Mem, this: u32, rows: u32, count: u32) -> u32 {
    host.ran_direct();
    with_solids(host, mem, |s| layout::quat_plus_body_rows(s, this, rows, count));
    rows
}

/// `CSolid::E43VfA8` (0x52b1f0): rows in the start pose's local frame.
pub(super) fn quat_diff_rows_at(host: &dyn Host, mem: &mut Mem, this: u32, rows: u32, count: u32) -> u32 {
    host.ran_direct();
    with_solids(host, mem, |s| layout::quat_diff_body_rows(s, this, rows, count));
    rows
}

/// `CSolid::E43VfB4` (0x52b2e0): transform by the start quaternion.
pub(super) fn quat_transform_rows_at(host: &dyn Host, mem: &mut Mem, this: u32, rows: u32, count: u32) -> u32 {
    host.ran_direct();
    with_solids(host, mem, |s| layout::quat_transform_body_rows(s, this, rows, count));
    rows
}

/// `CSolid::E43VfB8` (0x52b380): the alternate quaternion row order.
pub(super) fn quat_rows_b8_at(host: &dyn Host, mem: &mut Mem, this: u32, rows: u32, count: u32) -> u32 {
    host.ran_direct();
    with_solids(host, mem, |s| layout::body_rotate_rows(s, this, rows, count));
    rows
}

/// `CSolid::E43VfBC` (0x52aec0): the origin folded into the fourth lane.
pub(super) fn fold_rows_at(host: &dyn Host, mem: &mut Mem, this: u32, rows: u32, count: u32) -> u32 {
    host.ran_direct();
    with_solids(host, mem, |s| layout::fold_body_rows(s, this, rows, count));
    rows
}

/// `CSolid::E43Vf9C` (0x52ac80): the matrix scales the rows, then the origin is added to them; returns `rows`.
pub(super) fn scale_add_rows_at(host: &dyn Host, mem: &mut Mem, this: u32, rows: u32, n: u32) -> u32 {
    host.ran_direct();
    with_solids(host, mem, |s| layout::scale_add_rows(s, this, rows, n))
}

/// `Step77`'s vote, as the original makes it: the position by address (`pos_at`, the body's +0x140), the point in its
/// local at the aligned frame's -0x50 (the position copied, z lowered), the output in its local at -0x40 (the index
/// at +0x20, the scale at +0x30); the vote is entered at -0x70.
struct Step77Vote<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
    pos_at: u32,
}

impl VoteHost for Step77Vote<'_> {
    fn vote(&mut self, _pos: Vec4, point: Vec4) -> Result<Option<Vote>, HostUnavailable> {
        let (local, out) = (self.scratch - 0x50, self.scratch - 0x40);
        point.store(&mut self.mem, local);
        let system = stage_layout::CollisionQuery::BodyProbe.system(&self.mem);
        let voted = vcall_at(&self.mem, self.host, self.scratch - 0x70, system, 0, &[self.pos_at, local, out]).eax != 0;
        Ok(voted.then(|| Vote { index: self.mem.u32(out + 0x20), scale: self.mem.f32(out + 0x30) }))
    }
}

/// `CSolid::Step77` (0x529d30) on `body` with the drop `drop` as a value: the vote for the body's position lowered
/// by it (`vote::probe_ground`), returning the index word and the new drop the address form wrote through `a*`/`b*`.
pub(crate) fn probe_ground_at(
    host: &dyn Host,
    mem: &mut Mem,
    body: u32,
    drop: f32,
) -> crate::rigid_body::vote::GroundProbe {
    host.ran_direct();
    let esp = host.call_esp(0);
    let pos_at = body + 0x140;
    let mut vote = Step77Vote { mem: mem.clone(), host, scratch: aligned_frame(esp), pos_at };
    let pos = with_solids(host, mem, |s| s.row(pos_at));
    probe_ground(pos, drop, &mut vote).expect("an original callee is unavailable")
}
