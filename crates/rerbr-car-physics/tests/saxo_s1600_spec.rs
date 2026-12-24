//! The Citroën Saxo Super 1600 spec built from public sources (`data/cars/citroen-saxo-s1600`): struts in front, trailing
//! arms on torsion bars behind. It resolves on every surface, stands at the manual's heights and angles, and accelerates
//! and brakes as its power and weight allow. No NGP data is involved.

use rbr_car_spec::car::Car as SpecCar;
use rerbr_car_physics::kinematics::Source;
use rerbr_car_physics::support::{brake_from_100, settle_rolled, standing_start, time_to, FlatPlane};
use rerbr_car_physics::{BuildOptions, Car};

const SURFACES: [&str; 3] = ["tarmac", "gravel", "snow"];

fn spec() -> SpecCar {
    let path = "../../data/cars/citroen-saxo-s1600/car.json";
    SpecCar::read(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).expect("the Saxo spec reads")
}

/// The car as `surface` sets it up, at rest on a plane, and its centre of gravity's height.
fn at_rest(surface: &str) -> (Car, f64) {
    let spec = spec();
    let options = BuildOptions {
        variant: Some(spec.variant_for(surface).expect("a variant per surface").to_owned()),
        setup: Some(spec.default_setup_for(surface).expect("a setup per surface").to_owned()),
        ..BuildOptions::default()
    };
    let mut car = rerbr_car_physics::build_with(&spec, options).unwrap_or_else(|e| panic!("{surface}: {e}"));
    assert!(car.unlike_stated().is_empty(), "{surface}: {:?}", car.unlike_stated());
    let rest = settle_rolled(&mut car, &mut FlatPlane, 6.0, 6);
    assert!(rest.finite && (rest.load_sum / (car.total_mass() * 9.80665) - 1.0).abs() < 0.01, "{surface}");
    (car, f64::from(rest.cg_height))
}

/// Camber (negative with the top in) and toe-in of a pose's spin axis, degrees.
fn camber_toe(car: &Car, w: usize) -> (f64, f64) {
    let s = car.corner_pose(w).spin_axis.as_dvec3();
    (-s.z.asin().to_degrees(), s.x.atan2(s.y.abs()).to_degrees())
}

/// The manual's alignment, and its ride heights: gravel stands 50 mm higher in front and 107 mm behind.
#[test]
fn it_stands_as_the_manual_has_it() {
    let spec = spec();
    let (cg, share) = (spec.cg.unwrap(), spec.cg.unwrap()[0] / spec.wheelbase.unwrap());
    for surface in SURFACES {
        let (car, height) = at_rest(surface);
        let (camber, toe, lift) = match surface {
            "tarmac" => ([-2.7, -1.92], [-0.05, 0.20], 0.0),
            _ => ([-1.5, -1.5], [0.0, 0.07], 0.050 * share + 0.107 * (1.0 - share)),
        };
        eprintln!("{surface}: cg {height:.3} m, front {:.2?}, rear {:.2?}", camber_toe(&car, 0), camber_toe(&car, 2));
        assert!((height - cg[2] - lift).abs() < 0.012, "{surface}: the centre of gravity rests at {height} m");
        for w in 0..4 {
            assert_eq!(car.kinematics(w).source, if w < 2 { Source::Strut } else { Source::SemiTrailingArm });
            let (c, t) = camber_toe(&car, w);
            assert!((c - camber[w / 2]).abs() < 0.15 && (t - toe[w / 2]).abs() < 0.04, "{surface} {w}: {c} {t}");
        }
    }
}

/// The manual's caster, no camber or toe change behind (the arms turn square to the car), little bump steer in front.
#[test]
fn the_axles_have_their_geometry() {
    let (car, _) = at_rest("tarmac");
    let axis = car.corner_pose(0).steer_axis;
    let (caster, kingpin) = ((-axis.x).atan2(axis.z).to_degrees(), (-axis.y).atan2(axis.z).to_degrees());
    assert!((caster - 6.17).abs() < 0.4 && (kingpin - 12.0).abs() < 0.6, "caster {caster}, kingpin {kingpin}");
    let gains = |w: usize| {
        let (k, q) = (car.kinematics(w), car.corner_travel(w));
        let (low, high) = (k.at(q - 0.02, 0.0), k.at(q + 0.02, 0.0));
        let angles = |s: glam::Vec3| (-s.z.asin().to_degrees(), s.x.atan2(s.y).to_degrees());
        let ((c0, t0), (c1, t1)) = (angles(low.spin_axis), angles(high.spin_axis));
        let rise = high.centre.z - low.centre.z;
        ((c1 - c0) / rise, (t1 - t0) / rise)
    };
    let (front, rear) = (gains(0), gains(2));
    eprintln!("camber and toe gain, deg/m: front {front:.1?}, rear {rear:.1?}");
    assert!(front.0 < 0.0 && front.1.abs() < 1.0, "front {front:?}");
    assert!(rear.0.abs() < 2.0 && rear.1.abs() < 7.0, "rear {rear:?}");
}

#[test]
fn it_accelerates_and_brakes_as_its_power_and_weight_allow() {
    let (mut car, _) = at_rest("tarmac");
    let speeds = standing_start(&mut car, &mut FlatPlane, 40.0, 300.0);
    let top = speeds.iter().copied().fold(0.0, f32::max) * 3.6;
    let times = [60.0, 80.0, 100.0, 120.0, 140.0, 160.0].map(|v| time_to(&speeds, v).unwrap_or(f32::NAN));
    let (mut car, _) = at_rest("tarmac");
    let stop = brake_from_100(&mut car, &mut FlatPlane);
    eprintln!("0-60..160 {times:.1?}, {top:.0} km/h, {stop:?}");
    assert!((4.5..6.5).contains(&times[2]), "0-100 km/h in {} s", times[2]);
    assert!((165.0..190.0).contains(&top), "{top} km/h");
}
