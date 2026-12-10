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
        })
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        SurfaceRead {
            class: tag,
            friction_static: defaults::PLANE_FRICTION_STATIC,
            friction_kinetic: defaults::PLANE_FRICTION_KINETIC,
            wetness: 0.0,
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
/// (flags bit 0), down below 45% of the rev limit with the throttle on. Returns the control for this step,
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
    } else if gear >= 1 && gear < top_gear && engine_speed > shift_rpm {
        flags |= 0x01;
    } else if gear > 1 && engine_speed < 0.45 * rev_limit {
        flags |= 0x02;
    }
    CarControl { throttle, flags, ..Default::default() }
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

fn report(car: &Car) -> RestReport {
    let pose = car.pose();
    let wheels = car.wheels();
    let finite = pose.position.iter().chain(pose.velocity.iter()).chain(pose.orientation.iter()).all(|v| v.is_finite())
        && wheels
            .iter()
            .all(|w| w.load.is_finite() && w.spin.is_finite() && w.pose.anchor.iter().all(|v| v.is_finite()));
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
    settle(car, world, 1.0);
    let top_gear = car.top_gear();
    let mut speeds = Vec::new();
    let mut first = false;
    let steps = (max_seconds / STEP) as usize;
    for _ in 0..steps {
        let drive = car.drive();
        if drive.gear >= 1 {
            first = true;
        }
        let control = CarControl {
            steering: hold_straight(car),
            ..autoshift_control(
                1.0,
                drive.gear,
                drive.engine_speed,
                drive.rev_limit,
                car.shift_rpm(drive.gear),
                top_gear,
                first,
            )
        };
        car.step(STEP, &control, world);
        speeds.push(car.pose().speed());
        if speeds.last().copied().unwrap_or(0.0) * 3.6 >= 105.0 {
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
    let from_launch = launch.map(|i| &speeds[i..]).unwrap_or(&speeds[..]);
    AccelReport {
        t60: time_to(from_launch, 60.0),
        t100: time_to(from_launch, 100.0),
        top_speed_kmh: speeds.iter().copied().fold(0.0f32, f32::max) * 3.6,
        finite: speeds.iter().all(|v| v.is_finite()),
    }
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
    for _ in 0..(30.0 / STEP) as usize {
        let drive = car.drive();
        if drive.gear >= 1 {
            first = true;
        }
        let control = CarControl {
            steering: hold_straight(car),
            ..autoshift_control(
                1.0,
                drive.gear,
                drive.engine_speed,
                drive.rev_limit,
                car.shift_rpm(drive.gear),
                top_gear,
                first,
            )
        };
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
        finite: speeds.iter().all(|v| v.is_finite()),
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
