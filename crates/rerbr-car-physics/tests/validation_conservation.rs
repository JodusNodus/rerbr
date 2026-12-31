//! The whole car's momentum, turning and energy over drives at the game's step: what the road, the weight and the springs put
//! in against what the body, the hubs and the wheels have (Newton's and Euler's laws). Where `validation_multibody` checks
//! the forces of an instant, this checks that steps of 1/720 s add up to them, over waves, a drop with the landing on the
//! bump stops, and a roll through the air.
//!
//! It checks the mechanics and the stepping, from the car's reads alone; not the tyres' or the springs' forces. It fails
//! without the gyroscopic term, the hubs' share of the body's turn, the wheels' or the crank's reaction, half the Coriolis
//! term, the tyres' aligning moment, the hubs' weight, or with the road's force at the hub.

use crate::common;
use crate::validation_support;

use glam::{DMat3, DQuat, DVec3};
use rbr_car_spec::car::Crank;
use rbr_car_spec::parts::SuspensionKind;
use rbr_car_spec::Layout;
use rerbr_car_contract::worlds::{Empty, Flat};
use rerbr_car_contract::{Bump, CarControl, CarPhysics, GroundHit, Patch, SurfaceRead, WorldQuery};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::{defaults, BuildOptions, Car};

const G: f64 = 9.80665;
const DT: f32 = 1.0 / 720.0;

/// A road along -y: waves of `height` m, and from `edge` m on it lies `drop` m lower.
#[derive(Clone, Copy)]
struct Road {
    height: f64,
    edge: f64,
    drop: f64,
}

const FLAT: Road = Road { height: 0.0, edge: f64::INFINITY, drop: 0.0 };

impl Road {
    fn level(&self, y: f64) -> f64 {
        if -y > self.edge {
            -self.drop
        } else {
            0.0
        }
    }
    /// The waves' height at a place, and its slope along x and y.
    fn waves(&self, x: f64, y: f64) -> (f64, [f64; 2]) {
        let k = std::f64::consts::TAU / 2.5;
        let turn = 0.7 * k * (x + y) + 1.0;
        let across = 0.7 * k * turn.cos();
        (self.height * ((k * y).sin() + turn.sin()), [across, k * (k * y).cos() + across].map(|s| self.height * s))
    }
}

impl WorldQuery for Road {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], _: f32) -> Option<GroundHit> {
        let height = self.level(f64::from(from[1])) as f32;
        Flat { height, ..Flat::TARMAC }.ground(from, dir, f32::INFINITY)
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
    fn bump(&self, hit: &GroundHit, _: &Patch) -> Bump {
        let (height, slope) = self.waves(f64::from(hit.point[0]), f64::from(hit.point[1]));
        Bump { height: height as f32, slope: slope.map(|s| s as f32) }
    }
}

fn vec(v: [f32; 3]) -> DVec3 {
    DVec3::from_array(v.map(f64::from))
}

/// A vector of the car's ISO axes in the contract's body frame.
fn body(v: glam::Vec3) -> DVec3 {
    DVec3::new(f64::from(v.y), -f64::from(v.x), f64::from(v.z))
}

/// The car as bodies: the sprung one and the hubs.
#[derive(Clone, Copy)]
struct Bodies {
    turn: DMat3,
    /// Each one's mass, place and velocity, the sprung body first.
    parts: [(f64, DVec3, DVec3); 5],
    /// The hubs' places in the body, for their next step's rate.
    seats: [DVec3; 4],
    /// The body's own turning and the wheels' about their axles, world.
    omega: DVec3,
    chassis: DVec3,
    axles: [DVec3; 4],
    spins: [f64; 4],
    inertia: [f64; 4],
    /// The crank's turning, N m s.
    crank: DVec3,
    travels: [f64; 4],
}

impl Bodies {
    fn of(car: &Car, last: Option<&Bodies>) -> Bodies {
        let pose = car.pose();
        let turn = DMat3::from_quat(DQuat::from_array(pose.orientation.map(f64::from)).normalize());
        let (origin, rate) = (vec(pose.position), vec(car.body().angular_velocity));
        let omega = turn * rate;
        let at = |p: DVec3| (origin + turn * p, vec(pose.velocity) + omega.cross(turn * p));
        let seats = std::array::from_fn(|i| body(car.corner_pose(i).centre));
        let [roll, pitch, yaw] = car.body().inertia.map(f64::from);
        let mut parts = [(0.0, DVec3::ZERO, DVec3::ZERO); 5];
        let (x, v) = at(vec(car.sprung_cg()));
        parts[0] = (f64::from(car.body().mass), x, v);
        for i in 0..4 {
            let (x, v) = at(seats[i]);
            let moved = last.map_or(DVec3::ZERO, |l| (seats[i] - l.seats[i]) / f64::from(DT));
            parts[1 + i] = (f64::from(car.corner(i).unsprung_mass), x, v + turn * moved);
        }
        Bodies {
            turn,
            parts,
            seats,
            omega,
            chassis: turn * (DVec3::new(pitch, roll, yaw) * rate),
            axles: std::array::from_fn(|i| turn * body(car.corner_pose(i).spin_axis) * f64::from(car.corner(i).side)),
            spins: car.wheels().map(|w| f64::from(w.spin)),
            inertia: std::array::from_fn(|i| f64::from(car.corner(i).wheel_inertia)),
            crank: turn * vec(car.crank_momentum()),
            travels: std::array::from_fn(|i| f64::from(car.corner_travel(i))),
        }
    }

    fn mass(&self) -> f64 {
        self.parts.iter().map(|p| p.0).sum()
    }
    fn momentum(&self) -> DVec3 {
        self.parts.iter().map(|p| p.2 * p.0).sum()
    }
    fn centre(&self) -> DVec3 {
        self.parts.iter().map(|p| p.1 * p.0).sum::<DVec3>() / self.mass()
    }
    /// The turning about the common centre of mass, N m s.
    fn turning(&self) -> DVec3 {
        let (x, v) = (self.centre(), self.momentum() / self.mass());
        let parts: DVec3 = self.parts.iter().map(|p| (p.1 - x).cross(p.2 - v) * p.0).sum();
        let wheels: DVec3 = (0..4).map(|i| self.axles[i] * (self.inertia[i] * self.spins[i])).sum();
        parts + self.chassis + wheels + self.crank
    }
    /// Of moving and of height, J.
    fn energy(&self) -> f64 {
        let parts: f64 = self.parts.iter().map(|p| p.0 * (0.5 * p.2.length_squared() + G * p.1.z)).sum();
        let wheels: f64 = (0..4).map(|i| 0.5 * self.inertia[i] * self.spins[i].powi(2)).sum();
        parts + 0.5 * self.chassis.dot(self.omega) + wheels
    }
}

/// What the road did in the step from `a` to `b`: its force, its moment about the centre of mass and its work.
fn road(car: &Car, road: &Road, a: &Bodies, b: &Bodies) -> (DVec3, DVec3, f64) {
    let (mut force, mut moment, mut work) = (DVec3::ZERO, DVec3::ZERO, 0.0);
    let centre = a.centre();
    for (i, w) in car.wheels().iter().enumerate() {
        if !w.on_ground {
            continue;
        }
        let [x, y] = [0, 1].map(|k| f64::from(car.ground_reads()[i][k]));
        let (height, [along, across]) = road.waves(x, y);
        let normal = DVec3::new(-along, -across, 1.0).normalize();
        let left = b.axles[i];
        let ahead = left.cross(normal).normalize();
        let f = normal * f64::from(w.load)
            + ahead * f64::from(w.longitudinal_force)
            + normal.cross(ahead) * f64::from(w.lateral_force);
        let hub = a.parts[1 + i].1;
        let radius = (hub - DVec3::new(x, y, road.level(y) + height)).dot(normal);
        let (speed, load) = (f64::from(w.contact_forward_speed), f64::from(w.load));
        let rolling = -(0.0095 + 5.184e-7 * speed * speed) * load * f64::from(car.rolling_radius(i));
        let rolling = rolling * (speed / 0.5).clamp(-1.0, 1.0);
        let on_hub = (-normal * radius).cross(f) + normal * f64::from(w.aligning_moment);
        force += f;
        moment += (hub - centre).cross(f) + on_hub + left * rolling;
        // The hub's way, its carrier's turn but about the axle, and the wheel's.
        let v = 0.5 * (a.parts[1 + i].2 + b.parts[1 + i].2);
        let knuckle = a.axles[i].cross(b.axles[i]) / f64::from(DT);
        let carrier = knuckle + left * left.dot(0.5 * (a.omega + b.omega));
        let spin = 0.5 * (a.spins[i] + b.spins[i]);
        let turns = rolling - f64::from(w.longitudinal_force) * f64::from(car.rolling_radius(i));
        work += f.dot(v) + on_hub.dot(carrier) + turns * spin;
    }
    (force, moment, work)
}

/// What the air does to a car that goes sideways in it, at the sprung centre: its force, its moment about the common centre
/// of mass and its work. Its way ahead meets none here.
fn side_wind(car: &Car, a: &Bodies, b: &Bodies) -> (DVec3, DVec3, f64) {
    let left = a.turn * DVec3::X;
    let v = a.parts[0].2.dot(left);
    let [_, length, height] = car.body().shape.half.map(|h| 2.0 * f64::from(h));
    let area = f64::from(defaults::SIDE_CD * defaults::SIDE_FILL) * length * height;
    let force = left * (-0.5 * f64::from(car.air().density()) * area * v * v.abs());
    let moment = (a.parts[0].1 - a.centre()).cross(force);
    (force, moment, force.dot(0.5 * (a.parts[0].2 + b.parts[0].2)))
}

struct Drive {
    name: &'static str,
    road: Road,
    speed: f32,
    seconds: f32,
    control: fn(f32) -> CarControl,
}

fn steer(steering: f32, brake: f32) -> CarControl {
    CarControl { steering, brake, ..Default::default() }
}

const DRIVES: [Drive; 5] = [
    Drive {
        name: "coasting over waves",
        road: Road { height: 0.01, ..FLAT },
        speed: 25.0,
        seconds: 6.0,
        control: |_| steer(0.0, 0.0),
    },
    Drive {
        name: "a slalom over waves",
        road: Road { height: 0.006, ..FLAT },
        speed: 25.0,
        seconds: 5.0,
        control: |t| steer(0.15 * (3.0 * t).sin(), 0.0),
    },
    Drive {
        name: "a full stop in a bend",
        road: Road { height: 0.004, ..FLAT },
        speed: 25.0,
        seconds: 5.0,
        control: |t| steer(0.06, if t > 1.0 { 0.4 } else { 0.0 }),
    },
    Drive {
        name: "off a 1 m drop",
        road: Road { height: 0.0, edge: 30.0, drop: 1.0 },
        speed: 25.0,
        seconds: 4.0,
        control: |_| steer(0.0, 0.0),
    },
    Drive {
        name: "off a 1.5 m drop, steering and braking",
        road: Road { height: 0.0, edge: 30.0, drop: 1.5 },
        speed: 20.0,
        seconds: 4.0,
        control: |t| {
            let held = ((t - 1.4) / 0.1).clamp(0.0, 1.0) - ((t - 2.2) / 0.1).clamp(0.0, 1.0);
            steer(0.3 * held, held)
        },
    },
];

fn plain(mut spec: rbr_car_spec::car::Car) -> Car {
    spec.aero = rbr_car_spec::car::Aero {
        drag_area: Some(1e-6),
        drag_coefficient: None,
        frontal_area: None,
        downforce: Some(rbr_car_spec::Downforce { reference_speed: 40.0, front: 0.0, rear: 0.0 }),
    };
    let options = BuildOptions { engine: "curve".into(), ..Default::default() };
    rerbr_car_physics::build_with(&spec, options).expect("builds")
}

fn cars() -> Vec<(&'static str, rbr_car_spec::car::Car)> {
    let mut cars = vec![("synthetic", common::synthetic())];
    if !validation_support::no_car() {
        cars.push(("the checks' car", validation_support::golf_resolved()));
    }
    cars
}

/// The power wheel `i` drags away in neutral, turning at `spin`, W.
fn dragged(spec: &rbr_car_spec::car::Car, i: usize, spin: f64) -> f64 {
    let driven = match spec.driveline.layout {
        Some(Layout::Fwd) => i < 2,
        Some(Layout::Rwd) => i > 1,
        _ => true,
    };
    let [still, rising] = defaults::FINAL_DRIVE_DRAG.map(f64::from);
    let axle = if driven { 0.5 * (still + rising * spin.abs()) } else { 0.0 };
    (f64::from(defaults::WHEEL_DRAG) + axle) * spin.abs()
}

#[test]
fn a_drive_adds_up() {
    for (name, spec) in cars() {
        for drive in &DRIVES {
            let mut car = plain(spec.clone());
            let mut world = drive.road;
            let mut pose = placed_pose(&car);
            pose.velocity = pose.forward().map(|f| drive.speed * f);
            car.place(pose);
            for _ in 0..(0.5 / DT) as usize {
                car.step(DT, &(drive.control)(0.0), &mut world);
            }
            let first = Bodies::of(&car, None);
            car.step(DT, &(drive.control)(0.0), &mut world);
            let mut now = Bodies::of(&car, Some(&first));
            let start = now;
            let dt = f64::from(DT);
            let (mut force, mut moment, mut work) = (DVec3::ZERO, DVec3::ZERO, 0.0);
            // What a hub that stops within a step seems to have too much of is gone a step later: the least of a few counts.
            let (mut lately, mut worst, mut most) = ([[0.0f64; 3]; 8], [0.0f64; 3], [0.0f64; 3]);
            let mut through = 0.0;
            for step in 0..(drive.seconds / DT) as usize {
                let last = now;
                car.step(DT, &(drive.control)(step as f32 * DT), &mut world);
                now = Bodies::of(&car, Some(&last));
                let (road, wind) = (road(&car, &world, &last, &now), side_wind(&car, &last, &now));
                force += (road.0 + wind.0 - DVec3::Z * now.mass() * G) * dt;
                moment += (road.1 + wind.1) * dt;
                let (loads, struts) = (car.wheel_loads(), car.struts());
                let pushed: f64 = (0..4)
                    .map(|i| f64::from(loads[i].strut + struts[i].rollbar) * (now.travels[i] - last.travels[i]))
                    .sum();
                let braked: f64 = car.brake_work().expect("measured").iter().map(|w| f64::from(*w)).sum();
                let dragged: f64 = (0..4).map(|i| dragged(&spec, i, f64::from(car.wheels()[i].spin)) * dt).sum();
                work += (road.2 + wind.2) * dt - pushed - braked - dragged;
                through += (road.2 * dt).abs() + pushed.abs() + braked;
                let gained = [
                    (now.momentum() - start.momentum(), force),
                    (now.turning() - start.turning(), moment),
                    (DVec3::Z * (now.energy() - start.energy()), DVec3::Z * work),
                ];
                lately[step % 8] = gained.map(|(has, given)| (has - given).length());
                let stays: [f64; 3] = std::array::from_fn(|k| lately.iter().map(|l| l[k]).fold(f64::MAX, f64::min));
                worst = std::array::from_fn(|k| worst[k].max(stays[k]));
                most = std::array::from_fn(|k| most[k].max(gained[k].0.length()));
            }
            let end = (now.energy() - start.energy()) - work;
            let what = format!("{name}, {}", drive.name);
            eprintln!(
                "{what}: momentum {:.1} N s off of {:.0}, turning {:.1} N m s of {:.0}, energy {:.0} J of {through:.0} through it, {end:.0} at the end",
                worst[0], most[0], worst[1], most[1], worst[2]
            );
            assert!(worst[0] < 10.0 + 0.002 * most[0], "{what}: its momentum is {} N s off", worst[0]);
            assert!(worst[1] < 15.0 + 0.01 * most[1], "{what}: its turning is {} N m s off", worst[1]);
            // The travel stops take some that no spring shows; nothing gives any.
            assert!(end < 0.008 * through && worst[2] < 0.016 * through, "{what}: its energy is {} J off", worst[2]);
        }
    }
}

#[test]
fn a_car_rolling_through_the_air_keeps_its_turning() {
    for (name, spec) in cars() {
        for (turns, spin) in [([0.0, 6.0, 0.0], 0.0), ([2.0, 5.0, 1.5], 0.0), ([1.0, 3.0, -4.0], 80.0)] {
            let mut car = plain(spec.clone());
            let mut pose = placed_pose(&car);
            pose.velocity = pose.forward().map(|f| spin * 0.3 * f);
            car.place(pose);
            for _ in 0..(1.0 / DT) as usize {
                car.step(DT, &CarControl::default(), &mut Empty);
            }
            // A pair of pushes that turns it and moves it nowhere.
            let inertia = car.body().inertia.map(f64::from);
            let wanted = car.pose();
            let turn = DMat3::from_quat(DQuat::from_array(wanted.orientation.map(f64::from)));
            let moment = turn * (DVec3::new(inertia[1], inertia[0], inertia[2]) * DVec3::from_array(turns));
            let at = vec(car.pose().to_world(car.sprung_cg()));
            for axis in DVec3::AXES {
                let arm = axis.any_orthonormal_vector();
                let push = moment.dot(axis) * axis.cross(arm) * 0.5;
                for side in [1.0, -1.0] {
                    let (p, j) = (at + arm * side, push * side);
                    car.apply_impulse(p.as_vec3().to_array(), j.as_vec3().to_array());
                }
            }
            for _ in 0..(0.03 / DT) as usize {
                car.step(DT, &CarControl::default(), &mut Empty);
            }
            let first = Bodies::of(&car, None);
            car.step(DT, &CarControl::default(), &mut Empty);
            let start = Bodies::of(&car, Some(&first));
            let mut now = start;
            let (mut off, mut energy, mut moment) = (0.0f64, [f64::MAX, f64::MIN], DVec3::ZERO);
            let fall = |b: &Bodies| {
                b.energy() - b.momentum().length_squared() / (2.0 * b.mass()) - b.mass() * G * b.centre().z
            };
            for _ in 0..(2.0 / DT) as usize {
                let last = now;
                car.step(DT, &CarControl::default(), &mut Empty);
                now = Bodies::of(&car, Some(&last));
                moment += side_wind(&car, &last, &now).1 * f64::from(DT);
                off = off.max((now.turning() - start.turning() - moment).length());
                let e = fall(&now);
                energy = [energy[0].min(e), energy[1].max(e)];
            }
            let (whole, own) = (start.turning().length(), fall(&start));
            let [low, high] = energy.map(|e| e - own);
            eprintln!("{name}, {turns:?} rad/s: turning {off:.1} N m s off of {whole:.0}, {own:.0} J from {low:.0} to {high:.0}");
            assert!(off < 0.015 * whole, "{name}, {turns:?} rad/s: its turning is {off} N m s off");
            assert!(high < 0.01 * own, "{name}, {turns:?} rad/s: it gains {high} J");
        }
    }
}

/// The engine speeding up, held back by the wheels, lifted and declutched, stalled by the brakes and started again, in the
/// air and on the road: whichever way the crank lies, what the engine and the wheels take or give, the body gives or takes.
#[test]
fn the_pedals_keep_the_whole_cars_turning() {
    // The road, and one out of reach under the car.
    const DEEP: Road = Road { edge: f64::NEG_INFINITY, drop: 1000.0, ..FLAT };
    let control = |t: f32| CarControl {
        flags: if t == 0.0 { 4 } else { 0 },
        gear: Some(2),
        throttle: if t < 0.6 { 1.0 } else { 0.0 },
        clutch: if (0.8..1.0).contains(&t) || t > 3.2 { 1.0 } else { 0.0 },
        brake: if t > 1.0 { 0.6 } else { 0.0 },
        aux: u32::from(t > 3.2),
        ..Default::default()
    };
    let mut live = crate::validation_multibody::synthetic(SuspensionKind::LiveAxle);
    live.driveline.layout = Some(Layout::Rwd);
    for (name, spec) in cars().into_iter().chain([("a live axle", live)]) {
        for (place, mut world) in [("in the air", DEEP), ("on the road", FLAT)] {
            for crank in [Crank::Across, Crank::AcrossReversed, Crank::Along, Crank::AlongReversed] {
                let mut spec = spec.clone();
                spec.engine.crank = Some(crank);
                let mut car = plain(spec);
                let mut pose = placed_pose(&car);
                pose.velocity = pose.forward().map(|f| 12.0 * f);
                car.place(pose);
                for _ in 0..(0.5 / DT) as usize {
                    car.step(DT, &CarControl::default(), &mut world);
                }
                let first = Bodies::of(&car, None);
                car.step(DT, &control(0.0), &mut world);
                let start = Bodies::of(&car, Some(&first));
                let (mut now, mut moment) = (start, DVec3::ZERO);
                let (mut lately, mut off, mut most) = ([0.0f64; 8], 0.0f64, 0.0f64);
                let mut stalled = false;
                for step in 0..(4.4 / DT) as usize {
                    let last = now;
                    car.step(DT, &control(step as f32 * DT), &mut world);
                    now = Bodies::of(&car, Some(&last));
                    let outside = road(&car, &world, &last, &now).1 + side_wind(&car, &last, &now).1;
                    moment += outside * f64::from(DT);
                    lately[step % 8] = (now.turning() - start.turning() - moment).length();
                    off = off.max(lately.iter().copied().fold(f64::MAX, f64::min));
                    most = most.max((now.crank - start.crank).length());
                    stalled |= car.drive().engine_speed == 0.0;
                }
                let what = format!("{name} {place}, {crank:?}");
                eprintln!("{what}: turning {off:.2} N m s off, the crank's changed by {most:.0}");
                assert!(stalled && car.drive().engine_speed > 50.0, "{what}: it did not stall and start again");
                assert!(
                    most > 20.0 && off < 4.0,
                    "{what}: its turning is {off} N m s off, the crank's changed by {most}"
                );
            }
        }
    }
}
