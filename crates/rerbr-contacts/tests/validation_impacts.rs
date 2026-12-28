//! The body's hits against the same hits stepped finely: a rigid body pushed at its points by a force that grows as they go
//! in, Coulomb friction against the slip of each instant, in steps too short to matter (`notes/physical-car-validation.md`,
//! "Hits against fine steps"). For one point that is the exact rigid impact, its slip free to stop, stick, turn or reverse
//! on the way; the solver has one sum of impulses for the whole of it, or for each step of a body that gives.
//!
//! It checks the mechanics: masses and levers, what each push does to the body, the friction, the hit's end. It cannot check
//! the restitution, the crush law's or the friction's numbers, which both sides share.
//!
//! What one solve of a whole hit leaves out is known and measured here: its friction is that of the slip at the end, and
//! several points leave together where springs let them go one by one. A body that gives hardly has it; a prop does.

use std::sync::Arc;

use glam::{DQuat, DVec3};
use rerbr_car_contract::{BodyRead, CarPose, CollisionBox, GroundHit, SurfaceRead, WorldQuery};
use rerbr_contacts::{
    find, find_held, held, restitution, solve, Body, BodyShape, BodyTemplate, Contact, Give, Objects, Placement,
    PropObject, Props, Scenery, Source,
};

const G: f64 = 9.80665;
/// The Golf with its crew (`notes/physical-car-validation.md`, "Golf inertia and CG height"): kg, and kg m² in roll, pitch and
/// yaw. Its nose looks along -y, its left is x.
const MASS: f64 = 1000.0;
const INERTIA: [f64; 3] = [357.4, 1461.6, 1575.2];
/// Where the centre of gravity is from the pose's origin, and the body's box from it, m.
const CG: DVec3 = DVec3::new(0.02, -0.1, 0.5);
const BOX: [DVec3; 2] = [DVec3::new(0.0, 0.0, 0.15), DVec3::new(0.84, 1.85, 0.55)];

#[derive(Clone, Copy)]
struct Rigid {
    cg: DVec3,
    q: DQuat,
    v: DVec3,
    w: DVec3,
    inv_mass: f64,
    /// About its own axes.
    inv_inertia: DVec3,
}

impl Rigid {
    const FIXED: Rigid = Rigid {
        cg: DVec3::ZERO,
        q: DQuat::IDENTITY,
        v: DVec3::ZERO,
        w: DVec3::ZERO,
        inv_mass: 0.0,
        inv_inertia: DVec3::ZERO,
    };

    fn car(q: DQuat, v: DVec3, w: DVec3) -> Rigid {
        let [roll, pitch, yaw] = INERTIA;
        let inv_inertia = DVec3::new(pitch, roll, yaw).recip();
        Rigid { q, v, w, inv_mass: 1.0 / MASS, inv_inertia, ..Rigid::FIXED }
    }

    fn at(&self, p: DVec3) -> DVec3 {
        self.v + self.w.cross(p - self.cg)
    }

    fn push(&mut self, p: DVec3, j: DVec3) {
        self.v += j * self.inv_mass;
        self.w += self.q * (self.inv_inertia * (self.q.inverse() * (p - self.cg).cross(j)));
    }

    /// How fast `p` goes for an impulse of 1 N s there, the most of any way (or more).
    fn gives(&self, p: DVec3) -> f64 {
        let along = |j: DVec3| {
            let mut still = Rigid { v: DVec3::ZERO, w: DVec3::ZERO, ..*self };
            still.push(p, j);
            still.at(p).dot(j)
        };
        DVec3::AXES.map(along).iter().sum()
    }

    fn moves(&mut self, v: DVec3, w: DVec3, dt: f64) {
        self.cg += v * dt;
        self.q = (DQuat::from_scaled_axis(w * dt) * self.q).normalize();
    }

    /// J, with its height's.
    fn energy(&self) -> f64 {
        let spin = self.q.inverse() * self.w;
        (0.5 * self.v.length_squared() + G * self.cg.z) / self.inv_mass
            + 0.5 * (spin * spin / self.inv_inertia).element_sum()
    }

    /// The car as the contract gives it.
    fn reads(&self) -> (BodyRead, CarPose) {
        let origin = self.cg - self.q * CG;
        let [centre, half] = [CG + BOX[0], BOX[1]].map(|x| x.as_vec3().to_array());
        let body = BodyRead {
            mass: MASS as f32,
            inertia: INERTIA.map(|i| i as f32),
            cg: CG.as_vec3().to_array(),
            angular_velocity: (self.q.inverse() * self.w).as_vec3().to_array(),
            shape: CollisionBox { centre, half },
        };
        let pose = CarPose {
            position: origin.as_vec3().to_array(),
            orientation: self.q.as_quat().to_array(),
            velocity: self.at(origin).as_vec3().to_array(),
        };
        (body, pose)
    }

    /// How far its motion is from `other`'s, m/s and rad/s.
    fn off(&self, other: &Rigid) -> [f64; 2] {
        [(self.v - other.v).length(), (self.w - other.w).length()]
    }
}

/// A contact's point and normal, and the friction there.
type Touch = (DVec3, DVec3, f64);

fn bounce(met: f64) -> f64 {
    f64::from(restitution(met as f32)) * met
}

fn relative(bodies: &[Rigid; 2], p: DVec3) -> DVec3 {
    bodies[0].at(p) - bodies[1].at(p)
}

/// `v` along `n`, and across it.
fn split(v: DVec3, n: DVec3) -> (f64, DVec3) {
    (v.dot(n), v - n * v.dot(n))
}

/// The hit between two bodies that have no time to move: a stiff spring at each point, which lets go when the point leaves at
/// the restitution of the speed it was met at.
fn impact(bodies: &mut [Rigid; 2], touches: &[Touch]) {
    /// The most a step changes a point's speed, and the slip under which friction fades, m/s.
    const STEP: f64 = 2e-3;
    const STILL: f64 = 4e-3;
    let gives = touches.iter().map(|t| bodies[0].gives(t.0) + bodies[1].gives(t.0)).fold(0.0, f64::max);
    let mut springs = vec![(0.0f64, 0.0f64); touches.len()];
    for step in 0.. {
        assert!(step < 5_000_000, "the hit does not end");
        let was = *bodies;
        // The depth as a push, N s a second: only the springs' shares matter, not how stiff they are.
        let push: f64 = springs.iter().map(|s| s.0).sum();
        let dt = (STEP / (gives * push.max(1e-12))).min(1e-7);
        let mut done = true;
        for (&(p, n, friction), (depth, met)) in touches.iter().zip(&mut springs) {
            let (leaving, slip) = split(relative(&was, p), n);
            *depth = (*depth - 1e9 * leaving * dt).max(0.0);
            *met = met.max(-leaving);
            if *depth == 0.0 || leaving >= bounce(*met) {
                (*depth, *met) = (0.0, 0.0);
                done &= leaving > -1e-4;
                continue;
            }
            done = false;
            let j = (n - slip * (friction / slip.length().max(STILL))) * *depth * dt;
            bodies[0].push(p, j);
            bodies[1].push(p, -j);
        }
        if done && step > 0 {
            return;
        }
    }
}

fn contact(&(p, n, friction): &Touch) -> Contact {
    Contact {
        point: p.as_vec3(),
        normal: n.as_vec3(),
        depth: 0.0,
        source: Source::Ground(0),
        friction: friction as f32,
        body: None,
        lattice: None,
        most: f32::INFINITY,
        met: 0.0,
        slid: false,
    }
}

/// The car after one solve of `contacts`: the impulses it returns, on our own body.
fn solved(car: &Rigid, contacts: &[Contact]) -> Rigid {
    let (body, pose) = car.reads();
    let mut solver = Body::of(&body, &pose);
    let mut out = *car;
    let impulses = solve(&mut solver, contacts).0;
    let whole: f32 = impulses.iter().map(|(_, j)| j.length()).sum();
    for (p, j) in impulses {
        out.push(p.as_dvec3(), j.as_dvec3());
    }
    if matches!(contacts, [c] if c.most.is_infinite()) {
        // The solver's own body took the same impulse: it has nothing left to stop.
        let left: f32 = solve(&mut solver, contacts).0.iter().map(|(_, j)| j.length()).sum();
        assert!(left < 1e-3 * whole + 1e-2, "{left} N s left of {whole}");
    }
    out
}

/// Repeatable numbers.
struct Dice(u64);

impl Dice {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        low + (high - low) * (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }
    fn way(&mut self) -> DVec3 {
        loop {
            let v = DVec3::from_array([0; 3].map(|_| self.between(-1.0, 1.0)));
            if (0.1..1.0).contains(&v.length()) {
                return v.normalize();
            }
        }
    }
}

/// A hit on one point of the car: the point from its centre of gravity in its own frame, the obstacle's normal, the
/// friction, how the car stands and goes (at 1 m/s) and turns.
struct Hit {
    name: &'static str,
    point: [f64; 3],
    normal: DVec3,
    friction: f64,
    stands: DQuat,
    goes: DVec3,
    turns: [f64; 3],
}

fn hits() -> Vec<Hit> {
    let ahead = DVec3::NEG_Y;
    let yawed = DQuat::from_rotation_z(75f64.to_radians());
    let hit = |name, point, normal, friction, stands: DQuat, goes: DVec3, turns| Hit {
        name,
        point,
        normal,
        friction,
        stands,
        goes: goes.normalize(),
        turns,
    };
    let nose_down = DQuat::from_rotation_y(0.3) * DQuat::from_rotation_x(0.6);
    vec![
        hit("head-on", [0.0, -1.85, -0.1], DVec3::Y, 0.4, DQuat::IDENTITY, ahead, [0.0; 3]),
        hit("a front corner", [0.75, -1.8, -0.1], DVec3::Y, 0.4, DQuat::IDENTITY, ahead, [0.0; 3]),
        hit("a wall at 15 degrees", [-0.8, -1.8, -0.1], DVec3::Y, 0.4, yawed, yawed * ahead, [0.0; 3]),
        hit("a pole off the middle", [0.45, -1.88, 0.0], DVec3::Y, 0.4, DQuat::IDENTITY, ahead, [0.0, 0.0, 1.5]),
        hit(
            "a tree at the wing",
            [0.84, -1.2, 0.0],
            -DVec3::X,
            0.4,
            DQuat::IDENTITY,
            DVec3::new(1.0, -1.0, 0.0),
            [0.0; 3],
        ),
        hit(
            "nose down on gravel",
            [0.7, -1.8, -0.2],
            DVec3::Z,
            0.55,
            nose_down,
            DVec3::new(0.0, -1.0, -0.4),
            [2.0, 1.0, 0.5],
        ),
        hit(
            "the roof's edge",
            [0.6, -0.4, 0.7],
            DVec3::Z,
            0.4,
            DQuat::from_rotation_y(2.6),
            DVec3::new(0.6, -1.0, -0.3),
            [0.0, -4.0, 0.0],
        ),
    ]
}

/// Every hit at four speeds, then the car any way up hit anywhere on its box from any side.
fn cars_and_touches() -> Vec<(String, f64, Rigid, Touch)> {
    let mut out = Vec::new();
    for h in hits() {
        for speed in [2.0, 8.0, 20.0, 30.0] {
            let car = Rigid::car(h.stands, h.goes * speed, DVec3::from_array(h.turns));
            let touch = (h.stands * DVec3::from_array(h.point), h.normal, h.friction);
            out.push((h.name.to_string(), speed, car, touch));
        }
    }
    let mut dice = Dice(7);
    while out.len() < 400 {
        let stands = DQuat::from_axis_angle(dice.way(), dice.between(0.0, 3.1));
        let (speed, turns) = (dice.between(1.0, 30.0), dice.between(0.0, 5.0));
        let car = Rigid::car(stands, dice.way() * speed, dice.way() * turns);
        let (face, side) = (dice.between(0.0, 2.999) as usize, dice.between(-1.0, 1.0).signum());
        let mut on = DVec3::from_array([0; 3].map(|_| dice.between(-1.0, 1.0)));
        on[face] = side;
        let mut normal = 0.7 * dice.way();
        normal[face] -= side;
        let touch = (stands * (BOX[0] + BOX[1] * on), (stands * normal).normalize(), dice.between(0.1, 0.6));
        if car.at(touch.0).dot(touch.1) < -0.6 {
            out.push(("any".into(), speed, car, touch));
        }
    }
    out
}

/// A body that gives is pushed a little a step, and the friction goes with the slip of each: the exact impact.
#[test]
fn a_point_pushed_little_by_little_takes_the_exact_impact() {
    let [mut coarse, mut fine] = [0.0; 2];
    for (name, speed, car, touch) in cars_and_touches() {
        let mut exact = [car, Rigid::FIXED];
        impact(&mut exact, &[touch]);
        let (p, n, _) = touch;
        let met = -car.at(p).dot(n);
        let whole = ((exact[0].v - car.v) * MASS).dot(n);
        let [few, many] = [10.0, 100.0].map(|parts| {
            let c = Contact { most: (whole / parts) as f32, met: met as f32, ..contact(&touch) };
            let mut ours = car;
            for _ in 0..2 * parts as usize {
                if ours.at(p).dot(n) < bounce(met) - 1e-4 {
                    ours = solved(&ours, &[c]);
                }
            }
            ours.off(&exact[0])
        });
        if name != "any" {
            eprintln!("{name} at {speed}: in 10 parts {few:.3?}, in 100 {many:.3?}");
        }
        assert!(many[0].max(many[1]) < 0.01 + 0.004 * speed, "{name} at {speed} m/s: {many:?} off");
        (coarse, fine) = (coarse + few[0] + few[1], fine + many[0] + many[1]);
    }
    assert!(fine < 0.2 * coarse, "more parts do not bring it nearer: {coarse} then {fine}");
}

/// The whole hit in one solve (what the damage and the sound take, a prop, a body with no more to give): one friction for all
/// of it, so where the slip turns or reverses on the way it is not the exact one's. It still leaves as fast as it should, on
/// friction the push carries, and loses energy.
#[test]
fn a_point_hit_whole_leaves_as_it_should() {
    let mut shares = Vec::new();
    let mut kept = 0;
    for (name, speed, car, touch) in cars_and_touches() {
        let (p, n, friction) = touch;
        let mut exact = [car, Rigid::FIXED];
        impact(&mut exact, &[touch]);
        let ours = solved(&car, &[contact(&touch)]);
        let ((into, met), (out, slip)) = (split(car.at(p), n), split(ours.at(p), n));
        let (push, rub) = split((ours.v - car.v) * MASS, n);
        let (off, change) = (ours.off(&exact[0]), car.off(&exact[0]));
        if name != "any" {
            eprintln!("{name} at {speed}: {off:.3?} off {change:.2?}");
        }
        assert!((out - bounce(-into)).abs() < 0.03, "{name} at {speed}: leaves at {out}, not {}", bounce(-into));
        assert!(rub.length() < 1.0001 * friction * push + 0.01, "{name} at {speed}: rubs {rub} on {push}");
        assert!(ours.energy() < car.energy(), "{name} at {speed} gains energy");
        if slip.length() > 0.05 {
            assert!(rub.length() > 0.999 * friction * push && rub.dot(slip) < 0.0, "{name} at {speed}: {rub}, {slip}");
        }
        let after = split(exact[0].at(p), n).1;
        if after.length() > 0.1 && met.angle_between(after) < 2e-3 {
            kept += 1;
            assert!(off[0].max(off[1]) < 0.01, "{name} at {speed}: {off:?} off, its slip straight");
        }
        shares.push(off[0] / change[0]);
    }
    shares.sort_by(f64::total_cmp);
    let [half, most, worst] = [0.5, 0.9, 1.0].map(|q| shares[(q * (shares.len() - 1) as f64) as usize]);
    eprintln!(
        "off the exact hit's change: half under {half:.3}, nine in ten {most:.3}, all {worst:.3}; {kept} straight"
    );
    assert!(kept > 5 && half < 0.02 && most < 0.12 && worst < 0.4);
}

/// What a car meets: the side of the plane `normal`·x = 0 it stands on, its friction, and gravity where it is the ground.
struct Plane {
    normal: DVec3,
    friction: f64,
    gravity: f64,
}

/// The car's `points` (from its centre of gravity) into `plane` for some `seconds`, in steps of some microseconds: the
/// force the body gives by (`notes/physical-car.md`, "Body contacts") on each point under it, until it leaves at the restitution of
/// the speed it was met at.
fn crushing(car: &Rigid, points: &[DVec3], plane: &Plane, seconds: f64) -> Rigid {
    const STILL: f64 = 1e-2;
    let n = plane.normal;
    let mut car = *car;
    let mut met = vec![0.0f64; points.len()];
    let gives = points.iter().map(|&b| car.gives(car.cg + car.q * b)).fold(0.0, f64::max);
    let mut left = seconds;
    while left > 0.0 {
        let at: Vec<DVec3> = points.iter().map(|&b| car.cg + car.q * b).collect();
        let deep: Vec<usize> = (0..at.len()).filter(|&i| at[i].dot(n) < 0.0).collect();
        let side = n.any_orthonormal_vector();
        let width = [side, n.cross(side)].map(|axis| {
            let along = deep.iter().map(|&i| axis.dot(at[i]));
            let (low, high) = along.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
            high - low
        });
        let force = |i: usize| {
            let depth = -at[i].dot(n);
            let whole = (52e3 + 0.70e6 * depth) * (width[0].max(width[1]) + 0.28);
            whole / deep.len() as f64 / (1.0 - (depth / 0.2).powi(2)).max(1e-4)
        };
        let hardest = deep.iter().map(|&i| force(i)).fold(1.0, f64::max);
        let dt = (4e-3 / (hardest * gives)).min(1e-5);
        left -= dt;
        car.v.z -= plane.gravity * dt;
        let was = car;
        for i in 0..at.len() {
            let (leaving, slip) = split(was.at(at[i]), n);
            met[i] = met[i].max(-leaving);
            if at[i].dot(n) >= 0.0 || leaving >= bounce(met[i]) {
                met[i] = 0.0;
                continue;
            }
            car.push(at[i], (n - slip * (plane.friction / slip.length().max(STILL))) * force(i) * dt);
        }
        let (v, w) = (car.v, car.w);
        car.moves(v, w, dt);
    }
    car
}

/// Nothing to meet but what the contacts say.
struct Nowhere;

impl WorldQuery for Nowhere {
    fn ground(&self, _: [f32; 3], _: [f32; 3], _: f32) -> Option<GroundHit> {
        None
    }
    fn surface(&self, _: u32) -> SurfaceRead {
        unreachable!("there is no ground")
    }
}

/// The car as the game steps it: moved, its contacts `found`, limited to what the body carries, solved. Beside it the most
/// energy it had over what it started with, and the most a step gave it, J.
fn game(
    car: &Rigid,
    mut found: impl FnMut(&Rigid) -> Vec<Contact>,
    gravity: f64,
    seconds: f64,
    dt: f64,
) -> (Rigid, [f64; 2]) {
    let energy = |car: &Rigid| car.energy() - if gravity == 0.0 { G * car.cg.z / car.inv_mass } else { 0.0 };
    let (mut car, mut give, start, mut gained) = (*car, Give::default(), energy(car), [f64::MIN; 2]);
    for _ in 0..(seconds / dt) as usize {
        let before = energy(&car);
        car.v.z -= gravity * dt;
        let (v, w) = (car.v, car.w);
        car.moves(v, w, dt);
        let mut contacts = found(&car);
        give.limit(&mut contacts, &Objects { ground: &[], hull: &|_| None }, dt as f32);
        let (body, pose) = car.reads();
        let mut solver = Body::of(&body, &pose);
        let hit = Props::default().step(dt as f32, Some((&mut solver, &contacts)), &Nowhere, &Scenery::default());
        give.told(&contacts, &hit.giving, &hit.rigid, &hit.rows());
        for (_, p, j) in &hit.impulses {
            car.push(p.as_dvec3(), j.as_dvec3());
        }
        let after = energy(&car);
        gained = [gained[0].max(after - start), gained[1].max(after - before)];
        // The depth is worked off in the pose alone.
        car.moves(hit.push.v.as_dvec3(), hit.push.w.as_dvec3(), dt);
    }
    (car, gained)
}

/// The contacts of `points` under `plane`.
fn under(points: &[DVec3], plane: &Plane, car: &Rigid) -> Vec<Contact> {
    let deep = |(k, &b): (usize, &DVec3)| {
        let p = car.cg + car.q * b;
        let depth = -p.dot(plane.normal);
        let c = contact(&(p, plane.normal, plane.friction));
        (depth > 0.0).then_some(Contact { depth: depth as f32, lattice: Some(k as u32), ..c })
    };
    points.iter().enumerate().filter_map(deep).collect()
}

/// Hits as the game has them, spread over the way the body gives, on one point and on several at once.
#[test]
fn a_car_that_gives_moves_as_in_fine_steps() {
    let turned = |degrees: f64| DQuat::from_rotation_z(degrees.to_radians());
    let front = [[0.8, -1.85, -0.1], [-0.8, -1.85, -0.1], [0.8, -1.8, 0.2], [-0.8, -1.8, 0.2], [0.0, -1.9, 0.0]];
    let side = [[0.84, -1.4, -0.1], [0.84, 1.6, -0.1], [0.84, -1.4, 0.2], [0.84, 1.6, 0.2]];
    let roof = [[0.6, -0.3, 0.85], [-0.6, -0.3, 0.85], [0.6, 1.0, 0.85], [-0.6, 1.0, 0.85]];
    let on_roof = DQuat::from_rotation_y(170f64.to_radians());
    let ahead = DVec3::NEG_Y;
    type Drive<'a> = (&'a str, &'a [[f64; 3]], DVec3, DQuat, DVec3, [f64; 3]);
    let drives: [Drive; 7] = [
        ("square on", &front, DVec3::Y, DQuat::IDENTITY, ahead, [0.0; 3]),
        ("15 degrees off", &front, DVec3::Y, turned(15.0), ahead, [0.0; 3]),
        ("along a wall", &front, DVec3::Y, turned(60.0), turned(60.0) * ahead, [0.0; 3]),
        ("a pole", &[[0.45, -1.88, 0.0]], DVec3::Y, DQuat::IDENTITY, ahead, [0.0; 3]),
        (
            "a pole, turning",
            &[[0.45, -1.88, 0.0]],
            DVec3::Y,
            DQuat::IDENTITY,
            DVec3::new(0.3, -1.0, 0.0),
            [0.0, 0.0, 1.5],
        ),
        ("a side, turning", &side, -DVec3::X, DQuat::IDENTITY, DVec3::new(1.0, -0.6, 0.0), [0.3, 0.0, 1.0]),
        ("the roof, rolling", &roof, DVec3::Z, on_roof, DVec3::new(0.3, -1.5, -0.5), [0.0, 2.0, 0.3]),
    ];
    for (name, points, normal, stands, goes, turns) in drives {
        let points: Vec<DVec3> = points.iter().map(|&p| DVec3::from_array(p)).collect();
        let backwards: Vec<DVec3> = points.iter().rev().copied().collect();
        let plane = Plane { normal, friction: 0.4, gravity: if normal == DVec3::Z { G } else { 0.0 } };
        for speed in [3.0, 10.0, 25.0] {
            let mut car = Rigid::car(stands, goes * speed, DVec3::from_array(turns) * (0.1 * speed));
            car.cg = -normal * points.iter().map(|&b| normal.dot(stands * b)).fold(f64::MAX, f64::min);
            let fine = crushing(&car, &points, &plane, 0.25);
            let [(live, gained), (headless, _)] =
                [1.0 / 720.0, 7e-3].map(|dt| game(&car, |c| under(&points, &plane, c), plane.gravity, 0.25, dt));
            let other = game(&car, |c| under(&backwards, &plane, c), plane.gravity, 0.25, 1.0 / 720.0).0;
            let (off, coarse, order) = (live.off(&fine), headless.off(&fine), live.off(&other));
            eprintln!(
                "{name} at {speed}: {off:.3?} off {:.2?}, at 7 ms {coarse:.3?}, by the order {order:.4?}, at most {gained:.1?} J over its start and a step",
                car.off(&fine)
            );
            let hit = format!("{name} at {speed} m/s");
            assert!(off[0] < 0.01 + 0.01 * speed && off[1] < 0.01 + 0.007 * speed, "{hit}: {off:?} off");
            assert!(coarse[0] < 0.03 * speed && coarse[1] < 0.07 * speed, "{hit}: {coarse:?} off at 7 ms");
            // Past what the body gives the points are rigid together, and ten turns over them leave some of the order in.
            let [v, w] = if speed > 10.0 { [0.03, 0.06].map(|x| x * speed) } else { [0.015; 2] };
            assert!(order[0] < v && order[1] < w, "{hit}: {order:?} by the order");
            assert!(gained[0] < 0.0, "{hit}: gains {} J", gained[0]);
        }
    }
}

/// On its roof on the ground's mesh, as the finder has it, until it lies still.
#[test]
fn a_car_slides_on_its_roof_as_far_as_the_friction_has_it() {
    const FRICTION: f64 = 0.4;
    let corner = |x: f32, y: f32| [x * 100.0, y * 100.0, 0.0];
    let ground = [[(-1.0, -1.0), (1.0, 1.0), (1.0, -1.0)], [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]]
        .map(|face| face.map(|(x, y)| corner(x, y)));
    let plane = Plane { normal: DVec3::Z, friction: FRICTION, gravity: G };
    // The box's corners, its edges' middles and its faces'.
    let lattice = (0..27).filter(|&k| k != 13).map(|k| DVec3::new((k % 3) as f64, (k / 3 % 3) as f64, (k / 9) as f64));
    let points: Vec<DVec3> = lattice.map(|l| BOX[0] + BOX[1] * (l - 1.0)).collect();
    let slides = |car: &Rigid, seconds: f64, dt: f64| {
        let (shape, mut last, mut sides) = (template(), None, Vec::new());
        let touches = |car: &Rigid| {
            let now = BodyShape::of(&shape, &car.reads().1);
            let contacts = find_held(&now, last.as_ref(), &sides, &ground, &Scenery::default(), &[]);
            sides = held(&contacts, &sides);
            last = Some(now);
            contacts
        };
        game(car, touches, G, seconds, dt)
    };
    for (speed, turns, drop) in [(15.0, 0.0, 0.0), (15.0, 2.0, 0.0), (8.0, 4.0, 0.0), (12.0, 1.0, 0.5)] {
        let mut car = Rigid::car(DQuat::from_rotation_y(std::f64::consts::PI), DVec3::NEG_Y * speed, DVec3::Z * turns);
        car.cg.z = BOX[0].z + BOX[1].z + drop;
        let fine = crushing(&car, &points, &plane, 1.0);
        for dt in [1.0 / 720.0, 7e-3] {
            let (ours, gained) = slides(&car, 1.0, dt);
            let (rest, later) = slides(&car, 5.0, dt);
            let (off, far) = (ours.off(&fine), -rest.cg.y);
            eprintln!(
                "{speed} m/s, {turns} rad/s, from {drop} m: {off:.3?} off {:.2?} after 1 s, lies at {far:.2} m",
                car.off(&fine)
            );
            // Nine points hold the load any way they like: ours leaves more of it in the middle, which turns easier.
            assert!(off[0] < 0.15 && off[1] < 0.6, "{off:?} off");
            assert!(gained[1].max(later[1]) < 0.05, "a step gains {gained:?}, {later:?} J");
            assert!(rest.v.length() < 1e-3 && rest.w.length() < 1e-3, "goes on at {} and {}", rest.v, rest.w);
            if (turns, drop) == (0.0, 0.0) {
                let should = speed * speed / (2.0 * FRICTION * G);
                assert!((far / should - 1.0).abs() < 3e-3, "slides {far} m of {should}");
            }
        }
    }
}

fn template() -> Arc<BodyTemplate> {
    let (body, _) = Rigid::car(DQuat::IDENTITY, DVec3::ZERO, DVec3::ZERO).reads();
    Arc::new(BodyTemplate::of_body(&body, None).expect("the box has a volume"))
}

/// A car into something loose, on up to four points at once: what one loses the other gets.
#[test]
fn a_prop_takes_what_the_car_loses() {
    const DT: f64 = 1.0 / 720.0;
    let shape = template();
    let props = [
        ("a crate", 15.0, [0.3, 0.3, 0.3]),
        ("a post", 40.0, [0.08, 0.08, 0.75]),
        ("a bale", 250.0, [0.6, 0.4, 0.3]),
        ("a block", 2000.0, [0.4, 0.4, 0.6]),
    ];
    for (name, mass, half) in props {
        for (speed, yaw, leans) in [(5.0, 0.0, 0.0), (15.0, 0.3, 0.0), (30.0, 0.0, 0.0), (30.0, 0.6, -0.4)] {
            let car = Rigid::car(DQuat::IDENTITY, DVec3::NEG_Y * speed, DVec3::Z * 0.3);
            let half = DVec3::from_array(half);
            let square = half * half;
            let inv_inertia = 3.0 / (mass * (DVec3::splat(square.element_sum()) - square));
            let q = DQuat::from_rotation_z(yaw) * DQuat::from_rotation_x(leans);
            let corners: Vec<DVec3> = (0..8)
                .map(|k| half * (DVec3::new((k & 1) as f64, (k >> 1 & 1) as f64, (k >> 2) as f64) * 2.0 - 1.0))
                .collect();
            // Before the nose, right of its middle, 3 mm in: under the depth that is worked off in the pose.
            let reach = corners.iter().map(|&c| (q * c).y).fold(0.0, f64::max);
            let cg = DVec3::new(-0.2, -BOX[1].y - reach + 3e-3, -0.1);
            let prop = Rigid { cg, q, v: DVec3::NEG_Z * G * DT, w: DVec3::ZERO, inv_mass: 1.0 / mass, inv_inertia };
            let corners: Vec<[f32; 3]> = corners.iter().map(|c| c.as_vec3().to_array()).collect();
            let mut props = Props::of([PropObject {
                placement: Placement {
                    key: 1,
                    vertices: &corners,
                    orientation: q.as_quat().to_array(),
                    position: cg.as_vec3().to_array(),
                },
                inverse_mass: 1.0 / mass as f32,
                inverse_inertia: inv_inertia.as_vec3().to_array(),
                sleep: None,
                handle: 1,
            }]);
            let (body, pose) = car.reads();
            let now = BodyShape::of(&shape, &pose);
            let (low, high) = now.bounds();
            let contacts = find(&now, None, &[], &Scenery::default(), &props.near(low, high));
            let mut solver = Body::of(&body, &pose);
            let hit = props.step(DT as f32, Some((&mut solver, &contacts)), &Nowhere, &Scenery::default());
            // The car takes the impulses, the prop the opposite ones.
            let mut ours = [car, prop];
            for (_, p, j) in &hit.impulses {
                ours[0].push(p.as_dvec3(), j.as_dvec3());
                ours[1].push(p.as_dvec3(), -j.as_dvec3());
            }
            // What the prop did, by its pose.
            let moved = props.moved().next().expect("the prop moves");
            let turn = DQuat::from_array(moved.orientation.map(f64::from)) * q.inverse();
            let v = (DVec3::from_array(moved.position.map(f64::from)) - cg) / DT;
            let seen = Rigid { v, w: turn.xyz() * (2.0 / (turn.w * DT)), ..prop };
            let mut fine = [car, prop];
            let touches: Vec<Touch> =
                contacts.iter().map(|c| (c.point.as_dvec3(), c.normal.as_dvec3(), f64::from(c.friction))).collect();
            impact(&mut fine, &touches);
            let energy = |b: &[Rigid; 2]| b[0].energy() + b[1].energy();
            let (off, change, own) = (ours[0].off(&fine[0]), car.off(&fine[0]), seen.off(&ours[1]));
            let hit = format!("{name} at {speed} m/s, turned {yaw} and {leans}");
            eprintln!(
                "{hit}: {} points, the car {off:.3?} off {change:.2?}, {name} {:.2?} off {:.2?}, its pose {own:.4?}",
                touches.len(),
                ours[1].off(&fine[1]),
                prop.off(&fine[1])
            );
            assert!(!touches.is_empty() && own[0].max(own[1]) < 2e-3, "{hit}: its pose goes {own:?} off its impulses");
            // One point is exact; several leave together, where the springs let them go one by one.
            assert!(off[0] < 0.01 + 0.05 * change[0] && off[1] < 0.01 + 0.03 * speed, "{hit}: {off:?} off");
            assert!(energy(&ours) < energy(&[car, prop]), "{hit} gains energy");
        }
    }
}
