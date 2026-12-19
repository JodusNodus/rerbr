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

mod clutch;
mod diff;
pub mod heat;
mod shift;
mod state;

pub use crate::brakes::wheel_brake_torque;
pub use clutch::{clutch, pedal_for_fraction, ClutchOut};
pub use diff::BuiltDiff;
pub use shift::ShiftPhases;
pub use state::DriveState;

use crate::defaults;
use rbr_car_spec::car::Car as SpecCar;
use rbr_car_spec::parts::DiffKind;
use rbr_car_spec::Layout;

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
    /// What damage has done to the drive ([`DriveFx`]); none as built.
    pub fx: DriveFx,
}

/// What damaged parts do to the drive (`notes/physical-damage.md` phase 2), set by [`crate::Car::set_damage_effects`]. None
/// as built: every field then leaves the drive as the core built it, to the bit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveFx {
    /// A driveshaft is gone: its wheel is off the drive (wheels `[LF, RF, LR, RR]`).
    pub shaft_gone: [bool; 4],
    /// A differential is open whatever it was built as, unless it was built locked (centre, front, rear).
    pub diff_open: [bool; 3],
    /// The clutch's capacity as a fraction of the built one.
    pub clutch: f32,
    /// The most crank torque the gearbox holds a gear against, N·m; the gear drops out above it.
    pub gearbox_limit: f32,
    /// The gear actuator is gone: no new gear is selected.
    pub actuator_gone: bool,
    /// The starter is gone: the dead engine is not turned over.
    pub starter_gone: bool,
}

impl DriveFx {
    pub const NONE: DriveFx = DriveFx {
        shaft_gone: [false; 4],
        diff_open: [false; 3],
        clutch: 1.0,
        gearbox_limit: f32::INFINITY,
        actuator_gone: false,
        starter_gone: false,
    };
}

/// A differential damage left open.
static OPEN_DIFF: BuiltDiff = BuiltDiff {
    kind: DiffKind::Open,
    preload: 0.0,
    scale_torque: 0.0,
    lock_power: 0.0,
    lock_coast: 0.0,
    throttle_map: Vec::new(),
    brake_map: Vec::new(),
    speed_map: Vec::new(),
    viscous_coeff: 0.0,
};

/// The driven-wheel subsets by bit (wheel `i` is bit `i`), as the slices the step sums over.
const SUBSETS: [&[usize]; 16] = [
    &[],
    &[0],
    &[1],
    &[0, 1],
    &[2],
    &[0, 2],
    &[1, 2],
    &[0, 1, 2],
    &[3],
    &[0, 3],
    &[1, 3],
    &[0, 1, 3],
    &[2, 3],
    &[0, 2, 3],
    &[1, 2, 3],
    &[0, 1, 2, 3],
];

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
            fx: DriveFx::NONE,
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

    /// The curve's peak power, W (what the engine's cooling is sized to, [`heat::Params::for_power`]).
    pub fn peak_power(&self) -> f32 {
        let step = 50.0 * std::f32::consts::TAU / 60.0;
        let mut rad_s = self.idle_rad_s.max(step);
        let mut peak = 0.0f32;
        while rad_s <= self.rev_limit_rad_s {
            peak = peak.max(self.torque_at(rad_s) * rad_s);
            rad_s += step;
        }
        peak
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

    /// Differential `g` (0 centre, 1 front, 2 rear) as it works now: as built, or open where damage opened it (a differential
    /// built locked stays locked: nothing in it to wear).
    pub(super) fn diff(&self, g: usize) -> &BuiltDiff {
        if self.fx.diff_open[g] && self.diffs[g].kind != DiffKind::Locked {
            &OPEN_DIFF
        } else {
            &self.diffs[g]
        }
    }

    /// The wheels that take drive, as a bit each (wheel `i` is bit `i`): the layout's driven wheels, less those a
    /// gone driveshaft cut off. A wheel whose shaft is gone takes none; the wheel on the other side of its axle takes
    /// the axle's drive only through a locked differential: an open one gives torque to the side that resists
    /// least, which is the side with no shaft, so the axle carries none (a locking differential's bias needs the
    /// slow side's torque, which is none).
    pub(super) fn live_mask(&self) -> usize {
        let mut mask: usize = match self.layout {
            Layout::Fwd => 0b0011,
            Layout::Rwd => 0b1100,
            Layout::Awd => 0b1111,
        };
        for (diff, wheels) in [(1, [0usize, 1]), (2, [2, 3])] {
            let gone = wheels.map(|w| self.fx.shaft_gone[w]);
            let locked = self.diff(diff).kind == DiffKind::Locked;
            for (k, w) in wheels.into_iter().enumerate() {
                if gone[k] || (gone[1 - k] && !locked) {
                    mask &= !(1 << w);
                }
            }
        }
        mask
    }

    /// The wheels that take drive ([`Driveline::live_mask`]) as the slice the step sums over.
    pub(super) fn live(&self) -> &'static [usize] {
        SUBSETS[self.live_mask()]
    }

    /// Each driven wheel's share of the shaft torque by layout (open diffs split an axle's evenly). A wheel a gone
    /// driveshaft cut off takes none, and its share stays with its axle only where the other wheel still takes drive
    /// ([`Driveline::live_mask`]: a locked diff carries an axle on one wheel; an open one gives the axle's torque to
    /// the side that resists least, the side with no shaft, so the axle carries none).
    pub(crate) fn drive_shares(&self) -> [f32; 4] {
        let mut shares = [0.0f32; 4];
        match self.layout {
            Layout::Fwd => {
                shares[0] = 0.5;
                shares[1] = 0.5;
            }
            Layout::Rwd => {
                shares[2] = 0.5;
                shares[3] = 0.5;
            }
            Layout::Awd => {
                let rear = self.rear_split * 0.5;
                let front = (1.0 - self.rear_split) * 0.5;
                shares = [front, front, rear, rear];
            }
        }
        if self.fx.shaft_gone.iter().any(|&gone| gone) {
            let live = self.live_mask();
            for pair in [[0usize, 1], [2, 3]] {
                let (axle, alive) = (shares[pair[0]] + shares[pair[1]], pair.map(|w| live >> w & 1 == 1));
                for (w, on) in pair.into_iter().zip(alive) {
                    shares[w] = if !on {
                        0.0
                    } else if alive[0] && alive[1] {
                        shares[w]
                    } else {
                        axle
                    };
                }
            }
        }
        shares
    }

    /// The gearbox-output shaft's speed, rad/s, wheel side (before the gear ratio): the torque-share weighted mean
    /// of the wheels' spins ([`Driveline::drive_shares`]), renormalized by the live shares' total. This is the one
    /// shaft coordinate the clutch's slip, the shift's blip target and the car's gearbox-input speed share, so power
    /// agrees everywhere: a shaft torque `S` delivers `share_i S` to wheel `i`, and the power it delivers to the live
    /// wheels is `(sum of live shares) S shaft_speed` -- at a uniform wheel speed the shaft speed is that speed, even
    /// where a disconnected axle's share goes nowhere. A disconnected wheel carries no weight; where a locked diff
    /// keeps an axle on one wheel, that wheel carries the axle's share. Zero where no wheel takes drive.
    pub(crate) fn shaft_speed(&self, spins: &[f32; 4]) -> f32 {
        let shares = self.drive_shares();
        let total: f32 = shares.iter().sum();
        if total <= 0.0 {
            return 0.0;
        }
        shares.iter().zip(spins.iter()).map(|(&w, &s)| w * s).sum::<f32>() / total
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

    fn awd(rear_split: f32) -> Driveline {
        let mut d = Driveline::build(&spec_with(Layout::Awd, 0.9, rbr_car_spec::car::Source::Ac)).unwrap();
        d.rear_split = rear_split;
        d
    }

    #[test]
    fn shaft_speed_is_the_torque_share_weighted_wheel_speed() {
        // Rear split 0.7: the front wheels carry 0.15 of the torque each, the rear 0.35 each, so
        // the shaft speed follows the rear wheels more than the plain mean (25) does.
        let d = awd(0.7);
        let near = |got: f32, want: f32| assert!((got - want).abs() < 1e-4, "{got} vs {want}");
        near(d.shaft_speed(&[10.0, 20.0, 30.0, 40.0]), 29.0);
        near(d.shaft_speed(&[40.0, 40.0, 0.0, 0.0]), 12.0);
        // A uniform spin is the shaft speed whatever the split.
        near(awd(0.7).shaft_speed(&[12.0; 4]), 12.0);
        near(awd(0.2).shaft_speed(&[12.0; 4]), 12.0);
        // Two-wheel drive: the undriven wheels carry no weight.
        let fwd = Driveline::build(&spec_with(Layout::Fwd, 0.9, rbr_car_spec::car::Source::Ac)).unwrap();
        near(fwd.shaft_speed(&[10.0, 20.0, 99.0, 99.0]), 15.0);
    }

    #[test]
    fn shaft_speed_ignores_a_disconnected_axle() {
        // Front-left driveshaft gone, front diff open: the whole front axle carries no drive, so
        // the shaft speed is the rear wheels' mean, renormalized over their shares alone.
        let mut d = awd(0.7);
        d.fx.shaft_gone[0] = true;
        let near = |got: f32, want: f32| assert!((got - want).abs() < 1e-4, "{got} vs {want}");
        near(d.shaft_speed(&[100.0, 100.0, 10.0, 20.0]), 15.0);
        // The same axle on a locked diff: the live front wheel carries the axle's 0.3 share.
        d.diffs[1].kind = DiffKind::Locked;
        near(d.shaft_speed(&[100.0, 20.0, 10.0, 30.0]), 20.0);
    }

    #[test]
    fn shaft_speed_is_zero_when_no_wheel_takes_drive() {
        let mut d = awd(0.7);
        d.fx.shaft_gone = [true; 4];
        assert_eq!(d.shaft_speed(&[10.0, 20.0, 30.0, 40.0]), 0.0);
    }
}
