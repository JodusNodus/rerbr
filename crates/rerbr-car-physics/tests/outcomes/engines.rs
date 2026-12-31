//! What the engine model makes of its four samples (`rbr_engine::samples`): how much a pedal gives, how it comes back
//! after a lift, and its pressures, braking and heat beside road engines'.
//!
//! What the real ranges in `data/physics-outcomes.csv` leave out. EPA's maps (`rbr_engine::engine` lists the engines) are
//! warm road engines at a fixed speed, up to 5000-5760 rpm. The Chevrolet's sheet of a motored engine is not used: it does
//! not say where the throttle stood. Road turbos are the wrong yardstick at 100 kPa, where they phase their cams for
//! economy and make 7.6-11.0 bar: a rally turbo there is a balance of a C3 R5's logged boost, the makers' torque and the
//! filling, not a bench point. With little overlap EPA's own engines make 10.7-11.3 bar per bar. An engine without a fuel cut
//! still burns some fuel on a shut pedal, so the 1978 sample stands beside a car on Webers, its driveline's drag included.
//! The shares of the full torque by pedal have no range: benches measure them by the plate and no source says how a rally
//! car's pedal moves it. One plate half open gave 96 % of the full torque on a Mitsubishi 1.5 at 2500 rpm (Khalaf et al.,
//! journal.ump.edu.my/ijame, fig. 2b), a quarter open 74 % on a Honda at 2800 (Yontar & Doğu, S0016236118310019).
use rbr_engine::class::Idle;
use rbr_engine::engine::{step, Out, Spec, State, Step, RPM};
use rbr_engine::gas::{AFR, LAMBDA, LHV};
use rbr_engine::realistic::Realistic;
use rbr_engine::{bench, calibrate, samples};
use rerbr_car_tests::outcomes::{row, Row};
use std::f64::consts::PI;

/// Mean effective pressure of a torque, bar.
fn bar(spec: &Spec, torque: f64) -> f64 {
    torque * 4.0 * PI / spec.geometry.v_d / 1e5
}

/// The pedal at which `f`, rising with it, crosses 0.
fn pedal_where(f: impl Fn(f64) -> f64) -> f64 {
    let half = |(low, high): (f64, f64), _| {
        let mid = 0.5 * (low + high);
        if f(mid) < 0.0 {
            (mid, high)
        } else {
            (low, mid)
        }
    };
    (0..30).fold((0.0, 1.0), half).1
}

/// The shut pedal's pull at `rpm` on a coast down from 300 rpm under the limit, which sets off the fuel cut: bar.
fn coasting(spec: &Spec, rpm: f64) -> f64 {
    let mut s = State::new();
    calibrate::steady(spec, &mut s, spec.rpm_limit - 300.0, 0.0);
    bar(spec, calibrate::steady(spec, &mut s, rpm, 0.0).torque)
}

/// What it takes to turn the engine over at full pedal without fuel, bar.
fn motored(spec: &Spec, rpm: f64) -> f64 {
    let x = Step { stalled: true, ..Step::at(rpm / RPM, 1.0, calibrate::DT) };
    let mut s = State::new();
    let runs = (0..(3.0 / calibrate::DT) as usize).map(|_| step(spec, &mut s, &x).torque);
    -bar(spec, runs.last().unwrap())
}

/// Seconds at `rpm` from the pedal for 5 bar to 90 % of the full pedal's torque.
fn spool(spec: &Spec, rpm: f64) -> f64 {
    let pedal = pedal_where(|x| bar(spec, calibrate::part(spec, rpm, x).1.torque) - 5.0);
    let (mut s, full) = (calibrate::part(spec, rpm, pedal).0, calibrate::wot(spec, rpm).1.torque);
    let x = Step::at(rpm / RPM, 1.0, calibrate::DT);
    let steps = (1..=(5.0 / calibrate::DT) as usize).find(|_| step(spec, &mut s, &x).torque >= 0.9 * full);
    steps.map_or(f64::NAN, |i| i as f64 * calibrate::DT)
}

/// What a C3 R5's log shows of its turbo alone (`feup-2020-citroen-c3-r5-dynamics`, figs. 42 and 43), driven again: the
/// share of its full speed it keeps 0.5 and 1 s after anti-lag is switched off with the plate a sixth open; and the
/// seconds from 43 to 92 % of it on an open plate, the engine running up from 3000 rpm as logged.
fn turbo_alone(spec: &Spec) -> ([f64; 2], f64) {
    let mut spec = spec.clone();
    spec.class.anti_lag = false;
    let (mut s, _) = calibrate::wot(&spec, 4300.0);
    let full = s.omega_t;
    let left = [0.5, 0.5].map(|more| {
        calibrate::settle(&spec, &mut s, 4000.0, 0.16, more);
        s.omega_t / full
    });
    let mut s = calibrate::part(&spec, 3000.0, 0.16).0;
    (s.omega_t, s.p_im, s.p_boost) = (0.43 * full, 1.055e5, 1.208e5);
    let steps = (1..=(5.0 / calibrate::DT) as usize).find(|i| {
        let t = *i as f64 * calibrate::DT;
        let rpm = (3000.0 + 600.0 * t + 900.0 * t * t).min(5000.0);
        step(&spec, &mut s, &Step::at(rpm / RPM, 1.0, calibrate::DT));
        s.omega_t >= 0.92 * full
    });
    (left, steps.map_or(f64::NAN, |i| i as f64 * calibrate::DT))
}

/// The manifold's pressure at `rpm` a second after a lift from full pedal over a quarter of a second, a driver's: bar.
fn off_the_pedal(spec: &Spec, rpm: f64) -> f64 {
    let (mut s, _) = calibrate::wot(spec, rpm);
    for i in 0..(1.0 / calibrate::DT) as usize {
        let pedal = (1.0 - i as f64 * calibrate::DT / 0.25).max(0.0);
        step(spec, &mut s, &Step::at(rpm / RPM, pedal, calibrate::DT));
    }
    s.p_im / 1e5
}

/// `spools`: the engine speed at which a turbo first makes boost to wait for.
fn sample(name: &str, m: &Realistic, spools: Option<u32>) -> Vec<Row> {
    let spec = m.spec();
    let kpa = |rpm, pedal| calibrate::part(spec, rpm, pedal).0.p_im / 1e3;
    let unloaded = pedal_where(|x| calibrate::part(spec, 2500.0, x).1.torque);
    // The highest pressure a naturally aspirated engine reaches with some throttle left, and the air's own for a turbo.
    let filled = if spools.is_some() { 100.0 } else { 90.0 };
    let at = |rpm, aim| bar(spec, calibrate::part(spec, rpm, pedal_where(|x| kpa(rpm, x) - aim)).1.torque);
    let power = |knot: &&(f64, f64, f64)| knot.0 * knot.2;
    let rated = m.calibration().wot.iter().max_by(|a, b| power(a).total_cmp(&power(b))).expect("the knots").0;
    let (hot, full) = calibrate::wot(spec, rated);
    let is = |what: String, values: &[f64]| {
        row(format!("{name}: {what}"), values.iter().map(|v| *v as f32).collect::<Vec<_>>())
    };
    let share = |rpm| {
        let what = format!("{name}: share of the full torque with 0.2; 0.4; 0.6 of the pedal at {rpm} rpm");
        row(what, bench::shares(m, f64::from(rpm), [0.2, 0.4, 0.6]))
    };
    // Without a fuel cut a shut pedal still burns some, and the one engine measured so lifts no lower than 2365 rpm.
    let slow = if spec.class.idle == Idle::Stop { 2500 } else { 2000 };
    let mut rows = vec![
        share(2500),
        share(5000),
        is(
            format!("bar with the pedal shut at {slow}; 4000 rpm"),
            &[coasting(spec, slow.into()), coasting(spec, 4000.0)],
        ),
        is("bar with the pedal shut at 5000 rpm".into(), &[coasting(spec, 5000.0)]),
        is(
            "kPa in the manifold idling; pulling nothing at 2500 rpm".into(),
            &[kpa(spec.rpm_idle, 0.0), kpa(2500.0, unloaded)],
        ),
        is(format!("bar at 2500 rpm with {filled} kPa in the manifold"), &[at(2500.0, filled)]),
        is("share of the fuel's energy on the pistons at 4000 rpm".into(), &[spec.k.at(4000.0) * AFR * LAMBDA / LHV]),
    ];
    if let Some(rpm) = spools {
        let lifted = bench::lifted(m, 5000.0);
        let lost = [0.4, 2.0, 8.0].map(|seconds| bench::pickup(&lifted, 5000.0, seconds).0);
        let celsius = |s: State| s.t_em - 273.15;
        let (left, up) = turbo_alone(spec);
        let laden = pedal_where(|x| bar(spec, calibrate::part(spec, 2500.0, x).1.torque) - 13.0);
        rows.extend([
            is("N m lost opening the pedal to 0.4 in 0.4; 2; 8 s after a lift at 5000 rpm".into(), &lost),
            is(format!("s from 5 bar to 90 % of the full torque at {rpm} rpm"), &[spool(spec, rpm.into())]),
            is("share of the turbo's speed left 0.5; 1 s after anti-lag is switched off".into(), &left),
            is("s flat out from 3000 rpm for the turbo to go from 43 to 92 % of its speed".into(), &[up]),
            is(
                "bar in the manifold 1 s after a lift at 4000; 5000 rpm".into(),
                &[off_the_pedal(spec, 4000.0), off_the_pedal(spec, 5000.0)],
            ),
            is(
                "C in the exhaust idling; at the most power".into(),
                &[celsius(calibrate::part(spec, spec.rpm_idle, 0.0).0), celsius(hot)],
            ),
            is("C in the exhaust at 13 bar at 2500 rpm".into(), &[celsius(calibrate::part(spec, 2500.0, laden).0)]),
            is("bar at 1500 rpm with 100 kPa in the manifold".into(), &[at(1500.0, 100.0)]),
            is(
                "torque at 2500 rpm with 50 kPa in the manifold over 100 kPa's".into(),
                &[at(2500.0, 50.0) / at(2500.0, 100.0)],
            ),
        ]);
    } else {
        rows.push(is(
            "bar to turn it over at full pedal at 4000 rpm; 6000 over 2000 rpm".into(),
            &[motored(spec, 4000.0), motored(spec, 6000.0) / motored(spec, 2000.0)],
        ));
        let reaching = |o: &Out| o.torque / (o.torque + o.friction + o.pumping);
        rows.push(is(
            "share of the pistons' work at the crank at full pedal at 2000 rpm; at the most power".into(),
            &[reaching(&calibrate::wot(spec, 2000.0).1), reaching(&full)],
        ));
        let idling = calibrate::part(spec, spec.rpm_idle, 0.0).1;
        rows.push(is("air at the most power over the air idling".into(), &[full.w_cyl / idling.w_cyl]));
    }
    rows
}

pub fn measure() -> Vec<Row> {
    let names = [
        ("na", "a 2012 1.6 engine", None),
        ("turbo", "a 2023 1.6 turbo engine", Some(3000)),
        ("old", "a 1978 2.0 engine", None),
        ("cable_turbo", "a 1993 2.0 turbo engine", Some(3000)),
    ];
    std::thread::scope(|s| {
        let runs = names.map(|(key, name, spools)| {
            let params = samples::all().into_iter().find(|(n, _)| *n == key).expect("a sample").1;
            s.spawn(move || sample(name, &Realistic::new(&params), spools))
        });
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    })
}
