//! Validation of the longitudinal mechanics (`notes/physical-car-validation.md`, experiments L1-L3): coast-down
//! (Gillespie ch. 4, Wong ch. 3: `m dv/dt = -(C_rr m g + 1/2 rho C_d A v^2)`, closed form), all-wheels-locked braking
//! (`z = mu_k`, Gillespie ch. 3, Limpert) and the ideal brake distribution against the car's bias.

mod validation_support;
use validation_support::*;

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane};

fn launch(speed: f32) -> rerbr_car_physics::Car {
    let mut car = golf();
    rest(&mut car, 2.0);
    let mut pose = placed_pose(&car);
    pose.velocity = [0.0, -speed, 0.0];
    car.place(pose);
    // The wheels start at no spin: roll them up to the ground speed first (the spin-up costs the car about a metre per second).
    for _ in 0..(1.5 / DT) as usize {
        car.step(DT, &CarControl::default(), &mut FlatPlane);
    }
    car
}

/// L1: coast-down in neutral from 35 m/s: the speed after 15 s and 40 s against the closed form
/// `v(t) = sqrt(a/b) tan(atan(v0 sqrt(b/a)) - t sqrt(ab))`, `a = C_rr g`, `b = rho C_d A / (2 m)`. Model's own inputs:
/// `C_rr` 0.0095 (the tyre's tarmac value), rho 1.225 (`defaults::AIR_DENSITY`), `C_d A` from the spec;
/// the speed within 1 % (0.35 m/s).
#[test]
fn l1_coast_down_follows_the_closed_form() {
    if no_car() {
        return;
    }
    let spec = golf_resolved();
    let cda = spec.aero.cd_a().unwrap();
    let a = 0.0095 * G;
    let b = f64::from(rerbr_car_physics::defaults::AIR_DENSITY) * cda / (2.0 * spec.mass.unwrap());
    let mut car = launch(35.0);
    let v0 = f64::from(car.pose().speed());
    let theory = |t: f64| (a / b).sqrt() * ((v0 * (b / a).sqrt()).atan() - t * (a * b).sqrt()).tan();
    let mut t = 0.0f64;
    for (mark, _) in [(15.0, 0), (40.0, 1)] {
        while t < mark {
            car.step(DT, &CarControl::default(), &mut FlatPlane);
            t += f64::from(DT);
        }
        let v = f64::from(car.pose().speed());
        eprintln!("L1 t {t:.1} s: {v:.2} m/s, closed form {:.2} m/s", theory(t));
        assert!((v - theory(t)).abs() < 0.01 * 35.0, "t {t}: {v} against {}", theory(t));
    }
}

/// L2: braking with every wheel locked decelerates at `sum(mu_i Fz_i) / W` (Gillespie 3.3: the load transfer moves the
/// loads, not the sum, when the coefficients are equal), with the loads from `m z h / L` at that deceleration `z`
/// and each coefficient the tyre's own locked-wheel value at the speed it slides at (the brush model's Stribeck
/// friction rises as the speed falls, so the deceleration grows through the stop; a constant-mu textbook stop does
/// not). The deceleration at 20, 15 and 6 m/s (the lock-up transient, the first half second, left out) within 6 %, the drag added.
#[test]
fn l2_locked_wheel_braking_follows_the_tyres_locked_friction() {
    if no_car() {
        return;
    }
    let mut car = launch(27.78);
    let p = params(&mut car);
    let w = p.mass * G;
    let cda = golf_resolved().aero.cd_a().unwrap();
    let mut car = launch(27.78);
    let mut speeds = Vec::new();
    while car.pose().speed() > 1.0 && speeds.len() < 3000 {
        car.step(DT, &CarControl { brake: 1.0, clutch: 1.0, ..Default::default() }, &mut FlatPlane);
        speeds.push(f64::from(car.pose().speed()));
    }
    let mut out = Vec::new();
    for target in [20.0, 15.0, 6.0] {
        let i = speeds.iter().position(|v| *v < target).unwrap();
        let n = 10;
        let decel = (speeds[i - n] - speeds[i + n]) / (2.0 * n as f64 * f64::from(DT));
        let v = speeds[i];
        let drag = 0.5 * 1.225 * cda * v * v;
        let mut z = 1.0;
        for _ in 0..20 {
            let dfn = p.mass * z * G * p.cg_height / p.wheelbase;
            let front = 0.5 * (w * p.b / p.wheelbase + dfn);
            let rear = 0.5 * (w * p.a / p.wheelbase - dfn);
            let mu = |fz: f64| -f64::from(tyre_steady(v as f32, fz as f32, 0.0, -1.0).0) / fz;
            z = (2.0 * front * mu(front) + 2.0 * rear * mu(rear) + drag) / w;
        }
        eprintln!("L2 v {v:.1} m/s: decel {:.3} g, theory {z:.3} g", decel / G);
        out.push((v, decel / G, z));
    }
    for (v, got, z) in out {
        assert!((got / z - 1.0).abs() < 0.06, "v {v}: {got} g against {z} g");
    }
}

/// L3: the ideal brake distribution. At the tyre's peak friction `mu` the front axle must take `(b + mu h) / L` of
/// the braking (Limpert ch. 7): the car's bias (spec: 70 % front) is under it at high mu, so the rear locks first;
/// at partial pedal the first axle to lock on the car follows. Ours: braking at 0.5 pedal-equivalent of the first
/// lock, which wheel's slip passes the peak first.
#[test]
fn l3_the_rear_locks_first_where_the_bias_is_under_the_ideal() {
    if no_car() {
        return;
    }
    let mut car = launch(27.78);
    let p = params(&mut car);
    let mu = 1.1;
    let ideal_front = (p.b + mu * p.cg_height) / p.wheelbase;
    let bias = golf_resolved().brakes.front_share.unwrap();
    eprintln!("L3 ideal front share at mu {mu}: {ideal_front:.3}, the car's {bias:.3}");
    assert!(bias < ideal_front, "the spec's bias is not under the ideal");
    let mut car = launch(27.78);
    let mut t = 0.0;
    let mut first = None;
    while car.pose().speed() > 3.0 && t < 6.0 && first.is_none() {
        // Ramp the pedal: 0 to 1 over 3 s.
        let brake = (t / 3.0f32).min(1.0);
        car.step(DT, &CarControl { brake, clutch: 1.0, ..Default::default() }, &mut FlatPlane);
        t += DT;
        let w = car.wheels();
        let v = w[0].contact_forward_speed.abs().max(1.0);
        // Lock: the wheel's rim speed under 60 % of the ground speed.
        let locked = |i: usize| w[i].rim_speed.abs() < 0.6 * v;
        if locked(0) || locked(1) {
            first = Some("front");
        } else if locked(2) || locked(3) {
            first = Some("rear");
        }
    }
    eprintln!("L3 first axle to lock: {first:?} at pedal {:.2}", (t / 3.0).min(1.0));
    assert_eq!(first, Some("rear"));
}
