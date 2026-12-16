//! The car's engine and driveline on the step's held typed state: `CDrive`, `CEngine`, and NGP's wrappers
//! (`drive_wrapper`, `curve_term`, `starter_step`, `engine_wrapper`, `step_drive`).

use std::cell::Cell;

use crate::car_body::layout::slot as car_slot;
use crate::engine_driveline::brake::{brake_step, Brake, BrakeIn};
use crate::engine_driveline::drive_step::DriveStepHost;
use crate::engine_driveline::drive_worker::{self, FreeWheelHost, GearHost, MatInverseHost, MatVecHost};
use crate::engine_driveline::engine_output::{self as ngp_engine, EngineDamage, TorqueIn};
use crate::engine_driveline::layout::{
    self, wheel_at, with_worker, CurveState, DriveDefinition, DriveView, EngineObjects, EngineOwn, EngineState,
    EngineTuning, EngineView,
};
use crate::engine_driveline::{axle, diff, drive, drive_curve, engine, mat4, starter};
use crate::mem::Mem;
use crate::ngp::layout::address as ngp;
use crate::store::typed::Typed;
use crate::store::Raw;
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
    run(&mut typed
        .car
        .engine
        .view(mem)
        .with_defs(Some(&typed.defs))
        .with_damage(Some(&typed.damage_options))
        .with_damage_handler(typed.damage_handler.as_ref()))
}

/// Runs `run` on the held drive at `drive`. Panics if `drive` is not the car's.
pub fn on_drive<T>(typed: &Typed, mem: &mut Mem, drive: u32, run: impl FnOnce(&mut DriveView) -> T) -> T {
    assert!(typed.car.drive.is(drive), "the drive at {drive:#x} is not the car's");
    run(&mut typed.car.drive.view(mem, &typed.damage_options).with_defs(Some(&typed.defs)))
}

/// Whether `drive` is the drive a step holds.
pub fn is_held(typed: &Typed, drive: u32) -> bool {
    typed.car.drive.is(drive)
}

/// The car the drive at `drive`'s state names (`+0x580`): the held drive's typed word where it is the car's, else
/// the image's.
/// The car of the car's own drive (the only drive a step's calls reach).
pub fn drive_car(typed: &Typed, drive: u32) -> u32 {
    assert!(typed.car.drive.is(drive), "drive_car on a drive that is not the car's");
    typed.car.drive.car()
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

/// `CDrive::Set4510` (0x504510): `jmp [[this+0x10]+4]` with `this+0x10`, the scratch member, whose slot 1 is
/// `CScratch::Vf04` (0x502c00, `clear_lanes`): a direct call.
pub fn reset_drive_part(typed: &Typed, mem: &mut Mem, drive: u32) {
    on_drive(typed, mem, drive, layout::clear_drive_lanes);
}

/// `E39_Worker4060` on the curve state `state`, the block `c` and the def `n` (read on `mem`).
pub fn row_value_of(drive: &DriveDefinition, state: &mut CurveState, dt: f32, c: u32, n: u32, s: f32) -> f64 {
    let tables = &drive.tables;
    let block = tables.brake(n, c);
    drive_curve::row_value(dt, &tables.rows[block.index as usize], state, &tables.curve, block.effective_radius, s)
}

/// `CEngine::SimECF0` on `engine`: whether it runs.
pub fn engine_running(typed: &Typed, mem: &mut Mem, engine: u32) -> bool {
    let stall_speed = typed.defs.ngp().stall_speed;
    on_engine(typed, mem, engine, |e| {
        let objects = EngineObjects::at(e, engine);
        let state = EngineState::load(e, objects.state);
        let options = layout::EngineOptions::load(e, objects.options);
        engine::stall_guard(state.speed, &options, stall_speed)
    })
}

/// `0x100456c0`'s work, timed by simulation time (the hold kept at NGP's stamp) or by the wall clock set for the step.
pub fn starter_step(typed: &Typed, mem: &mut Mem, drive: u32, dt: f32) -> f32 {
    ngp::at(0x1017_6718).expect("hooked only with NGP");
    let kept = typed.ngp_engine.borrow().starter_held;
    let band = typed.defs.ngp().idle_band;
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
    typed.ngp_engine.borrow_mut().starter_held = kept;
    v
}

/// `0x10046880`'s work; `Err` (before any writes) without NGP's settings or for a state that isn't a wheel's.
pub fn curve_term(typed: &Typed, mem: &mut Mem, drive: u32, args: [u32; 5]) -> Result<f32, &'static str> {
    let [a1, c, n, _x, dt] = args;
    let drive_def = typed.defs.drive(n).expect("the drive's definition is held");
    let state = typed.car.drive.image.objects().state;
    let car = drive_car(typed, drive);
    let u = a1.wrapping_sub(state).wrapping_sub(0x48) / 200;
    if u > 3 || wheel_at(state, u) != a1 {
        return Err("the curve state is not a wheel's");
    }
    let settings = typed.defs.ngp().settings.ok_or("NGP's settings object is not made yet")?;
    let front = u < 2;
    let handbrake = vcu_car::unit_of(typed, car).scratch.pedals.handbrake;
    let vcu_def = typed.defs.vcu(typed.car.vcu.image.def).expect("the VCU's definition is held");
    let rear_split = diff::diff_types(drive_def.tables.type_word)[0] == 3
        && !front
        && vcu_def.centre_diff_handbrake_release >= handbrake;
    let block = *drive_def.tables.brake(n, c);
    let brake = Brake {
        ratio: block.ratio,
        piston_area: block.piston_area,
        effective_radius: block.effective_radius,
        plate_area: block.plate_area,
        internal_convection: block.internal_convection,
        heat_absorption: block.heat_absorption,
        specific_heat: block.specific_heat,
        mass: block.mass,
        convection_factor: block.convection_factor,
        layer_mass_share: block.layer_mass_share,
        vent_area: block.vent_area,
    };
    let handbrake_factor = typed.defs.ngp().handbrake_factor;
    let damage = typed.car.drive.image.objects().damage;
    let speed_fade = settings.speed_fade[usize::from(!front)];
    let car_speed =
        typed.car.own.read(car, car_slot::forward_speed).expect("the own car's forward speed slot is typed");
    let air_temperature = typed.air.atmosphere().temperature;
    let dt_f = f32::from_bits(dt);
    let o = on_drive(typed, mem, drive, |d| {
        let wheel = d.curve_state(u);
        let input = d.curve_input();
        let released = front && d.u32(damage + 0x80) == 0;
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
            let v = row_value_of(drive_def, &mut wheel, force, c, n, dt_f);
            d.store_curve_state(u, &wheel);
            v as f32
        });
        let mut wheel = d.curve_state(u);
        wheel.pos.value = o.layer_temperature as i32;
        wheel.lane.value = o.core_temperature as i32;
        d.store_curve_state(u, &wheel);
        o
    });
    // The telemetry row (0x1017662c + 0x3c*wheel) has no reader; the brake step's values stay unrecorded.
    if let Some(t) = o.transfer {
        if u >= 2 {
            on_drive(typed, mem, drive, |d| d.store_latch_bound(u - 2, d.latch_bound(u - 2) + t));
        } else {
            on_drive(typed, mem, drive, |d| d.add_transfer(u, t));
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

/// `CDrive::Step1E0` on the held drive at `drive`: the drive's step, with its nested calls placed at `esp` (the gear change's payload is a value).
pub fn step_drive<E: DriveStepEnv>(typed: &Typed, mem: &mut Mem, env: &mut E, drive: u32, dt: f32, esp: u32) {
    env.ran_direct();
    let mut calls = Step1Calls { typed, mem: mem.clone(), env, this: drive, esp };
    let scale = typed.defs.ngp().drive_scale;
    on_drive(typed, mem, drive, |d| layout::step_drive(&mut calls, d, dt, scale));
}

struct Step1Calls<'a, E> {
    typed: &'a Typed,
    mem: Mem,
    env: &'a mut E,
    this: u32,
    esp: u32,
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
        // The car's sort key (`+0x30`): the held car state's, never the retired image copy.
        let own = &self.typed.car.own;
        assert_eq!(car, own.at, "the drive's car is the held car");
        own.read(own.at, crate::car_body::layout::slot::sort_key).expect("the held car state has its sort key")
    }

    fn emit_gear_change(&mut self, _payload: [u32; 4]) {
        self.env.ran_direct();
    }
}

impl<E: DriveStepEnv> DriveStepHost for Step1Calls<'_, E> {
    fn car_forwarder(&mut self, car: u32, dt: f32, speed: f32) -> f64 {
        let engine = crate::car_body::layout::engine_at(car);
        let torque = engine_wrapper(self.typed, &mut self.mem, self.env, engine, self.esp, dt, speed)
            .expect("NGP engine wrapper");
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
    let objects = typed.car.drive.image.objects();
    let (def, obj) = (objects.def, objects.damage);
    let drive_def = typed.defs.drive(def).expect("the drive's definition is held");
    let word = drive_def.tables.type_word;
    let kind = diff::drive_type(word);
    let settings = typed.defs.ngp().settings.expect("NGP's settings object is made");
    assert!(
        !(4..8).contains(&kind) || drive_def.tables.pack_index.iter().all(|&index| index <= 3),
        "a wheel's pack index is past the axles"
    );
    assert!(
        !matches!(kind, 4 | 5) || drive_def.tables.axle_fits((kind - 3) as usize),
        "the axle's blocks or packs are out of range"
    );
    env.ran_direct();
    env.apply_downforce(mem, drive);
    let loss = env.loss(kind, settings.loss);
    let tuning = (4..8).contains(&kind).then(|| {
        let car = drive_car(typed, drive);
        let vcu = typed.defs.vcu(typed.car.vcu.image.def).expect("the VCU's definition is held");
        diff::DiffTuning {
            locks: [
                [vcu.centre_throttle_lock[0].value, vcu.centre_brake_lock[0].value],
                [vcu.front_throttle_lock[0].value, vcu.front_brake_lock[0].value],
                [vcu.rear_throttle_lock[0].value, vcu.rear_brake_lock[0].value],
            ],
            handbrake: vcu_car::unit_of(typed, car).scratch.pedals.handbrake,
            handbrake_release: vcu.centre_diff_handbrake_release,
            max_torque: drive_def.lock_max_torque,
            enabled: [4, 0xc, 0x14].map(|o| {
                typed
                    .damage_options
                    .borrow()
                    .word(obj + o)
                    .unwrap_or_else(|| panic!("the drive damage block at {obj:#x} holds no enable at +{o:#x}"))
            }),
            split: typed.defs.ngp().split,
            viscous_gain: typed.defs.ngp().viscous_gain,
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
    let split = typed.defs.ngp().split;
    let mut wheel_host = WheelCalls { env };
    on_drive(typed, mem, drive, |d| with_worker(d, |w| drive_worker::wheel_worker(w, &mut wheel_host, dt, split)));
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
const TABLE_LOOKUP: u32 = 0x1004_a700;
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
        let def = &self.typed.defs.engine.as_ref().expect("the car's engine definition is held").def;
        on_engine(self.typed, &mut self.mem, this, |e| layout::intake_state_reset(e, def, this, x, &tuning));
    }
}

impl<E: DriveStepEnv> engine::CarWalkHost for EngineSimCalls<'_, E> {
    fn walk_object(&mut self, car: u32) -> u32 {
        // The car's vtable word is its entity frame's first word, held in the entity table.
        let vtable = self.typed.entities.read(car).unwrap_or_else(|| self.mem.u32(car));
        let slot12 = crate::exe_view::slot(vtable, 4 * 12);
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

    fn debug_flags(&self) -> u32 {
        self.typed.defs.physics().debug_flags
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
    let health_at = typed.car.engine.image.options;
    let rev_limit =
        ngp_engine::rev_limit(typed.defs.vcu(typed.car.vcu.image.def).expect("the VCU's definition is held").rpm_limit);
    let was_alive = typed
        .damage_options
        .borrow()
        .word(health_at + 0x74)
        .unwrap_or_else(|| panic!("the option block at {health_at:#x} holds no alive word"))
        != 0;
    let health = {
        let options = typed.damage_options.borrow();
        let at = health_at + 0x58;
        let held =
            options.float(at).unwrap_or_else(|| panic!("the option block at {health_at:#x} holds no health word"));
        ngp_engine::worn_health(held, speed, rev_limit, dt)
    };
    let dies = was_alive && ngp_engine::is_fatal(health);
    let alive = was_alive && !dies;
    let modes = typed.ngp_engine.borrow().modes;
    if alive && modes & ngp_engine::IDLE_MODEL_MODE != 0 {
        let mut runtime = typed.ngp_engine.borrow_mut();
        if runtime.idle.present {
            if runtime.idle.lookup != ngp::at(TABLE_LOOKUP).unwrap() {
                return Err("NGP's idle table is of another class");
            }
            let Some((.., block)) = runtime.ring.slot().filter(|_| runtime.ring.valid) else {
                return Err("NGP's speed ring would grow its map");
            };
            if !runtime.ring.block_present(block) {
                env.alloc_ring_block();
                runtime.ring.note_block(block);
            }
        }
    }
    if was_alive {
        typed.damage_options.borrow_mut().set_float(health_at + 0x58, health);
    }
    if dies {
        typed.damage_options.borrow_mut().set_word(health_at + 0x74, 0);
        env.ran_direct();
        env.engine_fire();
    }
    env.apply_atmosphere(mem, car);
    let tuning = typed.defs.ngp().engine(typed.air.atmosphere());
    let mut calls = EngineSimCalls { typed, mem: mem.clone(), env, scratch: esp - 0x800, tuning };
    let def = &typed.defs.engine.as_ref().expect("the car's engine definition is held").def;
    let r_value =
        on_engine(typed, mem, engine, |e| layout::engine_step(&mut calls, e, def, engine, dt, speed, &tuning));
    if !alive || !engine_running(typed, mem, engine) {
        return Ok(ngp_engine::output(r_value));
    }
    let (throttle, friction_torque, engine_temperature, torque_cut, turbo) = on_engine(typed, mem, engine, |e| {
        let objects = EngineObjects::at(e, engine);
        let state = EngineState::load(e, objects.state);
        let pedal = EngineOwn::load(e, engine).pedal.value;
        (pedal, state.torque, state.threshold_value, def.torque_cut(), def.turbo())
    });
    let i = TorqueIn {
        speed,
        rev_limit,
        throttle,
        shift_cooldown: vcu_car::unit_of(typed, car).state.shift_cooldown,
        shift_idle_scale: torque_cut,
        stage_enabled: turbo,
        modes,
        has_idle_table: typed.ngp_engine.borrow().idle.present,
        braking: typed.defs.ngp().braking,
        max_torque: typed.defs.ngp().viscous_gain,
        stall_speed: typed.defs.ngp().wrapper_stall_speed,
        idle_band: typed.defs.ngp().idle_band,
        density: typed.air.atmosphere().density,
        friction_torque,
        damage: {
            let options = typed.damage_options.borrow();
            let held = |off: u32| {
                options
                    .float(health_at + off)
                    .unwrap_or_else(|| panic!("the option block at {health_at:#x} holds no word at +{off:#x}"))
            };
            EngineDamage {
                parts: [0x8, 0x18, 0x28, 0x38].map(held),
                damage_a: held(0x54),
                health: held(0x58),
                condition: held(0x5c),
                damage_b: held(0x60),
            }
        },
    };
    if env.engine_model_set() {
        let history = i.modes & ngp_engine::IDLE_MODEL_MODE != 0 && i.has_idle_table;
        let stalled =
            history && typed.ngp_engine.borrow_mut().ring.shift(speed, i.stall_speed) && i.stall_speed > speed;
        let body_speed =
            typed.car.own.read(car, car_slot::forward_speed).expect("the own car's forward speed slot is typed");
        let input = ModelEngineIn {
            dt,
            speed,
            body_speed,
            throttle: i.throttle,
            shift_cut: i.shift_cooldown > 0.0,
            damage: ngp_engine::damage_factor(&i.damage),
            pressure: typed.air.atmosphere().pressure,
            temperature: typed.air.atmosphere().temperature,
            friction: i.friction_torque,
            stalled,
            engine_temperature,
        };
        let v = env.model_torque(mem, car, input).expect("a model is set");
        return Ok(f64::from(v));
    }
    let idle = typed.ngp_engine.borrow().idle.clone();
    let v = ngp_engine::torque(
        &i,
        r_value,
        || typed.ngp_engine.borrow_mut().ring.shift(speed, i.stall_speed),
        |x| ngp_engine::idle_table_lookup(idle.xs.len(), |k| idle.xs[k as usize], |k| idle.ys[k as usize], x) as f32,
    );
    Ok(ngp_engine::output(v))
}
