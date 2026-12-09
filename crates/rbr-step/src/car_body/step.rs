//! The car's step: `StepEngine`, the emit, `Vf64x`, the aero step, `Vf6cx` and the update's callees.

use crate::stage::on_stage;
use rbr_physics::car_body::controls::ControlsCalls;
use rbr_physics::car_body::drag::DragCalls;
use rbr_physics::car_body::emit::Receive;
use rbr_physics::car_body::forces::{self, ForcesCalls};
use rbr_physics::car_body::retire::{self, RetireCheckCalls};
use rbr_physics::car_body::step::{self, StepCalls, WallHit};
use rbr_physics::car_body::transform::FRAME;
use rbr_physics::car_body::{self as car, layout};
use rbr_physics::math::vec::{Vec3, Vec4};
use rbr_physics::mem::Mem;

use super::car_calls::{
    car_calls, car_calls_at, Car, C, INDEX_LIMIT, SEND, SLOT_RECEIVE, STEP_ENGINE_NAME, STEP_ENGINE_SAMPLE,
};
use super::{on_car, on_car_in, Frame};
use crate::engine_driveline::{E01LOG, SIGNALS};
use crate::enter;
use crate::entities::{Op, REMOVE_EXCLUSION, SIM_FD00};
use crate::physics_core::MOUNTED_VF6C;
use crate::rigid_body::{E43VF6C, E46_IMPULSE640};
use crate::{physics_core, vcu, Ctx, Decline, Host, Regs, Return};
use rbr_physics::car_body::store::CarStore;

/// thiscall `(dt)`, `ret 4`: `CCar::StepEngine` (`Hook`), the steering and force-feedback step in its profiler scope. The channel is in the
/// frame at -0x14, and `ProfExit`'s counter word at -0x2c (its entry is at -0x24).
pub(super) fn step_controls(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let dt = f32::from_bits(r.stack[0]);
    let eax = physics_core::scope(ctx, r.esp - 0x14, STEP_ENGINE_SAMPLE, STEP_ENGINE_NAME, r.esp - 0x2c, |ctx| {
        let mut calls = car_calls(ctx, r);
        on_car(ctx, |m| car::controls::step_controls(&mut calls, m, r.ecx, dt));
    });
    Ok(Return::void(eax, 4))
}

/// The calls `StepEngine` makes out of its body: the scratch sim, the drive and the entity step, and `Snap9360` (bound)
/// through the host; `UpdateFfbTorque` is the bound kernel.
impl<S: CarStore> ControlsCalls<S> for Car<'_> {
    fn scratch_step(&mut self, mem: &mut S, car: u32, dt: f32) {
        // `CScratchSim::Step` (0x537f50) on the scratch: the shared direct runner, counted as its run did.
        crate::vcu::step_direct(self.host, mem.mem_mut(), layout::scratch_at(car), dt);
    }

    fn drive_step(&mut self, mem: &mut S, car: u32, dt: f32) {
        // `CDrive::Step1E0` (0x50a1e0) on the drive: the shared direct runner, with the gear payload in the
        // scratch (stack-excluded, no later reader of its words). Counted as the binding's run did.
        let drive = layout::drive_at(car);
        let payload_at = self.scratch + SEND;
        crate::engine_driveline::step_drive_direct(self.host, mem.mem_mut(), drive, dt, payload_at);
    }

    fn entity_step(&mut self, _mem: &mut S, car: u32, dt: f32) {
        let walk = crate::entities::EntityWalk::Gated(rbr_physics::entities::tree::ChildCall::CarHook(dt.to_bits()));
        crate::entities::walk_at(self.host, &self.mem, 0, car, walk);
    }

    fn update_ffb_torque(&mut self, mem: &mut S, car: u32) {
        layout::update_ffb_torque(mem, car);
    }

    fn snapshot(&mut self, _mem: &mut S, car: u32) {
        snapshot_at(self.host, &mut self.mem, 0, car);
    }
}

/// thiscall `(signal)`, `ret 4`: `CMultiSignal1<T>::Emit` on the car's signal emitter, the receivers answered in place.
/// `NAME` is the instance's function name, the busy emitter's log argument. Declines where the original traps (an index
/// out of range: `E01Log(7, ...)`, then `int3`).
pub(super) fn emit<const NAME: u32>(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let emitter = r.ecx;
    let source = ctx.mem.u32(emitter + 4);
    if source != 0 && ctx.mem.u32(emitter) == 0 && ctx.mem.u32(source) >= INDEX_LIMIT {
        return Err(Decline::Unsupported("the signal index is out of range (the original logs and traps)"));
    }
    let mut sink = Receivers { mem: ctx.mem.clone(), host: ctx.host, log_sp: r.esp - 0x18, name: NAME };
    car::emit::emit(&mut sink, &mut ctx.mem, emitter, r.stack[0]);
    Ok(Return::void(0, 4))
}

/// `E01Log`'s format for an emit while the emitter is emitting ("Recursive emission of %s\n").
const RECURSIVE_EMISSION: u32 = 0x730358;

/// The receivers' `Receive(signal)`: vtable slot 1 of each list node. The busy emitter's log enters where the original's
/// four pushes put it (`log_sp`).
struct Receivers<'a> {
    mem: Mem,
    host: &'a dyn Host,
    log_sp: u32,
    name: u32,
}

impl Receive for Receivers<'_> {
    fn receive(&mut self, node: u32, signal: u32) {
        let target = self.mem.u32(self.mem.u32(node) + SLOT_RECEIVE);
        self.host.call(target, node, &[signal]);
    }

    fn log_recursive(&mut self) {
        self.host.call_at(self.log_sp, E01LOG, 0, &[6, 0, RECURSIVE_EMISSION, self.name]);
    }
}

/// `CCar::Snap9360` (0x4e9360, thiscall, no args), the animated replay's car state (`layout::snapshot`), run on its entry
/// `esp`.
fn snapshot_body(host: &dyn Host, mem: &mut Mem, esp: u32, car: u32) {
    let frame = Frame::new(host, esp);
    let mut calls = SnapshotHost { mem: mem.clone(), host: &frame, frame: ((esp - 4) & !0xf) - 0xa0 };
    on_car_in(&frame, mem, |m| layout::snapshot(m, &mut calls, car))
}

/// `Snap9360` on `car` as the host's call at `sp`.
fn snapshot_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) {
    let esp = enter(host, mem, sp, &[]);
    snapshot_body(host, mem, esp, car);
}

/// Snap9360's frame below its entry: the composed vector at +0x10, the payload at +0x40 (its first 16 bytes the
/// residue fill). The compose runs at the original's stack pointer, the emit just below the frame.
struct SnapshotHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl<S: CarStore> layout::SnapshotCalls<S> for SnapshotHost<'_> {
    fn compose_body_into_world(&mut self, _mem: &mut S, car: u32, template: Vec4) -> Vec4 {
        let (at, out) = (self.frame + 0x20, self.frame + 0x10);
        Vec4::default().store(&mut self.mem, at);
        template.store(&mut self.mem, out);
        self.host.call_at(self.frame - 12, 0x4e8130, car, &[at, out]);
        Vec4::load(&self.mem, out)
    }

    fn emit_replay_state(&mut self, _mem: &mut S, emitter: u32, payload: layout::SnapshotPayload) {
        let at = self.frame + 0x40;
        crate::fill_residue(&mut self.mem, at, 4);
        payload.position.store(&mut self.mem, at + 0x10);
        payload.orientation.store(&mut self.mem, at + 0x20);
        self.mem.set_f32(at + 0x30, payload.steering);
        for (i, pair) in payload.wheels.into_iter().enumerate() {
            if let Some([travel, other]) = pair {
                self.mem.set_f32(at + 0x34 + 8 * i as u32, travel);
                self.mem.set_f32(at + 0x38 + 8 * i as u32, other);
            }
        }
        self.host.call_at(self.frame - 8, 0x4e85b0, emitter, &[at]);
    }
}

/// The calls `Vf64x` makes out of its own body (`forces.rs`): the car's externals, and the walk of +0x380 by its address
/// (the solid's linear acceleration: `MB560` copies it on the solids' store).
impl<S: CarStore> ForcesCalls<S> for Car<'_> {
    fn passenger_idle(&mut self, _obj: u32) {
        // `E45_P24F0` (0x5224f0) is the empty hook: it does nothing and its binding is gone, so the call is a
        // counted no-op ([`Host::ran_direct`]): no stack word is written and none is read after it.
        self.host.ran_direct();
    }

    fn update_walked_vector(&mut self, _mem: &mut S, car: u32) {
        self.host.call(0x52CB20, car, &[]);
    }

    fn walk_car_vector(&mut self, car: u32) -> Vec4 {
        let (out, frame) = (self.scratch + C, self.mem.u32(FRAME));
        crate::entities::op(self.host, 0, frame, Op::Mb560 { a: car + 0x380, b: car, c: out });
        Vec4::load(&self.mem, out)
    }

    fn push_graph(&mut self, obj: u32, first: f32, second: f32) {
        self.host.call(0x495090, obj, &[first.to_bits(), second.to_bits()]);
    }

    fn mounted_step_ready(&mut self, body: u32) -> u32 {
        // `E45_M1920` (0x521920) tests the mounted flag for 1: the port on the image, counted as its run did.
        self.host.ran_direct();
        u32::from(rbr_physics::physics_core::layout::mounted::flag_is_one(&self.mem, body))
    }

    fn mounted_action(&mut self, obj: u32) {
        self.host.call(0x521740, obj, &[]);
    }
}

/// thiscall: `CCar::Vf64x`, the car's per-step composite (`forces.rs`).
pub(super) fn apply_forces(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    if ctx.mem.u32(FRAME) == 0 {
        return Err(Decline::Unsupported("the frame global is unset (the original halts)"));
    }
    let mut calls = car_calls(ctx, r);
    let factor = super::drag_factor(ctx);
    on_car(ctx, |m| forces::apply_forces(&mut calls, m, r.ecx, factor));
    Ok(Return::void(0, 0))
}

/// The offsets of `Vf6cx`'s buffers in the scratch: the 28-byte brake-wall buffer (`BUF`), the timer's double for the drive
/// thunk (`TIMER`), and a signal payload (`PAYLOAD`: the emit takes its address, and the words follow it at +4).
const BUF: u32 = 0x80;
const TIMER: u32 = 0xA0;
const PAYLOAD: u32 = 0xB0;

/// The globals and callees `Vf6cx` takes from the original (its asm's pushes are the host call's words, in order).
const RAYCAST: u32 = 0x4E4960;
const RAYCAST_MANAGER: u32 = 0x7C63C8;
const SLOT_S80: u32 = 0x80;
const SLOT_S90: u32 = 0x90;
const BODY_STEP_BIG: u32 = 0x522100;
const TIMEKEEPER: u32 = 0x40;
const TIMEKEEPER_RECORD: u32 = 0x4A0540;
const TIMEKEEPER_UPDATE: u32 = 0x4A0320;
const EMIT_POSITION: u32 = 0x4E8B30;
const EMIT_MRR: u32 = 0x4E8BF0;
/// The emitters' offsets on the signal global (the asm's `add ecx, ...`).
const POSITION_EMITTER: u32 = 0xE220;
const MRR_EMITTER: u32 = 0xE650;
const BRAKE_WALL_EMITTER: u32 = 0xA780;

impl Car<'_> {
    /// Writes the bytes at `at`.
    fn put_bytes(&mut self, at: u32, bytes: &[u8]) {
        for (k, byte) in bytes.iter().enumerate() {
            self.mem.set_u8(at + k as u32, *byte);
        }
    }

    /// Reads `out.len()` bytes at `at` back.
    fn get_bytes(&self, at: u32, out: &mut [u8]) {
        for (k, byte) in out.iter_mut().enumerate() {
            *byte = self.mem.u8(at + k as u32);
        }
    }

    /// The payload's words at the emitter's pointer: the asm writes them from `P + 4`, and the pointer is `P`.
    fn payload(&mut self, words: &[u32]) -> u32 {
        let at = self.scratch + PAYLOAD;
        // Word 0 is the emitter's pointer slot: not written.
        crate::fill_residue(&mut self.mem, at, 1);
        for (k, word) in words.iter().enumerate() {
            self.mem.set_u32(at + 4 + 4 * k as u32, *word);
        }
        at
    }
}

/// The step holds the car's drive for `Vf6cx`'s callees.
const HELD: &str = "the car step holds the car's drive";

/// The calls `Vf6cx` makes out of its own body (`step.rs`). Each is the original's call with its pushes in order; the
/// buffers of the brake wall go through the scratch, since the original's callees write them in memory.
impl<S: CarStore + rbr_physics::physics_core::store::CoreStore> StepCalls<S> for Car<'_> {
    fn passenger_step(&mut self, mem: &mut S, passenger: u32, dt: f32) {
        // `CPassenger::Step` (0x523160) on the passenger: the walk, spring and pull, all direct on held state.
        // The walk's point goes to the scratch (`SEND`, stack-excluded) with lane 3 as the residue, as the
        // original's does; spring and pull are their ports on the image (shared pages), counted as their runs did.
        // No stack word is written and none is read after it.
        use rbr_physics::physics_core::layout::passenger_ctor::StepHost as PassengerStepHost;
        struct Direct<'a> {
            host: &'a dyn Host,
            mem: &'a mut Mem,
            temp: u32,
        }
        impl PassengerStepHost for Direct<'_> {
            fn walk(&mut self, point: [f32; 3], host: u32, out: u32) {
                for (k, value) in point.into_iter().enumerate() {
                    self.mem.set_f32(self.temp + 4 * k as u32, value);
                }
                self.mem.set_u32(self.temp + 12, crate::RESIDUE);
                let walker = self.mem.u32(crate::rigid_body::WALKER);
                crate::entities::op(
                    self.host,
                    0,
                    walker,
                    crate::entities::Op::Mb560 { a: self.temp, b: host, c: out },
                );
            }
            fn spring(&mut self, this: u32, dt: f32) {
                self.host.ran_direct();
                rbr_physics::physics_core::layout::passenger_ctor::spring(self.mem, this, dt);
            }
            fn pull(&mut self, this: u32, dt: f32) -> u32 {
                self.host.ran_direct();
                rbr_physics::physics_core::passenger_step::passenger_pull(self.mem, this, dt)
            }
        }
        // `passenger_step` needs a `CoreStore`; `Mem` (the image, shared pages) is one, as the binding uses it.
        // The car's store (`mem`, a `CarStore` with the core) reads the gravity and hosts through the held core.
        let temp = self.scratch + SEND;
        let mut direct = Direct { host: self.host, mem: &mut self.mem, temp };
        let _ = rbr_physics::physics_core::passenger_step::passenger_step(mem, &mut direct, passenger, dt);
        self.host.ran_direct();
    }

    fn scratch_idle(&mut self, _mem: &mut S, _scratch: u32, _dt: f32) {
        // `CScratchSim::NopA` (0x536f70) does nothing; its binding is gone, so the call is a counted no-op.
        self.host.ran_direct();
    }

    fn drive_idle(&mut self, _mem: &mut S, _drive: u32, _dt: f32) {
        // `CDrive::Nop3B0` (0x5043b0) does nothing; its binding is gone, so the call is a counted no-op.
        self.host.ran_direct();
    }

    fn solid_step(&mut self, _mem: &mut S, car: u32, dt: f32) {
        self.host.call(E43VF6C, car, &[dt.to_bits()]);
    }

    fn raycast(&mut self, _mem: &mut S, car: u32, out: &mut WallHit) -> u32 {
        let at = self.scratch + BUF;
        self.put_bytes(at, &out.to_bytes());
        let manager = self.mem.u32(RAYCAST_MANAGER);
        let hit = self.host.call(RAYCAST, manager, &[car + 0x140, at]).eax;
        let mut bytes = [0u8; 28];
        self.get_bytes(at, &mut bytes);
        *out = WallHit::from_bytes(&bytes);
        hit
    }

    /// The pushes are `dt`, the word at +0x10, the word at +0x14 and the buffer, so the callee reads `f` and `p` as the
    /// port takes them from the buffer. The callee may rewrite the buffer, so the bytes are read back into the hit.
    fn impulse(&mut self, _mem: &mut S, car: u32, out: &mut WallHit, f: f32, p: u32, dt: f32) {
        let at = self.scratch + BUF;
        self.put_bytes(at, &out.to_bytes());
        self.host.call(E46_IMPULSE640, car, &[at, f.to_bits(), p, dt.to_bits()]);
        let mut bytes = [0u8; 28];
        self.get_bytes(at, &mut bytes);
        *out = WallHit::from_bytes(&bytes);
    }

    fn emit_brake_wall(&mut self, mem: &mut S, out: &WallHit) {
        let at = self.scratch + BUF;
        self.put_bytes(at, &out.to_bytes());
        let emitter = mem.u32(SIGNALS) + BRAKE_WALL_EMITTER;
        let target = crate::ngp::Call::BrakeWall.address();
        self.host.call(target, emitter, &[at]);
    }

    fn walk_vector(&mut self, a: Vec3, car: u32) -> Vec3 {
        DragCalls::<S>::walk_vector(self, a, car)
    }

    fn hinged_active(&mut self, _mem: &mut S, wheel: u32) -> u32 {
        self.slot(wheel, SLOT_S80, &[]).eax
    }

    fn hinged_inactive_step(&mut self, _mem: &mut S, wheel: u32) {
        self.slot(wheel, SLOT_S90, &[]);
    }

    fn hinged_detach(&mut self, _mem: &mut S, wheel: u32) -> u32 {
        self.host.call(SIM_FD00, wheel, &[]).eax
    }

    fn mounted_step_ready(&mut self, _mem: &mut S, body: u32) -> u32 {
        // `E45_M1920`: the mounted flag is 1 (the port on the image, counted as its run did).
        self.host.ran_direct();
        u32::from(rbr_physics::physics_core::layout::mounted::flag_is_one(&self.mem, body))
    }

    fn mounted_step(&mut self, _mem: &mut S, body: u32, dt: f32) {
        self.host.call(MOUNTED_VF6C, body, &[dt.to_bits()]);
    }

    fn mounted_detach_ready(&mut self, _mem: &mut S, body: u32) -> u32 {
        // `E45_M1940`: the mounted flag is 2 (the port on the image, counted as its run did).
        self.host.ran_direct();
        u32::from(rbr_physics::physics_core::layout::mounted::flag_is_two(&self.mem, body))
    }

    fn mounted_detach_step(&mut self, _mem: &mut S, body: u32) -> u32 {
        self.host.call(BODY_STEP_BIG, body, &[]).eax
    }

    fn mounted_exclude(&mut self, _mem: &mut S, body: u32, car: u32) {
        self.host.call(REMOVE_EXCLUSION, body, &[car]);
    }

    /// The thunk takes the car's word at +0x17c and a pointer to the timer's double (a copy in the scratch).
    /// `CDriveLine::Thunk4F0` (0x50a4f0) is the drive line's `distance_at` on the held stage, counted as its run
    /// did: `E12_SampleX` ignores its `ecx`, so the thunk runs direct with no host call. The timer copy stays in
    /// the scratch for `timekeeper_record`, and no stack word is written.
    fn drive_line_value(&mut self, mem: &mut S, car: u32, timer: f64) -> f32 {
        let at = self.scratch + TIMER;
        self.put_bytes(at, &timer.to_bits().to_le_bytes());
        let word = mem.drive_line_word(car);
        self.host.ran_direct();
        let x = f32::from_bits(word);
        crate::stage::on_stage(self.host, &self.mem, |line| {
            rbr_physics::engine_driveline::layout::distance_at(line, x)
        })
        .expect("E12_SampleX outside the table (the original asserts)")
    }

    /// `Record` takes the timer by address: the copy the drive thunk call already wrote in the scratch.
    fn timekeeper_record(&mut self, mem: &mut S, f8: f32, _timer: f64) {
        let keeper = mem.u32(mem.u32(layout::WORLD) + TIMEKEEPER);
        self.host.call(TIMEKEEPER_RECORD, keeper, &[f8.to_bits(), self.scratch + TIMER]);
    }

    fn timekeeper_update(&mut self, mem: &mut S) -> u32 {
        let keeper = mem.u32(mem.u32(layout::WORLD) + TIMEKEEPER);
        self.host.call(TIMEKEEPER_UPDATE, keeper, &[]).eax
    }

    /// `CDrive::Get4540` on the held drive (a leaf on the drive's state, [`Host::ran_direct`]; [`HELD`]).
    fn drive_speed(&mut self, mem: &mut S, drive: u32) -> f32 {
        use rbr_physics::engine_driveline::{drive, store::DriveStore};
        assert!(crate::engine_driveline::is_held(self.host, drive), "{HELD}");
        self.host.ran_direct();
        crate::engine_driveline::on_drive_in(self.host, mem.mem_mut(), drive, |d| drive::drive_speed_key(&d.state()))
    }

    fn check_retire(&mut self, _mem: &mut S, car: u32, v: u32) {
        check_retire_at(self.host, &mut self.mem, 0, car, v);
    }

    fn emit_position(&mut self, mem: &mut S, payload: [u32; 5]) {
        let at = self.payload(&payload);
        let emitter = mem.u32(SIGNALS) + POSITION_EMITTER;
        self.host.call(EMIT_POSITION, emitter, &[at]);
    }

    fn drive_engine_speed(&mut self, mem: &mut S, drive: u32) -> u32 {
        use rbr_physics::engine_driveline::store::DriveStore;
        crate::engine_driveline::on_drive_in(self.host, mem.mem_mut(), drive, |d| d.state().engine_speed.to_bits())
    }

    fn emit_car_state(&mut self, mem: &mut S, payload: [u32; 3]) {
        let at = self.payload(&payload);
        let emitter = mem.u32(SIGNALS) + MRR_EMITTER;
        self.host.call(EMIT_MRR, emitter, &[at]);
    }
}

/// thiscall `(dt)`, `ret 4`: `CCar::Vf6cx`, the car's per-step composite (`step.rs`).
pub(super) fn step_car(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    if ctx.mem.u32(FRAME) == 0 {
        return Err(Decline::Unsupported("the frame global is unset (the original halts)"));
    }
    let dt = f32::from_bits(r.stack[0]);
    let mut calls = car_calls(ctx, r);
    on_car(ctx, |m| step::step_car(&mut calls, m, r.ecx, dt));
    Ok(Return::void(0, 4))
}

/// thiscall, no args, `ret 0`: `CCar::Vf98x` (0x4e6dd0, the car's slot 38), the countdown worker (`layout::run_countdown`).
pub(super) fn run_countdown(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = CountdownHost { mem: ctx.mem.clone(), host: ctx.host, frame: ((r.esp - 4) & !0xf) - 0x7c };
    let image = ctx.mem.clone();
    let residue = Some(crate::RESIDUE);
    on_stage(ctx.host, &image, |line| on_car(ctx, |m| layout::run_countdown(m, line, &mut calls, r.ecx, residue)));
    Ok(Return::void(0, 0))
}

/// `CCar::Sampler54A0` (thiscall `(a, b, c)`, 0x4e54a0), run on its entry `esp`. The car is not read; the result is the
/// vote's 1 or 0. The probe `a` is the car's position for `MotionProbe` (`car + 0x140`): read through the car's store,
/// the held solid's.
fn vote_probe_body(host: &dyn Host, mem: &mut Mem, esp: u32, [a, b, c]: [u32; 3]) -> u32 {
    let frame = Frame::new(host, esp);
    let mut calls = SamplerHost { mem: mem.clone(), host: &frame, frame: ((esp - 4) & !0xf) - 0x2c, raw: c };
    on_car_in(&frame, mem, |m| layout::vote_probe_at(m, &mut calls, a, b))
}

/// `Sampler54A0` as the host's call at `sp`.
pub(super) fn vote_probe_at(host: &dyn Host, mem: &mut Mem, sp: u32, args: [u32; 3]) -> u32 {
    let esp = enter(host, mem, sp, &args);
    vote_probe_body(host, mem, esp, args)
}

/// `Sampler54A0`'s frame below its entry: the probes at +0x1c and +0xc; the vote enters 20 bytes below it and writes
/// the caller's block at `raw`.
struct SamplerHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
    raw: u32,
}

impl<S: CarStore> layout::VoteCalls<S> for SamplerHost<'_> {
    fn vote(&mut self, mem: &mut S, up: Vec4, down: Vec4) -> Option<Vec4> {
        let (up_at, down_at) = (self.frame + 0x1c, self.frame + 0xc);
        up.store(&mut self.mem, up_at);
        down.store(&mut self.mem, down_at);
        let obj = rbr_physics::stage::layout::CollisionQuery::CarProbe.system(mem.mem());
        let target = mem.u32(mem.u32(obj));
        let hit = self.host.call_at(self.frame - 20, target, obj, &[up_at, down_at, self.raw]).eax != 0;
        hit.then(|| Vec4::load(&self.mem, self.raw))
    }
}

/// thiscall `(sel, sample)`, `ret 8`: `CCar::S184` (0x4e5270), the car's slot 97 (`layout::respawn_pose`).
pub(super) fn s184(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [sel, sample, ..] = r.stack;
    let mut calls = PoseHost { mem: ctx.mem.clone(), host: ctx.host, frame: ((r.esp - 4) & !0xf) - 0xc0 };
    on_car(ctx, |m| {
        let sel = Vec4::load(m, sel);
        let sample = Vec3::load(m, sample);
        let b_w = calls.mem.f32(calls.frame + 0x3c);
        layout::respawn_pose(m, &mut calls, r.ecx, sel, sample, b_w)
    });
    Ok(Return::void(0, 8))
}

/// thiscall `(a, b)`, `ret 8`: `CCar::Vf180` (0x4e9660), the car's slot 96, the respawn worker (`layout::respawn_car`).
pub(super) fn respawn_car(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, ..] = r.stack;
    let mut calls = WorkerHost { mem: ctx.mem.clone(), host: ctx.host, frame: ((r.esp - 4) & !0xf) - 0x50 };
    on_car(ctx, |m| {
        let a = Vec4::load(m, a);
        let b = Vec4::load(m, b);
        layout::respawn_car(m, &mut calls, r.ecx, a, b)
    });
    Ok(Return::void(0, 8))
}

/// `Slot97`'s frame below its entry: the output vector at +0x60, the quaternion at +0x50; slot 96 enters 12 bytes
/// below it. The basis `b`'s stale lane 3 (+0x3c) is read, never written.
struct PoseHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl<S: CarStore> layout::RespawnPoseCalls<S> for PoseHost<'_> {
    fn respawn_car(&mut self, mem: &mut S, car: u32, out: Vec4, quat: Vec4) {
        let (out_at, quat_at) = (self.frame + 0x60, self.frame + 0x50);
        out.store(&mut self.mem, out_at);
        quat.store(&mut self.mem, quat_at);
        let target = mem.u32(mem.u32(car) + 0x180);
        self.host.call_at(self.frame - 12, target, car, &[out_at, quat_at]);
    }
}

/// `Vf180`'s frame below its entry: the composed vector at +0x10, the emit payload at +0x30. The compose runs at
/// the original's stack pointer, the others just below the frame.
struct WorkerHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl<S: CarStore> layout::RespawnCalls<S> for WorkerHost<'_> {
    fn refresh_rotation(&mut self, mem: &mut S, car: u32) {
        let obj = car + 0xE0;
        let target = mem.u32(mem.u32(obj) + 0x44);
        self.host.call_at(self.frame - 4, target, obj, &[]);
    }

    fn compose_body_into_world(&mut self, _mem: &mut S, car: u32) -> Vec4 {
        let (at, out) = (self.frame + 0x20, self.frame + 0x10);
        Vec4::default().store(&mut self.mem, at);
        self.host.call_at(self.frame - 12, 0x4e8130, car, &[at, out]);
        Vec4::load(&self.mem, out)
    }

    fn clear_accumulators(&mut self, _mem: &mut S, car: u32) {
        self.host.call_at(self.frame - 4, 0x529e60, car, &[]);
    }

    fn wake(&mut self, mem: &mut S, car: u32) {
        let target = mem.u32(mem.u32(car) + 0x90);
        self.host.call_at(self.frame - 4, target, car, &[]);
    }

    fn emit_respawn(&mut self, _mem: &mut S, emitter: u32, payload: Vec4) {
        let at = self.frame + 0x30;
        payload.store(&mut self.mem, at);
        self.host.call_at(self.frame - 8, 0x4e8830, emitter, &[at]);
    }

    fn clear_contact_rows(&mut self, mem: &mut S, rows: u32) {
        crate::collision::clear_row_body(self.host, mem.mem_mut(), rows);
    }
}

/// `Vf98x`'s frame below its entry: the probe at +0x1c, the sample at +0xc, the voted block at +0x2c and the vote's
/// output at +0x3c. The sampler's frame sits below it, entered 20 bytes under the countdown's.
struct CountdownHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl<S: CarStore> layout::VoteCalls<S> for CountdownHost<'_> {
    fn vote(&mut self, mem: &mut S, up: Vec4, down: Vec4) -> Option<Vec4> {
        let raw = self.frame + 0x3c;
        // The vote writes three lanes of its output and the hit's copy reads four: the fourth is the residue
        // (notes/physics.md "Stack residue is behaviour"; it reaches car +0x14c through slot 97).
        self.mem.set_u32(raw + 0xc, crate::RESIDUE);
        let sampler = ((self.frame - 20 - 4) & !0xf) - 0x2c;
        SamplerHost { mem: self.mem.clone(), host: self.host, frame: sampler, raw }.vote(mem, up, down)
    }
}

impl<S: CarStore> layout::CountdownCalls<S> for CountdownHost<'_> {
    fn respawn_pose(&mut self, mem: &mut S, car: u32, sel: Vec4, sample: Vec4) {
        // On a miss the voted slot takes the probe copy; the callee takes the probe, so no reader reads it.
        let (ans, at) = (self.frame + 0x2c, self.frame + 0xc);
        sel.store(&mut self.mem, ans);
        sample.store(&mut self.mem, at);
        let target = mem.u32(mem.u32(car) + 0x184);
        self.host.call_at(self.frame - 16, target, car, &[ans, at]);
    }

    fn set_commanded_gear(&mut self, _mem: &mut S, drive: u32, value: u32) {
        self.host.call_at(self.frame - 12, vcu::M6840, drive, &[value]);
    }

    fn start_window(&mut self, mem: &mut S, car: u32) {
        let target = mem.u32(mem.u32(car) + 0x48);
        self.host.call_at(self.frame - 8, target, car, &[]);
    }
}

/// The calls `Update9AF0` makes out of its own body (`update_9af0.rs`): the externals on the car and its objects, each
/// as the asm pushes it. The timer takes the entry's address, the emits take their payloads by address (in scratch).
impl RetireCheckCalls for Car<'_> {
    fn timer_gap(&mut self, obj: u32, at: u32) -> f64 {
        self.host.call(TIMER_GAP, obj, &[at]).st0
    }

    fn flow_holds(&mut self, obj: u32) -> u32 {
        crate::enter(self.host, &mut self.mem, 0, &[]);
        self.mem.flow_holds(obj)
    }

    fn blocked(&mut self, car: u32) -> u32 {
        self.slot(car, SLOT_S8C, &[]).eax
    }

    fn assist(&mut self, car: u32, words: [u32; 3]) {
        super::assist::assist_at(self.host, &mut self.mem, 0, car, words);
    }

    fn emit_retire(&mut self, obj: u32, code: u32) {
        let at = self.scratch + SEND;
        self.mem.set_u32(at, code);
        self.host.call(crate::ngp::Call::Retire.address(), obj, &[at]);
    }

    fn damage_test(&mut self, obj: u32) -> u32 {
        crate::enter(self.host, &mut self.mem, 0, &[]);
        car::damage::drivable(&self.mem, obj) as u32
    }

    fn drive_test(&mut self, obj: u32) -> u32 {
        self.host.call(TEST_4B0, obj, &[]).eax
    }

    fn engine_test(&mut self, obj: u32) -> u32 {
        self.host.call(TEST_690, obj, &[]).eax
    }

    fn motion_probe(&mut self, car: u32) -> (u32, u32) {
        let at = self.scratch + SEND;
        let ret = super::members::motion_probe_at(self.host, &mut self.mem, 0, car, at);
        (ret, self.mem.u32(at))
    }

    fn emit_stand_still(&mut self, obj: u32, pair: [u32; 2]) {
        let at = self.scratch + SEND;
        self.mem.set_u32(at, pair[0]);
        self.mem.set_u32(at + 4, pair[1]);
        self.host.call(crate::ngp::Call::StandStill.address(), obj, &[at]);
    }
}

const TIMER_GAP: u32 = 0x4A0290;
pub(super) const SLOT_S8C: u32 = 0x8C;
const TEST_4B0: u32 = 0x504840;
const TEST_690: u32 = 0x50ECF0;

/// `CCar::Update9AF0` (thiscall `(arg)`), the car's per-step signal emitter, run on its entry `esp`.
fn check_retire_body(host: &dyn Host, mem: &mut Mem, esp: u32, car: u32, arg: u32) {
    let frame = Frame::new(host, esp);
    let mut calls = car_calls_at(&frame, mem, esp);
    on_car_in(&frame, mem, |m| retire::check_retire(&mut calls, m, car, arg));
}

/// `Update9AF0` on `car` as the host's call at `sp`.
fn check_retire_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, arg: u32) {
    let esp = enter(host, mem, sp, &[arg]);
    check_retire_body(host, mem, esp, car, arg);
}
