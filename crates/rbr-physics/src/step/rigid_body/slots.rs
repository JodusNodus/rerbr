//! `CSolid`'s small slots: the point velocity and accessors, the impulse (`E43Vf128`), the ring append, the damping
//! emit, the definition and state constructors, the scratch flush and sleep test, and the row transforms.

use crate::mem::Mem;
use crate::physics_core::layout::{self as core_layout};
use crate::rigid_body::force::accumulate_force;
use crate::rigid_body::host::HostUnavailable;
use crate::rigid_body::impulse::{self, ImpulseHost};
use crate::rigid_body::layout::{self, Def, SolidView, Vec4};
use crate::rigid_body::scratch::{FlushHost, FLUSH_BIT};
use crate::rigid_body::store::RigidStore;
use crate::rigid_body::vote::{probe_ground, Vote, VoteHost};
use crate::stage::layout as stage_layout;
use crate::store::Raw;

use super::force_pass::vcall_at;
use super::{held_solids, with_solids, E43VF70, E43VF74, SLOT_HOOK, WALKER};
use crate::step::entities::Op;
use crate::step::timekeeper::layout::APP;
use crate::step::{aligned_frame, Host};

/// `CSolid::Step76` (0x529c80) on `this`: the velocity of `point` on the body written to `out`.
pub(crate) fn step76_at(host: &dyn Host, mem: &mut Mem, this: u32, point: u32, out: u32) {
    host.ran_direct();
    with_solids(host, mem, |s| layout::point_velocity(s, this, point, out));
}

/// `CSolid::Vf85` (0x52b870): the definition's flag as eax (0 or 1).
pub(super) fn vf85_at(host: &dyn Host, mem: &Mem, this: u32) -> u32 {
    host.ran_direct();
    u32::from(layout::def_flag(mem, this))
}

/// `CSolid::E43Vf138` (0x52b990) on `this` with `(a, b, c, dp, e*, f*)`: the two dot products. Returns `e`.
pub(crate) fn dot_products_at(host: &dyn Host, mem: &mut Mem, this: u32, args: [u32; 6]) -> u32 {
    with_solids(host, mem, |s| layout::response_combine_at(s, this, args));
    args[4]
}

/// The original callees of `E43Vf128`, through the host, at the original's stack: the two transforms (`S30`, the body's
/// pose, and `MB560`), then the tail's (`layout::impulse_tail`). `frame` is the original's esp after its prologue.
struct ImpulseCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    body: u32,
    frame: u32,
}

impl ImpulseHost for ImpulseCalls<'_> {
    /// `S30 (out*)`, then `MB560 (src*, pose, out*)` with the walker as ecx.
    fn transform_by_body(&mut self, v: Vec4) -> Vec4 {
        let (src, out) = (self.frame + 0x40, self.frame + 0x30);
        v.store(&mut self.mem, src);
        let pose = crate::step::entities::dispatch::frame_of(self.host, &self.mem, self.body);
        let walker = self.mem.u32(WALKER);
        crate::step::entities::op(self.host, self.frame - 0x10, walker, Op::Mb560 { a: src, b: pose, c: out });
        Vec4::load(&self.mem, out)
    }

    /// `S30 (src*, walker, out*)`, then `MB560 (src*, walker, out*)` with the pose as ecx.
    fn transform_by_walker(&mut self, v: Vec4) -> Vec4 {
        let (src, out) = (self.frame + 0x50, self.frame + 0x60);
        v.store(&mut self.mem, src);
        let walker = self.mem.u32(WALKER);
        let pose = crate::step::entities::dispatch::frame_of(self.host, &self.mem, self.body);
        crate::step::entities::op(self.host, self.frame - 0x10, pose, Op::Mb560 { a: src, b: walker, c: out });
        Vec4::load(&self.mem, out)
    }
}

impl layout::ImpulseTailCalls<SolidView<'_>> for ImpulseCalls<'_> {
    fn pose(&mut self, store: &mut SolidView, _sp: u32, body: u32, _pushed: u32) -> u32 {
        crate::step::entities::dispatch::frame_of(self.host, store.mem(), body)
    }

    fn compose(&mut self, store: &mut SolidView, sp: u32, point: u32, matrix: u32, out: u32) {
        crate::step::entities::op(self.host, sp, store.mem().u32(WALKER), Op::ComposeA { src: point, o2: matrix, out });
    }

    fn hook(&mut self, store: &mut SolidView, sp: u32, hook: u32, args: [u32; 8]) {
        let target = layout::vtable_target(store.mem(), hook, SLOT_HOOK);
        if target == 0x4f12a0 {
            crate::step::car_body::damage_slot1_at(self.host, store.mem_mut(), sp, hook, args);
            return;
        }
        if target == 0x4ec140 {
            crate::step::car_body::damage_impact_scale_at(self.host, store.mem_mut(), sp, hook, args);
            return;
        }
        vcall_at(store.mem(), self.host, sp, hook, SLOT_HOOK, &args);
    }

    fn ring_append(&mut self, store: &mut SolidView, _sp: u32, ring: u32, args: [u32; 4]) {
        self.host.ran_direct();
        let [src, a, b, c] = args;
        layout::ring_append(store, ring, src, [a, b, c]);
    }
}

/// `CSolid::E43Vf128` (0x52a0e0) on `this` entered at `sp` with eight words: the impulse at the point, then the hook
/// and the ring tail (`layout::impulse_tail`).
pub(crate) fn solid_impulse_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, args: [u32; 8]) {
    let esp = crate::step::enter(host, sp);
    let host_frame = crate::step::car_body::Frame::new(host, esp);
    let [point, impulse, ..] = args;
    let def = Def::load(mem, mem.u32(this + 0x34));
    let (mut body, point, impulse) = with_solids(&host_frame, mem, |s| (s.body(this), s.row(point), s.row(impulse)));
    let mut calls = ImpulseCalls { mem: mem.clone(), host: &host_frame, body: this, frame: aligned_frame(esp) - 0x80 };
    impulse::impulse(&mut body, &def, point, impulse, &mut calls);
    let frame = calls.frame;
    with_solids(&host_frame, mem, |s| {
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
pub(crate) fn clamp_velocity_along_at(host: &dyn Host, mem: &mut Mem, this: u32, dir: u32, penetration: f32, mu: f32) {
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
        let target = self.mem.u32(self.mem.u32(self.this));
        self.eax = Some(crate::step::wheel::call_wheel(self.host, self.this, 0, target, self.this, &[]).eax);
        Ok(())
    }
}

/// The flush gate of `E43Vf70` and `E43Vf74`: the app's flags (the flush runs with [`FLUSH_BIT`]).
pub(super) fn flush_gate(mem: &Mem) -> u32 {
    let app = mem.u32(APP);
    mem.u32(app + 0x38) | mem.u32(mem.u32(app + 0x24) + 0x160f4)
}

/// The body's vtable slot at `slot` on the held solid `this` with the vector at `p`, when it is `CSolid::E43Vf70` or
/// `E43Vf74` (the force or scratch accumulate), run direct and counted as a run ([`Host::ran_direct`]) while the flush
/// gate is clear: their bindings read nothing of the stack but their argument, and their callers read neither the
/// call's words nor eax. False per call, for another body or target, or with the flush (the body's slot 0, a call
/// placed below the callee), where the caller calls the host.
pub(crate) fn accumulate_direct(host: &dyn Host, mem: &mut Mem, slot: u32, this: u32, p: u32) -> bool {
    let target = core_layout::vtable_target(mem, this, slot);
    let gate = flush_gate(mem);
    if !matches!(target, E43VF70 | E43VF74) || gate & FLUSH_BIT != 0 || held_solids(host).held(this).is_none() {
        return false;
    }
    host.ran_direct();
    let mut flush = Flush { mem: mem.clone(), host, this, eax: None };
    let done = with_solids(host, mem, |s| {
        if target == E43VF74 {
            return layout::scratch_accumulate(s, this, p, gate, &mut flush);
        }
        let (pp, mut body) = (s.row(p), s.body(this));
        accumulate_force(&mut body, pp, gate, &mut flush)?;
        s.store_body(this, &body);
        Ok(())
    });
    done.expect("the flush gate is clear");
    true
}

/// `CSolid::E43Vf74` (0x529ea0): the scratch accumulate, then the flush when the app's flags have bit 0x4000.
pub(super) fn e43vf74_at(host: &dyn Host, mem: &mut Mem, this: u32, pp: u32) {
    host.ran_direct();
    let flags = flush_gate(mem);
    let mut flush = Flush { mem: mem.clone(), host, this, eax: None };
    with_solids(host, mem, |s| layout::scratch_accumulate(s, this, pp, flags, &mut flush))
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
    frame: u32,
    pos_at: u32,
}

impl VoteHost for Step77Vote<'_> {
    fn vote(&mut self, _pos: Vec4, point: Vec4) -> Result<Option<Vote>, HostUnavailable> {
        let (local, out) = (self.frame - 0x50, self.frame - 0x40);
        point.store(&mut self.mem, local);
        let system = stage_layout::CollisionQuery::BodyProbe.system(&self.mem);
        let voted = vcall_at(&self.mem, self.host, self.frame - 0x70, system, 0, &[self.pos_at, local, out]).eax != 0;
        Ok(voted.then(|| Vote { index: self.mem.u32(out + 0x20), scale: self.mem.f32(out + 0x30) }))
    }
}

/// `CSolid::Step77` (0x529d30) on `body` at `sp` with `(a*, b*)`: the vote for the body's position lowered by `*b`
/// (`vote::probe_ground`).
pub(crate) fn step77_at(host: &dyn Host, mem: &mut Mem, sp: u32, body: u32, a: u32, b: u32) {
    let esp = crate::step::enter(host, sp);
    let pos_at = body + 0x140;
    let mut vote = Step77Vote { mem: mem.clone(), host, frame: aligned_frame(esp), pos_at };
    let pos = with_solids(host, mem, |s| s.row(pos_at));
    let out = probe_ground(pos, mem.f32(b), &mut vote).expect("an original callee is unavailable");
    mem.set_u32(a, out.index);
    mem.set_f32(b, out.drop);
}
