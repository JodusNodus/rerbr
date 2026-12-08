//! The collision solver and its events: contact rows, penetration correction, due events, impulses, event build.

use rbr_physics::collision::layout::event_pool::{self as event, PlaneDiffHost};
use rbr_physics::collision::layout::solver_hosts::{ImpulseHost, SolverHost};
use rbr_physics::collision::layout::CollisionView;
use rbr_physics::collision::layout::EventBodyHost;
use rbr_physics::collision::layout::{self, list};
use rbr_physics::math::vec::Vec3;
use rbr_physics::mem::Mem;
use rbr_physics::store::Raw;

use super::{on_collision, Callees};
use super::{COLL_EVENT_INIT_FULL, E36_ALLOC_EVENT};
use crate::entities::Op;
use crate::rigid_body::OPERATOR_NEW;
use crate::{Ctx, Decline, Host, Regs, Return};

/// thiscall `(a, b, c, d, e)`, ret 0x14: `E37EvOps::Query4390` (0x4f4390), eax is the second body's `Vf138x` result.
pub(super) fn event_query_bodies(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, c, d, e, ..] = r.stack;
    let eax = layout::query_event_bodies(&mut Callees(ctx.host), &mut ctx.mem, r.ecx, [a, b, c, d, e], r.esp);
    Ok(Return::void(eax, 0x14))
}

/// The calls of `Emit4DC0` (0x4f4dc0), holding the entry esp: the impulse's eight words go at the
/// original's slots, placed at the impulse's entry stack pointer.
struct EmitCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl EventBodyHost for EmitCalls<'_> {
    fn transform(&mut self, sp: u32, target: u32, body: u32) -> u32 {
        crate::call_or_trivial(self.host, sp, target, body, &[])
    }

    fn pair_walk(&mut self, sp: u32, event: u32, a: u32, b: u32, c: u32) {
        crate::entities::op(self.host, sp, event, Op::Mb560 { a, b, c });
    }

    fn compose(&mut self, sp: u32, frame: u32, point: u32, body: u32, out: u32) {
        crate::entities::op(self.host, sp, frame, Op::ComposeA { src: point, o2: body, out });
    }

    fn dot_products(&mut self, sp: u32, target: u32, body: u32, args: [u32; 6]) -> u32 {
        self.host.call_at(sp, target, body, &args).eax
    }

    fn impulse(&mut self, impulse: rbr_physics::collision::events::EventImpulse) -> u32 {
        use rbr_physics::collision::layout::slots::IMPULSE_SLOT;
        let frame = layout::event_impulse_frame(self.esp);
        let target = layout::vtable_slot(&self.mem, impulse.body, IMPULSE_SLOT);
        // The impulse's eight words at the original's slots, placed at the impulse's stack pointer.
        // `c` and `d` are the caller's vectors (or their negations); `a` and `b` its floats.
        let (c_at, d_at) = (frame.negated_c, frame.negated_d);
        impulse.c.store(&mut self.mem, c_at);
        impulse.d.store(&mut self.mem, d_at);
        let args = [
            impulse.point,
            c_at,
            impulse.id,
            impulse.word,
            impulse.materials,
            impulse.a.to_bits(),
            impulse.b.to_bits(),
            d_at,
        ];
        self.host.call_at(frame.impulse_sp, target, impulse.body, &args).eax
    }
}

/// thiscall `(a, b, c, d)`, ret 0x10: `E37EvOps::Emit4DC0` (0x4f4dc0), eax as the original leaves it.
/// `a` and `b` are the caller's floats, `c` and `d` its vectors.
pub(super) fn apply_event_impulse(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, c, d, ..] = r.stack;
    let args = rbr_physics::collision::events::EmitArgs {
        a: f32::from_bits(a),
        b: f32::from_bits(b),
        c: rbr_physics::math::vec::Vec4::load(&ctx.mem, c),
        d: rbr_physics::math::vec::Vec4::load(&ctx.mem, d),
    };
    let mut calls = EmitCalls { host: ctx.host, mem: ctx.mem.clone(), esp: r.esp };
    let eax = on_collision(ctx.host, &mut ctx.mem, |s| layout::apply_event_impulse(&mut calls, s, r.ecx, args));
    Ok(Return::void(eax, 0x10))
}

/// E38_004FB7F0 (0x4fb7f0): thiscall on the solver; eax is the contact-row count as the asm last read it.
pub(super) fn clear_contact_rows(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(on_collision(ctx.host, &mut ctx.mem, |s| layout::clear_contact_rows(s, r.ecx)), 0))
}

/// E38_004FBC20 (0x4fbc20): thiscall on the solver; eax is a callee's residue, which the caller does not read.
pub(super) fn refresh_events(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    layout::refresh_events(&mut Callees(ctx.host), &mut ctx.mem, r.ecx);
    Ok(Return::void(0, 0))
}

/// E38_004FBCA0 (0x4fbca0): thiscall on the solver; eax is its event count.
pub(super) fn event_count(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(layout::event_count(&ctx.mem, r.ecx), 0))
}

/// CCollisionSolver::Vf08 (0x4fc0b0): thiscall on the solver; eax is the drain's emptied count, 0. Declines an event
/// whose release is not `CCollisionEvent::Vf1Cx`.
pub(super) fn drain_events(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    layout::drain_events(&mut ctx.mem, r.ecx)
        .ok_or(Decline::Unsupported("an event's slot 0x1c is not CCollisionEvent::Vf1Cx"))?;
    Ok(Return::void(0, 0))
}

/// E38_004FC590X (0x4fc590): thiscall on the solver; eax is the offset-row count as the asm last read it.
pub(super) fn correct_penetrations(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = PenetrationCalls { host: ctx.host, frame: ((r.esp - 4) & !0xF) - 0x80 };
    let eax = on_collision(ctx.host, &mut ctx.mem, |s| layout::correct_penetrations(&mut calls, s, r.ecx));
    Ok(Return::void(eax, 0))
}

/// E38_004FCA20 (0x4fca20): thiscall on the solver; eax is a callee's residue, which no caller reads.
pub(super) fn solve_due_events(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = DueEventCalls { host: ctx.host, esp: r.esp };
    on_collision(ctx.host, &mut ctx.mem, |s| layout::solve_due_events(&mut calls, s, r.ecx));
    Ok(Return::void(0, 0))
}

const E38_CONTACT_ROWS: u32 = 0x4fbd30;
const E38_APPLY_OFFSETS: u32 = 0x4fb890;
const E38_SOLVE_EVENT: u32 = 0x4fc1a0;

impl SolverHost for Callees<'_> {
    fn inverse_mass(&mut self, target: u32, body: u32) -> f64 {
        self.0.call(target, body, &[]).st0
    }

    fn body_test(&mut self, target: u32, body: u32) -> u32 {
        self.0.call(target, body, &[]).eax
    }

    fn body_wake(&mut self, target: u32, body: u32) {
        self.0.call(target, body, &[]);
    }

    fn contact_rows(&mut self, solver: u32, body: u32, event: u32, side: u32) {
        self.0.call(E38_CONTACT_ROWS, solver, &[body, event, side]);
    }

    fn apply_offsets(&mut self, row: u32) {
        self.0.call(E38_APPLY_OFFSETS, row, &[]);
    }

    fn solve_event(&mut self, solver: u32, event: u32) {
        self.0.call(E38_SOLVE_EVENT, solver, &[event]);
    }
}

/// E38_004FC590X's calls at the original's stack pointers. `frame` is its esp after the prologue (`push ebp`, the
/// 16-byte alignment, 0x74 bytes of locals, then `ebx`, `esi`, `edi`): the slot 0x13c and offset-row calls enter just
/// below it, the contact rows below their three pushed words.
struct PenetrationCalls<'a> {
    host: &'a dyn Host,
    frame: u32,
}

impl SolverHost for PenetrationCalls<'_> {
    fn inverse_mass(&mut self, target: u32, body: u32) -> f64 {
        self.host.call_at(self.frame - 4, target, body, &[]).st0
    }

    fn body_test(&mut self, target: u32, body: u32) -> u32 {
        Callees(self.host).body_test(target, body)
    }

    fn body_wake(&mut self, target: u32, body: u32) {
        Callees(self.host).body_wake(target, body)
    }

    fn contact_rows(&mut self, solver: u32, body: u32, event: u32, side: u32) {
        self.host.call_at(self.frame - 0x10, E38_CONTACT_ROWS, solver, &[body, event, side]);
    }

    fn apply_offsets(&mut self, row: u32) {
        self.host.call_at(self.frame - 4, E38_APPLY_OFFSETS, row, &[]);
    }

    fn solve_event(&mut self, solver: u32, event: u32) {
        Callees(self.host).solve_event(solver, event)
    }
}

/// E38_004FCA20's calls: `M_C1A0` at the original's stack pointer (`esp` is the pass's entry: `sub esp, 8` and three
/// pushes, then the event); the body slots where the harness puts them.
struct DueEventCalls<'a> {
    host: &'a dyn Host,
    esp: u32,
}

impl SolverHost for DueEventCalls<'_> {
    fn inverse_mass(&mut self, target: u32, body: u32) -> f64 {
        Callees(self.host).inverse_mass(target, body)
    }

    fn body_test(&mut self, target: u32, body: u32) -> u32 {
        Callees(self.host).body_test(target, body)
    }

    fn body_wake(&mut self, target: u32, body: u32) {
        Callees(self.host).body_wake(target, body)
    }

    fn contact_rows(&mut self, solver: u32, body: u32, event: u32, side: u32) {
        Callees(self.host).contact_rows(solver, body, event, side)
    }

    fn apply_offsets(&mut self, row: u32) {
        Callees(self.host).apply_offsets(row)
    }

    fn solve_event(&mut self, solver: u32, event: u32) {
        self.host.call_at(self.esp - 0x1c, E38_SOLVE_EVENT, solver, &[event]);
    }
}

pub(super) const E37_PLANE_DIFF: u32 = 0x4f40f0;
const E37_QUERY_4390: u32 = 0x4f4390;
const E37_EMIT_4DC0: u32 = 0x4f4dc0;

impl EventBodyHost for Callees<'_> {
    fn transform(&mut self, sp: u32, target: u32, body: u32) -> u32 {
        crate::call_or_trivial(self.0, sp, target, body, &[])
    }

    fn pair_walk(&mut self, sp: u32, event: u32, a: u32, b: u32, c: u32) {
        crate::entities::op(self.0, sp, event, Op::Mb560 { a, b, c });
    }

    fn compose(&mut self, sp: u32, frame: u32, point: u32, body: u32, out: u32) {
        crate::entities::op(self.0, sp, frame, Op::ComposeA { src: point, o2: body, out });
    }

    fn dot_products(&mut self, sp: u32, target: u32, body: u32, args: [u32; 6]) -> u32 {
        self.0.call_at(sp, target, body, &args).eax
    }

    fn impulse(&mut self, _impulse: rbr_physics::collision::events::EventImpulse) -> u32 {
        // The query path never impulses; the emit path uses `EmitCalls` with the entry esp.
        unreachable!("query never impulses")
    }
}

/// The calls of `M_BD30` (0x4fbd30), holding the entry esp and the image: the compose goes at the frame's
/// stack pointer, with its slot as scratch.
struct RowCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl ImpulseHost for RowCalls<'_> {
    fn relative_velocity(&mut self, _event: u32) -> rbr_physics::math::vec::Vec3 {
        unreachable!("contact rows never take the relative velocity")
    }

    fn response_normal(
        &mut self,
        _event: u32,
        _direction: rbr_physics::math::vec::Vec4,
        _other: rbr_physics::math::vec::Vec4,
        _use_other: u32,
    ) -> f32 {
        unreachable!("contact rows never query")
    }

    fn response_friction(
        &mut self,
        _event: u32,
        _direction: rbr_physics::math::vec::Vec4,
        _other: rbr_physics::math::vec::Vec4,
        _use_other: u32,
    ) -> (f32, f32) {
        unreachable!("contact rows never query")
    }

    fn apply_impulse(
        &mut self,
        _event: u32,
        _impulse: f32,
        _slip_speed: f32,
        _vector: rbr_physics::math::vec::Vec4,
        _slip: rbr_physics::math::vec::Vec4,
    ) {
        unreachable!("contact rows never impulse")
    }

    fn compose(&mut self, frame: u32, point: u32, body: u32) -> rbr_physics::math::vec::Vec4 {
        use rbr_physics::collision::layout::contact_row_frame;
        let f = contact_row_frame(self.esp);
        let out = f.composed;
        crate::entities::op(self.host, f.compose_sp, frame, Op::ComposeA { src: point, o2: body, out });
        rbr_physics::math::vec::Vec4::load(&self.mem, out)
    }
}

/// The calls of `M_C1A0` (0x4fc1a0), holding the entry esp and the image: the velocity, response and impulse go at
/// the frame's stack pointers, with its slots as scratch.
struct EventCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl ImpulseHost for EventCalls<'_> {
    fn relative_velocity(&mut self, event: u32) -> rbr_physics::math::vec::Vec3 {
        use rbr_physics::collision::layout::solve_event_frame;
        let f = solve_event_frame(self.esp);
        let out = f.velocity;
        self.host.call_at(f.velocity_sp, E37_PLANE_DIFF, event, &[out]);
        rbr_physics::math::vec::Vec3 { x: self.mem.f32(out), y: self.mem.f32(out + 4), z: self.mem.f32(out + 8) }
    }

    fn response_normal(
        &mut self,
        event: u32,
        direction: rbr_physics::math::vec::Vec4,
        other: rbr_physics::math::vec::Vec4,
        use_other: u32,
    ) -> f32 {
        use rbr_physics::collision::layout::solve_event_frame;
        let f = solve_event_frame(self.esp);
        // The direction/other go to the frame's slots, the response comes back from its. They sit above the
        // response's stack pointer, which the call's words stay below. The values are read back immediately.
        let (direction_at, other_at) = (f.direction, f.normal);
        direction.store(&mut self.mem, direction_at);
        other.store(&mut self.mem, other_at);
        let (response_at, unused_at) = (f.response, f.unused);
        self.host.call_at(
            f.response_sp,
            E37_QUERY_4390,
            event,
            &[direction_at, other_at, use_other, response_at, unused_at],
        );
        self.mem.f32(response_at)
    }

    fn response_friction(
        &mut self,
        event: u32,
        direction: rbr_physics::math::vec::Vec4,
        other: rbr_physics::math::vec::Vec4,
        use_other: u32,
    ) -> (f32, f32) {
        use rbr_physics::collision::layout::solve_event_frame;
        let f = solve_event_frame(self.esp);
        let (direction_at, other_at) = (f.direction, f.normal);
        direction.store(&mut self.mem, direction_at);
        other.store(&mut self.mem, other_at);
        let (along_at, across_at) = (f.along, f.across);
        self.host.call_at(
            f.response_sp,
            E37_QUERY_4390,
            event,
            &[direction_at, other_at, use_other, along_at, across_at],
        );
        (self.mem.f32(along_at), self.mem.f32(across_at))
    }

    fn apply_impulse(
        &mut self,
        event: u32,
        impulse: f32,
        slip_speed: f32,
        vector: rbr_physics::math::vec::Vec4,
        slip: rbr_physics::math::vec::Vec4,
    ) {
        use rbr_physics::collision::layout::solve_event_frame;
        let f = solve_event_frame(self.esp);
        let (vector_at, slip_at) = (f.impulse, f.slip);
        vector.store(&mut self.mem, vector_at);
        slip.store(&mut self.mem, slip_at);
        let args = [impulse.to_bits(), slip_speed.to_bits(), vector_at, slip_at];
        self.host.call_at(f.impulse_sp, E37_EMIT_4DC0, event, &args);
    }

    fn compose(&mut self, _frame: u32, _point: u32, _body: u32) -> rbr_physics::math::vec::Vec4 {
        unreachable!("solve event never composes")
    }
}

/// E38_004FB890 (0x4fb890): thiscall on the offset row, plain ret; eax is a residue no caller reads.
pub(super) fn apply_offsets(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    on_collision(ctx.host, &mut ctx.mem, |s| layout::apply_offsets(s, r.ecx));
    Ok(Return::void(0, 0))
}

/// E38Ops::M_BD30 (0x4fbd30): thiscall on the solver with `(body, event, side)`, ret 0xc; eax is 1 when the row was
/// stored.
pub(super) fn contact_rows(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [body, event, side, ..] = r.stack;
    let host = ctx.host;
    let mem = ctx.mem.clone();
    let eax = on_collision(host, &mut ctx.mem, |s| {
        layout::contact_rows(&mut RowCalls { host, mem, esp: r.esp }, s, r.ecx, body, event, side)
    });
    Ok(Return::void(eax, 12))
}

/// E38Ops::M_C1A0 (0x4fc1a0): thiscall on the solver with the event, ret 4; the impulse is the x87 result (eax is a
/// residue its caller does not read).
pub(super) fn solve_event(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    // The relative velocity's lane 3 is not written (`PlaneDiff` stores three lanes); the slip and the impulse take it.
    ctx.mem.set_u32(layout::solve_event_frame(r.esp).velocity + 0xc, crate::RESIDUE);
    let mem = ctx.mem.clone();
    let impulse = on_collision(ctx.host, &mut ctx.mem, |s| {
        layout::solve_event(&mut EventCalls { host: ctx.host, mem, esp: r.esp }, s, r.stack[0])
    });
    Ok(Return::float(f64::from(impulse), 4))
}

/// E38_004FC500 (0x4fc500): thiscall on the solver; the fraction is the x87 result. Declines a released event whose
/// slot 0x1c is not `CCollisionEvent::Vf1Cx`.
pub(super) fn min_contact_time(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let fraction = layout::min_contact_time(&mut ctx.mem, r.ecx)
        .ok_or(Decline::Unsupported("a released event's slot 0x1c is not CCollisionEvent::Vf1Cx"))?;
    Ok(Return::float(f64::from(fraction), 0))
}

/// The calls of `PlaneDiff` (0x4f40f0), holding the entry esp: the point velocities go at the frame's
/// body and partner slots, each placed at the velocity's entry stack pointer.
struct PlaneDiffCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl PlaneDiffHost for PlaneDiffCalls<'_> {
    fn point_velocity(&mut self, body: u32, point: u32) -> Vec3 {
        use rbr_physics::collision::layout::slots::POINT_VELOCITY_SLOT;
        if body == 0 {
            return Vec3::default();
        }
        let frame = layout::point_velocity_frame(self.esp);
        let target = layout::vtable_slot(&self.mem, body, POINT_VELOCITY_SLOT);
        // The body's slot is the scratch output; it is read back immediately, so both sides reuse it.
        // It sits above the velocity's stack pointer, which the call's words stay below.
        let out = frame.body;
        self.host.call_at(frame.velocity_sp, target, body, &[point, out]);
        Vec3 { x: self.mem.f32(out), y: self.mem.f32(out + 4), z: self.mem.f32(out + 8) }
    }
}

/// E37EvOps::PlaneDiff (0x4f40f0): thiscall on the event with `out`, ret 4; eax is `out`.
/// The relative velocity's lane 3 is not written (three lanes); the caller's word stays.
pub(super) fn plane_diff(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let out = r.stack[0];
    let mut calls = PlaneDiffCalls { host: ctx.host, mem: ctx.mem.clone(), esp: r.esp };
    let velocity = on_collision(ctx.host, &mut ctx.mem, |s| layout::relative_point_velocity(&mut calls, s, r.ecx));
    ctx.mem.set_f32(out, velocity.x);
    ctx.mem.set_f32(out + 4, velocity.y);
    ctx.mem.set_f32(out + 8, velocity.z);
    Ok(Return::void(out, 4))
}

/// `E33MakeEvent` entered at `esp` with its nine words. Eax is the event, or 0.
pub(super) fn make_event_at(host: &dyn Host, mem: &mut Mem, esp: u32, words: [u32; 9]) -> u32 {
    let mut calls = MakeEventCalls { host, s: layout::make_event_frame(esp) };
    // The payload's last word (the event's data[15]) is not written: `crate::RESIDUE`.
    let tail = crate::RESIDUE;
    on_collision(host, mem, |s| layout::make_event_at(&mut calls, s, words, tail))
}

/// E33MakeEvent's calls, at the original's stack pointers below its frame `s`: the bodies' slot 0x118 (4 below),
/// E36AllocEvent (8 below) and InitFull with the payload in the frame (0x1c below).
struct MakeEventCalls<'a> {
    host: &'a dyn Host,
    s: u32,
}

impl event::MakeEventHost<CollisionView<'_>> for MakeEventCalls<'_> {
    fn body_grid(&mut self, mem: &CollisionView, body: u32) -> u32 {
        let target = layout::vtable_slot(mem.mem(), body, 0x118);
        self.host.call_at(self.s - 4, target, body, &[]).eax
    }

    fn alloc_event(&mut self, size: u32) -> u32 {
        self.host.call_at(self.s - 8, E36_ALLOC_EVENT, 0, &[size]).eax
    }

    fn init_full(
        &mut self,
        mem: &mut CollisionView,
        event: u32,
        kind: u32,
        body_a: u32,
        aux_a: u32,
        aux_b: u32,
        data: &[u32; 16],
    ) -> u32 {
        let payload = layout::make_event_payload(self.s);
        layout::store_payload(mem.mem_mut(), payload, data);
        let args = [kind, body_a, aux_a, aux_b, payload, 0];
        self.host.call_at(self.s - 0x1c, COLL_EVENT_INIT_FULL, event, &args).eax
    }
}

/// `E36AllocEvent` entered at `esp`: the pool's head, or `operator new` (a tail jump, at the entry esp) when the pool is
/// empty.
pub(super) fn alloc_event_at(host: &dyn Host, mem: &mut Mem, esp: u32, size: u32) -> u32 {
    event::alloc_event(mem, size, &mut AllocAt { host, sp: esp })
}

/// cdecl `(size)`: `E36AllocEvent` (0x4f4f10).
pub(super) fn alloc_event(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(alloc_event_at(ctx.host, &mut ctx.mem, r.esp, r.stack[0]), 0))
}

struct AllocAt<'a> {
    host: &'a dyn Host,
    sp: u32,
}

impl event::AllocEventHost for AllocAt<'_> {
    fn operator_new(&mut self, size: u32) -> u32 {
        self.host.call_at(self.sp, OPERATOR_NEW, 0, &[size]).eax
    }
}

/// `CCollisionEvent::InitFull` on `event` entered at `esp` with `(kind, body, point_a, point_b, payload, tag)`. Eax is
/// the event.
pub(super) fn init_full_at(host: &dyn Host, mem: &mut Mem, esp: u32, event: u32, args: [u32; 6]) -> u32 {
    layout::init_full(&mut Callees(host), mem, event, args, esp)
}

/// thiscall on the event with `(kind, body, point_a, point_b, payload, tag)`, ret 0x18: `CCollisionEvent::InitFull`
/// (0x4f50e0).
pub(super) fn init_full(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let args = std::array::from_fn(|i| r.stack[i]);
    Ok(Return::void(init_full_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, args), 0x18))
}

/// thiscall on the solver with `(event)`, ret 4: `CCollisionSolver::Vf04` (0x4fc9a0), a tail jump to
/// `E37ListOps::Insert` on its list (+4). Eax is the event.
pub(super) fn solver_add_event(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [event, ..] = r.stack;
    list::insert(&mut ctx.mem, r.ecx + 4, event);
    Ok(Return::void(event, 4))
}
