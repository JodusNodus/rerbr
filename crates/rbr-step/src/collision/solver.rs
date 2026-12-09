//! The collision solver and its events: contact rows, penetration correction, due events, impulses, event build.

use rbr_physics::collision::events::{EventImpulseHost, Impulse};
use rbr_physics::collision::layout::event_pool::{self as event, PlaneDiffHost};
use rbr_physics::collision::layout::slots::{IMPULSE_SLOT, POINT_VELOCITY_SLOT};
use rbr_physics::collision::layout::solver_hosts::{ContactRowHost, ImpulseHost, SolverHost, WakeHost};
use rbr_physics::collision::layout::CollisionView;
use rbr_physics::collision::layout::EventBodyHost;
use rbr_physics::collision::layout::{self, list, SolveEventFrame};
use rbr_physics::math::vec::{Vec3, Vec4};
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
    let eax = query_bodies_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, [a, b, c, d, e]);
    Ok(Return::void(eax, 0x14))
}

/// `E37EvOps::Query4390` entered at `esp` on the event with its five words, as the binding runs it: eax.
pub(crate) fn query_bodies_at(
    host: &dyn Host,
    mem: &mut Mem,
    esp: u32,
    event: u32,
    args: [u32; 5],
) -> u32 {
    layout::query_event_bodies(&mut Callees(host), mem, event, args, esp)
}

/// The bodies' impulses of `Emit4DC0` (0x4f4dc0), holding its entry esp: each goes at the original's stack pointer,
/// its two vectors in the frame's slots.
struct EmitCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl EventImpulseHost for EmitCalls<'_> {
    fn impulse(&mut self, body: u32, point: u32, [id, word]: [u32; 2], materials: u32, impulse: Impulse) -> u32 {
        let f = layout::event_impulse_frame(self.esp);
        impulse.vector.store(&mut self.mem, f.negated_c);
        impulse.slip.store(&mut self.mem, f.negated_d);
        let (size, slip_speed) = (impulse.size.to_bits(), impulse.slip_speed.to_bits());
        let args = [point, f.negated_c, id, word, materials, size, slip_speed, f.negated_d];
        let target = layout::vtable_slot(&self.mem, body, IMPULSE_SLOT);
        self.host.call_at(f.impulse_sp, target, body, &args).eax
    }
}

/// thiscall `(size, slip_speed, vector*, slip*)`, ret 0x10: `E37EvOps::Emit4DC0` (0x4f4dc0), eax as the original
/// leaves it.
pub(super) fn apply_event_impulse(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [size, slip_speed, vector, slip, ..] = r.stack;
    let impulse = Impulse {
        size: f32::from_bits(size),
        slip_speed: f32::from_bits(slip_speed),
        vector: Vec4::load(&ctx.mem, vector),
        slip: Vec4::load(&ctx.mem, slip),
    };
    let eax = apply_impulse_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, impulse);
    Ok(Return::void(eax, 0x10))
}

/// `E37EvOps::Emit4DC0` entered at `esp` on the event with its impulse, as the binding runs it: eax.
pub(crate) fn apply_impulse_at(host: &dyn Host, mem: &mut Mem, esp: u32, event: u32, impulse: Impulse) -> u32 {
    let mut calls = EmitCalls { host, mem: mem.clone(), esp };
    layout::apply_event_impulse(&mut calls, mem, event, impulse)
}

/// E38_004FB7F0 (0x4fb7f0): thiscall on the solver; eax is the contact-row count as the asm last read it.
pub(super) fn clear_contact_rows(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(clear_contact_rows_at(ctx.host, &mut ctx.mem, r.ecx), 0))
}

/// `E38_004FB7F0` on the solver, as the binding runs it: the contact-row count.
pub(crate) fn clear_contact_rows_at(host: &dyn Host, mem: &mut Mem, solver: u32) -> u32 {
    on_collision(host, mem, |s| layout::clear_contact_rows(s, solver))
}

/// E38_004FBC20 (0x4fbc20): thiscall on the solver; eax is a callee's residue, which the caller does not read.
pub(super) fn refresh_events(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    refresh_events_at(ctx.host, &mut ctx.mem, r.ecx);
    Ok(Return::void(0, 0))
}

/// `E38_004FBC20` on the solver, as the binding runs it.
pub(crate) fn refresh_events_at(host: &dyn Host, mem: &mut Mem, solver: u32) {
    layout::refresh_events(&mut Callees(host), mem, solver);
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
    let eax = correct_penetrations_at(ctx.host, &mut ctx.mem, r.esp, r.ecx);
    Ok(Return::void(eax, 0))
}

/// `E38_004FC590X` entered at `esp` on the solver, as the binding runs it: the offset-row count.
pub(crate) fn correct_penetrations_at(host: &dyn Host, mem: &mut Mem, esp: u32, solver: u32) -> u32 {
    let mut calls =
        PenetrationCalls { host, mem: mem.clone(), frame: ((esp - 4) & !0xF) - 0x80, entry: esp };
    on_collision(host, mem, |s| layout::correct_penetrations(&mut calls, s, solver))
}

/// E38_004FCA20 (0x4fca20): thiscall on the solver; eax is a callee's residue, which no caller reads.
pub(super) fn solve_due_events(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    solve_due_events_at(ctx.host, &mut ctx.mem, r.esp, r.ecx);
    Ok(Return::void(0, 0))
}

/// `E38_004FCA20` entered at `esp` on the solver, as the binding runs it.
pub(crate) fn solve_due_events_at(host: &dyn Host, mem: &mut Mem, esp: u32, solver: u32) {
    let mut calls = DueEventCalls { host, mem: mem.clone(), esp };
    on_collision(host, mem, |s| layout::solve_due_events(&mut calls, s, solver));
}

pub(super) const E37_PLANE_DIFF: u32 = 0x4f40f0;
const E38_CONTACT_ROWS: u32 = 0x4fbd30;
const E38_APPLY_OFFSETS: u32 = 0x4fb890;
const E38_SOLVE_EVENT: u32 = 0x4fc1a0;

impl SolverHost for Callees<'_> {
    fn inverse_mass(&mut self, target: u32, body: u32) -> f64 {
        self.0.call(target, body, &[]).st0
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
/// below it, the contact rows below their three pushed words. `entry` is the pass's entry esp, which places the
/// nested `M_C1A0` as the original's frame stack did.
struct PenetrationCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: u32,
    entry: u32,
}

impl SolverHost for PenetrationCalls<'_> {
    fn inverse_mass(&mut self, target: u32, body: u32) -> f64 {
        self.host.call_at(self.frame - 4, target, body, &[]).st0
    }

    fn contact_rows(&mut self, solver: u32, body: u32, event: u32, side: u32) {
        // `E38Ops::M_BD30`'s port, counted as its run.
        let esp = self.frame - 0x10;
        crate::enter(self.host, &mut self.mem, esp, &[body, event, side]);
        super::contact_rows_at(self.host, &mut self.mem, esp, solver, body, event, side);
    }

    fn apply_offsets(&mut self, row: u32) {
        // `E38_004FB890`'s port, a leaf binding: counted as its run.
        self.host.ran_direct();
        let mem = &mut self.mem;
        super::on_collision(self.host, mem, |s| layout::apply_offsets(s, row));
    }

    fn solve_event(&mut self, solver: u32, event: u32) {
        // `E38Ops::M_C1A0`'s port, counted as its run. `esp` is where the original's frame stack placed the
        // call: below the pass's entry esp, as the binding's call did.
        let esp = (self.entry - 0x1000) & !0xf;
        crate::enter(self.host, &mut self.mem, esp, &[event]);
        let _ = solver;
        super::solve_event_at(self.host, &mut self.mem, esp, event);
    }
}

/// E38_004FCA20's calls: `M_C1A0` at the original's stack pointer (`esp` is the pass's entry: `sub esp, 8` and three
/// pushes, then the event); the body slots where the harness puts them.
struct DueEventCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl WakeHost for DueEventCalls<'_> {
    fn takes_part(&mut self, body: u32) -> u32 {
        crate::entities::dispatch::takes_part(self.host, &mut self.mem, body)
    }

    fn end_step(&mut self, body: u32) -> u32 {
        crate::entities::dispatch::end_step(self.host, &mut self.mem, body)
    }

    fn wake(&mut self, target: u32, body: u32) {
        self.host.call(target, body, &[]);
    }
}

impl SolverHost for DueEventCalls<'_> {
    fn inverse_mass(&mut self, target: u32, body: u32) -> f64 {
        Callees(self.host).inverse_mass(target, body)
    }

    fn contact_rows(&mut self, solver: u32, body: u32, event: u32, side: u32) {
        // `E38Ops::M_BD30`'s port, counted as its run.
        let esp = self.esp - 0x1c;
        crate::enter(self.host, &mut self.mem, esp, &[solver, body, event]);
        super::contact_rows_at(self.host, &mut self.mem, esp, solver, body, event, side);
    }

    fn apply_offsets(&mut self, row: u32) {
        // `E38_004FB890`'s port, a leaf binding: counted as its run.
        self.host.ran_direct();
        let mem = &mut self.mem;
        super::on_collision(self.host, mem, |s| layout::apply_offsets(s, row));
    }

    fn solve_event(&mut self, solver: u32, event: u32) {
        // `E38Ops::M_C1A0`'s port, counted as its run.
        let esp = self.esp - 0x1c;
        crate::enter(self.host, &mut self.mem, esp, &[event]);
        let _ = solver;
        super::solve_event_at(self.host, &mut self.mem, esp, event);
    }
}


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
}

/// The compose of `M_BD30` (0x4fbd30), holding its entry esp: at the original's stack pointer, into the frame's slot.
struct RowCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl ContactRowHost for RowCalls<'_> {
    fn compose(&mut self, frame: u32, point: u32, body: u32) -> Vec4 {
        let f = layout::contact_row_frame(self.esp);
        crate::entities::op(self.host, f.compose_sp, frame, Op::ComposeA { src: point, o2: body, out: f.composed });
        Vec4::load(&self.mem, f.composed)
    }
}

/// The calls of `M_C1A0` (0x4fc1a0), holding its frame: each at the original's stack pointer, the vectors it takes
/// and the floats it leaves in the frame's slots.
struct EventCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: SolveEventFrame,
}

impl EventCalls<'_> {
    /// `Query4390` on the event with the two vectors at `along` and `other` and its two floats at `outs`.
    fn response(&mut self, event: u32, [along, other]: [u32; 2], slips: u32, outs: [u32; 2]) -> [f32; 2] {
        // `E37EvOps::Query4390`'s port, counted as its run.
        let args = [along, other, slips, outs[0], outs[1]];
        crate::enter(self.host, &mut self.mem, self.frame.response_sp, &args);
        super::query_bodies_at(self.host, &mut self.mem, self.frame.response_sp, event, args);
        outs.map(|at| self.mem.f32(at))
    }
}

impl ImpulseHost for EventCalls<'_> {
    fn relative_velocity(&mut self, event: u32) -> Vec3 {
        // `E37EvOps::PlaneDiff`'s port, counted as its run.
        let f = self.frame;
        crate::enter(self.host, &mut self.mem, f.velocity_sp, &[f.velocity]);
        super::relative_velocity_at(self.host, &mut self.mem, f.velocity_sp, event)
    }

    fn response_normal(&mut self, event: u32, normal: Vec4, direction: Vec4, slips: u32) -> f32 {
        let f = self.frame;
        normal.store(&mut self.mem, f.normal);
        direction.store(&mut self.mem, f.direction);
        self.response(event, [f.normal, f.direction], slips, [f.response, f.unused])[0]
    }

    fn response_friction(&mut self, event: u32, normal: Vec4, direction: Vec4, slips: u32) -> (f32, f32) {
        let f = self.frame;
        normal.store(&mut self.mem, f.normal);
        direction.store(&mut self.mem, f.direction);
        let [along, across] = self.response(event, [f.direction, f.normal], slips, [f.along, f.across]);
        (along, across)
    }

    fn apply_impulse(&mut self, event: u32, impulse: Impulse) {
        // `E37EvOps::Emit4DC0`'s port, counted as its run.
        let f = self.frame;
        impulse.vector.store(&mut self.mem, f.impulse);
        impulse.slip.store(&mut self.mem, f.slip);
        let args = [impulse.size.to_bits(), impulse.slip_speed.to_bits(), f.impulse, f.slip];
        crate::enter(self.host, &mut self.mem, f.impulse_sp, &args);
        super::apply_impulse_at(self.host, &mut self.mem, f.impulse_sp, event, impulse);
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
    let eax = contact_rows_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, body, event, side);
    Ok(Return::void(eax, 12))
}

/// `E38Ops::M_BD30` entered at `esp` on the solver with `(body, event, side)`, as the binding runs it: 1 when the
/// row was stored.
pub(crate) fn contact_rows_at(
    host: &dyn Host,
    mem: &mut Mem,
    esp: u32,
    solver: u32,
    body: u32,
    event: u32,
    side: u32,
) -> u32 {
    let mut calls = RowCalls { host, mem: mem.clone(), esp };
    on_collision(host, mem, |s| layout::contact_rows(&mut calls, s, solver, body, event, side))
}

/// E38Ops::M_C1A0 (0x4fc1a0): thiscall on the solver with the event, ret 4; the impulse is the x87 result (eax is a
/// residue its caller does not read).
pub(super) fn solve_event(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let impulse = solve_event_at(ctx.host, &mut ctx.mem, r.esp, r.stack[0]);
    Ok(Return::float(f64::from(impulse), 4))
}

/// `E38Ops::M_C1A0` entered at `esp` with the event, as the binding runs it: the impulse.
pub(crate) fn solve_event_at(host: &dyn Host, mem: &mut Mem, esp: u32, event: u32) -> f32 {
    let mut calls = EventCalls { host, mem: mem.clone(), frame: layout::solve_event_frame(esp) };
    layout::solve_event(&mut calls, mem, event)
}

/// E38_004FC500 (0x4fc500): thiscall on the solver; the fraction is the x87 result. Declines a released event whose
/// slot 0x1c is not `CCollisionEvent::Vf1Cx`.
pub(super) fn min_contact_time(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let fraction = layout::min_contact_time(&mut ctx.mem, r.ecx)
        .ok_or(Decline::Unsupported("a released event's slot 0x1c is not CCollisionEvent::Vf1Cx"))?;
    Ok(Return::float(f64::from(fraction), 0))
}

/// The point velocities of `PlaneDiff` (0x4f40f0), holding its entry esp: each at the original's stack pointer, into
/// the frame's first slot, read back at once.
struct PlaneDiffCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl PlaneDiffHost for PlaneDiffCalls<'_> {
    fn point_velocity(&mut self, body: u32, point: u32) -> Vec3 {
        let f = layout::point_velocity_frame(self.esp);
        let target = layout::vtable_slot(&self.mem, body, POINT_VELOCITY_SLOT);
        self.host.call_at(f.velocity_sp, target, body, &[point, f.body]);
        Vec3::load(&self.mem, f.body)
    }
}

/// E37EvOps::PlaneDiff (0x4f40f0): thiscall on the event with `out`, ret 4; eax is `out`. Three lanes are written:
/// `out`'s fourth stays.
pub(super) fn plane_diff(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let out = r.stack[0];
    relative_velocity_at(ctx.host, &mut ctx.mem, r.esp, r.ecx).store(&mut ctx.mem, out);
    Ok(Return::void(out, 4))
}

/// `E37EvOps::PlaneDiff` entered at `esp` with `(out)` on the event, as the binding runs it: the relative velocity.
pub(crate) fn relative_velocity_at(host: &dyn Host, mem: &mut Mem, esp: u32, event: u32) -> Vec3 {
    let mut calls = PlaneDiffCalls { host, mem: mem.clone(), esp };
    layout::relative_point_velocity(&mut calls, mem, event)
}

/// `E33MakeEvent` entered at `esp` with its nine words. Eax is the event, or 0.
pub(crate) fn make_event_at(host: &dyn Host, mem: &mut Mem, esp: u32, words: [u32; 9]) -> u32 {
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
        crate::entities::dispatch::entity_grid(self.host, mem.mem(), body)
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
pub(crate) fn alloc_event_at(host: &dyn Host, mem: &mut Mem, esp: u32, size: u32) -> u32 {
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
pub(crate) fn init_full_at(host: &dyn Host, mem: &mut Mem, esp: u32, event: u32, args: [u32; 6]) -> u32 {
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
