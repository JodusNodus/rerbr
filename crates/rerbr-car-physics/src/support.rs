//! Test support (ours): the small drivers the tests and the comparison example run on the flat plane. Kept in the
//! crate so the integration tests and `examples/pace` share one automatic shift; it is for tests only — driving aids
//! belong in gameplay.

use crate::defaults::GRAVITY;
use crate::Car;
use glam::Vec3;
pub use rerbr_car_contract::worlds::FlatPlane;
use rerbr_car_contract::{CarControl, CarPhysics, CarPose, WorldQuery};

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

/// The launch revs as a share of the rev limit: where a driver holds the engine on the line. The test driver reads no
/// curve, so this fraction is its whole knowledge, kept in the driver, not the car. A guess for every car, the low end of
/// where World Rally crews wait (`rbr_engine::ecu::START_RPM` has them and the manuals).
const LAUNCH_REV_FRACTION: f32 = 0.72;

/// How long the test driver stands on launch control before letting the clutch go, s (a setting): the Rally2 car's boost
/// is up after one, and a maker's 0-100 starts with it up.
const LAUNCH_WAIT: f32 = 2.0;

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
pub fn settle(car: &mut Car, world: &mut dyn WorldQuery, seconds: f32) -> RestReport {
    car.place(placed_pose(car));
    let steps = (seconds / STEP).round() as usize;
    for _ in 0..steps {
        car.step(STEP, &CarControl::default(), world);
    }
    report(car)
}

/// [`settle`] in `releases` parts, the tyres let go between them ([`Car::relax_tyres`]): each lowers the car by what the
/// scrub of the last held up, so it comes to rest on its springs alone, as a car rolled to the spot does.
pub fn settle_rolled(car: &mut Car, world: &mut dyn WorldQuery, seconds: f32, releases: usize) -> RestReport {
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
pub fn accelerate(car: &mut Car, world: &mut dyn WorldQuery, max_seconds: f32) -> AccelReport {
    let speeds = standing_start(car, world, max_seconds, 105.0);
    AccelReport {
        t60: time_to(&speeds, 60.0),
        t100: time_to(&speeds, 100.0),
        top_speed_kmh: speeds.iter().copied().fold(0.0f32, f32::max) * 3.6,
        finite: speeds.iter().all(|v| v.is_finite()) && car.resets().none(),
    }
}

/// Settle 1 s, then launch and drive flat out until `until_kmh` or for `max_seconds`: the car's speed each [`STEP`], m/s.
fn launch_to(car: &mut Car, world: &mut dyn WorldQuery, max_seconds: f32, until_kmh: f32) -> Vec<f32> {
    settle(car, world, 1.0);
    car.set_launch_armed(true);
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
        // Launch control holds the revs itself, for a pedal held down.
        let holds = car.engine_telemetry().0.launch != rbr_engine::ecu::Launch::Off;
        let (throttle, clutch) = if holds && (speeds.len() as f32) * STEP < LAUNCH_WAIT {
            (1.0, 1.0)
        } else {
            let (throttle, clutch) = launch.control(drive.engine_speed, drive.rev_limit, launch_slip(car), STEP);
            (if holds { 1.0 } else { throttle }, clutch)
        };
        let flags = launch_shift_flags(car, &drive, first, launch.done, top_gear);
        let control = CarControl { steering: hold_straight(car), throttle, clutch, flags, ..Default::default() };
        car.step(STEP, &control, world);
        let speed = car.pose().speed();
        speeds.push(speed);
        if speed * 3.6 >= until_kmh {
            break;
        }
    }
    speeds
}

/// [`accelerate`]'s run up to `until_kmh`: the car's speed each [`STEP`] from the launch, m/s.
pub fn standing_start(car: &mut Car, world: &mut dyn WorldQuery, max_seconds: f32, until_kmh: f32) -> Vec<f32> {
    let mut speeds = launch_to(car, world, max_seconds, until_kmh);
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
pub fn brake_from_100(car: &mut Car, world: &mut dyn WorldQuery) -> BrakeReport {
    launch_to(car, world, 30.0, 100.0);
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

/// What a car does at its limits on a flat road.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The most lateral g over 0.25 s, the steering wound on from straight in 12 s with the clutch down from 80 km/h.
    pub cornering: f32,
    /// The steering, a share of the lock, at which that run first held 70 % of it.
    pub steering: f32,
    /// 0-100 km/h, s, and 100-0 with the full pedal, m; not a number for a car that never gets there.
    pub t100: f32,
    pub stop: f32,
    /// The yaw rate after 1 s of handbrake in a turn from 50 km/h, rad/s.
    pub handbrake_yaw: f32,
    /// The speed after 5 s rolling with the clutch down from 100 km/h, km/h.
    pub rolling: f32,
}

/// Measures the [`Limits`] of the car `new` builds, a fresh one for each run.
pub fn limits(new: impl Fn() -> Car, world: &mut dyn WorldQuery) -> Limits {
    let drive = |car: &mut Car, world: &mut dyn WorldQuery, seconds: f32, control: CarControl| {
        for _ in 0..(seconds / STEP) as usize {
            car.step(STEP, &control, world);
        }
    };
    // At rest on the road, then moving at `speed`, m/s, and half a second for its wheels, placed still, to turn with it.
    let moving = |speed: f32, world: &mut dyn WorldQuery| {
        let mut car = new();
        car.place(placed_pose(&car));
        car.settle(STEP, world, 1.0);
        car.place(CarPose { velocity: [0.0, -speed, 0.0], ..car.pose() });
        drive(&mut car, world, 0.5, CarControl { clutch: 1.0, ..Default::default() });
        car
    };
    let mut turning = moving(80.0 / 3.6, world);
    let (mut held, mut mean) = (Vec::new(), 0.0f32);
    for i in 0..(12.0 / STEP) as usize {
        let was = turning.pose();
        let steering = i as f32 * STEP / 12.0;
        turning.step(STEP, &CarControl { steering, clutch: 1.0, ..Default::default() }, world);
        let (now, left) = (turning.pose(), was.rotate([1.0, 0.0, 0.0]));
        let push: f32 = (0..3).map(|k| (now.velocity[k] - was.velocity[k]) * left[k]).sum();
        mean += (push / STEP / GRAVITY - mean) * STEP / 0.25;
        held.push((steering, mean.abs()));
    }
    let cornering = held.iter().fold(0.0f32, |most, (_, g)| most.max(*g));
    let steering = held.iter().find(|(_, g)| *g >= 0.7 * cornering).expect("the run").0;
    let mut pulled = moving(50.0 / 3.6, world);
    drive(&mut pulled, world, 1.0, CarControl { steering: 0.3, handbrake: 1.0, clutch: 1.0, ..Default::default() });
    let mut coasting = moving(100.0 / 3.6, world);
    drive(&mut coasting, world, 5.0, CarControl { clutch: 1.0, ..Default::default() });
    Limits {
        cornering,
        steering,
        t100: accelerate(&mut new(), world, 30.0).t100.unwrap_or(f32::NAN),
        stop: brake_from_100(&mut new(), world).distance.unwrap_or(f32::NAN),
        handbrake_yaw: pulled.body().angular_velocity[2].abs(),
        rolling: 3.6 * coasting.pose().speed(),
    }
}

pub fn time_to(speeds: &[f32], kmh: f32) -> Option<f32> {
    let want = kmh / 3.6;
    speeds.iter().position(|v| *v >= want).map(|i| i as f32 * STEP)
}
