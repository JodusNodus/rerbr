//! The steering geometry: Ackermann. For a turn of radius R at low speed the inner and outer wheels must turn
//! `cot(d_o) - cot(d_i) = t / L` (Gillespie, Fundamentals of Vehicle Dynamics, ch. 6; Milliken & Milliken, Race Car Vehicle
//! Dynamics, ch. 18); the Ackermann share is `(d_i - d_o)` over the ideal difference. Two expectations: the model's own
//! fallback (a front with no hardpoints is a `Straight` table: a rack turning both wheels by the same steering arm,
//! parallel steer, 0 %) and a real road car's, which carries 50 to 100 % (the steering arms toed in): the Golf's
//! sourced front.

use crate::validation_support;
use validation_support::*;

fn angles(car: &rerbr_car_physics::Car, rack: f32) -> (f64, f64) {
    // Positive rack turns right: the right wheel is the inner one. `steer_angle` is positive to the left.
    let right = f64::from(-car.kinematics(1).steer_angle(rack));
    let left = f64::from(-car.kinematics(0).steer_angle(rack));
    (right, left)
}

fn share(car: &mut rerbr_car_physics::Car, rack: f32) -> (f64, f64, f64) {
    let (inner, outer) = angles(car, rack);
    let p = params(car);
    // The ideal outer angle for this inner one: cot(o) = cot(i) + t / L.
    let ideal_outer = (1.0 / (1.0 / inner.tan() + p.track[0] / p.wheelbase)).atan();
    ((inner - outer) / (inner - ideal_outer), inner, outer)
}

/// K1a (the fallback's geometry): with no strut points both front wheels turn by the same angle, parallel steer.
#[test]
fn k1a_a_front_without_hardpoints_is_parallel_steer() {
    if no_car() {
        return;
    }
    let mut spec = golf_resolved();
    for s in &mut spec.suspension[..2] {
        s.lower_arm_pivot = None;
    }
    let mut car = rerbr_car_physics::build_with(
        &spec,
        rerbr_car_physics::BuildOptions { variant: None, setup: None, ..Default::default() },
    )
    .expect("builds");
    let (s, inner, outer) = share(&mut car, 0.02);
    eprintln!(
        "K1a inner {:.3} deg, outer {:.3} deg, Ackermann {:.0} %",
        inner.to_degrees(),
        outer.to_degrees(),
        100.0 * s
    );
    assert!((inner - outer).abs() < 0.02f64.to_radians().max(0.02 * inner));
}

/// K1b (a real Golf's): at least 30 % Ackermann at about 15 degrees of road-wheel steer.
#[test]
fn k1b_a_road_cars_front_has_ackermann() {
    if no_car() {
        return;
    }
    let (s, inner, outer) = share(&mut golf(), 0.03);
    eprintln!(
        "K1b inner {:.2} deg, outer {:.2} deg, Ackermann {:.0} %",
        inner.to_degrees(),
        outer.to_degrees(),
        100.0 * s
    );
    assert!(s > 0.30, "Ackermann {s}");
}
