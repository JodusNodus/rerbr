//! The differentials as built from the core, and the coupling each passes between the outputs it joins
//! (see the module doc of [`super`]).

use crate::defaults;
use rbr_car_spec::parts::{Diff as SpecDiff, DiffKind};

/// One differential as built: its kind and lock figures, in wheel-side units (N·m at the wheels, rad/s).
#[derive(Clone, Debug)]
pub struct BuiltDiff {
    pub kind: DiffKind,
    /// Preload torque, N·m at the diff: a torque-biasing or viscous diff's locking floor.
    pub preload: f32,
    /// A mapped diff's scale torque, N·m: its lock fraction times this is its locking torque.
    pub scale_torque: f32,
    pub lock_power: f32,
    pub lock_coast: f32,
    /// The mapped lock's maps: `(input, lock fraction)` knots (throttle and brake pedal 0..1, speed m/s).
    pub throttle_map: Vec<[f32; 2]>,
    pub brake_map: Vec<[f32; 2]>,
    pub speed_map: Vec<[f32; 2]>,
    /// Viscous coupling coefficient, N·m·s/rad (a documented default scaling, see [`defaults`]).
    pub viscous_coeff: f32,
}

fn map_at(map: &[[f32; 2]], x: f32) -> f32 {
    match map.iter().position(|k| k[0] >= x) {
        None => map.last().map_or(0.0, |k| k[1]),
        Some(0) => map[0][1],
        Some(i) => {
            let (a, b) = (map[i - 1], map[i]);
            if b[0] == a[0] {
                b[1]
            } else {
                a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])
            }
        }
    }
}

impl BuiltDiff {
    pub(super) fn build(diff: &SpecDiff, peak_torque: f32) -> BuiltDiff {
        let on = |v: Option<f64>| v.map_or(0.0, |x| x as f32);
        let preload = on(diff.preload_torque).max(0.0);
        let scale_torque = on(diff.scale_torque).max(0.0);
        let lock_power = on(diff.lock_power).clamp(0.0, 1.0);
        let lock_coast = on(diff.lock_coast).clamp(0.0, 1.0);
        // A source that states lock figures without a kind (an AC-style LSD) is torque-biasing; a diff with
        // neither kind nor figures (an undriven axle's) is open.
        let kind =
            diff.kind.unwrap_or(if preload > 0.0 || scale_torque > 0.0 || lock_power > 0.0 || lock_coast > 0.0 {
                DiffKind::TorqueBiasing
            } else {
                DiffKind::Open
            });
        let points = |c: Option<&rbr_car_spec::car::Curve>| {
            c.map_or_else(Vec::new, |c| c.points.iter().map(|p| [p[0] as f32, p[1] as f32]).collect())
        };
        BuiltDiff {
            kind,
            preload,
            scale_torque,
            lock_power,
            lock_coast,
            throttle_map: points(diff.lock_throttle.as_ref()),
            brake_map: points(diff.lock_brake.as_ref()),
            speed_map: points(diff.lock_speed.as_ref()),
            viscous_coeff: lock_power * peak_torque * defaults::VISCOUS_TIME_S,
        }
    }

    /// A mapped diff's lock fraction: the largest of its throttle, brake and speed maps at the pedals and
    /// speed now (a missing map reads its lock share scaled by the pedal, its first value at no pedal).
    fn mapped_fraction(&self, throttle: f32, brake: f32, speed_ms: f32) -> f32 {
        let t = if self.throttle_map.is_empty() {
            self.lock_power * throttle
        } else {
            map_at(&self.throttle_map, throttle)
        };
        let b = if self.brake_map.is_empty() { self.lock_coast * brake } else { map_at(&self.brake_map, brake) };
        let s = if self.speed_map.is_empty() { 0.0 } else { map_at(&self.speed_map, speed_ms) };
        t.max(b).max(s).clamp(0.0, 1.0)
    }

    /// The coupling impulse (torque x time) this diff passes from its faster output to its slower, toward
    /// `equalise` (the impulse that would equalise the predicted speeds this step, its sign the predicted
    /// difference's) and never past it, so every kind is stable at the step. `delta` (rad/s), the speed
    /// difference at the step's start, sizes only the viscous kind's rate term. The coupling acts on the
    /// predicted difference even where the step started level: a diff that held its outputs level last step
    /// still holds them against this step's tyre torques (gating on the start's difference skipped every
    /// other step and let a level axle chatter at the step's period, the Lada VFTS at rest).
    #[allow(clippy::too_many_arguments)]
    fn impulse(
        &self,
        delta: f32,
        equalise: f32,
        input_torque: f32,
        throttle: f32,
        brake: f32,
        speed_ms: f32,
        dt: f32,
    ) -> f32 {
        if equalise == 0.0 {
            return 0.0;
        }
        match self.kind {
            DiffKind::Open => 0.0,
            DiffKind::Locked => equalise,
            DiffKind::TorqueBiasing => {
                // A bias ratio r = (1+x)/(1-x) lets the sides' torques differ by x of the carrier torque,
                // which a coupling of x/2 of it moves (it takes from one side and gives the other); NGP
                // floors that transfer at the preload.
                let x = if input_torque >= 0.0 { self.lock_power } else { self.lock_coast };
                let limit = self.preload.max(x * input_torque.abs() * 0.5) * dt;
                equalise.clamp(-limit, limit)
            }
            DiffKind::Viscous => {
                let torque = self.viscous_coeff * delta.abs() + self.preload;
                equalise.signum() * (torque * dt).min(equalise.abs())
            }
            DiffKind::Mapped => {
                let frac = self.mapped_fraction(throttle, brake, speed_ms);
                let limit = if self.scale_torque > 0.0 { self.scale_torque } else { input_torque.abs() } * frac * dt;
                equalise.clamp(-limit, limit)
            }
        }
    }
}

/// One axle diff's coupling between wheels `a` and `b` (see the module doc).
#[allow(clippy::too_many_arguments)]
pub(super) fn couple_pair(
    spins: &mut [f32; 4],
    now: &[f32; 4],
    inertias: &[f32; 4],
    a: usize,
    b: usize,
    diff: &BuiltDiff,
    input_torque: f32,
    throttle: f32,
    brake: f32,
    speed_ms: f32,
    dt: f32,
) {
    let (ia, ib) = (inertias[a], inertias[b]);
    if ia <= 0.0 || ib <= 0.0 {
        return;
    }
    let delta = spins[a] - spins[b];
    let equalise = delta * ia * ib / (ia + ib);
    let j = diff.impulse(now[a] - now[b], equalise, input_torque, throttle, brake, speed_ms, dt);
    spins[a] -= j / ia;
    spins[b] += j / ib;
}

/// The centre diff's coupling between the front and rear axles as nodes: the impulse is shared over each
/// axle's wheels in proportion to their inertias, so each wheel's speed moves by `j / axle inertia`.
/// `live_mask` (bit `i` for wheel `i`, see `Driveline::live_mask`) names the wheels that still take drive:
/// a wheel a gone driveshaft cut off is no part of its axle's node — it adds no inertia, its spin does not
/// weight the node's speed, and the impulse is not applied to it. An axle with no live wheel (or no inertia)
/// has no node to couple.
#[allow(clippy::too_many_arguments)]
pub(super) fn couple_centre(
    spins: &mut [f32; 4],
    now: &[f32; 4],
    inertias: &[f32; 4],
    diff: &BuiltDiff,
    input_torque: f32,
    throttle: f32,
    brake: f32,
    speed_ms: f32,
    dt: f32,
    live_mask: usize,
) {
    let live = |i: usize| live_mask >> i & 1 == 1;
    let inf: f32 = (0..2).filter(|&i| live(i)).map(|i| inertias[i]).sum();
    let inr: f32 = (2..4).filter(|&i| live(i)).map(|i| inertias[i]).sum();
    if inf <= 0.0 || inr <= 0.0 {
        return;
    }
    let node = |speeds: &[f32; 4], wheels: std::ops::Range<usize>, inertia: f32| {
        wheels.filter(|&i| live(i)).map(|i| inertias[i] * speeds[i]).sum::<f32>() / inertia
    };
    let (wf, wr) = (node(spins, 0..2, inf), node(spins, 2..4, inr));
    let delta = wf - wr;
    let equalise = delta * inf * inr / (inf + inr);
    let (wf_now, wr_now) = (node(now, 0..2, inf), node(now, 2..4, inr));
    let j = diff.impulse(wf_now - wr_now, equalise, input_torque, throttle, brake, speed_ms, dt);
    for (i, spin) in spins.iter_mut().enumerate() {
        if live(i) {
            *spin += if i < 2 { -j / inf } else { j / inr };
        }
    }
}

#[cfg(test)]
pub(super) fn fixture(kind: DiffKind, preload: f32, lock: f32) -> BuiltDiff {
    BuiltDiff {
        kind,
        preload: if kind == DiffKind::Mapped { 0.0 } else { preload },
        scale_torque: if kind == DiffKind::Mapped { preload } else { 0.0 },
        lock_power: lock,
        lock_coast: lock,
        throttle_map: vec![[0.0, 0.0], [1.0, 1.0]],
        brake_map: Vec::new(),
        speed_map: Vec::new(),
        viscous_coeff: 10.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::fixture as diff;

    /// Left wheel at 10 rad/s, right at rest, unit inertias, 1000 N·m into the axle: what each kind passes
    /// in one step (the equalising impulse is 5, the speeds' mean).
    fn coupled(d: &BuiltDiff, throttle: f32) -> [f32; 2] {
        let mut spins = [10.0, 0.0, 0.0, 0.0];
        couple_pair(&mut spins, &[10.0, 0.0, 0.0, 0.0], &[1.0; 4], 0, 1, d, 1000.0, throttle, 0.0, 0.0, 0.007);
        [spins[0], spins[1]]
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
    fn centred(mut spins: [f32; 4], live_mask: usize) -> [f32; 4] {
        let locked = diff(DiffKind::Locked, 0.0, 0.0);
        let now = spins;
        couple_centre(&mut spins, &now, &[1.0; 4], &locked, 1000.0, 1.0, 0.0, 0.0, 0.007, live_mask);
        spins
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
