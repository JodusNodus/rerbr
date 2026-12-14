//! The car's engine and driveline on the step's held typed state: `CDrive`, `CEngine`, and NGP's wrappers
//! (`drive_wrapper`, `curve_term`, `starter_step`, `engine_wrapper`, `step_drive`).

use std::cell::Cell;

use crate::car_body::layout::{scratch_at, slot as car_slot};
use crate::engine_driveline::brake::{brake_step, Brake, BrakeIn};
use crate::engine_driveline::drive_step::DriveStepHost;
use crate::engine_driveline::drive_worker::{self, FreeWheelHost, GearHost, MatInverseHost, MatVecHost};
use crate::engine_driveline::engine_output::{self as ngp_engine, EngineDamage, TorqueIn};
use crate::engine_driveline::layout::{
    self, curve_input_at, wheel_at, with_worker, BrakeBlock, CurveInput, CurveRow, CurveState, CurveTables,
    DriveObjects, DriveView, EngineObjects, EngineOwn, EngineState, EngineTuning, EngineView,
};
use crate::engine_driveline::{axle, diff, drive, drive_curve, engine, mat4, starter};
use crate::mem::Mem;
use crate::ngp::layout::address as ngp;
use crate::store::typed::Typed;
use crate::store::{Raw, Value};
use crate::vcu::car as vcu_car;

thread_local! {
    /// Per-wheel brake pedal scale (FL FR RL RR) set by the autopilot (`--brake-abs`); `None` leaves the pedal untouched.
    static BRAKE_SCALE: Cell<Option<[f32; 4]>> = const { Cell::new(None) };
}

/// The scale (0-1) of each wheel's pedal pressure (FL FR RL RR) the steps on this thread take from now on (`None`:
/// the pedal as it is).
pub fn set_brake_scale(scale: Option<[f32; 4]>) {
    BRAKE_SCALE.set(scale);
}

fn scaled_pedal(wheel: u32, pedal: f32) -> f32 {
    match BRAKE_SCALE.get() {
        Some(scale) => pedal * scale[wheel as usize],
        None => pedal,
    }
}

/// Runs `run` on the held engine at `engine`. Panics if `engine` is not the car's.
pub fn on_engine<T>(typed: &Typed, mem: &mut Mem, engine: u32, run: impl FnOnce(&mut EngineView) -> T) -> T {
    assert!(typed.car.engine.is(engine), "the engine at {engine:#x} is not the car's");
    run(&mut typed.car.engine.view(mem).with_defs(Some(&typed.defs)))
}

/// Runs `run` on the held drive at `drive`. Panics if `drive` is not the car's.
pub fn on_drive<T>(typed: &Typed, mem: &mut Mem, drive: u32, run: impl FnOnce(&mut DriveView) -> T) -> T {
    assert!(typed.car.drive.is(drive), "the drive at {drive:#x} is not the car's");
    run(&mut typed.car.drive.view(mem).with_defs(Some(&typed.defs)))
}

/// Whether `drive` is the drive a step holds.
pub fn is_held(typed: &Typed, drive: u32) -> bool {
    typed.car.drive.is(drive)
}

/// The drive's objects: the held drive's captured pointers where it is the car's, else the image's.
pub fn drive_objects(typed: &Typed, mem: &Mem, drive: u32) -> DriveObjects {
    if typed.car.drive.is(drive) {
        typed.car.drive.image.objects()
    } else {
        DriveObjects::at(mem, drive)
    }
}

/// The engine's objects: the held engine's captured pointers where it is the car's, else the image's.
fn engine_objects(typed: &Typed, mem: &Mem, engine: u32) -> EngineObjects {
    if typed.car.engine.is(engine) {
        typed.car.engine.image.objects()
    } else {
        EngineObjects::at(mem, engine)
    }
}

/// The VCU's definition of the car at `car` (`car+0x850`'s first word): the held unit's captured pointer, else the image's.
fn vcu_def(typed: &Typed, mem: &Mem, car: u32) -> u32 {
    if typed.car.vcu.is(scratch_at(car)) {
        typed.car.vcu.image.def
    } else {
        mem.u32(scratch_at(car))
    }
}

/// The car the drive at `drive`'s state names (`+0x580`): the held drive's typed word where it is the car's, else
/// the image's.
pub fn drive_car(typed: &Typed, mem: &Mem, drive: u32) -> u32 {
    if typed.car.drive.is(drive) {
        typed.car.drive.car()
    } else {
        mem.u32(DriveObjects::at(mem, drive).state + 0x580)
    }
}

/// `CDrive::Set4820`'s body (0x504820) on the drive's store: the clutch slip into its lanes.
pub fn clutch_slip(d: &mut DriveView, slip: f32) {
    let mut lanes = d.lanes();
    drive::set_clutch_slip(&mut lanes, slip);
    d.store_lanes(&lanes);
}

/// `CEngine::SetScratch08`'s body (0x50eb90) on the engine's store: the pedal's word.
pub fn engine_pedal(e: &mut EngineView, engine: u32, pedal: u32) {
    let mut this = EngineOwn::load(e, engine);
    engine::set_pedal(&mut this.pedal, pedal);
    this.store(e, engine);
}

/// `CDrive::Set4510` (0x504510): `jmp [[this+0x10]+4]` with `this+0x10`, the scratch member (`CScratch::Vf04`,
/// `clear_lanes`).
pub fn reset_drive_part(typed: &Typed, mem: &mut Mem, drive: u32) {
    const SCRATCH_VF04: u32 = 0x502c00;
    let scratch = drive + layout::DRIVE_SCRATCH;
    assert_eq!(mem.u32(mem.u32(scratch) + 4), SCRATCH_VF04, "the scratch member's slot 1 is not Vf04");
    on_drive(typed, mem, drive, layout::clear_drive_lanes);
}

/// `E39_Worker4060` on the curve state `state`, the block `c` and the def `n` (read on `mem`).
pub fn row_value_of(mem: &Mem, state: &mut CurveState, dt: f32, c: u32, n: u32, s: f32) -> f64 {
    let row = CurveRow::load(mem, layout::curve_row_at(n, BrakeBlock::row_index(mem, c)));
    let tables = CurveTables::load(mem, n);
    let block_gain = BrakeBlock::gain(mem, c);
    drive_curve::row_value(dt, &row, state, &tables, block_gain, s)
}

/// `CEngine::SimECF0` on `engine`: whether it runs.
pub fn engine_running(typed: &Typed, mem: &mut Mem, engine: u32) -> bool {
    let stall_speed = ngp::engine_tuning(mem).stall_speed;
    on_engine(typed, mem, engine, |e| {
        let objects = EngineObjects::at(e, engine);
        let state = EngineState::load(e, objects.state);
        let options = layout::EngineOptions::load(e, objects.options);
        engine::stall_guard(state.speed, &options, stall_speed)
    })
}

/// `0x100456c0`'s work, timed by simulation time (the hold kept at NGP's stamp) or by the wall clock set for the step.
pub fn starter_step(typed: &Typed, mem: &mut Mem, drive: u32, dt: f32) -> f32 {
    const STARTER_HELD: u32 = 0x1017_6718;
    let held_at = ngp::at(STARTER_HELD).expect("hooked only with NGP");
    let kept = u64::from(mem.u32(held_at)) | u64::from(mem.u32(held_at + 4)) << 32;
    let band = ngp::data_f32(mem, 0x1017_1a98);
    let (v, kept) = on_drive(typed, mem, drive, |d| {
        with_worker(d, |w| {
            let gated = w.own.lane_gate != 0;
            let (held, kept) = match ngp::wall_clock() {
                Some(now) if gated => (now.wrapping_sub(kept), kept),
                Some(now) => (0, now),
                None => {
                    let held = starter::sim_held(gated, dt, kept);
                    (held, held)
                }
            };
            (starter::starter(w, dt, band, held), kept)
        })
    });
    mem.set_u32(held_at, kept as u32);
    mem.set_u32(held_at + 4, (kept >> 32) as u32);
    v
}

/// `0x10046880`'s work; `Err` (before any writes) without NGP's settings or for a state that isn't a wheel's.
pub fn curve_term(typed: &Typed, mem: &mut Mem, drive: u32, args: [u32; 5]) -> Result<f32, &'static str> {
    let [a1, c, n, x, dt] = args;
    let state = drive_objects(typed, mem, drive).state;
    let car = drive_car(typed, mem, drive);
    let u = a1.wrapping_sub(state).wrapping_sub(0x48) / 200;
    if u > 3 || wheel_at(state, u) != a1 {
        return Err("the curve state is not a wheel's");
    }
    let settings = mem.u32(mem.u32(ngp::at(ngp::SETTINGS).expect("hooked only with NGP")));
    if settings == 0 {
        return Err("NGP's settings object is not made yet");
    }
    let front = u < 2;
    let handbrake = vcu_car::unit_of(typed, car).scratch.pedals.handbrake;
    let rear_split = diff::diff_types(mem.u32(n + 0x640))[0] == 3
        && !front
        && mem.f32(vcu_def(typed, mem, car) + 0x198) >= handbrake;
    let block = BrakeBlock::load(mem, c);
    let brake = Brake {
        ratio: block.ratio,
        piston_area: block.piston_area,
        effective_radius: block.effective_radius,
        plate_area: block.plate_area,
        internal_convection: block.internal_convection,
        heat_absorption: block.heat_absorption,
        specific_heat: block.specific_heat,
        mass: block.mass,
        convection_factor: mem.f32(c + 0x4c),
        layer_mass_share: mem.f32(c + 0x5c),
        vent_area: mem.f32(c + 0xac),
    };
    let handbrake_factor = ngp::data_f32(mem, 0x1017_1a94);
    let released = front && mem.u32(drive_objects(typed, mem, drive).damage + 0x80) == 0;
    let speed_fade = mem.f32(settings + if front { 0xfe8 } else { 0x1168 });
    let car_speed = typed
        .car
        .own
        .read(car, car_slot::forward_speed)
        .unwrap_or_else(|| f32::load(mem, car + car_slot::forward_speed.at));
    let air_temperature = ngp::data_f32(mem, 0x1017_1adc);
    let own_input = x == curve_input_at(drive);
    let image_input = (!own_input).then(|| CurveInput::load(mem, x));
    let dt_f = f32::from_bits(dt);
    let o = on_drive(typed, mem, drive, |d| {
        let wheel = d.curve_state(u);
        let input = image_input.unwrap_or_else(|| d.curve_input());
        let i = BrakeIn {
            brake,
            wheel_speed: wheel.slope,
            layer_temperature: wheel.pos.value as u32,
            core_temperature: wheel.lane.value as u32,
            pedal_pressure: scaled_pedal(u, input.brake_torque),
            handbrake_pressure: input.handbrake_torque,
            handbrake_gain: wheel.term_gain,
            handbrake_factor,
            released,
            speed_fade,
            car_speed,
            air_temperature,
            dt: dt_f,
            split_handbrake: rear_split,
        };
        let o = brake_step(&i, |force| {
            let mut wheel = d.curve_state(u);
            let v = row_value_of(d.mem(), &mut wheel, force, c, n, dt_f);
            d.store_curve_state(u, &wheel);
            v as f32
        });
        let mut wheel = d.curve_state(u);
        wheel.pos.value = o.layer_temperature as i32;
        wheel.lane.value = o.core_temperature as i32;
        d.store_curve_state(u, &wheel);
        o
    });
    let row = ngp::at(0x1017_662c).unwrap() + 0x3c * u;
    for (k, v) in o.telemetry.into_iter().enumerate() {
        mem.set_f32(row + 4 * k as u32, v);
    }
    if let Some(t) = o.transfer {
        if u >= 2 {
            on_drive(typed, mem, drive, |d| d.store_latch_bound(u - 2, d.latch_bound(u - 2) + t));
        } else {
            let slot = state + 200 * u - 0x98;
            mem.set_f32(slot, mem.f32(slot) + t);
        }
    }
    Ok(o.torque)
}

/// Host hooks that `step_drive` delegates back to the runner: accounting, experimental models, aero, walker, events,
/// and the two rare host calls (`operator new` for NGP's speed ring, `E01Log` for `FloorS32`).
pub trait DriveStepEnv {
    fn ran_direct(&mut self);
    fn engine_model_set(&self) -> bool;
    fn loss(&self, kind: u32, file: u32) -> u32;
    fn apply_downforce(&mut self, mem: &mut Mem, drive: u32);
    fn apply_atmosphere(&mut self, mem: &mut Mem, car: u32);
    fn transform_point(&mut self, mem: &mut Mem, a: u32, b: u32, out: u32) -> [f32; 4];
    fn alloc_ring_block(&mut self) -> u32;
    fn engine_fire(&mut self);
    fn floor_log(&mut self, value: f32);
    fn model_torque(&mut self, mem: &Mem, car: u32, input: ModelEngineIn) -> Option<f32>;
}

/// Inputs to an optional experimental engine model, assembled by [`engine_wrapper`].
#[derive(Clone, Copy, Debug)]
pub struct ModelEngineIn {
    pub dt: f32,
    pub speed: f32,
    pub body_speed: f32,
    pub throttle: f32,
    pub shift_cut: bool,
    pub damage: f32,
    pub pressure: f32,
    pub temperature: f32,
    pub friction: f32,
    pub stalled: bool,
    pub engine_temperature: f32,
}

/// `CDrive::Step1E0` on the held drive at `drive`: the drive's step, with the gear change's payload at `payload_at`.
pub fn step_drive<E: DriveStepEnv>(typed: &Typed, mem: &mut Mem, env: &mut E, drive: u32, dt: f32, payload_at: u32) {
    env.ran_direct();
    let mut calls = Step1Calls { typed, mem: mem.clone(), env, this: drive, payload_at };
    let scale = ngp::data_f32(mem, 0x1017_1aa4);
    on_drive(typed, mem, drive, |d| layout::step_drive(&mut calls, d, dt, scale));
}

struct Step1Calls<'a, E> {
    typed: &'a Typed,
    mem: Mem,
    env: &'a mut E,
    this: u32,
    payload_at: u32,
}

/// `E39_MatVec` on values: the four columns of `m` (16 bytes each as stored) times `v`, lane by lane in the
/// asm's order, as `layout::mat4_mul_vec4` computed it through the image.
fn mat_vec(m: [f32; 16], v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| m[i] * v[0] + m[4 + i] * v[1] + m[8 + i] * v[2] + m[12 + i] * v[3])
}

impl<E: DriveStepEnv> MatInverseHost for Step1Calls<'_, E> {
    fn mat4_inverse_transposed(&mut self, mat: [f32; 16]) -> [f32; 16] {
        mat4::inverse_transposed(mat)
    }
}

impl<E: DriveStepEnv> MatVecHost for Step1Calls<'_, E> {
    fn mat_vec(&mut self, m: [f32; 16], v: [f32; 4]) -> [f32; 4] {
        self.env.ran_direct();
        mat_vec(m, v)
    }
}

impl<E: DriveStepEnv> FreeWheelHost for Step1Calls<'_, E> {
    fn free_wheel_step(&mut self, w: &mut layout::DriveWorker, i: usize, dt: f32) {
        drive_worker::free_wheel_step(w, i, dt);
    }
}

impl<E: DriveStepEnv> GearHost for Step1Calls<'_, E> {
    fn clutch_holds_only_with_capacity(&self) -> bool {
        self.env.engine_model_set()
    }

    fn car_signal_word(&mut self, car: u32) -> u32 {
        self.env.ran_direct();
        self.mem.u32(car + 0x30)
    }

    fn emit_gear_change(&mut self, _payload: [u32; 4]) {
        self.env.ran_direct();
    }
}

impl<E: DriveStepEnv> DriveStepHost for Step1Calls<'_, E> {
    fn car_forwarder(&mut self, car: u32, dt: f32, speed: f32) -> f64 {
        let engine = crate::car_body::layout::engine_at(car);
        let esp = (self.payload_at - 0x1000) & !0xf;
        let torque =
            engine_wrapper(self.typed, &mut self.mem, self.env, engine, esp, dt, speed).expect("NGP engine wrapper");
        self.env.ran_direct();
        torque
    }

    fn ngp_speed_term(&mut self, dt: f32) -> f32 {
        starter_step(self.typed, &mut self.mem, self.this, dt)
    }

    fn ngp_curve_term(&mut self, args: [u32; 4], dt: f32) -> f32 {
        let [a, b, c, d] = args;
        curve_term(self.typed, &mut self.mem, self.this, [a, b, c, d, dt.to_bits()]).expect("NGP curve term")
    }

    fn ngp_wheel_worker(&mut self, dt: f32) {
        drive_wrapper(self.typed, &mut self.mem, self.env, self.this, dt);
    }
}

fn drive_wrapper<E: DriveStepEnv>(typed: &Typed, mem: &mut Mem, env: &mut E, drive: u32, dt: f32) {
    let objects = drive_objects(typed, mem, drive);
    let (def, obj) = (objects.def, objects.damage);
    let word = mem.u32(def + 0x640);
    let kind = diff::drive_type(word);
    let settings = mem.u32(mem.u32(ngp::at(ngp::SETTINGS).expect("hooked only with NGP")));
    assert_ne!(settings, 0, "NGP's settings object is not made yet");
    assert!(
        !(4..8).contains(&kind) || (0..4).all(|k| mem.u32(def + 0x158 + 0xf0 * k) <= 3),
        "a wheel's pack index is past the axles"
    );
    assert!(!matches!(kind, 4 | 5) || axle_fits(mem, def, kind - 3), "the axle's blocks or packs are out of range");
    env.ran_direct();
    env.apply_downforce(mem, drive);
    let loss = env.loss(kind, mem.u32(settings + 0xe88));
    let tuning = (4..8).contains(&kind).then(|| {
        let car = drive_car(typed, mem, drive);
        let locks = vcu_def(typed, mem, car);
        diff::DiffTuning {
            locks: [[0x1b8, 0x268], [0x738, 0x7e8], [0x9f8, 0xaa8]].map(|p| p.map(|o| mem.f32(locks + o))),
            handbrake: vcu_car::unit_of(typed, car).scratch.pedals.handbrake,
            handbrake_release: mem.f32(locks + 0x198),
            max_torque: [0, 1, 2].map(|g| mem.f32(def + 0x58 + 0x60 * g)),
            enabled: [4, 0xc, 0x14].map(|o| mem.u32(obj + o)),
            split: ngp::data_f32(mem, ngp::SPLIT),
            viscous_gain: ngp::data_f32(mem, 0x1017_1aa0),
        }
    });
    on_drive(typed, mem, drive, |d| {
        with_worker(d, |w| {
            w.state.drive_gain = diff::after_loss(w.state.drive_gain, loss);
            if let Some(tuning) = &tuning {
                let scales = diff::lock_torques(w, diff::diff_types(word), tuning);
                for (term, v) in w.state.terms.iter_mut().zip(scales) {
                    term.scale = v;
                }
            }
        })
    });
    if matches!(kind, 4 | 5) {
        let g = (kind - 3) as usize;
        on_drive(typed, mem, drive, |d| with_worker(d, |w| axle::axle_worker(w, dt, g)));
        return;
    }
    env.ran_direct();
    let split = ngp::drive_split(mem);
    let mut wheel_host = WheelCalls { env };
    on_drive(typed, mem, drive, |d| with_worker(d, |w| drive_worker::wheel_worker(w, &mut wheel_host, dt, split)));
}

fn axle_fits(m: &Mem, def: u32, g: u32) -> bool {
    [0x28, 0x38].into_iter().all(|o| {
        let k = m.u32(def + 0x60 * g + o);
        k < 4 && m.u32(def + 0x158 + 0xf0 * k) <= 2
    })
}

struct WheelCalls<'a, E> {
    env: &'a mut E,
}

impl<E: DriveStepEnv> MatInverseHost for WheelCalls<'_, E> {
    fn mat4_inverse_transposed(&mut self, mat: [f32; 16]) -> [f32; 16] {
        mat4::inverse_transposed(mat)
    }
}

impl<E: DriveStepEnv> MatVecHost for WheelCalls<'_, E> {
    fn mat_vec(&mut self, m: [f32; 16], v: [f32; 4]) -> [f32; 4] {
        self.env.ran_direct();
        mat_vec(m, v)
    }
}

impl<E: DriveStepEnv> FreeWheelHost for WheelCalls<'_, E> {
    fn free_wheel_step(&mut self, w: &mut layout::DriveWorker, i: usize, dt: f32) {
        drive_worker::free_wheel_step(w, i, dt);
    }
}

/// NGP's speed ring, idle table, lookup vtable entry and air words.
const SPEED_RING: u32 = 0x1017_67b0;
const IDLE_TABLE: u32 = 0x1017_67e8;
const TABLE_LOOKUP: u32 = 0x1004_a700;
const AIR_PRESSURE: u32 = 0x1017_1ad8;
const AIR_TEMPERATURE: u32 = 0x1017_1adc;
/// `E43PairWalk::MFc00` (0x519c00), the car's slot 12 identity getter.
const NODE_OF: u32 = 0x519c00;

struct EngineSimCalls<'a, E> {
    typed: &'a Typed,
    mem: Mem,
    env: &'a mut E,
    scratch: u32,
    tuning: EngineTuning,
}

impl<E: DriveStepEnv> engine::IntakeResetHost for EngineSimCalls<'_, E> {
    fn intake_state_reset(&mut self, this: u32, x: u32) {
        self.env.ran_direct();
        let tuning = self.tuning;
        on_engine(self.typed, &mut self.mem, this, |e| layout::intake_state_reset(e, this, x, &tuning));
    }
}

impl<E: DriveStepEnv> engine::CarWalkHost for EngineSimCalls<'_, E> {
    fn walk_object(&mut self, car: u32) -> u32 {
        let slot12 = self.mem.u32(self.mem.u32(car) + 4 * 12);
        assert_eq!(slot12, NODE_OF, "walk_object: slot 12 is not the identity getter");
        self.env.ran_direct();
        car
    }

    fn transform_point(&mut self, a: u32, b: u32) -> [f32; 4] {
        self.env.transform_point(&mut self.mem, a, b, self.scratch)
    }
}

impl<E: DriveStepEnv> engine::EngineStepHost for EngineSimCalls<'_, E> {
    fn emit(&mut self, _signal: u32) {
        self.env.ran_direct();
    }

    fn graph_push(&mut self, graph: u32, value: f32) {
        self.env.ran_direct();
        crate::graph::layout::push_1d(&mut self.mem, graph, value.to_bits())
            .expect("the graph's period is 0 (the original faults)");
    }

    fn floor_log(&mut self, value: f32) {
        self.env.floor_log(value);
    }
}

/// `0x1004b8e0` (NGP's engine wrapper) around `Sim8E20` on the held engine.
fn engine_wrapper<E: DriveStepEnv>(
    typed: &Typed,
    mem: &mut Mem,
    env: &mut E,
    engine: u32,
    esp: u32,
    dt: f32,
    speed: f32,
) -> Result<f64, &'static str> {
    let car = typed.car.own.at;
    let health_at = engine_objects(typed, mem, engine).options;
    let rev_limit = ngp_engine::rev_limit(mem.f32(vcu_def(typed, mem, car) + 0x188));
    let was_alive = mem.u32(health_at + 0x74) != 0;
    let health = ngp_engine::worn_health(mem.f32(health_at + 0x58), speed, rev_limit, dt);
    let dies = was_alive && ngp_engine::is_fatal(health);
    let alive = was_alive && !dies;
    let modes = mem.u32(ngp::at(0x1017_67d4).unwrap());
    let table = mem.u32(ngp::at(IDLE_TABLE).unwrap());
    let ring = ngp::at(SPEED_RING).unwrap();
    if alive && modes & ngp_engine::IDLE_MODEL_MODE != 0 && table != 0 {
        if mem.u32(mem.u32(table) + 0x14) != ngp::at(TABLE_LOOKUP).unwrap() {
            return Err("NGP's idle table is of another class");
        }
        let Some((.., block_at)) = ring_slot(mem, ring).filter(|_| mem.u32(mem.u32(ring)) == ring) else {
            return Err("NGP's speed ring would grow its map");
        };
        if mem.u32(block_at) == 0 {
            let block = env.alloc_ring_block();
            mem.set_u32(block_at, block);
        }
    }
    if was_alive {
        mem.set_f32(health_at + 0x58, health);
    }
    if dies {
        mem.set_u32(health_at + 0x74, 0);
        env.ran_direct();
        env.engine_fire();
    }
    env.apply_atmosphere(mem, car);
    let tuning = ngp::engine_tuning(mem);
    let mut calls = EngineSimCalls { typed, mem: mem.clone(), env, scratch: esp - 0x800, tuning };
    let r_value = on_engine(typed, mem, engine, |e| layout::engine_step(&mut calls, e, engine, dt, speed, &tuning));
    if !alive || !engine_running(typed, mem, engine) {
        return Ok(ngp_engine::output(r_value));
    }
    let (throttle, friction_torque, engine_temperature, torque_cut, turbo) = on_engine(typed, mem, engine, |e| {
        let objects = EngineObjects::at(e, engine);
        let state = EngineState::load(e, objects.state);
        let def = objects.def;
        let pedal = EngineOwn::load(e, engine).pedal.value;
        (pedal, state.torque, state.threshold_value, layout::torque_cut(e, def), layout::turbo(e, def))
    });
    let i = TorqueIn {
        speed,
        rev_limit,
        throttle,
        shift_cooldown: vcu_car::unit_of(typed, car).state.shift_cooldown,
        shift_idle_scale: torque_cut,
        stage_enabled: turbo,
        modes,
        has_idle_table: table != 0,
        braking: ngp::data_f32(mem, 0x1017_234c),
        max_torque: ngp::data_f32(mem, 0x1017_1aa0),
        stall_speed: ngp::data_f32(mem, 0x1017_1a9c),
        idle_band: ngp::data_f32(mem, 0x1017_1a98),
        density: ngp::data_f32(mem, 0x1017_1ae0),
        friction_torque,
        damage: EngineDamage {
            parts: [0x8, 0x18, 0x28, 0x38].map(|o| mem.f32(health_at + o)),
            damage_a: mem.f32(health_at + 0x54),
            health: mem.f32(health_at + 0x58),
            condition: mem.f32(health_at + 0x5c),
            damage_b: mem.f32(health_at + 0x60),
        },
    };
    if env.engine_model_set() {
        let history = i.modes & ngp_engine::IDLE_MODEL_MODE != 0 && i.has_idle_table;
        let stalled = history && ring_shift(mem, ring, speed, i.stall_speed) && i.stall_speed > speed;
        let body_speed = typed
            .car
            .own
            .read(car, car_slot::forward_speed)
            .unwrap_or_else(|| f32::load(mem, car + car_slot::forward_speed.at));
        let input = ModelEngineIn {
            dt,
            speed,
            body_speed,
            throttle: i.throttle,
            shift_cut: i.shift_cooldown > 0.0,
            damage: ngp_engine::damage_factor(&i.damage),
            pressure: ngp::data_f32(mem, AIR_PRESSURE),
            temperature: ngp::data_f32(mem, AIR_TEMPERATURE),
            friction: i.friction_torque,
            stalled,
            engine_temperature,
        };
        let v = env.model_torque(mem, car, input).expect("a model is set");
        return Ok(f64::from(v));
    }
    let [xs, end, ys] = if table != 0 { [8, 0xc, 0x14].map(|o| mem.u32(table + o)) } else { [0; 3] };
    let n = (end.wrapping_sub(xs) / 8) as usize;
    let table_mem = mem.clone();
    let double = move |at: u32| f64::from_bits(u64::from(table_mem.u32(at)) | u64::from(table_mem.u32(at + 4)) << 32);
    let slot = |base: u32, k: isize| base.wrapping_add((8 * k) as u32);
    let v = ngp_engine::torque(
        &i,
        r_value,
        || ring_shift(mem, ring, speed, i.stall_speed),
        |x| ngp_engine::idle_table_lookup(n, |k| double(slot(xs, k)), |k| double(slot(ys, k)), x) as f32,
    );
    Ok(ngp_engine::output(v))
}

fn ring_slot(m: &Mem, ring: u32) -> Option<(u32, u32, u32, u32)> {
    let (map, map_size) = (m.u32(ring + 4), m.u32(ring + 8));
    let size = m.u32(ring + 0x10).wrapping_sub(1);
    let off = if size == 0 { 0 } else { m.u32(ring + 0xc).wrapping_add(1) };
    if off.wrapping_add(size) & 3 == 0 && map_size <= size.wrapping_add(4) >> 2 {
        return None;
    }
    let off = off & map_size.wrapping_mul(4).wrapping_sub(1);
    let pos = off.wrapping_add(size);
    Some((off, size, pos & 3, map + 4 * ((pos >> 2) & map_size.wrapping_sub(1))))
}

fn ring_shift(m: &mut Mem, ring: u32, speed: f32, stall_speed: f32) -> bool {
    let (off, size, index, block_at) = ring_slot(m, ring).expect("checked before any writes");
    m.set_f32(m.u32(block_at) + 4 * index, speed);
    m.set_u32(ring + 0xc, off);
    m.set_u32(ring + 0x10, size + 1);
    let (map, map_size) = (m.u32(ring + 4), m.u32(ring + 8));
    !(off..off.wrapping_add(size + 1)).any(|k| {
        let block = m.u32(map + 4 * ((k >> 2) & map_size.wrapping_sub(1)));
        m.f32(block + 4 * (k & 3)) > stall_speed
    })
}
