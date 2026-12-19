//! Validation against textbook statics (`notes/physical-car-validation.md`, experiments S1-S4): axle loads from the
//! centre of gravity, longitudinal load transfer and pitch gradient under a steady deceleration, lateral load
//! transfer, its split by roll stiffness and the roll gradient in a steady cornering force. The expected values are
//! closed forms from Gillespie (Fundamentals of Vehicle Dynamics, ch. 3, 8, 10) and Milliken & Milliken (ch. 16-18)
//! on the car's own spec; nothing is read from NGP.
//!
//! The steady force is a force at the centre of gravity (a d'Alembert stand-in for the acceleration), held in
//! equilibrium by the tyres: for the longitudinal case the wheels are locked by the brake (a static force on the
//! tyre), for the lateral case the tyres' own lateral force.

mod validation_support;
use validation_support::*;

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::Car;

fn weight(p: &Params) -> f64 {
    p.mass * G
}

/// Hold the car with a steady horizontal force `accel` m/s^2 along world `dir` at the sprung body's CG for `seconds`
/// (the body's mass times `accel`: the hubs are not pushed, so their inertia is no part of the load transfer),
/// `control` applied, and return it settled.
fn hold(car: &mut Car, dir: [f64; 3], accel: f64, control: CarControl, seconds: f32) {
    car.place(placed_pose(car));
    let m = f64::from(car.body().mass);
    let steps = (seconds / DT) as usize;
    for k in 0..steps {
        if k == steps / 2 || k == 3 * steps / 4 {
            car.relax_tyres();
        }
        let at = car.pose().to_world(car.sprung_cg());
        let j = |d: f64| (m * accel * d * f64::from(DT)) as f32;
        car.apply_impulse(at, [j(dir[0]), j(dir[1]), j(dir[2])]);
        car.step(DT, &control, &mut FlatPlane);
    }
}

fn loads(car: &Car) -> [f64; 4] {
    let w = car.wheels();
    std::array::from_fn(|i| f64::from(w[i].load))
}

fn rel(got: f64, want: f64) -> f64 {
    (got - want) / want
}

/// S1: at rest the axle loads are `W b / L` and `W a / L` (Gillespie 3.1), left and right equal for a car
/// symmetric about its centre line, the loads sum to the weight.
#[test]
fn s1_static_axle_loads_follow_the_cg() {
    let mut car = golf();
    let p = params(&mut car);
    rest(&mut car, 3.0);
    let l = loads(&car);
    let w = weight(&p);
    let front = l[0] + l[1];
    let rear = l[2] + l[3];
    let (want_f, want_r) = (w * p.b / p.wheelbase, w * p.a / p.wheelbase);
    eprintln!("S1 front {front:.0} N (theory {want_f:.0}), rear {rear:.0} N ({want_r:.0}), sides {:?}", l);
    assert!(rel(front, want_f).abs() < 0.01, "front axle {front} against {want_f}");
    assert!(rel(rear, want_r).abs() < 0.01, "rear axle {rear} against {want_r}");
    assert!(rel(l[0], l[1]).abs() < 0.01 && rel(l[2], l[3]).abs() < 0.01, "left and right differ: {l:?}");
}

/// S2: a steady deceleration `a` moves `m a h / L` from the rear axle to the front (Gillespie 3.2; Milliken 16),
/// and pitches the body by the transferred load over the axles' ride rates: the nose dips
/// `dF / (2 L) (1/k_f + 1/k_r)` (small angles, the rates the wheel's spring and the tyre in series).
#[test]
fn s2_braking_load_transfer_and_pitch_gradient() {
    let mut car = golf();
    let p = params(&mut car);
    let w = weight(&p);
    let decel = 0.5 * G;
    rest(&mut car, 2.0);
    let (pitch0, _) = attitude(&car);
    // The wheels held by the brake pedal; the d'Alembert force of a deceleration points forward (the car faces -Y).
    hold(&mut car, [0.0, -1.0, 0.0], decel, CarControl { brake: 1.0, ..Default::default() }, 4.0);
    let l = loads(&car);
    let transfer = p.sprung_mass * decel * p.sprung_h / p.wheelbase;
    let front = l[0] + l[1];
    let (want_f, want_r) = (w * p.b / p.wheelbase + transfer, w * p.a / p.wheelbase - transfer);
    eprintln!(
        "S2 front {front:.0} N (theory {want_f:.0}), rear {:.0} ({want_r:.0}), transfer {transfer:.0}",
        l[2] + l[3]
    );
    assert!((front - want_f).abs() < 0.02 * transfer, "front {front} against {want_f}");
    assert!((l[2] + l[3] - want_r).abs() < 0.02 * transfer, "rear {} against {want_r}", l[2] + l[3]);
    let pitch = attitude(&car).0 - pitch0;
    // The body's drop at each axle: the element's compression over the wheel's path plus the tyre's deflection. The
    // element carries `Fn j_z + Ft j_x` (virtual work through the wheel's path): the rear trailing arm moves the wheel
    // forward as it rises (`j_x`), so the braking force on the wheel (taken as `a/g` of its load, the tyres equally
    // used) unloads the spring: the textbook anti-lift of a trailing arm (Gillespie 14, Reimpell). The front strut
    // moves straight up and has none.
    let spec = golf_resolved();
    let static_load = [0.3118, 0.3118, 0.1882, 0.1882].map(|s| s * w);
    let drop = |i: usize| {
        let q = car.wheels()[i].pose.strut_travel;
        let other = if i < 2 { 0.0 } else { car.wheels()[i ^ 1].pose.strut_travel };
        let j = car.kinematics(i).at(q, other).j;
        // The braking force acts at the contact point, which the knuckle's turn (caster change, the arm's swing)
        // moves differently from the wheel centre.
        let jx = f64::from(contact_jacobian(&car, i, q, other, 0.2885).x);
        let jz = f64::from(j.z);
        let dfn = if i < 2 { 0.5 * transfer } else { -0.5 * transfer };
        let ft = decel / G * (static_load[i] + dfn);
        let dq = (dfn * jz - ft * jx) / spec.corners[i].spring_rate.unwrap();
        jz * dq + dfn / p.tyre_rate[i]
    };
    let want = (drop(0) - drop(2)) / p.wheelbase;
    eprintln!(
        "S2 pitch {:.3} deg, theory {:.3} deg ({:.2} deg/g)",
        pitch.to_degrees(),
        want.to_degrees(),
        want.to_degrees() / (decel / G)
    );
    // 12 %: the theory has no lateral tyre forces; the rear arms' angled axes turn the camber thrust and the toe's
    // sideforce into a jacking (the contact point moves sideways as it rises), a few percent of the spring force.
    assert!(rel(pitch, want).abs() < 0.12, "pitch {} deg against {} deg", pitch.to_degrees(), want.to_degrees());
}

/// S3: a steady lateral force `a` (the car's centripetal acceleration seen from the body) rolls the body by
/// `phi = m a h / (K_f + K_r - W h)` (Gillespie 8.x with the roll axis through the two roll centres: `h` is the CG's height above it) and shifts load `K_axle phi / t` at each wheel.
#[test]
fn s3_lateral_load_transfer_roll_gradient_and_split() {
    let mut car = golf();
    let p = params(&mut car);
    let accel = 0.3 * G;
    rest(&mut car, 2.0);
    let roll0 = attitude(&car).1;
    hold(&mut car, [1.0, 0.0, 0.0], accel, CarControl::default(), 5.0);
    let l = loads(&car);
    let (kf, kr) = (roll_stiffness(&p, 0), roll_stiffness(&p, 1));
    // The roll axis through the two roll centres, at the CG's place along the wheelbase.
    let axis = p.roll_centre[1] + (p.roll_centre[0] - p.roll_centre[1]) * (p.b / p.wheelbase);
    // The body's lateral inertia force acts through the springs about the roll axis (the hubs are not pushed).
    let arm = p.sprung_h - axis;
    let w_s = p.sprung_mass * G;
    // Each axle's geometric transfer (through its roll centre, past the springs) still deflects its tyres, and the body
    // rolls with them: per axle the tyres (`K_t = k_t t^2 / 2`) carry the elastic and the geometric moment, the
    // suspension the elastic one alone, so the elastic moment is `K_a (phi - M_geo / K_t)` with `K_a` the two in series.
    let (share_f, share_r) = (p.b / p.wheelbase, p.a / p.wheelbase);
    let geo = [share_f, share_r].map(|s| s * p.sprung_mass * accel);
    let geo = [geo[0] * p.roll_centre[0], geo[1] * p.roll_centre[1]];
    let tyre_k = |a: usize| 0.5 * p.tyre_rate[2 * a] * p.track[a] * p.track[a];
    let lag = [kf * geo[0] / tyre_k(0), kr * geo[1] / tyre_k(1)];
    let phi = (p.sprung_mass * accel * arm + lag[0] + lag[1]) / (kf + kr - w_s * arm);
    let roll = attitude(&car).1 - roll0;
    eprintln!(
        "S3 roll {:.3} deg, theory {:.3} deg ({:.2} deg/g), K {kf:.0} / {kr:.0} N m/rad",
        roll.abs().to_degrees(),
        phi.to_degrees(),
        phi.to_degrees() / (accel / G)
    );
    // The wheel pairs: the left side gains (a push to the left seen as a right turn), the right loses.
    let front = 0.5 * (l[0] - l[1]);
    let rear = 0.5 * (l[2] - l[3]);
    // Each axle carries its share of the lateral force through its roll centre (geometric transfer), the rest by roll.
    let want_f = (kf * phi - lag[0] + geo[0]) / p.track[0];
    let want_r = (kr * phi - lag[1] + geo[1]) / p.track[1];
    eprintln!(
        "S3 transfer per wheel front {front:.0} N (theory {want_f:.0}), rear {rear:.0} N ({want_r:.0}); loads {l:?}"
    );
    assert!(rel(front, want_f).abs() < 0.07, "front transfer {front} against {want_f}");
    assert!(rel(rear, want_r).abs() < 0.07, "rear transfer {rear} against {want_r}");
    // 7 %: with the tyres' share of the geometric transfer in the theory the roll is 2.4 % over it on the Golf's stated
    // 250 kN/m (the 7-10 % "remainder" before was that term, growing with the tyre's compliance).
    assert!(rel(roll.abs(), phi).abs() < 0.07, "roll {} deg against {} deg", roll.abs().to_degrees(), phi.to_degrees());
    // The total, independent of the split: sum over the axles of the wheel's gain times the track is the moment.
    let moment = p.track[0] * front + p.track[1] * rear;
    let want_m = p.sprung_mass * accel * p.sprung_h + w_s * arm * phi;
    assert!(rel(moment, want_m).abs() < 0.03, "total roll moment {moment} against {want_m}");
}

/// Reassemble the spec's pitch inertia at the init pose from the hubs and the collision body.
#[test]
fn sprung_pitch_inertia_is_about_the_sprung_centre() {
    let mut car = golf();
    let expected = params_of(&mut car, golf_resolved()).sprung_iy;
    car.place(placed_pose(&car));
    let body = car.collision_body();
    assert!((f64::from(body.inertia[1]) - expected).abs() < 0.001);
    car.apply_impulse(car.pose().to_world(body.cg), [0.0, -1000.0, 0.0]);
    assert!(car.body().angular_velocity.iter().all(|w| w.abs() < 1e-5));
}
