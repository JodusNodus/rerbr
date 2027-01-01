//! Engine, clutch, gearbox and wheel spins: the engine through `rbr-engine`'s `Model` (the car's data - curve,
//! inertia, idle, limit, braking, inlet and shift cut - built into [`rbr_engine::Params`] from the core in
//! [`Driveline::build`]; [`crate::BuildOptions`] picks the model, `realistic` by default), a stick-slip friction
//! clutch (capacity from the pedal through the bite curve), the gear ratios and final drive, the differentials by kind
//! (the core's `DiffKind`: open locks nothing; locked is rigid; a torque-biasing diff is a slipping clutch of its power
//! or coast share of half the carrier torque, at least its preload; viscous rises with the square root of its speed
//! difference where the core rates it, else in proportion to it; a mapped diff locks up to its scale torque times the
//! largest of its throttle, brake and speed map values at the current pedals and speed), and brakes from the core's
//! per-wheel maximum torque. The clutch, differentials and brakes are solved together in angular impulses
//! (`state/solve.rs`). A lock brings its two outputs to the same speed within its torque limit, with both brakes
//! available to hold a locked axle.
//! Gear shifts are the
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
pub use clutch::pedal_for_fraction;
pub use diff::BuiltDiff;
pub use shift::ShiftPhases;
pub use state::DriveState;

use crate::defaults;
use glam::Vec3;
use rbr_car_spec::car::{Car as SpecCar, Crank, Engine, IdleControl};
use rbr_car_spec::parts::DiffKind;
use rbr_car_spec::Layout;

/// What turning parts drag with when no torque goes through them, N m at rest and per rad/s: the gearbox at its input, a
/// final drive at its wheels' speed, and a wheel's bearings and pads.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drag {
    pub gearbox: [f32; 2],
    pub final_drive: [f32; 2],
    pub wheel: f32,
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
    /// The axis the crank turns about by the right hand, and the gearbox's input with it: the clutch joins them on one line.
    /// A unit vector in the car's ISO frame ([`crank_axis`]).
    pub crank_axis: Vec3,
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
    /// The share of the engine's most torque that reaches the road, `drag` taken off.
    pub efficiency: f32,
    pub drag: Drag,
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

/// What damaged parts do to the drive, set by [`crate::Car::set_damage_effects`]. None
/// as built: every field then leaves the drive as the core built it, to the bit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveFx {
    /// A driveshaft is gone: its wheel is off the drive, its stub still in the differential (wheels `[LF, RF, LR, RR]`).
    pub shaft_gone: [bool; 4],
    /// A folded wheel rubs in its arch (`solve::ARCH_RUB`).
    pub rubs: [bool; 4],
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
        rubs: [false; 4],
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
    viscous_exponent: 1.0,
};

/// The axis the crank turns about by the right hand, in the car's ISO frame (a wheel rolling forward: +Y): from its free end
/// to its clutch ([`Crank`]). A car that does not say how its crank lies has it across the car, or along it with rear wheel
/// drive, as 80 of the RSF list's 102 packs have. A 205 T16, its engine across the car, dropped its nose on a lift in
/// a jump, as this has it (wrcwings.tech, "Peugeot changed it all").
fn crank_axis(crank: Option<Crank>, layout: Layout) -> Vec3 {
    let usual = if layout == Layout::Rwd { Crank::Along } else { Crank::Across };
    match crank.unwrap_or(usual) {
        Crank::Across => Vec3::Y,
        Crank::AcrossReversed => Vec3::NEG_Y,
        // Clockwise seen from ahead of the car.
        Crank::Along => Vec3::NEG_X,
        Crank::AlongReversed => Vec3::X,
    }
}

/// The speed the differentials' `ends` turn the gearbox output at, over the final drive: weighted as they share its
/// torque (virtual work).
fn carrier_speed(rear_share: f64, ends: [f64; 4]) -> f64 {
    let [a, b, c, d] = ends;
    (1.0 - rear_share) * (0.5 * a + 0.5 * b) + rear_share * (0.5 * c + 0.5 * d)
}

/// A stated value, which has to be a finite number over `least`.
fn over(least: f64, field: &str, value: Option<f64>) -> Result<Option<f64>, String> {
    match value {
        Some(v) if !(v.is_finite() && v > least) => {
            Err(format!("engine.{field}: expected a finite value over {least}"))
        }
        v => Ok(v),
    }
}

/// The runners' and the electronic throttle's bore, m. A car has one kind of throttle.
fn throttle_bores(engine: &Engine) -> Result<(Option<f64>, Option<f64>), String> {
    let runner = over(0.0, "runner_throttle_bore", engine.runner_throttle_bore)?;
    let electronic = over(0.0, "electronic_throttle_bore", engine.electronic_throttle_bore)?;
    if [!engine.cable_throttle.is_empty(), runner.is_some(), electronic.is_some()].iter().filter(|s| **s).count() > 1 {
        return Err("engine: one of cable_throttle, runner_throttle_bore and electronic_throttle_bore".into());
    }
    if runner.is_some() && engine.turbo == Some(true) {
        return Err("engine.runner_throttle_bore: not with a turbo".into());
    }
    Ok((runner, electronic))
}

/// What the core states of the hardware the engine model otherwise takes from the car's group and year.
fn stated_hardware(engine: &Engine) -> Result<rbr_engine::Car, String> {
    use rbr_engine::{class, gas::P_REF};
    if engine.cylinders == Some(0) {
        return Err("engine.cylinders: expected at least one".into());
    }
    let turbocharger = match &engine.turbocharger {
        Some(_) if engine.turbo != Some(true) => return Err("engine.turbocharger: engine.turbo is not true".into()),
        Some(t) => Some(class::Turbocharger {
            restrictor: over(0.0, "turbocharger.restrictor_bore", t.restrictor_bore)?,
            boost_cap: over(P_REF, "turbocharger.boost_limit", t.boost_limit)?.map(|limit| limit / P_REF),
            anti_lag: t.anti_lag,
        }),
        None => None,
    };
    Ok(rbr_engine::Car {
        idle: engine.idle_control.map(|by| match by {
            IdleControl::Ecu => class::Idle::Ecu,
            IdleControl::Stop => class::Idle::Stop,
        }),
        cylinders: engine.cylinders,
        compression: over(1.0, "compression_ratio", engine.compression_ratio)?,
        turbocharger,
        ..Default::default()
    })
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
        let (runner_throttle_bore, electronic_throttle_bore) = throttle_bores(engine)?;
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
            cable_throttle: if engine.cable_throttle.is_empty() {
                None
            } else {
                let plates = engine.cable_throttle.iter().map(|plate| {
                    let travel = rbr_engine::curve::Curve(plate.travel.points.iter().map(|&[x, y]| (x, y)).collect());
                    (plate.bore, travel)
                });
                Some(
                    rbr_engine::gas::CableThrottle::new(plates)
                        .map_err(|why| format!("engine.cable_throttle: {why}"))?,
                )
            },
            runner_throttle_bore,
            electronic_throttle_bore,
            torque_cut: engine
                .torque_cut
                .filter(|v| v.is_finite())
                .map(|v| (v as f32).clamp(0.0, 1.0))
                .unwrap_or(defaults::FALLBACK_TORQUE_CUT),
            inertia: engine_inertia.max(0.01),
            car: rbr_engine::Car {
                folder: spec.name.clone(),
                group: spec.group.clone(),
                year: spec.year,
                ..stated_hardware(engine)?
            },
        };
        let mut d = Driveline {
            torque_curve: curve.points,
            peak_torque: peak,
            idle_rad_s: idle,
            rev_limit_rad_s: limit,
            engine_inertia: engine_inertia.max(0.01),
            crank_axis: crank_axis(engine.crank, layout),
            gearbox_out_inertia: spec.driveline.gearbox_inertia.map(|g| g[1] as f32).unwrap_or(0.0),
            gear_ratios: ratios,
            reverse_ratio: spec.driveline.reverse_ratio.map(|r| r.abs() as f32).unwrap_or(3.0),
            final_drive,
            layout,
            rear_split,
            diffs: [
                BuiltDiff::build(&spec.driveline.diffs.centre, peak, final_drive),
                BuiltDiff::build(&spec.driveline.diffs.front, peak, 1.0),
                BuiltDiff::build(&spec.driveline.diffs.rear, peak, 1.0),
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
            drag: Drag {
                gearbox: defaults::GEARBOX_DRAG,
                final_drive: defaults::FINAL_DRIVE_DRAG,
                wheel: defaults::WHEEL_DRAG,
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

    /// Whether the layout drives wheel `i`.
    fn drives(&self, i: usize) -> bool {
        match self.layout {
            Layout::Fwd => i < 2,
            Layout::Rwd => i >= 2,
            Layout::Awd => true,
        }
    }

    /// Whether the driveshaft to the driven wheel `i` is gone. Its stub then turns in the wheel's place at the
    /// differential, with next to nothing to push against: an open one spins it and leaves the axle's other wheel no
    /// drive, a lock passes that wheel what it holds against the stub (twice the preload of plates).
    fn stub(&self, i: usize) -> bool {
        self.drives(i) && self.fx.shaft_gone[i]
    }

    /// The driven wheels whose driveshafts hold.
    pub(super) fn live(&self) -> impl Iterator<Item = usize> + '_ {
        (0..4).filter(|&i| self.drives(i) && !self.fx.shaft_gone[i])
    }

    /// The gearbox output's inertia as each driven wheel has it, kg m².
    pub(super) fn output_inertia(&self) -> f32 {
        self.gearbox_out_inertia / if self.layout == Layout::Awd { 4.0 } else { 2.0 }
    }

    /// The share of the drive that goes to the rear axle.
    fn rear_share(&self) -> f64 {
        match self.layout {
            Layout::Fwd => 0.0,
            Layout::Rwd => 1.0,
            Layout::Awd => f64::from(self.rear_split),
        }
    }

    /// The gearbox output speed the clutch, shift blip and driver aids share, rad/s, at the speeds of the axle
    /// differentials' `ends` ([`DriveState::ends`]).
    pub(crate) fn shaft_speed(&self, ends: &[f32; 4]) -> f32 {
        carrier_speed(self.rear_share(), ends.map(f64::from)) as f32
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
}
