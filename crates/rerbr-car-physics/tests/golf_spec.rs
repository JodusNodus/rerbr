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
fn all_surface_defaults_resolve_and_build() {
    let spec = spec();
    for (surface, caster) in [("tarmac", 4.5), ("gravel", 4.5), ("snow", 4.0)] {
        let variant = spec.variant_for(surface).expect("a variant per surface").to_owned();
        let setup = spec.default_setup_for(surface).expect("a setup per surface");
        let resolved = spec.resolve(Some(&variant), Some(setup)).expect("resolves");
        assert_eq!(resolved.driveline.layout, Some(rbr_car_spec::Layout::Fwd));
        let options = BuildOptions { variant: Some(variant), setup: Some(setup.to_owned()), ..BuildOptions::default() };
        let mut car = rerbr_car_physics::build_with(&spec, options).unwrap_or_else(|e| panic!("{surface}: {e}"));
        for front in 0..2 {
            let axis = car.kinematics(front).at(0.0, 0.0).steer_axis;
            let angle = (-axis.x).atan2(axis.z).to_degrees();
            assert!((angle - caster).abs() < 0.1, "{surface} wheel {front}: {angle}");
        }
        let rest = settle(&mut car, &mut FlatPlane, 3.0);
        eprintln!("{surface}: cg height {:.3} m, loads {:.0} N", rest.cg_height, rest.load_sum);
        assert!(rest.finite);
        let weight = car.total_mass() * 9.80665;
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

/// The physical car sees the core only: the same Golf carrying an `ngp` namespace (its text meant for NGP's files, with
/// values nothing here reads) builds a car that rests and accelerates to the same bits.
#[test]
fn a_namespace_changes_nothing_of_the_built_car() {
    let plain = spec();
    let mut with = spec();
    with.namespaces.insert(
        "ngp".into(),
        rbr_car_spec::car::Namespace {
            files: vec![rbr_car_spec::car::NsFile {
                name: "common.lsp".into(),
                encoding: None,
                lines: vec!["MaxTorque_NGP 999".into(), "ForceFeedbackSensitivity_NGP 150.0".into()],
            }],
        },
    );
    for surface in ["tarmac", "gravel"] {
        let drive = |spec: &SpecCar| {
            let variant = spec.variant_for(surface).map(str::to_owned);
            let mut car =
                rerbr_car_physics::build_with(spec, BuildOptions { variant, ..BuildOptions::default() }).unwrap();
            let report = accelerate(&mut car, &mut FlatPlane, 12.0);
            (format!("{:?}", car.pose()), format!("{:?}", car.drive()), report.t60, report.t100, report.top_speed_kmh)
        };
        assert_eq!(drive(&plain), drive(&with), "{surface}");
    }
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

/// The wheel's toe in degrees, positive toe-in, from its spin axis at rest.
fn toe_in_deg(car: &rerbr_car_physics::car::Car, w: usize) -> f64 {
    let s = car.kinematics(w).at(0.0, 0.0).spin_axis;
    // Toe-in turns both wheels' spin axes toward +x (the front of the wheel toward the car).
    f64::from(s.x).atan2(f64::from(s.y.abs())).to_degrees()
}

#[test]
fn the_front_steering_axis_follows_the_published_figures() {
    let spec = spec();
    // The road top mount (choice 0), whose axis is the published caster; the two rally positions are choices 1 and 2.
    let mut road = spec.resolve(spec.variant_for("tarmac"), None).expect("resolves");
    road.suspension[0].top_mount_choice = Some(0.0);
    road.suspension[1].top_mount_choice = Some(0.0);
    let car = rerbr_car_physics::build_with(
        &road,
        rerbr_car_physics::BuildOptions { variant: None, setup: None, ..Default::default() },
    )
    .expect("builds");
    let g = &spec.axle_geometry[0];
    for w in [0, 1] {
        let k = car.kinematics(w);
        assert_eq!(k.source, rerbr_car_physics::kinematics::Source::Strut, "the sourced strut points");
        // The axis the points make (ball joint to top mount) is the published caster and the spec's kingpin figure.
        let d = k.at(0.0, 0.0).steer_axis;
        let side = if w == 0 { 1.0 } else { -1.0 };
        assert!((f64::from(-d.x).atan2(f64::from(d.z)) - g.caster.unwrap()).abs() < 2e-3, "wheel {w} caster");
        assert!((f64::from(-d.y * side).atan2(f64::from(d.z)) - g.kingpin_inclination.unwrap()).abs() < 2e-3);
    }
    // Rear: no axis on a beam.
    assert_eq!(car.kinematics(2).at(0.0, 0.0).steer_axis, glam::Vec3::Z);
}

#[test]
fn the_axles_static_toe_turns_the_spin_axis() {
    let mut spec = spec();
    spec.axles[0].static_toe_deg = Some(0.2);
    spec.axles[1].static_toe_deg = Some(0.1);
    let car = rerbr_car_physics::build(&spec).expect("builds");
    for w in 0..4 {
        let want = if w < 2 { 0.2 } else { 0.1 };
        let got = toe_in_deg(&car, w);
        // The rear beam's own arc adds its tiny init toe (0.08 deg at most).
        assert!((got - want).abs() < if w < 2 { 1e-4 } else { 0.1 }, "wheel {w}: toe {got}, set {want}");
    }
    // Without the field the wheels keep the pose's own toe (the front's is zero).
    spec.axles[0].static_toe_deg = None;
    let car = rerbr_car_physics::build(&spec).expect("builds");
    assert!(toe_in_deg(&car, 0).abs() < 1e-4 && toe_in_deg(&car, 1).abs() < 1e-4);
}

fn camber_deg(car: &rerbr_car_physics::Car, w: usize) -> f64 {
    -f64::from(car.kinematics(w).at(0.0, 0.0).spin_axis.z).asin().to_degrees()
}

#[test]
fn the_axles_static_camber_tilts_the_spin_axis_on_a_strut_and_a_beam_both_sides() {
    let mut spec = spec();
    // Front strut and rear beam, away from the Golf's own -2.0 and -1.5 (negative: the top leans in).
    spec.axles[0].static_camber_deg = Some(-0.5);
    spec.axles[1].static_camber_deg = Some(-3.0);
    spec.axles[0].static_toe_deg = Some(0.2);
    let car = rerbr_car_physics::build(&spec).expect("builds");
    for w in 0..4 {
        let want = if w < 2 { -0.5 } else { -3.0 };
        let got = camber_deg(&car, w);
        assert!((got - want).abs() < 0.05, "wheel {w}: camber {got}, set {want}");
    }
    // The toe still holds with the tilt under it.
    assert!((toe_in_deg(&car, 0) - 0.2).abs() < 1e-3 && (toe_in_deg(&car, 1) - 0.2).abs() < 1e-3);
}

#[test]
fn the_outside_front_wheel_gains_negative_camber_with_steer() {
    let car = rerbr_car_physics::build(&spec()).expect("builds");
    let (lf, rf) = (car.kinematics(0), car.kinematics(1));
    let rack = 0.005;
    // The rack to the right: the left wheel is the outer one, its spin axis rises (the top leans further in); the right
    // wheel, the inner one, loses its negative camber.
    assert!(lf.at(0.0, rack).spin_axis.z > lf.at(0.0, 0.0).spin_axis.z);
    assert!(rf.at(0.0, rack).spin_axis.z < rf.at(0.0, 0.0).spin_axis.z);
}

/// The hub stands the tyre's loaded radius off the ground at the load the wheel carries, anti-roll bar included: in
/// a steady sideways push (0.4 g at the centre of gravity) the outer front tyre carries the bar's share of the load
/// transfer, and its deflection must follow it (the corner's travel was solved at the spring's force alone, so the
/// hub stood too high by the bar's share over the tyre's rate and the body rolled too little).
#[test]
fn the_hub_follows_the_tyre_deflection_at_the_load_with_the_bar() {
    let spec = spec();
    let mut car = rerbr_car_physics::build(&spec).expect("builds");
    let mut world = FlatPlane;
    let dt = 0.007;
    car.place(rerbr_car_physics::support::placed_pose(&car));
    let accel = 0.4 * 9.80665;
    for _ in 0..(3.0 / dt) as usize {
        let at = car.pose().to_world(car.body().cg);
        car.apply_impulse(at, [car.body().mass * accel * dt, 0.0, 0.0]);
        car.step(dt, &rerbr_car_contract::CarControl::default(), &mut world);
    }
    let (pose, wheels) = (car.pose(), car.wheels());
    let mut tyres = rerbr_car_physics::default_tyres();
    for (i, tyre) in tyres.iter_mut().enumerate() {
        if let Some(k) = spec.tyres[i / 2].vertical_stiffness {
            tyre.set_vertical_spring(k);
        }
    }
    let radius = spec.tyres[0].radius.unwrap() as f32;
    let load_front = (wheels[0].load, wheels[1].load);
    assert!((load_front.0 - load_front.1).abs() > 500.0, "the push transfers load: {load_front:?}");
    for (i, w) in wheels.iter().enumerate() {
        let hub = pose.to_world(w.pose.centre())[2];
        let stands = tyres[i].loaded_radius(w.load, radius);
        eprintln!("wheel {i}: load {:.0} N, hub {:.5} m, tyre says {:.5} m", w.load, hub, stands);
        assert!((hub - stands).abs() < 1e-3, "wheel {i}: hub {hub} m, the tyre at {} N stands {stands} m", w.load);
    }
}
