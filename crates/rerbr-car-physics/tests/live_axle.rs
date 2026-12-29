//! A live rear axle (`notes/physical-car.md` "Live axle") on a car written by hand, against textbook mechanics: the axle
//! stays one rigid piece on its links, its springs resist roll by their spacing squared, a Panhard rod's height is its roll
//! centre, the propeller shaft's torque presses the left wheel down, and links that aim at the anti-squat line hold the
//! tail up (Gillespie, Fundamentals of Vehicle Dynamics, ch. 2, 7 and 8; Milliken & Milliken, ch. 17).

use crate::common;

use glam::{DVec3, Vec3};
use rbr_car_spec::car::Car as SpecCar;
use rbr_car_spec::parts::{AxleLink, SuspensionKind};
use rbr_car_spec::Layout;
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::kinematics::Source;
use rerbr_car_physics::support::{hold_straight, placed_pose, FlatPlane, Launch};
use rerbr_car_physics::{BuildOptions, Car};

const G: f64 = 9.80665;
const DT: f32 = 0.007;
const TRACK: f64 = 1.6;
const SPRING: f64 = 30_000.0;
const HUB: f64 = 35.0;
/// The car's origin over the ground at rest, where its springs carry it (the synthetic car's wheels hang 0.12 m over the
/// origin at its init pose, on tyres of 0.31 m).
const ORIGIN: [f64; 3] = [0.0, 0.0, 0.12 + (0.5 * 1200.0 * 1.25 / 2.6 - HUB) * G / SPRING - 0.31];
const PANHARD: f64 = 0.30;
/// The links along the car are this long, m: at a road car's 0.5 m the drive's force through them tilts with every
/// millimetre of squat and lean, which the textbook formulas leave out.
const LINK: f64 = 3.0;

/// Two lower links and an upper one along the car, level, and a level Panhard rod behind the axle.
fn level_links() -> Vec<AxleLink> {
    vec![
        AxleLink { body: [LINK, 0.45, 0.20], axle: [0.0, 0.45, 0.20] },
        AxleLink { body: [LINK, -0.45, 0.20], axle: [0.0, -0.45, 0.20] },
        AxleLink { body: [LINK, 0.0, 0.42], axle: [0.0, 0.0, 0.42] },
        AxleLink { body: [-0.1, -0.5, PANHARD], axle: [-0.1, 0.5, PANHARD] },
    ]
}

/// The synthetic car with rear drive, no air and no bars, its rear wheels on a live axle whose springs stand `base` apart.
fn spec(links: Vec<AxleLink>, base: f64) -> SpecCar {
    let mut spec = common::synthetic();
    spec.driveline.layout = Some(Layout::Rwd);
    spec.aero = Default::default();
    spec.axles[0].anti_roll_bar = Some(0.0);
    spec.axles[1].anti_roll_bar = Some(0.0);
    let axle = &mut spec.axle_geometry[1];
    axle.kind = Some(SuspensionKind::LiveAxle);
    axle.track = Some(TRACK);
    axle.hardpoints_origin = Some(ORIGIN);
    axle.axle_links = links;
    axle.spring_base = Some(base);
    spec
}

fn build(spec: &SpecCar) -> Car {
    let options = BuildOptions { engine: "curve".into(), ..Default::default() };
    let mut car = rerbr_car_physics::build_with(spec, options).expect("builds");
    assert!(car.unlike_stated().is_empty(), "{:?}", car.unlike_stated());
    assert!([2, 3].iter().all(|&w| car.kinematics(w).source == Source::LiveAxle));
    car.place(placed_pose(&car));
    car.settle(DT, &mut FlatPlane, 4.0);
    car
}

fn loads(car: &Car) -> [f64; 4] {
    car.wheels().map(|w| f64::from(w.load))
}

/// The body's lean, rad, positive with its left side up.
fn lean(car: &Car) -> f64 {
    f64::from(car.pose().rotate([1.0, 0.0, 0.0])[2]).asin()
}

/// Holds the car with a steady sideways force on its body, `accel` of its mass, to its left.
fn push_left(car: &mut Car, accel: f64, seconds: f32) {
    let mass = f64::from(car.body().mass);
    let steps = (seconds / DT) as usize;
    for k in 0..steps {
        if k == steps / 2 || k == 3 * steps / 4 {
            car.relax_tyres();
        }
        let left = Vec3::from_array(car.pose().rotate([1.0, 0.0, 0.0])).with_z(0.0).normalize();
        let push = left * (mass * accel * f64::from(DT)) as f32;
        car.apply_impulse(car.pose().to_world(car.sprung_cg()), push.to_array());
        car.step(DT, &CarControl::default(), &mut FlatPlane);
    }
}

/// The tyre's rate the default tyres have at `load`, N/m.
fn tyre_rate(car: &Car, wheel: usize, load: f64) -> f64 {
    f64::from(car.tyre_vertical_stiffness(wheel, load as f32))
}

/// Pulls away in first gear at a part throttle; returns the means over the last 0.7 s of the forward acceleration, the loads
/// and the rear wheels' travel.
fn accelerate(car: &mut Car) -> (f64, [f64; 4], f64) {
    let speed = |car: &Car| f64::from(car.pose().speed());
    let (mut opening, mut mean_loads, mut travel) = (0.0, [0.0; 4], 0.0);
    let mut launch = Launch::new();
    for k in 0..400 {
        let drive = car.drive();
        let (throttle, clutch) = launch.control(drive.engine_speed, drive.rev_limit, 0.0, DT);
        let control = CarControl {
            throttle: throttle.min(0.6),
            clutch,
            flags: u32::from(k == 0),
            steering: hold_straight(car),
            ..Default::default()
        };
        if k == 300 {
            opening = speed(car);
        }
        car.step(DT, &control, &mut FlatPlane);
        if k >= 300 {
            travel += 0.005 * f64::from(car.corner_travel(2) + car.corner_travel(3));
            for (m, l) in mean_loads.iter_mut().zip(loads(car)) {
                *m += 0.01 * l;
            }
        }
    }
    assert_eq!(car.drive().gear, 1);
    ((speed(car) - opening) / (100.0 * f64::from(DT)), mean_loads, travel)
}

#[test]
fn the_axle_is_one_rigid_piece_on_its_links() {
    let car = build(&spec(level_links(), 1.0));
    let (left, right) = (car.kinematics(2), car.kinematics(3));
    let origin = DVec3::from_array(ORIGIN);
    let rest = car.corner_travel(2);
    for (ql, qr) in [(rest, rest), (0.02, 0.02), (0.14, 0.14), (0.02, 0.12), (0.13, 0.05), (0.0, 0.16)] {
        let (l, r) = (left.at(ql, qr), right.at(qr, ql));
        let across = (l.centre - r.centre).as_dvec3();
        assert!((across.length() - TRACK).abs() < 1e-4, "{ql} {qr}: the wheels stand {} m apart", across.length());
        // No camber or toe of its own: both wheels turn about the line between them.
        for spin in [l.spin_axis, -r.spin_axis] {
            assert!((spin.as_dvec3() - across.normalize()).length() < 1e-4, "{ql} {qr}: {spin} {across}");
        }
        assert!((l.centre.z - r.centre.z - (ql - qr)).abs() < 1e-5);
        // The Panhard rod's joint stands off the line between the wheels as it did at rest (level links do not pitch the
        // axle), and at the rod's length from the body.
        if ql == qr {
            let middle = 0.5 * (l.centre + r.centre).as_dvec3();
            let joint = middle + DVec3::new(-0.1, 0.5, PANHARD - 0.31);
            let rod = (joint - DVec3::new(-0.1, -0.5, PANHARD) - origin).length();
            assert!((rod - 1.0).abs() < 1e-3, "{ql}: the Panhard rod is {rod} m long");
        }
    }
}

#[test]
fn each_wheels_path_follows_both_travels() {
    let mut links = level_links();
    links[0].body[2] = 0.26;
    links[1].body[2] = 0.23;
    links[2].body[1] = 0.08;
    links[3].body[2] = 0.24;
    let car = build(&spec(links, 1.1));
    let h = 1e-3f32;
    for w in [2, 3] {
        let k = car.kinematics(w);
        for (q, o) in [(0.03f32, 0.03f32), (0.10, 0.04), (0.05, 0.13)] {
            let pose = k.at(q, o);
            let own = (k.at(q + h, o), k.at(q - h, o));
            let other = (k.at(q, o + h), k.at(q, o - h));
            let slope = |a: Vec3, b: Vec3| (a - b) / (2.0 * h);
            assert!((slope(own.0.centre, own.1.centre) - pose.j).length() < 1e-2);
            assert!((slope(other.0.centre, other.1.centre) - pose.other.j).length() < 1e-2);
            assert!((slope(own.0.spin_axis, own.1.spin_axis) - pose.spin_rate).length() < 1e-2);
            assert!((slope(other.0.spin_axis, other.1.spin_axis) - pose.other.spin_rate).length() < 1e-2);
            assert!(pose.other.j.z.abs() < 1e-5 && (pose.j.z - 1.0).abs() < 1e-5, "a travel is the wheel's own rise");
        }
    }
}

#[test]
fn it_stands_as_stated_and_still() {
    let mut car = build(&spec(level_links(), 1.0));
    let l = loads(&car);
    let rear = 1200.0 * G * 1.35 / 2.6;
    eprintln!("loads {l:.0?}");
    assert!((l.iter().sum::<f64>() / (1200.0 * G) - 1.0).abs() < 0.005);
    assert!((l[2] - l[3]).abs() < 5.0 && ((l[0] + l[1]) / rear - 1.0).abs() < 0.02);
    for w in [2, 3] {
        assert!((f64::from(car.corner_pose(w).centre.z) - ORIGIN[2] - 0.31).abs() < 0.002, "off its stated ride");
    }
    let before = car.pose().position;
    car.settle(DT, &mut FlatPlane, 4.0);
    let moved = Vec3::from_array(car.pose().position) - Vec3::from_array(before);
    assert!(moved.length() < 0.002, "it crept {moved}");
}

/// A steady sideways force leans the body by `m a (h - axis) / (K_f + K_r - W (h - axis))`, the front's roll centre on the
/// ground (its wheels move straight up) and the rear's at the Panhard rod, and the rear springs give `k b^2 / 2` over their
/// spacing `b`. The wheels of the axle stay square to the road but for the tyres' own squash.
#[test]
fn it_rolls_on_its_springs_spacing_about_the_panhard_rod() {
    for base in [0.8, 1.2] {
        let mut car = build(&spec(level_links(), base));
        let body = f64::from(car.body().mass);
        let height = f64::from(car.pose().to_world(car.sprung_cg())[2]);
        let rest = loads(&car);
        let accel = 0.25 * G;
        push_left(&mut car, accel, 6.0);
        let l = loads(&car);
        let (a, b) = (1.25 / 2.6, 1.35 / 2.6);
        // `cg` is 1.35 m ahead of the rear axle: the front carries `b` of the push.
        let (front, rear) = (b * body * accel, a * body * accel);
        let axis = a * PANHARD;
        let (k_f, k_r) = (0.5 * SPRING * TRACK * TRACK, 0.5 * SPRING * base * base);
        let k_t = |w: usize| 0.5 * tyre_rate(&car, w, rest[w]) * TRACK * TRACK;
        // Per axle the springs in series with the tyres, and the rear's push at its roll centre squashes the tyres alone.
        let series = |k: f64, w: usize| k * k_t(w) / (k + k_t(w));
        let (s_f, s_r) = (series(k_f, 0), series(k_r, 2));
        let geometric = rear * PANHARD;
        let lag = s_r * geometric / k_t(2);
        let arm = height - axis;
        let want = (body * accel * arm + lag) / (s_f + s_r - body * G * arm);
        let got = lean(&car).abs();
        let transfer = 0.5 * (l[2] - l[3]).abs();
        let want_rear = (s_r * want - lag + geometric) / TRACK;
        let want_front = s_f * want / TRACK;
        eprintln!(
            "springs {base} m apart: roll {:.2} deg (theory {:.2}), transfer front {:.0} N ({want_front:.0}), rear {transfer:.0} N ({want_rear:.0})",
            got.to_degrees(),
            want.to_degrees(),
            0.5 * (l[0] - l[1]).abs()
        );
        assert!(front > rear && (got / want - 1.0).abs() < 0.05, "roll {got} against {want}");
        assert!((transfer / want_rear - 1.0).abs() < 0.05, "rear transfer {transfer} against {want_rear}");
        // The axle leans on the road by its tyres' squash, the front wheels with the whole body.
        let to_road = |w: usize| {
            let spin =
                Vec3::from_array(rerbr_car_physics::support::iso_to_body(car.corner_pose(w).spin_axis).to_array());
            f64::from(car.pose().rotate(spin.to_array())[2]).asin().abs()
        };
        let squash = transfer * 2.0 / (tyre_rate(&car, 2, rest[2]) * TRACK);
        assert!((to_road(2) - squash).abs() < 0.0015, "the axle leans {} against {squash}", to_road(2));
        assert!((to_road(0) - got).abs() < 1e-3);
    }
}

/// The propeller shaft turns the axle against the body: the left rear wheel gains what the right loses, the shaft's torque
/// less what the rear springs hold of it, `T / t / (1 + K_r / K_f + K_r / K_t)` per wheel (Gillespie 2.3), in series with
/// the tyres. On swing axles or struts the final drive is on the body and the wheels feel nothing.
#[test]
fn the_propeller_shaft_presses_the_left_wheel_down() {
    let base = 1.0;
    let mut car = build(&spec(level_links(), base));
    let rest = loads(&car);
    let (accel, l, _) = accelerate(&mut car);
    let wheel_inertia: f64 = (0..4).map(|w| f64::from(car.corner(w).wheel_inertia)).sum();
    // The torque at the wheels moves the car and spins all four up, through a final drive of 4.
    let radius = f64::from(car.rolling_radius(2));
    let shaft = (f64::from(car.total_mass()) * radius + wheel_inertia / radius) * accel / 4.0;
    let (k_f, k_r) = (0.5 * SPRING * TRACK * TRACK, 0.5 * SPRING * base * base);
    let k_t = |w: usize| 0.5 * tyre_rate(&car, w, l[w]) * TRACK * TRACK;
    let k_f = k_f * k_t(0) / (k_f + k_t(0));
    let want = shaft / TRACK / (1.0 + k_r / k_f + k_r / k_t(2));
    let got = 0.5 * (l[2] - l[3]);
    eprintln!("{:.2} g, shaft {shaft:.0} N m: {got:.0} N from right to left (theory {want:.0})", accel / G);
    assert!(accel > 2.0 && (got / want - 1.0).abs() < 0.08, "{got} N against {want} N");
    assert!((0.5 * (rest[2] - rest[3])).abs() < 5.0);

    let mut independent = spec(level_links(), base);
    independent.axle_geometry[1] = Default::default();
    let options = BuildOptions { engine: "curve".into(), ..Default::default() };
    let mut car = rerbr_car_physics::build_with(&independent, options).unwrap();
    car.place(placed_pose(&car));
    car.settle(DT, &mut FlatPlane, 4.0);
    let (_, l, _) = accelerate(&mut car);
    assert!((l[2] - l[3]).abs() < 20.0, "independent wheels: {l:?}");
}

/// Links whose lines meet on the line from the rear contact point at a slope of `h / L` carry the whole load transfer of an
/// acceleration: the rear springs neither squat nor rise. Level ones leave it to the springs (Gillespie 7).
#[test]
fn links_at_the_anti_squat_line_hold_the_tail_up() {
    let travel = |links: Vec<AxleLink>| {
        let mut car = build(&spec(links, 1.0));
        let rest = 0.5 * f64::from(car.corner_travel(2) + car.corner_travel(3));
        let height = f64::from(car.pose().to_world(car.sprung_cg())[2]);
        let (accel, _, travel) = accelerate(&mut car);
        // The load the axles exchange: the body's and the hubs' inertia over the road, and the wheels' spin-up.
        let spin_up: f64 = (0..4).map(|w| f64::from(car.corner(w).wheel_inertia)).sum::<f64>() / 0.31;
        let moment = f64::from(car.body().mass) * height + 4.0 * HUB * 0.31 + spin_up;
        (accel, travel - rest, height, moment * accel / 2.6)
    };
    let (accel, squat, height, transfer) = travel(level_links());
    let want = transfer / (2.0 * SPRING);
    eprintln!("level links: {:.1} mm of squat at {:.2} g (theory {:.1})", squat * 1e3, accel / G, want * 1e3);
    assert!((squat / want - 1.0).abs() < 0.1, "{squat} m against {want} m");
    // The links meet 1.5 m ahead of the axle on the line.
    let meet = 1.5 * height / 2.6;
    let mut links = level_links();
    for link in &mut links[..3] {
        link.body[2] += (meet - link.axle[2]) * LINK / 1.5;
    }
    let (accel, held, ..) = travel(links);
    eprintln!("links on the line: {:.1} mm at {:.2} g", held * 1e3, accel / G);
    assert!(held.abs() < 0.12 * squat, "{held} m of squat, {squat} m with level links");
}

/// Thrown up leaning and turning, its springs let go and its axle swinging on its rod, the whole car's centre of gravity
/// flies on a parabola: what the axle takes sideways the body gives.
#[test]
fn in_the_air_the_axle_and_the_body_trade_momentum() {
    let mut links = level_links();
    links[3].body[2] += 0.12;
    let mut car = build(&spec(links, 1.0));
    let mut pose = placed_pose(&car);
    pose.position[2] += 5.0;
    car.place(pose);
    let [mass, hub] = [car.total_mass(), HUB as f32];
    let centre = |car: &Car| {
        let body = Vec3::from_array(car.pose().to_world(car.sprung_cg())) * car.body().mass;
        let hubs = car.wheels().map(|w| Vec3::from_array(car.pose().to_world(w.pose.anchor)) * hub);
        ((body + hubs.iter().sum::<Vec3>()) / mass).as_dvec3()
    };
    // The first step hangs the wheels from the placed car.
    car.step(DT, &CarControl::default(), &mut FlatPlane);
    // One wheel's end is thrown up: the impulse turns the body and leaves the axle behind.
    let at = car.pose().to_world([0.7, 0.0, 0.3]);
    car.apply_impulse(at, [900.0, 300.0, 1500.0]);
    let mut path = vec![centre(&car)];
    let mut swing = 0.0f32;
    for _ in 0..80 {
        car.step(DT, &CarControl::default(), &mut FlatPlane);
        path.push(centre(&car));
        swing = swing.max((car.corner_travel(2) - car.corner_travel(3)).abs());
    }
    assert!(swing > 0.02, "the axle barely swung: {swing} m");
    // The throw takes a few steps to reach the hubs, on any suspension.
    let (dt, from) = (f64::from(DT), 10);
    let opening = (path[from + 1] - path[from]) / dt;
    for (k, at) in path.iter().enumerate().skip(from) {
        let t = (k - from) as f64 * dt;
        let off = *at - (path[from] + opening * t - DVec3::Z * (0.5 * G * t * (t - dt)));
        assert!(off.length() < 5e-4, "after {t:.2} s it is {off} m off");
    }
}

#[test]
fn an_axle_its_links_do_not_hold_is_named() {
    let built = |links: Vec<AxleLink>| {
        let options = BuildOptions { engine: "curve".into(), ..Default::default() };
        rerbr_car_physics::build_with(&spec(links, 1.0), options).unwrap().unlike_stated().to_vec()
    };
    let mut loose = level_links();
    loose.pop();
    assert_eq!(
        built(loose),
        ["the rear suspension is a live axle (its links leave it free to move): its wheels move straight up and down"]
    );
    // A Panhard rod shorter than the axle's travel.
    let mut short = level_links();
    short[3].body[1] = 0.42;
    let named = built(short);
    assert!(named.len() == 1 && named[0].contains("(its links bind over its travel"), "{named:?}");
    // A fifth link that fights the others: soft bushes give so far, not this far.
    let fifth = |height: f64| {
        let mut links = level_links();
        links.push(AxleLink { body: [LINK, 0.2, height], axle: [0.0, 0.2, 0.42] });
        built(links)
    };
    assert!(fifth(0.43).is_empty());
    let named = fifth(1.0);
    assert!(named.len() == 1 && named[0].contains("(its links bind over its travel, "), "{named:?}");
    // A steered one is not modelled.
    let mut front = spec(level_links(), 1.0);
    front.axle_geometry[0] = front.axle_geometry[1].clone();
    let named = rerbr_car_physics::build(&front).unwrap().unlike_stated().to_vec();
    assert_eq!(named, ["the front suspension is a live axle (not modelled): its wheels move straight up and down"]);
}
