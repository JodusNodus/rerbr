//! The double wishbone (`kinematics::Kinematics::wishbone`) on made-up points: its closed form against the rigid-body
//! solver the importer measures its strut fits with (`rbr_ngp_car::linkage`, Newton's method on the upright's six
//! freedoms), and the car built on it at rest, steered and damaged.

use crate::common;

use glam::{DVec3, Vec3};
use rbr_car_spec::car::Car as SpecCar;
use rbr_car_spec::parts::{AxleGeometry, SuspensionKind};
use rbr_car_spec::{Hardpoints, TrackRod, UpperArm};
use rbr_ngp_car::linkage::{solve, Rest};
use rerbr_car_physics::kinematics::{Kinematics, Source, WishbonePoints};
use rerbr_car_physics::{Car, Effects};

/// The rest wheel centre's height over the ground and the ground's in the car's frame.
const RADIUS: f64 = 0.31;
const GROUND: f64 = -0.12;

fn arm(front: [f64; 3], rear: [f64; 3], ball_joint: [f64; 3]) -> UpperArm {
    UpperArm { pivots: [front, rear], ball_joint }
}

fn axle(lower: UpperArm, upper: UpperArm, inner: [f64; 3], outer: [f64; 3]) -> Hardpoints {
    Hardpoints {
        lower_pivots: lower.pivots,
        lower_ball_joint: lower.ball_joint,
        upper: Some(upper),
        strut: None,
        track_rod: TrackRod { inner, outer },
    }
}

/// A front axle: unequal arms, the shorter one on top and tilted for some anti-dive, the rack ahead of the axle.
fn front() -> Hardpoints {
    axle(
        arm([2.75, 0.35, 0.19], [2.45, 0.35, 0.20], [2.61, 0.73, 0.17]),
        arm([2.72, 0.45, 0.44], [2.50, 0.45, 0.42], [2.585, 0.69, 0.46]),
        [2.72, 0.38, 0.24],
        [2.73, 0.71, 0.22],
    )
}

/// A rear axle with splayed lower pivots and a toe link behind.
fn rear() -> Hardpoints {
    axle(
        arm([0.25, 0.35, 0.19], [-0.10, 0.30, 0.19], [0.0, 0.73, 0.17]),
        arm([0.20, 0.42, 0.42], [-0.05, 0.42, 0.42], [-0.01, 0.70, 0.45]),
        [-0.12, 0.35, 0.20],
        [-0.13, 0.72, 0.19],
    )
}

/// A semi-trailing arm as Assetto Corsa states one: both arms on the same two pivots, the rod between them.
fn semi_trailing() -> Hardpoints {
    let pivots = [[0.32, 0.50, 0.30], [0.25, 0.20, 0.30]];
    axle(
        arm(pivots[0], pivots[1], [0.0, 0.72, 0.25]),
        arm(pivots[0], pivots[1], [0.0, 0.72, 0.36]),
        pivots[1],
        pivots[0],
    )
}

fn geometry(points: Hardpoints) -> AxleGeometry {
    AxleGeometry {
        kind: Some(SuspensionKind::DoubleWishbone),
        track: Some(1.6),
        hardpoints: Some(points),
        hardpoints_origin: Some([0.0, 0.0, GROUND]),
        ..AxleGeometry::default()
    }
}

/// The same two axles for the independent joint and multilink checks.
pub(crate) fn wishbones(is_front: bool) -> AxleGeometry {
    geometry(if is_front { front() } else { rear() })
}

/// The synthetic car on double wishbones, 1.5 degrees of negative camber and 0.1 of toe-in at the front, 1 at the rear.
fn spec(rear: Hardpoints) -> SpecCar {
    let mut spec = common::synthetic();
    spec.axle_geometry = [geometry(front()), geometry(rear)];
    spec.axles[0].static_camber_deg = Some(-1.5);
    spec.axles[0].static_toe_deg = Some(0.1);
    spec.axles[1].static_camber_deg = Some(-1.0);
    spec
}

fn car() -> Car {
    rerbr_car_physics::build(&spec(rear())).expect("builds")
}

fn camber_deg(k: &Kinematics, q: f32, rack: f32) -> f64 {
    -f64::from(k.at(q, rack).spin_axis.z).asin().to_degrees()
}

/// The left wheel's points in the car's frame, for the table and for the reference.
fn points(h: &Hardpoints, axle_x: f64) -> (WishbonePoints, Rest) {
    let at = |p: [f64; 3]| [p[0], p[1], p[2] + GROUND];
    let v = |p: [f64; 3]| DVec3::from_array(at(p));
    let upper = h.upper.unwrap();
    let (centre, spin) = ([axle_x, 0.8, RADIUS], DVec3::new(0.002, 1.0, 0.026).normalize());
    let p = WishbonePoints {
        lower_pivots: h.lower_pivots.map(v),
        lower_joint: v(h.lower_ball_joint),
        upper_pivots: upper.pivots.map(v),
        upper_joint: v(upper.ball_joint),
        rack_end: v(h.track_rod.inner),
        rack_axis: DVec3::Y,
        rod_outer: v(h.track_rod.outer),
        centre: v(centre),
        spin_axis: spin,
        init_rise: -0.07,
    };
    let rest = Rest {
        lower_pivots: h.lower_pivots.map(at),
        lower_joint: at(h.lower_ball_joint),
        upper: Some((upper.pivots.map(at), at(upper.ball_joint))),
        strut: None,
        rack_end: at(h.track_rod.inner),
        rod_outer: at(h.track_rod.outer),
        rod_length: (p.rod_outer - p.rack_end).length(),
        wheel_centre: at(centre),
        axle: spin.to_array(),
    };
    (p, rest)
}

/// The wheel centre and axle over 160 mm of travel, and over the rack at the front, are the rigid linkage's.
#[test]
fn the_closed_form_is_the_rigid_linkage() {
    let (mut centre_miss, mut axle_miss) = (0.0f64, 0.0f64);
    for (h, axle_x, racks) in [
        (front(), 2.6, &[-0.0525f64, -0.0225, 0.0, 0.0225, 0.0525][..]),
        (rear(), 0.0, &[0.0]),
        (semi_trailing(), 0.0, &[0.0]),
    ] {
        let (p, rest) = points(&h, axle_x);
        // Read at the table's nodes, 4 mm apart in travel and 1.05 x the full rack over 8 a side: between them the
        // spin axis is linear.
        let rack_full = if racks.len() > 1 { 0.06 / 1.05 } else { 0.0 };
        let k = Kinematics::wishbone(p, (-0.02, 0.16), rack_full as f32, racks.len() > 1).unwrap();
        assert_eq!((k.source, k.extrapolated), (Source::Wishbone, 0));
        for rack in racks {
            for n in 0..=20 {
                let q = 0.008 * n as f32;
                let read = k.at(q, *rack as f32);
                let mut moved = rest.clone();
                // Rightward steer: the rod ahead of the axle pulls the left wheel's front inboard.
                moved.rack_end[1] -= rack;
                // The table's travel holds the lower arm: compare at the height the steered wheel has there.
                let height = f64::from(read.centre.z) - rest.wheel_centre[2];
                let (centre, axle) = solve(&moved, height).expect("the reference closes");
                centre_miss = centre_miss.max((read.centre - DVec3::from_array(centre).as_vec3()).length().into());
                axle_miss = axle_miss.max((read.spin_axis - DVec3::from_array(axle).as_vec3()).length().into());
            }
        }
    }
    eprintln!("centre within {:.1e} m, axle within {:.1e} rad", centre_miss, axle_miss);
    assert!(centre_miss < 2e-6 && axle_miss < 1e-5, "centre {centre_miss} m, axle {axle_miss} rad");
}

#[test]
fn the_travel_is_the_wheels_rise_and_j_its_paths_derivative() {
    let k = Kinematics::wishbone(points(&front(), 2.6).0, (-0.02, 0.16), 0.057, true).unwrap();
    let start = k.at(0.0, 0.0).centre.z;
    assert!((f64::from(start) - (RADIUS + GROUND - 0.07)).abs() < 1e-6, "{start}");
    for n in 0..15 {
        let q = 0.003 + 0.01 * n as f32;
        assert!((k.at(q, 0.0).centre.z - start - q).abs() < 1e-6 && (k.at(q, 0.0).j.z - 1.0).abs() < 1e-5);
        for rack in [-0.03, 0.0, 0.05] {
            let h = 1e-3;
            let slope = (k.at(q + h, rack).centre - k.at(q - h, rack).centre) / (2.0 * h);
            assert!((slope - k.at(q, rack).j).length() < 2e-3, "q {q} rack {rack}: {slope}");
        }
    }
}

/// Hanging low, this axle's tie rod does not reach full lock: it still builds, exact where it closes, and past that the
/// wheel goes straight on at a sane slope instead of along the steep path just before the linkage binds.
#[test]
fn an_axle_that_binds_in_droop_keeps_a_sane_path() {
    let (mut p, mut rest) = points(&front(), 2.6);
    p.init_rise = -0.13;
    let k = Kinematics::wishbone(p, (-0.05, 0.22), 0.08, true).unwrap();
    assert!(k.extrapolated > 0);
    let [first, last] = k.travel();
    for n in 0..=100 {
        for rack in [-0.084f32, -0.042, 0.0, 0.042, 0.084] {
            let pose = k.at(first + (last - first) * n as f32 / 100.0, rack);
            assert!(pose.j.length() < 1.7 && (pose.spin_axis.length() - 1.0).abs() < 1e-5, "{pose:?}");
        }
    }
    let full = k.at(0.132, 0.084);
    rest.rack_end[1] -= 0.084;
    let (centre, axle) = solve(&rest, f64::from(full.centre.z) - rest.wheel_centre[2]).expect("the reference closes");
    assert!((full.centre - DVec3::from_array(centre).as_vec3()).length() < 1e-4, "{full:?} {centre:?}");
    assert!((full.spin_axis - DVec3::from_array(axle).as_vec3()).length() < 1e-3, "{full:?} {axle:?}");
}

/// The car stands on its own arms: the source of each corner, the right side the left's mirror, the stated camber and toe
/// with the wheel at its rest height, the camber it gains from there.
#[test]
fn a_spec_with_hardpoints_builds_on_them() {
    let car = car();
    for (axle, camber, toe) in [(0, -1.5, 0.1), (1, -1.0, 0.0)] {
        let (l, r) = (car.kinematics(2 * axle), car.kinematics(2 * axle + 1));
        assert_eq!((l.source, r.source), (Source::Wishbone, Source::Wishbone));
        for q in [0.0f32, 0.05, 0.1] {
            let (a, b) = (l.at(q, 0.0), r.at(q, 0.0));
            let mirror = Vec3::new(1.0, -1.0, 1.0);
            assert!((a.centre - b.centre * mirror).length() < 1e-6, "{a:?} {b:?}");
            assert!((a.spin_axis - b.spin_axis * mirror).length() < 1e-6, "{a:?} {b:?}");
        }
        let q = ((RADIUS + GROUND) as f32 - l.at(0.0, 0.0).centre.z) / l.at(0.0, 0.0).j.z;
        let rest = l.at(q, 0.0);
        assert!((camber_deg(l, q, 0.0) - camber).abs() < 1e-3, "{}", camber_deg(l, q, 0.0));
        let toe_in = f64::from(rest.spin_axis.x).atan2(rest.spin_axis.y.into()).to_degrees();
        assert!((toe_in - toe).abs() < 1e-3, "{toe_in}");
        // A shorter upper arm leans the wheel in as it rises.
        assert!(camber_deg(l, q + 0.05, 0.0) < camber - 0.3, "{}", camber_deg(l, q + 0.05, 0.0));
    }
    let gain = car.kinematics(0).steer_gain();
    assert!((2.0..20.0).contains(&gain), "{gain} rad/m");
}

/// A car whose hardpoints are not placed in its frame builds as it did, on the table its other data gives.
#[test]
fn hardpoints_without_their_origin_are_not_used() {
    let mut spec = spec(rear());
    spec.axle_geometry[1].hardpoints_origin = None;
    let car = rerbr_car_physics::build(&spec).expect("builds");
    assert_eq!((car.kinematics(0).source, car.kinematics(2).source), (Source::Wishbone, Source::Straight));
}

/// The game's damage on arms: the top's lean tilts the wheel about as a strut's, its rise lifts it, the rod toes it, and a
/// repair gives the built table back.
#[test]
fn damage_tilts_lifts_and_toes_a_wheel_on_arms() {
    let built = car();
    let mut car = car();
    let pose = |car: &Car| car.kinematics(0).at(0.05, 0.0);
    let hit = |top_mount: [f32; 2], rod: f32| {
        let mut fx = Effects::NONE;
        (fx.top_mount[0], fx.steering_rod[0]) = (top_mount, rod);
        fx
    };
    let camber = |car: &Car| camber_deg(car.kinematics(0), 0.05, 0.0);
    car.set_damage_effects(hit([0.0, 1.0], 0.0)).expect("the arms close leaned in");
    let lean = camber(&car) - camber(&built);
    car.set_damage_effects(hit([1.0, 0.0], 0.0)).expect("the arms close raised");
    let rise = pose(&car).centre.z - pose(&built).centre.z;
    car.set_damage_effects(hit([0.0, 0.0], 1.0)).expect("the arms close on a shorter rod");
    let toe = (pose(&car).spin_axis.x - pose(&built).spin_axis.x).asin().to_degrees();
    eprintln!("lean {lean:.2} deg, rise {rise:.3} m, toe {toe:.2} deg");
    assert!((-7.0..-3.0).contains(&lean), "{lean}");
    assert!((rise - 0.05).abs() < 1e-3, "{rise}");
    assert!((1.0..15.0).contains(&toe.abs()), "{toe}");
    assert_eq!(car.kinematics(1).at(0.05, 0.0), built.kinematics(1).at(0.05, 0.0));
    car.set_damage_effects(Effects::NONE).unwrap();
    assert_eq!(pose(&car), pose(&built));
}
