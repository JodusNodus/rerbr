//! The realistic model on the synthetic samples (no game data): the calibration's identity, braking, idle, limiter,
//! overrun cut, spool, anti-lag, determinism and odd inputs.

use rbr_engine::bench::{self, inputs, Row};
use rbr_engine::calibrate;
use rbr_engine::class::{Actuation, Idle};
use rbr_engine::engine::RPM;
use rbr_engine::realistic::Realistic;
use rbr_engine::{samples, Inputs, Launch, Model, Params};
use std::sync::OnceLock;

/// Every sample calibrated once.
fn models() -> &'static [(&'static str, Params, Realistic)] {
    static MODELS: OnceLock<Vec<(&'static str, Params, Realistic)>> = OnceLock::new();
    MODELS.get_or_init(|| {
        samples::all()
            .into_iter()
            .map(|(n, p)| {
                let m = Realistic::new(&p);
                (n, p, m)
            })
            .collect()
    })
}

/// A model's steady torque at the pedal's tenths, 0 to 10, by rpm.
type Pedals = Vec<(f64, [f64; 11])>;

/// Every sample with its [`Pedals`] each 250 rpm from 1000 rpm (or idle, if lower) to the limit, run once.
fn part_torques() -> impl Iterator<Item = (&'static (&'static str, Params, Realistic), &'static Pedals)> {
    static TORQUES: OnceLock<Vec<Pedals>> = OnceLock::new();
    let run = |(_, p, m): &(&str, Params, Realistic)| {
        let from = first(p).min(1000.0);
        (0..)
            .map(|i| from + 250.0 * f64::from(i))
            .take_while(|&n| n <= rpm(p.rev_limit))
            .map(|n| (n, std::array::from_fn(|k| calibrate::part(m.spec(), n, k as f64 / 10.0).1.torque)))
            .collect()
    };
    let torques = TORQUES.get_or_init(|| {
        std::thread::scope(|s| {
            let runs: Vec<_> = models().iter().map(|m| s.spawn(move || run(m))).collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        })
    });
    models().iter().zip(torques)
}

/// The first whole 250 rpm from idle up.
fn first(p: &Params) -> f64 {
    (rpm(p.idle_speed) / 250.0).ceil() * 250.0
}

fn rpm(w: f32) -> f64 {
    f64::from(w) * RPM
}

/// The table's torque at `n` rpm, N·m.
fn table(p: &Params, n: f64) -> f64 {
    let knots = p.torque_knots.iter().map(|&(w, q)| (rpm(w), f64::from(q * p.max_torque))).collect();
    rbr_engine::curve::Curve(knots).at(n)
}

/// At constant pressure, the positive-ignition dyno correction (80/1269/EEC §6.4.1) implies about 3% more
/// brake power at 15 °C than at 30 °C. Allow for different pumping and friction losses at the two speeds.
#[test]
fn cold_air_does_not_give_a_naturally_aspirated_engine_the_full_density_gain() {
    for car in [samples::old(), samples::na()] {
        let engine = Realistic::new(&car);
        for rpm in [4500., 7000.] {
            let torque = |temperature, pressure| {
                let mut m = engine.clone();
                let mut input = inputs(rpm / RPM, 1., [15.; 4], 15.);
                input.temperature = temperature;
                input.pressure = pressure;
                for _ in 0..720 {
                    m.torque(&input);
                }
                m.torque(&input)
            };
            let cold = torque(288.15, 101325.);
            let warm = torque(303.15, 101325.);
            let gain = cold / warm - 1.;
            assert!((0.02..0.045).contains(&gain), "{rpm} rpm, gain {gain}");
            assert!(torque(288.15, 90000.) < warm, "lower pressure still costs more than the cold adds");
        }
    }
}

/// The table is an upper bound everywhere (every 250 rpm and at the knots) and met at every knot except a turbo's
/// held ones, where the turbo cannot make the boost the table asks for. The rev limiter cuts from 200 rpm below
/// RPMLimit, so there the engine without it (the calibration's) meets the table.
#[test]
fn steady_wot_meets_the_table_on_boost_and_never_beats_it() {
    for (name, p, m) in models() {
        let held = &m.calibration().held;
        let cut = rpm(p.rev_limit) - rbr_engine::ecu::LIMITER_RANGE;
        let is_held = |n: f64| held.iter().any(|h| (h.0 - n).abs() < 1.0);
        for &(n, want, got) in m.calibration().wot.iter().filter(|k| k.0 >= 150.0 && !is_held(k.0)) {
            assert!(
                (got - want).abs() <= 0.005 * want,
                "{name} {n:.0} rpm without the limiter: {got:.2} for {want:.2}"
            );
        }
        let last = p.torque_knots.iter().map(|k| rpm(k.0)).fold(0.0, f64::max);
        let mut points: Vec<f64> = (1..).map(|i| f64::from(i) * 250.0).take_while(|&n| n <= last).collect();
        points.extend(p.torque_knots.iter().map(|k| rpm(k.0)).filter(|&n| n >= 150.0));
        for n in points {
            let want = table(p, n);
            let got = calibrate::wot(m.spec(), n).1.torque;
            assert!(got <= want + 0.001 * want.abs(), "{name} {n:.0} rpm: {got:.2} over the table's {want:.2}");
            let knot = p.torque_knots.iter().any(|k| (rpm(k.0) - n).abs() < 1e-6);
            if knot && n <= cut && !is_held(n) {
                assert!((got - want).abs() <= 0.005 * want, "{name} {n:.0} rpm: {got:.2} for {want:.2}");
            }
        }
    }
}

#[test]
fn closed_throttle_at_the_limit_brakes_with_the_brake_coefficient() {
    for (name, p, m) in models() {
        let c = m.calibration();
        if c.friction_scale != c.friction_scale_raw {
            continue;
        }
        let got = calibrate::closed(m.spec(), rpm(p.rev_limit)).1.torque;
        let want = -f64::from(p.brake_coefficient * p.max_torque);
        assert!((got - want).abs() <= 0.005 * want.abs(), "{name}: {got:.2} for {want:.2}");
    }
}

fn settled(rows: &[Row], from: f64) -> (f64, f64) {
    rows.iter().filter(|r| r.time >= from).fold((f64::MAX, f64::MIN), |(lo, hi), r| (lo.min(r.rpm), hi.max(r.rpm)))
}

#[test]
fn it_idles_in_neutral_and_recovers_from_a_dip() {
    for (name, p, m) in models() {
        let idle = rpm(p.idle_speed);
        let band = if m.calibration().class.unwrap().idle == rbr_engine::class::Idle::Ecu { 50.0 } else { 150.0 };
        let mut m = m.clone();
        let rows = bench::run(&mut m, idle * 1.3, Some(f64::from(p.inertia)), 12.0, |_| 0.0, Some((6.0, 300.0)));
        let (lo, hi) = settled(&rows[..(6.0 * 720.0) as usize], 4.0);
        assert!(lo > idle - band && hi < idle + band, "{name}: idles at {lo:.0}..{hi:.0} for {idle:.0}");
        let (lo, hi) = settled(&rows, 10.0);
        assert!(lo > idle - band && hi < idle + band, "{name}: after the dip {lo:.0}..{hi:.0} for {idle:.0}");
    }
}

#[test]
fn the_limiter_holds_wot_in_neutral() {
    for (name, p, m) in models() {
        let limit = rpm(p.rev_limit);
        let mut m = m.clone();
        let rows = bench::run(&mut m, rpm(p.idle_speed), Some(f64::from(p.inertia)), 6.0, |_| 1.0, None);
        let (lo, hi) = settled(&rows, 4.0);
        assert!(lo > limit - 200.0 && hi < limit + 50.0, "{name}: {lo:.0}..{hi:.0} at a {limit:.0} limit");
    }
}

#[test]
fn the_overrun_cut_never_drives() {
    for (name, p, m) in models() {
        // Anti-lag keeps firing, and a fixed-stop car has no overrun cut: its idle circuit keeps fuelling.
        let class = m.calibration().class.unwrap();
        if class.anti_lag || class.idle == rbr_engine::class::Idle::Stop {
            continue;
        }
        let idle = rpm(p.idle_speed);
        let mut n = idle + 900.0;
        while n < rpm(p.rev_limit) {
            let mut m = m.clone();
            let rows = bench::run(&mut m, n, None, 3.0, |t| if t < 1.0 { 1.0 } else { 0.0 }, None);
            let worst = rows.iter().filter(|r| r.time >= 1.0).map(|r| r.torque).fold(f64::MIN, f64::max);
            assert!(worst <= 0.0, "{name} at {n:.0}: {worst:.1}");
            n += 500.0;
        }
    }
}

#[test]
fn part_throttle_never_beats_wot_and_a_closed_pedal_holds_idle() {
    for ((name, p, m), torques) in part_torques() {
        let t = calibrate::part(m.spec(), rpm(p.idle_speed), 0.0).1.torque;
        assert!(t.abs() < 1.0, "{name}: closed pedal at idle {t:.1}");
        // Up to the limiter's range: inside it the cut, not the pedal, sets the torque.
        let to = rpm(p.rev_limit) - rbr_engine::ecu::LIMITER_RANGE;
        for (n, row) in torques.iter().filter(|(n, _)| (1000.0..=to).contains(n) && n % 500.0 == 0.0) {
            let wot = row[10];
            for (k, t) in row.iter().enumerate() {
                assert!(*t <= wot + 1e-3 * wot.abs() + 0.1, "{name} {n:.0} rpm pedal {k}/10: {t:.1} over WOT {wot:.1}");
            }
        }
    }
}

fn dbw_turbos() -> impl Iterator<Item = &'static (&'static str, Params, Realistic)> {
    models().iter().filter(|(_, p, m)| is_dbw_turbo(p, m))
}

fn is_dbw_turbo(p: &Params, m: &Realistic) -> bool {
    p.turbo && m.calibration().class.unwrap().actuation == Actuation::Dbw
}

/// The electronic gate's aim follows the plate, so a part pedal has one steady state whichever way it is approached.
#[test]
fn a_dbw_turbo_part_pedal_is_the_same_from_closed_and_from_wot() {
    for ((name, p, m), torques) in part_torques().filter(|((_, p, m), _)| is_dbw_turbo(p, m)) {
        let spec = m.spec();
        for &(n, row) in torques.iter().filter(|(n, _)| *n >= first(p)) {
            let wot = calibrate::wot(spec, n).0;
            for (k, up) in row.into_iter().enumerate() {
                let pedal = k as f64 / 10.0;
                let down = calibrate::steady(spec, &mut wot.clone(), n, pedal).torque;
                let band = 0.02 * up.abs().max(down.abs()) + 1.0;
                assert!(
                    (up - down).abs() <= band,
                    "{name} {n:.0} rpm pedal {pedal}: {up:.1} from closed, {down:.1} from WOT"
                );
            }
        }
    }
}

/// A tuned electronic gate: a WOT tip-in at a fixed speed overshoots its steady torque by at most 5 % and stays within
/// 2 % of it from 2 s on (inferred, tuning practice), the spool from a shut pedal at 3000 rpm included.
#[test]
fn a_dbw_turbo_tip_in_barely_overshoots() {
    for (name, _, m) in dbw_turbos() {
        for n in [3000.0, 5000.0] {
            let mut m = m.clone();
            let rows = bench::run(&mut m, n, None, 5.0, |t| if t >= 1.0 { 1.0 } else { 0.0 }, None);
            let last = rows.last().unwrap().torque;
            let peak = rows.iter().map(|r| r.torque).fold(f64::MIN, f64::max);
            assert!(peak <= 1.05 * last, "{name} {n:.0} rpm: peak {peak:.1} over steady {last:.1}");
            let off = rows.iter().filter(|r| r.time >= 3.0).map(|r| (r.torque - last).abs()).fold(0.0, f64::max);
            assert!(off <= 0.02 * last, "{name} {n:.0} rpm: {off:.1} off steady {last:.1} after 2 s");
        }
    }
}

/// A spring gate spikes about 1 psi for a split second (enginebasics): a WOT tip-in at a fixed speed overshoots the
/// steady boost by at most 0.1 bar.
#[test]
fn a_spring_gate_spikes_about_a_psi() {
    let springs =
        models().iter().filter(|(_, p, m)| p.turbo && m.calibration().class.unwrap().actuation == Actuation::Cable);
    for (name, _, m) in springs {
        for n in [3000.0, 5000.0, 6500.0] {
            let mut m = m.clone();
            let rows = bench::run(&mut m, n, None, 5.0, |t| if t >= 1.0 { 1.0 } else { 0.0 }, None);
            let last = rows.last().unwrap().boost;
            let peak = rows.iter().map(|r| r.boost).fold(f64::MIN, f64::max);
            assert!(peak - last <= 0.1e5, "{name} {n:.0} rpm: boost peak {peak:.0} Pa over steady {last:.0}");
        }
    }
}

/// The most net torque over rpm (from idle to the limiter) rises with the pedal on every sample.
#[test]
fn the_most_torque_rises_with_the_pedal() {
    for ((name, p, _), torques) in part_torques() {
        let to = rpm(p.rev_limit) - rbr_engine::ecu::LIMITER_RANGE;
        let free = || torques.iter().filter(|(n, _)| (first(p)..=to).contains(n));
        let row: Vec<f64> = (0..=10).map(|k| free().map(|(_, row)| row[k]).fold(f64::MIN, f64::max)).collect();
        assert!(row.windows(2).all(|w| w[1] > w[0]), "{name}: {row:.1?}");
    }
}

/// Seconds at a fixed `n` rpm from the steady pedal that gives 5 bar BMEP until 90 % of the steady WOT torque.
fn spool_at(m: &Realistic, n: f64) -> f64 {
    use rbr_engine::engine::{step, Step};
    let spec = m.spec();
    let aim = 5e5 * m.calibration().displacement / (4.0 * std::f64::consts::PI);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..30 {
        let mid = 0.5 * (lo + hi);
        if calibrate::part(spec, n, mid).1.torque < aim {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let mut s = calibrate::part(spec, n, hi).0;
    let wot = calibrate::wot(spec, n).1.torque;
    let x = Step::at(n / RPM, 1.0, calibrate::DT);
    (1..=(5.0 / calibrate::DT) as usize)
        .find(|_| step(spec, &mut s, &x).torque >= 0.9 * wot)
        .map_or(f64::INFINITY, |i| i as f64 * calibrate::DT)
}

/// Seconds from `from` until the torque first reaches `share` of the run's last value.
fn time_to(rows: &[Row], from: f64, share: f64) -> f64 {
    let last = rows.last().unwrap().torque;
    rows.iter().find(|r| r.time >= from && r.torque >= share * last).map_or(f64::INFINITY, |r| r.time - from)
}

#[test]
fn the_turbo_spools_like_gt_power_and_anti_lag_keeps_it() {
    for (name, p, m) in models() {
        if !p.turbo {
            continue;
        }
        // Chalmers (GT-Power, Table 17): at 1000 rpm from 5 bar BMEP to 90 % of the steady WOT torque, Volvo's 2.0 L
        // four 0.54 s, their 1.5 L three with a T45 at 1.157e-5 kg·m² (ours 1.7e-5) 1.00 s, 0.68 s at 0.50e-5. A rally
        // turbo makes almost no boost at 1000 rpm, so the same case also runs at the first 500 rpm step with 1.75 bar (lower on its rise the table is a guess).
        let t = spool_at(m, 1000.0);
        assert!(t <= 1.2, "{name}: 5 bar BMEP to 90 % at 1000 rpm in {t:.2} s");
        let n = (2..).map(|i| f64::from(i) * 500.0).find(|&n| calibrate::wot(m.spec(), n).0.p_boost >= 1.75e5).unwrap();
        let t = spool_at(m, n);
        // Up to Chalmers' slowest case, 1.60 s (Table 15): the cable_turbo sample's rotor is 2.55e-5 kg·m².
        assert!((0.4..=1.6).contains(&t), "{name}: 5 bar BMEP to 90 % at {n:.0} rpm in {t:.2} s");
        if m.calibration().class.unwrap().anti_lag {
            let mut s = m.clone();
            let program = |t: f64| if (3.0..4.0).contains(&t) { 0.0 } else { 1.0 };
            let rows = bench::run(&mut s, 4500.0, None, 7.0, program, None);
            assert!(rows.iter().any(|r| r.anti_lag), "{name}: no anti-lag");
            let t = time_to(&rows, 4.0, 0.9);
            assert!(t < 0.15, "{name}: re-applied to 90 % in {t:.2} s");
        }
    }
}

/// A slowly opening pedal used to give a burst from the charge left by anti-lag and then lose
/// pull as that charge ran out. Average over firings, including any ignition cuts.
#[test]
fn returning_from_anti_lag_builds_torque_through_a_slow_or_fast_opening() {
    for (name, params, engine) in models().iter().filter(|(_, _, m)| m.spec().class.anti_lag) {
        for rpm in [4000., 5000., 6000.] {
            let lifted = bench::lifted(engine, rpm);
            assert!(lifted.telemetry().anti_lag);
            for seconds in [8., 2., 0.4] {
                let (lost, peak) = bench::pickup(&lifted, rpm, seconds);
                assert!(lost < 10., "{name} at {rpm} rpm, {seconds} s: {lost} N·m lost on the way to {peak}");
                assert!(peak > 0.1 * f64::from(params.max_torque), "{name} at {rpm} rpm: no pickup");
            }
        }
    }
}

#[test]
fn small_pedal_changes_on_a_partial_lift_keep_engine_braking_and_boost_for_pickup() {
    for (name, _, engine) in models().iter().filter(|(_, _, m)| m.spec().class.anti_lag) {
        let mut loaded = engine.clone();
        let rpm = 5000.;
        bench::run(&mut loaded, rpm, None, 3., |_| 1., None);
        let trial = |pedal| {
            let mut m = loaded.clone();
            let lift = bench::run(&mut m, rpm, None, 0.5, |_| pedal, None);
            let back = bench::run(&mut m, rpm, None, 0.2, |_| 1., None);
            let mean = |rows: &[Row]| rows.iter().map(|r| r.torque).sum::<f64>() / rows.len() as f64;
            (mean(&lift), mean(&back))
        };
        let (braking, full) = trial(0.);
        for pedal in [0.09, 0.0999, 0.1001] {
            let (lift, pickup) = trial(pedal);
            assert!(lift < 0. && (lift - braking).abs() < 5., "{name} at {pedal}: {lift} vs {braking} N·m on lift");
            assert!((pickup - full).abs() < 5., "{name} at {pedal}: {pickup} vs {full} N·m on pickup");
        }
    }
}

#[test]
fn an_expiring_anti_lag_cannot_fire_the_car_forward_on_overrun() {
    for (name, _, engine) in models().iter().filter(|(_, _, m)| m.spec().class.anti_lag) {
        let mut m = engine.clone();
        let rpm = 5000.;
        bench::run(&mut m, rpm, None, 3., |_| 1., None);
        let closed = inputs(rpm / RPM, 0., [15.; 4], 15.);
        let mut active = false;
        for _ in 0..(4. / bench::DT) as usize {
            m.torque(&closed);
            active |= m.out().anti_lag;
            assert!(m.out().indicated < 1., "{name} produced work before the fuel cut");
        }
        assert!(active && m.out().w_fuel == 0., "{name} did not hand over to the fuel cut");
    }
}

/// With the vent blanked, only the compressor and cylinders cross the intake boundary.
/// Check throughout the transient so errors on cooling and reheating cannot cancel.
#[test]
fn a_turbo_lift_and_pickup_do_not_create_or_lose_charge_as_the_air_cools_and_reheats() {
    use rbr_engine::engine::{step, State, Step};
    use rbr_engine::gas::R;

    let mut m = Realistic::new(&samples::turbo());
    m.spec_mut().class.anti_lag = false;
    let turbo = m.spec_mut().turbo.as_mut().unwrap();
    turbo.a_bov = 0.0;
    let pipe = turbo.v_boost;
    let spec = m.spec();
    let mass = |s: &State| (pipe * s.p_boost + spec.v_im * s.p_im) / (R * s.t_im);
    let (mut s, _) = calibrate::wot(spec, 5000.);
    let hot = s.t_im;
    let mut coldest = hot;
    let mut expected = mass(&s);
    for pedal in [0., 0.2, 1.] {
        let x = Step::at(5000. / RPM, pedal, calibrate::DT);
        for _ in 0..360 {
            let out = step(spec, &mut s, &x);
            expected += (s.w_c - out.w_cyl) * x.dt;
            coldest = coldest.min(s.t_im);
            assert!((mass(&s) - expected).abs() < 1e-4 * expected, "stored {} kg, expected {expected}", mass(&s));
        }
    }
    assert!(coldest < hot - 5. && s.t_im > coldest + 5.);
}

#[test]
fn a_stopped_compressor_cannot_cool_a_sealed_hot_intake() {
    use rbr_engine::engine::{step, State, Step};

    let engine = Realistic::new(&samples::turbo());
    let mut s = State { p_im: 160_000., p_boost: 160_000., t_im: 330., ..State::new() };
    let before = s;
    let out = step(engine.spec(), &mut s, &Step::at(0., 0., calibrate::DT));
    assert_eq!((s.w_c, out.w_cyl, out.blow_off), (0., 0., 0.));
    assert_eq!((s.t_im, s.p_im, s.p_boost), (before.t_im, before.p_im, before.p_boost));
}

/// A lift from steady WOT at 5000 rpm: the blow-off valve opens within 0.1 s and vents the boost to under 0.5 bar
/// within 0.5 s, the compressor still running down (it stays open while the manifold is under vacuum, as a real one
/// does); with anti-lag running it stays shut. A car whose control unit moves the throttle for its anti-lag has no
/// valve. The telemetry reports the air's pressure.
#[test]
fn the_blow_off_valve_vents_a_lift_unless_anti_lag_runs() {
    use rbr_engine::engine::{step, Step};
    for (name, p, m) in models() {
        let spec = m.spec();
        if !p.turbo || (spec.class.anti_lag && spec.class.actuation == Actuation::Dbw) {
            assert!(spec.turbo.as_ref().is_none_or(|t| t.a_bov == 0.), "{name}: a valve");
            continue;
        }
        for anti_lag in [true, false] {
            let mut m = m.clone();
            m.spec_mut().class.anti_lag = anti_lag;
            let spec = m.spec();
            let (mut s, wot) = calibrate::wot(spec, 5000.0);
            assert_eq!(wot.blow_off, 0.0, "{name}: open at WOT");
            let lift = Step::at(5000.0 / RPM, 0.0, calibrate::DT);
            let open: Vec<f64> = (0..360).map(|_| step(spec, &mut s, &lift).blow_off).collect();
            if anti_lag {
                assert!(open.iter().all(|&o| o == 0.0), "{name}: open in anti-lag");
            } else {
                let first = open.iter().position(|&o| o >= 0.9);
                assert!(first.is_some_and(|k| k as f64 * calibrate::DT < 0.1), "{name}: opened late {first:?}");
                let left = s.p_boost - rbr_engine::gas::P_REF;
                assert!(left < 0.5e5, "{name}: {left} Pa of boost left after 0.5 s");
            }
        }
    }
    let (_, _, m) = models().iter().find(|(_, p, _)| p.turbo).unwrap();
    let mut m = m.clone();
    let x = Inputs {
        dt: 1.0 / 720.0,
        speed: 300.0,
        throttle: 1.0,
        damage: 1.0,
        pressure: 9e4,
        temperature: 290.0,
        engine_temperature: 360.0,
        ..Inputs::default()
    };
    m.torque(&x);
    assert_eq!(m.telemetry().air_pressure, 9e4);
}

/// The 1.02 sim's friction opposes the crank's motion: an engine dragged backwards with a large friction gets torque
/// forwards, never a runaway backwards.
#[test]
fn the_1_02_friction_opposes_the_motion() {
    for (name, _, m) in models() {
        for speed in [-30.0, 30.0] {
            let mut m = m.clone();
            let x = Inputs {
                dt: 1.0 / 720.0,
                speed,
                damage: 1.0,
                pressure: 1.013e5,
                temperature: 293.0,
                engine_temperature: 360.0,
                friction: 700.0,
                ..Inputs::default()
            };
            let torque = (0..720).map(|_| m.torque(&x)).last().unwrap();
            assert!(torque * speed < 0.0, "{name} at {speed} rad/s: {torque} N·m");
        }
    }
}

fn bits(m: &mut Realistic, p: &Params) -> Vec<u32> {
    let idle = rpm(p.idle_speed);
    bench::run(m, idle, Some(f64::from(p.inertia)), 3.0, |t| if (0.5..1.5).contains(&t) { 1.0 } else { 0.0 }, None)
        .iter()
        .map(|r| (r.torque as f32).to_bits())
        .collect()
}

#[test]
fn it_is_deterministic_and_finite_for_any_input() {
    for (name, p, m) in models() {
        assert_eq!(bits(&mut m.clone(), p), bits(&mut m.clone(), p), "{name}");
        let mut restarted = m.clone();
        let first = bits(&mut restarted, p);
        restarted.restart();
        assert_eq!(bits(&mut restarted, p), first, "{name}: a restart is a new model");
        let mut m = m.clone();
        let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0, -1e30, 1e30, f32::MIN_POSITIVE];
        for &v in &odd {
            for field in 0..11 {
                let mut i: Inputs = inputs(400.0, 0.5, [100.0; 4], 100.0);
                match field {
                    0 => i.dt = v,
                    1 => i.speed = v,
                    2 => i.throttle = v,
                    3 => i.damage = v,
                    4 => i.pressure = v,
                    5 => i.temperature = v,
                    6 => i.friction = v,
                    7 => i.engine_temperature = v,
                    8 => i.wheels = [v; 4],
                    9 => i.body_speed = v,
                    _ => {
                        i.dt = v;
                        i.speed = v;
                        i.throttle = v;
                    }
                }
                for _ in 0..50 {
                    let t = m.torque(&i);
                    assert!(t.is_finite(), "{name}: field {field} = {v}: {t}");
                }
                let t = m.telemetry();
                assert!(t.manifold_pressure.is_finite() && t.boost_pressure.is_finite() && t.turbo_speed.is_finite());
                let t = m.torque(&inputs(400.0, 0.5, [100.0; 4], 100.0));
                assert!(t.is_finite(), "{name}: after field {field} = {v}: {t}");
            }
        }
        let _ = Realistic::new(&Params::default()).calibration();
    }
}

/// At 85% of the limit, the launch limiter cuts and the main limiter still lets every cylinder fire.
#[test]
fn launch_needs_arming_and_survives_a_lift_on_the_line() {
    for (name, _, m) in models().iter().filter(|(_, _, m)| m.spec().class.anti_lag) {
        let omega = 0.85 * m.spec().rpm_limit / RPM;
        let hold = |s: &mut Realistic, pedal| {
            for _ in 0..20 {
                s.torque(&inputs(omega, pedal, [0.0; 4], 0.0));
            }
            s.telemetry()
        };
        let mut s = m.clone();
        assert_eq!(hold(&mut s, 1.0).cut, 0.0, "{name}: unarmed");
        s.set_launch_armed(true);
        assert_eq!(s.telemetry().launch, Launch::Armed);
        assert_eq!(hold(&mut s, 0.9).cut, 0.0, "{name}: part pedal");
        let active = hold(&mut s, 1.0);
        assert_eq!(active.launch, Launch::Active);
        assert!(active.cut > 0.0, "{name}: no launch cut");
        let lift = hold(&mut s, 0.0);
        assert!(lift.anti_lag, "{name}: lift lost anti-lag");
        assert_eq!(lift.launch, Launch::Armed);
        assert_eq!(hold(&mut s, 1.0).launch, Launch::Active);
        s.restart();
        assert_eq!(s.telemetry().launch, Launch::Off);
        assert_eq!(hold(&mut s, 1.0).cut, 0.0, "{name}: restart");
    }
}

/// Ended by the first turn of a wheel, launch control lets go of the revs in the middle of a start; kept past it, it holds
/// the car back at the next stop.
#[test]
fn launch_control_ends_a_second_after_ten_km_h_whatever_the_pedal_did() {
    for (name, _, m) in models().iter().filter(|(_, _, m)| m.spec().class.anti_lag) {
        let omega = 0.85 * m.spec().rpm_limit / RPM;
        for (wheels, body) in [([0.0, 0.0, -1.0, 0.0], 0.0), ([0.0_f64; 4], -1.0)] {
            for pedal in [0.0, 1.0] {
                let mut s = m.clone();
                s.set_launch_armed(true);
                let mut run = |kmh: f64, pedal, seconds: f64| {
                    let moving =
                        Inputs { dt: 0.01, ..inputs(omega, pedal, wheels.map(|w| w * kmh / 3.6), body * kmh / 3.6) };
                    for _ in 0..(seconds * 100.0).round() as usize {
                        s.torque(&moving);
                    }
                    s.telemetry()
                };
                assert_ne!(run(9.9, pedal, 5.0).launch, Launch::Off, "{name}: creeping");
                assert_ne!(run(10.1, pedal, 0.01).launch, Launch::Off, "{name}: at once");
                // The clock runs on though the car stops again.
                assert_ne!(run(0.0, pedal, 0.98).launch, Launch::Off, "{name}: early");
                assert_eq!(run(0.0, pedal, 0.04).launch, Launch::Off, "{name}: late");
                assert_eq!(run(0.0, 1.0, 0.2).cut, 0.0, "{name}: launch returned at a stop");
            }
        }
    }
}

#[test]
fn arming_cannot_equip_an_engine_with_launch_control() {
    for (name, _, m) in models() {
        let mut s = m.clone();
        // Give the NA engines the class flag alone and the turbos the hardware alone.
        s.spec_mut().class.anti_lag = m.spec().turbo.is_none();
        s.set_launch_armed(true);
        assert_eq!(s.telemetry().launch, Launch::Off, "{name}");
    }
}

/// Anti-stall: with the pedal closed at half idle and below, the ECU's air is the feed-forward's, no more (an engine
/// dragged that far is loaded, and the idle air would push the car); at idle − 300 rpm it has the whole ceiling.
#[test]
fn a_closed_pedal_far_below_idle_gets_only_the_feed_forward_air() {
    for (name, p, m) in models().iter().filter(|(_, _, m)| m.calibration().class.unwrap().idle == Idle::Ecu) {
        let idle = rpm(p.idle_speed);
        for n in [0.3 * idle, 0.5 * idle] {
            let out = calibrate::part(m.spec(), n, 0.0).1;
            assert!(out.idle_air <= m.spec().idle_air + 1e-9, "{name}: {n:.0} rpm: idle air {}", out.idle_air);
        }
        let out = calibrate::part(m.spec(), idle - 300.0, 0.0).1;
        assert!(out.idle_air > 0.99 * m.spec().idle_air_max, "{name}: idle − 300 rpm: idle air {}", out.idle_air);
    }
}

/// A pull-away at a closed pedal: the clutch's bite holds the engine at 80 % of idle for 3 s (the idle air winds
/// up), then the car carries it to idle + 150 rpm (in game the Fiesta Rally2 lurched to 1375 rpm and crept there,
/// its idle 1200): the wound-up air bleeds off, so the engine comes back to idle rather than being held over it.
#[test]
fn idle_air_wound_up_by_a_clutch_bite_bleeds_off_above_idle() {
    for (name, p, m) in models().iter().filter(|(_, _, m)| m.calibration().class.unwrap().idle == Idle::Ecu) {
        let idle = rpm(p.idle_speed);
        let mut m = m.clone();
        let wound = bench::run(&mut m, 0.8 * idle, None, 3.0, |_| 0.0, None);
        let rows = bench::run(&mut m, idle + 150.0, None, 10.0, |_| 0.0, None);
        let (before, after) = (wound.last().unwrap(), rows.last().unwrap());
        let (ff, air) = (m.spec().idle_air, m.out().idle_air);
        assert!(before.torque > 0.0, "{name}: no wind-up at the bite ({:.1} N·m)", before.torque);
        assert!(air <= ff, "{name}: idle + 150 rpm after the bite: idle air {air:.4}, its feed-forward {ff:.4}");
        assert!(after.torque < 0.0, "{name}: idle + 150 rpm after the bite: {:.1} N·m", after.torque);
    }
}

/// The revs of a standing launch in neutral (full pedal from idle, the crank free with `inertia`, the wheels stopped),
/// after `seconds`, with the engine stepped at `dt`.
fn launch_revs(m: &Realistic, inertia: f32, dt: f32, seconds: f32) -> f64 {
    let mut m = m.clone();
    let mut omega = m.spec().rpm_idle as f32 / RPM as f32;
    let at =
        |omega: f32, pedal: f32, dt: f32| Inputs { dt, ..inputs(f64::from(omega), f64::from(pedal), [0.0; 4], 0.0) };
    // Idle at 1/720 s, so every step starts from the same state.
    for _ in 0..2160 {
        omega += m.torque(&at(omega, 0.0, 1.0 / 720.0)) / inertia / 720.0;
    }
    for _ in 0..(seconds / dt).round() as usize {
        omega += m.torque(&at(omega, 1.0, dt)) / inertia * dt;
    }
    f64::from(omega) * RPM
}

/// The boost pipe and the manifold fill as one implicit step, so a launch's revs do not depend on the step: with
/// each solved on the other's old pressure the throttle's coupling (far faster than a step) held the pair back, a
/// 7 ms step reaching 0.1 s's revs 8 % late. A turbo car without a class (no anti-lag, a cable throttle): the Fiesta
/// Rally2's.
#[test]
fn a_launch_does_not_depend_on_the_step() {
    for (name, mut p) in [("turbo", samples::turbo()), ("cable_turbo", samples::cable_turbo())] {
        p.car = rbr_engine::Car::default();
        let m = Realistic::new(&p);
        for seconds in [0.1, 0.3] {
            let fine = launch_revs(&m, p.inertia, 1.0 / 2880.0, seconds);
            for dt in [0.007, 1.0 / 720.0, 1.0 / 1440.0] {
                let revs = launch_revs(&m, p.inertia, dt, seconds);
                assert!(
                    (revs - fine).abs() <= 0.02 * fine,
                    "{name} at {seconds} s: {revs:.0} rpm with a {dt:.5} s step, {fine:.0} with 1/2880 s"
                );
            }
        }
    }
}

/// An engine built again for the same params takes the first one's calibration, bit for bit, and it is the
/// calibration itself (a direct run, whose scans run side by side) that it equals; another params calibrate on their own.
/// On the engine without a turbo, whose calibration is quick; the turbo's own bits are pinned in `cache.rs`.
#[test]
fn a_second_engine_of_the_same_params_has_the_first_calibration() {
    let p = samples::na();
    let (first, second) = (Realistic::new(&p), Realistic::new(&p));
    assert_eq!(format!("{:?}", first.spec()), format!("{:?}", second.spec()));
    assert_eq!(format!("{:?}", first.calibration()), format!("{:?}", second.calibration()));
    let (spec, calibration) = calibrate::calibrate(&p);
    assert_eq!(format!("{:?}", first.spec()), format!("{spec:?}"));
    assert_eq!(format!("{:?}", first.calibration()), format!("{calibration:?}"));
    let other = Realistic::new(&Params { max_torque: p.max_torque * 1.1, ..p });
    assert_ne!(format!("{:?}", first.spec()), format!("{:?}", other.spec()));
}

/// Turned backwards an engine does not fire: it takes the torque a stalled one takes forwards at that speed, against the
/// motion, whatever the pedal; and its turbo stands. At rest it holds more than its friction, less than a starter turns.
#[test]
fn a_backwards_engine_only_resists_and_stands_against_its_compression() {
    for (name, p, m) in models() {
        let settle = |speed: f64, pedal: f64, stalled: bool| {
            let mut m = m.clone();
            m.restart();
            let x = Inputs { stalled, ..inputs(speed, pedal, [100.0; 4], 100.0) };
            let torque = (0..720).map(|_| m.torque(&x)).last().unwrap();
            (torque, m.telemetry())
        };
        for speed in [20.0, 100.0, 300.0] {
            let (ahead, _) = settle(speed, 0.0, true);
            let (back, seen) = settle(-speed, 0.0, false);
            assert!(ahead < 0.0 && (back + ahead).abs() < 0.1 * back, "{name} at {speed}: {ahead} against {back}");
            assert!(
                seen.fuel_power == 0.0 && seen.turbo_speed < 500.0,
                "{name}: it burns or boosts backwards: {seen:?}"
            );
            assert!(settle(-speed, 1.0, false).0 > 0.0, "{name}: a backwards engine fires");
        }
        let (rubbing, _) = settle(20.0, 0.0, true);
        let holds = m.breakaway();
        assert!(holds > -1.5 * rubbing && holds < 0.5 * p.max_torque, "{name}: holds {holds}, turning {rubbing}");
    }
}
