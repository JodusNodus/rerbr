//! Engine, clutch, gearbox and wheel spins: a torque-curve engine (the core's curve, idle and rev limit,
//! inertia), a simple slipping clutch, the gear ratios and final drive, the differentials by kind (the
//! core's `DiffKind`: open locks nothing; locked is rigid; a torque-biasing diff sends more of its carrier
//! torque to the side whose tyre reacts more, up to its preload plus its power or coast share of half the
//! carrier torque beyond the even split; viscous locks in proportion to its speed difference; a mapped
//! diff locks up to its preload torque times the largest of its throttle, brake and speed map values at
//! the current pedals and speed), and brakes from the core's per-wheel maximum torque. Torque-biasing is
//! an allocation of the drive torque before integration; the other locking kinds couple their outputs:
//! after the step's drive, tyre and brake torques give each wheel a predicted spin, the coupling moves
//! torque from the faster output to the slower, limited to the impulse that would equalise the two speeds
//! that step (so a lock is rigid that step, never a stiff spring worn at 7 ms). Gear shifts are the control's flags, timed by the core's shift times
//! with the documented defaults where the core lacks them. The automatic shift that drives the tests lives
//! in [`crate::support`]: aids belong in gameplay, not in the car.

use crate::defaults;
use rbr_car_spec::car::Car as SpecCar;
use rbr_car_spec::parts::{Diff as SpecDiff, DiffKind};
use rbr_car_spec::Layout;
use rerbr_car_contract::CarControl;

/// One differential as built: its kind and lock figures, in wheel-side units (N·m at the wheels, rad/s).
#[derive(Clone, Debug)]
pub struct BuiltDiff {
    pub kind: DiffKind,
    /// Preload torque, N·m at the diff: a torque-biasing or viscous diff's locking floor; a mapped diff's
    /// lock fraction scales this torque.
    pub preload: f32,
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
        let on = |v: &rbr_car_spec::car::Layered| v.on("tarmac").map_or(0.0, |x| x as f32);
        let preload = on(&diff.preload_torque).max(0.0);
        let lock_power = on(&diff.lock_power).clamp(0.0, 1.0);
        let lock_coast = on(&diff.lock_coast).clamp(0.0, 1.0);
        // A source that states lock figures without a kind (an AC-style LSD) is torque-biasing; a diff with
        // neither kind nor figures (an undriven axle's) is open.
        let kind = diff.kind.unwrap_or(if preload > 0.0 || lock_power > 0.0 || lock_coast > 0.0 {
            DiffKind::TorqueBiasing
        } else {
            DiffKind::Open
        });
        let points = |c: &Option<rbr_car_spec::car::Curve>| {
            c.as_ref().map_or_else(Vec::new, |c| c.points.iter().map(|p| [p[0] as f32, p[1] as f32]).collect())
        };
        BuiltDiff {
            kind,
            preload,
            lock_power,
            lock_coast,
            throttle_map: points(&diff.lock_throttle),
            brake_map: points(&diff.lock_brake),
            speed_map: points(&diff.lock_speed),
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

    /// The locking torque limit, N·m, for the (signed) torque the diff carries at the wheels. Viscous is
    /// not a limit but a proportionality; its caller reads [`BuiltDiff::viscous_coeff`] instead.
    fn lock_limit(&self, input_torque: f32, throttle: f32, brake: f32, speed_ms: f32) -> f32 {
        match self.kind {
            DiffKind::Open => 0.0,
            DiffKind::Locked => f32::INFINITY,
            DiffKind::TorqueBiasing => {
                let frac = if input_torque >= 0.0 { self.lock_power } else { self.lock_coast };
                // A bias ratio (1+x)/(1-x) transfers x/2 of the carrier torque beyond the even split
                // (each side carries half), on top of the preload.
                self.preload + frac * input_torque.abs() * 0.5
            }
            DiffKind::Viscous => f32::INFINITY,
            DiffKind::Mapped => {
                let frac = self.mapped_fraction(throttle, brake, speed_ms);
                if self.preload > 0.0 {
                    self.preload * frac
                } else {
                    frac * input_torque.abs()
                }
            }
        }
    }

    /// The coupling impulse (torque x time) this diff passes from its faster output to its slower, for a
    /// speed difference `delta` (rad/s), capped by `equalise` (the impulse that would equalise the speeds
    /// this step). Never overshoots the equalisation, so every kind is stable at the step.
    #[allow(clippy::too_many_arguments)]
    fn impulse(
        &self,
        delta_now: f32,
        equalise: f32,
        input_torque: f32,
        throttle: f32,
        brake: f32,
        speed_ms: f32,
        dt: f32,
    ) -> f32 {
        if delta_now == 0.0 || equalise == 0.0 {
            return 0.0;
        }
        let delta = delta_now;
        match self.kind {
            DiffKind::Open => 0.0,
            DiffKind::Locked => equalise,
            DiffKind::Viscous => {
                let torque = self.viscous_coeff * delta + self.preload * delta.signum();
                (torque * dt).clamp(-equalise.abs(), equalise.abs())
            }
            // Torque-biasing is an allocation, applied before integration (see `tb_delta`), not a
            // speed coupling.
            DiffKind::TorqueBiasing => 0.0,
            _ => {
                let limit = self.lock_limit(input_torque, throttle, brake, speed_ms) * dt;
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
    pub efficiency: f32,
    pub clutch_capacity: f32,
    pub shift_latency: f32,
    pub gear_disengage: f32,
    pub gear_engage: f32,
    /// Race shift points by gear (rad/s, index gear-1): where the next gear's wheel torque first beats
    /// the current gear's. Computed from the curve at build; the top gear's is the rev limit.
    pub shift_rpms: Vec<f32>,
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
            efficiency: spec.driveline.efficiency.map(|e| (e as f32).clamp(0.0, 1.0)).unwrap_or(0.9),
            clutch_capacity: defaults::CLUTCH_CAPACITY_FACTOR * peak,
            shift_latency: spec.driveline.shift_latency.map(|v| v as f32).unwrap_or(defaults::SHIFT_LATENCY),
            gear_disengage: spec.driveline.gear_disengage_time.map(|v| v as f32).unwrap_or(defaults::GEAR_DISENGAGE),
            gear_engage: spec.driveline.gear_engage_time.map(|v| v as f32).unwrap_or(defaults::GEAR_ENGAGE),
            shift_rpms: Vec::new(),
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

/// The driveline's dynamic state.
#[derive(Clone, Debug)]
pub struct DriveState {
    pub gear: i32,
    pub engine_speed: f32,
    /// Engagement applied this step (pedal and shift combined), for the read.
    pub clutch_engagement: f32,
    /// Effective throttle this step, for the read.
    pub throttle: f32,
    /// A shift in progress: (target gear, seconds left in latency+disengage, in engage, engage total).
    shift: Option<(i32, f32, f32, f32)>,
}

impl Default for DriveState {
    fn default() -> DriveState {
        DriveState { gear: 0, engine_speed: 0.0, clutch_engagement: 0.0, throttle: 0.0, shift: None }
    }
}

impl DriveState {
    pub fn place(&mut self, idle_rad_s: f32) {
        *self = DriveState { gear: 0, engine_speed: idle_rad_s, clutch_engagement: 0.0, throttle: 0.0, shift: None };
    }

    /// One step: shift flags, engine, clutch, and the wheels' new spins. `spins` are the wheels' speeds
    /// (rad/s, positive rolling forward), `forward_forces` the tyres' longitudinal forces on the car (N),
    /// `radii` the effective radii, `brake_max` the per-wheel brake torques available, `handbrake_rear`
    /// the rear axle's handbrake torque. Returns the spins after this step.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        d: &Driveline,
        dt: f32,
        control: &CarControl,
        spins: &[f32; 4],
        wheel_inertias: &[f32; 4],
        forward_forces: &[f32; 4],
        radii: &[f32; 4],
        brake_max: &[f32; 4],
        handbrake_rear: f32,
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
                    self.shift = Some((target, d.shift_latency + d.gear_disengage, d.gear_engage, d.gear_engage));
                }
            }
        }
        // Shift phases: latency+disengage at no engagement and no engine torque, the gear changing as the
        // engage phase opens with the engagement ramping through it.
        let mut shift_factor = 1.0f32;
        if let Some((target, mut disengage_left, mut engage_left, engage_total)) = self.shift.take() {
            let mut done = false;
            if disengage_left > 0.0 {
                disengage_left -= dt;
                shift_factor = 0.0;
                if disengage_left <= 0.0 {
                    self.gear = target;
                }
            } else {
                engage_left -= dt;
                shift_factor =
                    if engage_total > 0.0 { 1.0 - (engage_left / engage_total).clamp(0.0, 1.0) } else { 1.0 };
                if engage_left <= 0.0 {
                    self.gear = target;
                    done = true;
                }
            }
            if !done {
                self.shift = Some((target, disengage_left, engage_left, engage_total));
            }
        }

        let pedal_throttle = control.throttle.clamp(0.0, 1.0);
        let limited = self.engine_speed > d.rev_limit_rad_s;
        // Engine torque is cut while the gear disengages and ramps back with the clutch through engage.
        self.throttle = if limited { 0.0 } else { pedal_throttle * shift_factor };
        self.clutch_engagement = ((1.0 - control.clutch.clamp(0.0, 1.0)) * shift_factor).clamp(0.0, 1.0);

        // The gearbox input speed from the driven wheels (open diffs: each axle takes its wheels' mean).
        let total_ratio = d.ratio(self.gear);
        let driven_mean = match d.layout {
            Layout::Fwd => 0.5 * (spins[0] + spins[1]),
            Layout::Rwd => 0.5 * (spins[2] + spins[3]),
            Layout::Awd => 0.25 * (spins[0] + spins[1] + spins[2] + spins[3]),
        };
        let input_speed = driven_mean * total_ratio;
        let engagement = self.clutch_engagement;
        let capacity = d.clutch_capacity * engagement;
        let clutch_torque = if self.gear == 0 || engagement <= 0.0 {
            0.0
        } else {
            ((self.engine_speed - input_speed) * capacity / defaults::CLUTCH_SLIP_RAD_S).clamp(-capacity, capacity)
        };

        // Engine: indicated torque less the clutch's reaction, with an idle governor. The curve is the
        // net full-throttle torque (what the core states), so no friction comes off under power;
        // closed-throttle braking (a documented default, the core lacks it) scales with the shut share.
        let full = d.torque_at(self.engine_speed);
        let frac = (self.engine_speed / d.rev_limit_rad_s).clamp(0.0, 1.0);
        let friction = (1.0 - pedal_throttle)
            * d.peak_torque
            * (defaults::ENGINE_BRAKING_AT_IDLE
                + (defaults::ENGINE_BRAKING_AT_LIMIT - defaults::ENGINE_BRAKING_AT_IDLE) * frac);
        let mut crank = self.throttle * full - friction - clutch_torque;
        if pedal_throttle < 0.05 {
            let idle_torque = (defaults::IDLE_GAIN * (d.idle_rad_s - self.engine_speed)).clamp(
                -d.peak_torque * defaults::IDLE_MAX_TORQUE_FRACTION,
                d.peak_torque * defaults::IDLE_MAX_TORQUE_FRACTION,
            );
            crank += idle_torque;
        }
        self.engine_speed = (self.engine_speed + crank / d.engine_inertia * dt).max(0.0);

        // The transmitted torque at the wheels, split by layout (open diffs split an axle's evenly).
        let shaft = clutch_torque * total_ratio * d.efficiency;
        let mut drive = [0.0f32; 4];
        match d.layout {
            Layout::Fwd => {
                drive[0] = shaft * 0.5;
                drive[1] = shaft * 0.5;
            }
            Layout::Rwd => {
                drive[2] = shaft * 0.5;
                drive[3] = shaft * 0.5;
            }
            Layout::Awd => {
                let rear = shaft * d.rear_split;
                let front = shaft - rear;
                drive = [front * 0.5, front * 0.5, rear * 0.5, rear * 0.5];
            }
        }

        // Torque-biasing diffs allocate before integration: a side is sent more of the axle's torque in
        // proportion to the torque its tyre is already reacting beyond the even split, capped at what its
        // bias ratio allows (x = (r-1)/(r+1) of the carrier torque beyond the even split, plus preload).
        // On a symmetric axle the reactions are equal and nothing moves, as an open diff's would not.
        if front_driven_tb(d) {
            tb_transfer(&mut drive, 0, 1, &d.diffs[1], forward_forces, radii);
        }
        if rear_driven_tb(d) {
            tb_transfer(&mut drive, 2, 3, &d.diffs[2], forward_forces, radii);
        }
        if matches!(d.layout, Layout::Awd) && d.diffs[0].kind == DiffKind::TorqueBiasing {
            let tf = tb_delta(
                drive[0] + drive[1],
                drive[2] + drive[3],
                radii[0] * forward_forces[0] + radii[1] * forward_forces[1],
                radii[2] * forward_forces[2] + radii[3] * forward_forces[3],
                &d.diffs[0],
            );
            drive[0] += tf * 0.5;
            drive[1] += tf * 0.5;
            drive[2] -= tf * 0.5;
            drive[3] -= tf * 0.5;
        }

        // Wheels: drive, the tyres' reaction, service and hand brakes. A brake that alone would reverse a
        // wheel holds it at rest instead (static friction at the disc).
        let pedal_brake = control.brake.clamp(0.0, 1.0);
        let pedal_hand = control.handbrake.clamp(0.0, 1.0);
        let mut spins_out = drive;
        for i in 0..4 {
            let brake = pedal_brake * brake_max[i] + if i >= 2 { pedal_hand * handbrake_rear * 0.5 } else { 0.0 };
            let tyre = -radii[i] * forward_forces[i];
            let other = drive[i] + tyre;
            let spin = spins[i];
            let brake_torque = if spin > 0.0 {
                -brake
            } else if spin < 0.0 {
                brake
            } else {
                0.0
            };
            let mut next = spin + (other + brake_torque) / wheel_inertias[i] * dt;
            if spin != 0.0 && next * spin < 0.0 && other.abs() <= brake {
                next = 0.0;
            }
            spins_out[i] = next;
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
        if matches!(d.layout, Layout::Awd) {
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

fn front_driven_tb(d: &Driveline) -> bool {
    matches!(d.layout, Layout::Fwd | Layout::Awd) && d.diffs[1].kind == DiffKind::TorqueBiasing
}

fn rear_driven_tb(d: &Driveline) -> bool {
    matches!(d.layout, Layout::Rwd | Layout::Awd) && d.diffs[2].kind == DiffKind::TorqueBiasing
}

/// The torque a torque-biasing diff moves from side `b` to side `a` this step (signed with the totals):
/// toward the side whose tyre reacts more beyond the even split, moving a quarter of the way to making
/// each side's allocation its tyre's reaction (the reactions lag a step through the tyre's relaxation),
/// capped at the bias-ratio transfer `x/2 x |total|` plus the preload's share, and never past reversing
/// a side.
fn tb_delta(a_alloc: f32, b_alloc: f32, react_a: f32, react_b: f32, diff: &BuiltDiff) -> f32 {
    let total = a_alloc + b_alloc;
    if total == 0.0 {
        return 0.0;
    }
    let x = if total >= 0.0 { diff.lock_power } else { diff.lock_coast }.min(0.99);
    let r = (1.0 + x) / (1.0 - x);
    let limit = x * total.abs() * 0.5 + diff.preload / (r + 1.0);
    let desired = ((react_a - react_b) - (a_alloc - b_alloc)) * 0.25;
    desired.clamp(-limit, limit).clamp(-total.abs() * 0.5, total.abs() * 0.5)
}

fn tb_transfer(drive: &mut [f32; 4], a: usize, b: usize, diff: &BuiltDiff, forces: &[f32; 4], radii: &[f32; 4]) {
    let delta = tb_delta(drive[a], drive[b], radii[a] * forces[a], radii[b] * forces[b], diff);
    drive[a] += delta;
    drive[b] -= delta;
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
