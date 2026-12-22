//! The figures of a car at rest (`figures.rs`): each against a hand computation from the same car's parameters, on the
//! synthetic car (every number from its spec: a plain AWD car with straight struts, `J = 1`, the library's tyre) and
//! on the Golf II GTI 16V spec's published figures.

mod common;

use rbr_car_spec::car::Car as SpecCar;
use rerbr_car_physics::figures::{figures, Figures, BRAKE_DECELERATIONS_G};

const G: f32 = 9.80665;

fn close(got: f32, want: f32, tol: f32, what: &str) {
    assert!(
        (got - want).abs() <= tol * want.abs().max(1e-6),
        "{what}: got {got}, want {want} (tolerance {tol} relative)"
    );
}

fn golf_spec() -> SpecCar {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json");
    SpecCar::read(&path).expect("the Golf spec reads")
}

fn golf(surface: &str) -> Figures {
    let spec = golf_spec();
    let variant = spec.variant_for(surface).expect("variant").to_owned();
    let options = rerbr_car_physics::BuildOptions { variant: Some(variant), ..Default::default() };
    figures(&mut rerbr_car_physics::build_with(&spec, options).expect("builds"))
}

#[test]
fn the_synthetic_cars_figures_match_the_hand_computation() {
    let spec = common::synthetic();
    let mut car = rerbr_car_physics::build(&spec).unwrap();
    let f = figures(&mut car);
    let (mass, cg_x, wheelbase) = (1200.0f32, 1.35f32, 2.6f32);

    // Statics: the front axle carries `b / L` of the weight (the CG's distance from the rear axle), a quarter of the
    // axle's share on each side; the loads sum to the weight. 0.3 %: the settle's residual and the hubs' fore-aft.
    let front = cg_x / wheelbase;
    close(f.front_weight_share, front, 0.003, "front weight share");
    close(f.static_load.iter().sum(), mass * G, 0.003, "loads sum to the weight");
    close(f.static_load[0], mass * G * front / 2.0, 0.01, "left front load");
    close(f.static_load[3], mass * G * (1.0 - front) / 2.0, 0.01, "right rear load");
    close(f.wheelbase, wheelbase, 1e-4, "wheelbase");
    close(f.axles[0].track, 1.6, 1e-4, "front track");
    close(f.axles[1].track, 1.6, 1e-4, "rear track");

    // The CG: the spec's 0.35 m above the origin and the contact 0.19 m under it (0.54 m at the init pose), lower by
    // each axle's compression, the spring's (load less the hub's weight, over 30 kN/m) and the tyre's (load over
    // 500 kN/m), the body's mean of the two axles by the weight each carries (the pitch is small). 5 mm.
    let sink = |load: f32| (load - 35.0 * G) / 30_000.0 + load / 500_000.0;
    let cg = 0.54 - front * sink(mass * G * front / 2.0) - (1.0 - front) * sink(mass * G * (1.0 - front) / 2.0);
    assert!((f.cg_height - cg).abs() < 0.005, "cg height {} against {cg}", f.cg_height);
    close(f.static_stability_factor, 1.6 / (2.0 * f.cg_height), 1e-5, "static stability factor");

    for (a, load) in [(0usize, mass * G * front / 2.0), (1, mass * G * (1.0 - front) / 2.0)] {
        let x = &f.axles[a];
        // Springs: 30 kN/m on a straight strut (J = 1), no helper and no bump rubber at rest.
        close(x.wheel_rate, 30_000.0, 0.01, "wheel rate");
        assert!(
            !x.helper_engaged && !x.bump_stop_engaged,
            "axle {a}: helper {} stop {}",
            x.helper_engaged,
            x.bump_stop_engaged
        );
        // Sprung mass: the corner's load over g less the hub's 35 kg.
        close(x.sprung_mass, load / G - 35.0, 0.01, "sprung mass");
        // The library's brush compound: a linear 500 kN/m vertical spring.
        close(x.tyre_rate, 500_000.0, 0.05, "tyre rate");
        let ride = x.wheel_rate * x.tyre_rate / (x.wheel_rate + x.tyre_rate);
        close(x.ride_rate, ride, 1e-4, "ride rate");
        close(x.ride_frequency, (ride / x.sprung_mass).sqrt() / std::f32::consts::TAU, 1e-4, "ride frequency");
        // Roll: springs `k t^2 / 2` and the default bar of the car's surface (40 kN·m/rad at the track, build.rs: no bar
        // stated), the sum, no twist beam.
        close(x.roll_stiffness_springs, 30_000.0 * 1.6 * 1.6 / 2.0, 0.01, "springs' roll stiffness");
        close(x.roll_stiffness_bar, 40_000.0, 0.01, "bar's roll stiffness");
        close(x.roll_stiffness, x.roll_stiffness_springs + x.roll_stiffness_bar, 1e-5, "axle roll stiffness");
        assert!(!x.twist_beam);
    }
    close(f.front_roll_share, 0.5, 1e-3, "front roll share (same springs and bars both ends)");

    // Brakes: pad 0.55 x pressure x piston area 0.005 x radius 0.13 per wheel, front 5 MPa, rear 2.5 MPa: a front
    // share of 2/3.
    close(f.axles[0].brake_torque, 2.0 * 0.55 * 5.0e6 * 0.005 * 0.13, 1e-4, "front brake torque");
    close(f.brake_front_share, 2.0 / 3.0, 1e-4, "set front share");
    for (g, ideal) in BRAKE_DECELERATIONS_G.iter().zip(f.ideal_brake_front_share) {
        close(ideal, f.front_weight_share + g * f.cg_height / wheelbase, 1e-5, "ideal front share");
    }
    assert!(f.ideal_brake_front_share[0] < f.ideal_brake_front_share[2]);

    // Gears: AWD on 0.31 m tyres at 7200 rpm, `n / (ratio x final) r` for each of the six forward gears.
    assert_eq!(f.gear_speed_at_limit_kmh.len(), 6);
    let omega = 7200.0 * std::f32::consts::TAU / 60.0;
    for (v, ratio) in f.gear_speed_at_limit_kmh.iter().zip([3.2f32, 2.1, 1.6, 1.3, 1.05, 0.85]) {
        close(*v, omega / (ratio * 4.0) * 0.31 * 3.6, 0.005, "road speed at the limit");
    }
}

#[test]
fn the_golf_tarmac_figures_are_the_validated_ones() {
    let f = golf("tarmac");
    eprintln!("{f:#?}");
    assert!(f.static_load.iter().all(|l| l.is_finite() && *l > 0.0));
    assert!(f.axles.iter().all(|a| [a.wheel_rate, a.sprung_mass, a.ride_frequency, a.roll_stiffness]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0)));
    close(f.front_weight_share, 0.62, 0.02, "front weight share (notes/physical-car-validation.md)");
    close(f.cg_height, 0.531, 0.02, "CG height");
    close(f.static_stability_factor, 1.36, 0.03, "static stability factor");
    close(f.brake_front_share, 0.81, 0.01, "set brake share");
    // `0.624 + 0.2145 a` (notes/physical-car-validation.md): 0.80 at 0.8 g.
    close(f.ideal_brake_front_share[1], 0.624 + 0.2145 * 0.8, 0.02, "ideal share at 0.8 g");
    // The rear is a twist beam, the front a strut.
    assert!(f.axles[1].twist_beam && !f.axles[0].twist_beam);
    // Rally and road cars ride at 1.5-3.5 Hz.
    for a in &f.axles {
        assert!(a.ride_frequency > 1.5 && a.ride_frequency < 3.5, "ride frequency {}", a.ride_frequency);
    }
    assert!(f.front_roll_share > 0.3 && f.front_roll_share < 0.9, "{}", f.front_roll_share);
    assert!(f.gear_speed_at_limit_kmh.windows(2).all(|w| w[1] > w[0]));
}

#[test]
fn the_golf_gravel_figures_are_finite() {
    let f = golf("gravel");
    eprintln!("{f:#?}");
    assert!(f.cg_height.is_finite() && f.static_stability_factor.is_finite());
    assert!(f.axles.iter().all(|a| a.ride_frequency.is_finite() && a.ride_frequency > 1.0 && a.ride_frequency < 3.5));
    close(f.front_weight_share, 0.62, 0.02, "front weight share");
}

/// The wheels' stance follows the setup: the stated camber holds at the linkage's reference pose and changes with the
/// travel the car settles to, a degree more camber leans the front wheels a degree and leaves the rear's.
#[test]
fn the_golf_s_wheels_stand_at_the_stated_camber_and_toe() {
    let build = |camber: f64, toe: f64| {
        let mut spec = golf_spec();
        spec.axles[0].static_camber_deg = Some(camber);
        spec.axles[0].static_toe_deg = Some(toe);
        let mut car = rerbr_car_physics::build(&spec).expect("builds");
        let wheels = figures(&mut car).wheels;
        for (i, wheel) in wheels.iter().enumerate().take(2) {
            let pose = car.kinematics(i).at(0.0, 0.0);
            // Within the tilt the toe's rod trim gives.
            let stated = -pose.spin_axis.z.asin().to_degrees();
            assert!((stated - camber as f32).abs() < 0.02, "{stated} stated at the pose");
            // The linkage's own camber change over the settled travel, by its mean slope.
            let slope = 0.5 * (pose.spin_rate.z + car.corner_pose(i).spin_rate.z);
            let want = stated - (slope * car.corner_travel(i)).to_degrees();
            eprintln!("camber {camber} at the pose, {want} by the linkage at {} m", car.corner_travel(i));
            assert!((wheel.camber.to_degrees() - want).abs() < 0.05, "{} against {want}", wheel.camber.to_degrees());
        }
        wheels
    };
    let (a, b) = (build(-1.0, 0.0), build(-2.0, 0.2));
    eprintln!("{a:#?}\n{b:#?}");
    let degrees = |v: f32| v.to_degrees();
    for i in 0..2 {
        assert!((degrees(b[i].camber - a[i].camber) + 1.0).abs() < 0.05, "a degree more camber");
        assert!((degrees(b[i].toe_in - a[i].toe_in) - 0.2).abs() < 0.03, "0.2 degrees more toe-in");
        assert!(degrees(a[i].caster) > 0.0 && degrees(a[i].caster) < 10.0, "caster {}", degrees(a[i].caster));
        assert!(degrees(a[i].kingpin) > 0.0 && degrees(a[i].kingpin) < 25.0, "kingpin {}", degrees(a[i].kingpin));
        assert!(a[i].trail > 0.0 && a[i].trail < 0.06, "trail {}", a[i].trail);
        assert!((degrees(b[i + 2].camber - a[i + 2].camber)).abs() < 0.02, "the rear stays");
    }
    for w in a {
        assert!(w.bump_travel > 0.0 && w.droop_travel > 0.0 && w.bump_travel + w.droop_travel < 0.4, "{w:?}");
    }
    // Left and right mirror each other.
    assert!(degrees(a[0].camber - a[1].camber).abs() < 0.02 && degrees(a[0].toe_in - a[1].toe_in).abs() < 0.02);
}
