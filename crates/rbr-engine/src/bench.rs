//! A test bench for the tests and `examples/curves.rs`: the model at a fixed speed (a dyno), or free in neutral
//! with the car's inertia, integrated as the drivetrain takes the model's torque (ω += T/I·dt, `notes/engine-model.md`).

use crate::calibrate;
use crate::engine::RPM;
use crate::realistic::Realistic;
use crate::{Inputs, Model};

/// NGP's step, s.
pub const DT: f32 = 1.0 / 720.0;
/// A fixed-speed run holds its speed with the wheels turning and the body moving: no start mode. Settings of the bench.
const ROLLING_WHEELS: [f64; 4] = [100.0; 4];
const ROLLING_BODY: f64 = 100.0;

/// One bench sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct Row {
    pub time: f64,
    pub rpm: f64,
    pub pedal: f64,
    pub torque: f64,
    pub manifold: f64,
    pub boost: f64,
    pub turbo: f64,
    pub plate: f64,
    pub cut: f64,
    pub anti_lag: bool,
}

/// The reference air, warm oil, an intact engine at `omega` with the pedal at `pedal`, the wheels at `wheels`
/// and the body at `body`.
pub fn inputs(omega: f64, pedal: f64, wheels: [f64; 4], body: f64) -> Inputs {
    Inputs {
        dt: DT,
        speed: omega as f32,
        throttle: pedal as f32,
        damage: 1.0,
        pressure: 101_325.0,
        temperature: 293.15,
        engine_temperature: 363.0,
        wheels: wheels.map(|w| w as f32),
        body_speed: body as f32,
        ..Default::default()
    }
}

fn row(m: &Realistic, time: f64, omega: f64, pedal: f64, torque: f64) -> Row {
    let t = m.telemetry();
    Row {
        time,
        rpm: omega * RPM,
        pedal,
        torque,
        manifold: f64::from(t.manifold_pressure),
        boost: f64::from(t.boost_pressure),
        turbo: f64::from(t.turbo_speed),
        plate: f64::from(t.plate),
        cut: f64::from(t.cut),
        anti_lag: t.anti_lag,
    }
}

/// Runs the pedal program `pedal(t)` for `seconds`: at a fixed `rpm` when `inertia` is `None`, else free from
/// `rpm` with that inertia (kg·m²) and `dip` rpm taken off at `dip_at` s. One row per step.
pub fn run(
    m: &mut Realistic,
    rpm: f64,
    inertia: Option<f64>,
    seconds: f64,
    pedal: impl Fn(f64) -> f64,
    dip: Option<(f64, f64)>,
) -> Vec<Row> {
    run_with(m, rpm, inertia, seconds, pedal, dip, (ROLLING_WHEELS, ROLLING_BODY))
}

/// A standing start at full pedal from `rpm` with `inertia` for `seconds`, wheels stopped and body at rest.
/// Only `start` arms launch control on cars that have it. One row per step.
pub fn standing(mut m: Realistic, rpm: f64, inertia: f64, seconds: f64, start: bool) -> Vec<Row> {
    m.set_launch_armed(start);
    run_with(&mut m, rpm, Some(inertia), seconds, |_| 1.0, None, ([0.0; 4], 0.0))
}

fn run_with(
    m: &mut Realistic,
    rpm: f64,
    inertia: Option<f64>,
    seconds: f64,
    pedal: impl Fn(f64) -> f64,
    dip: Option<(f64, f64)>,
    signal: ([f64; 4], f64),
) -> Vec<Row> {
    let mut omega = rpm / RPM;
    let steps = (seconds / f64::from(DT)).round() as usize;
    let mut rows = Vec::with_capacity(steps);
    for i in 0..steps {
        let time = i as f64 * f64::from(DT);
        if let Some((at, by)) = dip {
            if i == (at / f64::from(DT)).round() as usize {
                omega -= by / RPM;
            }
        }
        let p = pedal(time);
        let torque = f64::from(m.torque(&inputs(omega, p, signal.0, signal.1)));
        rows.push(row(m, time, omega, p, torque));
        if let Some(j) = inertia {
            omega = (omega + torque / j * f64::from(DT)).max(0.0);
        }
    }
    rows
}

/// The torque each pedal holds at `rpm`, as a share of the full pedal's.
pub fn shares<const N: usize>(m: &Realistic, rpm: f64, pedals: [f64; N]) -> [f32; N] {
    let full = calibrate::wot(m.spec(), rpm).1.torque;
    pedals.map(|pedal| (calibrate::part(m.spec(), rpm, pedal).1.torque / full) as f32)
}

/// The engine 0.3 s after its pedal shut at a fixed `rpm`, from 3 s at full.
pub fn lifted(m: &Realistic, rpm: f64) -> Realistic {
    let mut m = m.clone();
    run(&mut m, rpm, None, 3.3, |t| if t < 3.0 { 1.0 } else { 0.0 }, None);
    m
}

/// The pedal opened evenly to 0.4 over `seconds` on a [`lifted`] engine: the most torque lost on the way up, and the most
/// reached, N·m over 50 ms, which holds several firings, cut ones among them.
pub fn pickup(lifted: &Realistic, rpm: f64, seconds: f64) -> (f64, f64) {
    let rows = run(&mut lifted.clone(), rpm, None, seconds, |t| 0.4 * t / seconds, None);
    let means = rows.chunks_exact(36).map(|w| w.iter().map(|r| r.torque).sum::<f64>() / w.len() as f64);
    means.fold((0.0, f64::NEG_INFINITY), |(lost, most), mean| (f64::max(lost, most - mean), most.max(mean)))
}
