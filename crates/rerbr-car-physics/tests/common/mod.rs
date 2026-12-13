//! The synthetic car the integration tests share: a plain AWD rally car in the core, built by hand.
#![allow(dead_code)] // each test file uses part of it

use rbr_car_spec::car::{Aero, Axis, BrakeWheel, Brakes, Car as SpecCar, Corner, Curve, Driveline, Engine, Steering};
use rbr_car_spec::parts::{Diff, DiffKind, Diffs, InitPose, Suspension};
use rbr_car_spec::{Downforce, Layout};

pub fn value(v: f64) -> Option<f64> {
    Some(v)
}

/// A plain AWD rally car in the core, built by hand.
pub fn synthetic() -> SpecCar {
    let mut car = SpecCar::new("synthetic");
    car.mass = Some(1200.0);
    car.inertia = Some([400.0, 1600.0, 1700.0]);
    car.cg = Some([1.35, 0.0, 0.35]);
    car.wheelbase = Some(2.6);
    car.tyre_radius = Some(0.31);
    car.aero = Aero {
        drag_coefficient: Some(0.35),
        frontal_area: Some(2.0),
        drag_area: None,
        downforce: Some(Downforce { reference_speed: 41.7, front: 800.0, rear: 1000.0 }),
    };
    car.engine = Engine {
        torque: Some(Curve {
            x: Axis::new("engine speed", "rpm"),
            y: Axis::new("torque", "N·m"),
            points: vec![
                [0.0, 120.0],
                [1000.0, 180.0],
                [2500.0, 300.0],
                [4000.0, 380.0],
                [5500.0, 360.0],
                [7000.0, 300.0],
            ],
        }),
        idle_rpm: Some(1000.0),
        rev_limit_rpm: Some(7200.0),
        inertia: Some(0.12),
        displacement: None,
        brake_coefficient: None,
        inlet_area: None,
        torque_cut: None,
        turbo: None,
        mass: None,
    };
    car.driveline = Driveline {
        layout: Some(Layout::Awd),
        efficiency: Some(0.9),
        gearbox_inertia: Some([0.02, 0.01]),
        gear_ratios: vec![3.2, 2.1, 1.6, 1.3, 1.05, 0.85],
        reverse_ratio: Some(3.4),
        final_drive: Some(4.0),
        rear_torque_split: Some(0.55),
        diffs: Diffs { centre: Diff::default(), front: Diff::default(), rear: Diff::default() },
        gear_engage_time: Some(0.12),
        gear_disengage_time: Some(0.08),
        shift_latency: Some(0.05),
        ..Default::default()
    };
    car.driveline.diffs.front.kind = Some(DiffKind::Open);
    let brake_wheel = || BrakeWheel { effective_radius: value(0.13), piston_area: value(0.005) };
    car.brakes = Brakes {
        pad_friction: Some(0.55),
        wheels: [brake_wheel(), brake_wheel(), brake_wheel(), brake_wheel()],
        max_pressure: [value(5.0e6), value(2.5e6)],
        total_torque: None,
        front_share: None,
        handbrake_torque: None,
        disc_radius: [None, None],
        disc_mass: [None, None],
    };
    car.steering = Steering {
        steering_wheel_lock_rad: Some(4.2),
        rack_travel_per_turn: Some(0.066),
        ratio: None,
        road_wheel_lock_rad: None,
    };
    for i in 0..4 {
        let front = i < 2;
        let x = if front { 2.6 } else { 0.0 };
        let y = if i % 2 == 0 { 0.8 } else { -0.8 };
        car.corners[i] = Corner {
            unsprung_mass: Some(35.0),
            spring_rate: value(30000.0),
            bump_damping: value(2500.0),
            rebound_damping: value(3500.0),
            fast_bump_damping: value(1800.0),
            fast_bump_threshold: value(0.3),
            bump_stop_rate: value(80000.0),
            // No other strut terms: the synthetic car takes build's documented fallbacks for them.
            ..Default::default()
        };
        car.suspension[i] = Suspension {
            at_init: Some(InitPose {
                hub: [x, y, 0.12],
                contact: [x, y, -0.19],
                spin_axis: [0.0, if y > 0.0 { 1.0 } else { -1.0 }, 0.0],
                strut_axis: [0.0, 0.0, 1.0],
                camber: 0.0,
                toe: 0.0,
                ..Default::default()
            }),
            ..Default::default()
        };
    }
    car
}

/// The synthetic car built on the engine model `engine` (`curve` or `realistic`).
pub fn build(engine: &str) -> rerbr_car_physics::Car {
    let options = rerbr_car_physics::BuildOptions { engine: engine.to_string(), ..Default::default() };
    rerbr_car_physics::build_with(&synthetic(), options).unwrap()
}
