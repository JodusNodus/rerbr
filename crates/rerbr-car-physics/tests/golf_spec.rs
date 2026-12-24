//! The VW Golf II GTI 16V Group A spec built from public sources (`data/cars/vw-golf-ii-gti-16v-gra`): it reads,
//! resolves for both variants and builds on the physical car; at rest it carries its weight near the ride the
//! spec states. No NGP data is involved.

use rbr_car_spec::car::Car as SpecCar;
use rbr_car_spec::parts::SuspensionKind;
use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::support::{accelerate, settle, settle_rolled, FlatPlane};
use rerbr_car_physics::BuildOptions;

fn spec() -> SpecCar {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json");
    SpecCar::read(&path).expect("the Golf spec reads")
}

#[test]
fn all_surface_defaults_resolve_and_build() {
    let spec = spec();
    // The raised gravel body carries its top mounts up with it: 0.2 deg less caster than the mounts' tarmac figures.
    for (surface, caster) in [("tarmac", 4.5), ("gravel", 4.27), ("snow", 3.8)] {
        let variant = spec.variant_for(surface).expect("a variant per surface").to_owned();
        let setup = spec.default_setup_for(surface).expect("a setup per surface");
        let resolved = spec.resolve(Some(&variant), Some(setup)).expect("resolves");
        assert_eq!(resolved.driveline.layout, Some(rbr_car_spec::Layout::Fwd));
        let options = BuildOptions { variant: Some(variant), setup: Some(setup.to_owned()), ..BuildOptions::default() };
        let mut car = rerbr_car_physics::build_with(&spec, options).unwrap_or_else(|e| panic!("{surface}: {e}"));
        assert!(car.unlike_stated().is_empty(), "{surface}: {:?}", car.unlike_stated());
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

/// The wheels' camber (negative with the top leaning in) and toe-in in the body, degrees, with the car at rest on its
/// springs.
fn stance(spec: &SpecCar, surface: Option<&str>) -> [(f64, f64); 4] {
    let options = surface.map_or_else(BuildOptions::default, |s| BuildOptions {
        variant: spec.variant_for(s).map(str::to_owned),
        setup: spec.default_setup_for(s).map(str::to_owned),
        ..BuildOptions::default()
    });
    let mut car = rerbr_car_physics::build_with(spec, options).expect("builds");
    settle_rolled(&mut car, &mut FlatPlane, 6.0, 6);
    std::array::from_fn(|w| {
        let s = car.corner_pose(w).spin_axis.as_dvec3();
        // Toe-in turns both wheels' spin axes toward +x (the front of the wheel toward the car).
        (-s.z.asin().to_degrees(), s.x.atan2(s.y.abs()).to_degrees())
    })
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

/// The static camber and toe are the wheels' with the car standing on its springs, on the strut and the beam, whatever the
/// linkage does to them on the way down from the hanging pose the spec's points are given at: the car's own on every
/// surface, and stated values away from them.
#[test]
fn the_axles_static_camber_and_toe_are_the_wheels_at_rest() {
    let near = |got: (f64, f64), axle: &rbr_car_spec::car::AxleSetup, what: &str| {
        let (camber, toe) = (axle.static_camber_deg.unwrap(), axle.static_toe_deg.unwrap());
        eprintln!("{what}: camber {:.3} of {camber}, toe-in {:.3} of {toe}", got.0, got.1);
        assert!((got.0 - camber).abs() < 0.05, "{what}: camber {}, stated {camber}", got.0);
        assert!((got.1 - toe).abs() < 0.02, "{what}: toe-in {}, stated {toe}", got.1);
    };
    for surface in ["tarmac", "gravel", "snow"] {
        let car = spec().resolve(spec().variant_for(surface), spec().default_setup_for(surface)).expect("resolves");
        for (w, got) in stance(&spec(), Some(surface)).into_iter().enumerate() {
            near(got, &car.axles[w / 2], &format!("{surface} wheel {w}"));
        }
    }
    let mut set = spec();
    for (axle, camber, toe) in [(0, -0.5, 0.2), (1, -3.0, 0.1)] {
        set.axles[axle].static_camber_deg = Some(camber);
        set.axles[axle].static_toe_deg = Some(toe);
    }
    for (w, got) in stance(&set, None).into_iter().enumerate() {
        near(got, &set.axles[w / 2], &format!("set wheel {w}"));
    }
}

/// A rear strut, with no rack to trim its rod by, stands at its stated toe too: the front's struts put on the rear axle.
#[test]
fn a_rear_strut_stands_at_its_camber_and_toe() {
    let mut spec = spec();
    let back = spec.wheelbase.unwrap();
    for w in 0..2 {
        let mut s = spec.suspension[w].clone();
        let pose = s.at_init.as_mut().unwrap();
        let points = [&mut s.lower_arm_pivot, &mut s.rack_end, &mut pose.lower_ball_joint, &mut pose.tie_rod_outer];
        points.into_iter().for_each(|p| p.as_mut().unwrap()[0] -= back);
        s.top_mounts.iter_mut().for_each(|p| p[0] -= back);
        (pose.hub[0], pose.contact[0]) = (pose.hub[0] - back, pose.contact[0] - back);
        spec.suspension[w + 2] = s;
        spec.corners[w + 2] = spec.corners[w].clone();
    }
    spec.axles[1].static_camber_deg = Some(-1.0);
    spec.axles[1].static_toe_deg = Some(0.25);
    let car = rerbr_car_physics::build(&spec).expect("builds");
    assert_eq!(car.kinematics(2).source, rerbr_car_physics::kinematics::Source::Strut);
    for (camber, toe) in &stance(&spec, None)[2..] {
        assert!((camber + 1.0).abs() < 0.05 && (toe - 0.25).abs() < 0.02, "camber {camber}, toe-in {toe}");
    }
}

/// A kit's parts and ride height leave the body's points where they are, its centre of gravity with them (body-fixed in
/// the spec): the car stands higher on gravel by its wheels alone.
#[test]
fn the_kits_keep_the_centre_of_gravity_in_the_body() {
    let spec = spec();
    let cg = |surface: &str| spec.resolve(spec.variant_for(surface), None).expect("resolves").cg.unwrap();
    assert_eq!(cg("gravel"), cg("tarmac"));
    assert_eq!(cg("snow"), cg("tarmac"));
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

/// The ratios the car states are its first gear set's, and every set builds.
#[test]
fn the_gear_sets_build() {
    let mut spec = spec();
    let sets = spec.driveline.gear_sets.clone();
    assert_eq!((spec.driveline.gear_set_choice, &spec.driveline.gear_ratios), (Some(0.0), &sets[0].ratios));
    for (i, set) in sets.iter().enumerate() {
        spec.driveline.gear_set_choice = Some(i as f64);
        let car = rerbr_car_physics::build(&spec).expect("builds");
        assert_eq!(car.top_gear() as usize, set.ratios.len(), "{}", set.name);
    }
}

/// Packers bring the bump rubber on sooner, by their height through the motion ratio, and leave the ride height alone.
#[test]
fn bump_stop_packers_take_travel_and_not_ride_height() {
    let mut spec = spec();
    let read =
        |spec: &SpecCar| rerbr_car_physics::figures::figures(&mut rerbr_car_physics::build(spec).expect("builds"));
    let plain = read(&spec);
    for corner in &mut spec.corners {
        corner.bump_stop_packers = Some(0.02);
    }
    let packed = read(&spec);
    assert_eq!((packed.cg_height, packed.static_load), (plain.cg_height, plain.static_load));
    for (w, ratio) in [(0, 1.08), (2, 1.18)] {
        let taken = plain.wheels[w].bump_travel - packed.wheels[w].bump_travel;
        assert!((taken - 0.02 * ratio).abs() < 0.002, "wheel {w}: {taken} m");
    }
}

/// An axle of a kind the car has no model for, or without its points, drives on another linkage and says so.
#[test]
fn an_axle_that_does_not_run_as_stated_is_named() {
    let notes = |edit: &dyn Fn(&mut SpecCar)| {
        let mut spec = spec();
        edit(&mut spec);
        rerbr_car_physics::build(&spec).expect("builds").unlike_stated().to_vec()
    };
    let other = notes(&|c| {
        c.axle_geometry[1].kind = Some(SuspensionKind::Other);
        c.suspension[2].kind = Some(SuspensionKind::Other);
        c.suspension[3].kind = Some(SuspensionKind::Other);
    });
    assert_eq!(
        other,
        ["the rear suspension is a linkage of another kind (not modelled): its wheels move straight up and down"]
    );
    let pointless = notes(&|c| c.suspension[0].lower_arm_pivot = None);
    assert_eq!(
        pointless,
        ["the front suspension is a strut (not all its points are stated): its wheels move straight up and down"]
    );
    let no_rod = notes(&|c| c.suspension[0].rack_end = c.suspension[0].at_init.as_ref().unwrap().tie_rod_outer);
    assert!(no_rod.len() == 1 && no_rod[0].contains("tie rod 0.000 m"), "{no_rod:?}");
}
