//! `CHingedRigidBody`'s simulation (`rbr_physics::entities::hinge_*`, 0x51c960-0x51ff00) and the state emit.

use rbr_physics::entities::hinge_advance;
use rbr_physics::entities::hinge_car_transform::{self, CarPathCalls};
use rbr_physics::entities::hinge_impulse;
use rbr_physics::entities::hinge_pivot::PivotCalls;
use rbr_physics::entities::hinge_pose::{PoseCalls, PoseState};
use rbr_physics::entities::hinge_refresh::{self, RefreshCalls, RefreshState};
use rbr_physics::entities::hinge_slip::SlipCalls;
use rbr_physics::entities::hinge_solve::{ContactHandles, EntryTerms, Outcome, SolveCalls, SolveTerms};
use rbr_physics::entities::layout;
use rbr_physics::entities::store::HingeStore;
use rbr_physics::math::vec::Vec4;
use rbr_physics::mem::Mem;
use rbr_physics::physics_core::{self, layout::SignalHost};

use super::{entity_slots, BODY_COMPOSE, STATE_EMIT, TO_QUAT, VF81X, XFORM_8130};
use crate::engine_driveline::E01LOG;
use crate::enter;
use crate::entities::Op;
use crate::rigid_body::{held_solids, on_solids, with_solids, E43VF64, E43VF6C};
use crate::{aligned_frame, Ctx, Decline, Host, Regs, Return};

/// The state signal's slot count (`CMultiSignal1` has 32 slots).
const SIGNAL_SLOTS: u32 = 0x20;
/// The state emit's messages (the recursion and the range log's text, and the function's name).
const MSG_RECURSIVE: u32 = 0x730358;
const MSG_RANGE: u32 = 0x73032c;
const MSG_NAME: u32 = 0x73d4b0;

/// The entry esp of a call at `sp` to one of the hinged body's own functions, taken as a plain call from the hinged
/// body `body`'s code, counted as a run ([`Host::ran_direct`]). On a held body ([`Host::call_in_place`] before) none of
/// the call's words are written (their callers read none after it; residue audit, notes/physics.md "Store seam"),
/// else they are, as the host writes them.
fn enter_hinge(host: &dyn Host, mem: &mut Mem, sp: u32, body: u32, args: &[u32]) -> u32 {
    if held_solids(host).held(body).is_some() {
        crate::enter_leaf(host, sp)
    } else {
        enter(host, mem, sp, args)
    }
}

/// `NTweak::CBase::SetDirty` (0x52f450) on the tweak at `object` of a held hinged body: its one write, the dirty word
/// (the body's NTweak headers stay on the image), here, counted as a run ([`Host::ran_direct`]).
pub(super) fn set_dirty(host: &dyn Host, mem: &mut Mem, object: u32) {
    host.ran_direct();
    crate::rigid_body::set_solid_word(host, mem, object + rbr_physics::ntweak::DIRTY, 1);
}

/// The calls `SimF950` makes, at the original's depths: the frame is 16-aligned from the entry esp (`push ebp; and esp,
/// -16`), and each call enters where the original's pushes put it below that frame.
struct F950Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl hinge_advance::Calls for F950Host<'_> {
    fn integrate_unowned(&mut self, this: u32, dt: f32) -> u32 {
        self.host.call_at(self.frame - 0x48, E43VF6C, this, &[dt.to_bits()]).eax
    }

    /// In a held step `SetDirty`'s one write, the tweak's dirty word (the hinge's headers stay in the image; a held
    /// solid's word if its table names it), here ([`Host::ran_direct`]); else the host.
    fn mark_dirty(&mut self, at: u32) {
        set_dirty(self.host, &mut self.mem, at);
    }

    fn scale_vector(&mut self, vec: u32, s: f32, out: u32) {
        // `CFloat3::Scale`'s port, a leaf binding: no call words, counted as its run.
        self.host.ran_direct();
        crate::rigid_body::with_solids(self.host, &mut self.mem, |solids| {
            rbr_physics::collision::layout::scaled(solids, vec, out, s)
        });
    }

    fn apply_stops(&mut self, this: u32) {
        enter_hinge(self.host, &mut self.mem, self.frame - 0x44, this, &[]);
        entity_slots::limit_update(self.host, &mut self.mem, this);
    }

    fn update_pose(&mut self, this: u32) {
        let esp = enter_hinge(self.host, &mut self.mem, self.frame - 0x44, this, &[]);
        sim_d160(self.host, &mut self.mem, esp, this);
    }

    fn emit_state(&mut self, signal: u32, sig: u32) -> u32 {
        crate::fill_residue(&mut self.mem, sig + 4, 3);
        self.host.call_at(self.frame - 0x48, STATE_EMIT, signal, &[sig]).eax
    }
}

/// thiscall `(dt)`: `CHingedRigidBody::SimF950` (0x51f950), the hinge's per-step update (see
/// `rbr_physics::entities::hinge_advance`). The payload is written in the frame's slot the original uses (`frame - 0x30`).
pub(super) fn sim_f950_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let dt = f32::from_bits(r.stack[0]);
    let frame = aligned_frame(r.esp);
    let mut calls = F950Host { mem: ctx.mem.clone(), host: ctx.host, frame };
    let eax = on_solids(ctx, |s| layout::hinge_advance_at(s, r.ecx, dt, frame - 0x30, &mut calls));
    Ok(Return::void(eax, 4))
}

/// The state emit's connections and messages, through the host. `eax` is what the original leaves: the last call's eax
/// (an invoke's, or a log's), 0 when nothing was called.
struct StateEmit<'a> {
    host: &'a dyn Host,
    sp: u32,
    eax: u32,
}

impl SignalHost for StateEmit<'_> {
    /// `Invoke(sig)`: vtable slot 1 of the connection, thiscall, entered 24 bytes below the emit's entry esp.
    fn invoke(&mut self, mem: &mut Mem, conn: u32, sig: u32) {
        let slot = mem.u32(mem.u32(conn) + 4);
        self.eax = self.host.call_at(self.sp, slot, conn, &[sig]).eax;
    }

    /// `E01Log(6, 0, ...)` (cdecl): an emission while the signal is emitting.
    fn log_recursive(&mut self) {
        let args = [6, 0, MSG_RECURSIVE, MSG_NAME];
        self.eax = self.host.call_at(self.sp, E01LOG, 0, &args).eax;
    }

    /// `E01Log(7, 0, ...)`: the count is out of range. The binding declines first (the original traps after the log).
    fn log_range(&mut self, count: u32) {
        let args = [7, 0, MSG_RANGE, MSG_NAME, count];
        self.eax = self.host.call_at(self.sp, E01LOG, 0, &args).eax;
    }
}

/// thiscall `(sig)`: `CMultiSignal1<const CSigMrRBodyState&>::Emit` (0x51f700), the physics core's emit (see
/// `rbr_physics::physics_core::layout::emit`). The count's range is checked first: the original logs and traps, which the
/// binding leaves to the original.
pub(super) fn state_emit_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let signal = r.ecx;
    let count_at = physics_core::layout::signal_count_at(&ctx.mem, signal);
    if count_at != 0
        && physics_core::layout::signal_guard(&ctx.mem, signal) == 0
        && ctx.mem.u32(count_at) >= SIGNAL_SLOTS
    {
        return Err(Decline::Unsupported("the signal's slot count is out of range (the original traps)"));
    }
    let mut emit = StateEmit { host: ctx.host, sp: r.esp - 24, eax: 0 };
    physics_core::layout::emit(&mut ctx.mem, &mut emit, signal, r.stack[0]);
    Ok(Return::void(emit.eax, 4))
}

/// `CHingedRigidBody::SimC960` (0x51c960), the rotation block from the hinge angle. Its eax is the sine and cosine's
/// residue, a scratch value no caller reads.
fn sim_c960(host: &dyn Host, mem: &mut Mem, this: u32) {
    with_solids(host, mem, |s| layout::hinge_rotation(s, this));
}

/// `CHingedRigidBody::SimEA80` (0x51ea80), the sum of the active limits' residuals. The inner `SimCF10` calls are the
/// port's own, so they are not made.
fn sim_ea80(host: &dyn Host, mem: &mut Mem, this: u32) -> f32 {
    with_solids(host, mem, |s| layout::hinge_limit_sum(s, this))
}

/// The slip term's calls on the original's objects, at the depths below the frame: `E01Vec4::CopyFrom` (-0x78) and the
/// walks (`E43PairWalk::MB560`, -0x80), as `SimCFF0`'s pushes put them.
struct SlipHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl SlipCalls for SlipHost<'_> {
    fn copy_vector(&mut self, to: u32, from: u32) {
        crate::collision::copy_vec4(self.host, &mut self.mem, to, from);
    }

    fn carry(&mut self, receiver: u32, a: u32, b: u32, out: u32) -> [f32; 3] {
        crate::entities::op(self.host, self.frame - 0x80, receiver, Op::Mb560 { a, b, c: out });
        layout::vec3(&self.mem, out)
    }

    fn car_speed(&self, state: u32) -> f32 {
        self.mem.car_speed(state)
    }
}

/// `CHingedRigidBody::SimCFF0` (0x51cff0) entered at `esp`, the slip term.
fn sim_cff0(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32) -> f32 {
    let frame = aligned_frame(esp);
    let mut calls = SlipHost { mem: mem.clone(), host, frame };
    with_solids(host, mem, |s| layout::slip_term_at(s, this, frame, &mut calls))
}

/// The pivot's calls on the original's objects, at the depths below the frame: the walks (`MB560`, -0x70) and
/// `CCar::BodyCompose` (-0x6c).
struct PivotHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl PivotCalls for PivotHost<'_> {
    fn store_vector(&mut self, at: u32, words: [u32; 3]) {
        layout::store_walk_vector(&mut self.mem, at, words);
    }

    fn carry(&mut self, receiver: u32, a: u32, b: u32, out: u32) -> [f32; 3] {
        crate::entities::op(self.host, self.frame - 0x70, receiver, Op::Mb560 { a, b, c: out });
        layout::vec3(&self.mem, out)
    }

    fn compose_with_car(&mut self, car: u32, a: u32, out: u32) -> [f32; 3] {
        self.host.call_at(self.frame - 0x6c, BODY_COMPOSE, car, &[a, out]);
        layout::vec3(&self.mem, out)
    }
}

/// `CHingedRigidBody::SimE1D0` (0x51e1d0) entered at `esp`, the pivot and settle.
fn sim_e1d0(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32) {
    let frame = aligned_frame(esp);
    let mut calls = PivotHost { mem: mem.clone(), host, frame };
    with_solids(host, mem, |s| layout::pivot_at(s, this, frame, &mut calls));
}

/// `SimD160`'s calls on the original's objects, at the depths below the frame: `CCar::Xform8130` (-0x6c), `MB560`
/// (-0x70), `SimC960` (-0x64) and `E34Quat::ToQuat` (-0x68). `load` and `store` read and write the body.
struct D160Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
    this: u32,
}

impl PoseCalls for D160Host<'_> {
    fn load(&self) -> PoseState {
        with_solids(self.host, &mut self.mem.clone(), |s| s.pose_state(self.this))
    }

    fn store(&mut self, state: &PoseState) {
        with_solids(self.host, &mut self.mem, |s| s.store_pose_state(self.this, state));
    }

    fn car_transform(&mut self, car: u32, pose: u32, out: u32) {
        self.host.call_at(self.frame - 0x6c, XFORM_8130, car, &[pose, out]);
    }

    fn carry_into_car(&mut self, car: u32, vector: u32, identity: u32, out: u32) {
        crate::entities::op(self.host, self.frame - 0x70, car, Op::Mb560 { a: vector, b: identity, c: out });
    }

    fn update_hinge_rotation(&mut self, body: u32) {
        enter_hinge(self.host, &mut self.mem, self.frame - 0x64, body, &[]);
        sim_c960(self.host, &mut self.mem, body);
    }

    fn matrix_to_quaternion(&mut self, matrix: u32, out: u32) {
        self.host.call_at(self.frame - 0x68, TO_QUAT, matrix, &[out]);
    }
}

/// `CHingedRigidBody::SimD160` (0x51d160) entered at `esp`, the hinge's frame update.
fn sim_d160(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32) {
    let mut calls = D160Host { mem: mem.clone(), host, frame: aligned_frame(esp), this };
    with_solids(host, mem, |s| layout::pose_at(s, this, &mut calls));
}

/// `SimEAD0`'s calls on the original's objects, at the depths below the frame: `SimE1D0`, `SimCFF0` and `SimEA80`
/// (-0xb4), and the vote (`E47Solid::Vf81x`, -0xc0) with the two vectors and 3.0. `voted` is the vote's answer, which
/// the solve's eax depends on.
struct SolveHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
    voted: bool,
}

impl SolveCalls for SolveHost<'_> {
    fn linked(&self, this: u32) -> bool {
        self.mem.hinge_linked(this)
    }

    fn owned(&self, this: u32) -> bool {
        self.mem.hinge_owned(this)
    }

    fn force_pass(&mut self, this: u32) -> u32 {
        self.host.call_at(self.frame - 0xb4, E43VF64, this, &[]).eax
    }

    fn entry_terms(&self, this: u32) -> EntryTerms {
        self.mem.solve_entry_terms(this)
    }

    fn update_pivot(&mut self, this: u32) {
        let esp = enter_hinge(self.host, &mut self.mem, self.frame - 0xb4, this, &[]);
        sim_e1d0(self.host, &mut self.mem, esp, this);
    }

    fn solve_terms(&self, this: u32) -> SolveTerms {
        with_solids(self.host, &mut self.mem.clone(), |s| s.solve_terms(this))
    }

    fn slip_torque(&mut self, this: u32) -> f32 {
        let esp = enter_hinge(self.host, &mut self.mem, self.frame - 0xb4, this, &[]);
        sim_cff0(self.host, &mut self.mem, esp, this)
    }

    fn limit_torque_sum(&mut self, this: u32) -> f32 {
        enter_hinge(self.host, &mut self.mem, self.frame - 0xb4, this, &[]);
        sim_ea80(self.host, &mut self.mem, this)
    }

    fn contact_load(&mut self, this: u32, frame: &ContactHandles) -> Option<([f32; 3], [f32; 3])> {
        let (args, sp) = ([frame.force, frame.torque, 3.0f32.to_bits()], self.frame - 0xc0);
        let voted = crate::rigid_body::contact_vote_direct(self.host, &mut self.mem, this, sp, args);
        self.voted = voted.unwrap_or_else(|| self.host.call_at(sp, VF81X, this, &args).eax) != 0;
        self.voted.then(|| (layout::vec3(&self.mem, frame.force), layout::vec3(&self.mem, frame.torque)))
    }
}

/// thiscall: `CHingedRigidBody::SimEAD0` (0x51ead0), the hinge solve (writes +0x624); an unowned body gets the force
/// pass (`E43Vf64`) instead. eax: the link when the solve returns early, the pass's eax for an unowned body, the
/// definition after a vote hit, else 0.
pub(super) fn sim_ead0_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let frame = aligned_frame(r.esp);
    let mut calls = SolveHost { mem: ctx.mem.clone(), host: ctx.host, frame, voted: false };
    let eax = match on_solids(ctx, |s| layout::hinge_solve_at(s, r.ecx, frame, &mut calls)) {
        Outcome::Linked => ctx.mem.hinge_link(r.ecx),
        Outcome::Unowned { result } => result,
        Outcome::Solved(_) if calls.voted => ctx.mem.hinge_definition(r.ecx),
        Outcome::Solved(_) => 0,
    };
    Ok(Return::void(eax, 0))
}

/// `SimEFE0`'s calls on the original's objects, each at its depth below the frame (`frame_of`, the asm's aligned frame):
/// the body's slot 36 (-0x44), the two `VfE070` (-0x5c), `CCar::BodyCompose` (-0x4c), `SimD160` (-0x44), `SimD860`
/// (-0x48, its output at -0x20) and `E37GridOps::AddEdge` (-0x48, its vector copied to -0x10 first).
struct EfeHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
    this: u32,
}

/// `SimEFE0`'s locals below its frame: `SimD860`'s output and `AddEdge`'s vector.
const EFE0_D860_OUT: u32 = 0x20;
const EFE0_EDGE: u32 = 0x10;

impl RefreshCalls for EfeHost<'_> {
    fn load(&self) -> RefreshState {
        with_solids(self.host, &mut self.mem.clone(), |s| s.hinge_refresh_state(self.this))
    }

    fn store(&mut self, state: &RefreshState) {
        with_solids(self.host, &mut self.mem, |s| s.store_hinge_refresh_state(self.this, state));
    }

    fn wake_body(&mut self, this: u32) {
        let target = self.mem.u32(self.mem.u32(this) + 0x90);
        self.host.call_at(self.frame - 0x44, target, this, &[]);
    }

    fn build_axes(&mut self, _this: u32, args: [u32; 6]) {
        // `CHingedRigidBody::VfE070` (0x51e070), a leaf called with exactly its words: no words written.
        self.host.ran_direct();
        let [origin, direction, reference, inverse_origin, axes, inverse_axes] = args;
        let handles = rbr_physics::entities::hinge_axes::AxesHandles {
            origin,
            direction,
            reference,
            inverse_origin,
            axes,
            inverse_axes,
        };
        layout::build_hinge_axes(&mut self.mem, &handles);
    }

    fn compose_with_car(&mut self, car: u32, a: u32, out: u32) {
        self.host.call_at(self.frame - 0x4c, BODY_COMPOSE, car, &[a, out]);
    }

    fn update_pose(&mut self, this: u32) {
        let esp = enter_hinge(self.host, &mut self.mem, self.frame - 0x44, this, &[]);
        sim_d160(self.host, &mut self.mem, esp, this);
    }

    fn offset(&mut self, this: u32, out: u32) -> [f32; 3] {
        let esp = enter_hinge(self.host, &mut self.mem, self.frame - 0x48, this, &[out]);
        sim_d860(self.host, &mut self.mem, esp, this, out);
        [0, 4, 8].map(|k| self.mem.f32(out + k))
    }

    fn add_grid_edge(&mut self, grid: u32, vec: [f32; 4]) {
        let at = self.frame - EFE0_EDGE;
        for (k, lane) in vec.into_iter().enumerate() {
            self.mem.set_f32(at + 4 * k as u32, lane);
        }
        // `E37GridOps::AddEdge`'s port, a leaf binding: its one write, counted as its run.
        self.host.ran_direct();
        rbr_physics::collision::layout::grid_add_edge(&mut self.mem, grid, at);
    }
}

/// `SimE4F0`'s car path's calls on the original's objects, each at its depth below the frame (`frame_of`): the car's
/// slot 12 (-0x48), the body's slot 12, `ComposeA` and `MB560` (-0x50), the car's slot 0x138 (-0x5c). The car is read from
/// the body (`+0x44`) at each call, as the original reads it.
struct E4F0Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
    frame: u32,
}

impl E4F0Host<'_> {
    fn car(&self) -> u32 {
        self.mem.u32(self.this + 0x44)
    }
}

impl CarPathCalls for E4F0Host<'_> {
    fn car_frame(&mut self, buf: u32) -> u32 {
        let car = self.car();
        let target = self.mem.u32(self.mem.u32(car) + 0x30);
        crate::call_or_trivial(self.host, self.frame - 0x48, target, car, &[buf])
    }

    fn body_frame(&mut self, v: u32, u: u32) -> u32 {
        let target = self.mem.u32(self.mem.u32(self.this) + 0x30);
        crate::call_or_trivial(self.host, self.frame - 0x50, target, self.this, &[v, u])
    }

    fn carry_pose(&mut self, x: u32, a: u32, b: u32, c: u32) {
        crate::entities::op(self.host, self.frame - 0x50, x, Op::ComposeA { src: a, o2: b, out: c });
    }

    fn carry(&mut self, x: u32, a: u32, b: u32, c: u32) {
        crate::entities::op(self.host, self.frame - 0x50, x, Op::Mb560 { a, b, c });
    }

    fn car_forward(&mut self, args: [u32; 6]) -> u32 {
        let car = self.car();
        let target = self.mem.u32(self.mem.u32(car) + 0x138);
        self.host.call_at(self.frame - 0x5c, target, car, &args).eax
    }
}

struct F350Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl rbr_physics::entities::layout::ImpulseCalls for F350Host<'_> {
    fn xform(&mut self, car: u32, pose: u32) -> Vec4 {
        // The transformed axis at `-0x50`.
        let out = self.frame - 0x50;
        self.host.call_at(self.frame - 0x7c, 0x4e68e0, car, &[pose, out]);
        Vec4::load(&self.mem, out)
    }

    fn construct(&mut self) {
        // The scratch at `-0x10`, never read: keep the call's placement.
        self.host.call_at(self.frame - 0x78, 0x52f090, self.frame - 0x10, &[0]);
    }

    fn scale(&mut self, vector: Vec4, scalar: f32) -> Vec4 {
        // The axis at `-0x50`, the scaled axis at `-0x20`: `CFloat3::Scale`'s port, a leaf binding.
        let (at, out) = (self.frame - 0x50, self.frame - 0x20);
        vector.store(&mut self.mem, at);
        self.host.ran_direct();
        crate::rigid_body::with_solids(self.host, &mut self.mem, |solids| {
            rbr_physics::collision::layout::scaled(solids, at, out, scalar)
        });
        Vec4::load(&self.mem, out)
    }

    fn car_impulse(&mut self, car: u32, point: u32, scaled: Vec4, arg4: u32, magnitude: f32, arg7: u32) {
        // The scaled axis at `-0x20`.
        let scaled_at = self.frame - 0x20;
        scaled.store(&mut self.mem, scaled_at);
        let target = layout::vtable_target(&self.mem, car, 0x128);
        let args = hinge_impulse::car_impulse_args(point, scaled_at, arg4, magnitude, arg7);
        self.host.call_at(self.frame - 0x94, target, car, &args);
    }

    fn clear_car(&mut self, car: u32, body: u32) {
        self.host.call_at(self.frame - 0x78, 0x4e58f0, car, &[body]);
    }

    fn exclude(&mut self, body: u32, car: u32) {
        // `CEntity::E43_ExclA060` (0x51a060), a leaf called with exactly its words: no words written.
        self.host.ran_direct();
        layout::remove_exclusion(&mut self.mem, body, car);
    }
}

/// thiscall `(a, b, c, d, e, f)`, `ret 0x18`: `CHingedRigidBody::SimE4F0` (0x51e4f0), and `CMountedRigidBody::Vf138`
/// (0x521a50, the same asm). An unowned body forwards its arguments to `CSolid::E43Vf138` (ported in `rigid_body`); an
/// owned one runs the car path (`hinge_car_transform`).
pub(super) fn sim_e4f0_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, c, d, e, f, ..] = r.stack;
    let args = [a, b, c, d, e, f];
    if !ctx.mem.hinge_owned(r.ecx) {
        return crate::rigid_body::e43vf138(ctx, r);
    }
    let frame = aligned_frame(r.esp);
    let mut calls = E4F0Host { mem: ctx.mem.clone(), host: ctx.host, this: r.ecx, frame };
    let eax = hinge_car_transform::forward_through_car(&mut calls, args, [frame - 0x30, frame - 0x20, frame - 0x10]);
    Ok(Return::void(eax, 0x18))
}

/// thiscall eight words, `ret 0x20`: `CHingedRigidBody::SimF350` (0x51f350). The unowned path shares the ported
/// `CSolid::E43Vf128`; the owned path calls the original car and fence-independent helpers at their assembly stack depths.
pub(super) fn sim_f350_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let args: [u32; 8] = r.stack[..8].try_into().expect("SimF350 has eight stack words");
    if !ctx.mem.hinge_owned(r.ecx) {
        return crate::rigid_body::impulse_run(ctx, r);
    }
    let frame = aligned_frame(r.esp);
    let mut calls = F350Host { mem: ctx.mem.clone(), host: ctx.host, frame };
    on_solids(ctx, |s| layout::apply_impulse_owned(s, r.ecx, args, &mut calls));
    Ok(Return::void(0, 0x20))
}

/// Where a detach's frame holds what its callees take by address, from the frame's base: 0 where the function has none.
struct DetachSlots {
    /// The position composed through the car.
    composed: u32,
    /// The orientation turned by the car's.
    turned: u32,
    /// The detach signal's payload.
    payload: u32,
    /// The body event.
    event: u32,
}

const DA60_SLOTS: DetachSlots = DetachSlots { composed: 0x20, turned: 0x30, payload: 0, event: 0 };
const FD00_SLOTS: DetachSlots = DetachSlots { composed: 0, turned: 0, payload: 0x10, event: 0x40 };
const STEP_BIG_SLOTS: DetachSlots = DetachSlots { composed: 0x40, turned: 0x50, payload: 0x18, event: 0x60 };

/// The original callees of `SimDA60`, `SimFD00` and `StepBig`, through the host. The struct holds the function's frame
/// (its esp after the prologue) and where it keeps each value; the calls enter at the original's depths, the same in
/// the three.
struct DetachHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
    slots: DetachSlots,
}

impl DetachHost<'_> {
    /// `CCar::ToWorld` (0x4e68e0) of the vector at `local` into the frame's `out`.
    fn car_to_world(&mut self, car: u32, local: u32, out: u32) -> Vec4 {
        self.host.call_at(self.frame - 0xc, 0x4e68e0, car, &[local, self.frame + out]);
        Vec4::load(&self.mem, self.frame + out)
    }
}

impl layout::PoseToWorldCalls for DetachHost<'_> {
    fn compose_a(&mut self, car: u32, src: u32, o2: u32) -> Vec4 {
        let out = self.frame + self.slots.composed;
        crate::entities::op(self.host, self.frame - 0x10, car, Op::ComposeA { src, o2, out });
        Vec4::load(&self.mem, out)
    }

    fn quat_mul(&mut self, this: u32, b: u32) -> Vec4 {
        // `E15Shell::M83DD0`'s port, a leaf: no call words, counted as its run.
        let out = self.frame + self.slots.turned;
        self.host.ran_direct();
        crate::rigid_body::with_solids(self.host, &mut self.mem, |s| {
            let p = crate::rigid_body::load_quat(s, this);
            let p = rbr_physics::math::quat::mul(p, crate::rigid_body::load_quat(s, b));
            crate::rigid_body::store_quat(s, out, p);
        });
        Vec4::load(&self.mem, out)
    }
}

impl layout::DetachCalls for DetachHost<'_> {
    fn pose_to_world(&mut self, mem: &mut Mem, body: u32) {
        let esp = enter(self.host, mem, self.frame - 4, &[]);
        sim_da60(self.host, mem, esp, body);
    }

    fn to_world_linear(&mut self, car: u32, local: u32) -> Vec4 {
        self.car_to_world(car, local, 0x30)
    }

    fn to_world_angular(&mut self, car: u32, local: u32) -> Vec4 {
        self.car_to_world(car, local, 0x20)
    }

    fn slot(&mut self, mem: &mut Mem, body: u32, slot: u32) {
        let target = layout::vtable_target(mem, body, slot);
        self.host.call_at(self.frame - 4, target, body, &[]);
    }

    fn clear_accumulators(&mut self, mem: &mut Mem, body: u32) {
        // `CSolid::E43ClearAcc` (0x529e60), a leaf called with exactly its words: no words written.
        self.host.ran_direct();
        entity_slots::clear_acc(self.host, mem, body);
    }

    fn unlink(&mut self, _: &mut Mem, link: u32) {
        self.host.call_at(self.frame - 4, 0x4e41a0, link, &[]);
    }

    fn init_walker_marks(&mut self, mem: &mut Mem, body: u32) {
        // `CEntity::E43_InitBD0` (0x519bd0), a leaf called with exactly its words: no words written.
        self.host.ran_direct();
        layout::init_walker_marks(mem, body);
    }

    fn cell_link_at(&mut self, _: &mut Mem, grid: u32, x: u32, y: u32) -> u32 {
        self.host.call_at(self.frame - 0xc, 0x4e03b0, grid, &[x, y]).eax
    }

    fn move_to_cell(&mut self, mem: &mut Mem, link: u32, cell: u32) {
        // `CBodyLink::MoveToCell`'s port, a leaf-shaped callee: counted as its run.
        self.host.ran_direct();
        crate::collision::move_to_cell_at(self.host, mem, link, cell);
    }

    fn file_in_state(&mut self, _: &mut Mem, state: u32, body: u32) {
        // `CPhysics::CState::RegWall`'s port (`register_entity`, its list tests through dispatch): counted as its run.
        self.host.ran_direct();
        crate::physics_core::register_entity_at(self.host, &mut self.mem, state, body);
    }

    fn emit_detach(&mut self, signal: u32, owner: u32) {
        let payload = self.frame + self.slots.payload;
        self.mem.set_u32(payload, owner);
        self.host.call_at(self.frame - 8, 0x51f580, signal, &[payload]);
    }

    fn emit_event(&mut self, signal: u32, event: layout::DetachEvent) {
        // The event: its kind (3), the owner, the pose after and the pose before. Its words 2 and 3 stay the stack's.
        let at = self.frame + self.slots.event;
        self.mem.set_u32(at, 3);
        self.mem.set_u32(at + 4, event.owner);
        event.after.position.store(&mut self.mem, at + 0x10);
        event.after.orientation.store(&mut self.mem, at + 0x20);
        event.before.position.store(&mut self.mem, at + 0x30);
        event.before.orientation.store(&mut self.mem, at + 0x40);
        self.host.call_at(self.frame - 8, 0x51f7c0, signal, &[at]);
    }
}

impl layout::MountedDetachCalls for DetachHost<'_> {
    fn world_compose(&mut self, car: u32, point: u32) -> Vec4 {
        let out = self.frame + self.slots.composed;
        self.host.call_at(self.frame - 0xc, 0x4e6950, car, &[point, out]);
        Vec4::load(&self.mem, out)
    }

    fn quat_norm(&mut self, quat: Vec4, out: u32) {
        // `E34Quat::Norm`'s port, a leaf: no call words, counted as its run.
        let at = self.frame + self.slots.turned;
        quat.store(&mut self.mem, at);
        self.host.ran_direct();
        crate::rigid_body::with_solids(self.host, &mut self.mem, |s| {
            let q = rbr_physics::math::quat::normalize(crate::rigid_body::load_quat(s, at));
            crate::rigid_body::store_quat(s, out, q);
        });
    }
}

/// thiscall, no stack arguments: `CHingedRigidBody::SimFD00` (0x51fd00), the detach from the car (`layout::detach_from_car`).
pub(super) fn sim_fd00_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let frame = aligned_frame(r.esp) - 0x90;
    let mut calls = DetachHost { mem: ctx.mem.clone(), host: ctx.host, frame, slots: FD00_SLOTS };
    let eax = on_solids(ctx, |s| layout::detach_from_car(s, r.ecx, &mut calls));
    Ok(Return::void(eax, 0))
}

/// thiscall, no stack arguments: `CMountedRigidBody::StepBig` (0x522100), the mounted body's detach from the car
/// (`layout::mounted_detach`).
pub(super) fn step_big_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let frame = aligned_frame(r.esp) - 0xb0;
    let mut calls = DetachHost { mem: ctx.mem.clone(), host: ctx.host, frame, slots: STEP_BIG_SLOTS };
    let eax = on_solids(ctx, |s| layout::mounted_detach(s, r.ecx, &mut calls));
    Ok(Return::void(eax, 0))
}

/// `CHingedRigidBody::SimDA60` (0x51da60) entered at `esp`, the body's pose through its car.
fn sim_da60(host: &dyn Host, mem: &mut Mem, esp: u32, body: u32) {
    let frame = aligned_frame(esp) - 0x40;
    let mut calls = DetachHost { mem: mem.clone(), host, frame, slots: DA60_SLOTS };
    with_solids(host, mem, |s| layout::pose_to_world(s, body, &mut calls));
}

/// thiscall: `CHingedRigidBody::SimEFE0` (0x51efe0), the hinged body's frame from its definition. Pops nothing.
pub(super) fn sim_efe0_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let frame = aligned_frame(r.esp);
    let mut calls = EfeHost { mem: ctx.mem.clone(), host: ctx.host, frame, this: r.ecx };
    let at = ctx.mem.refresh_handles(r.ecx, frame - EFE0_D860_OUT);
    hinge_refresh::refresh_hinge(&mut calls, &at);
    Ok(Return::void(0, 0))
}

/// thiscall `(link)`, `ret 4`: `CHingedRigidBody::Set650`, the hinge's link word.
pub(super) fn set_650_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    layout::set_hinge_link(&mut ctx.mem, r.ecx, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// `SimD860`'s walk at the original's frame: its vector at `frame - 0x20`, the output at `frame - 0x10`, the call's
/// return slot at `frame - 0x40` (`frame` the asm's aligned frame, `(entry esp - 4) & !0xf`).
struct D860Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl rbr_physics::entities::hinge_offset::OffsetCalls for D860Host<'_> {
    fn carry(&mut self, receiver: u32, a: [f32; 3], b: u32) -> [f32; 3] {
        let (a_at, out) = (self.frame - 0x20, self.frame - 0x10);
        for (k, x) in a.into_iter().enumerate() {
            self.mem.set_f32(a_at + 4 * k as u32, x);
        }
        crate::entities::op(self.host, self.frame - 0x40, receiver, Op::Mb560 { a: a_at, b, c: out });
        [0, 4, 8].map(|k| self.mem.f32(out + k))
    }
}

/// `CHingedRigidBody::SimD860` (0x51d860) entered at `esp`, its vector into `out`.
fn sim_d860(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32, out: u32) {
    let input = with_solids(host, mem, |s| s.offset_input(this));
    let mut calls = D860Host { mem: mem.clone(), host, frame: aligned_frame(esp) };
    let v = rbr_physics::entities::hinge_offset::hinge_offset(&mut calls, &input);
    for (k, x) in v.into_iter().enumerate() {
        mem.set_f32(out + 4 * k as u32, x);
    }
}
