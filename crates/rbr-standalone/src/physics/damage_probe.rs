//! Research probe (`--ignored`): one car on a flat pad against synthetic fixed objects (pole, walls, rocks), kerbs and
//! drops, by speed: what the damage rules make of the same crash in different shapes. Prints tables; asserts nothing.

use std::collections::BTreeMap;

use glam::Vec3;
use rbr_gameplay::control::CarControl;
use rerbr_car_contract::{CarPhysics, CarPose, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_damage::state::at;
use rerbr_car_damage::DamageState;
use rerbr_car_physics::Effects;
use rerbr_contacts::{Placement, Scenery};

use super::contacts::StageObjects;
use super::crash_runs::on_stage;
use super::physical::Physical;

const DT: f32 = 1.0 / 720.0;

/// Flat tarmac at z = 0 with an optional raised strip (a kerb): `y` range, `x` range, height.
#[derive(Clone, Copy, Default)]
struct Pad {
    kerb: Option<([f32; 2], [f32; 2], f32)>,
    mesh: bool,
}

impl WorldQuery for Pad {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        if dir[2] >= -0.2 {
            return None;
        }
        let height = |x: f32, y: f32| match self.kerb {
            Some((ys, xs, h)) if (ys[0]..ys[1]).contains(&y) && (xs[0]..xs[1]).contains(&x) => h,
            _ => 0.0,
        };
        let z = height(from[0], from[1]);
        let t = (z - from[2]) / dir[2];
        if t < 0.0 || t > len {
            return None;
        }
        Some(GroundHit {
            point: std::array::from_fn(|a| from[a] + dir[a] * t),
            normal: [0.0, 0.0, 1.0],
            surface_tags: [2, 2],
            surface_blend: 0.0,
            wetness: 0.0,
            soil_depth: 0.0,
            water_depth: None,
        })
    }
    fn surface(&self, _tag: u32) -> SurfaceRead {
        SurfaceRead {
            class: 2,
            friction_static: 1.0,
            friction_kinetic: 0.8,
            wetness: 0.0,
            soil_depth: 0.0,
            resistance: 0.0,
        }
    }
    fn ground_triangles(&self, low: [f32; 3], high: [f32; 3], out: &mut Vec<[[f32; 3]; 3]>) {
        out.clear();
        if let Some((ys, xs, h)) = self.kerb {
            // The kerb's upright faces, each wound to face out.
            let c = [[xs[0], ys[1]], [xs[1], ys[1]], [xs[1], ys[0]], [xs[0], ys[0]]];
            for k in 0..4 {
                let ([ax, ay], [bx, by]) = (c[k], c[(k + 1) % 4]);
                if ax.max(bx) < low[0] || ax.min(bx) > high[0] || ay.max(by) < low[1] || ay.min(by) > high[1] {
                    continue;
                }
                let (a, b) = ([ax, ay, 0.0], [bx, by, 0.0]);
                let (at, bt) = ([ax, ay, h], [bx, by, h]);
                out.push([a, b, bt]);
                out.push([a, bt, at]);
            }
        }
        if self.mesh && low[2] < 0.1 {
            let e = 500.0;
            out.push([[-e, -e, 0.0], [e, e, 0.0], [e, -e, 0.0]]);
            out.push([[-e, -e, 0.0], [-e, e, 0.0], [e, e, 0.0]]);
        }
    }
}

fn block(centre: Vec3, half: Vec3, yaw_deg: f32) -> Vec<[f32; 3]> {
    let q = glam::Quat::from_rotation_z(yaw_deg.to_radians());
    let mut out = Vec::new();
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                out.push((centre + q * (Vec3::new(x, y, z) * half)).to_array());
            }
        }
    }
    out
}

/// A long wall met on the car's left front corner at `deg` from its way (body -y).
fn slant(left: f32, front: f32, deg: f32) -> Vec<[f32; 3]> {
    let (s, c) = deg.to_radians().sin_cos();
    let n = Vec3::new(-c, s, 0.0);
    block(Vec3::new(left + 0.02, front - 0.3, 1.0) - n * 0.5, Vec3::new(0.5, 25.0, 1.5), -deg)
}

fn rock(x: f32, front: f32, height: f32) -> Vec<[f32; 3]> {
    block(Vec3::new(x, front - 0.2, 0.0), Vec3::new(0.2, 0.2, height), 0.0)
}

fn pole(centre: Vec3, radius: f32) -> Vec<[f32; 3]> {
    (0..12)
        .flat_map(|k| {
            let a = k as f32 * std::f32::consts::TAU / 12.0;
            [-0.5f32, 3.0].map(|z| [centre.x + radius * a.cos(), centre.y + radius * a.sin(), z])
        })
        .collect()
}

fn objects(vertices: Option<&[[f32; 3]]>) -> StageObjects {
    let place =
        vertices.map(|v| Placement { key: 1, vertices: v, orientation: [0.0, 0.0, 0.0, 1.0], position: [0.0; 3] });
    StageObjects { fixed: std::sync::Arc::new(Scenery::of(place)), ..StageObjects::default() }
}

fn bounds(p: &Physical) -> (Vec3, Vec3) {
    let h = p.car.body_hull().expect("a hull");
    let f = |a: Vec3, b: &[f32; 3]| a.min(Vec3::from_array(*b));
    let g = |a: Vec3, b: &[f32; 3]| a.max(Vec3::from_array(*b));
    (h.iter().fold(Vec3::splat(f32::MAX), f), h.iter().fold(Vec3::splat(f32::MIN), g))
}

#[derive(Default)]
struct Run {
    v_before: f32,
    dv: f32,
    hit_steps: usize,
    strongest: f32,
    in_step: usize,
    sum_step: f32,
    peak_g: f32,
    zones: BTreeMap<(u8, u8), f32>,
}

fn drive(p: &mut Physical, pad: &mut dyn WorldQuery, start: CarPose, dt: f32, seconds: f32) -> Run {
    drive_past(p, pad, start, dt, seconds, f32::MAX)
}

/// [`drive`], ended `past` s after the first contact.
fn drive_past(p: &mut Physical, pad: &mut dyn WorldQuery, start: CarPose, dt: f32, seconds: f32, past: f32) -> Run {
    p.place_at(start, 0.0, None);
    let mass = p.car.body().mass;
    let mut run = Run::default();
    let control = CarControl { flags: 0x04, gear: Some(1), ..CarControl::default() };
    let mut before = Vec3::from_array(p.pose().velocity);
    let mut first = None;
    let mut left = past;
    for _ in 0..(seconds / dt) as usize {
        if first.is_some() {
            left -= dt;
        }
        if left <= 0.0 {
            break;
        }
        p.step(dt, control, pad);
        let now = Vec3::from_array(p.pose().velocity);
        let imp = p.impulses().to_vec();
        if !imp.is_empty() {
            let v0 = *first.get_or_insert(before);
            run.v_before = v0.length();
            run.dv = run.dv.max((now - v0).length());
            run.hit_steps += 1;
            let sum: Vec3 = imp.iter().map(|(_, j)| Vec3::from_array(*j)).sum();
            if sum.length() > run.sum_step {
                (run.sum_step, run.in_step) = (sum.length(), imp.len());
                run.peak_g = sum.length() / mass / dt / 9.81;
            }
            let pose = p.car.pose();
            let q = glam::Quat::from_array(pose.orientation).inverse();
            for (at, j) in &imp {
                let j = Vec3::from_array(*j).length();
                run.strongest = run.strongest.max(j);
                let local = q * (Vec3::from_array(*at) - Vec3::from_array(pose.position));
                let hit = p.damage().unwrap().zones().probe(local.to_array());
                let e = run.zones.entry(hit).or_default();
                *e = e.max(j);
            }
        }
        before = now;
    }
    run
}

fn words(s: &DamageState) -> String {
    let mut out = Vec::new();
    let r = |w: u32, k: u32| s.f32(at::WHEEL_RECORD + 0x38 * w + k);
    if !s.engine_alive() {
        out.push("ENGINE-DEAD".to_string());
    }
    if s.radiator_damage() > 0.0 {
        out.push(format!("rad {:.2}", s.radiator_damage()));
    }
    if !s.water_pump_ok() {
        out.push("pump".into());
    }
    if s.oil_pressure() < 1.0 {
        out.push(format!("oil {:.2}", s.oil_pressure()));
    }
    if s.oil_cooler_damage() > 0.0 {
        out.push(format!("oilc {:.2}", s.oil_cooler_damage()));
    }
    if s.f32(at::GEARBOX) < 1.0 {
        out.push(format!("gbox {:.2}", s.f32(at::GEARBOX)));
    }
    if s.f32(at::CLUTCH) < 1.0 {
        out.push(format!("clutch {:.1}", s.f32(at::CLUTCH)));
    }
    if s.u32(at::GEAR_ACTUATOR) == 0 {
        out.push("NO-SHIFT".into());
    }
    if s.u32(at::STARTER) == 0 {
        out.push("starter".into());
    }
    if s.u32(at::BRAKE_CIRCUIT) == 0 {
        out.push("FRONT-BRAKES".into());
    }
    for g in 0..3 {
        if s.u32(at::DIFFERENTIAL + 8 * g) == 0 {
            out.push(format!("diff{g}"));
        }
    }
    for w in 0..4u32 {
        let n = ["LF", "RF", "LR", "RR"][w as usize];
        if s.u32(at::DRIVESHAFT + 0xC * w) == 0 {
            out.push(format!("shaft{n}"));
        }
        for (k, what) in [(0, "mountUp"), (4, "mountSide"), (8, "rod"), (0xC, "ARM"), (0x10, "hub")] {
            if r(w, k).abs() > 0.005 {
                out.push(format!("{what}{n} {:.2}", r(w, k)));
            }
        }
        if s.tyre_deflation(w as usize) > 0.0 {
            out.push(format!("tyre{n} {:.2}", s.tyre_deflation(w as usize)));
        }
        if s.u32(at::HINGED_LOCK + 0xC * w) == 0 {
            out.push(format!("latch{w}"));
        }
        if s.u32(at::HINGED_BODY + 0xC * w) == 0 {
            out.push(format!("hinge{w}"));
        }
        if s.u32(at::BODY_STATE + 4 * w) != 0 {
            out.push(format!("body{w}:{}", s.u32(at::BODY_STATE + 4 * w)));
        }
    }
    out.join(", ")
}

fn dents(s: &DamageState) -> String {
    (0..64).filter(|&z| s.dent(z) > 0.02).map(|z| format!("{z}:{:.2}", s.dent(z))).collect::<Vec<_>>().join(" ")
}

/// The car undamaged at the damage `level`; `PROBE_LEVEL` (0 to 3) runs every probe at that level instead.
fn fresh(p: &mut Physical, level: u32) {
    let level = std::env::var("PROBE_LEVEL").ok().and_then(|v| v.parse().ok()).unwrap_or(level);
    // The whole restart first: the heat model keeps a dead engine, the tyres their air, until a placement.
    p.place(None);
    let d = p.damage().unwrap().at_level(level);
    p.set_damage(d);
}

/// The car settled on the pad: its pose at rest.
fn settled(p: &mut Physical, pad: &mut Pad) -> CarPose {
    p.set_objects(objects(None));
    let z = p.car.origin_height_at_init() + 0.02;
    let pose = CarPose { position: [0.0, 0.0, z], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] };
    p.place_at(pose, 0.0, Some((pad, DT)));
    let mut q = p.car.pose();
    q.velocity = [0.0; 3];
    q
}

fn cars() -> Vec<(u32, String)> {
    match std::env::var("PROBE_CARS") {
        Ok(v) => v.split(',').map(|c| (504, c.to_string())).collect(),
        Err(_) => vec![(504, "Ford_Fiesta_Rally2_ngp7".into())],
    }
}

#[test]
#[ignore]
fn matrix() {
    for (rsf, car) in cars() {
        on_stage(rsf, &car, |p, _, _, _| {
            let mut pad = Pad::default();
            let rest = settled(p, &mut pad);
            let (lo, hi) = bounds(p);
            let mass = p.car.body().mass;
            let wheels = p.car.wheels().map(|w| w.pose.centre());
            println!(
                "CAR {car} mass {mass:.0} hull {lo:.2?} {hi:.2?} wheels {wheels:.2?} origin z {:.3} factor {:.3}",
                rest.position[2],
                mass * 0.000714
            );
            let gap = 0.5;
            let front = lo.y - gap;
            let half = 0.5 * (hi.x - lo.x);
            let wall = |x0: f32, x1: f32| {
                block(Vec3::new(0.5 * (x0 + x1), front - 0.5, 1.0), Vec3::new(0.5 * (x1 - x0), 0.5, 1.5), 0.0)
            };
            let wheel_y = wheels[0][1];
            type Case = (&'static str, Vec<[f32; 3]>, [f32; 2]);
            let cases: Vec<Case> = vec![
                ("wall full", wall(-5.0, 5.0), [0.0, -1.0]),
                ("wall 40% left", wall(half * 0.2, 5.0), [0.0, -1.0]),
                ("pole centre", pole(Vec3::new(0.0, front - 0.15, 0.0), 0.15), [0.0, -1.0]),
                ("pole 0.4 left", pole(Vec3::new(0.4, front - 0.15, 0.0), 0.15), [0.0, -1.0]),
                ("pole 0.7 left", pole(Vec3::new(0.7, front - 0.15, 0.0), 0.15), [0.0, -1.0]),
                ("pole 0.85 left", pole(Vec3::new(0.85, front - 0.15, 0.0), 0.15), [0.0, -1.0]),
                ("wall 45deg", slant(hi.x, front, 45.0), [0.0, -1.0]),
                ("wall 30deg", slant(hi.x, front, 30.0), [0.0, -1.0]),
                ("wall 15deg", slant(hi.x, front, 15.0), [0.0, -1.0]),
                ("rear wall", block(Vec3::new(0.0, hi.y + gap + 0.5, 1.0), Vec3::new(5.0, 0.5, 1.5), 0.0), [0.0, 1.0]),
                ("side pole door", pole(Vec3::new(hi.x + 0.1 + 0.15, 0.5 * (lo.y + hi.y), 0.0), 0.15), [1.0, 0.0]),
                ("side pole FL wheel", pole(Vec3::new(hi.x + 0.1 + 0.15, wheel_y, 0.0), 0.15), [1.0, 0.0]),
                (
                    "side block 0.20 high",
                    block(Vec3::new(hi.x + 0.1 + 0.5, 0.0, 0.0), Vec3::new(0.5, 6.0, 0.20), 0.0),
                    [1.0, 0.0],
                ),
                (
                    "side block 0.30 high",
                    block(Vec3::new(hi.x + 0.1 + 0.5, 0.0, 0.0), Vec3::new(0.5, 6.0, 0.30), 0.0),
                    [1.0, 0.0],
                ),
                ("rock 0.10 FL wheel", rock(wheels[0][0], front, 0.10), [0.0, -1.0]),
                ("rock 0.15 FL wheel", rock(wheels[0][0], front, 0.15), [0.0, -1.0]),
                ("rock 0.20 FL wheel", rock(wheels[0][0], front, 0.20), [0.0, -1.0]),
                ("rock 0.30 FL wheel", rock(wheels[0][0], front, 0.30), [0.0, -1.0]),
            ];
            for (name, shape, dir) in &cases {
                println!("== {name}");
                for kmh in [5.0f32, 10.0, 20.0, 30.0, 40.0, 60.0, 80.0, 100.0] {
                    let v = kmh / 3.6;
                    fresh(p, 3);
                    p.set_objects(objects(Some(shape)));
                    let start = CarPose { velocity: [dir[0] * v, dir[1] * v, 0.0], ..rest };
                    let r = drive(p, &mut pad, start, DT, (2.0 * gap / v + 0.6).min(3.0));
                    let s = p.damage().unwrap().state().clone();
                    let zones: Vec<String> = r.zones.iter().map(|((t, z), j)| format!("t{t}/z{z}:{j:.0}")).collect();
                    println!(
                        "{kmh:>4.0} | v {:.1} dv {:.1} | steps {} strongest {:.0} step sum {:.0} of {} pts | {:.0} g | {} | {} | dents {} | zones {}",
                        r.v_before, r.dv, r.hit_steps, r.strongest, r.sum_step, r.in_step, r.peak_g,
                        if s.drivable() { "drivable" } else { "OUT" }, words(&s), dents(&s), zones.join(" ")
                    );
                }
            }
        });
    }
}

/// The same crash at other steps.
#[test]
#[ignore]
fn steps() {
    let (rsf, car) = cars().remove(0);
    on_stage(rsf, &car, |p, _, _, _| {
        let mut pad = Pad::default();
        let rest = settled(p, &mut pad);
        let (lo, _) = bounds(p);
        let shape = pole(Vec3::new(0.0, lo.y - 0.65, 0.0), 0.15);
        let wall = block(Vec3::new(0.0, lo.y - 1.0, 1.0), Vec3::new(5.0, 0.5, 1.5), 0.0);
        for (what, shape) in [("pole", &shape), ("wall", &wall)] {
            for kmh in [20.0f32, 40.0] {
                for dt in [0.007, 1.0 / 360.0, DT, 1.0 / 1440.0, 1.0 / 2880.0] {
                    fresh(p, 3);
                    p.set_objects(objects(Some(shape)));
                    let start = CarPose { velocity: [0.0, -kmh / 3.6, 0.0], ..rest };
                    let r = drive(p, &mut pad, start, dt, 0.6);
                    let s = p.damage().unwrap().state().clone();
                    println!(
                        "{what} {kmh} dt {dt:.5}: strongest {:.0} steps {} pts {} dv {:.2} | {}",
                        r.strongest,
                        r.hit_steps,
                        r.in_step,
                        r.dv,
                        words(&s)
                    );
                }
            }
        }
    });
}

/// Kerbs under the left wheels and drops onto the wheels, roof and side: the wheel-load rules' peaks and what they wear.
#[test]
#[ignore]
fn wheels() {
    for (rsf, car) in cars() {
        on_stage(rsf, &car, |p, _, _, _| {
            let mut pad = Pad::default();
            let rest = settled(p, &mut pad);
            println!("CAR {car}");
            for h in [0.05f32, 0.10, 0.15, 0.20] {
                for kmh in [30.0f32, 60.0, 90.0, 120.0] {
                    fresh(p, 3);
                    p.set_objects(objects(None));
                    let mut world = Pad { kerb: Some(([-60.0, -6.0], [0.0, 50.0], h)), mesh: false };
                    let start = CarPose { velocity: [0.0, -kmh / 3.6, 0.0], ..rest };
                    let r = drive(p, &mut world, start, DT, 1.0);
                    let peaks = p.damage().unwrap().peaks();
                    let s = p.damage().unwrap().state().clone();
                    println!("kerb {h:.2} m {kmh:>3.0} km/h: mount {:.2} hub {:.2} rod {:.2} pinch {:.2} cuts {} body {} | {}", peaks.top_mount, peaks.hub, peaks.rod, peaks.pinch, peaks.punctures, r.hit_steps, words(&s));
                }
            }
            for (what, roll) in [("wheels", 0.0f32), ("roof", 180.0), ("side", 90.0)] {
                for h in [0.5f32, 1.0, 1.5, 2.0, 3.0] {
                    for kmh in [0.0f32, 70.0] {
                        fresh(p, 3);
                        p.set_objects(objects(None));
                        let mut world = Pad { kerb: None, mesh: true };
                        let q = glam::Quat::from_rotation_y(roll.to_radians());
                        let lift = if roll == 0.0 { 0.0 } else { 1.3 };
                        let start = CarPose {
                            position: [0.0, 0.0, rest.position[2] + h + lift],
                            orientation: q.to_array(),
                            velocity: [0.0, -kmh / 3.6, 0.0],
                        };
                        let r = drive(p, &mut world, start, DT, 2.0);
                        let peaks = p.damage().unwrap().peaks();
                        let s = p.damage().unwrap().state().clone();
                        println!("drop {what} {h:.1} m {kmh:>2.0} km/h: mount {:.2} hub {:.2} rod {:.2} pinch {:.2} cuts {} | body steps {} strongest {:.0} | {} {} | dents {}", peaks.top_mount, peaks.hub, peaks.rod, peaks.pinch, peaks.punctures, r.hit_steps, r.strongest, if s.drivable() { "drivable" } else { "OUT" }, words(&s), dents(&s));
                    }
                }
            }
            // Sliding sideways off a slide into a kerb: the wheels pass it (a ground step), its face is no contact.
            for h in [0.10f32, 0.15] {
                for kmh in [10.0f32, 20.0, 40.0] {
                    fresh(p, 3);
                    p.set_objects(objects(None));
                    let mut world = Pad { kerb: Some(([-60.0, 60.0], [1.2, 50.0], h)), mesh: false };
                    let start = CarPose { velocity: [kmh / 3.6, 0.0, 0.0], ..rest };
                    let _ = drive(p, &mut world, start, DT, 1.0);
                    let peaks = p.damage().unwrap().peaks();
                    let s = p.damage().unwrap().state().clone();
                    println!("side kerb {h:.2} m {kmh:>3.0} km/h: mount {:.2} hub {:.2} rod {:.2} pinch {:.2} cuts {} | v after {:.2?} | {}", peaks.top_mount, peaks.hub, peaks.rod, peaks.pinch, peaks.punctures, p.pose().velocity, words(&s));
                }
            }
        });
    }
}

/// What a wheel does against rocks, kerbs and posts at each level: the speed lost, what gave and what broke.
/// `PROBE_WHAT` picks the cases whose name holds it.
#[test]
#[ignore]
fn obstacles() {
    let what = std::env::var("PROBE_WHAT").unwrap_or_default();
    for (rsf, car) in cars() {
        on_stage(rsf, &car, |p, _, _, _| {
            let mut pad = Pad::default();
            let rest = settled(p, &mut pad);
            let wheel = p.car.wheels()[0].pose.centre();
            let (_, hi) = bounds(p);
            println!("CAR {car} wheel {wheel:.2?}");
            enum Shape {
                Rock(f32),
                Kerb(f32),
                SideKerb(f32),
                Post,
            }
            let mut cases: Vec<(String, Shape)> = Vec::new();
            cases.extend([0.10f32, 0.15, 0.20, 0.25].map(|h| (format!("rock {h:.2}"), Shape::Rock(h))));
            cases.extend([0.05f32, 0.10, 0.15, 0.20].map(|h| (format!("kerb {h:.2}"), Shape::Kerb(h))));
            cases.extend([0.10f32, 0.15].map(|h| (format!("side kerb {h:.2}"), Shape::SideKerb(h))));
            cases.push(("side post".into(), Shape::Post));
            for (name, shape) in cases.iter().filter(|(n, _)| n.contains(&what)) {
                for kmh in [10.0f32, 20.0, 40.0, 60.0, 90.0, 120.0] {
                    for level in [3u32, 2, 1] {
                        fresh(p, level);
                        let v = kmh / 3.6;
                        let (mut world, mut solid, mut way) = (Pad::default(), None, [0.0, -1.0]);
                        match *shape {
                            Shape::Rock(h) => solid = Some(rock(wheel[0], -3.0, h)),
                            Shape::Kerb(h) => world.kerb = Some(([-60.0, -3.0], [0.0, 50.0], h)),
                            Shape::SideKerb(h) => {
                                (world.kerb, way) = (Some(([-60.0, 60.0], [1.4, 50.0], h)), [1.0, 0.0])
                            }
                            Shape::Post => {
                                solid = Some(pole(Vec3::new(hi.x + 0.45, wheel[1], 0.0), 0.15));
                                way = [1.0, 0.0];
                            }
                        }
                        p.set_objects(objects(solid.as_deref()));
                        p.place_at(CarPose { velocity: [way[0] * v, way[1] * v, 0.0], ..rest }, 0.0, None);
                        let control = CarControl { flags: 0x04, gear: Some(1), ..CarControl::default() };
                        let (mut give, mut body, mut rise) = (0.0f32, 0usize, 0.0f32);
                        let mut slowest = 0.0f64;
                        let (mut pull, mut speed) = (0.0f32, p.pose().speed());
                        // The most the push turns the steering wheel each way, N m at the rim, and for how long it is felt.
                        let (mut kick, mut felt) = ([0.0f32; 2], 0usize);
                        let (start, height) = (speed, p.pose().position[2]);
                        for _ in 0..(((6.0 / v).clamp(0.6, 2.5)) / DT) as usize {
                            let begun = std::time::Instant::now();
                            p.step(DT, control, &mut world);
                            slowest = slowest.max(begun.elapsed().as_secs_f64() * 1e3);
                            give += p.car.arm_bend()[0];
                            body += usize::from(!p.impulses().is_empty());
                            let push = p.car.steer_parts().iter().map(|w| w[4]).sum::<f32>() / std::f32::consts::TAU;
                            kick = [kick[0].min(push), kick[1].max(push)];
                            felt += usize::from(push.abs() > 1.0);
                            rise = rise.max(p.pose().position[2] - height);
                            let now = p.pose().speed();
                            pull = pull.max((speed - now) / DT / 9.81);
                            speed = now;
                        }
                        let axle = Vec3::from_array(p.car.wheels()[0].pose.axle);
                        let s = p.damage().unwrap().state().clone();
                        let peaks = p.damage().unwrap().peaks();
                        println!(
                            "{name} {kmh:>3.0} L{level}: {slowest:.1} ms v {start:.1}->{speed:.1} pull {pull:.0} g give {:.0} mm rise {:.0} mm body {body} kick {:.0}..{:.0} N m {:.0} ms pinch {:.1} cuts {} camber {:+.1} toe-out {:+.1} | {} {}",
                            give * 1e3, rise * 1e3, kick[0], kick[1], felt as f32 * DT * 1e3, peaks.pinch, peaks.punctures,
                            -axle.z.asin().to_degrees(), (axle.y / axle.x).atan().to_degrees(),
                            if s.drivable() { "" } else { "OUT" }, words(&s)
                        );
                    }
                }
            }
        });
    }
}

/// Whether every installed car's linkages still close with their parts damaged to the full, and what a full bend does to the
/// wheels. `PROBE_SHARD` `i/n`: every n-th car from the i-th.
#[test]
#[ignore]
fn every_installed_car_bent() {
    use std::path::PathBuf;
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let (Some(root), Some(ngp)) = (env("RBR_RSF"), env("RBR_NGP_PHYSICS")) else { return };
    let shard = std::env::var("PROBE_SHARD").unwrap_or("0/1".into());
    let (i, n) = shard.split_once('/').map(|(i, n)| (i.parse().unwrap(), n.parse().unwrap())).unwrap();
    let mut names: Vec<String> = std::fs::read_dir(root.join("rsfdata/cars"))
        .unwrap()
        .filter_map(|e| e.ok()?.path().file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    for name in names.iter().skip(i).step_by(n) {
        let argv = format!(
            "--autopilot /tmp/x --boot --rsf-stage 504 --rsf-car {name} --physics physical --ngp-physics {}",
            ngp.display()
        );
        let mut args =
            crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root.clone())).unwrap();
        let line = super::on_big_stack(move || {
            let data = rbr_formats::data::Data::new(args.data.clone(), env("RBR_PATCH"));
            let rsf = args.rsf.clone().unwrap();
            let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
            args.stage = rsf.stage(weather.letter_char());
            let stage = crate::stage::stage_data(&data, &args.stage, rbr_formats::car_pack::SLOT).unwrap();
            let (_, race) = crate::race::race(&args, data, &stage, rbr_formats::car_pack::SLOT).ok()?;
            let chosen = super::physical::race_car(&race, None).ok()?;
            let mut car = super::physical::build(&race, &chosen, crate::profile::Profile::PHYSICAL.engine).ok()?;
            let look = |car: &rerbr_car_physics::Car| {
                [0, 2].map(|w| {
                    let p = car.kinematics(w).at(0.0, 0.0);
                    let s = p.spin_axis;
                    format!(
                        "x {:+.3} camber {:+.1} toe-in {:+.1}",
                        p.centre.x,
                        -s.z.asin().to_degrees(),
                        s.x.atan2(s.y.abs()).to_degrees()
                    )
                })
            };
            let mut out = format!("{:?} {:?} {:?}", car.kinematics(0).source, car.kinematics(2).source, look(&car));
            let mut fx = Effects::NONE;
            fx.control_arm = [0.99; 4];
            let started = std::time::Instant::now();
            out += &format!(" | arm {:?} {:?}", car.set_damage_effects(fx).err(), look(&car));
            out += &format!(" {:.2} ms", started.elapsed().as_secs_f64() * 1e3 / 4.0);
            fx.top_mount = [[1.0; 2]; 4];
            fx.steering_rod = [1.0; 4];
            out += &format!(" | all {:?} {:?}", car.set_damage_effects(fx).err(), look(&car));
            Some(out)
        });
        println!("BENT {name}: {}", line.ok().flatten().unwrap_or("does not build".into()));
    }
}

/// What each effect does to the car: hands off from 25 m/s for 3 s coasting, then the same braking.
#[test]
#[ignore]
fn effects() {
    for (rsf, car) in cars() {
        on_stage(rsf, &car, |p, _, _, _| {
            let mut pad = Pad::default();
            let rest = settled(p, &mut pad);
            println!("CAR {car}");
            let mut cases: Vec<(&str, Effects)> = vec![("none", Effects::NONE)];
            let with = |f: &dyn Fn(&mut Effects)| {
                let mut e = Effects::NONE;
                f(&mut e);
                e
            };
            cases.push(("LF mount side 1", with(&|e| e.top_mount[0][1] = 1.0)));
            cases.push(("LF mount side .5", with(&|e| e.top_mount[0][1] = 0.5)));
            cases.push(("LF mount up 1", with(&|e| e.top_mount[0][0] = 1.0)));
            cases.push(("LF rod 1", with(&|e| e.steering_rod[0] = 1.0)));
            cases.push(("LF rod .3", with(&|e| e.steering_rod[0] = 0.3)));
            cases.push(("LF arm .3", with(&|e| e.control_arm[0] = 0.3)));
            cases.push(("LF arm .99", with(&|e| e.control_arm[0] = 0.99)));
            cases.push(("LF arm broken", with(&|e| e.control_arm[0] = 1.0)));
            cases.push(("LR arm broken", with(&|e| e.control_arm[2] = 1.0)));
            cases.push(("LR rod 1", with(&|e| e.steering_rod[2] = 1.0)));
            cases.push(("LR mount side 1", with(&|e| e.top_mount[2][1] = 1.0)));
            cases.push(("LF hub 1", with(&|e| e.hub[0] = -1.0)));
            cases.push((
                "LF all 1",
                with(&|e| {
                    e.top_mount[0] = [1.0; 2];
                    e.steering_rod[0] = 1.0;
                    e.hub[0] = -1.0;
                }),
            ));
            cases.push(("front brakes gone", with(&|e| e.front_brake_circuit_gone = true)));
            cases.push(("LF shaft gone", with(&|e| e.driveshaft_gone[0] = true)));
            for (name, fx) in cases {
                fresh(p, 0);
                p.set_objects(objects(None));
                let mut line = format!("{name:<18}");
                for brake in [0.0f32, 0.6] {
                    p.car.set_damage_effects(fx).unwrap_or_else(|e| println!("  {name}: {e}"));
                    p.place_at(CarPose { velocity: [0.0, -25.0, 0.0], ..rest }, 0.0, None);
                    // The car's own gear numbers here (0 neutral), not NGP's.
                    let control = CarControl { flags: 0x04, gear: Some(0), brake, ..CarControl::default() };
                    let mut dist = 0.0f32;
                    for k in 0..(2.5 / DT) as usize {
                        p.car.step(DT, &control, &mut pad);
                        if k as f32 * DT < 2.5 {
                            dist = -p.pose().position[1];
                        }
                    }
                    let q = p.pose();
                    let f = q.rotate([0.0, -1.0, 0.0]);
                    let ax: Vec<String> = p.car.wheels()[..1]
                        .iter()
                        .map(|w| {
                            let a = Vec3::from_array(w.pose.axle);
                            format!("camber {:.1} toe {:.1}", a.z.asin().to_degrees(), (a.y / a.x).atan().to_degrees())
                        })
                        .collect();
                    line += &format!(
                        " | brake {brake}: across {:+.2} m heading {:+.1} deg dist {dist:.1} v {:.1} {}",
                        q.position[0],
                        f[0].atan2(-f[1]).to_degrees(),
                        q.speed(),
                        ax.join("")
                    );
                }
                // On half throttle in first from 3 m/s for 5 s, steered to hold the way it starts.
                p.place_at(CarPose { velocity: [0.0, -3.0, 0.0], ..rest }, 0.0, None);
                for k in 0..(5.0 / DT) as usize {
                    let select = if k == 0 { 0x04 } else { 0 };
                    let f = p.pose().rotate([0.0, -1.0, 0.0]);
                    let away = CarControl {
                        flags: select,
                        gear: Some(1),
                        throttle: 0.5,
                        steering: (3.0 * f[0].atan2(-f[1])).clamp(-1.0, 1.0),
                        ..CarControl::default()
                    };
                    p.car.step(DT, &away, &mut pad);
                }
                let q = p.pose();
                let f = q.rotate([0.0, -1.0, 0.0]);
                line += &format!(
                    " | away: {:.1} m/s after 5 s, heading {:+.0} deg",
                    q.speed(),
                    f[0].atan2(-f[1]).to_degrees()
                );
                println!("{line}");
            }
        });
    }
}

/// The stage's own objects (`PROBE_RSF`, `PROBE_CARS`, `PROBE_KMH`): one line per hit as it happens (a cut run keeps
/// what it had); the shares are taken outside.
#[test]
#[ignore]
fn sweep() {
    let rsf: u32 = std::env::var("PROBE_RSF").ok().and_then(|v| v.parse().ok()).unwrap_or(504);
    let kmh: f32 = std::env::var("PROBE_KMH").ok().and_then(|v| v.parse().ok()).unwrap_or(50.0);
    let (_, car) = cars().remove(0);
    on_stage(rsf, &car, |p, world, objects, line| {
        let mass = p.car.body().mass;
        for hit in super::crash_runs::hits(world, objects, line, &[kmh / 3.6], &[0.0, 40.0], 5) {
            let Some(pose) = hit.pose(p, world) else { continue };
            fresh(p, 3);
            let seconds =
                if hit.drop.is_some() { 1.5 } else { (1.6 * (hit.speed * 0.6).max(8.0) / hit.speed.max(1.0)).min(3.5) };
            let r = drive_past(p, world, pose, DT, seconds, 0.6);
            if r.hit_steps == 0 || r.v_before < 0.5 * hit.speed {
                println!("MISS {}", hit.name);
                continue;
            }
            let peaks = p.damage().unwrap().peaks();
            let s = p.damage().unwrap().state().clone();
            let quiet = p.damage().unwrap().effects().is_none() && s.engine_alive() && s.radiator_damage() == 0.0;
            println!("HIT {} rsf={rsf} kmh={kmh} v={:.1} dv={:.2} strongest={:.0} sum={:.0} pts={} m={mass:.0} quiet={} drivable={} pinch={:.2} | {}",
                hit.name, r.v_before, r.dv, r.strongest, r.sum_step, r.in_step, quiet as u8, s.drivable() as u8, peaks.pinch, words(&s));
        }
        println!("DONE");
    });
}
