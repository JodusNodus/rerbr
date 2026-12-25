//! Validation of the wheel's own dynamics (`notes/physical-car-validation.md`, experiments W1-W3): the hub on its
//! tyre and its spring is the quarter car's unsprung mass, so its mode is the quarter car's wheel hop (Gillespie
//! ch. 5, 8: `f = sqrt((k_w + k_t) / m_u) / 2 pi` with the body held, a little above it with the body free), and the
//! car dropped onto the plane or lifted by a step in it must come to rest at its static loads.

mod validation_support;
use validation_support::*;

use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::defaults;
use rerbr_car_physics::support::{placed_pose, FlatPlane};

/// A plane at height `h`, which a test moves between steps.
struct Plane {
    h: f32,
}
impl WorldQuery for Plane {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let shifted = [from[0], from[1], from[2] - self.h];
        let hit = FlatPlane.ground(shifted, dir, len)?;
        Some(GroundHit { point: [hit.point[0], hit.point[1], hit.point[2] + self.h], ..hit })
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
}

/// The quarter car's damped modes near the hop: roots of `(ms s^2 + S)(mu s^2 + S + T) - S^2` with the wheel's
/// spring and damper `S = kw + c s` and the tyre `T = kt + ct s`; `(frequency Hz, damping ratio)` of the root with the
/// highest frequency.
fn hop_theory(ms: f64, mu: f64, kw: f64, c: f64, kt: f64, ct: f64) -> (f64, f64) {
    let f = |s: C| {
        let sp = C::re(kw).add(C::re(c).mul(s));
        let ty = C::re(kt).add(C::re(ct).mul(s));
        let s2 = s.mul(s);
        C::re(ms).mul(s2).add(sp).mul(C::re(mu).mul(s2).add(sp).add(ty)).sub(sp.mul(sp))
    };
    let w = ((kw + kt) / mu).sqrt();
    let mut best = (0.0, 0.0);
    for k in [0.6, 0.8, 1.0, 1.2, 1.5] {
        let (mut x0, mut x1) = (C(-0.1 * w, k * w), C(-0.1 * w + 1.0, k * w + 1.0));
        let (mut f0, mut f1) = (f(x0), f(x1));
        for _ in 0..200 {
            let d = f1.sub(f0);
            if d.0.hypot(d.1) == 0.0 || f1.0.hypot(f1.1) < 1e-3 {
                break;
            }
            let x2 = x1.sub(f1.mul(x1.sub(x0)).div(d));
            (x0, f0) = (x1, f1);
            (x1, f1) = (x2, f(x2));
        }
        if x1.0 < 0.0 && x1.1 > best.0 * std::f64::consts::TAU && f1.0.hypot(f1.1) < 1.0 {
            best = (x1.1 / std::f64::consts::TAU, -x1.0 / x1.0.hypot(x1.1));
        }
    }
    best
}

/// W1: lift the plane 3 mm (less than the 14 mm the tyre stands deflected, so it stays on the ground) under the resting car and read the front wheel's load ringing: its frequency and its
/// decay against the quarter car's, at the game's step and at 2 ms.
#[test]
fn w1_wheel_hop_frequency_and_damping() {
    if no_car() {
        return;
    }
    // A twentieth of the stock damping (which is heavy at the wheel: the hop rings out in two cycles).
    let (spec, mut car) = golf_damped(0.05);
    let p = params_of(&mut car, spec.clone());
    let ms = p.sprung_mass * p.sprung_b / p.wheelbase / 2.0;
    // A stated rate is a linear spring: its secant is the rate; else the default tyre's at 10 mm.
    let k_secant = spec.tyres[0]
        .vertical_stiffness
        .unwrap_or_else(|| f64::from(rerbr_car_physics::default_tyres()[0].vertical_force(0.01, 0.3)) / 0.01);
    let ct = 2.0 * f64::from(defaults::TYRE_DAMPING_RATIO) * (k_secant * p.unsprung[0]).sqrt();
    let c = 0.5 * (p.damp_bump[0] + p.damp_rebound[0]);
    let (f_th, z_th) = hop_theory(ms, p.unsprung[0], p.wheel_rate[0], c, p.tyre_rate[0], ct);
    let body_fixed = ((p.wheel_rate[0] + p.tyre_rate[0]) / p.unsprung[0]).sqrt() / std::f64::consts::TAU;
    eprintln!("W1 theory {f_th:.2} Hz zeta {z_th:.3} (body held {body_fixed:.2} Hz)");
    for dt in [0.002f32, DT] {
        let mut car = golf_damped(0.05).1;
        let mut plane = Plane { h: 0.0 };
        // The soft dampers still ring after a drop from the design height.
        // Start at the stock car's equilibrium before applying the 3 mm step.
        let mut stock = golf();
        rest(&mut stock, 3.0);
        let mut pose = stock.pose();
        pose.velocity = [0.0; 3];
        car.place(pose);
        settle_steps(&mut car, dt, 3.0, &mut plane);
        plane.h = 0.003;
        let mut load = Vec::new();
        for _ in 0..(0.6 / dt) as usize {
            car.step(dt, &CarControl::default(), &mut plane);
            load.push(f64::from(car.wheels()[0].load));
        }
        // The hop on its own: the load less its mean over one hop period (which has none of the hop in it), so the
        // heave mode's slow swing under it is gone. Successive maxima of that: the period from them, the decay
        // from the first and the third.
        let n = (1.0 / (f_th * f64::from(dt))).round() as usize;
        let hop: Vec<f64> = (n / 2..load.len() - n / 2 - 1)
            .map(|i| load[i] - load[i - n / 2..i - n / 2 + n].iter().sum::<f64>() / n as f64)
            .collect();
        let mut maxima = Vec::new();
        let mut amps = Vec::new();
        for i in 1..hop.len() - 1 {
            if hop[i] > hop[i - 1] && hop[i] >= hop[i + 1] && hop[i] > 0.0 {
                let (a, b, cc) = (hop[i - 1], hop[i], hop[i + 1]);
                maxima.push((i as f64 + 0.5 * (a - cc) / (a - 2.0 * b + cc)) * f64::from(dt));
                amps.push(b);
            }
        }
        assert!(maxima.len() >= 3, "dt {dt}: {} maxima", maxima.len());
        let period = (maxima[2] - maxima[0]) / 2.0;
        let (f, delta) = (1.0 / period, (amps[0] / amps[2]).ln() / 2.0);
        let zeta = delta / (4.0 * std::f64::consts::PI.powi(2) + delta * delta).sqrt();
        eprintln!("W1 dt {dt}: {f:.2} Hz, zeta {zeta:.3}");
        assert!(((f - f_th) / f_th).abs() < 0.05, "dt {dt}: hop {f} Hz against {f_th}");
        assert!(((zeta - z_th) / z_th).abs() < 0.20, "dt {dt}: hop zeta {zeta} against {z_th}");
    }
}

/// W2: dropped from 0.15 m the car's hubs droop in the air (no snap to the ground), land through the tyre then the
/// spring, and come to rest at the ride height and loads of a car that was placed on the plane.
#[test]
fn w2_drop_lands_and_settles_at_the_static_ride() {
    if no_car() {
        return;
    }
    let mut rest_car = golf();
    rest(&mut rest_car, 3.0);
    let (z_rest, loads_rest) = (rest_car.pose().position[2], rest_car.wheels().map(|w| f64::from(w.load)));
    let q_rest = rest_car.wheels()[0].pose.strut_travel;

    let mut car = golf();
    let mut pose = placed_pose(&car);
    pose.position[2] += 0.15;
    car.place(pose);
    let mut peak = 0.0f64;
    let mut q_air = 0.0f32;
    for k in 0..(4.0 / DT) as usize {
        car.step(DT, &CarControl::default(), &mut FlatPlane);
        if k == (0.12 / DT) as usize {
            q_air = car.wheels()[0].pose.strut_travel;
            assert!(!car.wheels()[0].on_ground, "still airborne at 0.12 s");
        }
        for w in car.wheels() {
            assert!(w.load.is_finite());
            peak = peak.max(f64::from(w.load));
        }
    }
    car.relax_tyres();
    settle_steps(&mut car, DT, 1.0, &mut FlatPlane);
    eprintln!("W2 airborne strut travel {q_air:.3} m against rest {q_rest:.3} m; peak wheel load {peak:.0} N");
    assert!(q_air < q_rest - 0.03, "the hub drooped to {q_air}, rest {q_rest}");
    assert!(peak > 1.0 * loads_rest[0] && peak < 6.0 * loads_rest[0], "peak load {peak}");
    let z = car.pose().position[2];
    assert!((z - z_rest).abs() < 0.003, "rides {z} against {z_rest}");
    for (i, w) in car.wheels().iter().enumerate() {
        assert!(
            (f64::from(w.load) / loads_rest[i] - 1.0).abs() < 0.01,
            "wheel {i}: {} against {}",
            w.load,
            loads_rest[i]
        );
    }
}

/// W3: the plane stepped up 30 mm under the resting car: the car climbs onto it and rests 30 mm higher at the same
/// loads, the wheel loads peaking under the tyre-and-hub's response (never above 6 times static).
#[test]
fn w3_step_up_settles_30mm_higher_at_the_same_loads() {
    if no_car() {
        return;
    }
    let mut car = golf();
    let mut plane = Plane { h: 0.0 };
    car.place(placed_pose(&car));
    settle_steps(&mut car, DT, 3.0, &mut plane);
    let (z0, l0) = (car.pose().position[2], car.wheels().map(|w| f64::from(w.load)));
    plane.h = 0.03;
    let mut peak = 0.0f64;
    for _ in 0..(4.0 / DT) as usize {
        car.step(DT, &CarControl::default(), &mut plane);
        peak = peak.max(car.wheels().iter().map(|w| f64::from(w.load)).fold(0.0, f64::max));
    }
    car.relax_tyres();
    settle_steps(&mut car, DT, 1.0, &mut plane);
    eprintln!("W3 peak {peak:.0} N (static front {:.0}); rose {:.4} m", l0[0], car.pose().position[2] - z0);
    assert!(peak < 6.0 * l0[0], "peak {peak}");
    assert!((car.pose().position[2] - z0 - 0.03).abs() < 0.002, "rose {}", car.pose().position[2] - z0);
    for (i, w) in car.wheels().iter().enumerate() {
        assert!((f64::from(w.load) / l0[i] - 1.0).abs() < 0.01, "wheel {i}: {} against {}", w.load, l0[i]);
    }
}

/// Cost of the step (release only, `--ignored --nocapture`): microseconds a step of the Golf driving on the plane.
#[test]
#[ignore = "a timing, run on demand"]
fn step_cost() {
    if no_car() {
        return;
    }
    let mut car = golf();
    car.place(placed_pose(&car));
    let control = CarControl { throttle: 1.0, ..Default::default() };
    for _ in 0..500 {
        car.step(DT, &control, &mut FlatPlane);
    }
    let n = 20000;
    let t = std::time::Instant::now();
    for _ in 0..n {
        car.step(DT, &control, &mut FlatPlane);
    }
    eprintln!("STEP COST {:.1} us", t.elapsed().as_secs_f64() * 1e6 / f64::from(n));
}

/// Average front load difference over the same 7 ms of roll, refining the outer step.
#[test]
fn wheel_loads_follow_body_roll_within_a_step() {
    if no_car() {
        return;
    }
    fn load_difference(parts: usize) -> f32 {
        let mut car = golf();
        rest(&mut car, 2.0);
        let [x, y, z] = car.pose().to_world(car.sprung_cg());
        for side in [-1.0, 1.0] {
            car.apply_impulse([x + side, y, z], [0.0, 0.0, 150.0 * side]);
        }
        // Let the acceleration estimate absorb the impulse before comparing steps.
        for _ in 0..16 {
            car.step(DT / 8.0, &CarControl::default(), &mut FlatPlane);
        }
        let mut difference = 0.0;
        for _ in 0..parts {
            car.step(DT / parts as f32, &CarControl::default(), &mut FlatPlane);
            let wheels = car.wheels();
            difference += wheels[1].load - wheels[0].load;
        }
        difference / parts as f32
    }
    let coarse = load_difference(1);
    let fine = load_difference(16);
    assert!(fine > 1000.0, "roll excited only {fine} N");
    assert!((coarse / fine - 1.0).abs() < 0.05, "front load difference {coarse} vs {fine} N");
}
