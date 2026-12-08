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
            driveline_parameter: t
                .solids
                .read(driveline_at)
                .map_or_else(|| image(driveline_at), f32::from_bits),
            velocity: std::array::from_fn(|lane| {
                let at = velocity_at(lane as u32);
                t.solids.read(at).map_or_else(|| image(at), f32::from_bits)
            }),
            position: std::array::from_fn(|lane| {
                let at = position_at(lane as u32);
                t.solids.read(at).map_or_else(|| image(at), f32::from_bits)
            }),
            notify_a_speed: t
                .car
                .own
                .read(car, car_slot::forward_speed)
                .unwrap_or_else(|| image(notify_at)),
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
    let scratch_of = |wheel: u32| {
        wheel.wrapping_add(rbr_physics::wheel::layout::TYRE_SCRATCH)
    };
    let mut out = Vec::new();
    for (scratch, term) in runner.take_tyre_terms() {
        if let Some(k) = wheels
            .iter()
            .position(|&w| w != 0 && scratch_of(w) == scratch)
        {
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
        (drive_typed.image.state == state)
            .then(|| drive_typed.typed.borrow().state.commanded.value as u32)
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
        if (k == 0 || y > 0.0)
            && knots
                .last()
                .is_none_or(|&(last, _)| (f64::from(x) - f64::from(last)).abs() >= 1e-9)
        {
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
        if (k == 0 || y > 0.0)
            && knots
                .last()
                .is_none_or(|&(last, _)| (f64::from(x) - f64::from(last)).abs() >= 1e-9)
        {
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
        inertia: mem.f32(drive_def + DRIVE_ENGINE_INERTIA)
            + mem.f32(drive_def + DRIVE_GEARBOX_INERTIA_IN),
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
