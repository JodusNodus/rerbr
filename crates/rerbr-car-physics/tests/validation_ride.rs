//! The ride against the linear heave and pitch theory: the sprung body on the four ride springs (wheel spring and tyre
//! in series) with the dampers, free vibration after a kick. Theory: Gillespie, Fundamentals of Vehicle Dynamics, ch. 5
//! and 8 (ride rate, natural frequency, damping ratio) and the two-degree-of-freedom heave and pitch model of Milliken
//! & Milliken, Race Car Vehicle Dynamics, ch. 16-17 (Olley's "flat ride" is the case where the modes decouple), on the
//! sprung body (the car less its hubs, the centre of gravity and pitch inertia of what is left). R1 checks the
//! frequencies, R2 the damping and the step's own, D1 a damper's curve. Each wheel is the quarter car's hub: its spring and
//! damper carry the body against the hub, which the tyre holds to the ground (Gillespie ch. 5, 8). The theory swings from
//! the car's own kick and is read as the car is: the two modes lie close and beat, which a reading of either alone feels.

use crate::validation_support;
use validation_support::*;

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane};

struct Model {
    m: f64,
    iy: f64,
    a: f64,
    b: f64,
    /// Per axle (both wheels): spring at the wheel, tyre, damper (mean of bump and rebound).
    kw: [f64; 2],
    kt: [f64; 2],
    c: [f64; 2],
    /// The hub's mass per wheel.
    mu: [f64; 2],
}

impl Model {
    fn new(p: &Params) -> Model {
        let pick = |v: [f64; 4], ax: usize| 0.5 * (v[2 * ax] + v[2 * ax + 1]);
        Model {
            m: p.sprung_mass,
            iy: p.sprung_iy,
            a: p.sprung_a,
            b: p.sprung_b,
            mu: [0.5 * (p.unsprung[0] + p.unsprung[1]), 0.5 * (p.unsprung[2] + p.unsprung[3])],
            kw: std::array::from_fn(|ax| pick(p.wheel_rate, ax) + pick(p.patch_rate, ax)),
            kt: [pick(p.tyre_rate, 0), pick(p.tyre_rate, 1)],
            c: std::array::from_fn(|ax| 0.5 * (pick(p.damp_bump, ax) + pick(p.damp_rebound, ax))),
        }
    }

    /// Its free swing from `z` and `theta` off rest at the rates `vz` and `w`: `(z, theta)` each `dt` for `steps`.
    fn swing(&self, [z, theta]: [f64; 2], [vz, w]: [f64; 2], dt: f64, steps: usize) -> Vec<(f64, f64)> {
        const FINE: usize = 100;
        let h = dt / FINE as f64;
        let (mut x, mut v) = ([z, theta, 0.0, 0.0], [vz, w, 0.0, 0.0]);
        let arms = [self.a, -self.b];
        let mut out = Vec::new();
        for _ in 0..steps {
            out.push((x[0], x[1]));
            for _ in 0..FINE {
                // Both wheels' push on the body at each axle.
                let push: [f64; 2] = std::array::from_fn(|k| {
                    let (up, rate) = (x[2 + k] - x[0] - arms[k] * x[1], v[2 + k] - v[0] - arms[k] * v[1]);
                    2.0 * (self.kw[k] * up + self.c[k] * rate)
                });
                v[0] += h * (push[0] + push[1]) / self.m;
                v[1] += h * (arms[0] * push[0] + arms[1] * push[1]) / self.iy;
                for k in 0..2 {
                    v[2 + k] += h * (-2.0 * self.kt[k] * x[2 + k] - push[k]) / (2.0 * self.mu[k]);
                }
                (0..4).for_each(|i| x[i] += h * v[i]);
            }
        }
        out
    }

    /// The undamped frequencies (rad/s) and mode shapes (theta per unit z) at the static stiffness: the rates the
    /// car's springs have at low frequency.
    fn undamped(&self) -> [(f64, f64); 2] {
        let ser = |ax: usize| 2.0 * self.kw[ax] * self.kt[ax] / (self.kw[ax] + self.kt[ax]);
        let (kf, kr) = (ser(0), ser(1));
        let (k11, k12, k22) = (kf + kr, kf * self.a - kr * self.b, kf * self.a * self.a + kr * self.b * self.b);
        // eigen of M^-1 K: [[k11/m, k12/m],[k12/iy, k22/iy]]
        let (p, q, r, t) = (k11 / self.m, k12 / self.m, k12 / self.iy, k22 / self.iy);
        let tr = p + t;
        let det = p * t - q * r;
        let disc = (tr * tr / 4.0 - det).sqrt();
        [tr / 2.0 - disc, tr / 2.0 + disc].map(|l| (l.sqrt(), (l - p) / q))
    }
}

/// Kick the body (a heave velocity and a pitch rate) and record `(z of the CG, theta nose up)` per step.
fn free_vibration(mut car: rerbr_car_physics::Car, seconds: f32, dt: f32) -> Vec<(f64, f64)> {
    // Placed at the stock car's rest height (a car dropped from the init pose rings at centimetres for seconds, and
    // the tyre's nonlinearity would be in the decay), settled a second.
    let mut stock = golf();
    rest(&mut stock, 3.0);
    let mut pose = placed_pose(&car);
    pose.position[2] = stock.pose().position[2];
    car.place(pose);
    let m = car.body().mass;
    // Pushed along at a crawl: at rest what drags on the wheels would hold them, and the body pitch against the road; at
    // speed the tyres would no longer hold the car sideways.
    let step = |car: &mut rerbr_car_physics::Car| {
        let (pose, cg) = (car.pose(), car.collision_body().cg);
        let push = 2.0 * m * (0.2 - pose.speed()) * dt;
        car.apply_impulse(pose.to_world(cg), pose.forward().map(|f| push * f));
        car.step(dt, &CarControl::default(), &mut FlatPlane);
    };
    for _ in 0..(1.0 / dt) as usize {
        step(&mut car);
    }
    let at = car.pose().to_world(car.collision_body().cg);
    car.apply_impulse(at, [0.0, 0.0, m * 0.05]);
    // One up a metre ahead of the CG and one down a metre behind it pitch the nose up.
    for ahead in [1.0, -1.0] {
        car.apply_impulse([at[0], at[1] - ahead, at[2]], [0.0, 0.0, ahead * m * 0.04]);
    }
    let mut out = Vec::new();
    for _ in 0..(seconds / dt) as usize {
        step(&mut car);
        out.push((f64::from(car.pose().to_world(car.collision_body().cg)[2]), -attitude(&car).0));
    }
    out
}

/// The local maxima of `x(t)` with their times (parabolic refinement of the height).
fn peaks(x: &[f64], dt: f32) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for i in 1..x.len() - 1 {
        if x[i] > x[i - 1] && x[i] >= x[i + 1] {
            let (a, b, c) = (x[i - 1], x[i], x[i + 1]);
            let d = 0.5 * (a - c) / (a - 2.0 * b + c);
            out.push(((i as f64 + d) * f64::from(dt), b - 0.25 * (a - c) * d));
        }
    }
    out
}

/// The heave and the pitch mode of a free vibration about its last place, `(frequency Hz, damping ratio)`: the modal
/// coordinate `q = m z + I phi theta` of each mode (orthogonality under M) isolates it from the other.
fn read(trace: &[(f64, f64)], model: &Model, dt: f32) -> [(f64, f64); 2] {
    let (zr, tr) = trace[trace.len() - 1];
    model.undamped().map(|(_, shape)| {
        let q: Vec<f64> = trace.iter().map(|(z, t)| model.m * (z - zr) + model.iy * shape * (t - tr)).collect();
        // The final sample can still be oscillating. Measure each swing
        // peak to following trough so a constant offset cancels in the
        // logarithmic decrement, even at very low damping.
        let inverted: Vec<_> = q.iter().map(|v| -v).collect();
        let mut lows = peaks(&inverted, dt).into_iter().peekable();
        let mut pk: Vec<_> = peaks(&q, dt)
            .into_iter()
            .filter_map(|(t, y)| {
                while lows.peek().is_some_and(|p| p.0 < t) {
                    lows.next();
                }
                lows.next().map(|(_, depth)| (t, y + depth))
            })
            .collect();
        // Only the swings well above the step's noise (a twentieth of the first).
        let first = pk.iter().map(|p| p.1).fold(0.0, f64::max);
        pk.retain(|p| p.1 > 0.05 * first);
        assert!(pk.len() >= 4, "only {} peaks", pk.len());
        let cycles = (pk.len() - 1) as f64;
        let period = (pk[pk.len() - 1].0 - pk[0].0) / cycles;
        let delta = (pk[0].1 / pk[pk.len() - 1].1).ln() / cycles;
        (1.0 / period, delta / (4.0 * std::f64::consts::PI.powi(2) + delta * delta).sqrt())
    })
}

/// The modes of the Golf on `scale` of its dampers at the step `dt`, and of the theory kicked as it was.
fn measure(scale: f64, dt: f32) -> [[(f64, f64); 2]; 2] {
    let (spec, mut car) = golf_damped(scale);
    let model = Model::new(&params_of(&mut car, spec));
    let trace = free_vibration(golf_damped(scale).1, 8.0, dt);
    let (rest, step) = (trace[trace.len() - 1], f64::from(dt));
    let off = |i: usize| [trace[i].0 - rest.0, trace[i].1 - rest.1];
    let rate = [0, 1].map(|k| (off(1)[k] - off(0)[k]) / step);
    let theory = model.swing(off(0), rate, step, trace.len());
    [&trace, &theory].map(|t| read(t, &model, dt))
}

/// R1: the heave and pitch natural frequencies against the two-degree-of-freedom theory, within 3 %. The stock
/// dampers are near critical (zeta about 0.8, the spec's guessed rally dampers): too heavy to see an oscillation in,
/// so the same car on a tenth of the damping.
#[test]
fn r1_heave_and_pitch_frequencies() {
    if no_car() {
        return;
    }
    let [got, theory] = measure(0.1, DT);
    for (n, ((f, _), (f_th, _))) in got.into_iter().zip(theory).enumerate() {
        eprintln!("R1 mode {n}: {f:.3} Hz, theory {f_th:.3} Hz");
        assert!(((f - f_th) / f_th).abs() < 0.03, "mode {n}: {f} Hz against {f_th} Hz");
    }
}

/// R2: heave and pitch damping at 1.75 ms against theory. With the dampers
/// nearly off, bound numerical damping in both modes at the 7 ms step.
#[test]
fn r2_heave_and_pitch_damping_ratios() {
    if no_car() {
        return;
    }
    let [got, theory] = measure(0.1, 0.00175);
    for (n, ((_, z), (_, z_th))) in got.into_iter().zip(theory).enumerate() {
        eprintln!("R2 mode {n} at 1.75 ms: zeta {z:.4}, theory {z_th:.4} ({:+.1} %)", 100.0 * (z / z_th - 1.0));
        assert!(((z - z_th) / z_th).abs() < 0.10, "mode {n}: zeta {z} against {z_th}");
    }
    let [floor, _] = measure(0.001, DT);
    for (n, (_, z)) in floor.into_iter().enumerate() {
        eprintln!("R2 numerical damping at 7 ms, mode {n}: zeta {z:.4}");
        assert!(z < 0.03, "mode {n}: floor {z}");
    }
}

/// D1: a damper dyno on the Golf's front-left corner. The force over a sweep of speeds against the textbook
/// two-slope curve (slow rate to the knee, the fast rate as the slope past it; Dixon, "The Shock Absorber
/// Handbook" ch. 4, and NGP's and AC's own form) from the spec's rates. The Golf's spec states no fast stage, so
/// one is given here: a bump knee at 0.1 m/s and a rebound knee at 0.15 m/s.
#[test]
fn d1_damper_dyno_follows_the_two_slope_curve() {
    if no_car() {
        return;
    }
    let mut spec = golf_resolved();
    let c = &mut spec.corners[0];
    c.fast_bump_damping = Some(3000.0);
    c.fast_bump_threshold = Some(0.1);
    c.fast_rebound_damping = Some(5000.0);
    c.fast_rebound_threshold = Some(0.15);
    let (bump, rebound) = (c.bump_damping.unwrap(), c.rebound_damping.unwrap());
    let car = rerbr_car_physics::build_with(
        &spec,
        rerbr_car_physics::BuildOptions { variant: None, setup: None, ..Default::default() },
    )
    .expect("builds");
    let corner = car.corner(0);
    let hand =
        |slow: f64, fast: f64, knee: f64, v: f64| if v > knee { slow * knee + fast * (v - knee) } else { slow * v };
    let mut last = f64::NEG_INFINITY;
    for i in -100..=100 {
        let v = i as f64 * 0.01;
        // The element at mid travel (off the bump rubber and the droop strap); the spring's part is the static force.
        let force = (corner.damping_force(0.0, v as f32)) as f64;
        let want = if v > 0.0 { hand(bump, 3000.0, 0.1, v) } else { -hand(rebound, 5000.0, 0.15, -v) };
        assert!((force - want).abs() <= 1e-4 * want.abs().max(1.0) + 0.05, "v {v}: {force} against {want}");
        assert!(force >= last, "monotone at {v}");
        last = force;
    }
}
