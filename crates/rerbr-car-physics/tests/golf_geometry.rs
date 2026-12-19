//! The Golf's sourced suspension geometry (`data/cars/vw-golf-ii-gti-16v-gra/sources.md`, "Suspension geometry"): what
//! the kinematics tables built from its points give. The points are grade G, held to the published figures (caster,
//! scrub, track, static camber) and to ranges of the class for the rest; these tests keep the table inside them.

mod validation_support;
use rerbr_car_physics::kinematics::Kinematics;
use validation_support::*;

const R: f64 = 0.2975;

/// The wheel rise (m, above init) the Golf's static ride is at: the init pose hangs 36 mm high, the tyre takes some.
const STATIC_RISE: f32 = 0.03;

struct At {
    camber: f64,
    toe_in: f64,
    z: f64,
}

/// The pose at the element travel that lifts the centre `rise` m above init, `other` the other wheel's travel for a
/// twist beam.
fn at_rise(k: &Kinematics, rise: f32, other: f32) -> (f32, At) {
    let z0 = k.at(0.0, 0.0).centre.z;
    let (mut lo, mut hi) = (-0.2f32, 0.2f32);
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if k.at(mid, other).centre.z - z0 < rise {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let q = 0.5 * (lo + hi);
    let p = k.at(q, other);
    let s = p.spin_axis;
    (q, At { camber: -f64::from(s.z).asin(), toe_in: f64::from(s.x).asin(), z: f64::from(p.centre.z) })
}

fn slope(k: &Kinematics, other: f32, f: impl Fn(&At) -> f64) -> f64 {
    let (a, b) = (at_rise(k, STATIC_RISE - 0.025, other).1, at_rise(k, STATIC_RISE + 0.025, other).1);
    (f(&b) - f(&a)) / (b.z - a.z)
}

fn report(name: &str, k: &Kinematics, other: f32, rc: f64) -> (f64, f64, f64) {
    let camber = slope(k, other, |a| a.camber).to_degrees() / 1000.0;
    let toe = slope(k, other, |a| a.toe_in).to_degrees() / 1000.0;
    eprintln!(
        "{name}: roll centre {:.0} mm, camber {camber:+.3} deg/mm, toe-in {toe:+.4} deg/mm of wheel rise",
        rc * 1000.0
    );
    (rc, camber, toe)
}

#[test]
fn the_front_strut_points_give_the_published_axis_and_a_road_cars_kinematics() {
    let mut car = golf();
    rest(&mut car, 2.0);
    let k = car.kinematics(0);
    let p = k.at(0.0, 0.0);
    let n = p.steer_axis;
    let caster = f64::from(-n.x / n.z).atan().to_degrees();
    let kpi = f64::from(-n.y / n.z).atan().to_degrees();
    eprintln!("front steering axis: caster {caster:.2} deg, kingpin {kpi:.2} deg");
    // The default setups run the rally top mount (4.0 deg); the road one (1.5 deg, D) is choice 0.
    assert!((caster - 4.0).abs() < 0.1, "caster {caster}");
    assert!((kpi - 12.4).abs() < 0.2, "kingpin {kpi}");
    let (rc, camber, toe) = report("front", k, 0.0, roll_centre(&car, 0, R as f32));
    // Road MacPherson fronts: roll centre 0-120 mm (Wu et al. 2019), camber gain negative, bump steer small.
    assert!((0.05..0.13).contains(&rc), "front roll centre {rc}");
    assert!((-0.035..-0.005).contains(&camber), "front camber gain {camber} deg/mm");
    assert!(toe.abs() < 0.01, "front bump steer {toe} deg/mm");
}

#[test]
fn the_rear_beam_has_a_roll_centre_and_gains_camber_in_bump() {
    let mut car = golf();
    rest(&mut car, 2.0);
    let rc = roll_centre(&car, 1, R as f32);
    let (rc, camber, toe) = report("rear", car.kinematics(2), 0.0, rc);
    // Rear torsion beams: roll centre 100-150 mm (Wu et al. 2019); the arms' plan angle gives a modest camber gain.
    assert!((0.07..0.16).contains(&rc), "rear roll centre {rc}");
    assert!((-0.035..-0.003).contains(&camber), "rear camber gain {camber} deg/mm");
    assert!(toe.abs() < 0.01, "rear toe change {toe} deg/mm");
}

/// The workshop manual's lock angles for a Golf (39 deg inside, 33.3 outside) at the rack's full travel.
#[test]
fn full_lock_matches_the_published_angles() {
    let car = golf();
    let full = 0.039 * 1.625;
    let (inner, outer) = (-car.kinematics(1).steer_angle(full), -car.kinematics(0).steer_angle(full));
    eprintln!("full lock: inner {:.1} deg, outer {:.1} deg", inner.to_degrees(), outer.to_degrees());
    assert!((inner.to_degrees() - 39.0).abs() < 1.5 && (outer.to_degrees() - 33.3).abs() < 1.5);
}

/// In roll the outer rear wheel (in bump) toes in or stays: roll understeer or neutral, never roll oversteer (the
/// beam arms' plan angle and the shear centre's place set it).
#[test]
fn the_rear_axle_does_not_roll_oversteer() {
    let car = golf();
    let toe = |i: usize, q: f32, other: f32| {
        let s = car.kinematics(i).at(q, other).spin_axis;
        f64::from(s.x).atan2(f64::from(s.y.abs())).to_degrees()
    };
    let (bump, droop) = (0.025f32, -0.025f32);
    let outer = toe(2, bump, droop) - toe(2, 0.0, 0.0);
    let inner = toe(3, droop, bump) - toe(3, 0.0, 0.0);
    eprintln!("rear roll steer, 25 mm either way: outer wheel toe-in {outer:+.3} deg, inner {inner:+.3} deg");
    assert!(outer >= -0.02 && inner <= 0.02, "outer {outer}, inner {inner}");
}
