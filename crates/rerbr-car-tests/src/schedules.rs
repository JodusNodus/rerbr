//! The straight-line schedules and the pad runner (ours): drivers over `&mut dyn CarPhysics` only,
//! stepping the car at its own `dt` and recording a [`Trace`]. The pad schedules proper are
//! [`crate::manoeuvre::Pad`]'s; this module runs them and adds the standing-start, braking, coast
//! and rest schedules the closeness tests measure, in the shapes `harness/car_pace.py`,
//! `brake_test.py` and `coast_test.py` drive (full throttle and the race shift points; braked
//! declutched at the full pedal, or threshold at a slip target; coasted declutched).
//!
//! Pedals are quantized to the payload's 1/255 steps (`(x·255).round()/255`), as the autopilot's
//! quantized payloads carry them; the pad's steering stays the exact float. The noise floor's
//! steering perturbation is one payload step (2/255) applied as documented at each schedule.

pub mod trail;

use rerbr_car_contract::{CarControl, CarPhysics, WorldQuery};

use crate::manoeuvre::{Kind, Manoeuvre, Pad, PadControl, PadSense};
use crate::trace::{RawSample, Trace};

/// One payload step of steering (2/255), the noise floor's perturbation.
pub const STEER_STEP: f32 = 2.0 / 255.0;
/// A pedal as the payload carries it: rounded to 1/255.
pub fn pedal(x: f32) -> f32 {
    (x.clamp(0.0, 1.0) * 255.0).round() / 255.0
}

// NGP already reports the CG. A spec car may put its origin at the rear axle, where yaw
// alone produces lateral velocity. Use the same point for the driver, trace and distance.
fn cg_pose(car: &dyn CarPhysics) -> rerbr_car_contract::CarPose {
    let pose = car.pose();
    let body = car.body();
    if body.cg == [0.; 3] {
        pose
    } else {
        pose.at_point(body.cg, body.angular_velocity)
    }
}

fn sample(car: &dyn CarPhysics, world_t: f64, since: Option<f64>, control: CarControl) -> RawSample {
    let pose = cg_pose(car);
    let drive = car.drive();
    let wheels = car.wheels();
    let cg = car.body().cg;
    RawSample {
        t: world_t,
        since,
        pose,
        control,
        gear: drive.gear,
        engine: drive.engine_speed,
        rim: wheels.map(|w| w.rim_speed.abs()),
        load: wheels.map(|w| w.load),
        travel: wheels.map(|w| w.pose.strut_travel),
        wheel_centre: wheels.map(|w| {
            let centre = w.pose.centre();
            std::array::from_fn(|i| centre[i] - cg[i])
        }),
        cg: [0.; 3],
    }
    // `gear`/`engine` above are read after the step; the controller read them before it.
}

fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

/// Run a pad manoeuvre over the contract to its end (or the ramp's spin/edge stops below).
///
/// `perturb` is the noise-floor steering delta, applied for the first 0.1 s of the run (`since`
/// under 0.1 s: the car is at its entry speed, so the step has an effect). The ramp ends early on
/// a sustained spin (|sideslip| over 60 deg at speed for 1 s) or past 1200 m from the start —
/// `handling.py` voids a run past 950 m from the pad start; the metrics are computed over what
/// was driven either way (the pad is 2 km square about its start).
pub fn run_pad(car: &mut dyn CarPhysics, world: &mut dyn WorldQuery, dt: f32, man: Manoeuvre, perturb: f32) -> Trace {
    let mut pad = Pad::new(man);
    let mut dump = pad_dump_file(man);
    let start_pos = cg_pose(car).position;
    let mut samples = Vec::new();
    let mut t = 0.0f64;
    let mut spun_for = 0.0f64;
    let max_steps = (600.0 / f64::from(dt)) as usize;
    for step in (100_000u32..).take(max_steps) {
        let drive = car.drive();
        let sense = PadSense { pose: cg_pose(car), gear: drive.gear, engine: drive.engine_speed };
        let limit = if drive.rev_limit > 0.0 { drive.rev_limit } else { f32::INFINITY };
        let mut c: PadControl = pad.control_dt(step, dt, limit, &sense);
        if perturb != 0.0 && pad.since().is_some_and(|s| s < 0.1) {
            c.steering = (c.steering + perturb).clamp(-1.0, 1.0);
        }
        let control = CarControl {
            throttle: pedal(c.throttle),
            brake: pedal(c.brake),
            steering: c.steering,
            flags: c.flags,
            ..Default::default()
        };
        car.step(dt, &control, world);
        t += f64::from(dt);
        let since = pad.since().map(f64::from);
        samples.push(sample(car, t, since, control));
        if let Some(dump) = dump.as_mut() {
            pad_dump_row(dump, car, t, since, &control);
        }
        if pad.done() {
            break;
        }
        // The ramp's early stops (module comment).
        if man.kind == Kind::RampSteer {
            let s = samples.last().unwrap();
            let f = s.pose.forward();
            let [vx, vy, _] = s.pose.velocity;
            let beta = if s.pose.speed() > 3.0 && (vx * vx + vy * vy).sqrt() > 0.5 {
                (f[0] * vy - f[1] * vx).atan2(f[0] * vx + f[1] * vy).abs()
            } else {
                0.0
            };
            spun_for = if beta > 60.0f32.to_radians() { spun_for + f64::from(dt) } else { 0.0 };
            let from_start =
                ((s.pose.position[0] - start_pos[0]).powi(2) + (s.pose.position[1] - start_pos[1]).powi(2)) as f64;
            if spun_for > 1.0 || from_start.sqrt() > 1200.0 {
                break;
            }
        }
    }
    Trace::new(samples)
}

/// The straight-line test driver: settle 1 s at rest, then launch flat out holding the start
/// heading, shifting up at the race points; the mode then brakes, coasts or runs to the top speed.
/// The noise perturbation applies for the first 0.1 s of motion (speed over 0.5 m/s first reached).
pub struct Straight {
    mode: StraightMode,
    /// Steering perturbation (0, or ± one payload step).
    perturb: f32,
    start_yaw: Option<f32>,
    start_pos: [f32; 3],
    first_selected: bool,
    shifted_step: u32,
    motion_at: Option<f64>,
    /// Threshold braking's integral pedal.
    held: f32,
    /// Flat-out: the best speed seen and when it last improved by over 0.05 m/s.
    top_seen: f64,
    top_at: f64,
    /// The launch driver's clutch pedal integral, whether it is done, and its elapsed time.
    launch_pedal: f32,
    launch_done: bool,
    launch_elapsed: f64,
    /// Braking/coast: latched once the target speed is reached; rest time under 0.05 m/s.
    latched: bool,
    rest_for: f64,
}

/// What a straight run does after the launch.
#[derive(Clone, Copy, Debug)]
pub enum StraightMode {
    /// Flat out to the top speed (accelerate, 400 m and top speed in one run).
    FlatOut,
    /// Brake declutched from `kmh`: full pedal (`Locked`) or threshold at slip `k`.
    Brake { kmh: f64, threshold: Option<f32> },
    /// Coast declutched from `kmh` to 10 km/h or the pad's edge.
    Coast { kmh: f64 },
}

/// The straight schedules' shift points (the autopilot's, rad/s) and the top gear in contract
/// numbers, as in `manoeuvre`.
const SHIFT_UP: f32 = 680.0;
const SHIFT_DOWN: f32 = 380.0;
const UP_LIMIT: f32 = 0.93;
const TOP_GEAR: i32 = 6;
/// Threshold braking's PI (`autopilot::Brake::Slip`: `SLIP_I` pedal per s per unit of slip error,
/// plus `SLIP_P` times the error; the u8 pedal quantizes the sum, not the integral).
const SLIP_I: f32 = 60.0;
const SLIP_P: f32 = 1.0;
/// The settle before the launch, s.
const SETTLE: f64 = 1.0;
/// The launch revs as a share of the rev limit (the test driver's knowledge of where the torque peak
/// sits, roughly 0.7-0.8 of the limit on the packs; the same figure the physical car's support driver
/// uses, duplicated here because this crate may not depend on the car).
const LAUNCH_REV_FRACTION: f32 = 0.72;

/// The launch driver's pedal law (the physical car's `support::Launch`, restated over the contract):
/// throttle full to the launch revs and a part throttle holding them, the clutch pedal releasing at a
/// base rate growing with the rev error over the target (pressing back in when the engine is dragged
/// under), so the clutch slips at the bite point holding the engine by its peak instead of bogging it.
/// Returns `(throttle, clutch)` and whether the launch is done (pedal fully out, or 4 s `elapsed` in gear: NGP takes
/// 3.5 s to engage first from neutral, and a clock from the start dumped its clutch half a second after it did).
fn launch_pedals(
    pedal: &mut f32,
    done: &mut bool,
    elapsed: f64,
    engine_speed: f32,
    rev_limit: f32,
    slip: f32,
    dt: f32,
) -> (f32, f32) {
    if *done {
        return (1.0, 0.0);
    }
    let target = LAUNCH_REV_FRACTION * rev_limit.max(1.0);
    let throttle = if engine_speed < target { 1.0 } else { (1.0 - (engine_speed - target) / 30.0).clamp(0.0, 1.0) };
    let mut rate = (0.8 + 0.02 * (engine_speed - target)).clamp(-2.0, 2.5);
    // The wheel-slip guard (the support driver's law, restated): over 20% drive slip the pedal
    // presses back in in proportion, settling the slip near the guard.
    rate -= 6.0 * (slip - 0.2).max(0.0);
    *pedal = (*pedal - rate * dt).clamp(0.0, 1.0);
    if *pedal <= 0.0 || elapsed > 4.0 {
        *done = true;
        (1.0, 0.0)
    } else {
        (throttle, *pedal)
    }
}
/// Flat-out stops when the speed has not improved for this long (s past 15 s of motion).
const TOP_PLATEAU: f64 = 5.0;
/// Straight runs stop this far from their start (m): the pad is 2 km square about its start, its
/// far edge 1500 m ahead.
const EDGE: f32 = 1400.0;

/// The driven wheels' worst drive slip for the launch guard, over the contract: the most-slipping
/// wheel's `(rim - v) / max(rim, 2 m/s)`. (All wheels: an un-driven wheel free-turns near v.)
fn drive_slip(car: &dyn CarPhysics) -> f32 {
    let v = cg_pose(car).speed();
    car.wheels().iter().map(|w| (w.rim_speed.abs() - v).max(0.0) / w.rim_speed.abs().max(2.0)).fold(0.0f32, f32::max)
}

impl Straight {
    pub fn new(mode: StraightMode, perturb: f32) -> Self {
        Straight {
            mode,
            perturb,
            start_yaw: None,
            start_pos: [0.0; 3],
            first_selected: false,
            shifted_step: 0,
            motion_at: None,
            held: 0.0,
            top_seen: 0.0,
            top_at: 0.0,
            launch_pedal: 1.0,
            launch_done: false,
            launch_elapsed: 0.0,
            latched: false,
            rest_for: 0.0,
        }
    }

    /// The heading hold's payload steering (positive right): the start heading against the nose's
    /// drift and the yaw rate, as `support::hold_straight` (slice 2) does for the physical car.
    fn hold_steer(&mut self, car: &dyn CarPhysics) -> f32 {
        let pose = cg_pose(car);
        let f = pose.forward();
        let yaw = f[1].atan2(f[0]);
        let start = *self.start_yaw.get_or_insert(yaw);
        let omega_z = car.body().angular_velocity[2];
        (-wrap(start - yaw) * 1.5 + omega_z * 0.15).clamp(-1.0, 1.0)
    }

    /// Whether the run is done (checked before the step, from the current reads).
    fn done(&mut self, car: &dyn CarPhysics, t: f64) -> bool {
        let pose = cg_pose(car);
        let speed = f64::from(pose.speed());
        if speed > 0.5 && self.motion_at.is_none() {
            self.motion_at = Some(t);
        }
        let from_start =
            ((pose.position[0] - self.start_pos[0]).powi(2) + (pose.position[1] - self.start_pos[1]).powi(2)) as f64;
        match self.mode {
            StraightMode::FlatOut => {
                if speed > self.top_seen + 0.05 {
                    self.top_seen = speed;
                    self.top_at = t;
                }
                (self.motion_at.is_some_and(|m| t - m > 15.0) && t - self.top_at > TOP_PLATEAU)
                    || from_start.sqrt() > f64::from(EDGE)
                    || t > 240.0
            }
            StraightMode::Brake { .. } => {
                if self.latched && speed < 0.05 {
                    self.rest_for += 0.0; // counted in control by dt; see below
                    true
                } else {
                    false
                }
            }
            StraightMode::Coast { .. } => {
                (self.latched && speed <= 2.78) || from_start.sqrt() > f64::from(EDGE) || t > 400.0
            }
        }
    }

    /// The launch shift pulse: up out of neutral into first once, then up at the race point
    /// (and, flat out, down under `SHIFT_DOWN`), at most one pulse per `can_shift` gap.
    fn shift_pulse(&mut self, drive: &rerbr_car_contract::DriveRead, step: u32, can_shift: bool, down: bool) -> u32 {
        if drive.gear >= 1 {
            self.first_selected = true;
        }
        if !can_shift {
            return 0;
        }
        let up = SHIFT_UP.min(UP_LIMIT * drive.rev_limit.max(1.0));
        let flags = if !self.first_selected || (drive.gear >= 1 && drive.gear < TOP_GEAR && drive.engine_speed > up) {
            0x01
        } else if down && drive.gear > 1 && drive.engine_speed < SHIFT_DOWN {
            0x02
        } else {
            0
        };
        if flags != 0 {
            self.shifted_step = step;
        }
        flags
    }

    fn control(&mut self, car: &dyn CarPhysics, dt: f32, step: u32, t: f64) -> CarControl {
        // The launch's clock runs in gear: NGP takes 3.5 s to engage first, where ours takes 0.15 s.
        if car.drive().gear >= 1 {
            self.launch_elapsed += f64::from(dt);
        }
        if self.start_yaw.is_none() {
            self.start_pos = cg_pose(car).position;
        }
        let drive = car.drive();
        let speed = cg_pose(car).speed();
        let mut steering = self.hold_steer(car);
        if self.perturb != 0.0 {
            if let Some(m) = self.motion_at {
                if t - m < 0.1 {
                    steering = (steering + self.perturb).clamp(-1.0, 1.0);
                }
            }
        }
        let gap = (0.42 / f64::from(dt)).round().max(1.0) as u32;
        let can_shift = step >= self.shifted_step + gap;
        let mut flags = 0u32;
        let mut throttle = 0.0f32;
        let mut brake = 0.0f32;
        let clutch: f32;
        if t < SETTLE {
            return CarControl { steering, ..Default::default() };
        }
        match self.mode {
            StraightMode::FlatOut => {
                let (t, c) = launch_pedals(
                    &mut self.launch_pedal,
                    &mut self.launch_done,
                    self.launch_elapsed,
                    drive.engine_speed,
                    drive.rev_limit,
                    drive_slip(car),
                    dt,
                );
                throttle = t;
                clutch = c;
                // No upshift until the launch is done: the revved engine over the shift point at a
                // standstill would otherwise climb gears before the car moves.
                flags = if self.launch_done || !self.first_selected {
                    self.shift_pulse(&drive, step, can_shift, true)
                } else {
                    0
                };
            }
            StraightMode::Brake { kmh, threshold } => {
                if !self.latched && f64::from(speed) * 3.6 >= kmh {
                    self.latched = true;
                }
                if !self.latched {
                    let (t, c) = launch_pedals(
                        &mut self.launch_pedal,
                        &mut self.launch_done,
                        self.launch_elapsed,
                        drive.engine_speed,
                        drive.rev_limit,
                        drive_slip(car),
                        dt,
                    );
                    throttle = t;
                    clutch = c;
                    flags = if self.launch_done || !self.first_selected {
                        self.shift_pulse(&drive, step, can_shift, false)
                    } else {
                        0
                    };
                } else {
                    clutch = 1.0;
                    brake = match threshold {
                        None => 1.0,
                        Some(k) => {
                            let v = speed.max(1.0);
                            let slip = car
                                .wheels()
                                .iter()
                                .map(|w| (f64::from(speed) - f64::from(w.rim_speed.abs())) / f64::from(v))
                                .fold(f64::NEG_INFINITY, f64::max) as f32;
                            let error = k - slip;
                            self.held = (self.held + SLIP_I * error * dt).clamp(0.0, 1.0);
                            (self.held + SLIP_P * error).clamp(0.0, 1.0)
                        }
                    };
                }
            }
            StraightMode::Coast { kmh } => {
                if !self.latched && f64::from(speed) * 3.6 >= kmh {
                    self.latched = true;
                }
                if !self.latched {
                    let (t, c) = launch_pedals(
                        &mut self.launch_pedal,
                        &mut self.launch_done,
                        self.launch_elapsed,
                        drive.engine_speed,
                        drive.rev_limit,
                        drive_slip(car),
                        dt,
                    );
                    throttle = t;
                    clutch = c;
                    flags = if self.launch_done || !self.first_selected {
                        self.shift_pulse(&drive, step, can_shift, false)
                    } else {
                        0
                    };
                } else {
                    clutch = 1.0;
                }
            }
        }
        let _ = self.rest_for;
        CarControl {
            throttle: pedal(throttle),
            brake: pedal(brake),
            clutch: pedal(clutch),
            steering,
            flags,
            ..Default::default()
        }
    }
}

/// Run a straight schedule to its stop.
pub fn run_straight(
    car: &mut dyn CarPhysics,
    world: &mut dyn WorldQuery,
    dt: f32,
    mode: StraightMode,
    perturb: f32,
) -> Trace {
    let mut driver = Straight::new(mode, perturb);
    let mut dump = dump_file(mode);
    let mut samples = Vec::new();
    let mut t = 0.0f64;
    let max_steps = (450.0 / f64::from(dt)) as usize;
    for step in 0..max_steps as u32 {
        if driver.done(car, t) {
            // The brake test ends once the stop has held; `done` for Brake fires at speed < 0.05,
            // and a few more samples only repeat the stop.
            if matches!(mode, StraightMode::Brake { .. }) && samples.len() > 10 {
                break;
            }
            if !matches!(mode, StraightMode::Brake { .. }) {
                break;
            }
        }
        let control = driver.control(car, dt, step, t);
        car.step(dt, &control, world);
        t += f64::from(dt);
        samples.push(sample(car, t, None, control));
        if let Some(dump) = dump.as_mut() {
            dump_row(dump, car, t, &control);
        }
    }
    Trace::new(samples)
}

// Wheel forces (N), aligning moments (N m), dissipated brake work (J/step) and forward contact
// speeds (m/s). Both cars expose forces and speeds. Only physical supplies moments and work.
const WHEEL_COLUMNS: &str = "fx0,fx1,fx2,fx3,mz0,mz1,mz2,mz3,brake_j0,brake_j1,brake_j2,brake_j3,vx0,vx1,vx2,vx3";

fn wheel_columns(
    w: &mut impl std::io::Write,
    wh: &[rerbr_car_contract::WheelRead; 4],
    work: Option<[f32; 4]>,
) -> std::io::Result<()> {
    for values in [
        Some(wh.map(|x| x.longitudinal_force)),
        work.map(|_| wh.map(|x| x.aligning_moment)),
        work,
        Some(wh.map(|x| x.contact_forward_speed)),
    ] {
        if let Some(values) = values {
            for value in values {
                write!(w, ",{value:.5}")?;
            }
        } else {
            write!(w, ",,,,")?;
        }
    }
    writeln!(w)
}

/// Diagnostics: with `RERBR_CT_TRACE_DIR` set, each straight run writes one CSV there
/// (`<n>-straight-<mode>.csv`, `n` counting runs in this process): time, speed, gear, engine speed,
/// clutch, the control's pedals and per wheel the rim speed, load and spin.
fn dump_file(mode: StraightMode) -> Option<std::io::BufWriter<std::fs::File>> {
    use std::io::Write;
    let tag = match mode {
        StraightMode::FlatOut => "flat".to_owned(),
        StraightMode::Brake { kmh, threshold } => {
            format!("brake{kmh:.0}{}", if threshold.is_some() { "t" } else { "" })
        }
        StraightMode::Coast { .. } => "coast".to_owned(),
    };
    let mut w = trace_file(&format!("straight-{tag}"))?;
    writeln!(
        w,
        "t,v,gear,engine,clutch,thr,brk,cl,rim0,rim1,rim2,rim3,load0,load1,load2,load3,spin0,spin1,spin2,spin3,pitch,roll,travel0,travel1,travel2,travel3,{WHEEL_COLUMNS}"
    )
    .ok()?;
    Some(w)
}

/// A trace file `<n>-<name>.csv` under `RERBR_CT_TRACE_DIR` (`n` counting the runs in this process), else `None`
/// (unset or empty).
fn trace_file(name: &str) -> Option<std::io::BufWriter<std::fs::File>> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static RUN: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::var_os("RERBR_CT_TRACE_DIR").filter(|d| !d.is_empty())?;
    let n = RUN.fetch_add(1, Ordering::Relaxed);
    let path = std::path::Path::new(&dir).join(format!("{n:03}-{name}.csv"));
    Some(std::io::BufWriter::new(std::fs::File::create(path).ok()?))
}

/// Diagnostics: with `RERBR_CT_TRACE_DIR` set, each pad run writes one CSV there (`<n>-pad-<kind>.csv`): time, the
/// run's seconds, position (the centre of gravity), heading (rad), speed, sideslip (deg, counter-clockwise from the nose to the velocity),
/// gear, engine speed, clutch, the control (steering positive right), the body's angular velocity (yaw, rad/s, the
/// contract body's z), roll (rad, positive with the left side up) and pitch (rad, nose up) and per wheel the load, rim
/// speed, slips, lateral force, strut travel and the wheel centre's world height.
fn pad_dump_file(man: Manoeuvre) -> Option<std::io::BufWriter<std::fs::File>> {
    use std::io::Write;
    let mut w = trace_file(&format!("pad-{:?}", man.kind).to_lowercase())?;
    let mut head = String::from("t,since,x,y,z,yaw,v,beta,gear,engine,clutch,thr,brk,steer,wz,roll,pitch");
    for col in ["load", "rim", "sx", "sy", "fy", "travel", "hz", "cx", "cz"] {
        for k in 0..4 {
            head.push_str(&format!(",{col}{k}"));
        }
    }
    writeln!(w, "{head},{WHEEL_COLUMNS}").ok()?;
    Some(w)
}

fn pad_dump_row(w: &mut impl std::io::Write, car: &dyn CarPhysics, t: f64, since: Option<f64>, c: &CarControl) {
    let (p, d, wh) = (cg_pose(car), car.drive(), car.wheels());
    let f = p.forward();
    let [vx, vy, _] = p.velocity;
    let beta = (f[0] * vy - f[1] * vx).atan2(f[0] * vx + f[1] * vy).to_degrees();
    let mut row = format!(
        "{t:.4},{:.4},{:.3},{:.3},{:.4},{:.5},{:.4},{beta:.3},{},{:.2},{:.3},{:.3},{:.3},{:.4},{:.5}",
        since.unwrap_or(-1.0),
        p.position[0],
        p.position[1],
        p.position[2],
        f[1].atan2(f[0]),
        p.speed(),
        d.gear,
        d.engine_speed,
        d.clutch,
        c.throttle,
        c.brake,
        c.steering,
        car.body().angular_velocity[2],
    );
    let (left, up) = (p.rotate([1.0, 0.0, 0.0]), p.rotate([0.0, 0.0, 1.0]));
    row.push_str(&format!(",{:.6},{:.6}", left[2].atan2(up[2]), f[2].asin()));
    let cols: [fn(&rerbr_car_contract::WheelRead) -> f32; 6] = [
        |w| w.load,
        |w| w.rim_speed,
        |w| w.longitudinal_slip,
        |w| w.lateral_slip,
        |w| w.lateral_force,
        |w| w.pose.strut_travel,
    ];
    for col in cols {
        for x in &wh {
            row.push_str(&format!(",{:.4}", col(x)));
        }
    }
    let origin = car.pose();
    // The wheel centres' heights in the world (m): over a flat pad at z 0, the loaded radius.
    for x in &wh {
        row.push_str(&format!(",{:.5}", origin.to_world(x.pose.centre())[2]));
    }
    // And their positions in the car frame (m): left and up.
    for axis in [0, 2] {
        for x in &wh {
            row.push_str(&format!(",{:.5}", x.pose.centre()[axis]));
        }
    }
    let _ = write!(w, "{row}");
    let _ = wheel_columns(w, &wh, car.brake_work());
}

fn dump_row(w: &mut impl std::io::Write, car: &dyn CarPhysics, t: f64, c: &CarControl) {
    let d = car.drive();
    let wh = car.wheels();
    let p = cg_pose(car);
    let (left, up, f) = (p.rotate([1.0, 0.0, 0.0]), p.rotate([0.0, 0.0, 1.0]), p.forward());
    let _ = write!(
        w,
        "{t:.4},{:.4},{},{:.2},{:.3},{:.3},{:.3},{:.3},{:.4},{:.4},{:.4},{:.4},{:.1},{:.1},{:.1},{:.1},{:.4},{:.4},{:.4},{:.4},{:.6},{:.6},{:.5},{:.5},{:.5},{:.5}",
        p.speed(),
        d.gear,
        d.engine_speed,
        d.clutch,
        c.throttle,
        c.brake,
        c.clutch,
        wh[0].rim_speed,
        wh[1].rim_speed,
        wh[2].rim_speed,
        wh[3].rim_speed,
        wh[0].load,
        wh[1].load,
        wh[2].load,
        wh[3].load,
        wh[0].spin,
        wh[1].spin,
        wh[2].spin,
        wh[3].spin,
        f[2].asin(),
        left[2].atan2(up[2]),
        wh[0].pose.strut_travel,
        wh[1].pose.strut_travel,
        wh[2].pose.strut_travel,
        wh[3].pose.strut_travel
    );
    let _ = wheel_columns(w, &wh, car.brake_work());
}

/// Run the rest settle: neutral, no controls, for `seconds`.
pub fn run_rest(car: &mut dyn CarPhysics, world: &mut dyn WorldQuery, dt: f32, seconds: f64) -> Trace {
    let mut samples = Vec::new();
    let mut t = 0.0f64;
    let steps = (seconds / f64::from(dt)).round() as usize;
    for _ in 0..steps {
        let control = CarControl::default();
        car.step(dt, &control, world);
        t += f64::from(dt);
        samples.push(sample(car, t, None, control));
    }
    rest_dump(car, world);
    Trace::new(samples)
}

/// Diagnostics: with `RERBR_CT_TRACE_DIR` set, the settled rest writes `<n>-rest.csv` there: the body (origin and CG
/// height over the ground, pitch and roll in rad as in the pad dump) and per wheel (index `k`; absolute world z too, as NGP's run has no ground) the centre in the car
/// frame and over the ground, the contact point (the ground under the centre, world x and y), camber (deg, top out
/// positive) and toe (deg, toe-in positive) from the axle, strut travel and load.
fn rest_dump(car: &dyn CarPhysics, world: &dyn WorldQuery) {
    use std::io::Write;
    let Some(mut w) = trace_file("rest") else { return };
    let (p, wh) = (car.pose(), car.wheels());
    let ground = |at: [f32; 3]| {
        world.ground([at[0], at[1], at[2] + 1.0], [0.0, 0.0, -1.0], 3.0).map_or(f32::NAN, |h| h.point[2])
    };
    let (f, left, up) = (p.forward(), p.rotate([1.0, 0.0, 0.0]), p.rotate([0.0, 0.0, 1.0]));
    let (body, cg) = (car.body(), p.to_world(car.body().cg));
    let _ = writeln!(w, "body,origin_z,cg_z,origin_h,cg_h,cg_x,cg_y,cg_z,roll,pitch,mass");
    let _ = writeln!(
        w,
        "body,{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.6},{:.6},{:.1}",
        p.position[2],
        cg[2],
        p.position[2] - ground(p.position),
        cg[2] - ground(cg),
        body.cg[0],
        body.cg[1],
        body.cg[2],
        left[2].atan2(up[2]),
        f[2].asin(),
        body.mass
    );
    let _ = writeln!(w, "wheel,k,cx,cy,cz,z_centre,h_centre,patch_x,patch_y,camber,toe,travel,load");
    for (k, x) in wh.iter().enumerate() {
        let c = x.pose.centre();
        let world_c = p.to_world(c);
        let a = x.pose.axle;
        let side = if c[0] >= 0.0 { 1.0 } else { -1.0 };
        let patch = world.ground(world_c, [0.0, 0.0, -1.0], 2.0).map(|h| h.point);
        let _ = writeln!(
            w,
            "wheel,{k},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.4},{:.4},{:.5},{:.1}",
            c[0],
            c[1],
            c[2],
            world_c[2],
            world_c[2] - ground(world_c),
            patch.map_or(f32::NAN, |h| h[0]),
            patch.map_or(f32::NAN, |h| h[1]),
            (-a[2]).atan2(a[0].abs().hypot(a[1])).to_degrees(),
            (-a[1] * side).atan2(a[0].abs()).to_degrees(),
            x.pose.strut_travel,
            x.load
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::{analyse_brake, analyse_pace};
    use rerbr_car_contract::{
        BodyRead, CarPhysics, CarPose, DriveRead, GroundHit, SteerRead, SurfaceRead, WheelPose, WheelRead, WorldQuery,
    };

    /// A point car: speed follows throttle with a lag, the clutch disconnects, the brake decelerates.
    struct Dummy {
        v: f32,
        x: f32,
        gear: i32,
        engine: f32,
    }

    impl Dummy {
        fn new() -> Self {
            Dummy { v: 0.0, x: 0.0, gear: 0, engine: 90.0 }
        }
    }

    impl CarPhysics for Dummy {
        fn step(&mut self, dt: f32, control: &CarControl, _w: &mut dyn WorldQuery) {
            if control.flags & 0x01 != 0 && self.gear < 6 {
                self.gear += 1;
            }
            let drive = self.gear >= 1 && control.clutch < 0.5;
            let accel = if drive && control.throttle > 0.0 { 3.0 * control.throttle } else { 0.0 };
            self.engine = if drive { 100.0 + (self.v * 15.0).min(600.0) } else { 90.0 };
            self.v = (self.v + (accel - 8.0 * control.brake - 0.05) * dt).max(0.0);
            if control.brake > 0.0 && control.clutch > 0.5 {
                self.v = (self.v - 6.0 * control.brake * dt).max(0.0);
            }
            self.x += self.v * dt;
            if self.gear >= 1 {
                self.engine = 200.0 + self.v * 12.0;
            }
        }
        fn place(&mut self, _p: CarPose) {
            *self = Dummy::new();
        }
        fn pose(&self) -> CarPose {
            CarPose { position: [0.0, self.x, 0.4], orientation: [0.0, 0.0, 1.0, 0.0], velocity: [0.0, self.v, 0.0] }
        }
        fn wheels(&self) -> [WheelRead; 4] {
            std::array::from_fn(|_| WheelRead {
                pose: WheelPose {
                    anchor: [0.0; 3],
                    orientation: [0.0; 4],
                    axle: [1.0, 0.0, 0.0],
                    hub_offset: 0.0,
                    roll: 0.0,
                    strut_travel: 0.0,
                },
                spin: 0.0,
                rim_speed: self.v,
                load: 3000.0,
                longitudinal_slip: 0.0,
                lateral_slip: 0.0,
                surface: Some(1),
                on_ground: true,
                lateral_force: 0.0,
                longitudinal_force: 0.0,
                aligning_moment: 0.0,
                contact_forward_speed: self.v,
            })
        }
        fn drive(&self) -> DriveRead {
            DriveRead {
                gear: self.gear,
                engine_speed: self.engine,
                clutch: 0.0,
                rev_limit: 750.0,
                throttle: 0.0,
                cranking: false,
            }
        }
        fn steering(&self) -> SteerRead {
            SteerRead { rack: 0.0, steering_torque: 0.0 }
        }
        fn body(&self) -> BodyRead {
            BodyRead {
                mass: 1200.0,
                inertia: [1.0; 3],
                cg: [0.0; 3],
                angular_velocity: [0.0; 3],
                shape: Default::default(),
            }
        }
        fn apply_impulse(&mut self, _at: [f32; 3], _impulse: [f32; 3]) {}
        fn displace(&mut self, _shift: [f32; 3], _turn: [f32; 3]) {}
    }

    struct Empty;
    impl WorldQuery for Empty {
        fn ground(&self, _f: [f32; 3], _d: [f32; 3], _l: f32) -> Option<GroundHit> {
            None
        }
        fn surface(&self, tag: u32) -> SurfaceRead {
            SurfaceRead {
                class: tag,
                friction_static: 1.0,
                friction_kinetic: 1.0,
                wetness: 0.0,
                soil_depth: 0.0,
                resistance: 0.0,
            }
        }
    }

    #[test]
    fn yaw_about_the_cg_does_not_add_sideslip_at_the_rear_axle_origin() {
        let origin = rerbr_car_contract::CarPose {
            position: [1., 2., 0.],
            orientation: [0., 0., 0., 1.],
            velocity: [-1., -20., 0.],
        };
        let cg = origin.at_point([0., -2., 0.5], [0., 0., 0.5]);
        assert_eq!(cg.position, [1., 0., 0.5]);
        assert_eq!(cg.velocity, [0., -20., 0.]);
        assert_eq!(cg.at_point([0., 2., -0.5], [0., 0., 0.5]), origin);
    }

    #[test]
    fn trace_wheel_columns_preserve_missing_values_and_wheel_order() {
        let mut wheels = Dummy::new().wheels();
        wheels[1].longitudinal_force = -30.;
        wheels[2].aligning_moment = 5.;
        wheels[3].contact_forward_speed = 17.;
        for work in [None, Some([1., 2., 3., 4.])] {
            let mut row = vec![];
            wheel_columns(&mut row, &wheels, work).unwrap();
            let text = String::from_utf8(row).unwrap();
            let values: Vec<_> = text.trim_end().split(',').skip(1).collect();
            assert_eq!(values.len(), WHEEL_COLUMNS.split(',').count());
            assert_eq!((values[1], values[15]), ("-30.00000", "17.00000"));
            if work.is_some() {
                assert_eq!((values[6], values[11]), ("5.00000", "4.00000"));
            } else {
                assert!(values[4..12].iter().all(|v| v.is_empty()));
            }
        }
    }

    #[test]
    fn a_straight_launch_and_brake_run_through_the_contract() {
        let mut car = Dummy::new();
        let mut world = Empty;
        let trace = run_straight(&mut car, &mut world, 0.007, StraightMode::Brake { kmh: 100.0, threshold: None }, 0.0);
        assert!(trace.all.len() > 100, "samples {}", trace.all.len());
        let brake = analyse_brake(&trace, 100.0).expect("braked from 100");
        assert!(brake.dist > 10.0 && brake.dist < 200.0, "dist {}", brake.dist);
        let mut car = Dummy::new();
        let trace = run_straight(&mut car, &mut world, 0.007, StraightMode::FlatOut, 0.0);
        let pace = analyse_pace(&trace).expect("launched");
        assert!(pace.t100.is_none() || pace.t100.unwrap() > 5.0, "the dummy accelerates at 3 m/s²: {:?}", pace.t100);
    }
}
