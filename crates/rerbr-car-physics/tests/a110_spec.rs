//! The Alpine A110 1600S Group 4 spec built from public sources (`data/cars/alpine-a110-1600s-gr4`): double wishbones in
//! front, swing axles behind and the engine over the rear axle. It resolves on every surface, stands at the stated stance,
//! and accelerates as the works cars were timed. No NGP data is involved.

use rbr_car_spec::car::Car as SpecCar;
use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::kinematics::Source;
use rerbr_car_physics::support::{settle_rolled, standing_start, FlatPlane, STEP};
use rerbr_car_physics::{BuildOptions, Car};

const SURFACES: [&str; 3] = ["tarmac", "gravel", "snow"];

fn spec() -> SpecCar {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/alpine-a110-1600s-gr4/car.json");
    SpecCar::read(&path).expect("the A110 spec reads")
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

fn camber_toe(car: &Car, w: usize) -> (f64, f64) {
    let s = car.corner_pose(w).spin_axis.as_dvec3();
    (-s.z.asin().to_degrees(), s.x.atan2(s.y.abs()).to_degrees())
}

/// An axle's roll centre at rest, m over the ground: where the line from the contact point to its instant centre crosses
/// the car's middle.
fn roll_centre(car: &Car, w: usize) -> f64 {
    let pose = car.corner_pose(w);
    let arm = glam::Vec3::new(0.0, 0.0, -pose.centre.z);
    // The body's origin stands on the ground at the tarmac ride, near enough here on the others.
    let path = pose.j + pose.spin_axis.cross(pose.spin_rate).cross(arm);
    f64::from(pose.centre.y * path.y / path.z)
}

#[test]
fn it_stands_as_stated_on_every_surface() {
    let cg = spec().cg.unwrap()[2];
    for surface in SURFACES {
        let (car, height) = at_rest(surface);
        let lift = if surface == "tarmac" { 0.0 } else { 0.040 };
        eprintln!("{surface}: cg {height:.3} m, front {:.2?}, rear {:.2?}", camber_toe(&car, 0), camber_toe(&car, 2));
        assert!((height - cg - lift).abs() < 0.005, "{surface}: the centre of gravity rests at {height} m");
        let (front, rear) = (car.wheels()[0].load, car.wheels()[2].load);
        let share = front / (front + rear);
        assert!((share - 0.42).abs() < 0.01, "{surface}: {share} on the front");
        for w in 0..4 {
            assert_eq!(car.kinematics(w).source, if w < 2 { Source::Wishbone } else { Source::SwingAxle });
            let (camber, toe) = camber_toe(&car, w);
            let want = match (w < 2, lift > 0.0) {
                (true, _) => (-1.5, -0.13),
                (false, false) => (-3.0, 0.35),
                (false, true) => (-1.5, 0.25),
            };
            assert!((camber - want.0).abs() < 0.1 && (toe - want.1).abs() < 0.02, "{surface} {w}: {camber} {toe}");
        }
    }
}

/// The front's caster and kingpin inclination are the published ones, its toe holds over the travel, and the swing axle's
/// roll centre stands far over the front's: the car the A110 is known as.
#[test]
fn the_axles_have_their_geometry() {
    let (car, _) = at_rest("tarmac");
    let axis = car.corner_pose(0).steer_axis;
    let (caster, kingpin) = ((-axis.x).atan2(axis.z).to_degrees(), (-axis.y).atan2(axis.z).to_degrees());
    assert!((caster - 8.5).abs() < 0.2 && (kingpin - 10.0).abs() < 0.2, "caster {caster}, kingpin {kingpin}");
    let (q, k) = (car.corner_travel(0), car.kinematics(0));
    let toe = |rise: f32| {
        let s = k.at(q + rise / 1.6, 0.0).spin_axis;
        s.x.atan2(s.y).to_degrees()
    };
    assert!((toe(0.02) - toe(-0.02)).abs() < 0.1, "bump steer {} {}", toe(-0.02), toe(0.02));
    let (front, rear) = (roll_centre(&car, 0), roll_centre(&car, 2));
    eprintln!("roll centres {front:.3} {rear:.3}");
    assert!(front > 0.03 && front < 0.15 && rear > 0.25 && rear < 0.40, "roll centres {front} {rear}");
}

/// A standing start against the road tests of the 1600S (400 m in 15.2 s, 1000 m in 28.5 to 29.6 s, 205 to 220 km/h): the
/// Group 4 engine gives 155 hp for the road car's 138, on a modern rally tyre and the short final drive's gears.
#[test]
fn it_accelerates_as_timed() {
    let (mut car, _) = at_rest("tarmac");
    let speeds = standing_start(&mut car, &mut FlatPlane, 60.0, 400.0);
    let time_over = |metres: f32| {
        let mut run = 0.0;
        let steps = speeds.iter().position(|v| {
            run += v * STEP;
            run >= metres
        });
        steps.expect("the distance is covered") as f32 * STEP
    };
    let (quarter, kilometre) = (time_over(400.0), time_over(1000.0));
    let top = speeds.iter().copied().fold(0.0, f32::max) * 3.6;
    eprintln!("400 m {quarter:.1} s, 1000 m {kilometre:.1} s, {top:.0} km/h");
    assert!(quarter > 13.0 && quarter < 15.2, "400 m in {quarter} s");
    assert!(kilometre > 25.0 && kilometre < 28.5, "1000 m in {kilometre} s");
    assert!(top > 185.0 && top < 215.0, "{top} km/h");
}

/// The car's Circuit setup is its tarmac default with longer gears and nothing else, so a change to the default is
/// carried over by hand; it runs out of revs well past the default's top speed.
#[test]
fn the_circuit_setup_is_the_tarmac_default_on_long_gears() {
    let spec = spec();
    let (default, circuit) = (&spec.setups["default-tarmac"], &spec.setups["Circuit"]);
    assert_eq!(circuit.variant, default.variant);
    let mut plain = circuit.patch.clone();
    plain.retain(|path, _| !["driveline.gear_set_choice", "driveline.final_drive"].contains(&path.as_str()));
    assert_eq!(plain, default.patch);
    let limit = |setup: &str| {
        let options =
            BuildOptions { variant: Some("tarmac".into()), setup: Some(setup.into()), ..BuildOptions::default() };
        let mut car = rerbr_car_physics::build_with(&spec, options).expect("builds");
        *rerbr_car_physics::figures::figures(&mut car).gear_speed_at_limit_kmh.last().unwrap()
    };
    let (short, long) = (limit("default-tarmac"), limit("Circuit"));
    eprintln!("top gear at the limiter: default {short:.0} km/h, Circuit {long:.0} km/h");
    assert!(long > 1.1 * short, "{short} {long}");
}
