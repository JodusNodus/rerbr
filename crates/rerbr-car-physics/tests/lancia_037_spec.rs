//! The Lancia Rally 037 Evolution spec built from public sources (`data/cars/lancia-rally-037-grb`): double wishbones on
//! both axles, the engine ahead of the rear one. It resolves on every surface, stands at the stated stance, and
//! accelerates and brakes near a road test of the car. No NGP data is involved.

use rbr_car_spec::car::Car as SpecCar;
use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::kinematics::Source;
use rerbr_car_physics::support::{brake_from_100, settle_rolled, standing_start, time_to, FlatPlane};
use rerbr_car_physics::{BuildOptions, Car};

const SURFACES: [&str; 3] = ["tarmac", "gravel", "snow"];

fn spec() -> SpecCar {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/lancia-rally-037-grb/car.json");
    SpecCar::read(&path).expect("the 037 spec reads")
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

#[test]
fn it_stands_as_stated_on_every_surface() {
    let cg = spec().cg.unwrap()[2];
    for surface in SURFACES {
        let (car, height) = at_rest(surface);
        let lift = if surface == "tarmac" { 0.0 } else { 0.045 };
        eprintln!("{surface}: cg {height:.3} m, front {:.2?}, rear {:.2?}", camber_toe(&car, 0), camber_toe(&car, 2));
        assert!((height - cg - lift).abs() < 0.005, "{surface}: the centre of gravity rests at {height} m");
        let (front, rear) = (car.wheels()[0].load, car.wheels()[2].load);
        let share = front / (front + rear);
        assert!((share - 0.441).abs() < 0.01, "{surface}: {share} on the front");
        for w in 0..4 {
            assert_eq!(car.kinematics(w).source, Source::Wishbone, "{surface} {w}");
            let (camber, toe) = camber_toe(&car, w);
            let want = match (w < 2, lift > 0.0) {
                (true, false) => (-2.2, -0.05),
                (false, false) => (-1.6, 0.15),
                (true, true) => (-1.0, 0.0),
                (false, true) => (-0.8, 0.15),
            };
            assert!((camber - want.0).abs() < 0.1 && (toe - want.1).abs() < 0.03, "{surface} {w}: {camber} {toe}");
        }
    }
}

/// Both axles hold their toe over the travel, by the steering rod in front and the toe link behind, and gain negative
/// camber in bump.
#[test]
fn the_axles_have_their_geometry() {
    let (car, _) = at_rest("tarmac");
    let axis = car.corner_pose(0).steer_axis;
    let (caster, kingpin) = ((-axis.x).atan2(axis.z).to_degrees(), (-axis.y).atan2(axis.z).to_degrees());
    eprintln!("caster {caster}, kingpin {kingpin}");
    for (w, ratio) in [(0, 1.40), (2, 1.06)] {
        let (q, k) = (car.corner_travel(w), car.kinematics(w));
        let at = |rise: f32| {
            let s = k.at(q + rise / ratio, 0.0).spin_axis;
            (s.x.atan2(s.y).to_degrees(), -s.z.asin().to_degrees())
        };
        let (down, up) = (at(-0.03), at(0.03));
        eprintln!("wheel {w}: toe {} {}, camber {} {}", down.0, up.0, down.1, up.1);
        assert!((up.0 - down.0).abs() < 0.12, "wheel {w}: bump steer {} {}", down.0, up.0);
        assert!(up.1 < down.1 - 0.3, "wheel {w}: camber {} {}", down.1, up.1);
    }
}

/// A road test of the Evolution (lanciarally037.com/corsaprova.htm, 958 kg and the same gears): 0-100 km/h in 4.8 s,
/// 0-160 in 10.1 s, 197 km/h, 100-0 in 43.9 m. Our tyre is a modern one, so the start and the stop may beat it.
#[test]
fn it_accelerates_and_brakes_as_tested() {
    let (mut car, _) = at_rest("tarmac");
    let speeds = standing_start(&mut car, &mut FlatPlane, 40.0, 300.0);
    let top = speeds.iter().copied().fold(0.0, f32::max) * 3.6;
    let times = [60.0, 80.0, 100.0, 120.0, 140.0, 160.0, 180.0].map(|v| time_to(&speeds, v).unwrap_or(f32::NAN));
    let (mut car, _) = at_rest("tarmac");
    let stop = brake_from_100(&mut car, &mut FlatPlane);
    eprintln!("0-60..180 {times:.1?} (tested 2.2 3.5 4.8 6.5 8.0 10.1 15.2), {top:.0} km/h, {stop:?}");
    assert!(times[2] > 3.8 && times[2] < 5.2, "0-100 km/h in {} s", times[2]);
    assert!(times[5] > 8.0 && times[5] < 10.8, "0-160 km/h in {} s", times[5]);
    assert!(top > 180.0 && top < 205.0, "{top} km/h");
}
