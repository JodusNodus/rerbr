//! One implicit rotational step. For a trial crank impulse, solve the two axle
//! carriers and their centre coupling. Each axle solves both brakes and its
//! diff together. The clutch therefore sees the final wheel speeds, including
//! any locks or breakaways. Impulses are N m s, speeds rad/s. Use f64 inside
//! the solve so cancellation at a held brake does not feed the next constraint.

use super::{bite_fraction, Step};
use crate::brakes::wheel_brake_torque;
use crate::driveline::axle_weights;
use crate::driveline::diff::Coupling;

pub(super) struct Solution {
    pub spins: [f32; 4],
    pub engine: f32,
    pub torque: f32,
}

/// A friction constraint takes the impulse that cancels relative speed, up
/// to its capacity. Interpolation solves a linear branch in one trial. When
/// brakes or locks change branch, safeguard the bracket with bisection.
fn constrain(limit: f64, evaluate: impl Fn(f64) -> (f64, [f64; 4])) -> (f64, [f64; 4]) {
    const TOL: f64 = 1e-8;
    let (mut a, mut b) = (0.0, limit);
    let (mut fa, free) = evaluate(a);
    if b == 0.0 || fa.abs() < TOL {
        return (a, free);
    }
    b = b.copysign(fa);
    let (mut fb, mut out) = evaluate(b);
    if fb.abs() < TOL || fb.signum() == fa.signum() {
        return (b, out);
    }
    for i in 0..80 {
        let t = if i >= 3 && i % 2 == 1 { 0.5 } else { fa / (fa - fb) };
        let x = a + (b - a) * t;
        let (f, spins) = evaluate(x);
        if f.abs() < TOL {
            return (x, spins);
        }
        if f.signum() == fa.signum() {
            (a, fa) = (x, f);
        } else {
            (b, fb, out) = (x, f, spins);
        }
    }
    (b, out)
}

/// Brake impulse opposes the momentum after all other impulses. At rest it
/// takes exactly the available momentum, up to the calliper's limit.
fn braked(p: f64, brake: f64, inertia: f64) -> f64 {
    (p - p.clamp(-brake, brake)) / inertia
}

struct Axle {
    momentum: [f64; 2],
    inertia: [f64; 2],
    brake: [f64; 2],
    // Carrier speed and drive impulse use the same weights (virtual work).
    weights: [f64; 2],
    diff: Coupling,
}

impl Axle {
    fn new(momentum: [f64; 2], inertia: [f64; 2], brake: [f64; 2], mask: usize) -> Self {
        let weights = axle_weights(mask);
        Self { momentum, inertia, brake, weights, diff: Coupling::default() }
    }

    fn speed(&self, w: [f64; 2]) -> f64 {
        self.weights[0] * w[0] + self.weights[1] * w[1]
    }

    fn solve(&self, drive: f64, limit: f64) -> [f64; 2] {
        let left = self.momentum[0] + self.weights[0] * drive;
        let right = self.momentum[1] + self.weights[1] * drive;
        let at =
            |j| [braked(left - j, self.brake[0], self.inertia[0]), braked(right + j, self.brake[1], self.inertia[1])];
        if limit.is_finite() {
            let free = at(0.0);
            let delta = free[0] - free[1];
            if limit == 0.0 || delta == 0.0 {
                return free;
            }
            let sliding = at(limit.copysign(delta));
            if (sliding[0] - sliding[1]) * delta > 0.0 {
                return sliding;
            }
        }
        // The lock can equalise the speeds. Its internal impulse cancels in
        // the sum, so both brakes are available to hold the common speed.
        [braked(left + right, self.brake[0] + self.brake[1], self.inertia[0] + self.inertia[1]); 2]
    }
}

struct Wheels {
    front: Axle,
    rear: Axle,
    centre: Coupling,
    // At this transfer even the faster carrier must have crossed zero.
    bound: f64,
}

impl Wheels {
    fn new(p: [f64; 4], inertia: [f64; 4], brake: [f64; 4], mask: usize) -> Self {
        let axle =
            |i: usize| Axle::new([p[i], p[i + 1]], [inertia[i], inertia[i + 1]], [brake[i], brake[i + 1]], mask >> i);
        Self {
            front: axle(0),
            rear: axle(2),
            centre: Coupling::default(),
            bound: 2.0 * p.into_iter().map(f64::abs).fold(0.0, f64::max),
        }
    }

    fn solve(&self, shaft: f64, rear_share: f64) -> [f64; 4] {
        let front = shaft * (1.0 - rear_share);
        let rear = shaft * rear_share;
        let limit = if self.front.weights == [0.0; 2] || self.rear.weights == [0.0; 2] {
            0.0
        } else {
            self.centre.limit(shaft).min(self.bound + shaft.abs())
        };
        let (_, spins) = constrain(limit, |transfer| {
            let f = front - transfer;
            let r = rear + transfer;
            let a = self.front.solve(f, self.front.diff.limit(f));
            let b = self.rear.solve(r, self.rear.diff.limit(r));
            (self.front.speed(a) - self.rear.speed(b), [a[0], a[1], b[0], b[1]])
        });
        spins
    }
}

impl Step<'_> {
    fn wheels(&self) -> Wheels {
        let dt = f64::from(self.dt);
        let inertia = self.wheel_inertias.map(f64::from);
        let momentum = std::array::from_fn(|i| {
            inertia[i] * f64::from(self.spins[i])
                + dt * f64::from(self.rolling_moments[i] - self.radii[i] * self.forward_forces[i])
        });
        let brake = std::array::from_fn(|i| {
            dt * f64::from(
                wheel_brake_torque(i, self.pedals.brake, self.pedals.hand, self.brake_max[i], self.handbrake_rear)
                    .max(0.0),
            )
        });
        let mask = self.path.mask;
        let mut wheels = Wheels::new(momentum, inertia, brake, mask);
        let live = self.d.live();
        let speed = live.iter().map(|&i| (self.spins[i] * self.radii[i]).abs()).sum::<f32>() / live.len().max(1) as f32;
        let lock = |i, delta| self.d.diff(i).coupling(delta, self.pedals.throttle, self.pedals.brake, speed, self.dt);
        let [a, b, c, d] = *self.spins;
        if mask & 3 == 3 {
            wheels.front.diff = lock(1, a - b);
        }
        if mask & 12 == 12 {
            wheels.rear.diff = lock(2, c - d);
        }
        let released = self.d.centre_release.is_some_and(|level| self.pedals.hand >= level);
        if !released {
            let delta = wheels.front.speed([a.into(), b.into()]) - wheels.rear.speed([c.into(), d.into()]);
            wheels.centre = lock(0, delta as f32);
        }
        wheels
    }

    pub(super) fn solve(&self, ratio: f32, engine_pred: f32, shift: f32) -> Solution {
        let d = self.d;
        let wheels = self.wheels();
        let engine = f64::from(engine_pred);
        let inv_engine = 1.0 / f64::from(d.engine_inertia);
        let ratio = f64::from(ratio);
        let efficiency = f64::from(d.efficiency);
        // A lost axle reduces the available torque. Normalise both the speed
        // and impulse over the surviving paths, including on overrun.
        let capacity = if ratio == 0.0 || efficiency == 0.0 {
            0.0
        } else {
            self.path.capacity
                * f64::from(d.clutch_capacity * d.fx.clutch * shift * bite_fraction(self.control.clutch))
                * f64::from(self.dt)
        };
        let (j, spins) = constrain(capacity, |j| {
            let shaft = if j < 0.0 { j * ratio / efficiency } else { j * ratio * efficiency };
            let w = wheels.solve(shaft, self.path.rear);
            let input = ratio * self.path.speed(w);
            (engine - j * inv_engine - input, w)
        });
        Solution {
            spins: spins.map(|x| x as f32),
            engine: (engine - j * inv_engine).max(0.0) as f32,
            torque: (j / f64::from(self.dt)) as f32,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::super::diff::fixture as diff;
    use super::*;
    use crate::driveline::BuiltDiff;
    use rbr_car_spec::parts::DiffKind;
    /// Left wheel at 10 rad/s, right at rest, unit inertias, 1000 N·m into the axle: what each kind passes
    /// in one step (the equalising impulse is 5, the speeds' mean).
    fn coupled(d: &BuiltDiff, throttle: f32) -> [f32; 2] {
        let axle = Axle::new([10.0, 0.0], [1.0; 2], [0.0; 2], 3);
        let spins = axle.solve(0.0, d.coupling(10.0, throttle, 0.0, 0.0, 0.007).limit(7.0));
        spins.map(|x| x as f32)
    }

    #[test]
    fn each_kind_passes_its_torque_and_never_past_equal() {
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4;
        assert_eq!(coupled(&diff(DiffKind::Open, 100.0, 0.5), 1.0), [10.0, 0.0]);
        assert!(near(coupled(&diff(DiffKind::Locked, 0.0, 0.0), 1.0), [5.0, 5.0]));
        // Torque-biasing: max(preload 100, 0.5 x 1000 / 2) = 250 N·m for 7 ms.
        assert!(near(coupled(&diff(DiffKind::TorqueBiasing, 100.0, 0.5), 1.0), [8.25, 1.75]));
        // A preload above the bias share holds: 1000 N·m for 7 ms is past equal, so it stops at equal.
        assert!(near(coupled(&diff(DiffKind::TorqueBiasing, 1000.0, 0.5), 1.0), [5.0, 5.0]));
        // Viscous: 10 N·m·s/rad x 10 rad/s for 7 ms.
        assert!(near(coupled(&diff(DiffKind::Viscous, 0.0, 0.5), 1.0), [9.3, 0.7]));
        // Mapped: scale torque 500 x the throttle map's lock (1 at full, 0 lifted).
        assert!(near(coupled(&diff(DiffKind::Mapped, 500.0, 0.5), 1.0), [6.5, 3.5]));
        assert_eq!(coupled(&diff(DiffKind::Mapped, 500.0, 0.5), 0.0), [10.0, 0.0]);
    }

    /// A locked centre diff over unit inertias, all wheels live: the front node's mean (5) against the
    /// rear's (0) equalises in one step.
    fn centred(spins: [f32; 4], live_mask: usize) -> [f32; 4] {
        let mut wheels = Wheels::new(spins.map(f64::from), [1.0; 4], [0.0; 4], live_mask);
        wheels.centre = diff(DiffKind::Locked, 0.0, 0.0).coupling(0.0, 0.0, 0.0, 0.0, 0.007);
        wheels.solve(0.0, 0.5).map(|v| v as f32)
    }

    #[test]
    fn a_centre_diff_couples_only_the_live_wheels_of_each_axle() {
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(&b).all(|(&x, &y)| (x - y).abs() < 1e-4);
        // All live: front mean 5 against rear 0, the impulse 5 shared over both axles' inertias (2 each).
        assert!(near(centred([0.0, 10.0, 0.0, 0.0], 0b1111), [-2.5, 7.5, 2.5, 2.5]));
        // Wheel 0 cut off: the front node is wheel 1 alone (its 10 against the rear's 0, equalising impulse
        // 10 x 1 x 2 / 3); wheel 0's spin and inertia take no part and it is not dragged.
        assert!(near(centred([0.0, 10.0, 0.0, 0.0], 0b1110), [0.0, 10.0 / 3.0, 10.0 / 3.0, 10.0 / 3.0]));
        // Wheel 3 cut off, carrying a spin of its own: the rear node is wheel 2 alone, and wheel 3 is untouched.
        assert!(near(centred([10.0, 10.0, 0.0, 99.0], 0b0111), [20.0 / 3.0, 20.0 / 3.0, 20.0 / 3.0, 99.0]));
        // An axle with no live wheel has no node: nothing is coupled, on either side.
        assert_eq!(centred([10.0, 0.0, 5.0, 0.0], 0b1100), [10.0, 0.0, 5.0, 0.0]);
        assert_eq!(centred([10.0, 0.0, 5.0, 0.0], 0b0011), [10.0, 0.0, 5.0, 0.0]);
        assert_eq!(centred([10.0, 0.0, 5.0, 0.0], 0), [10.0, 0.0, 5.0, 0.0]);
    }
}
