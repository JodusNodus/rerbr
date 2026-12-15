use crate::car_body::layout::{drive_at, scratch_at};
use crate::vcu::layout::Def as VcuDef;

use super::{state, State};
use crate::step::runner::{Runner, CAR_PTR};

/// The engine's figures of the loaded car as NGP's car init left them.
fn engine_figures(runner: &Runner) -> crate::engine_driveline::layout::EngineFigures {
    // The definitions, the setup options and NGP's data: a step never writes them, so the unheld image holds them.
    let mem = runner.unheld_image();
    let ngp = crate::ngp::layout::car_init::Data { base: runner.ngp_base };
    let modes = runner
        .with_held(|held| held.map(|t| t.ngp_engine.borrow().modes))
        .unwrap_or_else(|| mem.u32(ngp.at(crate::engine_driveline::layout::NGP_ENGINE_MODES)));
    crate::engine_driveline::layout::engine_figures(mem, mem.u32(CAR_PTR), modes)
}

/// NGP's engine torque curve knots (engine speed rad/s, torque as a fraction of the max) for the car. `None` unless
/// the init converted the knots' rpm to rad/s.
pub fn torque_knots(runner: &Runner) -> Option<Vec<(f32, f32)>> {
    let figures = engine_figures(runner);
    figures.knots_in_rad_s.then_some(figures.torque_knots)
}

/// The car's engine as NGP's car init left it, in physical units, for `car`.
pub fn engine_params(runner: &Runner, car: rbr_engine::Car) -> rbr_engine::Params {
    let rad_s = |rpm: f32| rpm * std::f32::consts::PI / 30.0;
    let f = engine_figures(runner);
    let knot = |(x, y): (f32, f32)| (if f.knots_in_rad_s { x } else { rad_s(x) }, y);
    rbr_engine::Params {
        torque_knots: f.torque_knots.into_iter().map(knot).collect(),
        max_torque: f.max_torque as f32,
        rev_limit: rad_s(f.rpm_limit),
        idle_speed: rad_s(f.idle_rpm as f32),
        brake_coefficient: f.brake_percent as f32 / 100.0,
        turbo: f.turbo,
        cylinder_volume: f.cylinder_volume,
        inlet_area: f.inlet_area,
        torque_cut: if f.torque_cut > 0.0 { f.torque_cut } else { 0.5 },
        inertia: f.inertia,
        car,
    }
}

/// The drive's commanded gear, which NGP's live gear handler compares.
pub fn drive_gear(runner: &Runner) -> u32 {
    state(runner, |s| s.drive().commanded_gear.value as u32)
}

/// The drive's engine speed as the VCU reads it.
pub fn drive_engine_speed(runner: &Runner) -> f32 {
    state(runner, |s| s.drive().engine_speed)
}

/// The drive's ratio ring's newest entry: the engine wrapper's last answer as the drive step took it
/// (`drive_step::ratio_input`).
pub fn ratio_ring_newest(runner: &Runner) -> f32 {
    use crate::engine_driveline::layout::{ratio_ring_at, RatioRing};
    use crate::store::Value;
    state(runner, |s| {
        let drive = drive_at(s.car);
        let ring = match s.held.filter(|t| t.car.drive.is(drive)) {
            Some(t) => t.car.drive.view(&mut s.mem, &t.damage_options).ratio_ring(),
            None => RatioRing::load(&s.mem, ratio_ring_at(s.drive_objects().state)),
        };
        ring.values[ring.index as usize]
    })
}

/// The car's VCU definition.
fn vcu_def(s: &State) -> VcuDef {
    let def = s.mem.u32(scratch_at(s.car));
    match s.held.and_then(|t| t.defs.vcu(def)) {
        Some(held) => held.clone(),
        None => crate::vcu::layout::def(&s.mem, def),
    }
}

/// The car's rev limit, rpm (the VCU definition's `RPMLimit`).
pub fn rev_limit(runner: &Runner) -> f32 {
    state(runner, |s| vcu_def(s).rpm_limit)
}

/// The gear the HUD shows: the drive state's gear.
pub fn hud_gear(runner: &Runner) -> u32 {
    state(runner, |s| s.drive().gear as u32)
}

/// The HUD's engine speed after the step: the engine state's speed.
pub fn hud_engine_speed(runner: &Runner) -> f32 {
    use crate::engine_driveline::layout::engine_state_speed;
    state(runner, |s| s.engine(engine_state_speed, engine_state_speed))
}

/// The gearbox record after the step ([`rbr_recording::gearbox::Gearbox`]): the drive speed and the ratios.
pub fn gearbox(runner: &Runner) -> rbr_recording::gearbox::Gearbox {
    use crate::engine_driveline::layout::{DriveDef, GearBand, WorkerDef};
    state(runner, |s| {
        let def = s.drive_objects().def;
        let drive_speed_key = s.drive().drive_speed_key;
        match s.held.and_then(|t| t.defs.drive(def)) {
            Some(held) => rbr_recording::gearbox::Gearbox {
                drive_speed: drive_speed_key * held.worker.ratio_gain,
                count: held.accessors.gear_count,
                ratios: std::array::from_fn(|g| held.bands[g].ratio),
            },
            None => rbr_recording::gearbox::Gearbox {
                drive_speed: drive_speed_key * WorkerDef::load(&s.mem, def).ratio_gain,
                count: DriveDef::load(&s.mem, def).gear_count,
                ratios: std::array::from_fn(|g| GearBand::load(&s.mem, def, g as u32).ratio),
            },
        }
    })
}

/// The SHF1 record's shift points and rev limit: the VCU definition's up and down shifts and `RPMLimit`.
pub fn shift_points(runner: &Runner) -> rbr_recording::shift::ShiftPoints {
    let def = state(runner, |s| vcu_def(s));
    rbr_recording::shift::ShiftPoints { up: def.gear_upshift_rpm, down: def.gear_downshift_rpm, limit: def.rpm_limit }
}
