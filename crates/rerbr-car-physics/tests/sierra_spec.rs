//! The Ford Sierra RS Cosworth 4x4 Group A spec built from public sources (`data/cars/ford-sierra-rs-cosworth-4x4-gra`):
//! struts in front, semi-trailing arms behind, a rated viscous coupling across a 34/66 centre. It resolves on every
//! surface, stands at the stated stance, and accelerates and gears as the works car was timed. No NGP data is involved.

use rbr_car_spec::car::Car as SpecCar;
use rerbr_car_physics::kinematics::{Kinematics, Source};
use rerbr_car_physics::support::{settle_rolled, standing_start, FlatPlane, STEP};
use rerbr_car_physics::{BuildOptions, Car};

const SURFACES: [&str; 3] = ["tarmac", "gravel", "snow"];
const MPH: f32 = 0.44704;

fn spec() -> SpecCar {
    let path = "../../data/cars/ford-sierra-rs-cosworth-4x4-gra/car.json";
    SpecCar::read(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).expect("the Sierra spec reads")
}

fn built(spec: &SpecCar, variant: &str, setup: &str) -> Car {
    let options = BuildOptions { variant: Some(variant.into()), setup: Some(setup.into()), ..BuildOptions::default() };
    let car = rerbr_car_physics::build_with(spec, options).unwrap_or_else(|e| panic!("{setup}: {e}"));
    assert!(car.unlike_stated().is_empty(), "{setup}: {:?}", car.unlike_stated());
    car
}

/// The car as `surface` sets it up, at rest on a plane, and its centre of gravity's height.
fn at_rest(surface: &str) -> (Car, f64) {
    let spec = spec();
    let (variant, setup) = (spec.variant_for(surface).unwrap(), spec.default_setup_for(surface).unwrap());
    let mut car = built(&spec, variant, setup);
    let rest = settle_rolled(&mut car, &mut FlatPlane, 6.0, 6);
    assert!(rest.finite && (rest.load_sum / (car.total_mass() * 9.80665) - 1.0).abs() < 0.01, "{surface}");
    (car, f64::from(rest.cg_height))
}

/// Camber (negative with the top in) and toe-in of a pose's spin axis, degrees.
fn camber_toe(spin: glam::Vec3) -> (f64, f64) {
    let s = spin.as_dvec3();
    (-s.z.asin().to_degrees(), s.x.atan2(s.y.abs()).to_degrees())
}

/// An axle's roll centre at rest, m over the ground: where the line from the contact point to its instant centre crosses
/// the car's middle.
fn roll_centre(car: &Car, w: usize) -> f64 {
    let pose = car.corner_pose(w);
    let arm = glam::Vec3::new(0.0, 0.0, -pose.centre.z);
    let path = pose.j + pose.spin_axis.cross(pose.spin_rate).cross(arm);
    f64::from(pose.centre.y * path.y / path.z)
}

/// Camber and toe-in gained per metre of wheel rise about the travel `q`, degrees.
fn gains(k: &Kinematics, q: f32) -> (f64, f64) {
    let (low, high) = (k.at(q - 0.02, 0.0), k.at(q + 0.02, 0.0));
    let rise = f64::from(high.centre.z - low.centre.z);
    let ((c0, t0), (c1, t1)) = (camber_toe(low.spin_axis), camber_toe(high.spin_axis));
    ((c1 - c0) / rise, (t1 - t0) / rise)
}

#[test]
fn it_stands_as_stated_on_every_surface() {
    let cg = spec().cg.unwrap()[2];
    for surface in SURFACES {
        let (car, height) = at_rest(surface);
        let (lift, camber) = if surface == "tarmac" { (0.0, [-2.2, -1.8]) } else { (0.055, [-1.0, -1.0]) };
        // The loose tyres sink about 4 mm more and the gravel one stands 2.5 mm taller.
        assert!((height - cg - lift).abs() < 0.006, "{surface}: the centre of gravity rests at {height} m");
        for w in 0..4 {
            let source = if w < 2 { Source::Strut } else { Source::SemiTrailingArm };
            assert_eq!(car.kinematics(w).source, source);
            let (c, t) = camber_toe(car.corner_pose(w).spin_axis);
            let toe = if w < 2 { 0.0 } else { 0.15 };
            assert!((c - camber[w / 2]).abs() < 0.1 && (t - toe).abs() < 0.03, "{surface} {w}: {c} {t}");
        }
    }
}

/// The steering axis is the stated one and bump steer is small; the rear arm's camber gain and roll centre are a Sierra's:
/// its owners' analysis gives a swing arm of about one track, 1 degree an inch.
#[test]
fn the_axles_have_their_geometry() {
    let (car, _) = at_rest("tarmac");
    let axis = car.corner_pose(0).steer_axis;
    let (caster, kingpin) = ((-axis.x).atan2(axis.z).to_degrees(), (-axis.y).atan2(axis.z).to_degrees());
    assert!((caster - 4.0).abs() < 0.4 && (kingpin - 12.0).abs() < 0.6, "caster {caster}, kingpin {kingpin}");
    let [front, rear] = [0, 2].map(|w| gains(car.kinematics(w), car.corner_travel(w)));
    let (rf, rr) = (roll_centre(&car, 0), roll_centre(&car, 2));
    eprintln!("camber and toe gain, deg/m: front {front:.1?}, rear {rear:.1?}; roll centres {rf:.3} {rr:.3}");
    assert!(front.0 < 0.0 && front.1.abs() < 1.0, "front {front:?}");
    assert!((rear.0 + 39.0).abs() < 5.0 && rear.1.abs() < 5.0, "rear {rear:?}");
    assert!((0.02..0.12).contains(&rf) && (0.08..0.16).contains(&rr), "roll centres {rf} {rr}");
}

/// Motor Sport, May 1991, on a 1991 works car: 0 to 60 mph in under 4 s and about 135 mph at 7500 rpm in seventh.
#[test]
fn it_accelerates_and_gears_as_the_works_car() {
    let (mut car, _) = at_rest("tarmac");
    let limit = *rerbr_car_physics::figures::figures(&mut car).gear_speed_at_limit_kmh.last().unwrap();
    let speeds = standing_start(&mut car, &mut FlatPlane, 40.0, 400.0);
    let sixty = speeds.iter().position(|v| *v >= 60.0 * MPH).expect("60 mph") as f32 * STEP;
    let hundred = speeds.iter().position(|v| *v >= 100.0 * MPH).expect("100 mph") as f32 * STEP;
    let top = speeds.iter().copied().fold(0.0, f32::max);
    let at_7500 = limit / 3.6 * 7500.0 / 7600.0;
    eprintln!(
        "0-60 mph {sixty:.2} s, 0-100 mph {hundred:.2} s, top {:.0} mph, seventh {:.0} mph",
        top / MPH,
        at_7500 / MPH
    );
    assert!(sixty > 3.2 && sixty < 4.2, "0-60 mph in {sixty} s");
    assert!((at_7500 / MPH - 135.0).abs() < 4.0, "{at_7500} m/s at 7500 rpm in seventh");
}

/// The Circuit setup is the tarmac default on the long gears and nothing else, so a change to the default is carried over.
#[test]
fn the_circuit_setup_is_the_tarmac_default_on_long_gears() {
    let spec = spec();
    let (default, circuit) = (&spec.setups["default-tarmac"], &spec.setups["Circuit"]);
    let mut plain = circuit.patch.clone();
    plain.remove("driveline.gear_set_choice").expect("its own gears");
    assert_eq!((&plain, &circuit.variant), (&default.patch, &default.variant));
    let limit = |setup: &str| {
        let mut car = built(&spec, "tarmac", setup);
        *rerbr_car_physics::figures::figures(&mut car).gear_speed_at_limit_kmh.last().unwrap()
    };
    assert!(limit("Circuit") > 1.1 * limit("default-tarmac"));
}
