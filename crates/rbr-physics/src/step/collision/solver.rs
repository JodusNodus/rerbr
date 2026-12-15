//! The collision solver and its events: contact rows, penetration correction, due events, impulses, event build.

use crate::collision::events::{EventImpulseHost, Impulse};
use crate::collision::layout::event_pool::{self as event, PlaneDiffHost};
use crate::collision::layout::solver_hosts::{ContactRowHost, ImpulseHost, SolverHost, WakeHost};
use crate::collision::layout::CollisionView;
use crate::collision::layout::EventBodyHost;
use crate::collision::layout::{self, SolveEventFrame};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::rigid_body::impulse::ImpulseArgs;
use crate::store::Raw;

use super::{on_collision, Callees};
use crate::step::Host;

/// `E37EvOps::Query4390` on the event with its two rows and the slip gate, as the binding runs it: the two floats
/// it leaves.
pub(crate) fn query_bodies_at(
    host: &dyn Host,
    mem: &mut Mem,
    esp: u32,
    event: u32,
    rows: [Vec4; 2],
    gate: u32,
) -> [f32; 2] {
    on_collision(host, mem, |s| layout::query_event_bodies(&mut Callees(host), s, event, rows, gate, esp))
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
        let Impulse { size, slip_speed, vector, slip } = impulse;
        let args = ImpulseArgs { point, vector, ids: [id, word], materials, size, slip_speed, slip };
        crate::step::entities::dispatch::apply_impulse(self.host, &mut self.mem, body, f.impulse_sp, args)
    }
}

/// `E37EvOps::Emit4DC0` on the event with its impulse, as the binding runs it: eax.
pub(crate) fn apply_impulse_at(host: &dyn Host, mem: &mut Mem, esp: u32, event: u32, impulse: Impulse) -> u32 {
    let mut calls = EmitCalls { host, mem: mem.clone(), esp };
    on_collision(host, mem, |s| layout::apply_event_impulse(&mut calls, s, event, impulse))
}

/// `E38_004FB7F0` on the solver, as the binding runs it: the contact-row count.
pub(crate) fn clear_contact_rows_at(host: &dyn Host, mem: &mut Mem, solver: u32) -> u32 {
    on_collision(host, mem, |s| layout::clear_contact_rows(s, solver))
}

/// `E38_004FBC20` on the solver, as the binding runs it.
pub(crate) fn refresh_events_at(host: &dyn Host, mem: &mut Mem, solver: u32) {
    let mut calls = RefreshCalls { host, mem: mem.clone() };
    on_collision(host, mem, |s| layout::refresh_events(&mut calls, s, solver));
}

struct RefreshCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl SolverHost for RefreshCalls<'_> {
    fn inverse_mass(&mut self, _target: u32, body: u32) -> f64 {
        crate::step::entities::dispatch::inverse_mass(self.host, &mut self.mem, body)
    }

    fn contact_rows(&mut self, _solver: u32, _body: u32, _event: u32, _side: u32) {
        unreachable!("refresh_events never builds contact rows")
    }

    fn apply_offsets(&mut self, _row: u32) {
        unreachable!("refresh_events never applies offsets")
    }

    fn solve_event(&mut self, _solver: u32, _event: u32) {
        unreachable!("refresh_events never solves events")
    }
}

/// `CCollisionSolver::Vf08` (0x4fc0b0) on `solver`: drains the solver's events.
pub(crate) fn drain_events_at(host: &dyn Host, mem: &mut Mem, solver: u32) {
    host.ran_direct();
    on_collision(host, mem, |s| layout::drain_events(s, solver))
        .expect("an event's slot 0x1c is not CCollisionEvent::Vf1Cx");
}

/// `E38_004FC590X` on the solver, as the binding runs it: the offset-row count.
pub(crate) fn correct_penetrations_at(host: &dyn Host, mem: &mut Mem, solver: u32) -> u32 {
    let esp = host.call_esp(0);
    let mut calls = PenetrationCalls { host, mem: mem.clone(), frame: ((esp - 4) & !0xF) - 0x80, entry: esp };
    on_collision(host, mem, |s| layout::correct_penetrations(&mut calls, s, solver))
}

/// `E38_004FCA20` on the solver, as the binding runs it.
pub(crate) fn solve_due_events_at(host: &dyn Host, mem: &mut Mem, solver: u32) {
    let mut calls = DueEventCalls { host, mem: mem.clone(), esp: host.call_esp(0) };
    on_collision(host, mem, |s| layout::solve_due_events(&mut calls, s, solver));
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
    fn inverse_mass(&mut self, _target: u32, body: u32) -> f64 {
        crate::step::entities::dispatch::inverse_mass(self.host, &mut self.mem, body)
    }

    fn contact_rows(&mut self, solver: u32, body: u32, event: u32, side: u32) {
        // `E38Ops::M_BD30`'s port, counted as its run.
        let esp = self.frame - 0x10;
        self.host.ran_direct();
        super::contact_rows_at(self.host, &mut self.mem, esp, solver, body, event, side);
    }

    fn apply_offsets(&mut self, row: u32) {
        // `E38_004FB890`'s port, a leaf binding: counted as its run.
        self.host.ran_direct();
        let mem = &mut self.mem;
        super::on_collision(self.host, mem, |s| layout::apply_offsets(s, row));
    }

    fn solve_event(&mut self, _solver: u32, event: u32) {
        // `E38Ops::M_C1A0`'s port, counted as its run. `esp` is where the original's frame stack placed the
        // call: below the pass's entry esp, as the binding's call did.
        let esp = (self.entry - 0x1000) & !0xf;
        self.host.ran_direct();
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
        crate::step::entities::dispatch::takes_part(self.host, &mut self.mem, body)
    }

    fn end_step(&mut self, body: u32) -> u32 {
        crate::step::entities::dispatch::end_step(self.host, &mut self.mem, body)
    }

    fn wake(&mut self, _target: u32, body: u32) {
        crate::step::entities::dispatch::wake(self.host, &mut self.mem, 0, body);
    }
}

impl SolverHost for DueEventCalls<'_> {
    fn inverse_mass(&mut self, _target: u32, body: u32) -> f64 {
        crate::step::entities::dispatch::inverse_mass(self.host, &mut self.mem, body)
    }

    fn contact_rows(&mut self, solver: u32, body: u32, event: u32, side: u32) {
        // `E38Ops::M_BD30`'s port, counted as its run.
        let esp = self.esp - 0x1c;
        self.host.ran_direct();
        super::contact_rows_at(self.host, &mut self.mem, esp, solver, body, event, side);
    }

    fn apply_offsets(&mut self, row: u32) {
        // `E38_004FB890`'s port, a leaf binding: counted as its run.
        self.host.ran_direct();
        let mem = &mut self.mem;
        super::on_collision(self.host, mem, |s| layout::apply_offsets(s, row));
    }

    fn solve_event(&mut self, _solver: u32, event: u32) {
        // `E38Ops::M_C1A0`'s port, counted as its run.
        let esp = self.esp - 0x1c;
        self.host.ran_direct();
        super::solve_event_at(self.host, &mut self.mem, esp, event);
    }
}

impl EventBodyHost for Callees<'_> {
    fn transform(&mut self, sp: u32, target: u32, body: u32) -> u32 {
        crate::step::call_or_trivial(self.0, sp, target, body, &[])
    }

    fn pair_walk(&mut self, _sp: u32, event: u32, row: Vec4, b: u32, out: u32) -> Vec4 {
        let mut done = Vec4::default();
        self.0.with_image(&mut |mem| {
            done = crate::step::entities::mb560(self.0, mem, event, row, b, out);
            None
        });
        done
    }

    fn compose(&mut self, _sp: u32, frame: u32, point: Vec4, body: u32, out: u32) -> Vec4 {
        let mut done = Vec4::default();
        self.0.with_image(&mut |mem| {
            done = crate::step::entities::compose_a(self.0, mem, frame, point, body, out);
            None
        });
        done
    }

    fn dot_products(
        &mut self,
        sp: u32,
        _target: u32,
        body: u32,
        vectors: [Vec4; 3],
        gate: u32,
        acc: [f32; 2],
    ) -> [f32; 2] {
        let mut out = acc;
        self.0.with_image(&mut |mem| {
            out = crate::step::entities::dispatch::dot_products(self.0, mem, body, sp, vectors, gate, acc);
            None
        });
        out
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
        let row = crate::step::entities::load_row(self.host, &mut self.mem, point);
        crate::step::entities::compose_a(self.host, &mut self.mem, frame, row, body, f.composed)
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
    /// `Query4390` on the event with the two vectors `along` and `other`: its two floats.
    fn response(&mut self, event: u32, rows: [Vec4; 2], slips: u32) -> [f32; 2] {
        // `E37EvOps::Query4390`'s port, counted as its run.
        self.host.ran_direct();
        super::query_bodies_at(self.host, &mut self.mem, self.frame.response_sp, event, rows, slips)
    }
}

impl ImpulseHost for EventCalls<'_> {
    fn relative_velocity(&mut self, event: u32) -> Vec3 {
        // `E37EvOps::PlaneDiff`'s port, counted as its run.
        let f = self.frame;
        self.host.ran_direct();
        super::relative_velocity_at(self.host, &mut self.mem, f.velocity_sp, event)
    }

    fn response_normal(&mut self, event: u32, normal: Vec4, direction: Vec4, slips: u32) -> f32 {
        self.response(event, [normal, direction], slips)[0]
    }

    fn response_friction(&mut self, event: u32, normal: Vec4, direction: Vec4, slips: u32) -> (f32, f32) {
        let [along, across] = self.response(event, [direction, normal], slips);
        (along, across)
    }

    fn apply_impulse(&mut self, event: u32, impulse: Impulse) {
        // `E37EvOps::Emit4DC0`'s port, counted as its run.
        self.host.ran_direct();
        super::apply_impulse_at(self.host, &mut self.mem, self.frame.impulse_sp, event, impulse);
    }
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

/// `E38Ops::M_C1A0` with the event, as the binding runs it: the impulse.
pub(crate) fn solve_event_at(host: &dyn Host, mem: &mut Mem, esp: u32, event: u32) -> f32 {
    let mut calls = EventCalls { host, mem: mem.clone(), frame: layout::solve_event_frame(esp) };
    on_collision(host, mem, |s| layout::solve_event(&mut calls, s, event))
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
        // Slot 0x140 goes to the kind dispatch.
        let row = crate::step::entities::load_row(self.host, &mut self.mem, point);
        crate::step::entities::dispatch::response(self.host, &mut self.mem, body, f.velocity_sp, row).0
    }
}

/// `E37EvOps::PlaneDiff` on the event, as the binding runs it: the relative velocity.
pub(crate) fn relative_velocity_at(host: &dyn Host, mem: &mut Mem, esp: u32, event: u32) -> Vec3 {
    let mut calls = PlaneDiffCalls { host, mem: mem.clone(), esp };
    on_collision(host, mem, |s| layout::relative_point_velocity(&mut calls, s, event))
}

/// `E33MakeEvent` with its nine words. Eax is the event, or 0.
pub(crate) fn make_event_at(host: &dyn Host, mem: &mut Mem, esp: u32, args: event::MakeEventArgs) -> u32 {
    let mut calls = MakeEventCalls { host, mem: mem.clone(), s: layout::make_event_frame(esp) };
    // The payload's last word (the event's data[15]) is not written: `crate::step::RESIDUE`.
    let tail = crate::step::RESIDUE;
    on_collision(host, mem, |s| layout::make_event_at(&mut calls, s, args, tail))
}

/// E33MakeEvent's calls, at the original's stack pointers below its frame `s`: the bodies' slot 0x118 (4 below),
/// E36AllocEvent (8 below) and InitFull with the payload in the frame (0x1c below).
struct MakeEventCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    s: u32,
}

impl event::MakeEventHost<CollisionView<'_>> for MakeEventCalls<'_> {
    fn body_grid(&mut self, mem: &CollisionView, body: u32) -> u32 {
        crate::step::entities::dispatch::entity_grid(self.host, mem.mem(), body)
    }

    fn alloc_event(&mut self, size: u32) -> u32 {
        self.host.ran_direct();
        alloc_event_at(self.host, &mut self.mem, size)
    }

    fn init_full(
        &mut self,
        mem: &mut CollisionView,
        event: u32,
        kind: u32,
        body_a: u32,
        points: [Vec4; 2],
        data: &[u32; 16],
    ) -> u32 {
        self.host.ran_direct();
        let esp = self.host.call_esp(self.s - 0x1c);
        on_collision(self.host, mem.mem_mut(), |s| {
            layout::init_full(&mut Callees(self.host), s, event, [kind, body_a, 0], data, points, esp)
        })
    }
}

/// `E36AllocEvent`: the pool's head, or a block from the runner's heap when the pool is empty. The allocator
/// needs no emulated stack frame.
pub(crate) fn alloc_event_at(host: &dyn Host, mem: &mut Mem, size: u32) -> u32 {
    event::alloc_event(mem, size, &mut AllocAt { host })
}

struct AllocAt<'a> {
    host: &'a dyn Host,
}

impl event::AllocEventHost for AllocAt<'_> {
    fn operator_new(&mut self, size: u32) -> u32 {
        self.host.alloc(size)
    }
}

/// `CCollisionEvent::InitFull` on `event` with `(kind, body, point_a, point_b, payload, tag)`. Eax is the event.
pub(crate) fn init_full_at(host: &dyn Host, mem: &mut Mem, esp: u32, event: u32, args: [u32; 6]) -> u32 {
    let [kind, body, point_a, point_b, payload, tag] = args;
    let words = std::array::from_fn(|k| mem.u32(payload + 4 * k as u32));
    init_full_values(host, mem, esp, event, [kind, body, tag], &words, [point_a, point_b].map(|at| Vec4::load(mem, at)))
}

/// [`init_full_at`] with the 16 payload words and the two points as values.
pub(crate) fn init_full_values(
    host: &dyn Host,
    mem: &mut Mem,
    esp: u32,
    event: u32,
    [kind, body, tag]: [u32; 3],
    payload: &[u32; 16],
    points: [Vec4; 2],
) -> u32 {
    on_collision(host, mem, |s| {
        layout::init_full(&mut Callees(host), s, event, [kind, body, tag], payload, points, esp)
    })
}
