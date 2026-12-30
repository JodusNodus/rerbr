//! Five rods with distinct ends, and the special case where the two pairs share ball joints.

pub(crate) mod benchmarks;

use crate::common;
use crate::wishbone::wishbones;
use glam::Vec3;
use rbr_car_spec::car::Car as SpecCar;
use rbr_car_spec::parts::{AxleGeometry, SuspensionKind};
use rbr_car_spec::TrackRod;
use rerbr_car_physics::kinematics::Source;
use rerbr_car_physics::{build, Effects};

pub(crate) fn on_arms(g: &AxleGeometry) -> [TrackRod; 5] {
    let (h, upper, _) = g.wishbone().unwrap();
    let [a, b] = h.lower_pivots.map(|inner| TrackRod { inner, outer: h.lower_ball_joint });
    let [c, d] = upper.pivots.map(|inner| TrackRod { inner, outer: upper.ball_joint });
    [a, b, c, d, h.track_rod]
}

fn links(front: bool) -> AxleGeometry {
    let mut axle = wishbones(front);
    axle.wheel_links = Some(on_arms(&axle));
    axle.hardpoints = None;
    axle.kind = Some(SuspensionKind::MultiLink);
    axle
}

pub(crate) fn spec() -> SpecCar {
    let mut car = common::synthetic();
    car.axle_geometry = [links(true), links(false)];
    for g in &mut car.axle_geometry {
        let rods = g.wheel_links.as_mut().unwrap();
        rods[1].outer[0] -= 0.045;
        rods[1].outer[2] += 0.013;
        rods[3].outer[0] -= 0.033;
        rods[3].outer[1] += 0.015;
    }
    car
}

#[test]
fn multilink_with_shared_ball_joints_recovers_the_wishbone_and_its_kingpin() {
    let mut car = common::synthetic();
    car.axles[0].static_camber_deg = Some(-2.0);
    car.axles[0].static_toe_deg = Some(0.25);
    for s in &mut car.suspension {
        s.motion_ratio_at_init = Some(1.2);
    }
    car.axle_geometry = [wishbones(true), wishbones(false)];
    let arms = build(&car).unwrap();
    car.axle_geometry = [links(true), links(false)];
    let rods = build(&car).unwrap();
    for i in 0..4 {
        let k = rods.kinematics(i);
        assert_eq!(k.source, Source::MultiLink);
        for q in [0.0, 0.04, 0.09] {
            // Compare at shared rack nodes. Between them only the five-link table uses cubic interpolation.
            let lock = car.steering.rack_travel_at_full_lock().unwrap().abs() as f32;
            for rack in [-0.75, 0.0, 0.75].map(|fraction| fraction * 1.05 * lock) {
                let (p, reference) = (k.at(q, rack), arms.kinematics(i).at(q, rack));
                assert!(p.centre.abs_diff_eq(reference.centre, 2e-6));
                assert!(p.spin_axis.abs_diff_eq(reference.spin_axis, 2e-6));
                assert!(p.j.abs_diff_eq(reference.j, 2e-5));
                assert!((p.spin_turn - reference.spin_turn).abs() < 2e-5);
                if i < 2 {
                    assert!(p.steer_axis.abs_diff_eq(reference.steer_axis, 2e-6));
                    assert!((p.steer_point - reference.steer_point).cross(p.steer_axis).length() < 2e-5);
                    assert!(p.steer_pitch.abs() < 1e-6);
                }
            }
        }
    }
}

#[test]
fn multilink_from_json_mirrors_steers_and_repairs_each_wheel_independently() {
    let spec = SpecCar::from_json(&spec().to_json()).unwrap();
    let mut car = build(&spec).unwrap();
    assert!(car.unlike_stated().is_empty());
    let read = |car: &rerbr_car_physics::Car, i| car.kinematics(i).at(0.06, 0.0);
    let initial = read(&car, 0);
    let mirror = Vec3::new(1.0, -1.0, 1.0);
    for i in [0, 2] {
        let l = car.kinematics(i).at(0.06, 0.03);
        let r = car.kinematics(i + 1).at(0.06, -0.03);
        assert!(l.centre.abs_diff_eq(r.centre * mirror, 1e-6));
        assert!(l.spin_axis.abs_diff_eq(r.spin_axis * mirror, 1e-6));
        if i == 0 {
            assert!(l.spin_axis.x > initial.spin_axis.x + 0.1);
            assert!(l.steer_pitch.abs() > 1e-4);
        } else {
            assert_eq!(l, read(&car, i));
        }
    }
    let right = read(&car, 1);
    let mut hit = Effects::NONE;
    hit.steering_rod[0] = 0.5;
    hit.top_mount[0] = [0.5, 0.5];
    car.set_damage_effects(hit).unwrap();
    let bent = read(&car, 0);
    assert!(bent.centre.z > initial.centre.z + 0.01);
    assert!((bent.spin_axis.x - initial.spin_axis.x).abs() > 0.01);
    assert!(bent.spin_axis.z > initial.spin_axis.z + 0.01);
    assert_eq!(read(&car, 1), right);
    let rear = read(&car, 2);
    hit.control_arm[2] = 1.0;
    car.set_damage_effects(hit).unwrap();
    assert!(read(&car, 2).centre.x < rear.centre.x - 0.02);
    assert_eq!(read(&car, 0), bent);
    car.set_damage_effects(Effects::NONE).unwrap();
    assert_eq!(read(&car, 0), initial);
    assert_eq!(read(&car, 2), rear);
}

#[test]
fn redundant_multilink_rods_report_the_fallback() {
    let mut car = spec();
    let links = car.axle_geometry[1].wheel_links.as_mut().unwrap();
    links[1] = links[0];
    let built = build(&car).unwrap();
    assert_eq!(built.kinematics(2).source, Source::Straight);
    assert_eq!(built.unlike_stated().len(), 1);
}
