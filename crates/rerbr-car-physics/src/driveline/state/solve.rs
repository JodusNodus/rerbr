//! One implicit rotational step. For a trial crank impulse, solve the two axle
//! carriers and their centre coupling. Each axle solves both brakes and its
//! diff together. The clutch therefore sees the final wheel speeds, including
//! any locks or breakaways. Impulses are N m s, speeds rad/s. Use f64 inside
//! the solve so cancellation at a held brake does not feed the next constraint.

use super::{bite_fraction, Step};
use crate::brakes::wheel_brake_torque;
use crate::driveline::axle_weights;
use crate::driveline::diff::Coupling;

/// The torque a wheel folded into its arch rubs with, N m (G: about half of what its tyre can turn it with on tarmac, so the
/// car limps on; on a loose surface or with little load on it the wheel stands).
const ARCH_RUB: f32 = 500.0;

/// The crank before the clutch takes its impulse: the speed its engine leaves it at, rad/s, and the torque that only
/// resists its turning, N·m (a dead engine's: [`super::DriveState::step`]), which holds it where it stands.
#[derive(Clone, Copy)]
pub(super) struct Crank {
    pub speed: f32,
    pub drag: f32,
}

pub(super) struct Solution {
    pub spins: [f32; 4],
    /// The crank's speed, rad/s, negative where the wheels turn it backwards.
    pub engine: f32,
    pub torque: f32,
    /// The work the brakes dissipated this step, J per wheel.
    pub brake_work: [f32; 4],
    /// The mean torque the brakes took from the wheels, N m, positive from one rolling forward: what the calipers put on
    /// their knuckles.
    pub brake_torque: [f32; 4],
}

/// What one brake did over the step: the momentum it took from its wheel, N m s, and the work it dissipated, J.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Brake {
    impulse: f64,
    work: f64,
}

/// A friction constraint takes the impulse that cancels relative speed, up
/// to its capacity. Interpolation solves a linear branch in one trial. When
/// brakes or locks change branch, safeguard the bracket with bisection.
fn constrain<T>(limit: f64, evaluate: impl Fn(f64) -> (f64, T)) -> (f64, T) {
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

/// The mean speed over a step whose spin goes linearly from `opening` to
/// `post`: the integrated speed (the angle turned) over the step, per unit
/// time. Across zero the two triangles' areas replace the trapezoid.
fn mean_abs(opening: f64, post: f64) -> f64 {
    if opening * post >= 0.0 {
        (opening.abs() + post.abs()) * 0.5
    } else {
        (opening * opening + post * post) / (2.0 * (opening.abs() + post.abs()))
    }
}

/// That impulse and the work it dissipates: the momentum it actually removes (the
/// solved brake impulse) times the integrated speed from the wheel's actual
/// opening spin to the spin it leaves. A wheel held at rest under a torque
/// turns through no angle, so its brake dissipates nothing however large the
/// holding impulse; a wheel the brake stops dissipates its opening kinetic
/// energy; at a steady spin the work is the brake torque times speed times
/// dt. (For a brake that stops its wheel and leaves it there, the linear
/// opening-to-final path is the step's own account of the travel.)
fn brake_done(p: f64, brake: f64, opening: f64, post: f64) -> Brake {
    let impulse = p.clamp(-brake, brake);
    Brake { impulse, work: impulse.abs() * mean_abs(opening, post) }
}

struct Axle {
    momentum: [f64; 2],
    opening: [f64; 2],
    inertia: [f64; 2],
    brake: [f64; 2],
    // Carrier speed and drive impulse use the same weights (virtual work).
    weights: [f64; 2],
    diff: Coupling,
}

impl Axle {
    fn new(momentum: [f64; 2], opening: [f64; 2], inertia: [f64; 2], brake: [f64; 2], mask: usize) -> Self {
        let weights = axle_weights(mask);
        Self { momentum, opening, inertia, brake, weights, diff: Coupling::default() }
    }

    fn speed(&self, w: [f64; 2]) -> f64 {
        self.weights[0] * w[0] + self.weights[1] * w[1]
    }

    fn solve(&self, drive: f64) -> ([f64; 2], [Brake; 2]) {
        let left = self.momentum[0] + self.weights[0] * drive;
        let right = self.momentum[1] + self.weights[1] * drive;
        let at = |j| {
            let p = [left - j, right + j];
            let w = [braked(p[0], self.brake[0], self.inertia[0]), braked(p[1], self.brake[1], self.inertia[1])];
            let brakes = [
                brake_done(p[0], self.brake[0], self.opening[0], w[0]),
                brake_done(p[1], self.brake[1], self.opening[1], w[1]),
            ];
            (w, brakes)
        };
        if self.diff.is_viscous() {
            // At this impulse both momenta have opposite signs or a brake holds them.
            let bound = left.abs().max(right.abs());
            return constrain(bound, |j| {
                let (w, brakes) = at(j);
                (w[0] - w[1] - self.diff.slip(j), (w, brakes))
            })
            .1;
        }
        let limit = self.diff.limit(drive);
        if limit.is_finite() {
            let (free, free_brakes) = at(0.0);
            let delta = free[0] - free[1];
            if limit == 0.0 || delta == 0.0 {
                return (free, free_brakes);
            }
            let (sliding, sliding_brakes) = at(limit.copysign(delta));
            if (sliding[0] - sliding[1]) * delta > 0.0 {
                return (sliding, sliding_brakes);
            }
        }
        // The lock can equalise the speeds. Its internal impulse cancels in
        // the sum, so both brakes are available to hold the common speed.
        // The solved common brake impulse is shared between the brakes in
        // proportion to their torques, each times its own wheel's integrated
        // speed from its opening spin to the common spin.
        let (p, brake, inertia) = (left + right, self.brake[0] + self.brake[1], self.inertia[0] + self.inertia[1]);
        let post = braked(p, brake, inertia);
        let applied = p.clamp(-brake, brake);
        let brakes = if brake > 0.0 {
            std::array::from_fn(|i| {
                let impulse = applied * self.brake[i] / brake;
                Brake { impulse, work: impulse.abs() * mean_abs(self.opening[i], post) }
            })
        } else {
            [Brake::default(); 2]
        };
        ([post; 2], brakes)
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
    fn new(p: [f64; 4], opening: [f64; 4], inertia: [f64; 4], brake: [f64; 4], mask: usize) -> Self {
        let axle = |i: usize| {
            Axle::new(
                [p[i], p[i + 1]],
                [opening[i], opening[i + 1]],
                [inertia[i], inertia[i + 1]],
                [brake[i], brake[i + 1]],
                mask >> i,
            )
        };
        Self {
            front: axle(0),
            rear: axle(2),
            centre: Coupling::default(),
            bound: 2.0 * p.into_iter().map(f64::abs).fold(0.0, f64::max),
        }
    }

    fn solve(&self, shaft: f64, rear_share: f64) -> ([f64; 4], [Brake; 4]) {
        let front = shaft * (1.0 - rear_share);
        let rear = shaft * rear_share;
        let limit = if self.front.weights == [0.0; 2] || self.rear.weights == [0.0; 2] {
            0.0
        } else {
            self.centre.limit(shaft).min(self.bound + shaft.abs())
        };
        let (_, out) = constrain(limit, |transfer| {
            let f = front - transfer;
            let r = rear + transfer;
            let (a, front) = self.front.solve(f);
            let (b, rear) = self.rear.solve(r);
            (
                self.front.speed(a) - self.rear.speed(b) - self.centre.slip(transfer),
                ([a[0], a[1], b[0], b[1]], [front[0], front[1], rear[0], rear[1]]),
            )
        });
        out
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
            let brake =
                wheel_brake_torque(i, self.pedals.brake, self.pedals.hand, self.brake_max[i], self.handbrake_rear);
            dt * f64::from(brake.max(if self.d.fx.rubs[i] { ARCH_RUB } else { 0.0 }))
        });
        let mask = self.path.mask;
        let mut wheels = Wheels::new(momentum, self.spins.map(f64::from), inertia, brake, mask);
        let live = self.d.live();
        let speed = live.iter().map(|&i| (self.spins[i] * self.radii[i]).abs()).sum::<f32>() / live.len().max(1) as f32;
        let lock = |i| self.d.diff(i).coupling(self.pedals.throttle, self.pedals.brake, speed, self.dt);
        if mask & 3 == 3 {
            wheels.front.diff = lock(1);
        }
        if mask & 12 == 12 {
            wheels.rear.diff = lock(2);
        }
        let released = self.d.centre_release.is_some_and(|level| self.pedals.hand >= level);
        if !released {
            wheels.centre = lock(0);
        }
        wheels
    }

    /// The wheels under the clutch's impulse `j` through the gears, and the speed they turn the gearbox input at. The
    /// gears lose torque on the side the power comes from: the wheels get the share `efficiency` of the crank's while
    /// `j` drives the input the way it turns, and 1/`efficiency` of it where the wheels turn the input against it (the
    /// overrun, a car rolling back on a slipping clutch). Between the two the gears' friction holds the input still.
    fn geared(&self, wheels: &Wheels, ratio: f64, efficiency: f64, j: f64) -> (f64, ([f64; 4], [Brake; 4])) {
        let at = |shaft: f64| {
            let out = wheels.solve(shaft, self.path.rear);
            (ratio * self.path.speed(out.0), out)
        };
        let (driving, driven) = (j * ratio * efficiency, j * ratio / efficiency);
        let opening = ratio * self.path.speed(self.spins.map(f64::from));
        // The side the opening speed says, first: it nearly always holds.
        if j * opening < 0.0 {
            let back = at(driven);
            if j * back.0 <= 0.0 {
                return back;
            }
        }
        let forth = at(driving);
        if j * forth.0 >= 0.0 {
            return forth;
        }
        let back = at(driven);
        if j * back.0 <= 0.0 {
            return back;
        }
        constrain((driven - driving).abs(), |x| {
            let held = at(driving + x * ratio.signum());
            (-held.0, held)
        })
        .1
    }

    pub(super) fn solve(&self, ratio: f32, crank: Crank, shift: f32) -> Solution {
        let d = self.d;
        let wheels = self.wheels();
        let inv_engine = 1.0 / f64::from(d.engine_inertia);
        let (free, drag) = (f64::from(crank.speed), f64::from(crank.drag) * f64::from(self.dt) * inv_engine);
        // The crank after the clutch's impulse: its drag takes what speed is left, up to its own impulse.
        let engine = |j: f64| {
            let speed = free - j * inv_engine;
            speed - speed.clamp(-drag, drag)
        };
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
        let (j, (spins, brakes)) = constrain(capacity, |j| {
            let (input, out) = self.geared(&wheels, ratio, efficiency, j);
            (engine(j) - input, out)
        });
        Solution {
            spins: spins.map(|x| x as f32),
            engine: engine(j) as f32,
            torque: (j / f64::from(self.dt)) as f32,
            brake_work: brakes.map(|b| b.work.max(0.0) as f32),
            brake_torque: brakes.map(|b| (b.impulse / f64::from(self.dt)) as f32),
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
        // Offset the 7 N m s input in the opening momenta to isolate the coupling.
        let mut axle = Axle::new([6.5, -3.5], [6.5, -3.5], [1.0; 2], [0.0; 2], 3);
        axle.diff = d.coupling(throttle, 0.0, 0.0, 0.007);
        let (spins, _) = axle.solve(7.0);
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
        // Viscous with unit inertias: j = 10 × 0.007 × (10 − 2j).
        let j = 0.7 / 1.14;
        assert!(near(coupled(&diff(DiffKind::Viscous, 0.0, 0.5), 1.0), [10.0 - j, j]));
        // Mapped: scale torque 500 x the throttle map's lock (1 at full, 0 lifted).
        assert!(near(coupled(&diff(DiffKind::Mapped, 500.0, 0.5), 1.0), [6.5, 3.5]));
        assert_eq!(coupled(&diff(DiffKind::Mapped, 500.0, 0.5), 0.0), [10.0, 0.0]);
    }

    /// A steady four-roller test with the Lancer's gravel differential settings. Lock percentage
    /// is the *difference* of the two output torques divided by carrier torque (Gadola et al.
    /// 2021, eq. 36). The road torques below balance each shaft independently, with both axles
    /// slipping. Changing the faster side must reverse the transfer and still dissipate power.
    #[test]
    fn plate_locks_split_the_axle_torque_after_the_centre_transfer() {
        let mut centre = diff(DiffKind::Viscous, 0.0, 0.0);
        centre.viscous_coeff = 675.0;
        let mut front = diff(DiffKind::TorqueBiasing, 90.0, 0.25);
        front.lock_coast = 0.0;
        let mut rear = diff(DiffKind::TorqueBiasing, 130.0, 0.50);
        rear.lock_coast = 0.45;

        // A 70 N·m transfer makes the axle inputs 820 and 960 N·m at high power.
        // 25% front and 50% rear give 5:3 and 3:1. At low power the preload alone
        // sets both torque differences (180 and 260 N·m on inputs of 330 and 470).
        let f = 84.0 + 70.0 / 675.0;
        let inertia = [1.1, 1.3, 1.4, 1.2];
        for (shaft, road) in [(1780.0, [307.5, 512.5, 240.0, 720.0]), (800.0, [75.0, 255.0, 105.0, 365.0])] {
            for side in [0, 1] {
                let w = [f + 6.0, f - 6.0, 85.5, 82.5];
                let load: [f64; 4] = std::array::from_fn(|i| road[i ^ side]);
                let opening = std::array::from_fn(|i| w[i ^ side]);
                for dt in [1.0_f32 / 720.0, 0.007] {
                    let h = f64::from(dt);
                    let p = std::array::from_fn(|i| inertia[i] * opening[i] - h * load[i]);
                    let mut wheels = Wheels::new(p, opening, inertia, [0.0; 4], 0b1111);
                    wheels.centre = centre.coupling(0.5, 0.0, 22.0, dt);
                    wheels.front.diff = front.coupling(0.5, 0.0, 22.0, dt);
                    wheels.rear.diff = rear.coupling(0.5, 0.0, 22.0, dt);
                    let (post, _) = wheels.solve(shaft * h, 0.5);
                    let mut output = 0.0;
                    for i in 0..4 {
                        let delivered = (post[i] * inertia[i] - p[i]) / h;
                        assert!((delivered - load[i]).abs() < 1e-4, "wheel {i} got {delivered} vs {}", load[i]);
                        output += delivered * post[i];
                    }
                    // Power lost at each diff is the transferred torque times its relative speed.
                    let loss = 70.0 * (f - 84.0) + (road[1] - road[0]) * 6.0 + (road[3] - road[2]) * 1.5;
                    assert!((shaft * (f + 84.0) * 0.5 - output - loss).abs() < 1e-3);
                }
            }
        }
    }

    #[test]
    fn viscous_centre_responds_to_braking_from_equal_speeds_without_alternating_lock() {
        let mut centre = diff(DiffKind::Viscous, 0.0, 0.0);
        centre.viscous_coeff = 337.5;
        for dt in [1.0_f32 / 1440.0, 1.0 / 720.0, 1.0 / 360.0, 0.007] {
            let dt64 = f64::from(dt);
            let mut w = [100.0; 4];
            for _ in 0..20 {
                // Both fronts brake at 400 N m. Each axle has inertia 2. A transfer j
                // closes the rear-to-front speed gap by j, hence the implicit solution.
                let brake = 400.0 * dt64;
                let gap = (w[2] - w[0] + brake) / (1.0 + 337.5 * dt64);
                let mut wheels = Wheels::new(w, w, [1.0; 4], [brake, brake, 0.0, 0.0], 15);
                wheels.centre = centre.coupling(0.0, 1.0, 0.0, dt);
                let (next, brakes) = wheels.solve(0.0, 0.5);
                let transfer = 2.0 * (w[2] - next[2]);
                assert!((next[2] - next[0] - gap).abs() < 1e-8);
                assert!((transfer - 337.5 * dt64 * gap).abs() < 1e-8);
                assert!((next.iter().sum::<f64>() + 2.0 * brake - w.iter().sum::<f64>()).abs() < 1e-8);
                assert!((brakes[0].work - brake * (w[0] + next[0]) * 0.5).abs() < 1e-8);
                assert!((brakes[0].impulse - brake).abs() < 1e-12 && brakes[2].impulse == 0.0);
                w = next;
            }
        }
    }

    #[test]
    fn viscous_axle_can_stick_on_preload_or_slide_against_a_held_brake() {
        for sign in [-1.0, 1.0] {
            let run = |speed: f64| {
                let w = [speed * sign, 0.0];
                let mut axle = Axle::new(w, w, [1.0; 2], [0.0, 20.0], 3);
                axle.diff = diff(DiffKind::Viscous, 8.0, 0.0).coupling(0.0, 1.0, 0.0, 0.125);
                axle.solve(0.0)
            };
            let (w, _) = run(0.5);
            assert!(w[0].abs() < 1e-8 && w[1] == 0.0);
            // 1 N m s preload plus 1.25 times the remaining slip.
            let (w, brakes) = run(10.0);
            assert!((w[0] - sign * 4.0).abs() < 1e-8 && w[1] == 0.0);
            assert_eq!(brakes.map(|b| b.work), [0.0; 2]);
            // The held brake takes what the coupling passes: 6 N m s, the way the driven side turns.
            assert!((brakes[1].impulse - sign * 6.0).abs() < 1e-8, "{brakes:?}");
        }
    }

    /// A locked centre diff over unit inertias, all wheels live: the front node's mean (5) against the
    /// rear's (0) equalises in one step.
    fn centred(spins: [f32; 4], live_mask: usize) -> [f32; 4] {
        let mut wheels = Wheels::new(spins.map(f64::from), spins.map(f64::from), [1.0; 4], [0.0; 4], live_mask);
        wheels.centre = diff(DiffKind::Locked, 0.0, 0.0).coupling(0.0, 0.0, 0.0, 0.007);
        wheels.solve(0.0, 0.5).0.map(|v| v as f32)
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

    #[test]
    fn a_locked_axles_braking_work_is_shared_in_proportion_to_the_brakes() {
        // Unit inertias, opening (and momentum) 10 and 0: the lock's common speed is 5. The brakes'
        // impulses are the array values themselves; the solved common impulse is shared between them
        // in proportion to their torques, each times its wheel's integrated speed, opening to final.
        let axle = |brake: [f64; 2]| {
            let mut a = Axle::new([10.0, 0.0], [10.0, 0.0], [1.0; 2], brake, 3);
            a.diff = diff(DiffKind::Locked, 0.0, 0.0).coupling(0.0, 0.0, 0.0, 0.007);
            a
        };
        // Unequal brakes stopping the lock: impulses 2.5 and 7.5 (the common momentum 10, split 1:3);
        // the left wheel travels 10 to 0 (mean 5), the right wheel 0 to 0, so 12.5 J and none.
        let (w, b) = axle([1000.0, 3000.0]).solve(0.0);
        assert_eq!(w, [0.0; 2]);
        assert!((b[0].work - 12.5).abs() < 1e-9 && b[1].work == 0.0, "{b:?}");
        assert!((b[0].impulse - 2.5).abs() < 1e-9 && (b[1].impulse - 7.5).abs() < 1e-9, "{b:?}");
        // One unit each: the common speed falls 5 to 4; impulses 1 each, integrated speeds 7 and 2.
        let (w, b) = axle([1.0; 2]).solve(0.0);
        assert_eq!(w, [4.0; 2]);
        assert!(b.iter().zip([7.0, 2.0]).all(|(b, e)| (b.work - e).abs() < 1e-9), "{b:?}");
        // No brakes, no work.
        let (_, b) = axle([0.0; 2]).solve(0.0);
        assert_eq!(b, [Brake::default(); 2]);
    }

    #[test]
    fn a_sliding_diff_brakes_at_the_speeds_after_its_impulse() {
        // Momenta 10 and 0, a diff impulse of 1.75 (the torque-biasing case above) leaves 8.25 and
        // 1.75, and a unit brake on each removes 1 of impulse. The work is that impulse times the
        // integrated speed from opening to final: mean speeds 8.625 and 0.375, not the speeds after
        // the diff impulse.
        let mut axle = Axle::new([6.5, -3.5], [10.0, 0.0], [1.0; 2], [1.0; 2], 3);
        let d = diff(DiffKind::TorqueBiasing, 100.0, 0.5);
        axle.diff = d.coupling(1.0, 0.0, 0.0, 0.007);
        let (w, b) = axle.solve(7.0);
        assert!(w.iter().zip([7.25, 0.75]).all(|(v, e)| (v - e).abs() < 1e-9), "{w:?}");
        assert!(b.iter().zip([8.625, 0.375]).all(|(b, e)| (b.work - e).abs() < 1e-9), "{b:?}");
    }
}
