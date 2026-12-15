//! Validation of the steering geometry (`notes/physical-car-validation.md`, experiment K1): Ackermann. For a turn
//! of radius R at low speed the inner and outer wheels must turn `cot(d_o) - cot(d_i) = t / L` (Gillespie 6.1; Milliken 18);
//! the Ackermann share is `(d_i - d_o)` over the ideal difference. Two expectations: the model's own geometry (the
//! front is a `Straight` table: a rack turning both wheels by the same steering arm, parallel steer, 0 %) and a real
//! road car's, which carries 50 to 100 % (the steering arms toed in).

mod validation_support;
use validation_support::*;

fn angles(rack: f32) -> (f64, f64) {
    let car = golf();
    // Positive rack turns right: the right wheel is the inner one. `steer_angle` is positive to the left.
    let right = f64::from(-car.kinematics(1).steer_angle(rack));
    let left = f64::from(-car.kinematics(0).steer_angle(rack));
    (right, left)
}

fn share(rack: f32) -> (f64, f64, f64) {
    let (inner, outer) = angles(rack);
    let p = params(&mut golf());
    // The ideal outer angle for this inner one: cot(o) = cot(i) + t / L.
    let ideal_outer = (1.0 / (1.0 / inner.tan() + p.track[0] / p.wheelbase)).atan();
    ((inner - outer) / (inner - ideal_outer), inner, outer)
}

/// K1a (the model's geometry): both front wheels turn by the same angle, parallel steer.
#[test]
fn k1a_the_front_is_parallel_steer_as_built() {
    let (s, inner, outer) = share(0.02);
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
#[ignore = "finding: 0 % Ackermann (parallel steer): the Straight table turns both front wheels alike (kinematics.rs `Kinematics::straight`); the spec has no steering arm geometry"]
fn k1b_a_road_cars_front_has_ackermann() {
    let (s, inner, outer) = share(0.03);
    eprintln!(
        "K1b inner {:.2} deg, outer {:.2} deg, Ackermann {:.0} %",
        inner.to_degrees(),
        outer.to_degrees(),
        100.0 * s
    );
    assert!(s > 0.30, "Ackermann {s}");
}
