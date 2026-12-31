//! The engine's response in neutral on the synthetic car (`tests/common`): the time to rev from idle to 90 % of the limit
//! at full throttle and to fall back toward idle on a lift, at the live game's step (1/720 s) and at the headless
//! drives' 7 ms. The curve engine's response is the crank's inertia against the torque, so it must not depend on the step.

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::FlatPlane;

use crate::common;

#[test]
fn delaying_the_second_butterfly_limits_part_load_but_preserves_full_torque() {
    use rbr_car_spec::car::{Axis, Butterfly, Car, Curve};
    use rbr_engine::{calibrate, class::Actuation, realistic::Realistic};
    use rerbr_car_physics::driveline::Driveline;

    let plate = |bore, points| Butterfly {
        bore,
        travel: Curve { x: Axis::new("pedal", "1"), y: Axis::new("shaft travel", "1"), points },
    };
    let direct = |bore| plate(bore, vec![[0., 0.], [1., 1.]]);
    let build = |plates| {
        let mut car = common::synthetic();
        // This class would otherwise have an electronic throttle.
        car.group = Some("Group R2".into());
        car.year = Some(2014);
        car.engine.cable_throttle = plates;
        let drive = Driveline::build(&Car::from_json(&car.to_json()).unwrap()).unwrap();
        Realistic::new(&drive.engine_params)
    };
    let one = build(vec![direct(0.050)]);
    let both = build(vec![direct(0.030), direct(0.040)]);
    let staged = build(vec![direct(0.030), plate(0.040, vec![[0., 0.], [0.4, 0.], [1., 1.]])]);
    assert_eq!(staged.spec().class.actuation, Actuation::Cable);
    let held = |engine: &Realistic, pedal| {
        let (s, out) = calibrate::part(engine.spec(), 4000., pedal);
        (s.p_im, out.torque)
    };
    for pedal in [0., 0.25, 0.4, 0.55, 1.] {
        let (p, t) = held(&one, pedal);
        let (pa, ta) = held(&both, pedal);
        let (pb, tb) = held(&staged, pedal);
        assert!((p - pa).abs() < 0.01 && (t - ta).abs() < 0.001, "same total bore at {pedal}");
        if pedal == 0. || pedal == 1. {
            assert!((pb - pa).abs() < 0.01 && (tb - ta).abs() < 0.001, "stops at {pedal}");
        } else {
            assert!(pb < pa && tb < ta, "secondary delayed at {pedal}");
        }
    }
}

#[test]
fn a_throttle_per_runner_fills_less_than_the_same_area_before_a_plenum_but_keeps_full_torque() {
    use rbr_car_spec::car::{Axis, Butterfly, Car, Curve};
    use rbr_engine::{calibrate, class::Intake, realistic::Realistic};
    use rerbr_car_physics::driveline::Driveline;

    let mut car = common::synthetic();
    // This class would otherwise have one throttle before a plenum.
    car.group = Some("Super 1600".into());
    let engine = |car: &Car| {
        Driveline::build(&Car::from_json(&car.to_json()).unwrap()).map(|d| Realistic::new(&d.engine_params))
    };
    let mut runners = car.clone();
    runners.engine.runner_throttle_bore = Some(0.045);
    let direct =
        Curve { x: Axis::new("pedal", "1"), y: Axis::new("shaft travel", "1"), points: vec![[0., 0.], [1., 1.]] };
    car.engine.cable_throttle = vec![Butterfly { bore: 0.045, travel: direct }; 4];
    let (plenum, separate) = (engine(&car).unwrap(), engine(&runners).unwrap());
    assert_eq!(separate.spec().class.intake, Intake::PerCylinder);
    let held = |engine: &Realistic, pedal| calibrate::part(engine.spec(), 5000., pedal).1.torque;
    for pedal in [0.2, 0.3, 0.5] {
        assert!(held(&separate, pedal) < 0.95 * held(&plenum, pedal), "at {pedal}");
    }
    assert!((held(&separate, 1.) - held(&plenum, 1.)).abs() < 0.01);

    // Nothing here describes both layouts at once, or a turbo's boost behind each plate.
    car.engine.runner_throttle_bore = Some(0.045);
    assert!(engine(&car).is_err());
    runners.engine.turbo = Some(true);
    assert!(engine(&runners).is_err());
    runners.engine.turbo = Some(false);
    runners.engine.runner_throttle_bore = Some(0.);
    assert!(engine(&runners).is_err());
    runners.engine.runner_throttle_bore = Some(0.045);
    runners.engine.electronic_throttle_bore = Some(0.06);
    assert!(engine(&runners).is_err());
}

#[test]
fn a_car_that_states_its_hardware_has_one_engine_whatever_its_name_group_and_year() {
    use rbr_car_spec::car::{IdleControl, Turbocharger};
    use rbr_engine::{class::Actuation, gas::P_REF, realistic::Realistic};
    use rerbr_car_physics::driveline::Driveline;

    let mut car = common::synthetic();
    car.engine.electronic_throttle_bore = Some(0.055);
    car.engine.cylinders = Some(5);
    car.engine.compression_ratio = Some(9.0);
    car.engine.idle_control = Some(IdleControl::Stop);
    for turbo in [false, true] {
        car.engine.turbo = Some(turbo);
        car.engine.turbocharger = None;
        let left = car.engine.left_to_the_class();
        assert_eq!(left, if turbo { vec!["turbocharger"] } else { vec![] });
        car.engine.turbocharger =
            turbo.then_some(Turbocharger { restrictor_bore: None, boost_limit: Some(1.8 * P_REF), anti_lag: false });
        assert!(car.engine.left_to_the_class().is_empty());
        let specs = [
            ("ours", None, None),
            ("ours", Some("Group A8"), Some(1994)),
            ("ours", Some("Rally 2"), Some(2021)),
            ("Ford_Fiesta_Rally3", Some("Rally 3"), Some(2023)),
            ("Audi_Sport_quattro_GrpB", Some("Group B"), Some(1985)),
        ]
        .map(|(name, group, year)| {
            (car.name, car.group, car.year) = (name.into(), group.map(str::to_owned), year);
            Realistic::new(&Driveline::build(&car).unwrap().engine_params).spec().clone()
        });
        let class = specs[0].class;
        assert_eq!((class.actuation, class.cylinders, class.compression), (Actuation::Dbw, 5, 9.0));
        assert_eq!((class.restrictor, class.boost_cap, class.anti_lag), (None, turbo.then_some(1.8), false));
        let whole = specs.map(|spec| format!("{spec:?}"));
        assert!(whole.iter().all(|spec| *spec == whole[0]), "turbo {turbo}");
    }

    // A turbocharger's fittings on an engine without one, and a limit no turbo could make boost under.
    car.engine.turbo = Some(false);
    assert!(Driveline::build(&car).is_err());
    car.engine.turbo = Some(true);
    car.engine.turbocharger = Some(Turbocharger { boost_limit: Some(1.8), ..Default::default() });
    assert!(Driveline::build(&car).is_err());
}

/// Seconds from idle to 90 % of the rev limit at full throttle, and from there (the throttle shut at the limit) to
/// 1.2 times idle.
fn response(engine: &str, dt: f32) -> (f32, f32) {
    let mut car = common::build(engine);
    let mut world = FlatPlane;
    car.settle(dt, &mut world, 2.0);
    let (idle, limit) = (car.idle_speed(), car.drive().rev_limit);
    let (mut up, mut down) = (None, None);
    let mut t = 0.0;
    while up.is_none() && t < 5.0 {
        car.step(dt, &CarControl { throttle: 1.0, ..Default::default() }, &mut world);
        t += dt;
        if car.drive().engine_speed >= 0.9 * limit {
            up = Some(t);
        }
    }
    t = 0.0;
    while down.is_none() && t < 20.0 {
        car.step(dt, &CarControl::default(), &mut world);
        t += dt;
        if car.drive().engine_speed <= 1.2 * idle {
            down = Some(t);
        }
    }
    (up.expect("revs up"), down.expect("falls back"))
}

#[test]
fn the_engine_revs_and_falls_back_alike_at_the_live_step_and_the_headless_step() {
    for engine in ["curve", "realistic"] {
        let (live_up, live_down) = response(engine, 1.0 / 720.0);
        let (slow_up, slow_down) = response(engine, 0.007);
        eprintln!(
            "{engine}, live step: up {live_up:.3} s, down {live_down:.3} s; 7 ms: up {slow_up:.3} s, down {slow_down:.3} s"
        );
        assert!((live_up - slow_up).abs() < 0.03 * live_up + 0.01, "{engine} revving: {live_up} s against {slow_up} s");
        assert!(
            (live_down - slow_down).abs() < 0.03 * live_down + 0.01,
            "{engine} falling: {live_down} s against {slow_down} s"
        );
    }
}
