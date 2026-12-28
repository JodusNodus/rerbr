//! The physical car against the same car as free rigid bodies on joints ([`joints`]): one travel per wheel, tabulated paths
//! and virtual work on one side, twelve and more accelerations with the arms' forces solved on the other. The real car
//! drives over waves in steps too short to lag; at instants of the drive the joints take its state and its tyres' and
//! springs' forces, and say how the body and the wheels accelerate and what the rack holds
//! (`notes/physical-car-validation.md`, "Against free bodies on joints").
//!
//! It checks the mechanics: the paths, what each force does to them, what the body and the rack feel. It cannot check the
//! tyres' and springs' forces or a car's numbers, which both sides share.
//!
//! What the car leaves out is known and measured here: the wheels' spin turns the body whole, where the joints have it turn
//! the carriers (so the travels and the rack), and the rack feels the road's force at the patch as on a wheel held to its
//! carrier, where a shaft or a wheel gathering speed holds some of it.

mod common;
mod joints;
mod validation_support;

use glam::{DMat3, DQuat, DVec3};
use joints::{accelerations, Frame, Hub, Joint, Moving, Part, Twist};
use rbr_car_spec::car::{Aero, Car as SpecCar};
use rbr_car_spec::parts::{AxleGeometry, AxleLink, SuspensionKind};
use rbr_car_spec::{Downforce, Hardpoints, TrackRod, UpperArm};
use rerbr_car_contract::{Bump, CarControl, CarPhysics, GroundHit, Patch, SurfaceRead, WorldQuery};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::{BuildOptions, Car};

const G: f64 = 9.80665;

/// Waves under each wheel, `height` m and `length` m, out of step across the car.
#[derive(Clone, Copy)]
struct Waves {
    height: f64,
    length: f64,
}

impl Waves {
    fn at(&self, x: f64, y: f64) -> f64 {
        let k = std::f64::consts::TAU / self.length;
        self.height * ((k * y).sin() + (0.7 * k * (x + y) + 1.0).sin())
    }

    fn slope(&self, x: f64, y: f64) -> [f64; 2] {
        let k = std::f64::consts::TAU / self.length;
        let across = 0.7 * k * (0.7 * k * (x + y) + 1.0).cos();
        [across, k * (k * y).cos() + across].map(|s| self.height * s)
    }
}

impl WorldQuery for Waves {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        FlatPlane.ground(from, dir, len + 0.1)
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
    fn bump(&self, hit: &GroundHit, _: &Patch) -> Bump {
        let [x, y] = [hit.point[0], hit.point[1]].map(f64::from);
        Bump { height: self.at(x, y) as f32, slope: self.slope(x, y).map(|s| s as f32) }
    }
}

fn v(p: [f64; 3]) -> DVec3 {
    DVec3::from_array(p)
}

/// The car's body frame to the ISO axes.
fn iso(p: [f32; 3]) -> DVec3 {
    let [x, y, z] = p.map(f64::from);
    DVec3::new(-y, x, z)
}

/// One wheel carrier as the spec states it, and what its travels are in the element's metres.
struct Built {
    part: Part,
    wheels: Vec<usize>,
    /// The gauges' values at a travel of each wheel, one by one.
    count: Count,
}

/// How a gauge counts the element's travel.
enum Count {
    /// `start + rate q`.
    Line { start: f64, rate: f64 },
    /// A double wishbone's: `q` is the wheel's rise with the rack centred (`rise` m per m), which the lower ball joint's
    /// height gives whatever the rack.
    Centred { free: Part, start: f64, rise: f64 },
}

impl Count {
    fn value(&self, body: &Frame, q: f64) -> f64 {
        match self {
            Count::Line { start, rate } => start + rate * q,
            Count::Centred { free, start, rise } => {
                let frame = free.place(body, &[start + rise * q], 0.0);
                let Joint::Height { part } = lower_joint(free) else { unreachable!() };
                (frame.at(part) - body.x).z
            }
        }
    }
    /// The first and second derivative by `q`.
    fn slopes(&self, body: &Frame, q: f64) -> (f64, f64) {
        const H: f64 = 1e-3;
        let [a, b, c] = [q - H, q, q + H].map(|q| self.value(body, q));
        ((c - a) / (2.0 * H), (c - 2.0 * b + a) / (H * H))
    }
}

/// The height of a double wishbone's lower ball joint, its first rod's end.
fn lower_joint(part: &Part) -> Joint {
    let Joint::Rod { part, .. } = part.joints[0] else { unreachable!() };
    Joint::Height { part }
}

/// The rods that hold a part on the hinge through `pivot` along `axis`: three to one point, two to another.
fn hinge(pivot: DVec3, axis: DVec3) -> Vec<Joint> {
    let axis = axis.normalize();
    let u = axis.any_orthonormal_vector();
    let w = axis.cross(u);
    let far = pivot + axis * 0.4;
    [(pivot, axis), (pivot, u), (pivot, w), (far, u), (far, w)].map(|(p, d)| Joint::Rod { body: p + d, part: p }).into()
}

/// The part's rod to the rack with the direction that steers right.
fn on_rack(mut part: Part, inner: DVec3, outer: DVec3, axis: DVec3) -> Part {
    part.joints.push(Joint::Rod { body: inner, part: outer });
    let rod = part.joints.len() - 1;
    let frame = Frame::design(part.home());
    part.tie_rod = Some((rod, axis));
    let body = Frame::design(DVec3::ZERO);
    let turn = part.motion(&body, &frame, &[0.0], 1.0).w.z;
    part.tie_rod = Some((rod, if turn > 0.0 { -axis } else { axis }));
    part
}

/// The carriers of `spec`'s car (no static camber or toe), as its points hold them.
fn build_parts(spec: &SpecCar, body: &Frame, masses: [f64; 4]) -> Vec<Built> {
    let mut built = Vec::new();
    for (i, mass) in masses.into_iter().enumerate() {
        let (axle, side) = (i / 2, if i % 2 == 0 { 1.0 } else { -1.0 });
        let (s, g) = (&spec.suspension[i], &spec.axle_geometry[axle]);
        let pose = s.at_init.as_ref().unwrap();
        let spin = v(pose.spin_axis).normalize();
        let centre = v(pose.hub) + spin * spec.tyres[axle].hub_offset.unwrap_or(0.0);
        let hub = Hub { centre, spin, mass };
        let ratio = s.motion_ratio_at_init;
        let kind = g.kind.or(s.kind).unwrap_or(SuspensionKind::Strut);
        let part = |hub: Hub, joints: Vec<Joint>, gauges| Part { hubs: vec![hub], joints, tie_rod: None, gauges };
        let rise = Joint::Height { part: centre };
        let origin = g.hardpoints_origin.map(v);
        let at = |p: [f64; 3]| (v(p) + origin.unwrap()) * DVec3::new(1.0, side, 1.0);
        let axle_x = if axle == 0 { spec.wheelbase.unwrap() } else { 0.0 };
        let rest = |side: f64| {
            let radius = spec.tyres[axle].radius.or(spec.tyre_radius).unwrap();
            let centre = DVec3::new(axle_x, side * 0.5 * g.track.unwrap(), radius) + origin.unwrap();
            Hub { centre, spin: DVec3::Y * side, mass }
        };
        let entry = match kind {
            SuspensionKind::Strut => {
                let (joint, slide) = (v(pose.lower_ball_joint.unwrap()), v(pose.strut_slide_axis.unwrap()).normalize());
                let (pivot, axis) = (v(s.lower_arm_pivot.unwrap()), v(s.lower_arm_axis.unwrap()).normalize());
                let top = v(s.top_mounts[s.top_mount_choice.map_or(0, |c| c.max(0.0) as usize)]);
                let across = slide.any_orthonormal_vector();
                let along = |dir| Joint::Along { body: top, foot: joint, dir };
                let joints = vec![
                    Joint::Rod { body: pivot + axis * 0.15, part: joint },
                    Joint::Rod { body: pivot - axis * 0.15, part: joint },
                    along(across),
                    along(slide.cross(across)),
                ];
                let mut part = on_rack(
                    part(hub, joints, vec![along(slide)]),
                    v(s.rack_end.unwrap()),
                    v(pose.tie_rod_outer.unwrap()),
                    v(s.rack_axis.unwrap_or([0.0, 1.0, 0.0])).normalize(),
                );
                if axle == 1 {
                    part.tie_rod = None;
                }
                // The element's metres are the strut's by the ratio the spec states over the linkage's own at init.
                let frame = Frame::design(part.home());
                let own = part.motion(body, &frame, &[-1.0], 0.0).v.z;
                let start = part.gauges[0].read(body, &frame).value;
                Built { part, wheels: vec![i], count: Count::Line { start, rate: -ratio.unwrap_or(own) / own } }
            }
            SuspensionKind::DoubleWishbone => {
                let (points, upper, _) = g.wishbone().unwrap();
                let arm = |pivots: [[f64; 3]; 2], joint: [f64; 3]| {
                    pivots.map(|p| Joint::Rod { body: at(p), part: at(joint) })
                };
                let joints =
                    [arm(points.lower_pivots, points.lower_ball_joint), arm(upper.pivots, upper.ball_joint)].concat();
                let rest = rest(side);
                let free = on_rack(
                    part(rest, joints, vec![Joint::Height { part: rest.centre }]),
                    at(points.track_rod.inner),
                    at(points.track_rod.outer),
                    DVec3::Y,
                );
                let mut part = Part { gauges: vec![lower_joint(&free)], ..free.clone() };
                if axle == 1 {
                    part.tie_rod = None;
                }
                let start = centre.z - body.home.z;
                Built { part, wheels: vec![i], count: Count::Centred { free, start, rise: ratio.unwrap_or(1.0) } }
            }
            SuspensionKind::LiveAxle => {
                if i == 3 {
                    continue;
                }
                let links = g
                    .axle_links
                    .iter()
                    .map(|l| Joint::Rod { body: v(l.body) + origin.unwrap(), part: v(l.axle) + origin.unwrap() });
                assert_eq!(links.len(), 4, "more links than hold an axle need bushes, which these joints have not");
                let hubs = vec![rest(1.0), rest(-1.0)];
                let gauges = hubs.iter().map(|h| Joint::Height { part: h.centre }).collect();
                let start = centre.z - body.home.z;
                let part = Part { hubs, joints: links.collect(), tie_rod: None, gauges };
                Built { part, wheels: vec![2, 3], count: Count::Line { start, rate: ratio.unwrap_or(1.0) } }
            }
            _ => {
                let joints = hinge(v(s.lower_arm_pivot.unwrap()), v(s.lower_arm_axis.unwrap()));
                let start = centre.z - body.home.z;
                Built {
                    part: part(hub, joints, vec![rise]),
                    wheels: vec![i],
                    count: Count::Line { start, rate: ratio.unwrap_or(1.0) },
                }
            }
        };
        built.push(entry);
    }
    built
}

/// What is compared: the body's acceleration, the travels' and the steering torque (FFB units: 2 pi times N m at the rim).
#[derive(Clone, Copy, Debug, Default)]
struct Read {
    body: Twist,
    travel: [f64; 4],
    steering: f64,
}

impl Read {
    fn add(&mut self, o: &Read, share: f64) {
        self.body = self.body.plus(o.body.scaled(share));
        self.travel = std::array::from_fn(|i| self.travel[i] + o.travel[i] * share);
        self.steering += o.steering * share;
    }
}

/// What the joints say at an instant.
#[derive(Default)]
struct Joined {
    read: Read,
    /// The steering torque by cause: the road on wheels held to their carriers, what they turn freely (their brakes and
    /// shafts with it), the hubs' weight and acceleration, and the wheels' spin.
    causes: [f64; 4],
    /// The road's part with its force where the car's steering takes it.
    felt: f64,
    /// How far the car has a wheel's centre (m) and, per axle, its spin axis (rad) from where the joints put it.
    off_place: f64,
    off_axle: [f64; 2],
}

struct Bench {
    spec: SpecCar,
    car: Car,
    parts: Vec<Built>,
    world: Waves,
}

fn plain(mut spec: SpecCar) -> SpecCar {
    spec.aero = Aero {
        drag_area: Some(0.0),
        drag_coefficient: None,
        frontal_area: None,
        downforce: Some(Downforce { reference_speed: 40.0, front: 0.0, rear: 0.0 }),
    };
    for a in &mut spec.axles {
        (a.static_camber_deg, a.static_toe_deg) = (None, None);
    }
    spec
}

impl Bench {
    fn new(spec: SpecCar, world: Waves) -> Bench {
        let spec = plain(spec);
        let options = BuildOptions { engine: "curve".into(), variant: None, setup: None, ..Default::default() };
        let car = rerbr_car_physics::build_with(&spec, options).expect("builds");
        assert!(car.unlike_stated().is_empty(), "{:?}", car.unlike_stated());
        let body = Frame::design(iso(car.sprung_cg()));
        let masses = std::array::from_fn(|i| f64::from(car.corner(i).unsprung_mass));
        let parts = build_parts(&spec, &body, masses);
        Bench { spec, car, parts, world }
    }

    fn body(&self) -> Frame {
        Frame::design(iso(self.car.sprung_cg()))
    }

    /// The car's ISO axes in the world, as the turn from the contract's body frame.
    fn turn(&self) -> DMat3 {
        DMat3::from_quat(DQuat::from_array(self.car.pose().orientation.map(f64::from)))
    }

    /// The joints' accelerations with the car's state and the forces of its last step, of `dt` s, `rates` its travels'
    /// rates and `spun` its wheels' spins'. `as_the_car` leaves out what the car does: the wheels' spin turns the body whole.
    fn joints(&self, dt: f64, rates: [f64; 4], spun: [f64; 4], as_the_car: bool) -> Joined {
        let (car, pose, turn, body) = (&self.car, self.car.pose(), self.turn(), self.body());
        let to_iso = |w: DVec3| to_iso(turn, w);
        let w = iso(car.body().angular_velocity);
        let moving = Twist { v: to_iso(DVec3::from_array(pose.velocity.map(f64::from))) + w.cross(body.x), w };
        let up = to_iso(DVec3::Z);
        let mass = f64::from(car.body().mass);
        let mut on_body = Twist { v: -up * mass * G, w: DVec3::ZERO };
        let (wheels, loads, struts) = (car.wheels(), car.wheel_loads(), car.struts());
        let work = car.brake_work().expect("the car measures its brakes");
        let element: [f64; 4] = std::array::from_fn(|i| f64::from(loads[i].strut + struts[i].rollbar));
        let q = travels(car);
        let rack = f64::from(car.steering().rack);
        let mut out = Joined::default();
        let (mut parts, mut by_cause) = (Vec::new(), Vec::new());
        for b in &self.parts {
            let values: Vec<f64> = b.wheels.iter().map(|&i| b.count.value(&body, q[i])).collect();
            let slopes: Vec<(f64, f64)> = b.wheels.iter().map(|&i| b.count.slopes(&body, q[i])).collect();
            let part = b.part.steered(rack);
            let frame = b.part.place(&body, &values, rack);
            let gauge_rates: Vec<f64> = b.wheels.iter().zip(&slopes).map(|(&i, s)| s.0 * rates[i]).collect();
            let inside = part.motion(&body, &frame, &gauge_rates, 0.0);
            let twist = Twist { v: moving.v + w.cross(frame.x - body.x) + inside.v, w: w + inside.w };
            let mut load = Twist { v: -up * part.mass() * G, w: DVec3::ZERO };
            let (mut road, mut free, mut gyro, mut felt) =
                (Twist::default(), Twist::default(), Twist::default(), Twist::default());
            for (k, (&i, hub)) in b.wheels.iter().zip(&part.hubs).enumerate() {
                let (r, corner) = (&wheels[i], car.corner(i));
                let (centre, axle) = (frame.at(hub.centre), frame.r * hub.spin);
                let read = car.corner_pose(i);
                out.off_place = out.off_place.max((read.centre.as_dvec3() - centre).length());
                out.off_axle[i / 2] = out.off_axle[i / 2].max((read.spin_axis.as_dvec3() - axle).length());
                let left = axle * f64::from(corner.side);
                let [x, y] = [0, 1].map(|k| f64::from(car.ground_reads()[i][k]));
                let [along, across] = self.world.slope(x, y);
                let normal = DVec3::new(-along, -across, 1.0).normalize();
                let from_ground =
                    DVec3::from_array(pose.position.map(f64::from)) - DVec3::new(x, y, self.world.at(x, y));
                let normal_height = from_ground.dot(normal);
                let normal = to_iso(normal);
                let ahead = left.cross(normal).normalize();
                let force = normal * f64::from(r.load)
                    + ahead * f64::from(r.longitudinal_force)
                    + normal.cross(ahead) * f64::from(r.lateral_force);
                // The road at the patch, square under the hub; the steering takes it at the wheel's own lowest point.
                let height = normal_height + centre.dot(normal);
                let aligning = normal * f64::from(r.aligning_moment);
                let at = |down: DVec3| {
                    let wrench = frame.wrench(centre + down * height, force);
                    Twist { w: wrench.w + aligning, ..wrench }
                };
                let on_wheel = at(-normal);
                road = road.plus(on_wheel);
                felt = felt.plus(at((left * left.dot(normal) - normal).normalize()));
                // The wheel turns freely on its axle: what the road does about that goes to its spin, and what else turns
                // it is its brake, held by the carrier, or its shaft, held by the body or a live axle's final drive.
                let spin = f64::from(corner.wheel_inertia) * f64::from(r.spin);
                let speed = f64::from(r.contact_forward_speed);
                let rolling =
                    (0.0095 + 5.184e-7 * speed * speed) * f64::from(r.load) * f64::from(car.rolling_radius(i));
                let turned = f64::from(corner.wheel_inertia) * spun[i]
                    + f64::from(r.longitudinal_force) * f64::from(car.rolling_radius(i))
                    + rolling;
                let about = left.dot((-normal * height).cross(force) + aligning);
                free.w -= left * about;
                let speed = f64::from(r.spin).abs();
                let brake = if speed > 1.0 { f64::from(work[i]) / (speed * dt) } else { -turned };
                let shaft = turned + brake;
                free.w += left * brake;
                if b.wheels.len() == 1 {
                    on_body.w -= left * shaft;
                } else {
                    let propeller = DVec3::X * (shaft / self.spec.driveline.final_drive.unwrap());
                    free.w -= left * shaft + propeller;
                    on_body.w += propeller;
                }
                if as_the_car {
                    // The wheel's spin takes the road's pull at the radius it rolls on, the body at the hub's height.
                    let gap = f64::from(car.rolling_radius(i)) - height;
                    on_body.w += left * f64::from(r.longitudinal_force) * gap;
                }
                let turned_by_spin = twist.w.cross(left * spin);
                *(if as_the_car { &mut on_body.w } else { &mut gyro.w }) -= turned_by_spin;
                // The element pushes along its gauge, each of a live axle's seats on both wheels' travels.
                let base = f64::from(corner.spring_base);
                let push = match b.wheels.len() {
                    2 => 0.5 * (1.0 + base) * element[i] + 0.5 * (1.0 - base) * element[i ^ 1],
                    _ => element[i],
                };
                let row = part.gauges[k].read(&body, &frame);
                load = load.plus(row.part.scaled(-push / slopes[k].0));
                on_body = on_body.plus(row.body.scaled(-push / slopes[k].0));
            }
            load = load.plus(road).plus(free).plus(gyro);
            by_cause.push(([road, free, Twist::default(), gyro], felt));
            parts.push((part, Moving { frame, twist, load }));
        }
        let inertia = DVec3::from_array(car.body().inertia.map(f64::from));
        let solved = accelerations(mass, inertia, &Moving { frame: body, twist: moving, load: on_body }, &parts);
        out.read.body = solved.body;
        let per_turn = self.spec.steering.rack_travel_per_turn.unwrap();
        for (n, b) in self.parts.iter().enumerate() {
            for (k, &i) in b.wheels.iter().enumerate() {
                let (first, second) = b.count.slopes(&body, q[i]);
                out.read.travel[i] = (solved.gauges[n][k] - second * rates[i] * rates[i]) / first;
            }
            let Some((rod, dir)) = b.part.tie_rod else { continue };
            let (part, m) = &parts[n];
            let along = part.joints[rod].read(&body, &m.frame).body.v.dot(dir);
            out.read.steering += along * solved.forces[n][rod] * per_turn;
            // What each cause does as the rack turns the wheel, its element held.
            let turned = part.motion(&body, &m.frame, &[0.0], 1.0);
            let (causes, felt) = &by_cause[n];
            for (sum, cause) in out.causes.iter_mut().zip(causes) {
                *sum += cause.dot(turned) * per_turn;
            }
            out.causes[2] -= (solved.parts[n].v + up * G).dot(turned.v) * part.mass() * per_turn;
            out.felt += felt.dot(turned) * per_turn;
        }
        out
    }
}

fn to_iso(turn: DMat3, world: DVec3) -> DVec3 {
    let b = turn.transpose() * world;
    DVec3::new(-b.y, b.x, b.z)
}

fn travels(car: &Car) -> [f64; 4] {
    std::array::from_fn(|i| f64::from(car.corner_travel(i)))
}

/// A drive: rolling in neutral, or on the brakes from 0.7 s, or in second gear on the throttle.
struct Drive {
    name: &'static str,
    speed: f32,
    steering: f32,
    brake: f32,
    throttle: f32,
}

const DRIVES: [Drive; 4] = [
    Drive { name: "rolling", speed: 25.0, steering: 0.0, brake: 0.0, throttle: 0.0 },
    Drive { name: "turning", speed: 22.0, steering: 0.10, brake: 0.0, throttle: 0.0 },
    Drive { name: "braking and turning", speed: 28.0, steering: 0.05, brake: 0.10, throttle: 0.0 },
    Drive { name: "power and turning", speed: 14.0, steering: 0.08, brake: 0.0, throttle: 0.6 },
];

/// The root mean square of a read over the instants of a drive: the car's, and how far the joints' are from it with the
/// wheels' spin on the body as the car has it, and on the carriers where it is.
#[derive(Clone, Copy, Default)]
struct Row {
    size: f64,
    alike: f64,
    whole: f64,
}

#[derive(Default)]
struct Report {
    /// Ahead, left, up, N; roll, pitch, yaw, N m; each travel's hub, N.
    rows: [Row; 10],
    /// The steering torque against the road's part of the joints', and against the whole of it, FFB units.
    steering: Row,
    causes: [f64; 4],
    /// The wheels' bearings on the steering ([`Car::steer_bearing`]) against the joints': turning freely, and their spin.
    bearing: [Row; 2],
    off_place: f64,
    off_axle: [f64; 2],
}

const NAMES: [&str; 10] =
    ["ahead N", "left N", "up N", "roll N m", "pitch N m", "yaw N m", "LF N", "RF N", "LR N", "RR N"];

/// Drives the car over the waves and compares it with the joints at instants of its second second.
fn compare(spec: &SpecCar, drive: &Drive) -> Report {
    const DT: f32 = 1.0 / 720.0;
    const FINE: f32 = 1e-4;
    const STEPS: usize = 20;
    const WINDOWS: usize = 24;
    let mut world = Waves { height: 0.004, length: 2.5 };
    let mut bench = Bench::new(spec.clone(), world);
    let mut pose = placed_pose(&bench.car);
    pose.velocity = pose.forward().map(|f| drive.speed * f);
    bench.car.place(pose);
    let powered = drive.throttle > 0.0;
    let mut t = 0.0;
    let mut run = |car: &mut Car, dt: f32, steps: usize| {
        for _ in 0..steps {
            let control = CarControl {
                steering: drive.steering * (t / 0.5f32).min(1.0),
                brake: if t > 0.7 { drive.brake } else { 0.0 },
                throttle: drive.throttle,
                flags: if powered { 4 } else { 0 },
                gear: powered.then_some(2),
                ..Default::default()
            };
            car.step(dt, &control, &mut world);
            t += dt;
        }
    };
    let mut out = Report::default();
    for window in 0..WINDOWS {
        run(&mut bench.car, DT, if window == 0 { 720 } else { 29 });
        // The lags of a step shrink with it.
        run(&mut bench.car, FINE, 60);
        let spins = |car: &Car| car.wheels().map(|w| f64::from(w.spin));
        let dt = f64::from(FINE);
        let mut last = (travels(&bench.car), spins(&bench.car));
        let (mut ours, mut alike, mut whole) = (Read::default(), Read::default(), Read::default());
        let (mut first, mut rates, mut road) = ([0.0; 4], [0.0; 4], 0.0);
        let mut bearing = [[0.0; 2]; 2];
        let share = 1.0 / STEPS as f64;
        for step in 0..=STEPS {
            run(&mut bench.car, FINE, 1);
            let now = (travels(&bench.car), spins(&bench.car));
            rates = std::array::from_fn(|i| (now.0[i] - last.0[i]) / dt);
            let spun = std::array::from_fn(|i| (now.1[i] - last.1[i]) / dt);
            last = now;
            if step == 0 {
                first = rates;
                continue;
            }
            let (a, alpha) = bench.car.body_acceleration();
            let world = |x: [f32; 3]| to_iso(bench.turn(), DVec3::from_array(x.map(f64::from)));
            ours.add(
                &Read {
                    body: Twist { v: world(a), w: world(alpha) },
                    travel: [0.0; 4],
                    steering: f64::from(bench.car.steering().steering_torque),
                },
                share,
            );
            alike.add(&bench.joints(dt, rates, spun, true).read, share);
            let joined = bench.joints(dt, rates, spun, false);
            whole.add(&joined.read, share);
            road += joined.felt * share;
            for (k, x) in bench.car.steer_bearing().into_iter().enumerate() {
                bearing[k][0] += f64::from(x) * share;
                bearing[k][1] += joined.causes[1 + 2 * k] * share;
            }
            out.off_place = out.off_place.max(joined.off_place);
            out.off_axle = std::array::from_fn(|k| out.off_axle[k].max(joined.off_axle[k]));
            out.causes = std::array::from_fn(|k| out.causes[k] + joined.causes[k] * joined.causes[k] * share);
            let sum: f64 = joined.causes.iter().sum();
            assert!(
                (sum - joined.read.steering).abs() < 1e-3 * (1.0 + sum.abs()),
                "the rack's force has another cause"
            );
        }
        ours.travel = std::array::from_fn(|i| (rates[i] - first[i]) / (STEPS as f64 * dt));
        let forces = |r: &Read| -> [f64; 10] {
            let body = bench.car.body();
            std::array::from_fn(|k| match k {
                0..3 => r.body.v[k] * f64::from(body.mass),
                3..6 => r.body.w[k - 3] * f64::from(body.inertia[k - 3]),
                _ => r.travel[k - 6] * f64::from(bench.car.corner(k - 6).unsprung_mass),
            })
        };
        let (ours_n, alike_n, whole_n) = (forces(&ours), forces(&alike), forces(&whole));
        let add = |row: &mut Row, x: f64, alike: f64, whole: f64| {
            row.size += x * x;
            row.alike += (x - alike).powi(2);
            row.whole += (x - whole).powi(2);
        };
        for (k, row) in out.rows.iter_mut().enumerate() {
            add(row, ours_n[k], alike_n[k], whole_n[k]);
        }
        add(&mut out.steering, ours.steering, road, whole.steering);
        for (row, [x, joints]) in out.bearing.iter_mut().zip(bearing) {
            add(row, x, joints, joints);
        }
    }
    let mean = |x: f64| (x / WINDOWS as f64).sqrt();
    for row in out.rows.iter_mut().chain([&mut out.steering]).chain(&mut out.bearing) {
        *row = Row { size: mean(row.size), alike: mean(row.alike), whole: mean(row.whole) };
    }
    out.causes = out.causes.map(mean);
    out
}

/// How far an axle's wheels may point off its joints, rad: a steered one's are read between the rack's nodes.
const AXLES: [f64; 2] = [3e-4, 1e-4];

/// Every drive of `spec`'s car against its joints. `axles` is how far each axle's wheels may point off the linkage's, rad.
fn check(name: &str, spec: SpecCar, axles: [f64; 2]) {
    for drive in &DRIVES {
        let r = compare(&spec, drive);
        eprintln!(
            "{name}, {}: places within {:.0e} m, axles {:.0e} and {:.0e} rad",
            drive.name, r.off_place, r.off_axle[0], r.off_axle[1]
        );
        eprintln!("  {:10} {:>8} {:>7} {:>7}", "", "size", "alike", "whole");
        let steering = [(&"steering", &r.steering), (&"  bearings", &r.bearing[0]), (&"  spin", &r.bearing[1])];
        for (n, row) in NAMES.iter().zip(&r.rows).chain(steering) {
            eprintln!("  {n:10} {:8.1} {:7.2} {:7.2}", row.size, row.alike, row.whole);
        }
        let [road, free, hubs, gyro] = r.causes;
        eprintln!("  the rack: road {road:.1}, wheels turning freely {free:.1}, hubs {hubs:.1}, spin {gyro:.1}");
        // Of some 3000 N on a wheel: the aligning moments' share of the travels and the last of the steps' lags.
        assert!(r.off_place < 2e-4, "a wheel stands {} m off its joints", r.off_place);
        assert!(r.off_axle.iter().zip(axles).all(|(off, limit)| *off < limit), "axles {:?} rad off", r.off_axle);
        for (k, (n, row)) in NAMES.iter().zip(&r.rows).enumerate() {
            let limit = if (3..6).contains(&k) { 25.0 } else { 15.0 };
            assert!(row.size > 2.0 * row.alike && row.alike < limit, "{n}: {} off", row.alike);
        }
        assert!(r.steering.alike < 0.05 + 0.005 * r.steering.size, "the steering is {} off", r.steering.alike);
        for row in &r.bearing {
            assert!(row.alike < 0.05 + 0.01 * row.size, "a bearing's part of the steering is {} off", row.alike);
        }
    }
}

/// Unequal arms, the shorter one on top and tilted for some anti-dive, the rack ahead of the axle; a rear with a toe link.
fn wishbones(front: bool) -> AxleGeometry {
    let arm = |a: [f64; 3], b: [f64; 3], ball_joint: [f64; 3]| UpperArm { pivots: [a, b], ball_joint };
    let (lower, upper, rod) = if front {
        (
            arm([2.75, 0.35, 0.19], [2.45, 0.35, 0.20], [2.61, 0.73, 0.17]),
            arm([2.72, 0.45, 0.44], [2.50, 0.45, 0.42], [2.585, 0.69, 0.46]),
            ([2.72, 0.38, 0.24], [2.73, 0.71, 0.22]),
        )
    } else {
        (
            arm([0.25, 0.35, 0.19], [-0.10, 0.30, 0.19], [0.0, 0.73, 0.17]),
            arm([0.20, 0.42, 0.42], [-0.05, 0.42, 0.42], [-0.01, 0.70, 0.45]),
            ([-0.12, 0.35, 0.20], [-0.13, 0.72, 0.19]),
        )
    };
    AxleGeometry {
        kind: Some(SuspensionKind::DoubleWishbone),
        track: Some(1.6),
        hardpoints: Some(Hardpoints {
            lower_pivots: lower.pivots,
            lower_ball_joint: lower.ball_joint,
            upper: Some(upper),
            strut: None,
            track_rod: TrackRod { inner: rod.0, outer: rod.1 },
        }),
        hardpoints_origin: Some([0.0, 0.0, -0.12]),
        ..AxleGeometry::default()
    }
}

/// The synthetic car on double wishbones in front and `rear` behind.
fn synthetic(rear: SuspensionKind) -> SpecCar {
    let mut spec = common::synthetic();
    spec.axle_geometry[0] = wishbones(true);
    // Each rear wheel's arm: its pivot axis through a point, mirrored on the right.
    let (pivot, axis) = match rear {
        SuspensionKind::SwingAxle => ([0.0, 0.12, 0.13], [0.8, 0.6, 0.0]),
        _ => ([0.32, 0.50, 0.12], [0.22, 0.97, 0.06]),
    };
    match rear {
        SuspensionKind::DoubleWishbone => spec.axle_geometry[1] = wishbones(false),
        SuspensionKind::LiveAxle => {
            let link = |body, axle| AxleLink { body, axle };
            spec.axle_geometry[1] = AxleGeometry {
                kind: Some(SuspensionKind::LiveAxle),
                track: Some(1.6),
                spring_base: Some(1.1),
                hardpoints_origin: Some([0.0, 0.0, -0.12]),
                axle_links: vec![
                    link([0.55, 0.45, 0.22], [0.0, 0.47, 0.20]),
                    link([0.55, -0.45, 0.22], [0.0, -0.47, 0.20]),
                    link([0.40, 0.05, 0.40], [0.02, 0.02, 0.44]),
                    link([-0.10, -0.40, 0.33], [-0.10, 0.42, 0.30]),
                ],
                ..AxleGeometry::default()
            };
            spec.axles[1].anti_roll_bar = Some(0.0);
        }
        kind => {
            for (i, side) in [(2, 1.0), (3, -1.0)] {
                let s = &mut spec.suspension[i];
                s.kind = Some(kind);
                s.lower_arm_pivot = Some([pivot[0], side * pivot[1], pivot[2]]);
                s.lower_arm_axis = Some([axis[0], side * axis[1], axis[2]]);
            }
            spec.axle_geometry[1].kind = Some(kind);
        }
    }
    spec
}

#[test]
fn wishbones_move_and_push_as_their_joints() {
    check("double wishbones", synthetic(SuspensionKind::DoubleWishbone), AXLES);
}

#[test]
fn semi_trailing_arms_move_and_push_as_their_joints() {
    check("semi-trailing arms", synthetic(SuspensionKind::SemiTrailingArm), AXLES);
}

#[test]
fn swing_axles_move_and_push_as_their_joints() {
    check("swing axles", synthetic(SuspensionKind::SwingAxle), AXLES);
}

#[test]
fn a_live_axle_moves_and_pushes_as_its_joints() {
    check("live axle", synthetic(SuspensionKind::LiveAxle), AXLES);
}

/// The Golf's struts and trailing arms. The beam between those steers them as the body rolls, which arms alone do not.
#[test]
fn the_checks_car_moves_and_pushes_as_its_joints() {
    if !validation_support::no_car() {
        check("the checks' car", validation_support::golf_resolved(), [AXLES[0], 4e-3]);
    }
}
