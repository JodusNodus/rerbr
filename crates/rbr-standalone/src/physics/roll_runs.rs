//! Research probe (`--ignored`): the car rolling over and running into big terrain on made ground, against what real
//! rollovers do (`notes/vehicle-dynamics-evidence.md`): how fast a tumbling car slows, how fast it turns, how high it
//! hops, and how much of that hangs on things that must not matter (its heading, the step). Prints tables.

use std::sync::Arc;

use glam::{Mat3, Quat, Vec3};
use rbr_gameplay::control::CarControl;
use rerbr_car_contract::{CarPhysics, CarPose, GroundHit, SurfaceRead, WorldQuery};

use super::contacts::StageObjects;
use super::crash_runs::on_stage;
use super::physical::Physical;

const DT: f32 = 1.0 / 720.0;
const CELL: f32 = 2.0;

/// Ground of one material as a mesh over a height field in [`CELL`] squares, two triangles each.
pub struct Terrain {
    height: Arc<dyn Fn(f32, f32) -> f32 + Send + Sync>,
    class: u32,
}

impl Terrain {
    pub fn new(class: u32, height: impl Fn(f32, f32) -> f32 + Send + Sync + 'static) -> Terrain {
        Terrain { height: Arc::new(height), class }
    }

    fn over(&self, low: Vec3, high: Vec3, mut f: impl FnMut([Vec3; 3])) {
        let cell = |v: f32| (v / CELL).floor() as i32;
        let at = |i: i32, j: i32| {
            let (x, y) = (i as f32 * CELL, j as f32 * CELL);
            Vec3::new(x, y, (self.height)(x, y))
        };
        // A car thrown off at an absurd speed asks for the whole plane: end the run, not the machine's memory.
        let wide = (high - low).truncate();
        assert!(wide.is_finite() && wide.max_element() < 200.0, "a query over {low} to {high}");
        for i in cell(low.x)..=cell(high.x) {
            for j in cell(low.y)..=cell(high.y) {
                let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                // Wound as the stage's faces: `(v2 - v0) x (v1 - v0)` outward.
                f([a, c, b]);
                f([a, d, c]);
            }
        }
    }
}

impl WorldQuery for Terrain {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let (from, dir) = (Vec3::from_array(from), Vec3::from_array(dir));
        let to = from + dir * len;
        let mut best: Option<(f32, Vec3)> = None;
        self.over(from.min(to), from.max(to), |[a, b, c]| {
            let n = (c - a).cross(b - a).normalize();
            let rate = n.dot(dir);
            if rate >= -1e-6 {
                return;
            }
            let t = n.dot(a - from) / rate;
            let p = from + dir * t;
            let inside = [(a, b), (b, c), (c, a)].iter().all(|&(p0, p1)| n.dot((p - p0).cross(p1 - p0)) >= -1e-5);
            if (0.0..=len).contains(&t) && inside && best.is_none_or(|(s, _)| t < s) {
                best = Some((t, n));
            }
        });
        best.map(|(t, n)| GroundHit {
            point: (from + dir * t).to_array(),
            normal: n.to_array(),
            surface_tags: [self.class, self.class],
            surface_blend: 0.0,
            wetness: 0.0,
            soil_depth: self.surface(self.class).soil_depth,
            water_depth: None,
        })
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        SurfaceRead {
            class: tag,
            friction_static: 1.0,
            friction_kinetic: 0.8,
            wetness: 0.0,
            // Class 5 is grass here, not ice.
            soil_depth: if tag == 5 { 0.05 } else { 0.0 },
            resistance: 0.0,
        }
    }

    fn ground_triangles(&self, low: [f32; 3], high: [f32; 3], out: &mut Vec<[[f32; 3]; 3]>) {
        out.clear();
        let (low, high) = (Vec3::from_array(low), Vec3::from_array(high));
        self.over(low, high, |t| {
            let (l, h) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            if l.cmple(high).all() && h.cmpge(low).all() {
                out.push(t.map(|v| v.to_array()));
            }
        });
    }
}

/// How a run starts: over the ground at `at`, facing `heading` degrees about z from -y, rolled (`lean`) degrees with
/// its left side down, its nose down `dive` degrees, moving at `velocity`, turning at `spin` (world, rad/s).
#[derive(Clone, Copy, Default)]
struct Start {
    at: Vec3,
    heading: f32,
    lean: f32,
    dive: f32,
    velocity: Vec3,
    spin: Vec3,
}

/// What a run did.
#[derive(Clone, Copy, Debug, Default)]
struct Roll {
    /// The way over the ground and the time until it slowed under 0.5 m/s (or the run's end).
    distance: f32,
    time: f32,
    /// Its mean slowing, g, over the way, and over the first and the last third of the time.
    drag: f32,
    early: f32,
    late: f32,
    /// Quarter turns about its own long axis, the fastest it turned (deg/s) and the most one step changed that.
    quarters: f32,
    spin: f32,
    kick: f32,
    /// The highest its centre of gravity went over where it first hit, m.
    hop: f32,
    /// The hardest 50 ms, g; the most energy one step's impulses gave it (they may only take), J per kg, and the sum.
    peak: f32,
    gained: f32,
    given: f32,
    /// The most the wheels' step changed its turning (deg/s) and its energy (J per kg) in a step with contacts.
    wheels: f32,
    sprung: f32,
    end: Vec3,
    up: f32,
}

/// The kinetic energy the last step's impulses gave the car, J per kg, from its velocities after them, and the turning
/// (world, rad/s).
fn worked(p: &Physical) -> (f32, Vec3) {
    let body = p.car.collision_body();
    let r = Mat3::from_quat(Quat::from_array(p.car.pose().orientation));
    let (cg, v, w, _) = state(&p.car);
    let inertia = Vec3::new(body.inertia[1], body.inertia[0], body.inertia[2]);
    let (mut push, mut turn) = (Vec3::ZERO, Vec3::ZERO);
    for (at, j) in p.impulses() {
        let (at, j) = (Vec3::from_array(*at), Vec3::from_array(*j));
        push += j;
        turn += (at - cg).cross(j);
    }
    let own = r.transpose() * w;
    let was = own - r.transpose() * turn / inertia;
    let kinetic = |v: Vec3, w: Vec3| 0.5 * v.length_squared() + 0.5 * w.dot(w * inertia) / body.mass;
    (kinetic(v, own) - kinetic(v - push / body.mass, was), r * (own - was))
}

fn state(car: &dyn CarPhysics) -> (Vec3, Vec3, Vec3, f32) {
    let (body, pose) = (car.collision_body(), car.pose());
    let r = Mat3::from_quat(Quat::from_array(pose.orientation));
    let own = Vec3::from_array(body.angular_velocity);
    let (w, cg) = (r * own, Vec3::from_array(pose.to_world(body.cg)));
    let v = Vec3::from_array(pose.velocity) + w.cross(cg - Vec3::from_array(pose.position));
    let [roll, pitch, yaw] = body.inertia;
    let turning = 0.5 * (pitch * own.x * own.x + roll * own.y * own.y + yaw * own.z * own.z);
    let energy = 0.5 * v.length_squared() + turning / body.mass + 9.81 * cg.z;
    (cg, v, w, energy)
}

fn roll(p: &mut Physical, world: &mut Terrain, start: Start, dt: f32, seconds: f32) -> Roll {
    let turned = |deg: f32, axis: Vec3| Quat::from_axis_angle(axis, deg.to_radians());
    let q = turned(start.heading, Vec3::Z) * turned(start.dive, Vec3::X) * turned(start.lean, Vec3::Y);
    p.set_objects(StageObjects::default());
    let pose =
        CarPose { position: start.at.to_array(), orientation: q.to_array(), velocity: start.velocity.to_array() };
    p.place_at(pose, 0.0, None);
    // Turning from the start: a pair of opposite pushes about the centre of gravity.
    let body = p.car.collision_body();
    let inertia = Vec3::new(body.inertia[1], body.inertia[0], body.inertia[2]);
    let moment = q * ((q.inverse() * start.spin) * inertia);
    if moment.length() > 0.0 {
        let arm = moment.normalize().any_orthonormal_vector();
        let push = moment.cross(arm);
        let cg = Vec3::from_array(p.car.pose().to_world(body.cg));
        p.car.apply_impulse((cg + arm * 0.5).to_array(), push.to_array());
        p.car.apply_impulse((cg - arm * 0.5).to_array(), (-push).to_array());
    }
    let control = CarControl { flags: 0x04, gear: Some(1), ..CarControl::default() };
    let (first, v0, ..) = state(&p.car);
    let mut run = Roll::default();
    let (mut before, mut turned_by, mut touched) = (state(&p.car), 0.0f32, None);
    let mut speeds = vec![(0.0f32, v0)];
    let dump = std::env::var_os("PROBE_DUMP").is_some();
    // `PROBE_TRACE=t0,t1`: every step between, for one hit seen from close by.
    let trace = std::env::var("PROBE_TRACE").ok().and_then(|v| {
        let (a, b) = v.split_once(',')?;
        Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))
    });
    for k in 0..(seconds / dt) as usize {
        p.step(dt, control, world);
        if trace.is_some_and(|(a, b)| (a..b).contains(&((k + 1) as f32 * dt))) {
            let (cg, v, w, _) = state(&p.car);
            let push: Vec3 = p.impulses().iter().map(|(_, j)| Vec3::from_array(*j)).sum();
            println!(
                "    t {:.4} z {:.3} v {v:.2} w {w:.1} up {:.2} body {:.0} kN ({}, {:.3} m) loads {:.0?} kN travel {:.3?}",
                (k + 1) as f32 * dt,
                cg.z,
                (Quat::from_array(p.car.pose().orientation) * Vec3::Z).z,
                push.length() / dt / 1000.0,
                p.contacts().count,
                p.contacts().deepest,
                p.wheels().map(|w| w.load / 1000.0),
                p.wheels().map(|w| w.pose.strut_travel)
            );
        }
        let now = state(&p.car);
        let long = Quat::from_array(p.car.pose().orientation) * Vec3::Y;
        turned_by += now.2.dot(long) * dt;
        run.spin = run.spin.max(now.2.length().to_degrees());
        if p.contacts().count > 0 {
            let ground = *touched.get_or_insert(now.0.z);
            let (worked, struck) = worked(p);
            run.gained = run.gained.max(worked);
            run.given += worked.max(0.0);
            let kick = (now.2 - before.2).length().to_degrees();
            let own = now.3 - before.3 - worked;
            let wheels = (now.2 - before.2 - struck).length().to_degrees();
            run.wheels = run.wheels.max(wheels);
            run.sprung = run.sprung.max(own);
            if dump && (kick > 250.0 || own > 1.0) {
                println!(
                    "    t {:.4} kick {kick:.0} (wheels {wheels:.0}) energy: body {worked:.2} wheels {own:.2} v {:.1} -> {:.1} up {:.2}",
                    run.time,
                    before.1,
                    now.1,
                    (Quat::from_array(p.car.pose().orientation) * Vec3::Z).z
                );
                for c in p.found() {
                    println!("      {:?} n {:.2} depth {:.3} r {:.2}", c.source, c.normal, c.depth, c.point - now.0);
                }
                let w = p.wheels();
                println!("      loads {:.0?} travel {:.3?}", w.map(|w| w.load), w.map(|w| w.pose.strut_travel));
                for (at, j) in p.impulses() {
                    println!("      J {:.0} at {:.2}", Vec3::from_array(*j), Vec3::from_array(*at) - now.0);
                }
            }
            run.kick = run.kick.max(kick);
            run.hop = run.hop.max(now.0.z - ground);
        } else if let Some(ground) = touched {
            run.hop = run.hop.max(now.0.z - ground);
        }
        run.time = (k + 1) as f32 * dt;
        speeds.push((run.time, now.1));
        before = now;
        if now.1.length() < 0.5 && now.2.length() < 0.5 && touched.is_some() {
            break;
        }
    }
    let way = (before.0 - first).with_z(0.0);
    run.distance = way.length();
    run.end = way;
    run.quarters = turned_by.abs().to_degrees() / 90.0;
    run.up = (Quat::from_array(p.car.pose().orientation) * Vec3::Z).z;
    let level = |v: Vec3| v.with_z(0.0).length();
    let slowed = |from: f32, to: f32| {
        let at = |t: f32| speeds[((t * run.time / dt) as usize).min(speeds.len() - 1)];
        let ((t0, a), (t1, b)) = (at(from), at(to));
        (level(a) - level(b)) / (t1 - t0).max(1e-3) / 9.81
    };
    run.drag = (level(v0).powi(2) - level(before.1).powi(2)) / (2.0 * 9.81 * run.distance.max(0.01));
    (run.early, run.late) = (slowed(0.0, 0.33), slowed(0.67, 1.0));
    let window = ((0.05 / dt) as usize).max(1);
    run.peak = speeds.windows(window + 1).map(|w| (w[window].1 - w[0].1).length() / 0.05 / 9.81).fold(0.0, f32::max);
    run
}

fn print(name: &str, r: &Roll) {
    println!(
        "{name:<34} way {:5.1} m {:4.1} s drag {:.2} g ({:.2} -> {:.2}) quarters {:4.1} spin {:4.0} kick {:4.0} deg/s \
         hop {:4.2} m peak {:4.1} g wheels {:4.0} deg/s {:5.2} J/kg up {:5.2}",
        r.distance,
        r.time,
        r.drag,
        r.early,
        r.late,
        r.quarters,
        r.spin,
        r.kick,
        r.hop,
        r.peak,
        r.wheels,
        r.sprung,
        r.up
    );
}

fn spread(name: &str, runs: &[Roll]) {
    let of = |f: &dyn Fn(&Roll) -> f32| {
        let v: Vec<f32> = runs.iter().map(f).collect();
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
        format!("{mean:.2}±{sd:.2}")
    };
    println!(
        "{name:<34} n {} way {} drag {} early {} late {} quarters {} spin {} kick {} hop {} peak {} wheels {} {}",
        runs.len(),
        of(&|r| r.distance),
        of(&|r| r.drag),
        of(&|r| r.early),
        of(&|r| r.late),
        of(&|r| r.quarters),
        of(&|r| r.spin),
        of(&|r| r.kick),
        of(&|r| r.hop),
        of(&|r| r.peak),
        of(&|r| r.wheels),
        of(&|r| r.sprung)
    );
}

/// A car tripped at `speed` along +x: over on its leading side, turning.
fn tripped(speed: f32) -> Start {
    Start {
        at: Vec3::new(0.0, 0.0, 0.75),
        lean: 60.0,
        velocity: Vec3::new(speed, 0.0, 0.5),
        spin: Vec3::Y * 3.5,
        ..Start::default()
    }
}

/// The same start turned about z, so that everything but the solver's own axes is alike.
fn facing(start: Start, deg: f32) -> Start {
    let q = Quat::from_rotation_z(deg.to_radians());
    Start {
        heading: start.heading + deg,
        velocity: q * start.velocity,
        spin: q * start.spin,
        at: q * start.at,
        ..start
    }
}

/// `f` on the car the probe drives (`PROBE_CAR`), booted on its own: the parts below run side by side.
fn probe(f: impl FnOnce(&mut Physical) + Send) {
    let car = std::env::var("PROBE_CAR").unwrap_or_else(|_| "Ford_Fiesta_Rally2_ngp7".into());
    on_stage(504, &car, |p, _, _, _| f(p));
}

/// A tripped car at rally speeds (`PROBE_SPEED`: one of them) on one material, facing twelve ways.
fn trips(name: &str, class: u32) {
    let only: Option<f32> = std::env::var("PROBE_SPEED").ok().and_then(|v| v.parse().ok());
    probe(|p| {
        let mut flat = Terrain::new(class, |_, _| 0.0);
        for speed in [10.0, 15.0, 20.0, 25.0, 30.0].into_iter().filter(|s| only.is_none_or(|o| o == *s)) {
            let start = |k: i32| facing(tripped(speed), 7.0 + 30.0 * k as f32);
            let runs: Vec<Roll> = (0..12).map(|k| roll(p, &mut flat, start(k), DT, 15.0)).collect();
            spread(&format!("trip {name} {speed} m/s"), &runs);
        }
    });
}

#[test]
#[ignore]
fn roll_tarmac() {
    trips("tarmac", 2);
}

#[test]
#[ignore]
fn roll_gravel() {
    trips("gravel", 1);
}

#[test]
#[ignore]
fn roll_snow() {
    trips("snow", 3);
}

#[test]
#[ignore]
fn roll_steps() {
    probe(|p| {
        let mut flat = Terrain::new(1, |_, _| 0.0);
        for (name, dt) in [("1/2880", 1.0 / 2880.0), ("1/720", DT), ("7 ms", 0.007)] {
            let runs: Vec<Roll> =
                (0..6).map(|k| roll(p, &mut flat, facing(tripped(20.0), 60.0 * k as f32), dt, 15.0)).collect();
            spread(&format!("step {name}"), &runs);
        }
    });
}

#[test]
#[ignore]
fn roll_drops() {
    probe(|p| {
        let body = p.car.collision_body();
        println!("{:.0} kg, inertia {:?}, box {:?}", body.mass, body.inertia, body.shape);
        let mut flat = Terrain::new(1, |_, _| 0.0);
        // Flat on its roof, level: nothing may turn it.
        for deg in [0.0, 45.0, 90.0] {
            let start = Start { at: Vec3::Z * 3.0, lean: 180.0, ..Start::default() };
            print(&format!("roof drop facing {deg}"), &roll(p, &mut flat, facing(start, deg), DT, 4.0));
        }
        let wheels = Start { at: Vec3::Z * 2.0, ..Start::default() };
        print("wheels drop 2 m", &roll(p, &mut flat, wheels, DT, 4.0));
    });
}

#[test]
#[ignore]
fn roll_down_a_bank() {
    probe(|p| {
        // 30 m at 35 degrees, met at walking and at road speed.
        let mut bank = Terrain::new(5, |x, _| -(x.clamp(0.0, 42.0) * 35f32.to_radians().tan()));
        let only: Option<f32> = std::env::var("PROBE_SPEED").ok().and_then(|v| v.parse().ok()).filter(|v| *v > 0.0);
        for speed in [3.0, 12.0, 20.0].into_iter().filter(|s| only.is_none_or(|o| o == *s)) {
            for deg in [0.0, 30.0, 60.0, 90.0] {
                let at = Vec3::new(-2.0, 0.0, 0.7);
                let start = Start { at, heading: deg, velocity: Vec3::X * speed, ..Start::default() };
                print(&format!("down a bank {speed} m/s facing {deg}"), &roll(p, &mut bank, start, DT, 20.0));
            }
        }
    });
}

#[test]
#[ignore]
fn roll_into_a_bank() {
    probe(|p| {
        for (slope, rise) in [(30.0f32, 6.0f32), (45.0, 6.0), (60.0, 6.0), (45.0, 1.0)] {
            let k = slope.to_radians().tan();
            let mut bank = Terrain::new(1, move |x, _| ((x - 6.0) * k).clamp(0.0, rise));
            for speed in [15.0, 25.0] {
                for deg in [0.0f32, 45.0] {
                    let heading = 90.0 - deg;
                    let velocity = Quat::from_rotation_z(heading.to_radians()) * -Vec3::Y * speed;
                    let start = Start { at: Vec3::Z * 0.45, heading, velocity, ..Start::default() };
                    let r = roll(p, &mut bank, start, DT, 12.0);
                    print(&format!("bank {slope} deg {rise} m {speed} m/s at {deg}"), &r);
                }
            }
        }
    });
}

#[test]
#[ignore]
fn roll_hummocks() {
    probe(|p| {
        let rough = |x: f32, y: f32| 0.35 * ((x * 0.9).sin() + (y * 1.1 + 1.0).sin() * (x * 0.37).cos());
        let mut hummocks = Terrain::new(5, rough);
        let runs: Vec<Roll> = (0..12)
            .map(|k| {
                let start = facing(tripped(20.0), 7.0 + 30.0 * k as f32);
                roll(p, &mut hummocks, Start { at: start.at + Vec3::Z * 0.7, ..start }, DT, 15.0)
            })
            .collect();
        spread("trip hummocks 20 m/s", &runs);
        runs.iter().for_each(|r| print("  hummocks", r));
    });
}
