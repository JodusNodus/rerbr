//! Net torque at fixed rpm, free-rev decay and pickup after a lift.
//!   part_load [--csv|--sensitivity|--knots|--modulation|--road|--pull|--shaft] PACK_OR_CAR_JSON...
//!   part_load --balance TURBO_CAR   (stdin: rpm initial_pedal history_ticks pedals... at 720 Hz)
//!   part_load --pressure CAR_JSON   (stdin: rpm pedal plate, fractions, one observation per line)
//! An RSF folder or zip needs its install or RBR_RSF for class and year.
//!
//! No flag prints tables to read. `--csv` and `--sensitivity` (the same car with its assumptions moved) go to files that
//! `harness/part_load.py` sums up and `harness/rally_wot.py pedal --model` reads. `--knots` recalibrates on the curve
//! sampled differently, `--modulation` works the pedal, `--road` and `--pull` hold and roll the car in gear, `--shaft`
//! follows a turbo's shaft through a lift, `--balance` prints where the torque of each step goes, `--pressure` compares the
//! manifold from the pedal with the manifold from the measured plate (`harness/gt86_pressure.py`).
#[path = "part_load/balance.rs"]
mod balance;
#[path = "common/engine_car.rs"]
mod engine_car;
#[path = "part_load/knots.rs"]
mod knots;
#[path = "part_load/modulation.rs"]
mod modulation;

use rbr_engine::{
    bench::{self, DT},
    realistic::Realistic,
    Inputs, Model,
};
use rerbr_car_physics::driveline::Driveline;
use std::path::Path;

const PEDALS: [f32; 5] = [0.0, 0.15, 0.3, 0.5, 1.0];

// Use the same rolling conditions for the fixed-speed holds and free revs. Leave launch control disarmed.
fn inputs(speed: f32, throttle: f32) -> Inputs {
    bench::inputs(speed.into(), throttle.into(), [15.; 4], 15.)
}

/// NGP's torque at the speed and throttle: the curve times the throttle plus the closed-pedal braking line, over 1.05.
fn ngp(d: &Driveline, speed: f32, throttle: f32) -> f32 {
    let braking = speed.min(d.rev_limit_rad_s) / d.rev_limit_rad_s * -d.engine_params.brake_coefficient * d.peak_torque;
    ((1.0 - throttle) * braking + d.torque_at(speed) * throttle) / 1.05
}

/// Average the window so a single cut firing cannot stand for a whole hold.
fn hold(engine: &mut dyn Model, speed: f32, pedal: f32, seconds: f32) -> f64 {
    let n = (seconds / DT).round() as usize;
    let input = inputs(speed, pedal);
    (0..n).map(|_| f64::from(engine.torque(&input))).sum::<f64>() / n as f64
}

/// Torque over the final half second of a six-second hold.
fn held_torque(engine: &mut dyn Model, speed: f32, pedal: f32) -> f64 {
    hold(engine, speed, pedal, 5.5);
    hold(engine, speed, pedal, 0.5)
}

/// Compare two predictions of MAP/barometric pressure for a single electronic throttle.
/// With plate position measured, bypass the pedal map and do not add idle air a second time.
/// A turbo would also need the wastegate command to isolate the throttle this way.
fn pressure(d: &Driveline) -> Result<(), String> {
    use rbr_engine::class::{Actuation, Intake};
    use rbr_engine::{calibrate, gas::P_REF};

    let engine = Realistic::new(&d.engine_params);
    let s = engine.spec();
    if s.turbo.is_some() || s.class.actuation != Actuation::Dbw || s.class.intake != Intake::Single {
        return Err("pressure comparison needs a naturally aspirated engine with one electronic throttle".into());
    }
    let mut direct = s.clone();
    direct.class.actuation = Actuation::Cable;
    direct.idle_air = 0.;
    direct.overrun_air = 0.;
    for line in std::io::stdin().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let values =
            line.split_whitespace().map(str::parse::<f64>).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        let &[rpm, pedal, plate] = values.as_slice() else { return Err("expected rpm pedal plate".into()) };
        if !(s.rpm_idle..s.rpm_limit).contains(&rpm) || ![pedal, plate].iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err(format!("outside engine or throttle range: {line}"));
        }
        let predict = |spec, input| calibrate::part(spec, rpm, input).0.p_im / P_REF;
        println!("{} {}", predict(s, pedal), predict(&direct, plate));
    }
    Ok(())
}

fn speeds(engine: &Realistic) -> impl Iterator<Item = (u32, f32)> {
    let (idle, limit) = (engine.spec().rpm_idle, engine.spec().rpm_limit);
    (2000..=8000)
        .step_by(500)
        .filter(move |&rpm| f64::from(rpm) > idle && f64::from(rpm) <= limit - 250.)
        .map(|rpm| (rpm, rpm as f32 * std::f32::consts::TAU / 60.))
}

fn closed_engine(engine: &Realistic, speed: f32) -> Realistic {
    let mut closed = engine.clone();
    hold(&mut closed, speed, 0., 6.);
    closed
}

fn lift(mut closed: Realistic, speed: f32, seconds: f32) -> Realistic {
    hold(&mut closed, speed, 1., 6.);
    hold(&mut closed, speed, 0., seconds);
    closed
}

/// Separate a calibration input from a control threshold. For the former refit the engine.
/// For the latter keep that car's original calibration, disabling anti-lag before the pull.
fn sensitivity(d: &Driveline) {
    let p = &d.engine_params;
    let name = p.car.folder.replace('"', r#""""#);
    let engine = Realistic::new(p);
    let mut trimmed = p.clone();
    trimmed.torque_knots.retain(|&(n, t)| n <= p.rev_limit || t != 0.);
    let zeros = p.torque_knots.len() - trimmed.torque_knots.len();
    let refit = Realistic::new(&trimmed);
    // Retaining the first zero above the limit preserves interpolation throughout the usable range.
    let mut one = p.clone();
    if let Some(&(first, _)) = p.torque_knots.iter().find(|&&(n, t)| n > p.rev_limit && t == 0.) {
        one.torque_knots.retain(|&(n, t)| n <= first || t != 0.);
    }
    let keep_first = Realistic::new(&one);
    let first_area = keep_first.calibration().turbine_area * 1e6;
    let area = engine.calibration().turbine_area * 1e6;
    let new_area = refit.calibration().turbine_area * 1e6;
    for (rpm, speed) in speeds(&engine) {
        let closed = closed_engine(&engine, speed);
        let other = closed_engine(&refit, speed);
        let torques = |m: &Realistic| [0.3, 1.].map(|pedal| held_torque(&mut m.clone(), speed, pedal));
        let [part, full] = torques(&closed);
        let [new_part, new_full] = torques(&other);
        let [first_part, first_full] = torques(&closed_engine(&keep_first, speed));
        let mut off = closed.clone();
        off.spec_mut().class.anti_lag = false;
        let lifted = lift(closed, speed, 0.5);
        let active = lifted.telemetry().anti_lag;
        let pickup = |m: Realistic| [0.0999, 0.1001].map(|pedal| hold(&mut m.clone(), speed, pedal, 0.2));
        let [low, high] = pickup(lifted);
        let [off_low, off_high] = pickup(lift(off, speed, 0.5));
        println!("\"{name}\",{rpm},{zeros},{area:.2},{new_area:.2},{part:.3},{new_part:.3},{full:.3},{new_full:.3},{active},{low:.3},{high:.3},{off_low:.3},{off_high:.3},{first_area:.2},{first_part:.3},{first_full:.3}");
    }
}

fn survey(d: &Driveline) {
    let p = &d.engine_params;
    let engine = Realistic::new(p);
    let s = engine.spec();
    let c = s.class;
    let group = p.car.group.as_deref().unwrap_or("").replace('"', r#""""#);
    let name = p.car.folder.replace('"', r#""""#);
    let year = p.car.year.map(|y| y.to_string()).unwrap_or_default();
    let turbo = p.turbo;
    let bores = |count: u32, bore: f64| f64::from(count) * std::f64::consts::FRAC_PI_4 * bore * bore;
    let inlet = match (&p.cable_throttle, p.runner_throttle_bore, p.electronic_throttle_bore) {
        (Some(body), ..) => body.area(),
        (_, Some(bore), _) => bores(c.cylinders, bore),
        (.., Some(bore)) => bores(1, bore),
        _ => f64::from(p.inlet_area),
    } * 1e6;
    let cda = s.cda * 1e6;
    let (act, intake, als) = (c.actuation, c.intake, c.anti_lag);
    for (rpm, speed) in speeds(&engine) {
        let closed = closed_engine(&engine, speed);
        let lifted = lift(closed.clone(), speed, 0.5);
        let armed = lifted.telemetry().anti_lag;
        for percent in [0, 5, 9, 10, 15, 20, 25, 30, 35, 40, 50, 60, 70, 80, 90, 100] {
            let pedal = percent as f32 / 100.;
            let mut up = closed.clone();
            let held = held_torque(&mut up, speed, pedal);
            let telemetry = up.telemetry();
            let plate = telemetry.plate;
            let map = telemetry.manifold_pressure / 1000.;
            let mut pickup = lifted.clone();
            let early = hold(&mut pickup, speed, pedal, 0.2);
            let later = hold(&mut pickup, speed, pedal, 0.8);
            let first = 0.2 * early + 0.8 * later;
            hold(&mut pickup, speed, pedal, 4.5);
            let after = hold(&mut pickup, speed, pedal, 0.5);
            println!("\"{name}\",\"{group}\",{year},{turbo},{act:?},{intake:?},{als},{inlet:.1},{cda:.1},{rpm},{percent},{plate:.5},{map:.2},{held:.3},{armed},{early:.3},{first:.3},{after:.3}");
        }
    }
}

fn steady(name: &str, d: &Driveline, speed: f32, throttle: f32) -> f32 {
    let Some(mut m) = rbr_engine::model(name, &d.engine_params).unwrap() else { return ngp(d, speed, throttle) };
    hold(&mut *m, speed, 0., 6.);
    held_torque(&mut *m, speed, throttle) as f32
}

/// (time to 90 % and 50 % of the limit, the speed at 0.25 s and 0.4 s) of the free engine from the limit.
fn decay(name: &str, d: &Driveline, throttle: f32) -> [f32; 4] {
    let mut model = rbr_engine::model(name, &d.engine_params).unwrap();
    let mut speed = d.rev_limit_rad_s * 0.99;
    // Warm the model at the limit first (a turbo's boost, the cut state), then free it.
    for _ in 0..(3.0 / DT) as usize {
        if let Some(m) = model.as_mut() {
            m.torque(&inputs(speed, throttle));
        }
    }
    let (mut t90, mut t50, mut at25, mut at40) = (f32::NAN, f32::NAN, 0.0, 0.0);
    for i in 1..=(3.0 / DT) as usize {
        let torque = match model.as_mut() {
            Some(m) => m.torque(&inputs(speed, throttle)),
            None => ngp(d, speed, throttle),
        };
        speed = (speed + torque / d.engine_inertia * DT).max(0.0);
        let t = i as f32 * DT;
        if t90.is_nan() && speed < 0.9 * d.rev_limit_rad_s {
            t90 = t;
        }
        if t50.is_nan() && speed < 0.5 * d.rev_limit_rad_s {
            t50 = t;
        }
        if i == (0.25 / DT) as usize {
            at25 = speed;
        }
        if i == (0.4 / DT) as usize {
            at40 = speed;
        }
    }
    [t90, t50, at25, at40]
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1).peekable();
    let flag = args.next_if(|a| a.starts_with("--"));
    let mode = flag.as_deref();
    let usage = "usage: part_load [--csv|--sensitivity|--knots|--modulation|--road|--pull|--shaft] PACK_OR_CAR_JSON... or part_load --pressure CAR_JSON or part_load --balance TURBO_CAR";
    if args.peek().is_none() {
        return Err(usage.into());
    }
    match mode {
        Some("--shaft") => println!("{}", balance::SHAFT_HEADER),
        Some("--road") => println!("{}", modulation::ROAD_HEADER),
        Some("--pull") => println!("{}", modulation::PULL_HEADER),
        Some("--modulation") => println!("{}", modulation::HEADER),
        Some("--knots") => println!("{}", knots::HEADER),
        Some("--sensitivity") => println!("car,rpm,zeros_removed,turbine_mm2,refit_mm2,part30_nm,refit30_nm,full_nm,refit_full_nm,als_at_pickup,below_nm,above_nm,off_below_nm,off_above_nm,keep_first_mm2,keep_first30_nm,keep_first_full_nm"),
        Some("--csv") => println!("car,group,year,turbo,actuation,intake,als,inlet_mm2,cda_mm2,rpm,pedal_pct,plate,map_kpa,held_nm,als_at_pickup,first_200ms_nm,first_second_nm,after_lift_nm"),
        Some("--pressure" | "--balance") if args.len() == 1 => (),
        None => (),
        _ => return Err(usage.into()),
    }
    for dir in args {
        let car = engine_car::read(Path::new(&dir))?;
        if mode == Some("--pull") {
            modulation::pull(&car)?;
            continue;
        }
        if mode == Some("--road") {
            modulation::road(&car)?;
            continue;
        }
        let name = &car.name;
        let core = car.resolve(car.variant_for("gravel"), car.default_setup_for("gravel"))?;
        let d = Driveline::build(&core)?;
        match mode {
            Some("--shaft") => balance::shaft(&d)?,
            Some("--modulation") => modulation::survey(&d),
            Some("--knots") => knots::survey(&d)?,
            Some("--balance") => return balance::survey(&d),
            Some("--pressure") => return pressure(&d),
            Some("--sensitivity") => sensitivity(&d),
            Some("--csv") => survey(&d),
            _ => report(name, &core, &d),
        }
    }
    Ok(())
}

fn report(name: &str, core: &rbr_car_spec::car::Car, d: &Driveline) {
    let rpm = |r: f32| r * std::f32::consts::TAU / 60.0;
    let limit_rpm = d.rev_limit_rad_s * 60.0 / std::f32::consts::TAU;
    let v_d = core.engine.displacement.unwrap_or(0.0);
    println!(
            "== {name}: peak {:.0} N.m, limit {:.0} rpm, idle {:.0} rpm, inertia {:.3}, brake coeff {:.2}, turbo {}, displacement {:.2} L, peak power {:.0} kW",
            d.peak_torque,
            limit_rpm,
            d.idle_rad_s * 60.0 / std::f32::consts::TAU,
            d.engine_inertia,
            d.engine_params.brake_coefficient,
            d.engine_params.turbo,
            v_d * 1e3,
            d.peak_power() / 1e3
        );
    let mut rpms: Vec<f32> = (2..=12).map(|k| k as f32 * 500.0).filter(|r| *r < limit_rpm - 100.0).collect();
    rpms.push(limit_rpm - 100.0);
    for model in ["realistic", "curve", "ngp"] {
        println!("-- net torque N.m, {model} (rows rpm, columns pedal {PEDALS:?}); BMEP bar in ()");
        for r in &rpms {
            let mut row = format!("{r:6.0}");
            for p in PEDALS {
                let t = steady(model, d, rpm(*r), p);
                let bmep = if v_d > 0.0 { t as f64 * 4.0 * std::f64::consts::PI / v_d / 1e5 } else { 0.0 };
                row += &format!("  {t:7.1} ({bmep:5.2})");
            }
            println!("{row}");
        }
    }
    let m = Realistic::new(&d.engine_params);
    println!("-- realistic: {:?}, plate lift / manifold kPa at pedal 0.15, 0.3, 0.5", m.spec().class);
    for r in &rpms {
        let mut row = format!("{r:6.0}");
        for p in [0.15, 0.3, 0.5] {
            let mut run = m.clone();
            hold(&mut run, rpm(*r), 0., 6.);
            held_torque(&mut run, rpm(*r), p);
            let t = run.telemetry();
            row += &format!("  {:5.3} / {:6.1}", t.plate, t.manifold_pressure / 1e3);
        }
        println!("{row}");
    }
    println!(
        "-- free-rev decay from the limit, clutch open: t(0.9 limit) s, t(0.5 limit) s, rad/s at 0.25 s, at 0.4 s"
    );
    for model in ["realistic", "curve", "ngp"] {
        for p in [0.0, 0.15] {
            let r = decay(model, d, p);
            println!("{model:10} pedal {p:4.2}: {:6.3} {:6.3} {:7.1} {:7.1}", r[0], r[1], r[2], r[3]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_engine::class::Actuation;
    use std::fs;

    #[test]
    fn a_pack_bench_does_not_lose_the_electronic_throttle_or_measure_the_launch_cut() {
        let root = std::env::temp_dir().join(format!("part-load-{}", std::process::id()));
        let cache = root.join("rsfdata/cache");
        let pack = root.join("rsfdata/cars/race");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&pack).unwrap();
        fs::write(cache.join("cars.json"), r#"[{"id":"7","path":"race","base_group_id":"3","carmodel_id":"1"}]"#)
            .unwrap();
        fs::write(cache.join("cargroups.json"), r#"[{"id":"3","name":"WRC 2.0"}]"#).unwrap();
        fs::write(cache.join("cars_data.json"), r#"[{"car_id":"7","year":"2006"}]"#).unwrap();
        fs::write(cache.join("carmodels.json"), "[]").unwrap();
        let car = engine_car::read(&pack).unwrap();
        fs::remove_dir_all(root).unwrap();
        let mut p = rbr_engine::samples::turbo();
        p.car = rbr_engine::Car { folder: car.name, group: car.group, year: car.year, ..Default::default() };
        let mut engine = Realistic::new(&p);
        assert_eq!(p.car.year, Some(2006));
        assert_eq!(engine.spec().class.actuation, Actuation::Dbw);
        assert!(engine.spec().class.anti_lag);
        let speed = p.rev_limit * 0.8;
        let rolling = held_torque(&mut engine, speed, 1.);
        let stationary = bench::standing(engine, 6000., 0.15, 1., true);
        assert!(rolling > 0.5 * f64::from(p.max_torque));
        assert!(stationary.last().unwrap().rpm < 5500.);
    }
}
