use rbr_physics::engine_driveline::layout::DriveObjects;

use crate::runner::{Runner, CAR_PTR};

/// The engine's figures of the loaded car as NGP's car init left them.
fn engine_figures(runner: &Runner) -> rbr_physics::engine_driveline::layout::EngineFigures {
    // The definitions, the setup options and NGP's data: a step never writes them, so the unheld image holds them.
    let mem = runner.unheld_image();
    let ngp = rbr_physics::ngp::layout::car_init::Data { base: runner.ngp_base };
    rbr_physics::engine_driveline::layout::engine_figures(mem, mem.u32(CAR_PTR), ngp)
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

/// The drive state's commanded gear value (the drive at `drive_at`, its
/// state's `commanded`), compared by NGP's live gear handler: the held
/// drive's, else the image's. Same semantics (unheld image, no lowering).
pub fn drive_gear(runner: &Runner) -> u32 {
    use rbr_physics::car_body::layout::drive_at;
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

/// The drive's engine speed as the VCU reads it (the drive state's `+0x45c`):
/// the held drive's, else the image's. Same semantics as the autopilot's
/// previous `sense.engine` (unheld image, no lowering).
pub fn drive_engine_speed(runner: &Runner) -> f32 {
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

/// The car's rev limit, rpm (the VCU definition's `RPMLimit`, as the
/// autopilot's `with_limit` takes it and converts to rad/s itself).
pub fn rev_limit(runner: &Runner) -> f32 {
    use super::held_or;
    held_or(
        runner,
        |mem, t| {
            let car = mem.u32(CAR_PTR);
            let def = mem.u32(rbr_physics::car_body::layout::scratch_at(car));
            t.defs.vcu(def).map(|d| d.rpm_limit)
        },
        |mem| {
            let car = mem.u32(CAR_PTR);
            let vcu = mem.u32(rbr_physics::car_body::layout::scratch_at(car));
            rbr_physics::vcu::layout::def(mem, vcu).rpm_limit
        },
    )
}

/// The gear the HUD shows: the drive state's gear.
pub fn hud_gear(runner: &Runner) -> u32 {
    use super::held_or;
    use rbr_physics::engine_driveline::layout::{DriveObjects, DriveState};
    held_or(
        runner,
        |mem, t| {
            let car = mem.u32(CAR_PTR);
            let drive = rbr_physics::car_body::layout::drive_at(car);
            let state = DriveObjects::at(mem, drive).state;
            (t.car.drive.is(drive) && t.car.drive.image.state == state)
                .then(|| t.car.drive.typed.borrow().state.gear)
        },
        |mem| {
            let car = mem.u32(CAR_PTR);
            let drive = rbr_physics::car_body::layout::drive_at(car);
            let state = DriveObjects::at(mem, drive).state;
            DriveState::load(mem, state).gear as u32
        },
    )
}

/// The HUD's engine speed after the step: the engine state's speed.
pub fn hud_engine_speed(runner: &Runner) -> f32 {
    use rbr_physics::engine_driveline::layout::engine_state_speed;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    let engine = rbr_physics::car_body::layout::engine_at(car);
    runner
        .with_held(|t| {
            t.car.engine.is(engine).then(|| {
                let view = t.car.engine.view(&mut mem).with_defs(Some(&t.defs));
                engine_state_speed(&view, engine)
            })
        })
        .flatten()
        .unwrap_or_else(|| engine_state_speed(&mem, engine))
}

/// The gearbox record after the step ([`rbr_recording::gearbox::Gearbox`]):
/// the drive speed and the ratios.
pub fn gearbox(runner: &Runner) -> rbr_recording::gearbox::Gearbox {
    use rbr_physics::engine_driveline::layout::{DriveDef, DriveState, GearBand, WorkerDef};
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let drive = rbr_physics::car_body::layout::drive_at(car);
    let objects = DriveObjects::at(mem, drive);
    runner
        .with_held(|t| {
            let def = t.defs.drive(objects.def)?;
            (t.car.drive.is(drive) && t.car.drive.image.state == objects.state).then(|| {
                let state = &t.car.drive.typed.borrow().state;
                rbr_recording::gearbox::Gearbox {
                    drive_speed: state.drive_speed_key * def.worker.ratio_gain,
                    count: def.accessors.gear_count,
                    ratios: std::array::from_fn(|g| def.bands[g].ratio),
                }
            })
        })
        .flatten()
        .unwrap_or_else(|| rbr_recording::gearbox::Gearbox {
            drive_speed: DriveState::load(mem, objects.state).drive_speed_key
                * WorkerDef::load(mem, objects.def).ratio_gain,
            count: DriveDef::load(mem, objects.def).gear_count,
            ratios: std::array::from_fn(|g| GearBand::load(mem, objects.def, g as u32).ratio),
        })
}

/// The SHF1 record's shift points and rev limit: the VCU definition's
/// up/down shifts and `RPMLimit`.
pub fn shift_points(runner: &Runner) -> rbr_recording::shift::ShiftPoints {
    use super::held_or;
    let lifted = held_or(
        runner,
        |mem, t| {
            let car = mem.u32(CAR_PTR);
            let def = mem.u32(rbr_physics::car_body::layout::scratch_at(car));
            t.defs.vcu(def).cloned()
        },
        |mem| {
            let car = mem.u32(CAR_PTR);
            let def = mem.u32(rbr_physics::car_body::layout::scratch_at(car));
            rbr_physics::vcu::layout::def(mem, def)
        },
    );
    rbr_recording::shift::ShiftPoints {
        up: lifted.gear_upshift_rpm,
        down: lifted.gear_downshift_rpm,
        limit: lifted.rpm_limit,
    }
}
