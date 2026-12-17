//! Engine, clutch, gearbox and wheel spins: the engine through `rbr-engine`'s `Model` (the car's data - curve,
//! inertia, idle, limit, braking, inlet and shift cut - built into [`rbr_engine::Params`] from the core in
//! [`Driveline::build`]; the model itself is the library's, `curve` by default), a stick-slip friction
//! clutch (Karnopp band, capacity from the pedal through a bite-point curve; see `clutch`), the
//! gear ratios and final drive, the differentials by kind (the
//! core's `DiffKind`: open locks nothing; locked is rigid; a torque-biasing diff is a slipping clutch of
//! its power or coast share of half the carrier torque, at least its preload; viscous locks in proportion
//! to its speed difference; a mapped diff locks up to its scale torque times the largest of its
//! throttle, brake and speed map values at the current pedals and speed), and brakes from the core's
//! per-wheel maximum torque. The locking kinds couple their outputs: after the step's drive, tyre and
//! brake torques give each wheel a predicted spin, the coupling moves
//! torque from the faster output to the slower, limited to the impulse that would equalise the two speeds
//! that step (so a lock is rigid that step, never a stiff spring worn at 7 ms). Gear shifts are the
//! control's flags, timed by the core's shift times with the documented defaults where the core lacks them,
//! and phased: through the latency (the request not yet at the actuator) the old gear drives on; the
//! torque cut (zero throttle and `shift_cut` to the engine model) runs only while the gear is out
//! (disengage), the engine's speed falling or blipping toward the next gear's
//! speed; at the engage phase the gear engages, the clutch's capacity and the throttle passed to the
//! model ramp back together. The automatic shift that drives the tests lives in [`crate::support`]: aids
//! belong in gameplay, not in the car.

use crate::defaults;
use rbr_car_spec::car::Car as SpecCar;
use rbr_car_spec::parts::{Diff as SpecDiff, DiffKind};
use rbr_car_spec::Layout;
use rerbr_car_contract::CarControl;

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
    fn build(diff: &SpecDiff, peak_torque: f32) -> BuiltDiff {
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

/// The built driveline parameters.
#[derive(Clone, Debug)]
pub struct Driveline {
    /// Torque curve knots `(rpm, N·m)` at full throttle.
    pub torque_curve: Vec<[f64; 2]>,
    pub peak_torque: f32,
    pub idle_rad_s: f32,
    pub rev_limit_rad_s: f32,
    /// Engine plus gearbox-input inertia, kg m².
    pub engine_inertia: f32,
    /// Gearbox-output inertia reflected at the driven wheels, kg m² in total.
    pub gearbox_out_inertia: f32,
    /// Forward gear ratios (reduction, first first).
    pub gear_ratios: Vec<f32>,
    pub reverse_ratio: f32,
    pub final_drive: f32,
    pub layout: Layout,
    /// Share of an AWD car's torque reaching the rear axle.
    pub rear_split: f32,
    /// The centre, front and rear differentials, by kind.
    pub diffs: [BuiltDiff; 3],
    /// The handbrake pull from which the centre diff is open (the core's `handbrake_release`: NGP's VCU zeroes the
    /// centre lock from there, and real rally cars with a hydraulic handbrake free the rear axle for a handbrake
    /// turn (G: no cited source); `None`: never).
    pub centre_release: Option<f32>,
    pub efficiency: f32,
    pub clutch_capacity: f32,
    /// The shift's phases, `[up, down]` (a shift out of neutral takes the up phases).
    pub shifts: [ShiftPhases; 2],
    /// Race shift points by gear (rad/s, index gear-1): where the next gear's wheel torque first beats
    /// the current gear's. Computed from the curve at build; the top gear's is the rev limit.
    pub shift_rpms: Vec<f32>,
    /// The car's engine as the chosen model reads it, built from the core (`engine_params` in `build`).
    pub engine_params: rbr_engine::Params,
}

/// One direction's shift phases, s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShiftPhases {
    /// From the request to the actuator starting: the old gear drives on.
    pub latency: f32,
    /// The gear out: no drive, the torque cut (or the downshift's blip).
    pub disengage: f32,
    /// The next gear in, the clutch's capacity ramping back.
    pub engage: f32,
}

impl ShiftPhases {
    /// From the core: each phase time the core states (`shift_latency`, `gear_disengage_time`, `gear_engage_time`:
    /// both directions), else the gearbox kind's fallback for the direction ([`defaults::shift_phases`]); a stated
    /// whole-shift time for the direction (`shift_time_up`/`_down`) then scales gear out and engage to its length.
    pub fn from_core(spec: &rbr_car_spec::car::Driveline, down: bool) -> ShiftPhases {
        let [latency, disengage, engage] = defaults::shift_phases(spec.gearbox_kind, down);
        let mut p = ShiftPhases {
            latency: spec.shift_latency.map(|v| v as f32).unwrap_or(latency),
            disengage: spec.gear_disengage_time.map(|v| v as f32).unwrap_or(disengage),
            engage: spec.gear_engage_time.map(|v| v as f32).unwrap_or(engage),
        };
        let total = if down { spec.shift_time_down } else { spec.shift_time_up };
        if let Some(total) = total.map(|t| t as f32).filter(|t| t.is_finite() && *t > 0.0) {
            let scale = total / (p.disengage + p.engage).max(1e-6);
            p.disengage *= scale;
            p.engage *= scale;
        }
        p
    }
}

impl Driveline {
    pub fn build(spec: &SpecCar) -> Result<Driveline, String> {
        let engine = &spec.engine;
        let curve = engine.torque.clone().ok_or("engine.torque: the core gives none")?;
        if curve.points.len() < 2 {
            return Err("engine.torque: fewer than two knots".into());
        }
        let peak = curve.peak().map(|(t, _)| t as f32).unwrap_or(0.0);
        if peak <= 0.0 {
            return Err("engine.torque: no positive torque".into());
        }
        let rpm_to_rad = std::f32::consts::TAU / 60.0;
        let idle = engine.idle_rpm.unwrap_or(1000.0) as f32 * rpm_to_rad;
        let limit = engine.rev_limit_rpm.unwrap_or(7000.0) as f32 * rpm_to_rad;
        let ratios: Vec<f32> = spec.driveline.gear_ratios.iter().map(|r| *r as f32).filter(|r| *r > 0.0).collect();
        if ratios.is_empty() {
            return Err("driveline.gear_ratios: the core gives none".into());
        }
        let final_drive =
            spec.driveline.final_drive.filter(|f| *f > 0.0).ok_or("driveline.final_drive: the core gives none")? as f32;
        let layout = spec.driveline.layout.unwrap_or(Layout::Awd);
        let rear_split = spec.driveline.rear_torque_split.map(|s| (s as f32).clamp(0.0, 1.0)).unwrap_or(0.5);
        let engine_inertia = engine.inertia.map(|i| i as f32).unwrap_or(0.15)
            + spec.driveline.gearbox_inertia.map(|g| g[0] as f32).unwrap_or(0.0);
        // The engine model's params from the core: the curve as knots in rad/s and a share of its peak (the
        // model's own shape), idle and limit in rad/s, the crank's inertia (engine plus gearbox input, as
        // `engine_inertia` above), and the core's braking, inlet, shift cut and turbo flag, with the
        // documented fallbacks in `defaults` only where the core lacks a value (an AC or synthetic car).
        // A missing displacement stays 0: the library derives one from the peak torque.
        let engine_params = rbr_engine::Params {
            torque_knots: curve
                .points
                .iter()
                .map(|p| ((p[0] as f32) * rpm_to_rad, (p[1] / peak as f64) as f32))
                .collect(),
            max_torque: peak,
            rev_limit: limit,
            idle_speed: idle,
            brake_coefficient: engine
                .brake_coefficient
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v as f32)
                .unwrap_or(defaults::FALLBACK_BRAKE_COEFFICIENT),
            turbo: engine.turbo.unwrap_or(false),
            cylinder_volume: engine.displacement.map(|v| (v / 4.0) as f32).unwrap_or(0.0),
            inlet_area: engine
                .inlet_area
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v as f32)
                .unwrap_or(defaults::FALLBACK_INLET_AREA),
            torque_cut: engine
                .torque_cut
                .filter(|v| v.is_finite())
                .map(|v| (v as f32).clamp(0.0, 1.0))
                .unwrap_or(defaults::FALLBACK_TORQUE_CUT),
            inertia: engine_inertia.max(0.01),
            car: rbr_engine::Car { folder: spec.name.clone(), group: spec.group.clone(), year: spec.year },
        };
        let mut d = Driveline {
            torque_curve: curve.points,
            peak_torque: peak,
            idle_rad_s: idle,
            rev_limit_rad_s: limit,
            engine_inertia: engine_inertia.max(0.01),
            gearbox_out_inertia: spec.driveline.gearbox_inertia.map(|g| g[1] as f32).unwrap_or(0.0),
            gear_ratios: ratios,
            reverse_ratio: spec.driveline.reverse_ratio.map(|r| r.abs() as f32).unwrap_or(3.0),
            final_drive,
            layout,
            rear_split,
            diffs: [
                BuiltDiff::build(&spec.driveline.diffs.centre, peak),
                BuiltDiff::build(&spec.driveline.diffs.front, peak),
                BuiltDiff::build(&spec.driveline.diffs.rear, peak),
            ],
            centre_release: spec.driveline.diffs.centre.handbrake_release.map(|r| r as f32),
            efficiency: {
                let stated = spec.driveline.efficiency.map(|e| (e as f32).clamp(0.0, 1.0));
                let default = match layout {
                    Layout::Fwd => defaults::EFFICIENCY_FWD,
                    Layout::Rwd => defaults::EFFICIENCY_RWD,
                    Layout::Awd => defaults::EFFICIENCY_AWD,
                };
                let ngp = matches!(spec.source_of("driveline.efficiency"), Some(rbr_car_spec::car::Source::Ngp));
                match stated {
                    // An NGP four-wheel-drive file's loss is the real cars' at least (`defaults::AWD_LOSS`).
                    Some(e) if ngp && layout == Layout::Awd => e.min(1.0 - defaults::AWD_LOSS),
                    Some(e) => e,
                    None => default,
                }
            },
            clutch_capacity: spec
                .driveline
                .clutch_capacity
                .filter(|c| c.is_finite() && *c > 0.0)
                .map(|c| c as f32)
                .unwrap_or(defaults::CLUTCH_CAPACITY_FACTOR * peak),
            shifts: [ShiftPhases::from_core(&spec.driveline, false), ShiftPhases::from_core(&spec.driveline, true)],
            shift_rpms: Vec::new(),
            engine_params,
        };
        d.shift_rpms = (1..=d.top_gear()).map(|g| d.race_shift_rpm(g)).collect();
        Ok(d)
    }

    /// The race shift point out of `gear`: the crank speed where the next gear's wheel torque (the same
    /// road speed, so the next gear's crank speed scaled by the ratios) first beats this gear's, past
    /// the torque peak; the rev limit where there is no next gear or no such crossing.
    pub fn race_shift_rpm(&self, gear: i32) -> f32 {
        if gear < 1 || gear >= self.top_gear() {
            return self.rev_limit_rad_s;
        }
        let cur = self.ratio(gear);
        let next = self.ratio(gear + 1);
        let step = 10.0 * std::f32::consts::TAU / 60.0;
        let (mut rpm, mut peak_torque) = (self.idle_rad_s, 0.0f32);
        while rpm < self.rev_limit_rad_s {
            let torque = self.torque_at(rpm);
            peak_torque = peak_torque.max(torque);
            // Past the torque peak, the first speed where the next gear's wheel torque beats this
            // gear's (at the same road speed) is the race shift point.
            if torque < peak_torque && self.torque_at(rpm * next / cur) * next > torque * cur {
                return rpm;
            }
            rpm += step;
        }
        self.rev_limit_rad_s
    }

    /// The race shift point out of `gear`, rad/s.
    pub fn shift_rpm(&self, gear: i32) -> f32 {
        self.shift_rpms.get((gear - 1).max(0) as usize).copied().unwrap_or(self.rev_limit_rad_s)
    }

    /// Full-throttle torque, N·m, at the crank speed, rad/s (the curve's ends held).
    pub fn torque_at(&self, rad_s: f32) -> f32 {
        if rad_s <= 0.0 {
            return self.torque_curve.first().map(|p| p[1] as f32).unwrap_or(0.0);
        }
        let rpm = f64::from(rad_s * 60.0 / std::f32::consts::TAU);
        let p = &self.torque_curve;
        match p.iter().position(|k| k[0] >= rpm) {
            None => p.last().map(|k| k[1] as f32).unwrap_or(0.0),
            Some(0) => p[0][1] as f32,
            Some(i) => {
                let (a, b) = (p[i - 1], p[i]);
                if b[0] == a[0] {
                    b[1] as f32
                } else {
                    (a[1] + (b[1] - a[1]) * (rpm - a[0]) / (b[0] - a[0])) as f32
                }
            }
        }
    }

    /// The crank speed of the full-throttle curve's peak torque, rad/s (the first knot at the maximum; idle for a car
    /// whose curve is empty).
    pub fn peak_torque_speed(&self) -> f32 {
        let peak = self.torque_curve.iter().fold(None::<[f64; 2]>, |best, k| match best {
            Some(b) if b[1] >= k[1] => Some(b),
            _ => Some(*k),
        });
        peak.map_or(self.idle_rad_s, |k| (k[0] * std::f64::consts::TAU / 60.0) as f32)
    }

    /// The signed total ratio (gear × final drive) of `gear` (negative reverse).
    pub fn ratio(&self, gear: i32) -> f32 {
        if gear > 0 {
            self.gear_ratios.get((gear - 1) as usize).copied().unwrap_or(self.gear_ratios[0]) * self.final_drive
        } else if gear < 0 {
            -self.reverse_ratio * self.final_drive
        } else {
            0.0
        }
    }

    pub fn top_gear(&self) -> i32 {
        self.gear_ratios.len() as i32
    }
}

/// The clutch pedal's bite-point curve: the share of full capacity at pedal position `pedal` (1 fully
/// pressed, 0 released). No capacity until the release passes [`defaults::CLUTCH_BITE_START`], full by
/// [`defaults::CLUTCH_BITE_END`]; between, over the window's fraction `x`, the cubic `x² (2 - x)`: a slow onset
/// at the kiss point (zero slope, the cushion spring), near-linear through the rest (slope 1.33 at its steepest)
/// and still rising at full (slope 1), the measured cushion-spring shape ([`defaults::CLUTCH_BITE_START`]).
fn bite_fraction(pedal: f32) -> f32 {
    let released = (1.0 - pedal.clamp(0.0, 1.0) - defaults::CLUTCH_BITE_START)
        / (defaults::CLUTCH_BITE_END - defaults::CLUTCH_BITE_START);
    let x = released.clamp(0.0, 1.0);
    x * x * (2.0 - x)
}

/// The pedal position whose [`bite_fraction`] is `fraction` (0..1): the clutch pedal an aid sets to ask for that share
/// of the clutch's capacity. The curve rises monotonically over its window, so the cubic's root is found by bisection;
/// 0 gives the pedal at the bite start, 1 a released pedal.
pub fn pedal_for_fraction(fraction: f32) -> f32 {
    let target = fraction.clamp(0.0, 1.0);
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let x = 0.5 * (low + high);
        if x * x * (2.0 - x) < target {
            low = x;
        } else {
            high = x;
        }
    }
    let x = 0.5 * (low + high);
    1.0 - (defaults::CLUTCH_BITE_START + x * (defaults::CLUTCH_BITE_END - defaults::CLUTCH_BITE_START))
}

/// One step of the clutch, as a pure function of plain values (kept small and library-shaped: slip,
/// pedal, capacity and the two sides' inertias in; the transmitted torque and whether it locked out):
/// `engine_inertia` is the crank-side inertia and `output_coeff` the gearbox-output side's slip rate
/// per unit impulse (the caller derives it from the wheel inertias, ratio, efficiency and shares).
/// Karnopp stick-slip against the step's other torques already folded into `slip` (the predicted slip
/// after engine and wheel torques): the impulse that would bring the slip to zero this step is
/// `needed = slip / (1/engine_inertia + output_coeff)`. Inside the stick band the clutch sticks
/// (`locked`) if that impulse is under the pedal-shaped capacity x dt and breaks away at capacity
/// otherwise; outside the band it slides at capacity with the slip's sign, limited to `needed` so one
/// step never reverses the slip. Both branches are the one clamp, written out so the stick/slide
/// decision reads as it is. Because the impulse never overshoots equalising the slip, the clutch is
/// dissipative and stable at any step the frozen other torques are (checked at 1/720 s and at the 7 ms
/// test step in the unit tests). The returned torque is that impulse over the step, for the shaft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClutchOut {
    /// Transmitted crank torque this step, N·m (positive engine-to-wheels).
    pub torque: f32,
    /// The clutch stuck this step (the slip was brought to zero and held).
    pub locked: bool,
}

pub fn clutch(slip: f32, pedal: f32, capacity: f32, engine_inertia: f32, output_coeff: f32, dt: f32) -> ClutchOut {
    let zero = ClutchOut { torque: 0.0, locked: false };
    let coeff = if engine_inertia > 0.0 { 1.0 / engine_inertia + output_coeff.max(0.0) } else { 0.0 };
    let capacity = capacity * bite_fraction(pedal);
    if coeff <= 0.0 || capacity <= 0.0 || dt <= 0.0 || !slip.is_finite() {
        return zero;
    }
    let needed = slip / coeff;
    let limit = capacity * dt;
    let impulse = if slip.abs() <= defaults::CLUTCH_STICK_BAND_RAD_S {
        needed.clamp(-limit, limit)
    } else {
        slip.signum() * limit.min(needed.abs())
    };
    ClutchOut { torque: impulse / dt, locked: impulse.abs() >= needed.abs() - 1e-9 }
}

/// What kind of shift a request is, for the engine inputs each phase passes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ShiftKind {
    /// To a smaller-magnitude ratio (or out to neutral): cut while the gear is out, speed falls.
    Up,
    /// To a larger-magnitude forward ratio: blip while the gear is out, speed rises to sync.
    Down,
    /// Out of neutral into a gear: no gear is out (the clutch pedal is the disconnection), so there is
    /// no cut phase; the engage phase only ramps the clutch's capacity factor.
    NeutralIn,
}

/// A shift in progress's timers: seconds left in the latency (the request has not reached the
/// actuator: the old gear stays in and drives as before), in the gear-out phase (disengage) and in
/// the engage phase, with the engage phase's total for its ramp.
#[derive(Clone, Copy, Debug)]
struct Shift {
    target: i32,
    kind: ShiftKind,
    latency_left: f32,
    out_left: f32,
    engage_left: f32,
    engage_total: f32,
}

/// The driveline's dynamic state.
pub struct DriveState {
    pub gear: i32,
    pub engine_speed: f32,
    /// Engagement applied this step (pedal and shift combined), for the read.
    pub clutch_engagement: f32,
    /// Effective throttle this step, for the read.
    pub throttle: f32,
    /// The clutch's transmitted crank torque this step, N·m (positive engine-to-wheels), for the read.
    pub clutch_torque: f32,
    /// The engine fires. It stops when the clutch drags it under [`defaults::STALL_SPEED_FRACTION`] of idle, and
    /// starts again only on the player's ignition (the starter: [`DriveState::step`]); no restart without it. A
    /// dead engine passes no drive and no idle hold, only its own braking (`DriveState::step`).
    pub running: bool,
    /// The starter turned a dead engine over this step, for the read.
    pub cranking: bool,
    /// How long the ignition has been held without a break, s: 0 while it is clear. NGP's starter times the same hold.
    ignition_held: f32,
    /// A shift in progress.
    shift: Option<Shift>,
    /// The engine model the run chose, stepped once per step with this step's inputs.
    engine: Box<dyn rbr_engine::Model>,
}

impl std::fmt::Debug for DriveState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DriveState")
            .field("gear", &self.gear)
            .field("engine_speed", &self.engine_speed)
            .field("clutch_engagement", &self.clutch_engagement)
            .field("throttle", &self.throttle)
            .finish_non_exhaustive()
    }
}

impl DriveState {
    /// A drive state at rest in neutral, running `engine` as its engine model.
    pub fn new(engine: Box<dyn rbr_engine::Model>) -> DriveState {
        DriveState {
            gear: 0,
            engine_speed: 0.0,
            clutch_engagement: 0.0,
            throttle: 0.0,
            clutch_torque: 0.0,
            running: true,
            cranking: false,
            ignition_held: 0.0,
            shift: None,
            engine,
        }
    }

    /// The engine model's state after the last step ([`rbr_engine::Model::telemetry`]).
    pub fn telemetry(&self) -> rbr_engine::Telemetry {
        self.engine.telemetry()
    }

    pub fn place(&mut self, idle_rad_s: f32) {
        self.gear = 0;
        self.engine_speed = idle_rad_s;
        self.clutch_engagement = 0.0;
        self.throttle = 0.0;
        self.clutch_torque = 0.0;
        self.running = true;
        self.cranking = false;
        self.ignition_held = 0.0;
        self.shift = None;
        self.engine.restart();
    }

    /// One step: shift flags, engine, clutch, and the wheels' new spins. `spins` are the wheels' speeds
    /// (rad/s, positive rolling forward), `forward_forces` the tyres' longitudinal forces on the car (N),
    /// `rolling_moments` the tyres' rolling-resistance moments on the wheels (N·m, positive in the spin
    /// direction, so negative rolling forward),
    /// `radii` the effective radii, `brake_max` the per-wheel brake torques available, `handbrake_rear`
    /// the rear axle's handbrake torque, `body_speed` the car's forward speed (m/s, for the engine model's
    /// start-mode signal). Returns the spins after this step.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        d: &Driveline,
        dt: f32,
        control: &CarControl,
        spins: &[f32; 4],
        wheel_inertias: &[f32; 4],
        forward_forces: &[f32; 4],
        rolling_moments: &[f32; 4],
        radii: &[f32; 4],
        brake_max: &[f32; 4],
        handbrake_rear: f32,
        body_speed: f32,
    ) -> [f32; 4] {
        // Gear requests from the payload flags: bit 0 up, bit 1 down, bit 2 select `gear`.
        if self.shift.is_none() {
            let want = if control.flags & 0x04 != 0 {
                control.gear.map(|g| g as i32).filter(|g| *g >= -1 && *g <= d.top_gear())
            } else if control.flags & 0x01 != 0 {
                Some((self.gear + 1).min(d.top_gear()))
            } else if control.flags & 0x02 != 0 {
                Some((self.gear - 1).max(-1))
            } else {
                None
            };
            if let Some(target) = want {
                if target != self.gear {
                    let kind = if self.gear == 0 {
                        ShiftKind::NeutralIn
                    } else if target != 0 && d.ratio(target).abs() > d.ratio(self.gear).abs() {
                        ShiftKind::Down
                    } else {
                        ShiftKind::Up
                    };
                    // Out of neutral there is no gear to come out, so no gear-out phase runs.
                    let phases = d.shifts[usize::from(kind == ShiftKind::Down)];
                    let out = if kind == ShiftKind::NeutralIn { 0.0 } else { phases.disengage };
                    self.shift = Some(Shift {
                        target,
                        kind,
                        latency_left: phases.latency,
                        out_left: out,
                        engage_left: phases.engage,
                        engage_total: phases.engage,
                    });
                }
            }
        }
        // The driven wheels' mean spin now (open diffs: each axle takes its wheels' mean), for the
        // shift phases' target speeds and, below, the gearbox input speed.
        let driven_mean = match d.layout {
            Layout::Fwd => 0.5 * (spins[0] + spins[1]),
            Layout::Rwd => 0.5 * (spins[2] + spins[3]),
            Layout::Awd => 0.25 * (spins[0] + spins[1] + spins[2] + spins[3]),
        };
        let pedal_throttle = control.throttle.clamp(0.0, 1.0);
        // Shift phases and the engine inputs each passes (the engine model's `shift_cut` stays the
        // interface; the driveline decides the throttle it carries):
        // - latency: the old gear drives on the pedals as they are (the actuator has not started).
        // - gear out (disengage): no clutch capacity. An upshift passes zero throttle with
        //   `shift_cut`, so the unloaded engine's own braking pulls its speed down toward the next
        //   gear's instead of flaring on the cut share alone; a downshift passes a blip throttle
        //   (no cut) proportional to the error to the target gear's gearbox speed, the sources'
        //   downshift blip (`notes/vehicle-dynamics-driveline.md` "Gearbox and shifting").
        // - engage: the gear is in, capacity ramps with `shift_factor`, the cut is off and the
        //   throttle passed ramps back to the pedal over the phase (an out-of-neutral engagement
        //   passes the pedal uncut throughout: the driver works the clutch pedal there).
        let mut shift_factor = 1.0f32;
        let mut throttle_in = pedal_throttle;
        let mut shift_cut_in = false;
        if let Some(mut sh) = self.shift.take() {
            // The blip a downshift asks for now: proportional to the error to the target gear's speed.
            let blip =
                ((driven_mean * d.ratio(sh.target) - self.engine_speed) * defaults::SHIFT_BLIP_GAIN).clamp(0.0, 1.0);
            if sh.latency_left > 0.0 {
                // The latency: the core's delay between the request and the actuator starting. Nothing
                // has moved yet, so the old gear drives on the pedals as they are.
                sh.latency_left -= dt;
                self.shift = Some(sh);
            } else if sh.out_left > 0.0 {
                sh.out_left -= dt;
                shift_factor = 0.0;
                match sh.kind {
                    ShiftKind::Down => throttle_in = pedal_throttle.max(blip),
                    _ => {
                        throttle_in = 0.0;
                        shift_cut_in = true;
                    }
                }
                if sh.out_left <= 0.0 {
                    self.gear = sh.target;
                }
                self.shift = Some(sh);
            } else {
                // The gear is in from the engage phase's first step (for an out-of-neutral shift it
                // was set as the gear-out phase ended; a neutral engagement sets it here).
                self.gear = sh.target;
                sh.engage_left -= dt;
                let ramp =
                    if sh.engage_total > 0.0 { 1.0 - (sh.engage_left / sh.engage_total).clamp(0.0, 1.0) } else { 1.0 };
                shift_factor = ramp;
                throttle_in = match sh.kind {
                    ShiftKind::Down => pedal_throttle.max(blip) * ramp,
                    ShiftKind::NeutralIn => pedal_throttle,
                    ShiftKind::Up => pedal_throttle * ramp,
                };
                if sh.engage_left > 0.0 {
                    self.shift = Some(sh);
                }
            }
        }

        let limited = self.engine_speed > d.rev_limit_rad_s;
        // The read's effective throttle: what the control unit passed the model this step, nothing over
        // the limit.
        self.throttle = if limited { 0.0 } else { throttle_in };
        // The read's engagement: the pedal's bite-curve share and the shift's engagement ramp over it
        // (the clutch function below applies the same curve to the capacity it is given).
        self.clutch_engagement = (bite_fraction(control.clutch) * shift_factor).clamp(0.0, 1.0);
        let total_ratio = d.ratio(self.gear);
        // The engine is free of the wheels in neutral and with no clutch capacity (the pedal in the dead travel).
        let free = self.gear == 0 || total_ratio == 0.0 || bite_fraction(control.clutch) == 0.0;
        // The starter, NGP's rule (`rbr_physics::engine_driveline::starter`, `starter.rs`): it cranks while the
        // ignition (the control's aux bit) has been held for more than `STARTER_HOLD_FROM` and at most `STARTER_HOLD_TO`,
        // counted from the ignition last clear; a hold that is let go early, or runs past the window, cranks nothing,
        // and the ignition clears the count. NGP's has no gear or clutch gate either (the engine is turned over
        // against whatever drives it). It turns a dead engine over: once it reaches cranking speed the engine fires,
        // and the engine model's own idle takes it from there. A running engine is not touched: NGP's starter
        // fades out over the top quarter of its idle band, ours (a pinion that lets go) does it at the catch.
        self.ignition_held = if control.aux != 0 { self.ignition_held + dt } else { 0.0 };
        let starter_on =
            self.ignition_held > defaults::STARTER_HOLD_FROM && self.ignition_held <= defaults::STARTER_HOLD_TO;
        if !self.running && starter_on && self.engine_speed >= defaults::CRANKING_SPEED {
            self.running = true;
        }
        let cranking = !self.running && starter_on;
        self.cranking = cranking;

        // Each driven wheel's share of the shaft torque (open diffs split an axle's evenly), as the
        // distribution below applies it; the clutch's equalisation coefficient derives from them.
        let mut shares = [0.0f32; 4];
        match d.layout {
            Layout::Fwd => {
                shares[0] = 0.5;
                shares[1] = 0.5;
            }
            Layout::Rwd => {
                shares[2] = 0.5;
                shares[3] = 0.5;
            }
            Layout::Awd => {
                let rear = d.rear_split * 0.5;
                let front = (1.0 - d.rear_split) * 0.5;
                shares = [front, front, rear, rear];
            }
        }

        // Engine: the chosen model's net crank torque, without the clutch's reaction yet (the clutch
        // impulse below takes it). The model's inputs are this step's plain facts: the throttle and
        // shift state the phases above decided, a standard atmosphere, no damage or extra friction,
        // and stalled only at a standstill (the plain flag).
        let running = self.running;
        let engine_torque = self.engine.torque(&rbr_engine::Inputs {
            dt,
            speed: self.engine_speed,
            wheels: std::array::from_fn(|i| (spins[i] * radii[i]).abs()),
            body_speed,
            throttle: if running { throttle_in } else { 0.0 },
            shift_cut: shift_cut_in,
            damage: 1.0,
            pressure: defaults::AIR_PRESSURE,
            temperature: defaults::AIR_TEMPERATURE,
            friction: 0.0,
            stalled: !running,
            engine_temperature: rbr_engine::friction::T_OIL_REF as f32,
        });
        // A dead engine has no idle hold and no drive: its own braking is all it passes (the model's idle valve
        // would otherwise lift it again, with the throttle shut, on any clutch state).
        let engine_torque = if running { engine_torque } else { engine_torque.min(0.0) };
        // The starter's torque, while it turns the dead engine over to cranking speed (an engine that does not fire
        // below it, as `realistic` does not under 150 rpm, would stay at rest without it).
        let engine_torque =
            if cranking { engine_torque + defaults::STARTER_TORQUE_FRACTION * d.peak_torque } else { engine_torque };
        let engine_pred = (self.engine_speed + engine_torque / d.engine_inertia * dt).max(0.0);

        // The wheels' predicted spins without drive: the tyres' reaction, rolling moments and brakes.
        // A brake that alone would reverse a wheel holds it at rest instead, and a wheel at rest stays
        // there while the brake can hold the other torques (static friction at the disc).
        let pedal_brake = control.brake.clamp(0.0, 1.0);
        let pedal_hand = control.handbrake.clamp(0.0, 1.0);
        let mut spins_out = [0.0f32; 4];
        // Each wheel's brake torque available and the other torques on it, for the drive below: a wheel the brake
        // holds at rest (`held`) stays held while the brake can also take the drive's torque.
        let mut brakes = [0.0f32; 4];
        let mut others = [0.0f32; 4];
        let mut held = [false; 4];
        for i in 0..4 {
            let brake = wheel_brake_torque(i, pedal_brake, pedal_hand, brake_max[i], handbrake_rear);
            let other = -radii[i] * forward_forces[i] + rolling_moments[i];
            (brakes[i], others[i]) = (brake, other);
            let spin = spins[i];
            let brake_torque = if spin > 0.0 {
                -brake
            } else if spin < 0.0 {
                brake
            } else {
                -other.clamp(-brake, brake)
            };
            let mut next = spin + (other + brake_torque) / wheel_inertias[i] * dt;
            if spin != 0.0 && next * spin < 0.0 && other.abs() <= brake {
                next = 0.0;
            }
            held[i] = next == 0.0 && brake > 0.0 && other.abs() <= brake;
            spins_out[i] = next;
        }

        // The clutch against the predicted slip (engine predicted less the gearbox input the
        // predicted driven spins imply), as the pure `clutch` function of slip, pedal, capacity and
        // inertias. The output side's coefficient: the driven mean's reflected change per unit
        // impulse, ratio^2 x efficiency x the mean of share/inertia over the driven wheels (each
        // wheel takes its share of the shaft); the shift's ramp scales the capacity given. The losses
        // oppose the power's flow: driving, the wheels get the crank's torque times the efficiency; on
        // the overrun (the wheels driving the engine) they must give the crank's torque over it, so the
        // gears never pass the engine more power than the wheels gave (times it, the overrun made power).
        let mut efficiency = d.efficiency;
        let clutch_out = if self.gear == 0 || total_ratio == 0.0 {
            ClutchOut { torque: 0.0, locked: false }
        } else {
            let driven_indices: &[usize] = match d.layout {
                Layout::Fwd => &[0, 1],
                Layout::Rwd => &[2, 3],
                Layout::Awd => &[0, 1, 2, 3],
            };
            let mean_pred = driven_indices.iter().map(|&i| spins_out[i]).sum::<f32>() / driven_indices.len() as f32;
            let slip = engine_pred - mean_pred * total_ratio;
            // The engine faster than the gearbox input (positive slip, in any gear) drives the wheels.
            if slip < 0.0 && d.efficiency > 0.0 {
                efficiency = 1.0 / d.efficiency;
            }
            // A wheel the brake holds does not turn under the clutch's impulse (static friction at the disc: an
            // infinite inertia), so it adds nothing; with every driven wheel held the clutch stops the engine.
            let share_mean =
                driven_indices.iter().filter(|&&i| !held[i]).map(|&i| shares[i] / wheel_inertias[i]).sum::<f32>()
                    / driven_indices.len() as f32;
            let output_coeff = total_ratio * total_ratio * efficiency * share_mean;
            clutch(slip, control.clutch, d.clutch_capacity * shift_factor, d.engine_inertia, output_coeff, dt)
        };
        self.engine_speed = (engine_pred - clutch_out.torque * dt / d.engine_inertia).max(0.0);
        if !free && self.engine_speed < d.idle_rad_s * defaults::STALL_SPEED_FRACTION {
            self.running = false;
        }
        let clutch_torque = clutch_out.torque;
        self.clutch_torque = clutch_torque;

        // The transmitted torque at the wheels, split by layout through the shares above (open diffs
        // split an axle's evenly), added to the predicted spins.
        let shaft = clutch_torque * total_ratio * efficiency;
        let mut drive = [0.0f32; 4];
        for i in 0..4 {
            drive[i] = shaft * shares[i];
            if held[i] {
                // The brake holds the wheel at rest while it can take the drive with the other torques; past that it
                // slides, opposing the net torque with all it has.
                let net = others[i] + drive[i];
                let slide = (net.abs() - brakes[i]).max(0.0);
                spins_out[i] = net.signum() * slide / wheel_inertias[i] * dt;
            } else {
                spins_out[i] += drive[i] / wheel_inertias[i] * dt;
            }
        }

        // The diffs' couplings, on the predicted spins: each passes torque from its faster output to its
        // slower, never more than would equalise them this step (see the module doc). The centre diff
        // couples the axles as nodes (their inertia-weighted mean speeds), after the axle diffs, so it
        // shifts both wheels of an axle by the same speed and cannot reopen the axle's difference.
        let driven_speed: f32 = (0..4)
            .filter(|&i| match d.layout {
                Layout::Fwd => i < 2,
                Layout::Rwd => i >= 2,
                Layout::Awd => true,
            })
            .map(|i| (spins[i] * radii[i]).abs())
            .sum::<f32>()
            / match d.layout {
                Layout::Fwd | Layout::Rwd => 2.0,
                Layout::Awd => 4.0,
            };
        let front_driven = matches!(d.layout, Layout::Fwd | Layout::Awd);
        let rear_driven = matches!(d.layout, Layout::Rwd | Layout::Awd);
        if front_driven {
            couple_pair(
                &mut spins_out,
                spins,
                wheel_inertias,
                0,
                1,
                &d.diffs[1],
                drive[0] + drive[1],
                pedal_throttle,
                pedal_brake,
                driven_speed,
                dt,
            );
        }
        if rear_driven {
            couple_pair(
                &mut spins_out,
                spins,
                wheel_inertias,
                2,
                3,
                &d.diffs[2],
                drive[2] + drive[3],
                pedal_throttle,
                pedal_brake,
                driven_speed,
                dt,
            );
        }
        // The centre diff, but while the handbrake is pulled to its release (NGP's test).
        let released = d.centre_release.is_some_and(|release| pedal_hand >= release);
        if matches!(d.layout, Layout::Awd) && !released {
            couple_centre(
                &mut spins_out,
                spins,
                wheel_inertias,
                &d.diffs[0],
                shaft,
                pedal_throttle,
                pedal_brake,
                driven_speed,
                dt,
            );
        }
        spins_out
    }
}

/// One axle diff's coupling between wheels `a` and `b` (see the module doc).
#[allow(clippy::too_many_arguments)]
fn couple_pair(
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
#[allow(clippy::too_many_arguments)]
fn couple_centre(
    spins: &mut [f32; 4],
    now: &[f32; 4],
    inertias: &[f32; 4],
    diff: &BuiltDiff,
    input_torque: f32,
    throttle: f32,
    brake: f32,
    speed_ms: f32,
    dt: f32,
) {
    let (inf, inr) = (inertias[0] + inertias[1], inertias[2] + inertias[3]);
    if inf <= 0.0 || inr <= 0.0 {
        return;
    }
    let wf = (inertias[0] * spins[0] + inertias[1] * spins[1]) / inf;
    let wr = (inertias[2] * spins[2] + inertias[3] * spins[3]) / inr;
    let delta = wf - wr;
    let equalise = delta * inf * inr / (inf + inr);
    let wf_now = (inertias[0] * now[0] + inertias[1] * now[1]) / inf;
    let wr_now = (inertias[2] * now[2] + inertias[3] * now[3]) / inr;
    let j = diff.impulse(wf_now - wr_now, equalise, input_torque, throttle, brake, speed_ms, dt);
    spins[0] -= j / inf;
    spins[1] -= j / inf;
    spins[2] += j / inr;
    spins[3] += j / inr;
}

/// A wheel's brake torque, N·m: the service brake's `pedal · max`, and on a rear wheel the handbrake's
/// `pedal_hand · handbrake_rear / 2` as well, the larger of the two (the calliper takes the larger of the lines'
/// demands, not their sum: AC's `max(service, handbrake)`).
pub fn wheel_brake_torque(wheel: usize, pedal: f32, pedal_hand: f32, max: f32, handbrake_rear: f32) -> f32 {
    let service = pedal * max;
    if wheel >= 2 {
        service.max(pedal_hand * handbrake_rear * 0.5)
    } else {
        service
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec_with(layout: Layout, efficiency: f64, source: rbr_car_spec::car::Source) -> SpecCar {
        use rbr_car_spec::car::{Axis, Curve};
        let mut car = SpecCar { source: Some(source), ..SpecCar::default() };
        car.engine.torque = Some(Curve {
            x: Axis::new("engine speed", "rpm"),
            y: Axis::new("torque", "N·m"),
            points: vec![[1000.0, 300.0], [4000.0, 400.0], [7000.0, 350.0]],
        });
        car.driveline.gear_ratios = vec![3.0, 2.0];
        car.driveline.final_drive = Some(4.0);
        car.driveline.layout = Some(layout);
        car.driveline.efficiency = Some(efficiency);
        car
    }

    #[test]
    fn an_ngp_four_wheel_drive_file_loses_at_least_the_real_cars_share() {
        use rbr_car_spec::car::Source::{Ac, Ngp};
        let eff = |layout, e, source| Driveline::build(&spec_with(layout, e, source)).unwrap().efficiency;
        assert!((eff(Layout::Awd, 0.88, Ngp) - 0.83).abs() < 1e-6, "12 % file loss -> 17 %");
        assert!((eff(Layout::Awd, 0.80, Ngp) - 0.80).abs() < 1e-6, "a larger file loss stays");
        assert!((eff(Layout::Fwd, 0.90, Ngp) - 0.90).abs() < 1e-6, "two-wheel drive keeps the file's");
        assert!((eff(Layout::Awd, 0.88, Ac) - 0.88).abs() < 1e-6, "another source's stays");
    }

    fn diff(kind: DiffKind, preload: f32, lock: f32) -> BuiltDiff {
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

    // The clutch and shift round's tests. The driveline under test is a synthetic AWD car: engine
    // inertia 0.16 kg m2, peak torque 400 N m (capacity 640), ratios 3.2/2.1/... by a 4.0 final drive.
    fn test_driveline() -> Driveline {
        let rad = |rpm: f32| rpm * std::f32::consts::TAU / 60.0;
        let params = rbr_engine::Params {
            torque_knots: vec![
                (rad(0.0), 0.5),
                (rad(1000.0), 0.75),
                (rad(4000.0), 1.0),
                (rad(5500.0), 1.0),
                (rad(7000.0), 0.85),
            ],
            max_torque: 400.0,
            rev_limit: rad(7200.0),
            idle_speed: rad(1000.0),
            brake_coefficient: 0.25,
            turbo: false,
            cylinder_volume: 0.0,
            inlet_area: 0.0018,
            torque_cut: 0.4,
            inertia: 0.16,
            car: rbr_engine::Car::default(),
        };
        Driveline {
            torque_curve: vec![[0.0, 200.0], [7000.0, 340.0]],
            peak_torque: 400.0,
            idle_rad_s: rad(1000.0),
            rev_limit_rad_s: rad(7200.0),
            engine_inertia: 0.16,
            gearbox_out_inertia: 0.0,
            gear_ratios: vec![3.2, 2.1, 1.6, 1.3, 1.05, 0.85],
            reverse_ratio: 3.4,
            final_drive: 4.0,
            layout: Layout::Awd,
            rear_split: 0.5,
            diffs: [diff(DiffKind::Open, 0.0, 0.0), diff(DiffKind::Open, 0.0, 0.0), diff(DiffKind::Open, 0.0, 0.0)],
            centre_release: None,
            efficiency: 0.9,
            clutch_capacity: 640.0,
            shifts: [ShiftPhases { latency: 0.05, disengage: 0.08, engage: 0.12 }; 2],
            shift_rpms: Vec::new(),
            engine_params: params,
        }
    }

    fn test_state(d: &Driveline, gear: i32, engine_speed: f32) -> DriveState {
        let mut s = DriveState::new(rbr_engine::model("curve", &d.engine_params).unwrap().unwrap());
        s.gear = gear;
        s.engine_speed = engine_speed;
        s
    }

    fn step_drive(s: &mut DriveState, d: &Driveline, dt: f32, c: &CarControl, spins: &mut [f32; 4]) -> f32 {
        let body = spins.iter().map(|w| w * 0.31).sum::<f32>() / 4.0;
        *spins = s.step(d, dt, c, spins, &[1.0; 4], &[0.0; 4], &[0.0; 4], &[0.31; 4], &[0.0; 4], 0.0, body);
        s.engine_speed
    }

    #[test]
    fn the_overrun_passes_the_engine_no_more_power_than_the_wheels_give() {
        // Closed throttle in third, the engine locked to free-rolling wheels: the engine's braking absorbs
        // `T ω dt` a step, and the gears lose more on top, so the system's kinetic energy falls by at least that.
        let d = test_driveline();
        let ratio = d.ratio(3);
        let (wheel, dt) = (60.0f32, 0.007);
        let mut s = test_state(&d, 3, wheel * ratio);
        let mut spins = [wheel; 4];
        let energy = |s: &DriveState, w: &[f32; 4]| {
            0.5 * d.engine_inertia * s.engine_speed.powi(2) + w.iter().map(|x| 0.5 * x * x).sum::<f32>()
        };
        for _ in 0..20 {
            let (before, omega) = (energy(&s, &spins), s.engine_speed);
            let braking = 0.25 * 400.0 * omega / d.rev_limit_rad_s;
            step_drive(&mut s, &d, dt, &CarControl::default(), &mut spins);
            let lost = before - energy(&s, &spins);
            assert!(
                lost >= braking * omega * dt * 0.999,
                "lost {lost} J, the engine alone absorbs {}",
                braking * omega * dt
            );
        }
    }

    #[test]
    fn the_bite_curve_is_dead_then_slow_then_near_linear_to_full() {
        assert_eq!(bite_fraction(1.0), 0.0, "fully pressed: no capacity");
        assert_eq!(bite_fraction(1.0 - defaults::CLUTCH_BITE_START), 0.0, "contact at the bite start");
        assert_eq!(bite_fraction(0.0), 1.0, "fully released: full capacity");
        let at = |x: f32| {
            bite_fraction(
                1.0 - (defaults::CLUTCH_BITE_START + x * (defaults::CLUTCH_BITE_END - defaults::CLUTCH_BITE_START)),
            )
        };
        assert!((at(0.5) - 0.375).abs() < 1e-6, "mid {}", at(0.5));
        // Slow onset: the first tenth of the window gives about 2 % of capacity, under its linear share.
        assert!(at(0.1) < 0.02 && at(0.1) > 0.0, "onset {}", at(0.1));
        // Still rising at full: the last tenth of the window adds about a tenth of capacity (smoothstep's 3 %).
        assert!(1.0 - at(0.9) > 0.09, "end slope {}", 1.0 - at(0.9));
        // Monotone through the window.
        assert!((0..=100).map(|k| at(k as f32 / 100.0)).collect::<Vec<_>>().windows(2).all(|w| w[1] >= w[0]));
        assert!(bite_fraction(0.3) > bite_fraction(0.4) && bite_fraction(0.4) > 0.0);
        assert_eq!(bite_fraction(0.5), 0.0, "still in the dead travel just before the bite");
    }

    #[test]
    fn the_pedal_for_a_share_of_capacity_inverts_the_bite_curve() {
        for k in 0..=20 {
            let share = k as f32 / 20.0;
            let got = bite_fraction(pedal_for_fraction(share));
            assert!((got - share).abs() < 1e-4, "asked {share}, the pedal gives {got}");
        }
        // The ends: a share of nothing sits at the bite start (still no capacity), all of it at the window's end.
        assert!((pedal_for_fraction(0.0) - (1.0 - defaults::CLUTCH_BITE_START)).abs() < 1e-5);
        assert!((pedal_for_fraction(1.0) - (1.0 - defaults::CLUTCH_BITE_END)).abs() < 1e-5);
    }

    #[test]
    fn a_rear_wheel_takes_the_larger_of_service_and_handbrake() {
        // Service 1000 N·m at the pedal, handbrake 1800 N·m on the axle (900 a wheel).
        assert_eq!(wheel_brake_torque(2, 1.0, 1.0, 1000.0, 1800.0), 1000.0);
        assert_eq!(wheel_brake_torque(2, 0.5, 1.0, 1000.0, 1800.0), 900.0);
        assert_eq!(wheel_brake_torque(3, 0.0, 1.0, 1000.0, 1800.0), 900.0);
        // The front wheels know no handbrake.
        assert_eq!(wheel_brake_torque(0, 0.5, 1.0, 1000.0, 1800.0), 500.0);
    }

    #[test]
    fn braked_wheels_at_rest_stall_an_engaged_engine_and_stay_at_rest() {
        // First gear, clutch released, the brakes on at rest: the brakes hold the wheels against the idle hold's
        // torque through the clutch, so the engine stops (0, not a creep speed shared with the wheels) and the
        // wheels do not turn. Before, the drive was added after the brake's hold: the wheels turned a little each
        // step and the engine ran at the speed they shared (tens of rpm at 1/720 s).
        let d = test_driveline();
        let dt = 1.0 / 720.0;
        let run = |brake: f32, brake_max: f32, throttle: f32| {
            let mut s = test_state(&d, 1, d.idle_rad_s);
            let mut spins = [0.0f32; 4];
            let c = CarControl { brake, throttle, ..CarControl::default() };
            let mut most = 0.0f32;
            for _ in 0..720 {
                spins =
                    s.step(&d, dt, &c, &spins, &[1.0; 4], &[0.0; 4], &[0.0; 4], &[0.31; 4], &[brake_max; 4], 0.0, 0.0);
                most = spins.iter().fold(most, |m, w| m.max(w.abs()));
            }
            (s.engine_speed, most)
        };
        let (engine, most) = run(1.0, 2000.0, 0.0);
        assert!(engine < 1e-3, "engine {engine} rad/s against held wheels");
        assert_eq!(most, 0.0, "a held wheel turned");
        // Full throttle against brakes too weak for it: the wheels slide through the brakes and turn.
        let (_, most) = run(1.0, 20.0, 1.0);
        assert!(most > 1.0, "weak brakes held {most}");
        // No brake: the idle hold drives the wheels.
        let (_, most) = run(0.0, 2000.0, 0.0);
        assert!(most > 0.1, "free wheels {most}");
    }

    #[test]
    fn the_clutch_sticks_under_capacity_and_slides_at_it() {
        // The pure function's terms: engine inertia 0.25 and output coeff 1 (total coeff 5), capacity
        // 100 N m for 10 ms at a released pedal, so the cap impulse is 1.0 N m s.
        let at = |slip: f32| clutch(slip, 0.0, 100.0, 0.25, 1.0, 0.01);
        // Inside the band, a needed impulse under the cap sticks and transmits exactly the demand:
        // slip 2 needs 0.4 N m s, a torque of 40 over 10 ms.
        let out = at(2.0);
        assert!((out.torque - 40.0).abs() < 1e-4 && out.locked, "{out:?}");
        // Outside the band, sliding at capacity with the slip's sign, either way, not locked.
        let out = at(100.0);
        assert!((out.torque - 100.0).abs() < 1e-4 && !out.locked, "{out:?}");
        let out = at(-100.0);
        assert!((out.torque + 100.0).abs() < 1e-4 && !out.locked, "{out:?}");
        // A pressed pedal (in the bite curve's dead travel) transmits nothing; so does no capacity.
        assert_eq!(clutch(100.0, 1.0, 100.0, 0.25, 1.0, 0.01), ClutchOut { torque: 0.0, locked: false });
        assert_eq!(clutch(100.0, 0.0, 0.0, 0.25, 1.0, 0.01).torque, 0.0);
        // Breakaway inside the band: slip 3 (the band edge) needs 0.6 N m s, over a 10 N m capacity's
        // 0.1 N m s cap for 10 ms, so it slides at that capacity instead of sticking.
        let out = clutch(3.0, 0.0, 10.0, 0.25, 1.0, 0.01);
        assert!((out.torque - 10.0).abs() < 1e-4 && !out.locked, "{out:?}");
        // The torque never reverses the slip in one step: the impulse it implies is at most the
        // impulse that would bring the slip to zero.
        for slip in [-50.0f32, -2.0, 0.0, 2.0, 50.0] {
            let j = at(slip).torque * 0.01;
            assert!(j.abs() <= (slip / 5.0).abs() + 1e-6, "{slip}: {j} overshoots equalising");
        }
    }

    #[test]
    fn the_clutch_locks_under_load_and_holds_at_both_steps() {
        // Stability check: the lock must arrive and hold (slip inside the band, no chatter) at the
        // 1/720 s game step and at the 7 ms test step, engine driving free wheels from a slip.
        for dt in [1.0 / 720.0, 0.007] {
            let d = test_driveline();
            let mut s = test_state(&d, 1, 350.0);
            let mut spins = [0.0f32; 4];
            let c = CarControl { throttle: 0.5, ..Default::default() };
            let mut locked_at = None;
            for step in 0..(3.0 / dt) as usize {
                step_drive(&mut s, &d, dt, &c, &mut spins);
                let input = spins.iter().sum::<f32>() / 4.0 * d.ratio(1);
                if (s.engine_speed - input).abs() <= defaults::CLUTCH_STICK_BAND_RAD_S {
                    locked_at.get_or_insert(step);
                } else if locked_at.is_some() {
                    panic!("dt {dt}: lock lost at step {step}, slip {}", s.engine_speed - input);
                }
            }
            assert!(locked_at.is_some(), "dt {dt}: never locked");
            assert!(s.engine_speed.is_finite() && spins.iter().all(|w| w.is_finite()), "dt {dt}: finite");
        }
    }

    #[test]
    fn the_clutch_slips_at_a_partial_pedal_instead_of_locking() {
        // Pedal just into the bite window: capacity about 1% of full, so the wheels creep and the
        // slip stays wide open where the full pedal (above) locks.
        let d = test_driveline();
        let mut s = test_state(&d, 1, 400.0);
        let mut spins = [0.0f32; 4];
        let c = CarControl { throttle: 1.0, clutch: 0.43, ..Default::default() };
        assert!(bite_fraction(c.clutch) > 0.0 && bite_fraction(c.clutch) < 0.05);
        for _ in 0..200 {
            step_drive(&mut s, &d, 0.007, &c, &mut spins);
        }
        let input = spins.iter().sum::<f32>() / 4.0 * d.ratio(1);
        assert!(spins.iter().all(|w| *w > 0.0), "creeping: {spins:?}");
        assert!(s.engine_speed - input > 50.0, "still slipping: engine {} input {}", s.engine_speed, input);
    }

    #[test]
    fn an_upshift_at_full_throttle_neither_flares_nor_bogs() {
        // Margins, stated: during the shift the engine may not flare past its pre-shift speed by
        // more than 20 rad/s (about 190 rpm), nor dip under the road speed's speed in the new gear
        // by more than 30 rad/s (about 290 rpm) - a real engagement reconciles the remainder. From the
        // actuator's start: through the latency the old gear drives on (the next test).
        let mut d = test_driveline();
        d.shifts[0].latency = 0.0;
        let pre = 650.0;
        let mut s = test_state(&d, 1, pre);
        let mut spins = [pre / d.ratio(1); 4];
        let sync_next = spins[0] * d.ratio(2);
        let dt = 1.0 / 720.0;
        let (mut lo, mut hi) = (pre, pre);
        for step in 0..(2.0 / dt) as usize {
            let c = CarControl { throttle: 1.0, flags: if step == 0 { 0x01 } else { 0 }, ..Default::default() };
            step_drive(&mut s, &d, dt, &c, &mut spins);
            if s.shift.is_some() {
                lo = lo.min(s.engine_speed);
                hi = hi.max(s.engine_speed);
            }
        }
        eprintln!(
            "upshift: pre {pre:.0}, sync next {sync_next:.0}, engine during shift {lo:.0}..{hi:.0}, gear {}",
            s.gear
        );
        assert_eq!(s.gear, 2);
        assert!(hi <= pre + 20.0, "flare: {hi:.0} over pre {pre:.0}");
        assert!(lo >= sync_next - 30.0, "bog: {lo:.0} under sync {sync_next:.0}");
    }

    #[test]
    fn shift_phases_come_from_the_core_then_the_gearbox_kind() {
        use rbr_car_spec::car::{Driveline as Core, GearboxKind};
        let phases = |d: &Core, down| {
            let p = ShiftPhases::from_core(d, down);
            [p.latency, p.disengage, p.engage]
        };
        // Nothing stated: the old constants both ways.
        let none = Core::default();
        assert_eq!(phases(&none, false), [0.05, 0.08, 0.12]);
        assert_eq!(phases(&none, true), [0.05, 0.08, 0.12]);
        // An NGP pack states all three: they stand both ways, whatever the kind.
        let ngp = Core {
            shift_latency: Some(0.02),
            gear_disengage_time: Some(0.03),
            gear_engage_time: Some(0.04),
            gearbox_kind: Some(GearboxKind::HPattern),
            ..Core::default()
        };
        assert_eq!(phases(&ngp, false), [0.02, 0.03, 0.04]);
        assert_eq!(phases(&ngp, true), [0.02, 0.03, 0.04]);
        // A kind alone: its fallback, the paddle's down 1.5 x its up.
        let paddle = Core { gearbox_kind: Some(GearboxKind::SequentialPaddle), ..Core::default() };
        assert_eq!(phases(&paddle, false), [0.01, 0.015, 0.025]);
        assert_eq!(phases(&paddle, true), [0.015, 0.0225, 0.0375]);
        assert_eq!(
            phases(&Core { gearbox_kind: Some(GearboxKind::HPattern), ..Core::default() }, false),
            [0.05, 0.2, 0.15]
        );
        // AC's whole-shift times set each direction's gear out plus engage, split as the phases are.
        let ac = Core { shift_time_up: Some(0.1), shift_time_down: Some(0.25), ..Core::default() };
        let (up, down) = (phases(&ac, false), phases(&ac, true));
        assert!((up[1] + up[2] - 0.1).abs() < 1e-6 && (up[1] / up[2] - 0.08 / 0.12).abs() < 1e-5, "{up:?}");
        assert!((down[1] + down[2] - 0.25).abs() < 1e-6 && down[0] == 0.05, "{down:?}");
    }

    #[test]
    fn through_the_latency_the_old_gear_drives_on() {
        // Until the actuator starts the request changes nothing: first gear stays in, the throttle
        // passed is the pedal's and the clutch stays engaged; the gear comes out only after it.
        let d = test_driveline();
        let mut s = test_state(&d, 1, 400.0);
        let mut spins = [400.0 / d.ratio(1); 4];
        let dt = 1.0 / 720.0;
        let latency_steps = (d.shifts[0].latency / dt) as usize;
        for step in 0..latency_steps {
            let c = CarControl { throttle: 1.0, flags: if step == 0 { 0x01 } else { 0 }, ..Default::default() };
            step_drive(&mut s, &d, dt, &c, &mut spins);
            assert_eq!((s.gear, s.throttle, s.clutch_engagement), (1, 1.0, 1.0), "step {step}");
        }
        for _ in 0..4 {
            step_drive(&mut s, &d, dt, &CarControl { throttle: 1.0, ..Default::default() }, &mut spins);
        }
        assert_eq!((s.throttle, s.clutch_engagement), (0.0, 0.0), "the gear is out after the latency");
    }

    #[test]
    fn a_braked_wheel_at_rest_stays_there() {
        // A locked wheel under a tyre torque the brake can hold stays at rest every step (it used to
        // take one free step whenever its spin was exactly zero, chattering between 0 and a creep).
        let d = test_driveline();
        let mut s = test_state(&d, 0, 100.0);
        let mut spins = [0.0f32; 4];
        let c = CarControl { brake: 1.0, ..Default::default() };
        for _ in 0..10 {
            // A braking tyre force of 3 kN on each wheel (torque 930 N m forward at 0.31 m) under 1500 N m.
            spins =
                s.step(&d, 0.007, &c, &spins, &[1.0; 4], &[-3000.0; 4], &[0.0; 4], &[0.31; 4], &[1500.0; 4], 0.0, 20.0);
            assert_eq!(spins, [0.0; 4]);
        }
    }

    #[test]
    fn a_downshift_blips_the_engine_up_to_sync() {
        // Margins, stated: by the shift's end the engine is within 80 rad/s (about 760 rpm) of the
        // target gear's speed at the road speed, and never more than 80 past it during the shift.
        let d = test_driveline();
        let mut s = test_state(&d, 2, 380.0);
        let mut spins = [380.0 / d.ratio(2); 4];
        let sync_next = spins[0] * d.ratio(1);
        let dt = 1.0 / 720.0;
        let mut hi = 380.0f32;
        for step in 0..(2.0 / dt) as usize {
            let c = CarControl { flags: if step == 0 { 0x02 } else { 0 }, ..Default::default() };
            step_drive(&mut s, &d, dt, &c, &mut spins);
            if s.shift.is_some() {
                hi = hi.max(s.engine_speed);
            }
        }
        eprintln!(
            "downshift: sync next {sync_next:.0}, engine peak during shift {hi:.0}, end {:.0}, gear {}",
            s.engine_speed, s.gear
        );
        assert_eq!(s.gear, 1);
        assert!(hi <= sync_next + 80.0, "blip overshoot: {hi:.0} over sync {sync_next:.0}");
        let input = spins.iter().sum::<f32>() / 4.0 * d.ratio(1);
        assert!((s.engine_speed - input).abs() <= 80.0, "end {} vs input {}", s.engine_speed, input);
    }
}
