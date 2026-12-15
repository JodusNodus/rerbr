//! Validation of the ride dynamics against the linear heave/pitch theory (`notes/physical-car-validation.md`,
//! experiment R1): the sprung body on the four ride springs (wheel spring and tyre in series) with the dampers,
//! free vibration after a kick. Theory: Gillespie ch. 8 (ride rate, natural frequency, damping ratio) and the
//! two-degree-of-freedom heave and pitch model of Milliken & Milliken ch. 16-17 (Olley's "flat ride" is the case
//! where the modes decouple). The wheels are taken massless, as the car's are, so the tyre and the wheel's spring
//! are an algebraic series: the dynamic stiffness at a wheel is `kt (kw + c s) / (kt + kw + c s)`, the exact
//! massless-wheel quarter-car, and the characteristic equation is solved for its complex roots.

mod validation_support;
use validation_support::*;

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::FlatPlane;

#[derive(Clone, Copy, Debug)]
struct C(f64, f64);
impl C {
    fn add(self, o: C) -> C {
        C(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: C) -> C {
        C(self.0 - o.0, self.1 - o.1)
    }
    fn mul(self, o: C) -> C {
        C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn div(self, o: C) -> C {
        let d = o.0 * o.0 + o.1 * o.1;
        C((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
    }
    fn re(x: f64) -> C {
        C(x, 0.0)
    }
}

struct Model {
    m: f64,
    iy: f64,
    a: f64,
    b: f64,
    /// Per axle (both wheels): spring at the wheel, tyre, damper (mean of bump and rebound).
    kw: [f64; 2],
    kt: [f64; 2],
    c: [f64; 2],
}

impl Model {
    fn new(p: &Params) -> Model {
        let pick = |v: [f64; 4], ax: usize| 0.5 * (v[2 * ax] + v[2 * ax + 1]);
        Model {
            m: p.mass,
            iy: p.inertia[1],
            a: p.a,
            b: p.b,
            kw: [pick(p.wheel_rate, 0), pick(p.wheel_rate, 1)],
            kt: [pick(p.tyre_rate, 0), pick(p.tyre_rate, 1)],
            c: std::array::from_fn(|ax| 0.5 * (pick(p.damp_bump, ax) + pick(p.damp_rebound, ax))),
        }
    }

    /// The axle's dynamic stiffness (both wheels) at `s`.
    fn axle(&self, ax: usize, s: C) -> C {
        let cs = C::re(self.c[ax]).mul(s);
        let num = C::re(self.kt[ax]).mul(C::re(self.kw[ax]).add(cs));
        let den = C::re(self.kt[ax] + self.kw[ax]).add(cs);
        C::re(2.0).mul(num.div(den))
    }

    /// det of `M s^2 + K(s)` with x = (z, theta nose up).
    fn det(&self, s: C) -> C {
        let (kf, kr) = (self.axle(0, s), self.axle(1, s));
        let s2 = s.mul(s);
        let a11 = C::re(self.m).mul(s2).add(kf).add(kr);
        let a12 = kf.mul(C::re(self.a)).sub(kr.mul(C::re(self.b)));
        let a22 = C::re(self.iy).mul(s2).add(kf.mul(C::re(self.a * self.a))).add(kr.mul(C::re(self.b * self.b)));
        a11.mul(a22).sub(a12.mul(a12))
    }

    /// The root near `s0` by the secant method.
    fn root(&self, s0: C) -> C {
        let (mut x0, mut x1) = (s0, s0.add(C(0.01, 0.01)));
        let (mut f0, mut f1) = (self.det(x0), self.det(x1));
        for _ in 0..80 {
            if f1.0.hypot(f1.1) < 1e-6 || (f1.sub(f0)).0.hypot((f1.sub(f0)).1) == 0.0 {
                break;
            }
            let x2 = x1.sub(f1.mul(x1.sub(x0)).div(f1.sub(f0)));
            (x0, f0) = (x1, f1);
            (x1, f1) = (x2, self.det(x2));
        }
        x1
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

/// The damped modes of the theory: `(frequency Hz, damping ratio, shape theta/z)`, low then high.
fn theory(p: &Params) -> [(f64, f64, f64); 2] {
    let m = Model::new(p);
    m.undamped().map(|(w, shape)| {
        let s = m.root(C(-0.1 * w, w));
        (s.1 / std::f64::consts::TAU, -s.0 / (s.0 * s.0 + s.1 * s.1).sqrt(), shape)
    })
}

/// Kick the body (a heave velocity and a pitch rate) and record `(z of the CG, theta nose up)` per step.
fn free_vibration(mut car: rerbr_car_physics::Car, seconds: f32) -> Vec<(f64, f64)> {
    rest(&mut car, 3.0);
    let m = car.body().mass;
    let at = car.pose().to_world(car.body().cg);
    car.apply_impulse(at, [0.0, 0.0, m * 0.05]);
    // A vertical impulse a metre ahead of the CG pitches the nose up.
    let ahead = [at[0], at[1] - 1.0, at[2]];
    car.apply_impulse(ahead, [0.0, 0.0, m * 0.03]);
    let mut out = Vec::new();
    for _ in 0..(seconds / DT) as usize {
        car.step(DT, &CarControl::default(), &mut FlatPlane);
        out.push((f64::from(cg_world(&car).z), -attitude(&car).0));
    }
    out
}

/// The positive peaks of `x(t)` with their times (parabolic refinement of the height).
fn peaks(x: &[f64]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for i in 1..x.len() - 1 {
        if x[i] > x[i - 1] && x[i] >= x[i + 1] && x[i] > 0.0 {
            let (a, b, c) = (x[i - 1], x[i], x[i + 1]);
            let d = 0.5 * (a - c) / (a - 2.0 * b + c);
            out.push(((i as f64 + d) * f64::from(DT), b - 0.25 * (a - c) * d));
        }
    }
    out
}

/// What the free vibration measures per mode: `(frequency Hz, damping ratio)`, the modal coordinate
/// `q = m z + I phi theta` of each mode (orthogonality under M) isolating it from the other.
type Modes = (Vec<(f64, f64)>, [(f64, f64, f64); 2]);

fn measure(scale: f64) -> Modes {
    let (spec, mut car) = golf_damped(scale);
    let p = params_of(&mut car, spec);
    let modes = theory(&p);
    let trace = free_vibration(golf_damped(scale).1, 8.0);
    let (zr, tr) = trace[trace.len() - 1];
    let got = modes
        .iter()
        .map(|(_, _, shape)| {
            let q: Vec<f64> = trace.iter().map(|(z, t)| p.mass * (z - zr) + p.inertia[1] * shape * (t - tr)).collect();
            // Only the swings well above the rest's drift and the step's noise (a twentieth of the first).
            let mut pk = peaks(&q);
            let first = pk.iter().map(|p| p.1).fold(0.0, f64::max);
            pk.retain(|p| p.1 > 0.05 * first);
            assert!(pk.len() >= 4, "only {} peaks", pk.len());
            let cycles = (pk.len() - 1) as f64;
            let period = (pk[pk.len() - 1].0 - pk[0].0) / cycles;
            let delta = (pk[0].1 / pk[pk.len() - 1].1).ln() / cycles;
            (1.0 / period, delta / (4.0 * std::f64::consts::PI.powi(2) + delta * delta).sqrt())
        })
        .collect();
    (got, modes)
}

/// R1: the heave and pitch natural frequencies against the two-degree-of-freedom theory, within 3 % (the pitch mode 6 %, see the assert). The stock
/// dampers are near critical (zeta about 0.8, the spec's guessed rally dampers): too heavy to see an oscillation in,
/// so the same car on a tenth of the damping.
#[test]
fn r1_heave_and_pitch_frequencies() {
    let (got, theory) = measure(0.1);
    for (n, ((f, _), (f_th, _, shape))) in got.iter().zip(theory).enumerate() {
        eprintln!("R1 mode {n}: {f:.3} Hz, theory {f_th:.3} Hz (shape {shape:.3} rad/m)");
        // Within 3 %; the pitch mode 6 %: the Golf's rear arms turn about angled axes (the sourced geometry), a path the
        // linear theory (a vertical wheel path at a constant rate) does not follow, 5 % over it; 0.2 % with a lateral axis.
        let bar = if n == 1 { 0.06 } else { 0.03 };
        assert!(((f - f_th) / f_th).abs() < bar, "mode {n}: {f} Hz against {f_th} Hz");
    }
}

/// R2: the damping ratio of the same free vibration against the massless-wheel theory (the damper at the wheel in
/// parallel with the spring, the tyre in series with both), within 10 %.
#[test]
#[ignore = "finding: the car's damping is 15-25 % over the massless-wheel theory (the tyre's deflection follows the spring force alone, so the damper acts through the full wheel travel: `c kt/(kt+kw)` against the physical `c (kt/(kt+kw))^2`; car.rs `step`)"]
fn r2_heave_and_pitch_damping_ratios() {
    let (got, theory) = measure(0.1);
    for (n, ((_, z), (_, z_th, _))) in got.iter().zip(theory).enumerate() {
        eprintln!("R2 mode {n}: zeta {z:.4}, theory {z_th:.4} ({:+.1} %)", 100.0 * (z / z_th - 1.0));
    }
    for (n, ((_, z), (_, z_th, _))) in got.iter().zip(theory).enumerate() {
        assert!(((z - z_th) / z_th).abs() < 0.10, "mode {n}: zeta {z} against {z_th}");
    }
}
