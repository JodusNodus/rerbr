use rbr_recording::car::{Ratios, ShiftPoints};

use crate::car_body::layout::scratch_at;
use crate::vcu::layout::Def as VcuDef;

use super::{state, State};
use crate::step::runner::Runner;

/// The engine's figures of the loaded car as NGP's car init left it, from the held state.
fn engine_figures(runner: &Runner) -> crate::engine_driveline::layout::EngineFigures {
    runner.with_held(|held| {
        let typed = held.expect("the engine's figures are read from the held state");
        crate::engine_driveline::layout::engine_figures(typed, typed.ngp_engine.borrow().modes)
    })
}

/// NGP's engine torque curve knots (engine speed rad/s, torque as a fraction of the max) for the car. `None` unless
/// the init converted the knots' rpm to rad/s.
pub fn torque_knots(runner: &Runner) -> Option<Vec<(f32, f32)>> {
    let figures = engine_figures(runner);
    figures.knots_in_rad_s.then_some(figures.torque_knots)
}

/// The drive's commanded gear, which NGP's live gear handler compares.
pub fn drive_gear(runner: &Runner) -> u32 {
    state(runner, |s| s.drive().commanded_gear.value as u32)
}

/// The drive's engine speed as the VCU reads it.
pub fn drive_engine_speed(runner: &Runner) -> f32 {
    state(runner, |s| s.drive().engine_speed)
}

/// The car's VCU definition: the held one at the held unit's definition address.
fn vcu_def(s: &State) -> VcuDef {
    match s.held {
        Some(t) => t.defs.vcu(t.car.vcu.image.def).expect("the car's VCU definition is held").clone(),
        None => crate::vcu::layout::def(&s.consts, s.consts.u32(scratch_at(s.car))),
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

/// The gears after the step: the drive state's `+0x384` times the definition's `+0xa54`, the term `CDrive::M5A10`
/// (0x505a10) compares the engine speed over the gear's ratio with, and the definition's gear count and bands.
pub fn gearbox(runner: &Runner) -> Ratios {
    use crate::engine_driveline::layout::{DriveDef, GearBand, WorkerDef};
    state(runner, |s| {
        let def = s.drive_objects().def;
        let drive_speed_key = s.drive().drive_speed_key;
        match s.held.and_then(|t| t.defs.drive(def)) {
            Some(held) => Ratios {
                drive_speed: drive_speed_key * held.worker.ratio_gain,
                count: held.accessors.gear_count,
                gears: std::array::from_fn(|g| held.bands[g].ratio),
            },
            None => Ratios {
                drive_speed: drive_speed_key * WorkerDef::load(&s.consts, def).ratio_gain,
                count: DriveDef::load(&s.consts, def).gear_count,
                gears: std::array::from_fn(|g| GearBand::load(&s.consts, def, g as u32).ratio),
            },
        }
    })
}

/// The shift points and the rev limit: the VCU definition's `Gear<N>Upshift` and `Gear<N>Downshift` and its `RPMLimit`.
pub fn shift_points(runner: &Runner) -> ShiftPoints {
    let def = state(runner, |s| vcu_def(s));
    ShiftPoints { up: def.gear_upshift_rpm, down: def.gear_downshift_rpm, limit: def.rpm_limit }
}
