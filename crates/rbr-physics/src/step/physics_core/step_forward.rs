//! `CPhysics::StepForward` and its body passes (`Work5500`, `Work5640`, `Work5760`), and the profiler scope and
//! sample enters around them.

use crate::mem::Mem;
use crate::physics_core::layout::contact_walk::{NodeHost, SolidHost};
use crate::physics_core::layout::prof_calls::{EnterHost, ProfHost};
use crate::physics_core::layout::{self, physics_object as core_physics};
use crate::store::Raw;

use crate::step::{Ctx, Host, Regs, Return};

/// The counter: the runner's without a call ([`Host::query_counter`]).
pub(crate) struct Timer<'a> {
    pub(crate) host: &'a dyn Host,
    pub(crate) mem: Mem,
}

impl ProfHost for Timer<'_> {
    fn counter(&mut self, at: u32) -> u32 {
        self.host.query_counter(at)
    }
}

/// The profiler scope of a bound function, as the original's frame runs it: `E46ProfChan::Enter(chan, sample, name, 0)`
/// (ecx the channel, the sample and the name on the stack), the body, then `ProfExit(chan)`. `local` is the 8-byte word
/// the counter goes to (below `ProfExit`'s entry). Returns the eax `ProfExit` leaves, which the function's `ret` keeps.
pub(crate) fn scope(ctx: &mut Ctx, chan: u32, sample: u32, name: u32, local: u32, body: impl FnOnce(&mut Ctx)) -> u32 {
    let mut timer = Timer { host: ctx.host, mem: ctx.mem.clone() };
    layout::prof_chan_enter(&mut timer, &mut ctx.mem, chan, sample, name, 0);
    body(ctx);
    layout::prof_exit(&mut timer, &mut ctx.mem, chan, local)
}

/// `CPhysics::StepForward` (0x5273a0), entered directly from `Runner::step` with `r` (`r.ecx` the physics object,
/// `r.esp` the return slot, `substeps` the count).
pub(crate) fn step_forward_at(host: &dyn Host, mem: &mut Mem, r: &Regs, substeps: u32) -> Return {
    let stack = layout::StepStack::new(r.esp);
    layout::seed_step_forward_entry(
        mem,
        stack,
        r.ebx,
        r.esi,
        r.edi,
        core_physics::STEP_FORWARD_SAMPLE,
        core_physics::STEP_FORWARD_NAME,
    );
    let mut ctx = Ctx { mem: mem.clone(), host };
    let eax = scope(
        &mut ctx,
        stack.outer_channel(),
        core_physics::STEP_FORWARD_SAMPLE,
        core_physics::STEP_FORWARD_NAME,
        stack.outer_prof_local(),
        |ctx| {
            let mut calls = PhysicsStepCalls { mem: ctx.mem.clone(), host: ctx.host, stack };
            super::on_core(ctx, |core| layout::step_forward(core, &mut calls, r.ecx, substeps, r.ebp, stack));
        },
    );
    Return::void(eax, 4)
}

/// Typed host calls made by StepForward and the Work5500 body pass, at their original entry stack pointers.
struct PhysicsStepCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    stack: layout::StepStack,
}

impl<S: Raw> NodeHost<S> for PhysicsStepCalls<'_> {
    fn force_input(&mut self, mem: &mut S, node: u32) {
        let target = layout::virtual_target(mem, node, 0x5c);
        crate::step::wheel::call_wheel(self.host, node, self.stack.work_slot_void(), target, node, &[]);
    }

    fn force_to_accel(&mut self, mem: &mut S, node: u32) {
        let target = layout::virtual_target(mem, node, 0x64);
        crate::step::wheel::call_wheel(self.host, node, self.stack.work_slot_void(), target, node, &[]);
    }

    fn integrate(&mut self, mem: &mut S, node: u32, p: f32) {
        layout::seed_body_pass_edi(mem.mem_mut(), self.stack);
        let target = layout::virtual_target(mem, node, 0x6c);
        crate::step::wheel::call_wheel(self.host, node, self.stack.work_slot_arg(), target, node, &[p.to_bits()]);
    }

    fn child_walk(&mut self, mem: &mut S, node: u32, p: f32) {
        let target = layout::virtual_target(mem, node, 0x58);
        crate::step::wheel::call_wheel(self.host, node, self.stack.work_slot_arg(), target, node, &[p.to_bits()]);
    }
}

impl<S: Raw> core_physics::StepHost<S> for PhysicsStepCalls<'_> {
    fn pre_step(&mut self, target: u32, node: u32, dt: f32) {
        crate::step::wheel::call_wheel(self.host, node, self.stack.loop_arg(), target, node, &[dt.to_bits()]);
    }

    fn post_bodies(&mut self, target: u32, node: u32, dt: f32) {
        if crate::step::car_body::dispatch(
            self.host,
            &mut self.mem,
            self.stack.loop_arg(),
            target,
            node,
            &[dt.to_bits()],
        )
        .is_some()
        {
            return;
        }
        crate::step::call_or_trivial(self.host, self.stack.loop_arg(), target, node, &[dt.to_bits()]);
    }

    fn init_pass(&mut self, entry_sp: u32, target: u32, node: u32) {
        crate::step::wheel::call_wheel(self.host, node, entry_sp, target, node, &[]);
    }

    fn post_contact(&mut self, target: u32, node: u32) {
        crate::step::wheel::call_wheel(self.host, node, self.stack.loop_void(), target, node, &[]);
    }

    fn end_step(&mut self, target: u32, node: u32) {
        crate::step::wheel::call_wheel(self.host, node, self.stack.loop_void(), target, node, &[]);
    }

    fn telemetry_substep(&mut self, receiver: u32, count: u32) {
        crate::step::call_or_trivial(self.host, self.stack.loop_arg(), 0x499e60, receiver, &[count]);
    }

    fn collide_window(&mut self, physics: u32, window: f32) {
        // `CPhysics::CollideWork`'s port, counted as its run.
        crate::step::enter(self.host, self.stack.loop_arg());
        let mut ctx = Ctx { mem: self.mem.clone(), host: self.host };
        super::detection::collide_window_at(&mut ctx, self.stack.loop_arg(), physics, window);
    }

    fn penetration_scope(&mut self, stack: layout::StepStack, physics: u32, telemetry: u32) {
        layout::seed_penetration_entry(
            &mut self.mem,
            stack,
            core_physics::PENETRATION_SAMPLE,
            core_physics::PENETRATION_NAME,
        );
        let mut nested = Ctx { mem: self.mem.clone(), host: self.host };
        scope(
            &mut nested,
            stack.penetration_channel(),
            core_physics::PENETRATION_SAMPLE,
            core_physics::PENETRATION_NAME,
            stack.penetration_prof_local(),
            |ctx| {
                crate::step::enter(ctx.host, stack.loop_void());
                super::detection::penetration_check_at(ctx, stack.loop_void(), physics);
                let events = layout::step_scratch_events(&ctx.mem, physics);
                crate::step::call_or_trivial(ctx.host, stack.loop_arg(), 0x499e70, telemetry, &[events]);
                layout::seed_penetration_exit(&mut ctx.mem, stack);
            },
        );
    }

    fn solver_clear_rows(&mut self, solver: u32) {
        // `E38_004FB7F0`'s port, a leaf binding: counted as its run.
        self.host.ran_direct();
        crate::step::collision::clear_contact_rows_at(self.host, &mut self.mem, solver);
    }

    fn solver_hit_count(&mut self, solver: u32) -> u32 {
        // `E38_004FBCA0`'s port, a leaf binding: counted as its run.
        self.host.ran_direct();
        crate::collision::layout::event_count(&self.mem, solver)
    }

    fn solver_sweep_events(&mut self, solver: u32) {
        // `E38_004FBC20`'s port, counted as its run. The call's return slot stays, as the call left it.
        crate::step::enter(self.host, self.stack.loop_void());
        crate::step::collision::refresh_events_at(self.host, &mut self.mem, solver);
    }

    fn solver_step(&mut self, solver: u32) {
        // `E38_004FC590X`'s port, counted as its run.
        crate::step::enter(self.host, self.stack.loop_void());
        crate::step::collision::correct_penetrations_at(self.host, &mut self.mem, self.stack.loop_void(), solver);
    }

    fn solver_pass(&mut self, solver: u32) {
        // `E38_004FCA20`'s port, counted as its run.
        crate::step::enter(self.host, self.stack.loop_void());
        crate::step::collision::solve_due_events_at(self.host, &mut self.mem, self.stack.loop_void(), solver);
    }

    fn solver_post(&mut self, _target: u32, solver: u32) {
        crate::collision::layout::expect_solver(&self.mem, solver);
        crate::step::collision::drain_events_at(self.host, &mut self.mem, solver);
    }

    fn telemetry_after_solve(&mut self, receiver: u32) {
        crate::step::call_or_trivial(self.host, self.stack.loop_void(), 0x499e90, receiver, &[]);
    }

    fn reset_drive_part(&mut self, drive: u32) {
        self.host.ran_direct();
        crate::engine_driveline::layout::car::reset_drive_part(&self.host.typed(), &mut self.mem, drive);
    }
}

/// The calls the damper workers make on a collision event's solids: the slot 0x80 of the solid dispatched on its
/// kind, then `CSolid::VfDx` and `VfEx` with the float.
struct Solids<'a> {
    host: &'a dyn Host,
    mem: Mem,
    /// The worker esp the `Work5640`/`Work5760` call entered at: the nested `VfDx`/`VfEx` enter where the
    /// original's frame stack placed them below it, as the binding's call did.
    worker_sp: u32,
}

impl Solids<'_> {
    /// Where the original's frame stack placed a nested `VfDx`/`VfEx` call below the worker esp.
    fn nested_sp(&self) -> u32 {
        (self.worker_sp - 0x1000) & !0xf
    }
}

impl SolidHost for Solids<'_> {
    fn takes_part(&mut self, solid: u32) -> u32 {
        crate::step::entities::dispatch::takes_part(self.host, &mut self.mem, solid)
    }

    fn back_step(&mut self, solid: u32, f: f32) {
        let sp = self.nested_sp();
        crate::step::rigid_body::back_step_at(self.host, &mut self.mem, sp, solid, f);
    }

    fn advance_rest(&mut self, solid: u32, f: f32) {
        let sp = self.nested_sp();
        crate::step::rigid_body::advance_rest_at(self.host, &mut self.mem, sp, solid, f);
    }
}

/// `CPhysics::Work5640` on the physics, as the binding runs it: its contact bodies back-stepped.
pub(crate) fn advance_bodies_at(host: &dyn Host, mem: &mut Mem, physics: u32, worker_sp: u32) {
    let mut calls = Solids { host, mem: mem.clone(), worker_sp };
    layout::advance_contact_bodies(mem, &mut calls, physics);
}

/// `CPhysics::Work5760` on the physics with `window`, as the binding runs it.
pub(crate) fn advance_bodies_remainder_at(host: &dyn Host, mem: &mut Mem, physics: u32, window: f32, worker_sp: u32) {
    let mut calls = Solids { host, mem: mem.clone(), worker_sp };
    layout::advance_contact_bodies_remainder(mem, &mut calls, physics, window);
}

/// The sample enter's unlink: `CLink::Unlink`'s port, counted as its run.
impl EnterHost for Timer<'_> {
    fn unlink(&mut self, sample: u32) {
        self.host.ran_direct();
        crate::step::collision::unlink_at(self.host, &mut self.mem, sample);
    }
}
