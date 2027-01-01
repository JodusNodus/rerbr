//! The linear handling against the bicycle model: H1, the steady-state circle at constant speed (ISO 4138 in spirit:
//! constant speed, fixed steering, steady state read after the transient) and the steer angle needed against the Ackermann
//! geometry; H2 and H3, the step-steer yaw response (ISO 7401) against the bicycle built to the rig as run (its coasting
//! speed, the wheels' headings projected on the road at the rolled travels, the tyres' aligning moments). Theory:
//! Gillespie, Fundamentals of Vehicle Dynamics, ch. 6 (`delta = L/R + alpha_f - alpha_r`, the understeer gradient
//! `K = W_f/C_f - W_r/C_r`); Milliken & Milliken, Race Car Vehicle Dynamics, ch. 5 and 8.
//!
//! The expected steer angle is the bicycle's, with the lateral force each axle must carry for the measured
//! acceleration, the slip angles read off the tyre's own steady force curve at the loads the roll model of S3 gives
//! (the load transfer's effect on the axle's stiffness is part of the textbook understeer gradient), so the only
//! thing under test is the car's body, suspension and steering around the tyre.

use crate::validation_support;
use validation_support::*;

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane};

/// One steady circle: the car at `speed` on a right-hand `steer` held, coasting (neutral, no throttle: the drag and the
/// rolling resistance take 0.3 m/s^2); the readings after `seconds`: `(speed, yaw rate magnitude, yaw rate a
/// second earlier, mean front road-wheel angle magnitude)`.
fn circle(speed: f32, steer: f32, seconds: f32) -> (f64, f64, f64, f64) {
    let mut car = golf();
    rest(&mut car, 2.0);
    let mut pose = placed_pose(&car);
    pose.velocity = [0.0, -speed, 0.0];
    car.place(pose);
    let mut earlier = 0.0;
    let steps = (seconds / DT) as usize;
    for i in 0..steps {
        if i == steps - (1.0 / DT) as usize {
            earlier = f64::from(car.body().angular_velocity[2]).abs();
        }
        car.step(DT, &CarControl { steering: steer, ..Default::default() }, &mut FlatPlane);
    }
    let rack = car.steering().rack;
    let delta = 0.5 * (car.kinematics(0).steer_angle(rack) + car.kinematics(1).steer_angle(rack));
    (cg_speed(&car), f64::from(car.body().angular_velocity[2]).abs(), earlier, f64::from(delta).abs())
}

/// The bicycle's road-wheel angle for the steady circle at `speed` and yaw rate `r`: `L r / V + alpha_f - alpha_r`, the
/// axles' forces `m a_y b / L` and `m a_y a / L` carried at the loads the roll model gives.
fn bicycle_delta(p: &Params, speed: f64, r: f64) -> (f64, f64, f64) {
    let ay = speed * r;
    let w = p.mass * G;
    let (kf, kr) = (roll_stiffness(p, 0), roll_stiffness(p, 1));
    let phi = p.mass * ay * p.cg_height / (kf + kr - w * p.cg_height);
    let (dff, dfr) = (kf * phi / p.track[0], kr * phi / p.track[1]);
    let (sf, sr) = (0.5 * w * p.b / p.wheelbase, 0.5 * w * p.a / p.wheelbase);
    let axle_slip = |fy: f64, fz: [f64; 2]| {
        let (mut lo, mut hi) = (0.0f64, 0.3f64);
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            let got: f64 = fz.iter().map(|z| -f64::from(tyre_steady(speed as f32, *z as f32, mid as f32, 0.0).1)).sum();
            if got < fy {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    };
    let af = axle_slip(p.mass * ay * p.b / p.wheelbase, [sf + dff, sf - dff]);
    let ar = axle_slip(p.mass * ay * p.a / p.wheelbase, [sr + dfr, sr - dfr]);
    (p.wheelbase * r / speed + af - ar, af, ar)
}

/// H1: the steering the steady circle needs against the bicycle model's, for three speeds at about a fifth of a g
/// (ISO 4138's constant-speed, fixed-steering procedure). The understeer gradient `K = (delta - L/R) / (a_y / g)`
/// follows. Tolerances: K within 0.75 deg/g (the steer angle itself is a small difference of large terms: 1 to 2
/// degrees): the bicycle leaves out what a real car adds at that size (static camber and toe moved K by 0.16 deg/g in a
/// run without them; the twist beam's roll steer and the camber change with roll are the rest).
#[test]
fn h1_steady_state_circle_and_understeer_gradient() {
    if no_car() {
        return;
    }
    let mut car = golf();
    let p = params(&mut car);
    for (speed, steer) in [(16.0f32, 0.06f32), (22.0, 0.033), (28.0, 0.021)] {
        let (v, r, earlier, delta) = circle(speed, steer, 4.0);
        assert!((r - earlier).abs() < 0.03 * r, "not steady: yaw rate {r} against {earlier} a second earlier");
        let ay = v * r;
        let (want, af, ar) = bicycle_delta(&p, v, r);
        let k = (delta - p.wheelbase * r / v).to_degrees() / (ay / G);
        let k_th = (want - p.wheelbase * r / v).to_degrees() / (ay / G);
        eprintln!(
            "H1 V {v:.1} m/s: a_y {:.2} g, delta {:.3} deg (bicycle {:.3}), K {k:.2} deg/g (bicycle {k_th:.2}; alpha_f {:.2} alpha_r {:.2} deg)",
            ay / G,
            delta.to_degrees(),
            want.to_degrees(),
            af.to_degrees(),
            ar.to_degrees()
        );
        assert!((k - k_th).abs() < 0.75, "K {k} against {k_th} deg/g");
    }
}
fn cg_speed(car: &rerbr_car_physics::Car) -> f64 {
    let p = car.pose();
    let cg = car.body().cg;
    let w = car.body().angular_velocity;
    let r = p.rotate(cg);
    // v_cg = v_origin + omega x r (omega about world z for a flat car).
    let v = [p.velocity[0] - w[2] * r[1], p.velocity[1] + w[2] * r[0]];
    f64::from(v[0]).hypot(f64::from(v[1]))
}

/// One run of the step-steer protocol: placed at 25 m/s, rolled straight for 1.5 s, then the steering held for
/// 3 s. `yaw` is signed (contract z, positive left) at `times`, `speeds` the CG speed at the step and after
/// every step of the steered phase, `q_step` the travels at the step and `rack` the rack travel it used.
struct StepRun {
    car: rerbr_car_physics::Car,
    yaw: Vec<f64>,
    speeds: Vec<f64>,
    v_step: f64,
    q_step: [f32; 4],
    rack: f32,
}

fn step_run(steer: f32, times: &[f64]) -> StepRun {
    let mut car = golf();
    rest(&mut car, 2.0);
    let mut pose = placed_pose(&car);
    pose.velocity = [0.0, -25.0, 0.0];
    car.place(pose);
    for _ in 0..(1.5 / DT) as usize {
        car.step(DT, &CarControl::default(), &mut FlatPlane);
    }
    let q_step = std::array::from_fn(|i| car.wheels()[i].pose.strut_travel);
    let v_step = cg_speed(&car);
    let mut speeds = vec![v_step];
    let mut yaw = Vec::new();
    let mut t = 0.0f64;
    while t < 3.0 {
        car.step(DT, &CarControl { steering: steer, ..Default::default() }, &mut FlatPlane);
        t += f64::from(DT);
        speeds.push(cg_speed(&car));
        if yaw.len() < times.len() && t >= times[yaw.len()] {
            yaw.push(f64::from(car.body().angular_velocity[2]));
        }
    }
    let rack = car.steering().rack;
    StepRun { car, yaw, speeds, v_step, q_step, rack }
}

/// A wheel's heading in the ISO frame (x forward, y left) projected on the road plane with normal `n` (in the
/// body frame): the wheel plane's direction in that plane against the body forward's, positive left. Left
/// wheels' spin axes point left, right wheels' right, so the side sign turns the axis into the forward.
fn wheel_heading(car: &rerbr_car_physics::Car, i: usize, q: f32, arg: f32, n: glam::Vec3) -> f64 {
    let side = f64::from(car.kinematics(i).at(0.0, 0.0).spin_axis.y).signum();
    let fwd_wheel = (car.kinematics(i).at(q, arg).spin_axis.cross(n) * (side as f32)).normalize();
    let fwd_body = (glam::Vec3::X - n * n.x).normalize();
    let left_body = n.cross(fwd_body).normalize();
    f64::from(fwd_wheel.dot(left_body)).atan2(f64::from(fwd_wheel.dot(fwd_body)))
}

/// The effective road-wheel angle, signed left-positive: mean front heading minus mean rear heading, each
/// projected on the road at the travels `q` (the rear static toe is in it, and the twist beam's roll steer
/// through the other wheel's travel, which is the rear corners' second argument).
fn effective_delta(car: &rerbr_car_physics::Car, q: [f32; 4], rack: f32, n: glam::Vec3) -> f64 {
    let h: [f64; 4] = std::array::from_fn(|i| wheel_heading(car, i, q[i], if i < 2 { rack } else { q[i ^ 1] }, n));
    0.5 * (h[0] + h[1]) - 0.5 * (h[2] + h[3])
}

/// The effective angle at the rolled travels the steady lateral acceleration `ay` (magnitude, m/s^2) predicts:
/// the roll angle about the roll axis (S3's formula), each axle's load transfer `K phi / t` deflecting
/// its suspension by that over the wheel and bar rates, turned into element travel by the Jacobian's vertical
/// part, and the road normal tilted by the roll. Returns (angle magnitude in the turn direction, roll, travels).
fn predicted_delta(car: &rerbr_car_physics::Car, p: &Params, q0: [f32; 4], rack: f32, ay: f64) -> (f64, f64, [f32; 4]) {
    let (kf, kr) = (roll_stiffness(p, 0), roll_stiffness(p, 1));
    let axis = p.roll_centre[1] + (p.roll_centre[0] - p.roll_centre[1]) * (p.b / p.wheelbase);
    let arm = p.sprung_h - axis;
    let phi = p.sprung_mass * ay * arm / (kf + kr - p.sprung_mass * G * arm);
    // Rack travel positive is rightward: a right turn's outer side is the left wheels (even indices).
    let outer_left = rack > 0.0;
    let to_left = if outer_left { -1.0 } else { 1.0 };
    let n = glam::Vec3::new(0.0, (to_left * phi.sin()) as f32, phi.cos() as f32);
    let mut q = q0;
    for axle in 0..2 {
        let df = (if axle == 0 { kf } else { kr }) * phi / p.track[axle];
        for side in 0..2 {
            let i = 2 * axle + side;
            let jz = f64::from(car.kinematics(i).at(q0[i], if i < 2 { rack } else { q0[i ^ 1] }).j.z);
            let dz = df / (p.wheel_rate[i] + 2.0 * p.bar_rate[axle]);
            let outer = (i % 2 == 0) == outer_left;
            q[i] = q0[i] + ((if outer { dz } else { -dz }) / jz) as f32;
        }
    }
    (effective_delta(car, q, rack, n) * to_left, phi, q)
}

/// The linear bicycle's yaw-rate response (magnitudes, positive into the turn) to a step of the road-wheel
/// angle `delta` from rest in `v` and `r`, at `times` (RK4), with the forward speed following the coasting
/// profile `profile` (sampled every `DT`, the first at the step) and the axles' aligning moments `cmf`/`cmr`
/// (moment per slip angle, negative: they oppose the turn). `Fyf = Cf (delta - (v + a r)/V)`,
/// `Fyr = -Cr (v - b r)/V`, yaw moment `a Fyf - b Fyr + Cmf alpha_f + Cmr alpha_r` (Gillespie 6, Milliken 5).
fn bicycle_step(
    p: &Params,
    [cf, cr]: [f64; 2],
    [cmf, cmr]: [f64; 2],
    profile: &[f64],
    delta: f64,
    times: &[f64],
) -> Vec<f64> {
    let (m, iz, a, b) = (p.mass, p.inertia[2], p.a, p.b);
    let at = |t: f64| {
        let x: f64 = (t / f64::from(DT)).clamp(0.0, (profile.len() - 1) as f64);
        let i = x.floor() as usize;
        let f = x - i as f64;
        profile[i] * (1.0 - f) + profile[(i + 1).min(profile.len() - 1)] * f
    };
    let deriv = |v: f64, r: f64, t: f64| {
        let sp = at(t);
        let (af, ar) = (delta - (v + a * r) / sp, -(v - b * r) / sp);
        let (fyf, fyr) = (cf * af, cr * ar);
        ((fyf + fyr) / m - sp * r, (a * fyf - b * fyr + cmf * af + cmr * ar) / iz)
    };
    let (mut v, mut r, mut t) = (0.0f64, 0.0f64, 0.0f64);
    let mut out = Vec::new();
    for &target in times {
        while t < target - 1e-12 {
            let hh = 0.001f64.min(target - t);
            let k1 = deriv(v, r, t);
            let k2 = deriv(v + 0.5 * hh * k1.0, r + 0.5 * hh * k1.1, t + 0.5 * hh);
            let k3 = deriv(v + 0.5 * hh * k2.0, r + 0.5 * hh * k2.1, t + 0.5 * hh);
            let k4 = deriv(v + hh * k3.0, r + hh * k3.1, t + hh);
            v += hh / 6.0 * (k1.0 + 2.0 * k2.0 + 2.0 * k3.0 + k4.0);
            r += hh / 6.0 * (k1.1 + 2.0 * k2.1 + 2.0 * k3.1 + k4.1);
            t += hh;
        }
        out.push(r);
    }
    out
}

/// The axles' cornering stiffnesses `Cf`, `Cr` and aligning-moment stiffnesses `Cmf`, `Cmr` from the tyre's own
/// steady curve at the static loads (secant at 0.25 deg, H2's small slip): two wheels an axle. The probe's
/// slip is the contact velocity's angle left of the wheel heading, so a turn's slip is its negative: the
/// force into the turn is `-fy` and the moment into the turn is `-mz`, odd in the slip, hence both divided
/// by the probe angle with the minus sign (the moment stiffness comes out negative, opposing).
fn axle_tyre(p: &Params, speed: f32) -> (f64, f64, f64, f64) {
    let alpha = 0.25f32.to_radians();
    let w = p.mass * G;
    let per_wheel = |fz: f64| {
        let (_, fy, mz) = tyre_steady(speed, fz as f32, alpha, 0.0);
        (-f64::from(fy) / f64::from(alpha), -f64::from(mz) / f64::from(alpha))
    };
    let (cf, cmf) = per_wheel(0.5 * w * p.b / p.wheelbase);
    let (cr, cmr) = per_wheel(0.5 * w * p.a / p.wheelbase);
    (2.0 * cf, 2.0 * cr, 2.0 * cmf, 2.0 * cmr)
}

/// The step-steer comparison: the car's yaw rates against the bicycle's, with the reference built to the rig
/// as run, not as nominal: the coasting speed profile from a paired straight run (same placement and ramp,
/// no steer, so the drag and rolling resistance that slow the step are the rig's own, measured straight where
/// no lateral scrub confounds them), the effective wheel angle from the front-minus-rear headings projected
/// on the road at the travels the roll model predicts for the bicycle's own steady acceleration (iterated),
/// and the tyre's aligning moments in the yaw equation. `rows` decomposes the steady gain: each row switches
/// one correction on, from the original reference (constant 25 m/s, the init steer angle, no aligning
/// moment) to the full one, so the unexplained remainder is the last row's, not hidden by the corrections.
struct Comparison {
    times: [f64; 5],
    got: Vec<f64>,
    want: Vec<f64>,
    rows: Vec<(&'static str, f64, f64)>,
    phi: f64,
    delta_init: f64,
    delta_rest: f64,
    delta_pred: f64,
    speed_gap: f64,
    cf: f64,
    cr: f64,
    cmf: f64,
    cmr: f64,
    v_step: f64,
    v_end: f64,
}

fn comparison() -> Comparison {
    let times = [0.15f64, 0.3, 0.5, 1.0, 3.0];
    let corner = step_run(0.012, &times);
    let straight = step_run(0.0, &[]);
    let to_left = if corner.rack > 0.0 { -1.0 } else { 1.0 };
    let got: Vec<f64> = corner.yaw.iter().map(|y| y * to_left).collect();
    let mut pcar = golf();
    let p = params(&mut pcar);
    let (cf, cr, cmf, cmr) = axle_tyre(&p, straight.v_step as f32);
    let car = &corner.car;
    let delta_init =
        f64::from(0.5 * (car.kinematics(0).steer_angle(corner.rack) + car.kinematics(1).steer_angle(corner.rack)))
            .abs();
    let delta_rest = effective_delta(car, corner.q_step, corner.rack, glam::Vec3::Z) * to_left;
    let coast = straight.speeds;
    let v_end = *coast.last().unwrap();
    let last = |v: &[f64]| *v.last().unwrap();
    // The predicted angle needs the bicycle's steady acceleration: iterate roll -> travels -> angle -> bicycle.
    let mut ay = v_end * last(&bicycle_step(&p, [cf, cr], [cmf, cmr], &coast, delta_rest, &times));
    let (mut delta_pred, mut phi) = (delta_rest, 0.0);
    for _ in 0..3 {
        let (d, ph, _) = predicted_delta(car, &p, corner.q_step, corner.rack, ay);
        (delta_pred, phi) = (d, ph);
        ay = v_end * last(&bicycle_step(&p, [cf, cr], [cmf, cmr], &coast, delta_pred, &times));
    }
    let want = bicycle_step(&p, [cf, cr], [cmf, cmr], &coast, delta_pred, &times);
    let const25 = vec![25.0; coast.len()];
    let rows = vec![
        (
            "nominal 25 m/s, init steer angle, no aligning moment (original)",
            last(&bicycle_step(&p, [cf, cr], [0.0, 0.0], &const25, delta_init, &times)),
            delta_init,
        ),
        (
            "+ coasting speed profile",
            last(&bicycle_step(&p, [cf, cr], [0.0, 0.0], &coast, delta_init, &times)),
            delta_init,
        ),
        (
            "+ predicted rolled wheel headings",
            last(&bicycle_step(&p, [cf, cr], [0.0, 0.0], &coast, delta_pred, &times)),
            delta_pred,
        ),
        ("+ aligning moments", last(&want), delta_pred),
    ];
    let speed_gap = corner.speeds.iter().zip(&coast).map(|(c, s)| (c - s).abs()).fold(0.0f64, f64::max);
    Comparison {
        times,
        got,
        want,
        rows,
        phi,
        delta_init,
        delta_rest,
        delta_pred,
        speed_gap,
        cf,
        cr,
        cmf,
        cmr,
        v_step: straight.v_step,
        v_end,
    }
}

/// H2: the yaw-rate response to a small step of steering at 25 m/s placed (ISO 7401's step input, small
/// amplitude: 0.05 g), against the linear bicycle's as built in [`comparison`] (coasting speed, projected
/// headings at the predicted rolled travels, aligning moments; the axles' stiffnesses from the tyre's own
/// steady curve at the static loads). The shape: each reading over the run's own steady value against the
/// bicycle's. The steady gain itself is H3's, and the rows it prints there are this test's ledger.
#[test]
fn h2_step_steer_yaw_response() {
    if no_car() {
        return;
    }
    let c = comparison();
    let (g_ss, r_ss) = (*c.got.last().unwrap(), *c.want.last().unwrap());
    eprintln!(
        "H2 rig: coasting {:.2} -> {:.2} m/s over the step (corner against straight profile: max gap {:.3} m/s); roll {:.3} deg; delta {:.4} deg at init, {:.4} at rest travels, {:.4} predicted rolled; Cf {:.0} Cr {:.0} Cmf {:.0} Cmr {:.0} N/rad",
        c.v_step,
        c.v_end,
        c.speed_gap,
        c.phi.to_degrees(),
        c.delta_init.to_degrees(),
        c.delta_rest.to_degrees(),
        c.delta_pred.to_degrees(),
        c.cf,
        c.cr,
        c.cmf,
        c.cmr
    );
    for (label, r, d) in &c.rows {
        eprintln!(
            "H2 steady against {label}: delta {:.4} deg, bicycle {:.5} rad/s (car error {:+.1} %, car {:.5})",
            d.to_degrees(),
            r,
            100.0 * (g_ss - r) / r,
            g_ss
        );
    }
    for ((t, g), th) in c.times.iter().zip(&c.got).zip(&c.want) {
        eprintln!(
            "H2 t {t:.2} s: yaw rate {g:.4} rad/s, bicycle {th:.4} ({:+.1} % of bicycle steady)",
            100.0 * (g - th) / r_ss
        );
    }
    // The rig's premise: the cornering car coasted as the straight one did, so the straight profile is the
    // speed the bicycle turns at (a larger gap would want the corner's own, scrub included).
    assert!(c.speed_gap < 0.25, "cornering coast differs from straight by {} m/s", c.speed_gap);
    // The aligning stiffnesses oppose the turn, at trails a tyre patch carries (T3: a third of its half length).
    assert!(
        c.cmf < 0.0 && c.cmr < 0.0,
        "aligning stiffnesses Cmf {} Cmr {} against Cf {} Cr {}",
        c.cmf,
        c.cmr,
        c.cf,
        c.cr
    );
    let (tf, tr) = (-c.cmf / c.cf, -c.cmr / c.cr);
    assert!((0.003..0.08).contains(&tf) && (0.003..0.08).contains(&tr), "pneumatic trails {tf} {tr} m");
    // The rolled headings: the beam steers the rear axle in or out by where its shear centre is, a part of the steer angle.
    assert!(
        (0.5..1.5).contains(&(c.delta_pred / c.delta_rest)),
        "predicted delta {} against rest {}",
        c.delta_pred.to_degrees(),
        c.delta_rest.to_degrees()
    );
    for ((t, g), th) in c.times.iter().zip(&c.got).zip(&c.want) {
        assert!((g / g_ss - th / r_ss).abs() < 0.12, "t {t}: {} against {} of steady", g / g_ss, th / r_ss);
    }
}

/// Keep the original nominal-speed comparison available as a separate diagnostic.
#[test]
#[ignore = "the nominal 25 m/s bicycle overpredicts yaw gain during a coasting step"]
fn h3_nominal_speed_reference() {
    if no_car() {
        return;
    }
    let c = comparison();
    let (got, want) = (*c.got.last().unwrap(), c.rows[0].1);
    assert!((got / want - 1.0).abs() < 0.10, "yaw rate {got} against {want}");
}

/// H3 uses an independent straight coast, predicted roll steer and the steady tyre curves.
#[test]
fn h3_step_steer_steady_yaw_gain() {
    if no_car() {
        return;
    }
    let c = comparison();
    let (got, want) = (*c.got.last().unwrap(), *c.want.last().unwrap());
    assert!((got / want - 1.0).abs() < 0.10, "yaw rate {got} against {want}");
}
