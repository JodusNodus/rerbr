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

    /// The part of the torque limit independent of the trial shaft impulse, and
    /// the factors multiplying that impulse on power and coast. Viscous shear
    /// uses the speed difference at the end of the same solve as the brakes.
    pub(super) fn coupling(&self, throttle: f32, brake: f32, speed: f32, dt: f32) -> Coupling {
        let (floor, power, coast) = match self.kind {
            DiffKind::Open => return Coupling::default(),
            DiffKind::Locked => (f32::INFINITY, 0.0, 0.0),
            DiffKind::TorqueBiasing => (self.preload, self.lock_power * 0.5, self.lock_coast * 0.5),
            DiffKind::Viscous => (self.preload, 0.0, 0.0),
            DiffKind::Mapped => {
                let fraction = self.mapped_fraction(throttle, brake, speed);
                if self.scale_torque > 0.0 {
                    (self.scale_torque * fraction, 0.0, 0.0)
                } else {
                    (0.0, fraction, fraction)
                }
            }
        };
        let viscous = if self.kind == DiffKind::Viscous { f64::from(self.viscous_coeff) * f64::from(dt) } else { 0.0 };
        Coupling { floor: f64::from(floor) * f64::from(dt), power: power.into(), coast: coast.into(), viscous }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Coupling {
    floor: f64,
    power: f64,
    coast: f64,
    viscous: f64,
}

impl Coupling {
    /// Required slip for an impulse j. A friction lock sticks up to its limit.
    /// A viscous coupling can also carry j beyond preload at Δω = (j − preload) / (C dt).
    pub(super) fn slip(self, j: f64) -> f64 {
        if self.viscous > 0.0 {
            (j - j.clamp(-self.floor, self.floor)) / self.viscous
        } else {
            0.0
        }
    }

    pub(super) fn is_viscous(self) -> bool {
        self.viscous > 0.0
    }

    pub(super) fn limit(self, input: f64) -> f64 {
        if self.is_viscous() {
            return f64::INFINITY;
        }
        let fraction = if input >= 0.0 { self.power } else { self.coast };
        self.floor.max(fraction * input.abs())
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
