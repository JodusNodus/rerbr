//! Read API for code outside the physics: plain structs of values (`f32`, arrays,
//! small enums) and functions taking `&Runner` that return them. No addresses,
//! no `Mem`, no offsets in signatures or fields.
//!
//! Inside, a value comes from the held typed state when it has it
//! (`Runner::with_held`, the typed fields and the existing accessors), with the
//! fallback "nothing is held yet, read the image" staying inside `read` only.
//! Words the typed state does not hold (entity world, pointers, definitions)
//! are still read from the image, inside `read`, through reader functions and
//! constants that live in the owning subsystem's `layout` module in
//! `rbr-physics` (offsets only in `layout`, per `AGENTS.md`). This module
//! introduces no new numeric offsets: it uses the layout helpers, `Slot::at`,
//! `DriveStateObj`, `TyreDef`, `CarStore` methods and the recording constants
//! that already name the words.

use rbr_physics::car_body::layout::slot as car_slot;
use rbr_physics::car_body::layout::{drive_at, drive_line_position_at, engine_at, wheel_list_at};
use rbr_physics::engine_driveline::layout::DriveObjects;
use rbr_physics::rigid_body::layout::{LINEAR_VELOCITY, POSITION};

use crate::runner::{Runner, CAR_PTR};

/// The car's state after a step, independent of its backend storage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarState {
    pub driveline_parameter: f32,
    pub velocity: [f32; 3],
    pub position: [f32; 3],
    pub notify_a_speed: f32,
}

/// The car's state as the step left it, without lowering the typed state held
/// across steps: the drive line parameter, position and velocity are the car's
/// solid's words, `+0x15f8` the car's own (`forward_speed`); each is the
/// image's where nothing holds it. Same value semantics as the standalone's
/// previous `car_state` (unheld image, no lowering).
pub fn car_state(runner: &Runner) -> CarState {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let image = |addr: u32| mem.f32(addr);
    // Addresses via layout helpers / constants, not new offsets.
    let driveline_at = drive_line_position_at(car);
    let position_at = |lane: u32| car + POSITION + 4 * lane;
    let velocity_at = |lane: u32| car + LINEAR_VELOCITY + 4 * lane;
    let notify_at = car + car_slot::forward_speed.at;
    runner
        .with_held(|t| CarState {
            driveline_parameter: t.solids.read(driveline_at).map_or_else(|| image(driveline_at), f32::from_bits),
            velocity: std::array::from_fn(|lane| {
                let at = velocity_at(lane as u32);
                t.solids.read(at).map_or_else(|| image(at), f32::from_bits)
            }),
            position: std::array::from_fn(|lane| {
                let at = position_at(lane as u32);
                t.solids.read(at).map_or_else(|| image(at), f32::from_bits)
            }),
            notify_a_speed: t.car.own.read(car, car_slot::forward_speed).unwrap_or_else(|| image(notify_at)),
        })
        .unwrap_or_else(|| CarState {
            driveline_parameter: image(driveline_at),
            velocity: std::array::from_fn(|lane| image(velocity_at(lane as u32))),
            position: std::array::from_fn(|lane| image(position_at(lane as u32))),
            notify_a_speed: image(notify_at),
        })
}

/// The tyre terms of the last step by wheel index: each kept term with the
/// wheel whose scratch it ran on. The wheels' pointers are not held, so the
/// image is not lowered. Same semantics as the previous
/// `accumulate_tyre_terms` (unheld image).
pub fn tyre_terms(runner: &Runner) -> Vec<(usize, Option<f32>)> {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let wheels: [u32; 4] = std::array::from_fn(|k| mem.u32(wheel_list_at(car, k as u32)));
    let scratch_of = |wheel: u32| wheel.wrapping_add(rbr_physics::wheel::layout::TYRE_SCRATCH);
    let mut out = Vec::new();
    for (scratch, term) in runner.take_tyre_terms() {
        if let Some(k) = wheels.iter().position(|&w| w != 0 && scratch_of(w) == scratch) {
            out.push((k, term));
        }
    }
    out
}

/// The car's wheels' tyres, for a tyre model: each one's scratch with its
/// type's tables, as NGP's car init left them. Lowers once, as before
/// (`image()`).
pub fn tyre_wheels(runner: &Runner) -> Vec<rbr_tyre::Wheel> {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    (0..4)
        .map(|k| mem.u32(wheel_list_at(car, k)))
        .filter(|&w| w != 0)
        .map(|w| w + rbr_physics::wheel::layout::TYRE_SCRATCH)
        .map(|t| {
            let def = mem.u32(t + rbr_physics::tyre::layout::DEF);
            let lifted = rbr_physics::tyre::layout::TyreDef::lift(mem, def);
            rbr_tyre::Wheel {
                class_friction: lifted.base_friction,
                class_wet_slope: lifted.wet_slope,
                design_wetness: lifted.design_wetness,
                ..rbr_tyre::Wheel::new(t, &rbr_physics::tyre::layout::TyreImage::of(mem, t).setup(mem))
            }
        })
        .collect()
}

/// `CDriveLine::Sample` (0x50b180) on the physics' drive line at `distance`:
/// its xyz. Lowers once, as before.
pub fn drive_line_point(runner: &Runner, distance: f32) -> [f32; 3] {
    let mem = runner.image();
    let line = rbr_physics::car_body::layout::DRIVE_LINE;
    let p = rbr_physics::engine_driveline::layout::sample(mem, mem.u32(line), distance);
    [p.x, p.y, p.z]
}

/// The drive state's commanded gear value (the drive at `drive_at`, its
/// state's `commanded`), compared by NGP's live gear handler: the held
/// drive's, else the image's. Same semantics (unheld image, no lowering).
pub fn drive_gear(runner: &Runner) -> u32 {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let drive = drive_at(car);
    let state = DriveObjects::at(mem, drive).state;
    let held = |t: &rbr_physics::store::typed::Typed| {
        let drive_typed = &t.car.drive;
        (drive_typed.image.state == state).then(|| drive_typed.typed.borrow().state.commanded.value as u32)
    };
    runner.with_held(held).flatten().unwrap_or_else(|| {
        let v = rbr_physics::engine_driveline::layout::DriveState::load(mem, state);
        v.commanded_gear.value as u32
    })
}

/// NGP's engine torque curve knots (engine speed rad/s, torque as a fraction
/// of the max) for the car, as NGP's car init left them: the first knot and
/// those with a positive value, skipping a speed within 1e-9 of the last.
/// `None` unless the init converted the knots' rpm to rad/s (its mode word's
/// bit 1). Lowers once, as the previous caller passed the lowered image.
pub fn torque_knots(runner: &Runner) -> Option<Vec<(f32, f32)>> {
    use rbr_physics::ngp::layout::car_init::Data;
    // File address of NGP's engine-mode word; read through `Data` as before.
    const NGP_ENGINE_MODES: u32 = 0x1017_67d4;
    // Engine definition offsets after NGP's car init (key + 0xc,
    // `data/ngp-lsp-keys.md`). Named here as the previous standalone did;
    // the words live in the definition the init wrote.
    const DEF_TORQUE_KNOTS: u32 = 0x2250;
    let mem = runner.image();
    if mem.u32(Data { base: runner.ngp_base }.at(NGP_ENGINE_MODES)) & 2 == 0 {
        return None;
    }
    let car = mem.u32(CAR_PTR);
    let def = mem.u32(engine_at(car) + 4);
    let mut knots: Vec<(f32, f32)> = Vec::new();
    for k in 0..16 {
        let at = def + DEF_TORQUE_KNOTS + 0x20 * k;
        let (x, y) = (mem.f32(at), mem.f32(at + 0x10));
        if (k == 0 || y > 0.0) && knots.last().is_none_or(|&(last, _)| (f64::from(x) - f64::from(last)).abs() >= 1e-9) {
            knots.push((x, y));
        }
    }
    Some(knots)
}

/// The car's engine as NGP's car init left it, in physical units. Lowers
/// once, as before.
pub fn engine_params(runner: &Runner, car: rbr_engine::Car) -> rbr_engine::Params {
    use rbr_physics::ngp::layout::car_init::Data;
    const DEF_TORQUE_KNOTS: u32 = 0x2250;
    const DEF_CYLINDER_VOLUME: u32 = 0x2650;
    const DEF_INLET_PIPE_AREA: u32 = 0x26d8;
    const DEF_ENGINE_TYPE: u32 = 0x26f8;
    const DEF_TORQUE_CUT: u32 = 0x283c;
    const DRIVE_ENGINE_INERTIA: u32 = 0x664;
    const DRIVE_GEARBOX_INERTIA_IN: u32 = 0x674;
    const SETUP_OPTIONS: u32 = 0x7e_cd04;
    const OPTIONS_IDLE_RPM: u32 = 0x13c0;
    const OPTIONS_MAX_TORQUE: u32 = 0x13d0;
    const OPTIONS_BRAKE_COEFFICIENT: u32 = 0x13e0;
    const VCU_RPM_LIMIT: u32 = 0x188;
    const NGP_ENGINE_MODES: u32 = 0x1017_67d4;
    let mem = runner.image();
    let car_at = mem.u32(CAR_PTR);
    let engine = engine_at(car_at);
    let def = mem.u32(engine + 4);
    let drive_def = mem.u32(drive_at(car_at) + 4);
    let options = mem.u32(SETUP_OPTIONS);
    let rad_s = |rpm: f32| rpm * std::f32::consts::PI / 30.0;
    let converted = mem.u32(Data { base: runner.ngp_base }.at(NGP_ENGINE_MODES)) & 2 != 0;
    let mut knots: Vec<(f32, f32)> = Vec::new();
    for k in 0..16 {
        let at = def + DEF_TORQUE_KNOTS + 0x20 * k;
        let (x, y) = (mem.f32(at), mem.f32(at + 0x10));
        let x = if converted { x } else { rad_s(x) };
        if (k == 0 || y > 0.0) && knots.last().is_none_or(|&(last, _)| (f64::from(x) - f64::from(last)).abs() >= 1e-9) {
            knots.push((x, y));
        }
    }
    let torque_cut = mem.f32(def + DEF_TORQUE_CUT);
    // VCU definition + RPMLimit via the VCU layout's scratch helper.
    let vcu_def = mem.u32(rbr_physics::car_body::layout::scratch_at(car_at));
    // `RPMLimit` lives at the VCU def's +0x188 (`rbr_physics::vcu::layout`).
    let rev_limit = rad_s(mem.f32(vcu_def + VCU_RPM_LIMIT));
    rbr_engine::Params {
        torque_knots: knots,
        max_torque: mem.u32(options + OPTIONS_MAX_TORQUE) as f32,
        rev_limit,
        idle_speed: rad_s(mem.u32(options + OPTIONS_IDLE_RPM) as f32),
        brake_coefficient: mem.u32(options + OPTIONS_BRAKE_COEFFICIENT) as f32 / 100.0,
        turbo: mem.u32(def + DEF_ENGINE_TYPE) & 1 != 0,
        cylinder_volume: mem.f32(def + DEF_CYLINDER_VOLUME),
        inlet_area: mem.f32(def + DEF_INLET_PIPE_AREA),
        torque_cut: if torque_cut > 0.0 { torque_cut } else { 0.5 },
        inertia: mem.f32(drive_def + DRIVE_ENGINE_INERTIA) + mem.f32(drive_def + DRIVE_GEARBOX_INERTIA_IN),
        car,
    }
}

/// The load budget: NGP's when the image holds its runtime, else 1.02's.
/// Reads the runtime through the image as before; takes the runner so the
/// standalone passes no `Mem`.
pub fn load_substeps(runner: &Runner) -> u32 {
    match runner.image().ngp_runtime() {
        Some(_) => rbr_gameplay::stage::NGP_LOAD_SUBSTEPS,
        None => rbr_gameplay::stage::LOAD_SUBSTEPS,
    }
}

/// Force-feedback inputs from the lowered image: the rack ratio, the
/// sensitivity, whether the output is muted and the override timer, plus the
/// forward speed. Plain values for the wheel-force curve and the texture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FfbInputs {
    pub rack_ratio: f32,
    pub max_torque: f32,
    pub muted: bool,
    pub override_timer: f32,
    pub forward_speed: f32,
}

/// [`FfbInputs`] for the car after the step (lowers once).
pub fn ffb_inputs(runner: &Runner) -> FfbInputs {
    use rbr_physics::car_body::store::CarStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    FfbInputs {
        rack_ratio: mem.steering_rack_ratio(car),
        max_torque: mem.max_ff_torque(car),
        muted: mem.ffb_muted(car),
        override_timer: mem.override_timer(car),
        forward_speed: mem.forward_speed(car),
    }
}

/// The steering torque from the front tyres with the mechanical trail
/// `trail` (m), in the units of the car's filtered torque. Same value as the
/// previous standalone `tyre_ffb::torque` (lowers once): the aligning moment
/// plus the trail times the lateral force, about the contact normal, through
/// the steering gain and the rack ratio, faded below 1 m/s.
pub fn tyre_torque(runner: &Runner, trail: f32) -> f32 {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::{INV_ARM, INV_RACK, ON_GROUND, TYRE_SCRATCH};
    const ROLLING_SPEED: f32 = 1.0;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let sum: f32 = (0..2)
        .map(|k| mem.u32(wheel_list_at(car, k)))
        .filter(|&wheel| mem.u32(wheel + ON_GROUND) != 0)
        .map(|wheel| {
            let s = frame_of(mem, wheel + TYRE_SCRATCH).scratch;
            let rolling = (s.contact_velocity[1] / ROLLING_SPEED).clamp(-1.0, 1.0);
            let moment = rolling * (s.pneumatic_trail + trail) * s.lateral_force;
            moment * s.contact_frame.normal.z * (mem.f32(wheel + INV_ARM) * mem.f32(wheel + INV_RACK)).abs()
        })
        .sum();
    -mem.steering_rack_ratio(car).abs() * sum
}

/// A steered wheel's tyre for the caster trail: its effective radius (m)
/// and its contact's longitudinal velocity (m/s, for the low-speed fade).
/// `None` for a wheel not built. Lowers once per call; callers that need
/// several wheels should take them from one image via [`caster_inputs`].
pub fn steered_wheel_tyre(runner: &Runner, wheel: u32) -> Option<(f32, f32)> {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::TYRE_SCRATCH;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let addr = mem.u32(wheel_list_at(car, wheel));
    if addr == 0 {
        return None;
    }
    let tyre = frame_of(mem, addr + TYRE_SCRATCH);
    Some((tyre.state.effective_radius, tyre.scratch.contact_velocity[1]))
}

/// [`steered_wheel_tyre`] for each entry of `step` (the frame's last step),
/// in order, with the rack ratio that puts their sum in NGP's torque units.
/// Lowers once.
pub fn caster_inputs(
    runner: &Runner,
    step: &[rbr_physics::wheel::layout::SteerTorque],
) -> (Vec<Option<(f32, f32)>>, f32) {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::TYRE_SCRATCH;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let inputs = step
        .iter()
        .map(|t| {
            let addr = mem.u32(wheel_list_at(car, t.wheel));
            (addr != 0).then(|| {
                let tyre = frame_of(mem, addr + TYRE_SCRATCH);
                (tyre.state.effective_radius, tyre.scratch.contact_velocity[1])
            })
        })
        .collect();
    (inputs, mem.steering_rack_ratio(car))
}

/// The force the wheel gets, in [-1, 1] before the player's settings:
/// `torque` through NGP's curve at the car's sensitivity, 0 while muted or
/// the override timer runs. Lowers once.
pub fn ffb_force(runner: &Runner, torque: f32) -> f32 {
    use rbr_physics::car_body::store::CarStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let torque = if mem.override_timer(car) > 0.0 { 0.0 } else { torque };
    rbr_physics::ngp::ffb::curve(torque, mem.ffb_muted(car), mem.max_ff_torque(car))
}

/// A wheel's tyre for the synthetic road profile: its vertical stiffness
/// (N/m) and normal load (N) to work the elevation through, and the surface
/// blend for its roughness: the two classes and the second's weight, plus
/// the loose soil's thickness (m). `None` for a wheel not built. Lowers once
/// per call; batch callers use [`synthetic_batch`].
pub fn synthetic_inputs(runner: &Runner, wheel: u32) -> SyntheticInput {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::{surface_classes, TYRE_SCRATCH};
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let addr = mem.u32(wheel_list_at(car, wheel));
    if addr == 0 {
        return None;
    }
    let frame = frame_of(mem, addr + TYRE_SCRATCH);
    let (classes, blend) = surface_classes(mem, addr + TYRE_SCRATCH);
    Some((frame.state.vertical_stiffness, frame.scratch.normal_force, classes, blend, frame.scratch.soil_thickness))
}

/// A wheel's synthetic input: [`synthetic_inputs`]'s return.
pub type SyntheticInput = Option<(f32, f32, [u32; 2], f32, f32)>;

/// [`synthetic_inputs`] for the wheels of `torques` (their `wheel` fields),
/// in order. Lowers once.
pub fn synthetic_batch(
    runner: &Runner,
    torques: &[rbr_physics::wheel::layout::SteerTorque],
) -> Vec<SyntheticInput> {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::{surface_classes, TYRE_SCRATCH};
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    torques
        .iter()
        .map(|t| {
            let addr = mem.u32(wheel_list_at(car, t.wheel));
            (addr != 0).then(|| {
                let frame = frame_of(mem, addr + TYRE_SCRATCH);
                let (classes, blend) = surface_classes(mem, addr + TYRE_SCRATCH);
                (
                    frame.state.vertical_stiffness,
                    frame.scratch.normal_force,
                    classes,
                    blend,
                    frame.scratch.soil_thickness,
                )
            })
        })
        .collect()
}

/// The car's filtered steering torque value after the step (for the
/// autopilot trace). Lowers once.
pub fn ffb_torque_value(runner: &Runner) -> f32 {
    use rbr_physics::car_body::store::CarStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    mem.ffb_torque(car).value
}

/// The time keeper after the step, for the autopilot's finish check.
/// Lowers once (same value as `runner::time_keeper` on the lowered image).
pub fn time_keeper(runner: &Runner) -> rbr_gameplay::timing::TimeKeeper {
    crate::runner::time_keeper(runner.image())
}

/// The drive's engine speed as the VCU reads it (the drive state's `+0x45c`):
/// the held drive's, else the image's. Same semantics as the autopilot's
/// previous `sense.engine` (unheld image, no lowering).
pub fn drive_engine_speed(runner: &Runner) -> f32 {
    use rbr_physics::engine_driveline::layout::DriveObjects;
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let drive = rbr_physics::car_body::layout::drive_at(car);
    let state = DriveObjects::at(mem, drive).state;
    let held = |t: &rbr_physics::store::typed::Typed| {
        let d = &t.car.drive;
        (d.image.state == state).then(|| d.typed.borrow().state.engine_speed)
    };
    runner
        .with_held(held)
        .flatten()
        .unwrap_or_else(|| rbr_physics::engine_driveline::layout::DriveState::load(mem, state).engine_speed)
}

/// The wheels' rim speeds `|ωR|` (m/s, FL FR RL RR), as the FMOD block reads
/// them after the step. The held wheels' where held, else the image's.
pub fn wheel_speeds(runner: &Runner) -> [f32; 4] {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    crate::wheel::wheel_speeds(runner, mem, car)
}

/// The gearbox record after the step ([`rbr_recording::gearbox::Gearbox`]):
/// the drive speed and the ratios. Lowers once, as the picture did.
pub fn gearbox(runner: &Runner) -> rbr_recording::gearbox::Gearbox {
    use rbr_physics::engine_driveline::layout::{DriveDef, DriveState, GearBand, WorkerDef};
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let drive = rbr_physics::car_body::layout::drive_at(car);
    let objects = DriveObjects::at(mem, drive);
    rbr_recording::gearbox::Gearbox {
        drive_speed: DriveState::load(mem, objects.state).drive_speed_key
            * WorkerDef::load(mem, objects.def).ratio_gain,
        count: DriveDef::load(mem, objects.def).gear_count,
        ratios: std::array::from_fn(|g| GearBand::load(mem, objects.def, g as u32).ratio),
    }
}

/// NGP's steering force after the frame, without lowering the held typed
/// state: the car's store over the held state where held, else the unheld
/// image's. Same value as the standalone's previous NGP `wheel_force` path.
pub fn ngp_wheel_force(runner: &Runner) -> f32 {
    use rbr_physics::car_body::layout::CarView;
    use rbr_physics::store::typed::Typed;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    let force = |mem: &mut rbr_physics::mem::Mem, t: Option<&Typed>| {
        let view = CarView::new(mem, t.map(|t| &t.car.own), t.map(|t| &t.car.wheels));
        let view = view.with_defs(t.map(|t| &t.defs)).with_solids(t.map(|t| &t.solids));
        rbr_physics::car_body::steering_ffb::force(&view, car)
    };
    runner.with_held(|t| force(&mut mem, Some(t))).unwrap_or_else(|| force(&mut mem, None))
}

/// The car's rev limit, rpm (the VCU definition's `RPMLimit`, as the
/// autopilot's `with_limit` takes it and converts to rad/s itself). Lowers once.
pub fn rev_limit(runner: &Runner) -> f32 {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let vcu = mem.u32(rbr_physics::car_body::layout::scratch_at(car));
    rbr_physics::vcu::layout::def(mem, vcu).rpm_limit
}

/// SND1's damper words and strut velocities for a frame: each wheel's emitted
/// damper payload, falling back to its image words for a strut with no event.
/// Lowers once (same value as the previous `damper_frame` on the lowered image).
pub fn damper_frame(
    runner: &Runner,
    events: &[(u32, rbr_physics::spring_damper::DamperSignal)],
) -> ([[u32; rbr_recording::sound::DAMPER_WORDS]; 4], [f32; 4]) {
    damper_frame_mem(runner.image(), events)
}

/// The damper frame from its image, for the standalone's tests (which build a
/// `Mem` directly). Production calls [`damper_frame`].
pub fn damper_frame_mem(
    mem: &rbr_physics::mem::Mem,
    events: &[(u32, rbr_physics::spring_damper::DamperSignal)],
) -> ([[u32; rbr_recording::sound::DAMPER_WORDS]; 4], [f32; 4]) {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_recording::sound::{DAMPER_WORDS, WHEEL_DAMPER_SIGNAL, WHEEL_STRUT, WHEEL_STRUT_VELOCITY};
    let car = mem.u32(CAR_PTR);
    let wheel_at = |k: usize| mem.u32(wheel_list_at(car, k as u32));
    let by_strut = |k: usize| {
        let wheel = wheel_at(k);
        events.iter().find(|&&(strut, _)| strut == wheel + WHEEL_STRUT).map(|&(_, signal)| signal)
    };
    let words = std::array::from_fn(|k| match by_strut(k) {
        Some(signal) => [
            signal.owner_id,
            signal.peak_velocity.to_bits(),
            signal.bump_velocity.to_bits(),
            signal.droop_velocity.to_bits(),
            signal.valid as u32,
        ],
        None => {
            let wheel = wheel_at(k);
            if wheel == 0 {
                [0; DAMPER_WORDS]
            } else {
                std::array::from_fn(|i| mem.u32(wheel + WHEEL_DAMPER_SIGNAL + 4 * i as u32))
            }
        }
    });
    let velocity = std::array::from_fn(|k| match by_strut(k) {
        Some(signal) => signal.peak_velocity,
        None => mem.f32(wheel_at(k) + WHEEL_STRUT_VELOCITY),
    });
    (words, velocity)
}

/// The gear the HUD shows: the drive state's gear. Lowers once.
pub fn hud_gear(runner: &Runner) -> u32 {
    use rbr_physics::engine_driveline::layout::{DriveObjects, DriveState};
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let drive = rbr_physics::car_body::layout::drive_at(car);
    let state = DriveObjects::at(mem, drive).state;
    DriveState::load(mem, state).gear as u32
}

/// The SHF1 record's shift points and rev limit: the VCU definition's
/// up/down shifts and `RPMLimit`. Lowers once.
pub fn shift_points(runner: &Runner) -> rbr_recording::shift::ShiftPoints {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let def = mem.u32(rbr_physics::car_body::layout::scratch_at(car));
    let lifted = rbr_physics::vcu::layout::def(mem, def);
    rbr_recording::shift::ShiftPoints {
        up: lifted.gear_upshift_rpm,
        down: lifted.gear_downshift_rpm,
        limit: lifted.rpm_limit,
    }
}

/// Each wheel's tyre temperatures and wear for the HUD (TYR1), from the
/// tyre's frame after the step; zeros for a wheel not built. Lowers once.
pub fn tyre_temperatures(runner: &Runner) -> [rbr_recording::tyre::Tyre; 4] {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::TYRE_SCRATCH;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    std::array::from_fn(|k| {
        let wheel = mem.u32(wheel_list_at(car, k as u32));
        if wheel == 0 {
            return rbr_recording::tyre::Tyre::default();
        }
        let scratch = wheel + TYRE_SCRATCH;
        // Built check as before: the scratch's pointers are non-zero.
        let built =
            [0x10u32, 0x14, 0x410, 0x414].iter().all(|at| mem.try_read(scratch + at, 4).is_some_and(|b| b != [0; 4]));
        if !built {
            return rbr_recording::tyre::Tyre::default();
        }
        let frame = frame_of(mem, scratch);
        let (state, setup) = (&frame.state, &frame.setup);
        let (axis, friction) = (&setup.temperature_axis, &setup.rubber_friction_by_temperature);
        let best = (0..friction.count() as i32)
            .max_by(|a, b| friction.at(*a).unwrap_or(0.0).total_cmp(&friction.at(*b).unwrap_or(0.0)));
        rbr_recording::tyre::Tyre {
            surface: state.surface_temperature.iter().sum::<f32>() / state.surface_temperature.len() as f32,
            tread: state.tread_temperature,
            grip: frame.scratch.temperature_grip,
            optimum: best.and_then(|i| axis.at(i)).unwrap_or(0.0),
            wear: frame.scratch.wear.iter().sum::<f32>() / frame.scratch.wear.len() as f32,
        }
    })
}

/// Each wheel's tyre `HubOffset`, 0 for a wheel not built. Lowers once.
pub fn hub_offsets(runner: &Runner) -> [f32; 4] {
    use rbr_physics::car_body::layout::wheel_list_at;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    std::array::from_fn(|k| {
        let wheel = mem.u32(wheel_list_at(car, k as u32));
        if wheel == 0 {
            return 0.0;
        }
        let tail = mem.u32(wheel + rbr_physics::wheel::layout::TYRE_DEF);
        if tail == 0 {
            return 0.0;
        }
        mem.f32(tail + rbr_physics::wheel::layout::TYRE_DEF_HUB_OFFSET)
    })
}

/// The car's damage handler address, via the layout helper (no new offset).
fn damage_handler(mem: &rbr_physics::mem::Mem, car: u32) -> u32 {
    use rbr_physics::car_body::layout::DAMAGE_HANDLER;
    mem.u32(car + DAMAGE_HANDLER)
}

/// Whether the car can still drive (`CCarDamageHandler::Test3B20`): the
/// engine runs and two wheels are on. Reads the lowered image, as the
/// previous callers passed `Runner::image()`.
pub fn drivable(runner: &Runner) -> bool {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let handler = damage_handler(mem, car);
    rbr_physics::car_body::damage::drivable(mem, handler)
}

/// The damage the car carries out of the stage, from the lowered image.
pub fn carried_damage(runner: &Runner) -> rbr_gameplay::car_damage::CarriedDamage {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let handler = damage_handler(mem, car);
    rbr_gameplay::car_damage::CarriedDamage::read(|at| mem.u32(handler + at))
}

/// The HUD's engine speed after the step: the engine state's speed.
/// Lowers once.
pub fn hud_engine_speed(runner: &Runner) -> f32 {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let engine = rbr_physics::car_body::layout::engine_at(car);
    rbr_physics::engine_driveline::layout::engine_state_speed(mem, engine)
}

/// The car's speed after the step (m/s), via `CarStore`. Lowers once.
pub fn car_speed(runner: &Runner) -> f32 {
    use rbr_physics::car_body::store::CarStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    mem.speed(car)
}

/// The damage record's zones after the step. Lowers once.
pub fn damage_zones(runner: &Runner) -> [f32; rbr_recording::damage::ZONES] {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let handler = damage_handler(mem, car);
    std::array::from_fn(|zone| {
        f32::from_bits(mem.u32(handler + rbr_recording::damage::HANDLER_ZONES + 4 * zone as u32))
    })
}

/// The body record (car and wheel bytes) after the step. Lowers once.
pub fn frame_bytes(runner: &Runner) -> Vec<u8> {
    crate::runner::frame_bytes(runner.image())
}

/// The steering record's force after the step (NGP's, on the lowered image).
/// Lowers once.
pub fn picture_steering_force(runner: &Runner) -> f32 {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    rbr_physics::car_body::steering_ffb::force(mem, car)
}

/// The steering record's surface index after the step. Lowers once.
pub fn surface_index(runner: &Runner) -> u32 {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    rbr_physics::ngp::layout::car_init::surface(mem, car) as u32
}

/// The FMB1 record after the step. Lowers once.
pub fn fmod_block(runner: &Runner) -> rbr_recording::sound::FmodBlock {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    rbr_recording::sound::FmodBlock::read_from(car, |at| {
        mem.try_read(at, 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    })
}

/// The NSD1 record under NGP after the step. Lowers once.
pub fn ngp_sound_record(runner: &Runner) -> Vec<u8> {
    use rbr_recording::sound::{self, NgpSound};
    let mem = runner.image();
    let base = match crate::ngp::base_in(mem) {
        0 => rbr_physics::ngp::layout::runtime::BASE,
        base => base,
    };
    let word = |file: u32| mem.f32(file - 0x1000_0000 + base);
    let ngp = NgpSound {
        gear_load_cap: word(sound::NGP_GEAR_LOAD_CAP),
        diff_load_cap: word(sound::NGP_DIFF_LOAD_CAP),
        min_rpm: word(sound::NGP_MIN_RPM),
        idle_rpm: mem.u32(mem.u32(sound::SETUP_OPTIONS) + sound::OPTIONS_IDLE_RPM) as i32 as f32,
    };
    let mut out = Vec::new();
    rbr_recording::live::write_record(&mut out, sound::NSD1, &ngp.to_bytes());
    out
}

/// The SND1 record after the step, before the model's turbo words and the
/// frame's emits (both pure, in the standalone). Lowers once. `dampers` is
/// the frame's plain payload.
pub fn sound_record(
    runner: &Runner,
    dampers: ([[u32; rbr_recording::sound::DAMPER_WORDS]; 4], [f32; 4]),
) -> rbr_recording::sound::Sound {
    use rbr_physics::car_body::layout::engine_at;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let mut sound = rbr_recording::sound::Sound {
        water: rbr_physics::engine_driveline::layout::coolant_temperature(mem, engine_at(car)) as f32,
        ..rbr_recording::sound::Sound::read_from(car, |at| {
            mem.try_read(at, 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        })
    };
    let (dampers, velocity) = dampers;
    sound.dampers = dampers;
    sound.strut_velocity = velocity;
    sound
}
