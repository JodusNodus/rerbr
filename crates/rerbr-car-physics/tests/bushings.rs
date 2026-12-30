//! Elastic suspension on the static rig and in the car's step.
mod race;

use crate::{common, multilink};
use glam::Vec3;
use rbr_car_spec::parts::{BushMode, Bushings};
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::compliance::{Deflection, Load};
use rerbr_car_physics::support::{placed_pose, FlatPlane, STEP};
use rerbr_car_physics::{build, Car};

fn mode(translation: [f64; 3], rotation: [f64; 3]) -> BushMode {
    BushMode { translation, rotation, stiffness: 2e6 }
}

fn wheel(modes: Vec<BushMode>) -> Bushings {
    Bushings::Wheel { time_constant: 0.02, modes }
}

#[test]
fn mirrored_hubs_obey_reciprocity_and_only_the_loaded_side_moves() {
    let mut spec = common::synthetic();
    spec.axle_geometry[0].bushings = Some(wheel(vec![mode([1.0, 0.3, 0.0], [1.0, 0.2, 2.0])]));
    let car = build(&spec).unwrap();
    let applied = Load { force: -1000.0 * Vec3::X, ..Load::default() };
    let [l, r] = car.bushing_response(0, [applied; 2]);
    assert!(l.translation.x < 0.0 && l.rotation.z < 0.0);
    assert_eq!(l.translation, r.translation * Vec3::new(1.0, -1.0, 1.0));
    assert_eq!(l.rotation, r.rotation * Vec3::new(-1.0, 1.0, -1.0));
    let couple = Load { moment: 100.0 * Vec3::Z, ..Load::default() };
    let [left, right] = car.bushing_response(0, [Load::default(), couple]);
    assert_eq!(left, Deflection::default());
    assert!((right.translation.dot(applied.force) - r.rotation.dot(couple.moment)).abs() < 1e-6);
}

#[test]
fn braking_one_side_turns_both_ends_of_a_common_axle() {
    let mut spec = common::synthetic();
    spec.axle_geometry[1].track = Some(1.6);
    spec.axle_geometry[1].bushings =
        Some(Bushings::Axle { time_constant: 0.02, modes: vec![mode([0.0; 3], [0.0, 0.0, 2.0])] });
    let car = build(&spec).unwrap();
    let brake = Load { force: -1000.0 * Vec3::X, ..Load::default() };
    let [l, r] = car.bushing_response(1, [brake, Load::default()]);
    assert!(l.rotation.z > 0.0 && l.translation.x < 0.0);
    assert_eq!(l.rotation, r.rotation);
    assert_eq!(l.translation, -r.translation);
    assert_eq!(car.bushing_response(1, [brake; 2]), [Deflection::default(); 2]);
}

#[test]
fn bad_rates_and_bushes_without_their_linkage_fail_at_build() {
    let mut spec = common::synthetic();
    for b in [
        Bushings::Links { time_constant: 0.02, stiffness: [[1e6; 3]; 5] },
        Bushings::Wishbone { time_constant: 0.02, arms: [[1e6; 2]; 2], ball_stiffness: 0.0, bearing_compliance: 0.0 },
        wheel(vec![BushMode { stiffness: 1e-20, ..mode([1.0, 1.0, 0.0], [0.0; 3]) }]),
        wheel(vec![mode([0.0; 3], [0.0; 3])]),
        Bushings::Wheel { time_constant: 0.0, modes: vec![mode([1.0, 0.0, 0.0], [0.0; 3])] },
    ] {
        spec.axle_geometry[0].bushings = Some(b);
        assert!(build(&spec).is_err());
    }
}

fn roll(car: &mut Car, dt: f32, seconds: f32, control: CarControl) {
    for _ in 0..(seconds / dt) as usize {
        car.step(dt, &control, &mut FlatPlane);
    }
    assert!(car.resets().none(), "{:?}", car.resets());
}

fn rolling(car: &mut Car, dt: f32) {
    let mut pose = placed_pose(car);
    pose.velocity[1] = -22.0;
    car.place(pose);
    roll(car, dt, 1.0, CarControl::default());
}

/// The caliper reacts on the knuckle. A braking force transmitted by the wheel spindle
/// alone cannot provide this pitch moment. The wheel's free spin must not provide it either.
#[test]
fn braking_turns_the_upright_and_unloading_or_placing_clears_the_motion() {
    let mut spec = common::synthetic();
    spec.axle_geometry[0].bushings = Some(wheel(vec![mode([0.0; 3], [0.0, 3.0, 0.0])]));
    let mut car = build(&spec).unwrap();
    for dt in [STEP, 1.0 / 720.0] {
        rolling(&mut car, dt);
        let pitch = |car: &Car| car.corner(0).bushing.unwrap().displacement.rotation.y;
        assert!(pitch(&car).abs() < 1e-6);
        let brake = CarControl { brake: 0.4, ..Default::default() };
        roll(&mut car, dt, 0.2, brake);
        assert!(pitch(&car) > 0.001, "braking pitch {}", pitch(&car));
        roll(&mut car, dt, 0.4, CarControl::default());
        assert!(pitch(&car).abs() < 1e-6);
        roll(&mut car, dt, 0.2, brake);
        assert!(pitch(&car) > 0.001);
        car.place(placed_pose(&car));
        car.step(dt, &CarControl::default(), &mut FlatPlane);
        assert_eq!(pitch(&car), 0.0);
    }
}

#[test]
fn side_force_steers_the_front_wheels_and_changes_the_turn_at_the_same_rack_position() {
    let mut spec = common::synthetic();
    let mut rigid = build(&spec).unwrap();
    spec.axle_geometry[0].bushings = Some(wheel(vec![mode([0.0, 1.0, 0.0], [0.0, 0.0, -3.5])]));
    let mut car = build(&spec).unwrap();
    for c in [&mut rigid, &mut car] {
        rolling(c, STEP);
        roll(c, STEP, 0.7, CarControl { steering: 0.07, ..Default::default() });
    }
    assert_eq!(rigid.steering().rack, car.steering().rack);
    let yaw = |c: &Car| c.body().angular_velocity[2].abs();
    eprintln!("Yaw at fixed rack, rigid {:.4}, compliant {:.4} rad/s", yaw(&rigid), yaw(&car));
    assert!(yaw(&car) < 0.99 * yaw(&rigid));
    for i in [0, 1] {
        let q = car.corner_travel(i);
        let rigid = car.kinematics(i).at(q, car.steering().rack);
        let p = car.corner_pose(i);
        assert!(p.centre.y < rigid.centre.y && rigid.spin_axis.cross(p.spin_axis).z > 0.0);
        // Translation alone must not add scrub radius or trail at the steering wheel.
        let lever = |p: rerbr_car_physics::kinematics::Pose| {
            p.steer_axis.cross(p.centre - p.steer_point) + p.steer_pitch * p.steer_axis
        };
        assert!(lever(p).abs_diff_eq(lever(rigid), 1e-6));
    }
}

#[test]
fn five_link_mounts_keep_the_static_alignment_and_agree_across_step_sizes() {
    let mut spec = multilink::spec();
    for g in &mut spec.axle_geometry {
        g.bushings = Some(Bushings::Links { time_constant: 0.02, stiffness: [[12e6; 3]; 5] });
    }
    let saved = rbr_car_spec::car::Car::from_json(&spec.to_json()).unwrap();
    let mut car = build(&saved).unwrap();
    car.place(placed_pose(&car));
    // Release the tyre scrub from lowering the car before checking the static preload.
    car.settle(STEP, &mut FlatPlane, 2.0);
    let movement = |c: &Car| c.corner(0).bushing.unwrap().displacement.translation.length();
    assert!(movement(&car) < 1e-5, "movement at rest {} m", movement(&car));
    let [normal, fine] = [STEP, 1.0 / 720.0].map(|dt| {
        rolling(&mut car, dt);
        roll(&mut car, dt, 0.7, CarControl { steering: -0.07, brake: 0.15, ..Default::default() });
        eprintln!("Five-link hub motion at dt {dt}: {:.3} mm", movement(&car) * 1000.0);
        assert!(movement(&car) > 1e-5 && movement(&car) < 0.02);
        assert!(car.body().angular_velocity[2].abs() > 0.05);
        movement(&car)
    });
    assert!((normal / fine - 1.0).abs() < 0.05);
}

/// Pure vertical compliance cannot see brake torque or shear directly. It should respond
/// to the load shifted between axles, with no bias toward compression from the car's weight.
#[test]
fn braking_compresses_vertical_mounts_in_front_and_unloads_them_at_the_rear() {
    let mut spec = common::synthetic();
    for g in &mut spec.axle_geometry {
        g.bushings = Some(wheel(vec![mode([0.0, 0.0, 1.0], [0.0; 3])]));
    }
    let mut car = build(&spec).unwrap();
    rolling(&mut car, STEP);
    roll(&mut car, STEP, 0.6, CarControl { brake: 0.3, ..Default::default() });
    let heave = |i| car.corner(i).bushing.unwrap().displacement.translation.z;
    assert!(heave(0) > 0.0 && heave(1) > 0.0);
    assert!(heave(2) < 0.0 && heave(3) < 0.0);
}

#[test]
fn rigid_link_directions_leave_the_drive_and_feedback_exactly_unchanged() {
    let mut spec = multilink::spec();
    let mut rigid = build(&spec).unwrap();
    spec.axle_geometry[0].bushings = Some(Bushings::Links { time_constant: 0.02, stiffness: [[0.0; 3]; 5] });
    let mut car = build(&spec).unwrap();
    for c in [&mut rigid, &mut car] {
        rolling(c, STEP);
        roll(c, STEP, 0.5, CarControl { steering: 0.1, brake: 0.2, ..Default::default() });
    }
    assert_eq!(rigid.pose(), car.pose());
    assert_eq!(rigid.wheels(), car.wheels());
    assert_eq!(rigid.steering(), car.steering());
}

#[test]
fn the_axles_ends_follow_a_single_member_even_at_the_limit_of_the_linear_model() {
    let mut spec = common::synthetic();
    spec.axle_geometry[1].track = Some(1.6);
    // Deliberately too soft. This rear axle would move metres in a turn if extrapolated linearly.
    spec.axle_geometry[1].bushings = Some(Bushings::Axle {
        time_constant: 0.02,
        modes: vec![BushMode { stiffness: 1000.0, ..mode([0.0, 1.0, 0.0], [0.0, 0.0, 0.5]) }],
    });
    let mut car = build(&spec).unwrap();
    rolling(&mut car, STEP);
    let mut peak = 0.0_f32;
    for _ in 0..140 {
        car.step(STEP, &CarControl { steering: 0.1, ..Default::default() }, &mut FlatPlane);
        let [l, r] = [2, 3].map(|i| car.corner(i).bushing.unwrap().displacement);
        assert_eq!(l.rotation, r.rotation);
        assert_eq!(l.translation.x, -r.translation.x);
        assert_eq!(l.translation.y, r.translation.y);
        peak = peak.max(l.translation.length());
    }
    assert!(car.resets().none());
    assert!(peak > 0.001 && peak < 0.05, "peak displacement {peak} m");
}
