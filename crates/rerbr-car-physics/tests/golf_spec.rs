//! The VW Golf II GTI 16V Group A spec built from public sources (`data/cars/vw-golf-ii-gti-16v-gra`): it reads,
//! resolves for both variants and builds on the physical car; at rest it carries its weight near the ride the
//! spec states. No NGP data is involved.

use rbr_car_spec::car::Car as SpecCar;
use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::support::{accelerate, settle, FlatPlane};
use rerbr_car_physics::BuildOptions;

fn spec() -> SpecCar {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json");
    SpecCar::read(&path).expect("the Golf spec reads")
}

#[test]
fn both_variants_resolve_and_build() {
    let spec = spec();
    for surface in ["tarmac", "gravel"] {
        let variant = spec.variant_for(surface).expect("a variant per surface").to_owned();
        let resolved = spec.resolve(Some(&variant), Some(&format!("default-{variant}"))).expect("resolves");
        assert_eq!(resolved.driveline.layout, Some(rbr_car_spec::Layout::Fwd));
        let options = BuildOptions { variant: Some(variant), ..BuildOptions::default() };
        let mut car = rerbr_car_physics::build_with(&spec, options).unwrap_or_else(|e| panic!("{surface}: {e}"));
        let rest = settle(&mut car, &mut FlatPlane, 3.0);
        eprintln!("{surface}: cg height {:.3} m, loads {:.0} N", rest.cg_height, rest.load_sum);
        assert!(rest.finite);
        let weight = car.body().mass * 9.80665;
        assert!((rest.load_sum / weight - 1.0).abs() < 0.01);
        let stated = resolved.cg.unwrap()[2] as f32;
        assert!(
            (rest.cg_height - stated).abs() < 0.05,
            "{surface}: rests at {} m, the spec states {}",
            rest.cg_height,
            stated
        );
    }
}

#[test]
fn accelerates_on_tarmac() {
    let mut car = rerbr_car_physics::build(&spec()).expect("builds");
    let report = accelerate(&mut car, &mut FlatPlane, 25.0);
    eprintln!("Golf 0-100 {:?} s, 0-60 {:?}", report.t100, report.t60);
    assert!(report.finite && report.t100.is_some());
}

#[test]
fn the_rear_is_a_twist_beam_with_the_beam_as_its_roll_bar() {
    let car = rerbr_car_physics::build(&spec()).expect("builds");
    for w in [2, 3] {
        assert_eq!(car.kinematics(w).source, rerbr_car_physics::kinematics::Source::TwistBeam, "wheel {w}");
    }
    for w in [0, 1] {
        assert_ne!(car.kinematics(w).source, rerbr_car_physics::kinematics::Source::TwistBeam, "wheel {w}");
    }
}
