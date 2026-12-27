//! Test support (ours): a flat plane `WorldQuery` and the small drivers the tests and the comparison
//! example use. Kept in the crate so the integration tests and `examples/pace` share one plane and one
//! automatic shift; the automatic shift is for tests only — driving aids belong in gameplay.

use crate::defaults;
use crate::Car;
use glam::Vec3;
use rerbr_car_contract::{CarControl, CarPhysics, CarPose, GroundHit, SurfaceRead, WorldQuery};

/// The flat plane: ground at z = 0, one dry tarmac material.
#[derive(Clone, Copy, Debug, Default)]
pub struct FlatPlane;

impl WorldQuery for FlatPlane {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        if dir[2] >= 0.0 || len < 0.0 {
            return None;
        }
        let t = -from[2] / dir[2];
        if t < 0.0 || t > len {
            return None;
        }
        Some(GroundHit {
            point: (Vec3::from_array(from) + Vec3::from_array(dir) * t).to_array(),
            normal: [0.0, 0.0, 1.0],
            surface_tags: [defaults::PLANE_TAG, defaults::PLANE_TAG],
            surface_blend: 0.0,
            wetness: 0.0,
            soil_depth: 0.0,
            water_depth: None,
        })
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        SurfaceRead {
            class: tag,
            friction_static: defaults::PLANE_FRICTION_STATIC,
            friction_kinetic: defaults::PLANE_FRICTION_KINETIC,
            wetness: 0.0,
            soil_depth: 0.0,
            resistance: 0.0,
        }
    }
}

/// The ISO-to-contract-body component map (the contract's body frame: x left, y back, z up; the spec's ISO
/// frame: x forward, y left, z up).
pub fn iso_to_body(v: Vec3) -> Vec3 {
    Vec3::new(v.y, -v.x, v.z)
}

/// The public physics step the tests run at (the game's, 0.007 s retail).
pub const STEP: f32 = 0.007;

/// A minimal automatic shift for the tests: full throttle, up at the car's race shift point for the gear
/// capped at 97% of the limit (flags bit 0), down below 45%. Like the live launch test, leave room for
/// a limiter that holds the engine below a pack's full-limit shift point. Returns the control for this step,
/// given the car's reads and its shift point out of the current gear.
#[allow(clippy::too_many_arguments)]
pub fn autoshift_control(
    throttle: f32,
    gear: i32,
    engine_speed: f32,
    rev_limit: f32,
    shift_rpm: f32,
    top_gear: i32,
    first_selected: bool,
) -> CarControl {
    let mut flags = 0u32;
    if !first_selected {
        flags |= 0x01; // gear up out of neutral into first
    } else if gear >= 1 && gear < top_gear && engine_speed > shift_rpm.min(0.97 * rev_limit) {
        flags |= 0x01;
    } else if gear > 1 && engine_speed < 0.45 * rev_limit {
        flags |= 0x02;
    }
    CarControl { throttle, flags, ..Default::default() }
}

/// The launch revs as a share of the rev limit: where a driver holds the engine on the line (near the
/// torque peak on the packs, whose peaks sit roughly 0.7-0.8 of the limit). The test driver reads no
/// curve, so this fraction is its whole knowledge, kept in the driver, not the car.
const LAUNCH_REV_FRACTION: f32 = 0.72;

/// The test driver's standing-start launch (ours): full throttle up to [`LAUNCH_REV_FRACTION`] of the
/// limit and a part throttle holding it there (the band a `start::Launch` driver uses), while the clutch
/// pedal is worked to hold the engine there under load: the pedal releases at a base rate that grows
/// with the rev error over the target (and presses back toward fully in when the engine is dragged
/// under it), so the clutch slips at the bite point instead of dumping the engine to a bog, and settles
/// where the transmitted torque matches what the tyres take. Done when the pedal is fully out (or after
/// 4 s, so a car that cannot settle still launches): throttle full, clutch out. The same law drives the
/// closeness tests' launch in `rerbr-car-tests` (which cannot depend on this crate): there it is the
/// driver's pedal work against either car, never a car aid.
#[derive(Clone, Copy, Debug)]
pub struct Launch {
    pedal: f32,
    done: bool,
    elapsed: f32,
}

impl Default for Launch {
    fn default() -> Launch {
        Launch::new()
    }
}

impl Launch {
    pub fn new() -> Launch {
        Launch { pedal: 1.0, done: false, elapsed: 0.0 }
    }

    /// The launch is over: the pedal is fully out (or the 4 s ran out).
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// This step's `(throttle, clutch pedal)` for the launch, from the engine speed, the limit and the
    /// driven wheels' slip ratio (0..1, the most-slipping driven wheel's
    /// `(rim - v) / max(rim, 2 m/s)` as `start::Launch` measures a start's).
    pub fn control(&mut self, engine_speed: f32, rev_limit: f32, slip: f32, dt: f32) -> (f32, f32) {
        if self.done {
            return (1.0, 0.0);
        }
        self.elapsed += dt;
        let target = LAUNCH_REV_FRACTION * rev_limit.max(1.0);
        let throttle = if engine_speed < target { 1.0 } else { (1.0 - (engine_speed - target) / 30.0).clamp(0.0, 1.0) };
        // Pedal release rate (pedal/s, positive releasing): a base rate at the target revs, growing
        // 0.02 per rad/s over it so a revving engine loads the clutch fast, reversing when the engine
        // is dragged under (equilibrium about 40 rad/s under the target, still beside the peak).
        let mut rate = (0.8 + 0.02 * (engine_speed - target)).clamp(-2.0, 2.5);
        // The wheel-slip guard: a launch that spins the wheels grossly buys nothing (the revs are
        // spent spinning, and the shift out of it bogs), so over 20% slip the pedal presses back in
        // in proportion, settling the slip near the guard - a driver feeling the tyres.
        rate -= 6.0 * (slip - 0.2).max(0.0);
        self.pedal = (self.pedal - rate * dt).clamp(0.0, 1.0);
        if self.pedal <= 0.0 || self.elapsed > 4.0 {
            self.done = true;
            return (1.0, 0.0);
        }
        (throttle, self.pedal)
    }
}

/// Keep first through the launch. The revved engine would otherwise climb gears before moving.
fn launch_shift_flags(
    car: &Car,
    drive: &rerbr_car_contract::DriveRead,
    first: bool,
    launch_done: bool,
    top_gear: i32,
) -> u32 {
    if first && !launch_done {
        return 0;
    }
    autoshift_control(1.0, drive.gear, drive.engine_speed, drive.rev_limit, car.shift_rpm(drive.gear), top_gear, first)
        .flags
}

/// The driven wheels' worst drive slip for the launch guard, from the car's reads: the most-slipping
/// driven wheel's `(rim - v) / max(rim, 2 m/s)`, 0 at rest.
fn launch_slip(car: &Car) -> f32 {
    let v = car.pose().speed();
    car.wheels().iter().map(|w| (w.rim_speed.abs() - v).max(0.0) / w.rim_speed.abs().max(2.0)).fold(0.0f32, f32::max)
}

/// The straight-line runs' steering: the test driver holds the start heading (-Y) as a driver would,
/// against the nose's drift (`forward().x`, positive turned left) and the yaw rate (positive left), so a
/// powerful car with a locking diff that starts to rotate in wheelspin is caught, not left to spin. A car
/// running straight reads 0 and is not steered.
pub fn hold_straight(car: &Car) -> f32 {
    (1.5 * car.pose().forward()[0] + 0.15 * car.body().angular_velocity[2]).clamp(-1.0, 1.0)
}

/// The pose a car is placed at on the plane: at its init height, facing the contract's -Y, at rest.
pub fn placed_pose(car: &Car) -> CarPose {
    CarPose { position: [0.0, 0.0, car.origin_height_at_init()], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] }
}

/// What a rest settle measured.
#[derive(Clone, Copy, Debug)]
pub struct RestReport {
    /// Body origin height above the plane, m.
    pub origin_height: f32,
    /// Centre-of-gravity height above the plane, m (what a trace's car position reads).
    pub cg_height: f32,
    /// The wheels' loads summed, N.
    pub load_sum: f32,
    pub finite: bool,
}

/// Place the car and step it at rest for `seconds`.
pub fn settle(car: &mut Car, world: &mut FlatPlane, seconds: f32) -> RestReport {
    car.place(placed_pose(car));
    let steps = (seconds / STEP).round() as usize;
    for _ in 0..steps {
        car.step(STEP, &CarControl::default(), world);
    }
    report(car)
}

/// [`settle`] in `releases` parts, the tyres let go between them ([`Car::relax_tyres`]): each lowers the car by what the
/// scrub of the last held up, so it comes to rest on its springs alone, as a car rolled to the spot does.
pub fn settle_rolled(car: &mut Car, world: &mut FlatPlane, seconds: f32, releases: usize) -> RestReport {
    let part = seconds / releases as f32;
    settle(car, world, part);
    for _ in 1..releases {
        car.relax_tyres();
        for _ in 0..(part / STEP).round() as usize {
            car.step(STEP, &CarControl::default(), world);
        }
    }
    report(car)
}

fn report(car: &Car) -> RestReport {
    let pose = car.pose();
    let wheels = car.wheels();
    let finite = pose.position.iter().chain(pose.velocity.iter()).chain(pose.orientation.iter()).all(|v| v.is_finite())
        && wheels
            .iter()
            .all(|w| w.load.is_finite() && w.spin.is_finite() && w.pose.anchor.iter().all(|v| v.is_finite()))
        && car.resets().none();
    let cg_offset = pose.rotate(car.body().cg);
    RestReport {
        origin_height: pose.position[2],
        cg_height: pose.position[2] + cg_offset[2],
        load_sum: wheels.iter().map(|w| w.load).sum(),
        finite,
    }
}

/// What a standing-start acceleration measured.
#[derive(Clone, Copy, Debug)]
pub struct AccelReport {
    pub t60: Option<f32>,
    pub t100: Option<f32>,
    pub top_speed_kmh: f32,
    pub finite: bool,
}

/// Settle 1 s, then full throttle with the test automatic shift, up to `max_seconds` or just past 100 km/h.
pub fn accelerate(car: &mut Car, world: &mut FlatPlane, max_seconds: f32) -> AccelReport {
    let speeds = standing_start(car, world, max_seconds, 105.0);
    AccelReport {
        t60: time_to(&speeds, 60.0),
        t100: time_to(&speeds, 100.0),
        top_speed_kmh: speeds.iter().copied().fold(0.0f32, f32::max) * 3.6,
        finite: speeds.iter().all(|v| v.is_finite()) && car.resets().none(),
    }
}

/// [`accelerate`]'s run up to `until_kmh`: the car's speed each [`STEP`] from the launch, m/s.
pub fn standing_start(car: &mut Car, world: &mut FlatPlane, max_seconds: f32, until_kmh: f32) -> Vec<f32> {
    settle(car, world, 1.0);
    let top_gear = car.top_gear();
    let mut speeds = Vec::new();
    let mut first = false;
    let mut launch = Launch::new();
    let steps = (max_seconds / STEP) as usize;
    for _ in 0..steps {
        let drive = car.drive();
        if drive.gear >= 1 {
            first = true;
        }
        let (throttle, clutch) = launch.control(drive.engine_speed, drive.rev_limit, launch_slip(car), STEP);
        let flags = launch_shift_flags(car, &drive, first, launch.done, top_gear);
        let control = CarControl { steering: hold_straight(car), throttle, clutch, flags, ..Default::default() };
        car.step(STEP, &control, world);
        speeds.push(car.pose().speed());
        if speeds.last().copied().unwrap_or(0.0) * 3.6 >= until_kmh {
            break;
        }
    }
    // Times run from the launch (first sustained motion), as `harness/car_pace.py` measures NGP's: a
    // standing start's rev-building bog is not part of the 0-60/0-100 being compared.
    let window = (1.0 / STEP) as usize;
    let launch = speeds
        .iter()
        .position(|v| *v > 0.5)
        .and_then(|i| (speeds.get(i..i + window).is_some_and(|w| w.iter().all(|v| *v > 0.4))).then_some(i));
    speeds.split_off(launch.unwrap_or(0))
}

/// What a 100 km/h braking measured (full pedal, declutched).
#[derive(Clone, Copy, Debug)]
pub struct BrakeReport {
    pub distance: Option<f32>,
    pub time: Option<f32>,
    pub finite: bool,
}

/// Accelerate to 100 km/h, then brake at full pedal declutched to a stop.
pub fn brake_from_100(car: &mut Car, world: &mut FlatPlane) -> BrakeReport {
    settle(car, world, 1.0);
    let top_gear = car.top_gear();
    let mut first = false;
    let mut launch = Launch::new();
    for _ in 0..(30.0 / STEP) as usize {
        let drive = car.drive();
        if drive.gear >= 1 {
            first = true;
        }
        let (throttle, clutch) = launch.control(drive.engine_speed, drive.rev_limit, launch_slip(car), STEP);
        let flags = launch_shift_flags(car, &drive, first, launch.done, top_gear);
        let control = CarControl { steering: hold_straight(car), throttle, clutch, flags, ..Default::default() };
        car.step(STEP, &control, world);
        if car.pose().speed() * 3.6 >= 100.0 {
            break;
        }
    }
    let start = car.pose().position;
    let mut speeds = Vec::new();
    for _ in 0..(25.0 / STEP) as usize {
        let control = CarControl { brake: 1.0, clutch: 1.0, ..Default::default() };
        car.step(STEP, &control, world);
        speeds.push(car.pose().speed());
        if speeds.last().copied().unwrap_or(1.0) < 0.02 {
            break;
        }
    }
    let end = car.pose().position;
    let dist = ((end[0] - start[0]).powi(2) + (end[1] - start[1]).powi(2)).sqrt();
    BrakeReport {
        distance: speeds.last().is_some_and(|v| *v < 0.05).then_some(dist),
        time: speeds.last().is_some_and(|v| *v < 0.05).then_some(speeds.len() as f32 * STEP),
        finite: speeds.iter().all(|v| v.is_finite()) && car.resets().none(),
    }
}

pub fn time_to(speeds: &[f32], kmh: f32) -> Option<f32> {
    let want = kmh / 3.6;
    speeds.iter().position(|v| *v >= want).map(|i| i as f32 * STEP)
}

/// The distance travelled while a trace falls from `from_kmh` to rest (speeds m/s at [`STEP`], the trace
/// starting at or above `from_kmh`).
pub fn braking_distance(speeds: &[f32], from_kmh: f32) -> Option<f32> {
    let want = from_kmh / 3.6;
    let start = speeds.iter().position(|v| *v <= want)?;
    let mut dist = 0.0f32;
    for pair in speeds[start..].windows(2) {
        dist += 0.5 * (pair[0] + pair[1]) * STEP;
        if pair[1] <= 0.01 {
            break;
        }
    }
    Some(dist)
}
