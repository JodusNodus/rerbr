//! The car's step: `StepEngine`, the emit, `Vf64x`, the aero step, `Vf6cx` and the update's callees.

use crate::car_body::controls::ControlsCalls;
use crate::car_body::drag::DragCalls;
use crate::car_body::forces::{self, ForcesCalls};
use crate::car_body::retire::{self, RetireCheckCalls};
use crate::car_body::step::{self, StepCalls, WallHit};
use crate::car_body::transform::FRAME;
use crate::car_body::{self as car, layout};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::stage::layout::on_stage;

use super::car_calls::{car_calls_at, Car, C, SEND, STEP_ENGINE_NAME, STEP_ENGINE_SAMPLE};
use super::{on_car_in, Frame};
use crate::car_body::store::CarStore;
use crate::engine_driveline::layout::car as driveline;
use crate::step::enter;
use crate::step::entities::Op;
use crate::step::events::Event;
use crate::step::{physics_core, Ctx, Host};
use crate::vcu::car as vcu;

/// `CCar::StepEngine` (0x4e9930): the steering and force-feedback step in its profiler scope.
pub(crate) fn step_controls_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, dt: f32) -> u32 {
    let esp = enter(host, sp);
    let host_frame = Frame::new(host, esp);
    let mut ctx = Ctx { mem: mem.clone(), host: &host_frame };
    physics_core::scope(&mut ctx, esp - 0x14, STEP_ENGINE_SAMPLE, STEP_ENGINE_NAME, esp - 0x2c, |ctx| {
        let mut calls = car_calls_at(ctx.host, &ctx.mem, esp);
        on_car_in(ctx.host, &mut ctx.mem, |m| car::controls::step_controls(&mut calls, m, car, dt));
    })
}

/// The calls `StepEngine` makes out of its body: the scratch sim, the drive and the entity step, and `Snap9360` (bound)
/// through the host; `UpdateFfbTorque` is the bound kernel.
impl<S: CarStore> ControlsCalls<S> for Car<'_> {
    fn scratch_step(&mut self, mem: &mut S, car: u32, dt: f32) {
        let engine_model = self.host.models().is_some_and(|m| m.engine_is_set());
        vcu::step(&self.host.typed(), mem.mem_mut(), layout::scratch_at(car), dt, engine_model, || {
            self.host.ran_direct();
        });
    }

    fn drive_step(&mut self, mem: &mut S, car: u32, dt: f32) {
        let payload_at = self.scratch + SEND;
        let mut env = DriveEnv(self.host);
        driveline::step_drive(&self.host.typed(), mem.mem_mut(), &mut env, layout::drive_at(car), dt, payload_at);
    }

    fn entity_step(&mut self, _mem: &mut S, car: u32, dt: f32) {
        let walk = crate::step::entities::EntityWalk::Gated(crate::entities::tree::ChildCall::CarHook(dt.to_bits()));
        crate::step::entities::walk_at(self.host, &self.mem, 0, car, walk);
    }

    fn update_ffb_torque(&mut self, mem: &mut S, car: u32) {
        layout::update_ffb_torque(mem, car);
    }

    fn snapshot(&mut self, _mem: &mut S, car: u32) {
        snapshot_at(self.host, &mut self.mem, 0, car);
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
    let esp = enter(host, sp);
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
        super::compose_body_into_world_at(self.host, &mut self.mem, self.frame - 12, car, at, out);
        Vec4::load(&self.mem, out)
    }

    fn emit_replay_state(&mut self, _mem: &mut S, _emitter: u32, _payload: layout::SnapshotPayload) {
        // The animated-replay state has no host consumer: an empty emit leaves nothing a later read sees.
        self.host.ran_direct();
    }
}

/// The calls `Vf64x` makes out of its own body (`forces.rs`): the car's externals, and the walk of +0x380 by its address
/// (the solid's linear acceleration: `MB560` copies it on the solids' store).
impl<S: CarStore> ForcesCalls<S> for Car<'_> {
    fn passenger_idle(&mut self, _obj: u32) {
        // `E45_P24F0` (0x5224f0) does nothing.
        self.host.ran_direct();
    }

    fn update_walked_vector(&mut self, _mem: &mut S, car: u32) {
        let esp = enter(self.host, 0);
        crate::step::rigid_body::e43vf64_at(self.host, &mut self.mem, esp, car);
    }

    fn walk_car_vector(&mut self, car: u32) -> Vec4 {
        let (out, frame) = (self.scratch + C, self.mem.u32(FRAME));
        crate::step::entities::op(self.host, 0, frame, Op::Mb560 { a: car + 0x380, b: car, c: out });
        Vec4::load(&self.mem, out)
    }

    fn push_graph(&mut self, obj: u32, first: f32, second: f32) {
        // `CGraph2D::Push` (0x495090) on the debug graph.
        self.host.ran_direct();
        crate::graph::layout::push_2d(&mut self.mem, obj, first.to_bits(), second.to_bits())
            .expect("the graph's period is 0 (the original faults)");
    }

    fn mounted_step_ready(&mut self, body: u32) -> u32 {
        // `E45_M1920` (0x521920).
        self.host.ran_direct();
        u32::from(crate::physics_core::layout::mounted::flag_is_one(&self.mem, body))
    }

    fn mounted_action(&mut self, obj: u32) {
        physics_core::mounted_vf64_at(self.host, &mut self.mem, 0, obj);
    }
}

/// `CCar::Vf64x` (0x4e9020): the car's per-step forces composite (`forces.rs`).
pub(crate) fn apply_forces_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) {
    assert_ne!(mem.u32(FRAME), 0, "the frame global is unset (the original halts)");
    let esp = enter(host, sp);
    let host_frame = Frame::new(host, esp);
    let mut calls = car_calls_at(&host_frame, mem, esp);
    let factor = super::drag_factor(mem);
    on_car_in(&host_frame, mem, |m| forces::apply_forces(&mut calls, m, car, factor));
}

/// The offsets of `Vf6cx`'s buffers in the scratch: the 28-byte brake-wall buffer (`BUF`), which the checkpoint
/// emit reused for its payload.
const BUF: u32 = 0x80;

/// The globals and callees `Vf6cx` takes from the original (its asm's pushes are the host call's words, in order).
const RAYCAST_MANAGER: u32 = 0x7C63C8;
const SLOT_S90: u32 = 0x90;
const TIMEKEEPER: u32 = 0x40;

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
}

/// The step holds the car's drive for `Vf6cx`'s callees.
const HELD: &str = "the car step holds the car's drive";

/// The calls `Vf6cx` makes out of its own body (`step.rs`). Each is the original's call with its pushes in order; the
/// buffers of the brake wall go through the scratch, since the original's callees write them in memory.
impl<S: CarStore + crate::physics_core::store::CoreStore> StepCalls<S> for Car<'_> {
    fn passenger_step(&mut self, mem: &mut S, passenger: u32, dt: f32) {
        physics_core::passenger_step(self.host, mem, &self.mem, passenger, dt, self.scratch + SEND);
    }

    fn scratch_idle(&mut self, _mem: &mut S, _scratch: u32, _dt: f32) {
        // `CScratchSim::NopA` (0x536f70) does nothing.
        self.host.ran_direct();
    }

    fn drive_idle(&mut self, _mem: &mut S, _drive: u32, _dt: f32) {
        // `CDrive::Nop3B0` (0x5043b0) does nothing.
        self.host.ran_direct();
    }

    fn solid_step(&mut self, _mem: &mut S, car: u32, dt: f32) {
        crate::step::rigid_body::e43vf6c_at(self.host, &mut self.mem, 0, car, dt);
    }

    fn raycast(&mut self, _mem: &mut S, car: u32, out: &mut WallHit) -> u32 {
        let at = self.scratch + BUF;
        self.put_bytes(at, &out.to_bytes());
        let manager = self.mem.u32(RAYCAST_MANAGER);
        let hit = crate::step::collision::raycast_entry_at(self.host, &mut self.mem, 0, manager, car + 0x140, at);
        let mut bytes = [0u8; 28];
        self.get_bytes(at, &mut bytes);
        *out = WallHit::from_bytes(&bytes);
        hit
    }

    /// The pushes are `dt`, the word at +0x10, the word at +0x14 and the buffer, so the callee reads `f` and `p` as the
    /// port takes them from the buffer. The callee may rewrite the buffer, so the bytes are read back into the hit.
    fn impulse(&mut self, _mem: &mut S, car: u32, out: &mut WallHit, f: f32, _p: u32, dt: f32) {
        let at = self.scratch + BUF;
        self.put_bytes(at, &out.to_bytes());
        crate::step::rigid_body::clamp_velocity_along_at(self.host, &mut self.mem, car, at, f, dt);
        let mut bytes = [0u8; 28];
        self.get_bytes(at, &mut bytes);
        *out = WallHit::from_bytes(&bytes);
    }

    fn emit_brake_wall(&mut self, _mem: &mut S, out: &WallHit) {
        // The car's brake-wall penetration as a typed event. Only an emitting wall feeds the host.
        self.host.ran_direct();
        if let Some(event) = Event::brake_wall(out.flags) {
            self.host.event(event);
        }
    }

    fn walk_vector(&mut self, a: Vec3, car: u32) -> Vec3 {
        DragCalls::<S>::walk_vector(self, a, car)
    }

    fn hinged_active(&mut self, _mem: &mut S, wheel: u32) -> u32 {
        crate::step::entities::dispatch::takes_part(self.host, &mut self.mem, wheel)
    }

    fn hinged_inactive_step(&mut self, _mem: &mut S, wheel: u32) {
        self.slot(wheel, SLOT_S90, &[]);
    }

    fn hinged_detach(&mut self, _mem: &mut S, wheel: u32) -> u32 {
        crate::step::entities::sim_fd00_at(self.host, &mut self.mem, 0, wheel)
    }

    fn mounted_step_ready(&mut self, _mem: &mut S, body: u32) -> u32 {
        // `E45_M1920` (0x521920).
        self.host.ran_direct();
        u32::from(crate::physics_core::layout::mounted::flag_is_one(&self.mem, body))
    }

    fn mounted_step(&mut self, _mem: &mut S, body: u32, dt: f32) {
        physics_core::mounted_vf6c_at(self.host, &mut self.mem, 0, body, dt);
    }

    fn mounted_detach_ready(&mut self, _mem: &mut S, body: u32) -> u32 {
        // `E45_M1940` (0x521940).
        self.host.ran_direct();
        u32::from(crate::physics_core::layout::mounted::flag_is_two(&self.mem, body))
    }

    fn mounted_detach_step(&mut self, _mem: &mut S, body: u32) -> u32 {
        crate::step::entities::step_big_at(self.host, &mut self.mem, 0, body)
    }

    fn mounted_exclude(&mut self, _mem: &mut S, body: u32, car: u32) {
        // `CEntity::E43_ExclA060` (0x51a060), on the held set: the same shift-and-zero as the original.
        self.host.ran_direct();
        let typed = self.host.typed();
        let entities = &typed.entities;
        let body_id = entities.id(body).unwrap_or_else(|| {
            panic!(
                "remove exclusion: body {body:#x} (kind {:?}) is not in the table (caller mounted body {body:#x} car {car:#x})",
                crate::entities::layout::kind_of(&self.mem, body),
            )
        });
        let car_id = entities.id(car).unwrap_or_else(|| {
            panic!(
                "remove exclusion: car {car:#x} (kind {:?}) is not in the table (caller mounted body {body:#x} car {car:#x})",
                crate::entities::layout::kind_of(&self.mem, car),
            )
        });
        entities.remove_exclusion(body_id, car_id);
    }

    /// `CDriveLine::Thunk4F0` (0x50a4f0) with the car's word at +0x17c: the stage's drive line at that position
    /// (`E12_SampleX`, which asserts outside the table).
    fn drive_line_value(&mut self, mem: &mut S, car: u32, _timer: f64) -> f32 {
        self.host.ran_direct();
        let x = f32::from_bits(mem.drive_line_word(car));
        on_stage(&self.host.typed(), &self.mem, |line| crate::engine_driveline::layout::distance_at(line, x))
            .expect("E12_SampleX outside the table (the original asserts)")
    }

    /// `CTimeKeeper::Record` (0x4a0540) on the keeper with `f8` and the timer: the card's update and the checkpoint
    /// emit, its payload in the brake-wall buffer (free by now).
    fn timekeeper_record(&mut self, mem: &mut S, f8: f32, timer: f64) {
        let keeper = mem.u32(mem.u32(layout::WORLD) + TIMEKEEPER);
        self.host.ran_direct();
        crate::step::timekeeper::record_in(self.host, &mut self.mem, keeper, f8, timer, self.scratch + BUF);
    }

    /// `CTimeKeeper::Update` (0x4a0320) on the keeper: the sampled distance and the still count.
    fn timekeeper_update(&mut self, mem: &mut S) -> u32 {
        let keeper = mem.u32(mem.u32(layout::WORLD) + TIMEKEEPER);
        self.host.ran_direct();
        crate::step::timekeeper::update_in(self.host, &mut self.mem, keeper)
    }

    /// `CDrive::Get4540` on the held drive (a leaf on the drive's state, [`Host::ran_direct`]; [`HELD`]).
    fn drive_speed(&mut self, mem: &mut S, drive: u32) -> f32 {
        use crate::engine_driveline::{drive, store::DriveStore};
        let typed = self.host.typed();
        assert!(driveline::is_held(&typed, drive), "{HELD}");
        self.host.ran_direct();
        driveline::on_drive(&typed, mem.mem_mut(), drive, |d| drive::drive_speed_key(&d.state()))
    }

    fn check_retire(&mut self, _mem: &mut S, car: u32, v: u32) {
        check_retire_at(self.host, &mut self.mem, 0, car, v);
    }

    fn emit_position(&mut self, _mem: &mut S, _payload: [u32; 5]) {
        // `CSigCarPosition` has no host consumer: an empty emit leaves nothing a later read sees: counted only.
        self.host.ran_direct();
    }

    fn drive_engine_speed(&mut self, mem: &mut S, drive: u32) -> u32 {
        use crate::engine_driveline::store::DriveStore;
        driveline::on_drive(&self.host.typed(), mem.mem_mut(), drive, |d| d.state().engine_speed.to_bits())
    }

    fn emit_car_state(&mut self, _mem: &mut S, _payload: [u32; 3]) {
        // `CSigMrRCarState` has no host consumer: an empty emit leaves nothing a later read sees: counted only.
        self.host.ran_direct();
    }
}

/// `CCar::Vf6cx` (0x4ea300): the car's per-step composite (`step.rs`).
pub(crate) fn step_car_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, dt: f32) {
    assert_ne!(mem.u32(FRAME), 0, "the frame global is unset (the original halts)");
    let esp = enter(host, sp);
    let host_frame = Frame::new(host, esp);
    let mut calls = car_calls_at(&host_frame, mem, esp);
    on_car_in(&host_frame, mem, |m| step::step_car(&mut calls, m, car, dt));
}

/// `CCar::Vf98x` (0x4e6dd0, slot 38): the countdown worker (`layout::run_countdown`).
pub(crate) fn run_countdown_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) {
    let esp = enter(host, sp);
    let host_frame = Frame::new(host, esp);
    let mut calls = CountdownHost { mem: mem.clone(), host: &host_frame, frame: ((esp - 4) & !0xf) - 0x7c };
    let image = mem.clone();
    let residue = Some(crate::step::RESIDUE);
    on_stage(&host.typed(), &image, |line| {
        on_car_in(&host_frame, mem, |m| layout::run_countdown(m, line, &mut calls, car, residue))
    });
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
    let esp = enter(host, sp);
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
        let obj = crate::stage::layout::CollisionQuery::CarProbe.system(mem.mem());
        let target = mem.u32(mem.u32(obj));
        let hit = if target == 0x4fe810 {
            crate::step::collision::system_vf00_at(
                self.host,
                &mut self.mem,
                self.frame - 20,
                obj,
                up_at,
                down_at,
                self.raw,
            ) != 0
        } else {
            self.host.call_at(self.frame - 20, target, obj, &[up_at, down_at, self.raw]).eax != 0
        };
        hit.then(|| Vec4::load(&self.mem, self.raw))
    }
}

/// `CCar::S184` (0x4e5270, slot 97): the respawn pose (`layout::respawn_pose`).
fn respawn_pose_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, sel: u32, sample: u32) {
    let esp = enter(host, sp);
    let host_frame = Frame::new(host, esp);
    let mut calls = PoseHost { mem: mem.clone(), host: &host_frame, frame: ((esp - 4) & !0xf) - 0xc0 };
    on_car_in(&host_frame, mem, |m| {
        let sel = Vec4::load(m, sel);
        let sample = Vec3::load(m, sample);
        let b_w = calls.mem.f32(calls.frame + 0x3c);
        layout::respawn_pose(m, &mut calls, car, sel, sample, b_w)
    });
}

/// `CCar::Vf180` (0x4e9660, slot 96): the respawn worker (`layout::respawn_car`).
fn respawn_car_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, a: u32, b: u32) {
    let esp = enter(host, sp);
    let host_frame = Frame::new(host, esp);
    let mut calls = WorkerHost { mem: mem.clone(), host: &host_frame, frame: ((esp - 4) & !0xf) - 0x50 };
    on_car_in(&host_frame, mem, |m| {
        let a = Vec4::load(m, a);
        let b = Vec4::load(m, b);
        layout::respawn_car(m, &mut calls, car, a, b)
    });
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
        if target == 0x4e9660 {
            respawn_car_at(self.host, &mut self.mem, self.frame - 12, car, out_at, quat_at);
            return;
        }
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
        crate::step::wheel::call_wheel(self.host, obj, self.frame - 4, target, obj, &[]);
    }

    fn compose_body_into_world(&mut self, _mem: &mut S, car: u32) -> Vec4 {
        let (at, out) = (self.frame + 0x20, self.frame + 0x10);
        Vec4::default().store(&mut self.mem, at);
        super::compose_body_into_world_at(self.host, &mut self.mem, self.frame - 12, car, at, out);
        Vec4::load(&self.mem, out)
    }

    fn clear_accumulators(&mut self, _mem: &mut S, car: u32) {
        self.host.ran_direct();
        crate::step::entities::clear_acc(self.host, &mut self.mem, car);
    }

    fn wake(&mut self, mem: &mut S, car: u32) {
        let target = mem.u32(mem.u32(car) + 0x90);
        crate::step::wheel::call_wheel(self.host, car, self.frame - 4, target, car, &[]);
    }

    fn emit_respawn(&mut self, _mem: &mut S, _emitter: u32, _payload: Vec4) {
        // `CSigRespawn` has no host consumer: an empty emit leaves nothing a later read sees: counted only.
        self.host.ran_direct();
    }

    fn clear_contact_rows(&mut self, mem: &mut S, rows: u32) {
        crate::step::collision::clear_row_body(self.host, mem.mem_mut(), rows);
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
        self.mem.set_u32(raw + 0xc, crate::step::RESIDUE);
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
        if target == 0x4e5270 {
            respawn_pose_at(self.host, &mut self.mem, self.frame - 16, car, ans, at);
            return;
        }
        self.host.call_at(self.frame - 16, target, car, &[ans, at]);
    }

    fn set_commanded_gear(&mut self, _mem: &mut S, drive: u32, value: u32) {
        // `CDrive::M6840` (0x506840) on the held drive.
        let typed = self.host.typed();
        assert!(driveline::is_held(&typed, drive), "the countdown holds the car's drive");
        self.host.ran_direct();
        driveline::on_drive(&typed, &mut self.mem, drive, |d| crate::vcu::layout::set_commanded_gear(d, drive, value));
    }

    fn start_window(&mut self, mem: &mut S, car: u32) {
        let target = mem.u32(mem.u32(car) + 0x48);
        crate::step::wheel::call_wheel(self.host, car, self.frame - 8, target, car, &[]);
    }
}

/// The calls `Update9AF0` makes out of its own body (`update_9af0.rs`): the externals on the car and its objects, each
/// as the asm pushes it. The timer takes the entry's address, the emits take their payloads by address (in scratch).
impl RetireCheckCalls for Car<'_> {
    fn timer_gap(&mut self, obj: u32, at: u32) -> f64 {
        // `CTimeKeeper::Diff` (0x4a0290) on the keeper.
        self.host.ran_direct();
        let diff = super::on_car_in(self.host, &mut self.mem, |car| car.time_keeper_diff(obj, at));
        diff.end - diff.origin
    }

    fn flow_holds(&mut self, obj: u32) -> u32 {
        crate::step::enter(self.host, 0);
        self.mem.flow_holds(obj)
    }

    fn blocked(&mut self, car: u32) -> u32 {
        crate::step::entities::dispatch::end_step(self.host, &mut self.mem, car)
    }

    fn assist(&mut self, car: u32, words: [u32; 3]) {
        super::assist::assist_at(self.host, &mut self.mem, 0, car, words);
    }

    fn emit_retire(&mut self, _obj: u32, code: u32) {
        self.host.ran_direct();
        self.host.event(Event::Retire { code });
    }

    fn damage_test(&mut self, obj: u32) -> u32 {
        crate::step::enter(self.host, 0);
        car::damage::drivable(&self.mem, obj) as u32
    }

    fn drive_test(&mut self, obj: u32) -> u32 {
        // `CDrive::Test4840` (0x504840) on the held drive.
        self.host.ran_direct();
        let typed = self.host.typed();
        let mut mem = self.mem.clone();
        let engine_on = |engine| {
            driveline::on_engine(&typed, &mut mem, engine, |e| {
                crate::engine_driveline::layout::engine_running(e, engine) != 0
            })
        };
        crate::engine_driveline::layout::drive_gate(&self.mem, obj, engine_on)
    }

    fn engine_test(&mut self, obj: u32) -> u32 {
        // `CEngine::SimECF0` (0x50ecf0): whether the held engine runs.
        self.host.ran_direct();
        driveline::engine_running(&self.host.typed(), &mut self.mem, obj) as u32
    }

    fn motion_probe(&mut self, car: u32) -> (u32, u32) {
        let at = self.scratch + SEND;
        let ret = super::members::motion_probe_at(self.host, &mut self.mem, 0, car, at);
        (ret, self.mem.u32(at))
    }

    fn emit_stand_still(&mut self, _obj: u32, pair: [u32; 2]) {
        self.host.ran_direct();
        self.host.event(Event::StandStill { count: pair[0], kind: pair[1] });
    }
}

/// `CCar::Update9AF0` (thiscall `(arg)`), the car's per-step signal emitter, run on its entry `esp`.
fn check_retire_body(host: &dyn Host, mem: &mut Mem, esp: u32, car: u32, arg: u32) {
    let frame = Frame::new(host, esp);
    let mut calls = car_calls_at(&frame, mem, esp);
    on_car_in(&frame, mem, |m| retire::check_retire(&mut calls, m, car, arg));
}

/// `Update9AF0` on `car` as the host's call at `sp`.
fn check_retire_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, arg: u32) {
    let esp = enter(host, sp);
    check_retire_body(host, mem, esp, car, arg);
}

/// Host hooks `crate::engine_driveline::layout::car::step_drive` delegates back to `rbr-step`.
struct DriveEnv<'a>(&'a dyn Host);

impl driveline::DriveStepEnv for DriveEnv<'_> {
    fn ran_direct(&mut self) {
        self.0.ran_direct();
    }

    fn engine_model_set(&self) -> bool {
        self.0.models().is_some_and(|m| m.engine_is_set())
    }

    fn loss(&self, kind: u32, file: u32) -> u32 {
        self.0.models().map(|m| m.loss(kind, file)).unwrap_or(file)
    }

    fn apply_downforce(&mut self, mem: &mut Mem, drive: u32) {
        super::apply_downforce(self.0, mem, drive);
    }

    fn apply_atmosphere(&mut self, mem: &mut Mem, car: u32) {
        super::apply_atmosphere(self.0, mem, car);
    }

    fn transform_point(&mut self, mem: &mut Mem, a: u32, b: u32, out: u32) -> [f32; 4] {
        crate::step::entities::op(self.0, 0, mem.u32(crate::step::rigid_body::WALKER), Op::Mb560 { a, b, c: out });
        mem.f32s(out)
    }

    fn alloc_ring_block(&mut self) -> u32 {
        let new = crate::ngp::layout::address::at(crate::ngp::layout::address::OPERATOR_NEW).unwrap();
        self.0.call(new, 0, &[16]).eax
    }

    fn engine_fire(&mut self) {
        self.0.event(Event::EngineFire);
    }

    fn floor_log(&mut self, value: f32) {
        const FLOOR_S32_FORMAT: u32 = 0x72dcb0; // "FloorS32: Invalid argument %f\n"
        let bits = (value as f64).to_bits();
        self.0.with_image(&mut |mem| {
            crate::step::game_log::log_at(self.0, mem, 0, 6, 5, FLOOR_S32_FORMAT, &[bits as u32, (bits >> 32) as u32]);
            None
        });
    }

    fn model_torque(&mut self, mem: &Mem, car: u32, i: driveline::ModelEngineIn) -> Option<f32> {
        let input = rbr_engine::Inputs {
            dt: i.dt,
            speed: i.speed,
            wheels: crate::step::wheel::wheel_speeds(self.0, mem, car),
            body_speed: i.body_speed,
            throttle: i.throttle,
            shift_cut: i.shift_cut,
            damage: i.damage,
            pressure: i.pressure,
            temperature: i.temperature,
            friction: i.friction,
            stalled: i.stalled,
            engine_temperature: i.engine_temperature,
        };
        self.0.models().and_then(|m| m.torque(&input))
    }
}
