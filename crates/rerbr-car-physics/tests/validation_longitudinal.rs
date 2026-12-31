//! The longitudinal mechanics: L1, the coast-down (Gillespie, Fundamentals of Vehicle Dynamics, ch. 4; Wong, Theory of
//! Ground Vehicles, ch. 3: `m dv/dt = -(C_rr m g + 1/2 rho C_d A v^2)`, closed form); L2, braking with all wheels locked
//! (`z = mu_k`, Gillespie ch. 3); L3, the ideal brake distribution against the car's bias (Limpert, Brake Design and
//! Safety, ch. 7).

use crate::validation_support;
use validation_support::*;

use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::defaults;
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

/// The plane under standing water this deep, m.
struct Puddle(f32);

impl WorldQuery for Puddle {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let hit = FlatPlane.ground(from, dir, len)?;
        Some(GroundHit { wetness: 1.0, water_depth: Some(self.0), ..hit })
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        SurfaceRead { wetness: 1.0, ..FlatPlane.surface(tag) }
    }
}

/// Standing water slows the car by its displacement drag on each wheel, whatever the brakes do, and turns no wheel: over a
/// tenth of a second in 20 mm against the bare film, coasting and with the wheels locked.
#[test]
fn standing_water_slows_the_car_by_its_drag_coasting_and_braking() {
    if no_car() {
        return;
    }
    let lost = |speed: f32, depth: f32, brake: f32| {
        let mut car = launch(speed);
        let mut world = Puddle(depth);
        let control = CarControl { brake, clutch: 1.0, ..Default::default() };
        // The brakes lock the wheels first.
        for _ in 0..(0.3 / DT) as usize {
            car.step(DT, &control, &mut Puddle(0.0));
        }
        let before = car.pose().speed();
        let steps = (0.1 / DT) as usize;
        for _ in 0..steps {
            car.step(DT, &control, &mut world);
        }
        let v = f64::from(before + car.pose().speed()) * 0.5;
        let kept = car.wheels()[0].rim_speed / car.pose().speed();
        (f64::from(before - car.pose().speed()) / (steps as f64 * f64::from(DT)), v, kept)
    };
    let mass = golf_resolved().mass.unwrap();
    let car = golf();
    // The rear wheels run in the front ones' track, a tenth of the water left in it.
    let on =
        |i: usize, depth: f64, v: f64| rerbr_tyre_model::brush::water_drag(depth, f64::from(car.corner(i).width), v);
    let drag = |v: f64| (0..4).map(|i| on(i, if i < 2 { 0.02 } else { 0.002 }, v)).sum::<f64>() / mass;
    for speed in [16.0, 24.0, 36.0] {
        let (film, _, _) = lost(speed, 0.0, 0.0);
        let (deep, v, rolls) = lost(speed, 0.02, 0.0);
        eprintln!("{v:.1} m/s: coasting {film:.2} -> {deep:.2} m/s^2, the drag {:.2}, rim {rolls:.3}", drag(v));
        assert!((deep - film - drag(v)).abs() < 0.05 * drag(v), "{v}: {deep} - {film} against {}", drag(v));
        assert!((rolls - 1.0).abs() < 0.02, "the water stops no wheel: {rolls}");
        let (braked, v, rolls) = lost(speed, 0.02, 1.0);
        eprintln!("{v:.1} m/s: locked {braked:.2} m/s^2, rim {rolls:.3}");
        assert!(rolls < 0.01 && braked > drag(v) + 1.0, "{v}: {braked} against the drag's {}", drag(v));
    }
}

/// L1: coast-down in neutral from 35 m/s: the speed after 15 s and 40 s against the closed form of
/// `v' = -(a + c v + b v^2)`, which with `u = v + c / 2b` and `e = a - c^2 / 4b` is
/// `u(t) = sqrt(e/b) tan(atan(u0 sqrt(b/e)) - t sqrt(eb))`. `a` is `C_rr g` and what the wheels and one final drive drag at
/// rest, `c` what the final drive adds with speed, `b = rho C_d A / (2 m)`. Model's own inputs: `C_rr` 0.0095 (the tyre's
/// tarmac value), the drags, rho the car's air's (20 °C at the plane), `C_d A` from the spec; the speed within 1 %
/// (0.35 m/s). Without the drags it ends 0.7 m/s faster.
#[test]
fn l1_coast_down_follows_the_closed_form() {
    if no_car() {
        return;
    }
    let spec = golf_resolved();
    let cda = spec.aero.cd_a().unwrap();
    let mut car = launch(35.0);
    let (mass, radius) = (spec.mass.unwrap(), f64::from(car.corner(0).radius));
    let [still, rising] = defaults::FINAL_DRIVE_DRAG.map(f64::from);
    let a = 0.0095 * G + (4.0 * f64::from(defaults::WHEEL_DRAG) + still) / (radius * mass);
    let c = rising / (radius * radius * mass);
    let b = f64::from(rerbr_car_physics::air::Air::default().density()) * cda / (2.0 * mass);
    let (e, shift) = (a - c * c / (4.0 * b), c / (2.0 * b));
    let v0 = f64::from(car.pose().speed());
    let theory = |t: f64| (e / b).sqrt() * (((v0 + shift) * (b / e).sqrt()).atan() - t * (e * b).sqrt()).tan() - shift;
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
        let drag = 0.5 * f64::from(rerbr_car_physics::air::Air::default().density()) * cda * v * v;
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
