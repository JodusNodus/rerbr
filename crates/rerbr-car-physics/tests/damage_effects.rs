//! What damaged parts do to the physical car: each [`Effects`] field changes the car as
//! the part's damage should, and no effects leave it as built, to the bit.

use glam::Vec3;
use rbr_car_spec::car::Car as SpecCar;
use rbr_car_spec::parts::DiffKind;
use rerbr_car_contract::worlds::Flat;
use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WheelObstacle, WorldQuery};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::{catalogue, suspension, BuildOptions, Car, Effects};
use rerbr_contacts::slope;

use crate::common;
use crate::validation_support;

/// The live game's step.
const DT: f32 = 1.0 / 720.0;
const FREE: CarControl =
    CarControl { throttle: 0.0, brake: 0.0, handbrake: 0.0, clutch: 0.0, steering: 0.0, flags: 0, gear: None, aux: 0 };
/// The gear key's flags: up, down, select `gear`.
const UP: u32 = 0x01;

fn run(car: &mut Car, seconds: f32, control: CarControl) {
    for _ in 0..(seconds / DT).round() as usize {
        car.step(DT, &control, &mut FlatPlane);
    }
}

/// A car settled on the plane and rolling at `ms` m/s in gear `gear` (0 neutral), its wheels up to speed.
fn rolling(mut car: Car, ms: f32, gear: u32) -> Car {
    car.settle(DT, &mut FlatPlane, 1.5);
    let mut pose = placed_pose(&car);
    pose.velocity = [0.0, -ms, 0.0];
    car.place(pose);
    run(&mut car, DT, CarControl { flags: 0x04, gear: Some(gear), ..FREE });
    run(&mut car, 1.0, FREE);
    car
}

fn settled(mut car: Car) -> Car {
    car.settle(DT, &mut FlatPlane, 1.5);
    car
}

fn spec_with(f: impl Fn(&mut SpecCar)) -> SpecCar {
    let mut spec = common::synthetic();
    f(&mut spec);
    spec
}

fn build(spec: &SpecCar) -> Car {
    rerbr_car_physics::build_with(
        spec,
        rerbr_car_physics::BuildOptions { engine: "curve".into(), ..Default::default() },
    )
    .expect("builds")
}

fn forces(car: &Car) -> [f32; 4] {
    let w = car.wheels();
    std::array::from_fn(|i| w[i].longitudinal_force)
}

fn spins(car: &Car) -> [f32; 4] {
    let w = car.wheels();
    std::array::from_fn(|i| w[i].spin)
}

// The strut parts: the Golf's front has the sourced points.

fn golf() -> Car {
    validation_support::golf()
}

fn camber_deg(car: &Car, w: usize) -> f64 {
    -f64::from(car.kinematics(w).at(0.0, 0.0).spin_axis.z).asin().to_degrees()
}

fn toe_in_deg(car: &Car, w: usize) -> f64 {
    let s = car.kinematics(w).at(0.0, 0.0).spin_axis;
    f64::from(s.x).atan2(f64::from(s.y.abs())).to_degrees()
}

#[test]
fn a_top_mount_hit_changes_the_camber_of_its_wheel_and_nothing_else_and_repairs() {
    if validation_support::no_car() {
        return;
    }
    let mut car = golf();
    let (c0, c1, toe0) = (camber_deg(&car, 0), camber_deg(&car, 1), toe_in_deg(&car, 0));
    let mut fx = Effects::NONE;
    fx.top_mount[0] = [0.0, 1.0];
    car.set_damage_effects(fx).expect("the strut builds with its top mount moved");
    // The left front's top moved 5 cm inboard: its top leans in by a good few degrees (more negative camber).
    let d = camber_deg(&car, 0) - c0;
    eprintln!("top mount side 1: camber {c0:.2} -> {:.2} deg", c0 + d);
    assert!(d < -2.0 && d > -10.0, "camber moved {d} deg");
    assert!((camber_deg(&car, 1) - c1).abs() < 1e-9, "the other front wheel's camber moved");
    assert!((toe_in_deg(&car, 0) - toe0).abs() < 1.5, "the toe moved {} deg", toe_in_deg(&car, 0) - toe0);
    // Half the damage, half the move, about (the linkage is smooth).
    let mut half = Effects::NONE;
    half.top_mount[0] = [0.0, 0.5];
    car.set_damage_effects(half).unwrap();
    let h = camber_deg(&car, 0) - c0;
    assert!((h / d - 0.5).abs() < 0.1, "half the damage moved {h} of {d}");
    // The up axis lifts the top mount: the wheel sits higher in the body at the same strut length.
    let mut up = Effects::NONE;
    up.top_mount[0] = [1.0, 0.0];
    let z0 = golf().kinematics(0).at(0.0, 0.0).centre.z;
    car.set_damage_effects(up).unwrap();
    eprintln!("top mount up 1: the wheel centre {:.3} m higher", car.kinematics(0).at(0.0, 0.0).centre.z - z0);
    assert!(car.kinematics(0).at(0.0, 0.0).centre.z > z0 + 0.02, "{}", car.kinematics(0).at(0.0, 0.0).centre.z - z0);
    // Repaired: the table is as built.
    car.set_damage_effects(Effects::NONE).unwrap();
    assert_eq!(camber_deg(&car, 0), c0);
    assert_eq!(car.kinematics(0).at(0.01, 0.002), golf().kinematics(0).at(0.01, 0.002));
}

#[test]
fn a_steering_rod_hit_toes_its_wheel() {
    if validation_support::no_car() {
        return;
    }
    let mut car = golf();
    let (toe0, other) = (toe_in_deg(&car, 0), toe_in_deg(&car, 1));
    let mut fx = Effects::NONE;
    fx.steering_rod[0] = 1.0;
    car.set_damage_effects(fx).expect("the strut builds with its rod shortened");
    let d = toe_in_deg(&car, 0) - toe0;
    eprintln!("steering rod 1: toe-in {toe0:.2} -> {:.2} deg", toe0 + d);
    assert!(d.abs() > 1.0 && d.abs() < 15.0, "toe moved {d} deg");
    assert!((toe_in_deg(&car, 1) - other).abs() < 1e-9);
    // The sign of a rack steer follows the table's own sign: the wheel still steers the same way.
    let steer = |car: &Car| car.kinematics(0).steer_angle(0.02) - car.kinematics(0).steer_angle(-0.02);
    assert!(steer(&car) * steer(&golf()) > 0.0);
    car.set_damage_effects(Effects::NONE).unwrap();
    assert_eq!(toe_in_deg(&car, 0), toe0);
}

#[test]
fn a_bent_control_arm_sets_its_wheel_back_and_a_broken_one_folds_it_and_rubs() {
    if validation_support::no_car() {
        return;
    }
    let mut car = golf();
    let at = |car: &Car, w: usize| car.kinematics(w).at(0.0, 0.0);
    let (whole, other) = (at(&car, 0), at(&car, 1));
    let mut fx = Effects::NONE;
    fx.control_arm[0] = 0.5;
    car.set_damage_effects(fx).expect("the strut builds with its arm bent");
    let back = whole.centre.x - at(&car, 0).centre.x;
    eprintln!("arm 0.5: {back:.3} m back, camber {:.1}, toe-in {:.1}", camber_deg(&car, 0), toe_in_deg(&car, 0));
    assert!(back > 0.015 && back < 0.045, "{back} m back");
    assert_eq!(at(&car, 1), other);
    fx.control_arm[0] = 1.0;
    car.set_damage_effects(fx).unwrap();
    let (camber, toe) = (camber_deg(&car, 0), toe_in_deg(&car, 0));
    fx.control_arm[0] = 0.999;
    car.set_damage_effects(fx).unwrap();
    let (bent_camber, bent_toe) = (camber_deg(&car, 0), toe_in_deg(&car, 0));
    eprintln!("arm bent: camber {bent_camber:.1}, toe-in {bent_toe:.1}; broken: {camber:.1}, {toe:.1}");
    assert!(toe < bent_toe - 10.0 && camber < bent_camber - 8.0);
    fx.control_arm[0] = 1.0;
    // Its wheel rubs in the arch and slows the rolling car.
    let mut car = rolling(golf(), 10.0, 0);
    let mut lost = |fx: Effects| {
        car.set_damage_effects(fx).unwrap();
        let before = car.pose().speed();
        run(&mut car, 0.5, FREE);
        before - car.pose().speed()
    };
    let (whole_lost, broken_lost) = (lost(Effects::NONE), lost(fx));
    eprintln!("half a second from 10 m/s: whole {whole_lost:.2} m/s lost, broken {broken_lost:.2}");
    assert!(broken_lost > whole_lost + 0.3 && broken_lost < 2.0);
    car.set_damage_effects(Effects::NONE).unwrap();
    assert_eq!(at(&car, 0), whole);
}

#[test]
fn an_edge_lifts_the_wheel_it_meets_and_bends_the_arm_only_past_its_strength() {
    if validation_support::no_car() {
        return;
    }
    // A step across the left front's way at 5 cm (the ground itself stays flat: the wheel comes down past it).
    let hit = |ms: f32, height: f32| {
        // The catalogue's tyre on its rim, as the game's cars have.
        let tyres = catalogue::boxes(&catalogue::sized(&validation_support::golf_spec(), 0, "tarmac", None).unwrap());
        let mut car = rolling(validation_support::golf_with(BuildOptions { tyres, ..Default::default() }), ms, 0);
        let start = car.wheel_discs()[0];
        let y = start.centre[1] - 0.5;
        let edge = |x: f32, z: f32| [x, y, z];
        let (a, b) = (start.centre[0], start.centre[0] + 0.01);
        let (mut bend, mut lift, mut pull) = (0.0f32, 0.0f32, 0.0f32);
        let v0 = car.pose().speed();
        for _ in 0..(1.0 / ms / DT) as usize {
            car.set_wheel_obstacles([(0, WheelObstacle::Tread([edge(a, 0.0), edge(b, height)]))]);
            let before = car.pose().speed();
            car.step(DT, &FREE, &mut FlatPlane);
            pull = pull.max((before - car.pose().speed()) / DT * car.body().mass);
            bend += car.arm_bend()[0];
            lift = lift.max(car.wheel_discs()[0].centre[2] - start.centre[2]);
        }
        eprintln!(
            "{ms} m/s over {height} m: lift {lift:.3} bend {bend:.3} lost {:.2} pull {pull:.0} N",
            v0 - car.pose().speed()
        );
        (bend, lift, v0 - car.pose().speed())
    };
    let (bend, lift, lost) = hit(4.0, 0.05);
    assert!(bend == 0.0 && lift > 0.02 && lost > 0.05 && lost < 1.0, "{bend} {lift} {lost}");
    let (bend, lift, lost) = hit(15.0, 0.18);
    assert!(bend > 0.05 && lift > 0.05 && lost > 0.5, "{bend} {lift} {lost}");
}

#[test]
fn a_wheel_brushing_a_wall_slides_along_it_and_does_not_climb() {
    if validation_support::no_car() {
        return;
    }
    // The wall's plane, 1 m high, turned `deg` into the way of the left front wheel; nothing else of the car meets it.
    for (ms, deg) in [(8.0f32, 4.0f32), (16.0, 8.0), (20.0, 12.0)] {
        let mut car = rolling(golf(), ms, 0);
        let start = car.wheel_discs()[0];
        let (s, c) = deg.to_radians().sin_cos();
        let (along, off) = ([-s, -c], [-c, s]);
        let ahead = [start.centre[0] + 0.2, start.centre[1]];
        let at = |d: f32, z: f32| [ahead[0] + along[0] * d, ahead[1] + along[1] * d, z];
        let tris = [[at(-5.0, 0.0), at(60.0, 1.0), at(60.0, 0.0)], [at(-5.0, 0.0), at(-5.0, 1.0), at(60.0, 1.0)]];
        let wall: Vec<_> = tris.iter().map(|t| rerbr_contacts::wheel::face(t).unwrap()).collect();
        let speed = |car: &Car| {
            let v = car.pose().velocity;
            (v[0] * along[0] + v[1] * along[1], v[0] * off[0] + v[1] * off[1])
        };
        let (before, mut held, mut touched) = (speed(&car), [const { Vec::new() }; 4], 0);
        let (mut tilt, mut lift) = (1.0f32, 0.0f32);
        for _ in 0..(1.0 / DT) as usize {
            for (disc, held) in car.wheel_discs().iter().zip(&mut held) {
                *held = rerbr_contacts::wheel::against(disc, DT, held, &wall, &Default::default());
            }
            touched += usize::from(!held[0].is_empty());
            car.set_wheel_obstacles(held.iter().enumerate().flat_map(|(i, w)| w.iter().map(move |&(_, o)| (i, o))));
            car.step(DT, &FREE, &mut FlatPlane);
            tilt = tilt.min(car.pose().rotate([0.0, 0.0, 1.0])[2]);
            lift = lift.max(car.wheel_discs()[0].centre[2] - start.centre[2]);
        }
        let (after, lean) = (speed(&car), tilt.min(1.0).acos().to_degrees());
        eprintln!(
            "{ms} m/s at {deg} deg: {before:?} -> {after:?}, touched {touched} steps, lean {lean:.1}, lift {lift:.3}"
        );
        assert!(before.1 < 0.0 && after.1.abs() < 0.1, "{ms} {deg}: {before:?} {after:?}");
        assert!(lean < 5.0 && lift < 0.07, "{ms} {deg}: lean {lean} lift {lift}");
        // It takes its friction, on the hit and on the front wheels steering into it, not the car's way.
        assert!(before.0 - after.0 < 1.5 - 1.2 * before.1, "{ms} {deg}: {before:?} {after:?}");
    }
}

/// Level ground with a kerb across the way whose face leans: from `y` on it goes to the height `h` at `deg`, up or down.
struct SlopedKerb {
    faces: Vec<slope::Face>,
}

impl SlopedKerb {
    fn new(y: f32, deg: f32, h: f32) -> SlopedKerb {
        let line = [(500.0, 0.0), (y, 0.0), (y - h.abs() / deg.to_radians().tan(), h), (-500.0, h)];
        let at = |x: f32, (y, z): (f32, f32)| [x, y, z];
        let quads = line.windows(2).map(|w| [at(-9.0, w[0]), at(9.0, w[0]), at(9.0, w[1]), at(-9.0, w[1])]);
        let tris = quads.flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]]);
        SlopedKerb { faces: tris.filter_map(|t| slope::Face::of(&t)).collect() }
    }
}

impl WorldQuery for SlopedKerb {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let (from, dir) = (Vec3::from_array(from), Vec3::from_array(dir));
        let hits = self.faces.iter().filter_map(|f| {
            let t = f.normal.dot(f.corners[0] - from) / f.normal.dot(dir);
            let (at, y) = (from + dir * t, f.corners.map(|c| c.y));
            let on = at.y <= y.into_iter().fold(f32::MIN, f32::max) && at.y >= y.into_iter().fold(f32::MAX, f32::min);
            (on && (0.0..=len).contains(&t) && f.normal.dot(dir) < 0.0).then_some((t, at, f.normal))
        });
        let (_, at, normal) = hits.min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(GroundHit { normal: normal.to_array(), ..GroundHit::flat(at.to_array(), Flat::TARMAC.tag) })
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
}

#[test]
fn a_sloped_kerb_hits_no_harder_than_an_upright_one_and_gives_the_car_no_energy() {
    if validation_support::no_car() {
        return;
    }
    // The front wheels over it, coasting: the most the car is pushed by, kN, and the most energy it has over the start's, kJ.
    let over = |ms: f32, deg: f32, h: f32| {
        let mut car = rolling(golf(), ms, 0);
        let front = car.wheel_discs()[0];
        let mut world = SlopedKerb::new(front.centre[1] - 0.5, deg, h);
        let ground = |f: &slope::Face, car: &Car| {
            f.normal.dot(Vec3::from_array(car.pose().rotate([0.0, 0.0, 1.0]))) >= suspension::MIN_GROUND_COS
        };
        // The body's and the hubs' momentum, and their energy with the wheels' spin.
        let motion = |car: &Car| {
            let (pose, body) = (car.pose(), car.body().mass);
            let v = Vec3::from_array(pose.velocity);
            let mut sum = (v * body, body * (0.5 * v.length_squared() + 9.81 * pose.position[2]));
            for (i, disc) in car.wheel_discs().iter().enumerate() {
                let (c, v) = (car.corner(i), Vec3::from_array(disc.velocity));
                sum.0 += v * c.unsprung_mass;
                sum.1 += c.unsprung_mass * (0.5 * v.length_squared() + 9.81 * disc.centre[2]);
                sum.1 += 0.5 * c.wheel_inertia * car.wheels()[i].spin.powi(2);
            }
            sum
        };
        let (mut before, start) = motion(&car);
        let (mut peak, mut gain, mut held) = (0.0f32, 0.0f32, [const { Vec::new() }; 4]);
        for _ in 0..(1.6 / ms / DT) as usize {
            let (flat, steep): (Vec<&slope::Face>, Vec<&slope::Face>) =
                world.faces.iter().partition(|f| ground(f, &car));
            let steep: Vec<_> =
                steep.iter().filter_map(|f| rerbr_contacts::wheel::face(&f.corners.map(|c| c.to_array()))).collect();
            let mut found = Vec::new();
            for (i, disc) in car.wheel_discs().iter().enumerate() {
                held[i] = rerbr_contacts::wheel::against(disc, DT, &held[i], &steep, &Default::default());
                found.extend(held[i].iter().map(|&(_, o)| (i, o)));
                if slope::broken(disc, DT, flat.iter().copied()) {
                    let Some(hit) = car.ground_under(i, &world) else { continue };
                    let plane = (Vec3::from_array(hit.point), Vec3::from_array(hit.normal));
                    let parts = slope::under(disc, DT, plane, flat.iter().copied());
                    found.extend(parts.into_iter().map(|o| (i, o)));
                }
            }
            car.set_wheel_obstacles(found);
            car.step(DT, &FREE, &mut world);
            let (now, energy) = motion(&car);
            peak = peak.max((now - before).length() / DT / 1e3);
            gain = gain.max((energy - start) / 1e3);
            before = now;
        }
        eprintln!("{ms} m/s, {deg} deg, {h} m: {peak:.1} kN, {gain:.2} kJ");
        (peak, gain)
    };
    let upright = over(8.0, 89.0, 0.1).0;
    let mut last = 0.0;
    for deg in [20.0, 30.0, 45.0, 55.0, 59.0, 61.0] {
        let peak = over(8.0, deg, 0.1).0;
        assert!(peak > last - 1.0 && peak < 1.05 * upright, "{deg}: {peak} kN after {last}, upright {upright}");
        last = peak;
    }
    for deg in [30.0, 45.0, 59.0] {
        assert!(over(3.0, deg, -0.1).1 < 0.3, "{deg} down");
    }
}

#[test]
fn an_edge_against_a_front_wheel_kicks_the_steering_to_its_side_while_it_touches() {
    if validation_support::no_car() {
        return;
    }
    // A 5 cm edge across one wheel's way at 4 m/s: the most it turns the steering wheel each way, N m at the rim.
    let kick = |wheel: usize| {
        let mut car = rolling(golf(), 4.0, 0);
        let y = car.wheel_discs()[wheel].centre[1] - 0.5;
        let (mut left, mut right) = (0.0f32, 0.0f32);
        for _ in 0..(1.0 / 4.0 / DT) as usize {
            let x = car.wheel_discs()[wheel].centre[0];
            car.set_wheel_obstacles([(wheel, WheelObstacle::Tread([[x - 0.09, y, 0.05], [x + 0.09, y, 0.05]]))]);
            car.step(DT, &FREE, &mut FlatPlane);
            let parts = car.steer_parts();
            assert_eq!(car.steering().steering_torque, parts.into_iter().flatten().sum::<f32>());
            let push = parts.iter().map(|p| p[4]).sum::<f32>() / std::f32::consts::TAU;
            (left, right) = (left.min(push), right.max(push));
        }
        // Past the edge nothing pushes.
        run(&mut car, DT, FREE);
        assert_eq!(car.steer_parts().map(|p| p[4]), [0.0; 2]);
        eprintln!("wheel {wheel}: {left:.1} to {right:.1} N m");
        (left, right)
    };
    let (left, right) = (kick(0), kick(1));
    assert!(left.0 < -5.0 && left.1 < 0.5 * -left.0, "{left:?}");
    assert!(
        (left.0 + right.1).abs() < 0.05 * right.1 && (left.1 + right.0).abs() < 0.05 * right.1,
        "{left:?} {right:?}"
    );
    assert_eq!(kick(2), (0.0, 0.0), "a rear wheel does not steer");
}

#[test]
fn a_bent_trailing_arm_sets_its_wheel_back_and_out_and_the_car_drifts() {
    if validation_support::no_car() {
        return;
    }
    let mut car = golf();
    let at = |car: &Car, w: usize| car.kinematics(w).at(0.0, 0.0);
    let (whole, other, toe) = (at(&car, 2), at(&car, 3), toe_in_deg(&car, 2));
    let mut fx = Effects::NONE;
    fx.control_arm[2] = 0.99;
    car.set_damage_effects(fx).expect("the twist beam's arm bends");
    let (back, out) = (whole.centre.x - at(&car, 2).centre.x, toe - toe_in_deg(&car, 2));
    eprintln!("arm bent: {back:.3} m back, {out:.1} deg out");
    assert!((back - 0.06).abs() < 0.002 && out > 2.0 && out < 10.0, "{back} m, {out} deg");
    assert_eq!(at(&car, 3), other);
    // Rolling free, the wheel turned out pulls the rear, and so the car, round.
    let drift = |fx: Effects| {
        let mut car = rolling(golf(), 15.0, 0);
        car.set_damage_effects(fx).unwrap();
        run(&mut car, 1.5, FREE);
        car.pose().position[0]
    };
    let (straight, bent) = (drift(Effects::NONE), drift(fx));
    eprintln!("1.5 s from 15 m/s: {straight:.2} m across whole, {bent:.2} bent");
    assert!(straight.abs() < 0.1 && bent.abs() > 0.5, "{straight} {bent}");
    fx.control_arm[2] = 1.0;
    fx.top_mount[2] = [1.0; 2];
    fx.steering_rod[2] = 1.0;
    car.set_damage_effects(fx).expect("with everything damaged it still builds");
    car.set_damage_effects(Effects::NONE).unwrap();
    assert_eq!(at(&car, 2), whole);
}

/// A mount's rise told to its own wheel alone would lean both as if one had risen.
#[test]
fn a_twist_beam_s_raised_mounts_set_both_its_wheels() {
    if validation_support::no_car() {
        return;
    }
    let (whole, mut car) = (golf(), golf());
    for raised in [[1.0, 1.0], [1.0, 0.0]] {
        let mut fx = Effects::NONE;
        (fx.top_mount[2][0], fx.top_mount[3][0]) = (raised[0], raised[1]);
        car.set_damage_effects(fx).expect("the twist beam's mounts rise");
        // The mounts' 5 cm as travel of the springs.
        let rise = whole.kinematics(2).at(0.0, 0.0).j.z;
        let [left, right] = raised.map(|share| share * 0.05 / rise);
        for (w, own, other) in [(2, left, right), (3, right, left)] {
            let (is, stands) = (car.kinematics(w).at(0.0, 0.0), whole.kinematics(w).at(own, other));
            let off = (is.spin_axis - stands.spin_axis).length();
            assert!(off < 1e-4, "mounts at {raised:?}, wheel {w}: {:?} against {:?}", is.spin_axis, stands.spin_axis);
        }
    }
}

#[test]
fn a_part_with_no_points_to_move_reports_it_and_the_rest_still_applies() {
    // The synthetic car's corners are straight tables: no strut to rebuild.
    let mut car = build(&common::synthetic());
    let mut fx = Effects::NONE;
    fx.top_mount[0] = [0.0, 1.0];
    fx.front_brake_circuit_gone = true;
    let err = car.set_damage_effects(fx).expect_err("a straight table has no top mount");
    assert!(err.contains("corner 0"), "{err}");
    assert!(car.damage_effects().front_brake_circuit_gone);
}

#[test]
fn a_bent_hub_makes_its_wheel_wobble_as_it_turns() {
    let swing = |hub: f32| {
        let mut car = rolling(build(&common::synthetic()), 20.0, 0);
        let mut fx = Effects::NONE;
        fx.hub[0] = hub;
        car.set_damage_effects(fx).unwrap();
        let mut side = Vec::new();
        for _ in 0..(1.0 / DT) as usize {
            car.step(DT, &FREE, &mut FlatPlane);
            side.push(car.wheels()[0].lateral_force);
        }
        let mean = side.iter().sum::<f32>() / side.len() as f32;
        (side.iter().map(|f| (f - mean).powi(2)).sum::<f32>() / side.len() as f32).sqrt()
    };
    let (whole, bent) = (swing(0.0), swing(1.0));
    assert!(bent > 20.0 * whole.max(1.0), "the lateral force varies {bent} N against {whole}");
}

// The drive.

/// `spec`'s car rolling at 8 m/s in first with `fx` set, then full throttle for `seconds`.
fn pulling(spec: &SpecCar, fx: Effects, seconds: f32) -> Car {
    pulling_at(spec, fx, seconds, 1.0)
}

/// `pulling` at a throttle.
fn pulling_at(spec: &SpecCar, fx: Effects, seconds: f32, throttle: f32) -> Car {
    let mut car = rolling(build(spec), 8.0, 1);
    car.set_damage_effects(fx).unwrap();
    run(&mut car, seconds, CarControl { throttle, ..FREE });
    car
}

#[test]
fn a_wheel_with_its_driveshaft_gone_takes_no_drive_and_past_open_diffs_nothing_does() {
    let whole = pulling(&common::synthetic(), Effects::NONE, 0.5);
    let f = forces(&whole);
    assert!(f.iter().all(|&x| x > 100.0), "undamaged forces {f:?}");
    let mut fx = Effects::NONE;
    fx.driveshaft_gone[0] = true;
    // Three open differentials: the drive spins the stub, and the car rolls.
    let g = forces(&pulling(&common::synthetic(), fx, 0.5));
    assert!((0..4).all(|i| g[i] < 0.1 * f[i]), "forces {g:?} against {f:?}");
    // The centre locked: the front still rolls, the rear takes the car.
    let hurt = pulling(&spec_with(|s| s.driveline.diffs.centre.kind = Some(DiffKind::Locked)), fx, 0.5);
    let g = forces(&hurt);
    assert!(g[0] < 0.1 * f[0] && g[1] < 0.1 * f[1], "front forces {g:?} against {f:?}");
    assert!(g[2] > 0.5 * f[2] && g[3] > 0.5 * f[3], "rear forces {g:?} against {f:?}");
    // The wheel rolls with the car, not spun up by the engine.
    assert!(
        spins(&hurt)[0] < 1.1 * hurt.pose().speed() / 0.31,
        "spin {} at {} m/s",
        spins(&hurt)[0],
        hurt.pose().speed()
    );
}

#[test]
fn a_locked_diff_gives_a_lone_live_wheel_its_axles_drive() {
    let locked = |s: &mut SpecCar| s.driveline.diffs.front.kind = Some(DiffKind::Locked);
    // Part throttle, still the mechanism (the live wheel takes its axle's whole drive through the locked diff): at full
    // throttle the doubled drive spins the wheel, and on a hard class a spinning tyre sits at its sliding level, under
    // the grip it holds at the peak.
    let whole = pulling_at(&spec_with(locked), Effects::NONE, 0.5, 0.4);
    let mut fx = Effects::NONE;
    fx.driveshaft_gone[0] = true;
    let hurt = pulling_at(&spec_with(locked), fx, 0.5, 0.4);
    let (f, g) = (forces(&whole), forces(&hurt));
    assert!(g[0] < 0.1 * f[0], "the gone shaft's wheel is driven: {g:?} against {f:?}");
    assert!(g[1] > 1.2 * f[1], "the live wheel takes no more than its own share: {g:?} against {f:?}");
}

#[test]
fn an_airborne_locked_centre_diff_leaves_a_shaftless_wheel_alone_under_throttle() {
    // Locked centre and front: with the left front's shaft gone the right front stays live (a locking diff
    // gives a lone live wheel its axle's drive), so the live mask is wheels 1, 2, 3 and the centre diff joins
    // the right front to the rear axle. Airborne there is no tyre force to confuse the spins: the shaftless
    // wheel has no torque on it at all, and the locked centre must not drag it through its axle's node.
    let locked = |s: &mut SpecCar| {
        s.driveline.diffs.centre.kind = Some(DiffKind::Locked);
        s.driveline.diffs.front.kind = Some(DiffKind::Locked);
    };
    let mut car = build(&spec_with(locked));
    let mut fx = Effects::NONE;
    fx.driveshaft_gone[0] = true;
    car.set_damage_effects(fx).unwrap();
    let mut pose = placed_pose(&car);
    pose.position[2] += 2.0;
    pose.velocity = [0.0, -8.0, 0.0];
    car.place(pose);
    run(&mut car, DT, CarControl { flags: 0x04, gear: Some(1), ..FREE });
    let (before, engine_before) = (spins(&car), car.drive().engine_speed);
    for _ in 0..(0.4 / DT).round() as usize {
        car.step(DT, &CarControl { throttle: 1.0, ..FREE }, &mut FlatPlane);
        assert!(car.wheels().iter().all(|w| !w.on_ground), "a wheel touched down: {:?}", spins(&car));
    }
    let after = spins(&car);
    eprintln!("airborne spins {before:?} -> {after:?}, engine {} -> {}", engine_before, car.drive().engine_speed);
    // The drive really flowed: the engine revved past where the clutch hands it to the wheels, and the three
    // live wheels spun up. The shaftless wheel kept the spin it had when the throttle opened.
    assert!(car.drive().engine_speed > engine_before + 10.0, "the engine did not rev");
    assert!(
        after[1] > before[1] + 5.0 && after[2] > before[2] + 5.0 && after[3] > before[3] + 5.0,
        "live spins {after:?} against {before:?}"
    );
    assert!((after[0] - before[0]).abs() < 1e-3, "the shaftless wheel was dragged: {} -> {}", before[0], after[0]);
}

fn turning_spin_difference(car: Car) -> f32 {
    let mut car = rolling(car, 12.0, 2);
    run(&mut car, 3.0, CarControl { throttle: 0.35, steering: 0.25, ..FREE });
    let s = spins(&car);
    (s[2] - s[3]).abs()
}

#[test]
fn an_open_differential_lets_its_wheels_differ_in_a_turn_where_a_biasing_one_held_them() {
    let stiff = |s: &mut SpecCar| {
        s.driveline.diffs.rear.kind = Some(DiffKind::TorqueBiasing);
        s.driveline.diffs.rear.preload_torque = Some(5000.0);
        s.driveline.diffs.rear.lock_power = Some(1.0);
        s.driveline.diffs.rear.lock_coast = Some(1.0);
    };
    let held = turning_spin_difference(build(&spec_with(stiff)));
    let mut car = build(&spec_with(stiff));
    let mut fx = Effects::NONE;
    fx.diff_open[2] = true;
    car.set_damage_effects(fx).unwrap();
    let open = turning_spin_difference(car);
    assert!(held < 0.3 * open && open > 1.0, "rear wheel spins differ by {held} held, {open} open");
}

#[test]
fn a_locked_diff_is_not_opened_by_damage() {
    let locked = |s: &mut SpecCar| s.driveline.diffs.rear.kind = Some(DiffKind::Locked);
    let plain = turning_spin_difference(build(&spec_with(locked)));
    let mut car = build(&spec_with(locked));
    let mut fx = Effects::NONE;
    fx.diff_open[2] = true;
    car.set_damage_effects(fx).unwrap();
    assert_eq!(turning_spin_difference(car), plain);
}

#[test]
fn a_worn_clutch_passes_its_fraction_of_the_torque() {
    let peak = |fraction: f32| {
        let mut car = rolling(build(&common::synthetic()), 9.0, 1);
        car.set_damage_effects(Effects { clutch: fraction, ..Effects::NONE }).unwrap();
        let mut peak = 0.0f32;
        for _ in 0..(1.0 / DT) as usize {
            car.step(DT, &CarControl { throttle: 1.0, ..FREE }, &mut FlatPlane);
            peak = peak.max(car.clutch_torque().abs());
        }
        peak
    };
    let (whole, worn) = (peak(1.0), peak(0.3));
    let capacity = rerbr_car_physics::defaults::CLUTCH_CAPACITY_FACTOR * 380.0;
    assert!(worn <= 0.3 * capacity * 1.001, "the worn clutch passed {worn} N m, capacity {}", 0.3 * capacity);
    assert!(whole > 1.5 * worn, "{whole} against {worn}");
}

#[test]
fn a_worn_gearbox_lets_the_gear_drop_out_above_its_limit() {
    let gear_after = |fx: Effects| pulling(&common::synthetic(), fx, 0.5).drive().gear;
    assert_eq!(gear_after(Effects::NONE), 1);
    // 5 % of the band: 500 N m; the launch's crank torque is the engine's 380 at most, so 0.02 (200 N m) drops it.
    assert_eq!(gear_after(Effects { gearbox: 0.2, ..Effects::NONE }), 1);
    assert_eq!(gear_after(Effects { gearbox: 0.02, ..Effects::NONE }), 0);
    assert_eq!(gear_after(Effects { gearbox: 0.0, ..Effects::NONE }), 0);
}

#[test]
fn a_gone_gear_actuator_selects_no_gear() {
    let gear_after = |fx: Effects| {
        let mut car = settled(build(&common::synthetic()));
        car.set_damage_effects(fx).unwrap();
        run(&mut car, DT, CarControl { flags: UP, ..FREE });
        run(&mut car, 0.5, FREE);
        car.drive().gear
    };
    assert_eq!(gear_after(Effects::NONE), 1);
    assert_eq!(gear_after(Effects { gear_actuator_gone: true, ..Effects::NONE }), 0);
}

#[test]
fn a_lost_front_brake_circuit_leaves_the_fronts_rolling_and_the_stop_longer() {
    let stop = |fx: Effects| {
        let mut car = rolling(build(&common::synthetic()), 20.0, 0);
        car.set_damage_effects(fx).unwrap();
        run(&mut car, 0.6, CarControl { brake: 1.0, clutch: 1.0, ..FREE });
        (car.pose().speed(), spins(&car))
    };
    let ((v0, s0), (v1, s1)) = (stop(Effects::NONE), stop(Effects { front_brake_circuit_gone: true, ..Effects::NONE }));
    // With the circuit the fronts brake (and lock or nearly); without it they roll with the car and the rears alone slow it.
    assert!(v1 > v0 + 2.0, "{v1} m/s against {v0} after the same pedal");
    assert!(s1[0] > 0.8 * v1 / 0.31 && s1[1] > 0.8 * v1 / 0.31, "front spins {s1:?} at {v1} m/s");
    assert!(s0[0] < s1[0], "undamaged front spins {s0:?}, without the circuit {s1:?}");
}

#[test]
fn a_gone_starter_does_not_restart_a_stalled_engine() {
    let restarted = |fx: Effects| {
        let mut car = settled(build(&common::synthetic()));
        car.set_damage_effects(fx).unwrap();
        // First in, the wheels held until the engine dies, then the clutch pressed with the brakes on.
        run(&mut car, DT, CarControl { flags: 0x04, gear: Some(1), ..FREE });
        run(&mut car, 0.5, FREE);
        let hold = CarControl { brake: 1.0, handbrake: 1.0, ..FREE };
        run(&mut car, 1.0, hold);
        assert!(car.drive().engine_speed < 1.0, "the engine runs against held wheels");
        run(&mut car, 3.0, CarControl { aux: 1, clutch: 1.0, brake: 1.0, handbrake: 1.0, ..FREE });
        car.drive().engine_speed > 0.5 * car.idle_speed()
    };
    assert!(restarted(Effects::NONE));
    assert!(!restarted(Effects { starter_gone: true, ..Effects::NONE }));
}

/// A drive with pulling, steering, shifting and braking in it.
fn drive_script(car: &mut Car) {
    run(car, DT, CarControl { flags: 0x04, gear: Some(1), ..FREE });
    run(car, 0.3, CarControl { clutch: 0.7, throttle: 0.6, ..FREE });
    run(car, 1.5, CarControl { throttle: 1.0, ..FREE });
    run(car, DT, CarControl { flags: UP, throttle: 1.0, ..FREE });
    run(car, 1.0, CarControl { throttle: 0.5, steering: 0.3, ..FREE });
    run(car, 0.5, CarControl { brake: 0.7, ..FREE });
}

#[test]
fn damage_that_is_none_leaves_the_car_as_built_to_the_bit() {
    if validation_support::no_car() {
        return;
    }
    let drive = |set: Option<Effects>, strut: bool| {
        let mut car = if strut { golf() } else { build(&common::synthetic()) };
        if let Some(fx) = set {
            car.set_damage_effects(fx).unwrap();
        }
        car.settle(DT, &mut FlatPlane, 1.0);
        drive_script(&mut car);
        (car.pose(), car.wheels().map(|w| (w.spin, w.load, w.lateral_force)), car.drive().engine_speed)
    };
    for strut in [false, true] {
        let plain = drive(None, strut);
        assert_eq!(plain, drive(Some(Effects::NONE), strut), "NONE set on a new car");
    }
    // A damage that was set and repaired before the first step gives the car back (the tables as built).
    let mut fx = Effects::NONE;
    fx.top_mount[0] = [0.4, 0.7];
    fx.steering_rod[1] = 0.5;
    fx.clutch = 0.5;
    let mut car = golf();
    car.set_damage_effects(fx).unwrap();
    car.set_damage_effects(Effects::NONE).unwrap();
    car.settle(DT, &mut FlatPlane, 1.0);
    drive_script(&mut car);
    let after = (car.pose(), car.wheels().map(|w| (w.spin, w.load, w.lateral_force)), car.drive().engine_speed);
    assert_eq!(after, drive(None, true), "repaired before the first step");
}

/// The top mount's rule reads of our strut what NGP's step gives it for the same springs, travel and speed, so its limits
/// mean the same: a landing on the bump rubber, whose damping alone passes the limit, wears nothing.
#[test]
fn the_top_mount_s_rule_reads_our_strut_as_ngp_s_step_does() {
    use rbr_physics::spring_damper::StepInput;
    use rbr_physics::spring_damper::{bump_stop, step, Controller, Definition, FadeState, NgpStep, RealValue, State};
    // The Fiesta Rally2's front on gravel, lengths from the rest length.
    let built = build(&common::synthetic());
    let corner = suspension::Corner {
        spring_rate: 29_200.0,
        spring_zero_rel_rest: 0.09,
        helper_span: 0.084,
        helper_rate: 21_900.0,
        bump_damping: 4430.0,
        fast_bump_damping: 3410.0,
        fast_bump_threshold: 0.3,
        rebound_damping: 4770.0,
        fast_rebound_damping: 3000.0,
        fast_rebound_threshold: 0.5,
        bump_stop_rel_rest: -0.18,
        droop_stop_rel_rest: 0.07,
        bump_stop_rate: 280_000.0,
        bump_stop_damping: 21_000.0,
        bump_stop_damping_rebound: 23_000.0,
        ..built.corner(0).clone()
    };
    let real = |value| RealValue { value, ..RealValue::default() };
    let ngp = |q: f32, rate: f32| {
        let c = &corner;
        let (x, velocity) = (-q, -rate);
        let rubber = bump_stop::BumpRubber {
            pos: c.bump_stop_rel_rest,
            stiffness: c.bump_stop_rate,
            damping: c.bump_stop_damping,
        };
        let ratio = c.bump_stop_damping_rebound / c.bump_stop_damping;
        let stop_damp = bump_stop::bump_stop(false, rubber, x, velocity, 0.0, ratio).map_or(0.0, |s| s.damping);
        let definition = Definition {
            bump_stop_pos: real(c.bump_stop_rel_rest),
            droop_stop_pos: real(c.droop_stop_rel_rest),
            spring_free_length: real(c.spring_zero_rel_rest),
            spring_rate: real(c.spring_rate),
            helper_length: real(c.helper_span),
            helper_rate: real(c.helper_rate),
            bump_stop_rate: real(c.bump_stop_rate),
            stop_damp: real(stop_damp),
            hs_break_bump: real(c.fast_bump_threshold),
            hs_break_rebound: real(c.fast_rebound_threshold),
            hs_damp_rebound: real(c.fast_rebound_damping),
            ..Definition::default()
        };
        let mut state = State {
            damp_bump_eff: c.bump_damping,
            damp_rebound_eff: c.rebound_damping,
            hs_damp_bump_eff: c.fast_bump_damping,
            ..State::default()
        };
        let out = step(
            &mut Controller::default(),
            &mut FadeState::default(),
            &definition,
            &mut state,
            StepInput { travel: x, coordinate: x, velocity },
            NgpStep { fade_threshold: f32::MAX, fade_scale: 0.0 },
        );
        velocity * out.damping_coefficient + out.spring_stop_force + out.breakpoint_offset
    };
    for q in (0..29).map(|k| -0.06 + 0.01 * k as f32 + 0.003) {
        for rate in (-40..=40).map(|k| 0.1 * k as f32 + 0.05) {
            let (ours, ngp) = (corner.mount_load(q, rate), ngp(q, rate));
            assert!((ours - ngp).abs() < 0.5, "travel {q} m at {rate} m/s: {ours} N against {ngp}");
        }
    }
    // The limit, NGP's for a car of 1400 kg.
    assert!(corner.element_force(0.2, 3.0) > 2.0 * 32_000.0 && corner.mount_load(0.2, 3.0) < 32_000.0);
}
