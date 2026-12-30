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
