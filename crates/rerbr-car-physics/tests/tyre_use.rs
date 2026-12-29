//! The handling probes must measure the same car and tyre as the uninstrumented drive.
#[path = "../examples/common/spy.rs"]
mod spy;

use crate::common;
use rerbr_car_contract::worlds::Flat;
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, STEP};
use rerbr_car_physics::{build_with, catalogue, BuildOptions};
use rerbr_tyre_model::{catalogue::by_name, rig::capacity, wheel::Force};
use std::{cell::RefCell, rc::Rc};

#[test]
fn observing_the_wheels_keeps_the_drive_and_the_airborne_steps_in_sync() {
    let spec = common::synthetic();
    let built = catalogue::sized(&spec, 0, "tarmac", None).unwrap();
    let build =
        |tyres| build_with(&spec, BuildOptions { tyres, engine: "curve".into(), ..Default::default() }).unwrap();
    let mut plain = build(catalogue::boxes(&built));
    let samples = Rc::new(RefCell::new(Vec::new()));
    let log = samples.clone();
    let mut observed = build(spy::observe(&built, move |i, contact| {
        log.borrow_mut().push((i, contact.map(|(_, x, f)| (x.load, f.forward, f.left))));
    }));
    let mut pose = placed_pose(&plain);
    pose.velocity = [0.0, -20.0, 0.0];
    for car in [&mut plain, &mut observed] {
        car.place(pose);
        car.puncture_tyre(0, 1.5);
    }
    let mut plane = Flat::TARMAC;
    let input = CarControl { steering: -0.12, ..Default::default() };
    let (mut flew, mut landed) = (false, false);
    for step in 0..300 {
        if step == 120 {
            plane.height = -0.5;
        }
        plain.step(STEP, &input, &mut plane);
        observed.step(STEP, &input, &mut plane);
        assert_eq!(plain.pose(), observed.pose());
        assert_eq!(plain.wheels(), observed.wheels());
        let mut samples = samples.borrow_mut();
        assert_eq!(samples.len(), 4);
        for (i, sample) in samples.drain(..) {
            let w = plain.wheels()[i];
            assert_eq!(sample, w.on_ground.then_some((w.load, w.longitudinal_force, w.lateral_force)));
        }
        flew |= plain.wheels().iter().all(|w| !w.on_ground);
        landed |= flew && plain.wheels().iter().all(|w| w.on_ground);
    }
    assert!(landed);
    assert_eq!(plain.tyre_pressures(), observed.tyre_pressures());
}

#[test]
fn directional_side_estimates_match_held_rig_peaks() {
    for (name, tag) in [
        ("rally-tarmac-dry", 37),
        ("rally-tarmac-wet", 39),
        ("rally-tarmac-dry", 49),
        ("rally-gravel-hard", 49),
        ("rally-snow", 101),
    ] {
        let rig = common::rig::rig(name, tag);
        let ty = by_name(name).unwrap();
        let tyre = catalogue::brush(&ty.build(&ty.reference_size()));
        let mut x = rig.x;
        x.v_forward = 60.0 / 3.6;
        let side = capacity(&tyre, &x, &Force { left: 1.0, ..Default::default() }).unwrap() / x.load;
        let held = rig.side();
        assert!((side / held - 1.0).abs() < 0.01, "{name} on {tag}: {side} vs {held}");
    }
}

#[test]
fn the_peak_follows_the_fitted_treads_wear_and_current_load() {
    let name = "rally-tarmac-dry";
    let ty = by_name(name).unwrap();
    let mut built = ty.build(&ty.reference_size());
    let mut x = common::rig::rig(name, 37).x;
    x.v_forward = 60.0 / 3.6;
    let side = Force { left: 1.0, ..Default::default() };
    let fresh = capacity(&catalogue::brush(&built), &x, &side).unwrap();
    built.thermal = built.thermal.map(|p| p.worn(0.9));
    let tyre = catalogue::brush(&built);
    let worn = capacity(&tyre, &x, &side).unwrap();
    assert!(worn < fresh * 0.95);
    let light = capacity(&tyre, &rerbr_tyre_model::wheel::Input { load: x.load * 0.5, ..x }, &side).unwrap();
    assert!(light < worn && 2.0 * light > worn);
}
