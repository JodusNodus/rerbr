//! The crash sweep: the physical car (through [`Physical`], contacts on, the live step 1/720 s) driven on RSF 504
//! (Fiesta Rally2, tarmac) and RSF 345 (C2 S1600, gravel) into trees, large fixed objects, heavy and light props,
//! steep banks beside the road and the gaps between close objects, at 30 to 180 km/h head-on and at 30° and 60°,
//! and dropped on its roof, side and nose. Each run coasts into the hit in a gear that suits its speed, stands on
//! the brakes, then tries to drive away forwards and in reverse as a driver would (clutch in, gear, clutch out).
//!
//! A run is broken when its state goes non-finite, it gains energy or spins up, is launched or falls off the
//! world, sinks into the ground, loses a wheel, vibrates at rest, stands on its wheels unable to move either way,
//! or its engine is dead. Resting on the roof or side is not broken. Summaries and the traces of broken runs go to
//! `/tmp/rerbr-crashes/`. Skipped without the data env; the full sweep is `--ignored` (minutes).

use std::fmt::Write as _;
use std::path::PathBuf;

use glam::{Mat3, Quat, Vec2, Vec3};
use rbr_formats::car_pack;
use rbr_gameplay::control::CarControl;
use rbr_physics::stage::typed::DriveLine;
use rbr_physics::step::read::SceneryObject;
use rbr_recording::particles::CarDamage;
use rbr_world::StageWorld;
use rerbr_car_contract::{CarPhysics, CarPose, WorldQuery};

use super::on_big_stack;
use super::physical::Physical;
use super::rescue::{FLAG_CALL_FOR_HELP, HOLD_SECONDS};
use crate::stage::stage_data;

const OUT: &str = "/tmp/rerbr-crashes";
const DT: f32 = 1.0 / 720.0;
/// NGP's gear numbers the game's control selects in (flag 4): 0 reverse, 2 first.
const REVERSE: u32 = 0;
const FIRST: u32 = 2;

/// Boots RSF `rsf` with `car` under `--physics physical` and runs `f` on the physical car (contacts on, settled at
/// the start), the stage's world, its scenery and its drive line. False (skipped) without the data env or the car.
pub fn on_stage(
    rsf: u32,
    car: &str,
    f: impl FnOnce(&mut Physical, &mut StageWorld<'_>, &[SceneryObject], &DriveLine) + Send,
) -> bool {
    let (Some(_), Some(root), Some(ngp)) = (
        rbr_formats::data::Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return false;
    };
    if !root.join("rsfdata/cars").join(format!("{car}.zip")).is_file() {
        eprintln!("{car} not installed; skipped");
        return false;
    }
    let argv = format!(
        "--autopilot /tmp/x --boot --rsf-stage {rsf} --rsf-car {car} --physics physical --ngp-physics {}",
        ngp.display()
    );
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let mut args = crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root)).unwrap();
    on_big_stack(move || {
        let data = rbr_formats::data::Data::new(args.data.clone(), env("RBR_PATCH"));
        let rsf = args.rsf.clone().unwrap();
        let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
        args.stage = rsf.stage(weather.letter_char());
        let stage = stage_data(&data, &args.stage, car_pack::SLOT).unwrap();
        let (data, race) = crate::race::race(&args, data, &stage, car_pack::SLOT).unwrap();
        let live = crate::live::Live::boot(&data, &args.stage, &race, &stage, Default::default(), false).unwrap();
        let runner = live.runner();
        let chosen = super::physical::race_car(&race, None).unwrap();
        let mut car = super::physical::build(&race, &chosen, crate::profile::Profile::PHYSICAL.engine).unwrap();
        let handle = runner.world_handle();
        let boot = handle.start_pose().unwrap_or_else(|| rbr_physics::step::read::car_pose(runner));
        let fit = super::physical::use_body_hull(&mut car, &data, &race, boot, &handle);
        let damage = super::physical::race_damage(&data, &race, &car, fit);
        let start = super::physical::start_pose(&car, boot, &handle);
        let line = super::physical::drive_line(&handle, &stage.track);
        let mut world = StageWorld::new(&handle);
        let mut physical = Physical::new(car, &chosen.spec, line.clone(), start, None)
            .with_damage(damage)
            .with_contacts(super::physical::scenery(&handle), Some((&mut world, DT)));
        let objects = rbr_physics::step::read::scenery(runner);
        f(&mut physical, &mut world, &objects, &line);
    })
    .unwrap();
    true
}

/// The ground straight under `p` (from 30 m above it, 60 m down): its height and normal.
fn ground(world: &dyn WorldQuery, p: Vec3) -> Option<(f32, Vec3)> {
    world.ground([p.x, p.y, p.z + 30.0], [0.0, 0.0, -1.0], 60.0).map(|h| (h.point[2], Vec3::from_array(h.normal)))
}

/// The car's pose (at its body origin) with its centre of gravity over `centre` (x, y), standing on the ground
/// there (tilted to its normal), facing `forward` (horizontal) and moving along it at `speed`.
fn standing(p: &Physical, world: &dyn WorldQuery, centre: Vec3, forward: Vec3, speed: f32) -> Option<CarPose> {
    let (z, n) = ground(world, centre)?;
    let n = if n.z > 0.5 { n.normalize() } else { Vec3::Z };
    let f = (forward - n * forward.dot(n)).normalize();
    let (y, zb) = (-f, n);
    let q = Quat::from_mat3(&Mat3::from_cols(y.cross(zb), y, zb));
    let cg = q * Vec3::from_array(p.car.body().cg);
    let origin = Vec3::new(centre.x, centre.y, z + p.car.origin_height_at_init() + 0.05) - Vec3::new(cg.x, cg.y, 0.0);
    Some(CarPose { position: origin.to_array(), orientation: q.to_array(), velocity: (forward * speed).to_array() })
}

/// The deepest of the body's points (the hull's vertices, else the box's 27 lattice points) under the ground, m (`f32::MIN`: none): a point is under it when the
/// nearest ground face straight over it (within 3 m) shows it its back (the face's outward normal points up, away from
/// the point); under an overhang or a bridge the face over it faces down to it. Faces covering the point by less than
/// 5 cm do not count.
fn below_ground(car: &dyn CarPhysics, world: &dyn WorldQuery, mut log: Option<&mut String>) -> f32 {
    let pose = car.pose();
    const MARGIN: f32 = 0.05;
    let mut deepest = f32::MIN;
    let mut tris = Vec::new();
    for l in super::contact_runs::body_points(car) {
        let p = Vec3::from_array(pose.to_world(l));
        world.ground_triangles(
            (p - Vec3::new(0.01, 0.01, 0.0)).to_array(),
            (p + Vec3::new(0.01, 0.01, 3.0)).to_array(),
            &mut tris,
        );
        let mut over: Option<(f32, f32, [Vec3; 3])> = None;
        for t in &tris {
            let [a, b, c] = t.map(Vec3::from_array);
            let n = (c - a).cross(b - a);
            if n.z.abs() < 1e-9 {
                continue;
            }
            let up = n.dot(a - p) / n.z;
            // Inside its outline by 5 cm: the top of a thin wall the box touches (a sliver a few cm wide) is
            // over a point in the wall's contact depth, not over one under the ground.
            let q = Vec2::new(p.x, p.y);
            let side = |u: Vec3, v: Vec3| {
                let e = v.truncate() - u.truncate();
                e.perp_dot(q - u.truncate()) / e.length().max(1e-6)
            };
            let sides = [side(a, b), side(b, c), side(c, a)];
            let inside = sides.iter().all(|s| *s <= -MARGIN) || sides.iter().all(|s| *s >= MARGIN);
            if inside && up > 0.0 && up < 3.0 && over.is_none_or(|(d, _, _)| up < d) {
                over = Some((up, n.z, [a, b, c]));
            }
        }
        if let Some((d, _, t)) = over.filter(|(_, nz, _)| *nz > 0.0) {
            if let Some(log) = log.as_deref_mut() {
                let _ =
                    writeln!(log, "## under {l:?} at {:.2?} by {d:.3}: {:.2?}", p.to_array(), t.map(|v| v.to_array()));
            }
            deepest = deepest.max(d);
        }
    }
    deepest
}

/// One run's verdict and measures.
#[derive(Debug, Default)]
pub struct Outcome {
    pub faults: Vec<String>,
    /// The speed at the first body contact (m/s; none: no contact).
    pub hit_speed: Option<f32>,
    pub max_spin: f32,
    pub energy_rise: f32,
    /// The engine speed after standing on the brakes (rad/s), and after the tries to drive away and the rescue.
    pub engine_after_rest: f32,
    pub engine_end: f32,
    /// The centre of gravity's greatest height over the ground under it, m.
    pub highest: f32,
    /// It left the stage's mesh (nothing under it).
    pub fell: bool,
    /// The run's start touched the stage already: skipped.
    pub placed_in_contact: bool,
    /// Unable to move on its wheels either way after the hit (beached or jammed).
    pub stuck: bool,
    /// The outside assistance's code, and how far the car drove after it, m.
    pub rescue_code: Option<u32>,
    pub rescued_moved: f32,
    pub rescued_fastest: f32,
    /// Stopped within 3 m driving forward after the rescue (tried in reverse too).
    pub blocked: bool,
    /// How far the centre of gravity got trying forwards and then in reverse, m.
    pub moved: [f32; 2],
    /// The body's up axis' z after the rest (1 upright, -1 on the roof).
    pub up: f32,
    /// The damage emits the sound hears, with the time of the step that made them (s) and the car's speed (m/s); where
    /// each hit is on the car (x left, y back, z up).
    pub emits: Vec<(f32, f32, CarDamage)>,
    /// The damage after the hit and the rest (before the drive away), where the car has the rules.
    pub damage: Option<rerbr_car_damage::DamageState>,
}

impl Outcome {
    /// Records `what` (once per kind: its first word).
    fn fault(&mut self, what: String) {
        if !self.faults.iter().any(|f| f.split(' ').next() == what.split(' ').next()) {
            self.faults.push(what);
        }
    }
}

/// The total energy: translation, rotation and height.
fn energy(car: &dyn CarPhysics) -> f32 {
    let (body, pose) = (car.body(), car.pose());
    let r = Mat3::from_quat(Quat::from_array(pose.orientation));
    let w = Vec3::from_array(body.angular_velocity);
    let cg = Vec3::from_array(pose.to_world(body.cg));
    let v = Vec3::from_array(pose.velocity) + (r * w).cross(cg - Vec3::from_array(pose.position));
    let [roll, pitch, yaw] = body.inertia;
    0.5 * body.mass * v.length_squared()
        + 0.5 * (pitch * w.x * w.x + roll * w.y * w.y + yaw * w.z * w.z)
        + body.mass * rerbr_car_physics::defaults::GRAVITY * cg.z
}

fn finite(p: &Physical) -> bool {
    let pose = p.pose();
    let body = p.car.body();
    let drive = p.car.drive();
    pose.position
        .iter()
        .chain(&pose.velocity)
        .chain(&pose.orientation)
        .chain(&body.angular_velocity)
        .all(|v| v.is_finite())
        && p.wheels().iter().all(|w| {
            let q = &w.pose;
            q.anchor.iter().chain(&q.orientation).chain(&q.axle).all(|v| v.is_finite())
                && [q.roll, q.strut_travel, w.spin, w.load, w.rim_speed].iter().all(|v| v.is_finite())
        })
        && drive.engine_speed.is_finite()
        && p.wheel_torque().is_finite()
}

/// A driver's try to get away in `gear` (NGP's numbers) over `seconds`: clutch in and the gear for 0.3 s, the clutch
/// out with part throttle over 0.7 s, then more throttle.
fn drive_away(at: f32, gear: u32) -> CarControl {
    let (clutch, throttle) = match at {
        t if t < 0.3 => (1.0, 0.0),
        t if t < 1.0 => (1.0 - (t - 0.3) / 0.7, 0.6),
        _ => (0.0, 0.8),
    };
    CarControl { clutch, throttle, flags: 0x04, gear: Some(gear), aux: u32::from(at < 1.0), ..CarControl::default() }
}

/// Places the car at `pose` (moving) and runs the crash: coast into the hit, rest on the brakes, drive away forward
/// and in reverse. The trace goes to `{OUT}/{name}.txt` when the run broke (or `keep`).
pub fn crash(
    p: &mut Physical,
    world: &mut StageWorld<'_>,
    pose: CarPose,
    hint: f32,
    name: &str,
    keep: bool,
) -> Outcome {
    // The props back at their places (each run on the stage as booted), then the car at the run's start.
    p.place(None);
    p.place_at(pose, hint, None);
    let mass = p.car.body().mass;
    let anchors = p.car.wheels().map(|w| Vec3::from_array(w.pose.anchor));
    let e0 = energy(&p.car);
    let v0 = pose.speed();
    let rev_limit = p.car.drive().rev_limit;
    let mut out = Outcome::default();
    let mut trace = String::from("# t phase x y z speed spin up contacts impulse rpm gear below parameter\n");
    let mut gear = None;
    let mut contact_at = None;
    let mut rest_path = (0.0f32, Vec3::ZERO, Vec3::ZERO);
    let mut start_of = Vec3::ZERO;
    // The phases: 0 coast (to 2.5 s past the first contact, 5 s at most), 1 rest 1.5 s, 2 forward 3 s, 3 reverse 3 s,
    // 4 the call for help after 1 s on the brakes and the assistance, 5 forward 3 s, 6 reverse 3 s if it got nowhere.
    let mut phase = 0;
    let mut phase_t = 0.0f32;
    let mut called_at = None;
    let mut deep_for = 0;
    let dump: Option<(f32, f32)> = std::env::var("CRASH_DUMP").ok().and_then(|v| {
        let (a, b) = v.split_once(',')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    });
    let mut k = 0u32;
    let mut peak_seen = 0.0f32;
    loop {
        let t = k as f32 * DT;
        let control = match phase {
            0 if t < 0.1 => CarControl::default(),
            0 => {
                // Into the gear that suits the speed (the engine under 80 % of its limit), as a driver lifting off.
                let wheels = p.car.wheels();
                let g = *gear.get_or_insert_with(|| {
                    (1..=p.car.top_gear())
                        .find(|&g| p.gearing.geared(g, &wheels) < 0.8 * rev_limit)
                        .unwrap_or(p.car.top_gear())
                });
                CarControl { flags: 0x04, gear: Some(g as u32 + 1), ..CarControl::default() }
            }
            1 => CarControl { brake: 1.0, flags: 0x04, gear: gear.map(|g| g as u32 + 1), ..CarControl::default() },
            2 => drive_away(phase_t, FIRST),
            3 => drive_away(phase_t, REVERSE),
            // On the brakes, then the call for help (once, stopped: the car asks to stop first) and the assistance's
            // hold.
            4 => {
                let call = phase_t >= 1.0 && called_at.is_none() && p.pose().speed() < 1.0;
                if call {
                    called_at = Some(phase_t);
                }
                // Off the world: the game's fall rescue gives the assistance ([`rbr_gameplay::fall`]).
                let pose = p.pose();
                if called_at.is_none() && rbr_gameplay::fall::fallen(pose.position, pose.velocity, p.road_point()) {
                    called_at = Some(phase_t);
                    p.assist();
                }
                p.assisted(CarControl {
                    brake: 1.0,
                    flags: if call { FLAG_CALL_FOR_HELP } else { 0 },
                    ..CarControl::default()
                })
            }
            5 => drive_away(phase_t, FIRST),
            _ => drive_away(phase_t, REVERSE),
        };
        p.step(DT, control, world);
        let own = p.car.pose();
        out.emits.extend(p.take_impacts().into_iter().map(|e| {
            let at = Vec3::from_array(e.at) - Vec3::from_array(own.position);
            let axis = |a: [f32; 3]| at.dot(Vec3::from_array(own.rotate(a)));
            (
                t,
                own.speed(),
                CarDamage { at: [axis([1.0, 0.0, 0.0]), axis([0.0, 1.0, 0.0]), axis([0.0, 0.0, 1.0])], ..e },
            )
        }));
        if phase == 4 {
            p.after_assisted_step(DT, world);
            if let Some(code) = p.take_outside_assistance() {
                out.rescue_code = Some(code);
            }
        }
        if !finite(p) {
            out.fault(format!("non-finite at {t:.3} s"));
            break;
        }
        let pose = p.pose();
        let c = p.contacts();
        if dump.is_some_and(|(a, b)| (a..b).contains(&t)) {
            let body = p.car.body();
            let w = p.car.wheels();
            let _ = writeln!(
                trace,
                "## {t:.4} v {:?} w {:?} wheels on {:?} loads {:?}",
                pose.velocity,
                body.angular_velocity,
                w.map(|w| w.on_ground),
                w.map(|w| w.load as i32)
            );
            for f in p.found() {
                let _ = writeln!(
                    trace,
                    "##   {:?} p {:.2?} n {:.2?} depth {:.3}",
                    f.source,
                    f.point.to_array(),
                    f.normal.to_array(),
                    f.depth
                );
            }
        }
        let cg = Vec3::from_array(pose.position);
        let spin = Vec3::from_array(p.car.body().angular_velocity).length();
        if c.count > 0 && contact_at.is_none() {
            if k == 0 {
                // Placed touching something: not a hit (the sweep's run-up starts where the ground lets it).
                out.placed_in_contact = true;
                break;
            }
            contact_at = Some(t);
            out.hit_speed = Some(pose.speed());
        }
        // The hit and the rest (the drive away adds the engine's work).
        if let (Some(d), true) = (p.damage(), std::env::var_os("CRASH_DAMAGE").is_some()) {
            if d.peak() > peak_seen * 1.5 && d.peak() > 500.0 {
                peak_seen = d.peak();
                eprintln!(
                    "  t {t:.3} phase {phase}: speed {:.2} m/s, contacts {}, strongest impact {:.0}",
                    pose.speed(),
                    c.count,
                    d.peak()
                );
            }
        }
        if contact_at.is_some() && phase <= 1 {
            out.max_spin = out.max_spin.max(spin);
            out.energy_rise = out.energy_rise.max(energy(&p.car) - e0);
        }
        if k.is_multiple_of(24) {
            let below = below_ground(&p.car, world, None);
            match world.ground([cg.x, cg.y, cg.z + 1.0], [0.0, 0.0, -1.0], 500.0) {
                // Off the stage's mesh: the fall rescue's case (the assistance below must bring it back).
                None => out.fell = true,
                // High over the ground (off a bank at speed); a fault only with energy gained, checked below.
                Some(h) => out.highest = out.highest.max(cg.z - h.point[2]),
            }
            // Through the ground for half a second, with nothing under it (a corner dipping under a ridge's edge as
            // it rolls over is not, nor a car on its wheels under a face with no underside: a canopy, a bridge).
            let wheels_down = p.car.wheels().iter().any(|w| w.on_ground);
            deep_for = if below > 1.0 && !wheels_down && c.count == 0 { deep_for + 1 } else { 0 };
            if deep_for >= 15 {
                out.fault(format!("through the ground {below:.2} m at {t:.2} s"));
            }
            for (w, a) in p.car.wheels().iter().zip(&anchors) {
                if (Vec3::from_array(w.pose.anchor) - *a).length() > 0.5 || w.pose.strut_travel.abs() > 1.0 {
                    out.fault(format!("wheel off at {t:.2} s"));
                }
            }
            let up = pose.rotate([0.0, 0.0, 1.0])[2];
            let _ = writeln!(
                trace,
                "{t:.3} {phase} {:.2} {:.2} {:.2} {:.2} {spin:.2} {up:.2} {} {:.0} {:.0} {} {below:.3} {:.2}",
                cg.x,
                cg.y,
                cg.z,
                pose.speed(),
                c.count,
                c.impulse,
                p.car.drive().engine_speed * 30.0 / std::f32::consts::PI,
                p.car.drive().gear,
                p.parameter()
            );
        }
        if phase >= 5 {
            out.rescued_fastest = out.rescued_fastest.max(pose.speed());
        }
        if spin > 40.0 {
            out.fault(format!("spin {spin:.0} rad/s at {t:.2} s"));
        }
        if phase == 1 && phase_t >= 1.0 {
            // The rest's last half second: the path walked against the net displacement (a vibration walks far and
            // gets nowhere).
            if rest_path.1 == Vec3::ZERO {
                rest_path = (0.0, cg, cg);
            }
            rest_path.0 += (cg - rest_path.2).length();
            rest_path.2 = cg;
        }
        k += 1;
        phase_t += DT;
        let next = match phase {
            0 => contact_at.map_or(t >= 5.0, |c| t >= c + 2.5),
            1 => phase_t >= 1.5,
            4 => called_at.map_or(phase_t >= 6.0, |c| phase_t >= c + HOLD_SECONDS + 0.5),
            _ => phase_t >= 3.0,
        };
        if next && phase == 1 {
            out.damage = p.damage().map(|d| d.state().clone());
        }
        if next {
            match phase {
                1 => {
                    let net = (rest_path.2 - rest_path.1).length();
                    if rest_path.0 > 0.3 && net < 0.3 * rest_path.0 {
                        out.fault(format!("vibrating at rest: {:.2} m walked, {net:.2} m net", rest_path.0));
                    }
                    out.engine_after_rest = p.car.drive().engine_speed;
                    out.up = pose.rotate([0.0, 0.0, 1.0])[2];
                    // Held in the ground by the contacts (alone under a face, it stands under an overhang).
                    let resting = below_ground(&p.car, world, Some(&mut trace));
                    if resting > 0.15 && c.count > 0 {
                        out.fault(format!("sunk {resting:.2} m"));
                    }
                }
                2 | 3 => {
                    out.moved[phase - 2] = (cg - start_of).truncate().length();
                    out.engine_end = p.car.drive().engine_speed;
                }
                4 => {
                    let on = p.car.wheels().iter().filter(|w| w.on_ground).count();
                    if out.rescue_code.is_none()
                        || on < 4
                        || pose.rotate([0.0, 0.0, 1.0])[2] < 0.9
                        || pose.speed() > 0.2
                    {
                        out.fault(format!(
                            "not rescued: code {:?}, {on} wheels down, {:.2} m/s",
                            out.rescue_code,
                            pose.speed()
                        ));
                    }
                }
                // Forward, then in reverse when something stands in the way (a post by the line).
                5 | 6 => out.rescued_moved = out.rescued_moved.max((cg - start_of).truncate().length()),
                _ => {}
            }
            if phase == 6 || (phase == 5 && out.rescued_moved >= 3.0) {
                break;
            }
            if phase == 5 {
                out.blocked = true;
            }
            phase += 1;
            phase_t = 0.0;
            start_of = cg;
        }
    }
    if out.placed_in_contact {
        return out;
    }
    if out.energy_rise > 0.02 * 0.5 * mass * v0 * v0 + 3000.0 {
        out.fault(format!("energy gained {:.0} J", out.energy_rise));
    }
    // On its wheels and unable to move either way: beached or jammed; the assistance must get it going.
    out.stuck = out.up > 0.5 && out.moved.iter().all(|m| *m < 0.5);
    // Driving away after the rescue: stopped within a few metres by something by the line (a post the car faces,
    // the engine stalled against it) is the stage's; not moving at all is a failed rescue.
    if out.rescued_moved < 0.5 && out.rescued_fastest < 0.5 {
        out.fault(format!("does not drive after the rescue: {:.2} m", out.rescued_moved));
    }
    if keep || !out.faults.is_empty() {
        std::fs::create_dir_all(OUT).unwrap();
        std::fs::write(format!("{OUT}/{name}.txt"), trace).unwrap();
    }
    out
}

/// A hit to try: where the car's centre of gravity starts, its heading and speed, its orientation's turn away from
/// standing (none: standing on the ground), and the drive-line parameter near it.
pub struct Hit {
    pub name: String,
    pub from: Vec3,
    pub forward: Vec3,
    pub speed: f32,
    /// A roll (about the forward axis) and pitch for the drops, radians, and the height to drop from.
    pub drop: Option<(f32, f32, f32)>,
    pub hint: f32,
}

/// Runs `hit` ([`crash`]), its start moved back along its heading by 3 m at a time (up to 9 m) while it touches the
/// stage; `None` when it always did.
pub fn run_hit(p: &mut Physical, world: &mut StageWorld<'_>, hit: &Hit, name: &str, keep: bool) -> Option<Outcome> {
    // The car whole before it is stood on the road: a bent strut from the last run would set it lower.
    p.place(None);
    for back in [0.0, 3.0, 6.0, 9.0] {
        let moved = Hit { name: String::new(), from: hit.from - hit.forward * back, ..*hit };
        let Some(pose) = moved.pose(p, world) else { continue };
        let o = crash(p, world, pose, hit.hint, name, keep);
        if !o.placed_in_contact {
            return Some(o);
        }
    }
    None
}

impl Hit {
    pub fn pose(&self, p: &Physical, world: &dyn WorldQuery) -> Option<CarPose> {
        let stand = standing(p, world, self.from, self.forward, self.speed)?;
        let Some((roll, pitch, height)) = self.drop else { return Some(stand) };
        let q = Quat::from_array(stand.orientation) * Quat::from_rotation_y(roll) * Quat::from_rotation_x(pitch);
        let mut at = Vec3::from_array(stand.position);
        at.z += height;
        Some(CarPose { position: at.to_array(), orientation: q.to_array(), ..stand })
    }
}

/// The objects' footprint centre and size (world axes).
fn extent(o: &SceneryObject) -> (Vec3, Vec3) {
    let q = Quat::from_array(o.orientation);
    let w: Vec<Vec3> = o.vertices.iter().map(|v| Vec3::from_array(o.position) + q * Vec3::from_array(*v)).collect();
    let lo = w.iter().copied().fold(Vec3::splat(f32::MAX), Vec3::min);
    let hi = w.iter().copied().fold(Vec3::splat(f32::MIN), Vec3::max);
    ((lo + hi) * 0.5, hi - lo)
}

/// The drive line's points, every entry.
fn line_points(line: &DriveLine) -> Vec<Vec3> {
    (0..line.count).filter_map(|k| line.point(k)).map(|p| Vec3::new(p.position.x, p.position.y, p.position.z)).collect()
}

/// The nearest line entry to `p` (horizontal), and its distance.
fn nearest(points: &[Vec3], p: Vec3) -> (usize, f32) {
    points
        .iter()
        .enumerate()
        .map(|(k, q)| (k, (q.truncate() - p.truncate()).length()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0, f32::MAX))
}

/// Up to `n` of `items` spread evenly through them.
fn spread<T>(items: Vec<T>, n: usize) -> Vec<T> {
    let len = items.len();
    items
        .into_iter()
        .enumerate()
        .filter(|(k, _)| n > 0 && (k * n / len.max(1)) != ((k + 1) * n / len.max(1)))
        .map(|(_, t)| t)
        .collect()
}

/// The sweep's hits on one stage: per target kind a few spread along the stage, each at `speeds` (m/s) from the
/// road's side, head-on and turned by `angles` (degrees).
pub fn hits(
    world: &dyn WorldQuery,
    objects: &[SceneryObject],
    line: &DriveLine,
    speeds: &[f32],
    angles: &[f32],
    per_kind: usize,
) -> Vec<Hit> {
    let points = line_points(line);
    let mut out = Vec::new();
    // The objects near the road (within 20 m of the line, away from its first and last 100 entries).
    let near: Vec<(&SceneryObject, Vec3, Vec3, usize)> = objects
        .iter()
        .filter_map(|o| {
            let (c, size) = extent(o);
            let (k, d) = nearest(&points, c);
            (d < 20.0 && d > 2.0 && k > 20 && k + 20 < points.len()).then_some((o, c, size, k))
        })
        .collect();
    let mut targets: Vec<(&str, Vec3, f32, usize)> = Vec::new();
    type Want<'a> = &'a dyn Fn(&SceneryObject, Vec3) -> bool;
    let kinds: [(&str, Want); 4] = [
        ("tree", &|o, s| o.inverse_mass == 0.0 && s.x.max(s.y) < 0.8 && s.z > 2.0),
        ("wall", &|o, s| o.inverse_mass == 0.0 && s.x.max(s.y) > 2.0 && s.z > 0.8),
        ("heavy-prop", &|o, _| o.inverse_mass > 0.0 && o.inverse_mass < 1.0 / 500.0),
        ("light-prop", &|o, _| o.inverse_mass > 1.0 / 50.0),
    ];
    for (what, want) in kinds {
        let mut picked: Vec<_> = near.iter().filter(|(o, _, s, _)| want(o, *s)).collect();
        picked.sort_by_key(|n| n.3);
        for (_, c, s, k) in spread(picked, per_kind) {
            targets.push((what, *c, s.x.max(s.y) * 0.5, *k));
        }
    }
    // Wedges: two fixed objects 2 to 3.5 m apart (narrower than the car is long): aimed between them, across the
    // pair's axis.
    let fixed: Vec<_> = near.iter().filter(|n| n.0.inverse_mass == 0.0 && n.2.z > 0.8).collect();
    let mut wedges = Vec::new();
    for (i, a) in fixed.iter().enumerate() {
        if let Some(b) =
            fixed[i + 1..].iter().find(|b| (2.0..3.5).contains(&(a.1.truncate() - b.1.truncate()).length()))
        {
            wedges.push(((a.1 + b.1) * 0.5, (b.1 - a.1).truncate(), a.3));
        }
    }
    wedges.sort_by_key(|w| w.2);
    // Banks: ground steeper than 55° 3 to 15 m off the line, every 40 entries.
    let mut banks = Vec::new();
    for k in (20..points.len().saturating_sub(20)).step_by(40) {
        let along = (points[k + 1] - points[k]).truncate().normalize_or_zero();
        let side = Vec2::new(-along.y, along.x);
        'side: for s in [1.0f32, -1.0] {
            for d in (3..=15).map(|d| d as f32) {
                let q = points[k] + (side * s * d).extend(0.0);
                if let Some(h) = world.ground([q.x, q.y, q.z + 30.0], [0.0, 0.0, -1.0], 60.0) {
                    if h.normal[2] < 0.57 {
                        banks.push((Vec3::from_array(h.point), (side * s).extend(0.0), k));
                        break 'side;
                    }
                }
            }
        }
    }
    let hint_of = |k: usize| k as f32;
    let road_dir = |c: Vec3, k: usize| (c - points[k]).truncate().normalize_or(Vec2::X).extend(0.0);
    let turned = |dir: Vec3, deg: f32| Quat::from_rotation_z(deg.to_radians()) * dir;
    for &v in speeds {
        let run_up = (v * 0.6).max(8.0);
        for &(what, c, reach, k) in &targets {
            for &a in angles {
                let dir = turned(road_dir(c, k), a);
                out.push(Hit {
                    name: format!("{what}-{k}-{:.0}kmh-{a:.0}deg", v * 3.6),
                    from: c - dir * (reach + run_up),
                    forward: dir,
                    speed: v,
                    drop: None,
                    hint: hint_of(k),
                });
            }
        }
        for &(c, axis, k) in &spread(wedges.clone(), per_kind) {
            let dir = {
                let n = Vec2::new(-axis.y, axis.x).normalize().extend(0.0);
                if n.dot(road_dir(c, k)) < 0.0 {
                    -n
                } else {
                    n
                }
            };
            out.push(Hit {
                name: format!("wedge-{k}-{:.0}kmh", v * 3.6),
                from: c - dir * run_up,
                forward: dir,
                speed: v,
                drop: None,
                hint: hint_of(k),
            });
        }
        for &(c, dir, k) in &spread(banks.clone(), per_kind) {
            for &a in angles {
                let dir = turned(dir, a);
                out.push(Hit {
                    name: format!("bank-{k}-{:.0}kmh-{a:.0}deg", v * 3.6),
                    from: c - dir * run_up,
                    forward: dir,
                    speed: v,
                    drop: None,
                    hint: hint_of(k),
                });
            }
        }
    }
    // Drops on the road: roof, side and nose, from 2.5 m, still and along the road at the slower speeds.
    let sites: Vec<usize> = spread((40..points.len().saturating_sub(40)).step_by(25).collect(), per_kind);
    use std::f32::consts::{FRAC_PI_2, PI};
    for &k in &sites {
        let dir = (points[k + 1] - points[k]).truncate().normalize_or(Vec2::X).extend(0.0);
        for (what, roll, pitch) in [("roof", PI, 0.0), ("side", FRAC_PI_2, 0.0), ("nose", 0.0, -FRAC_PI_2)] {
            for &v in speeds.iter().filter(|v| **v < 20.0).chain([0.0].iter()) {
                out.push(Hit {
                    name: format!("{what}-{k}-{:.0}kmh", v * 3.6),
                    from: points[k],
                    forward: dir,
                    speed: v,
                    drop: Some((roll, pitch, 2.5)),
                    hint: hint_of(k),
                });
            }
        }
    }
    out
}

/// Runs `hits` on the stage, a summary to `{OUT}/sweep-{label}.txt`; the broken runs' names and faults.
pub fn sweep(p: &mut Physical, world: &mut StageWorld<'_>, hits: &[Hit], label: &str) -> Vec<(String, Vec<String>)> {
    let mut report = String::new();
    let mut broken = Vec::new();
    let mut stuck = 0;
    let mut skipped = 0;
    let t0 = std::time::Instant::now();
    for hit in hits {
        let name = format!("{label}-{}", hit.name);
        let Some(o) = run_hit(p, world, hit, &name, false) else {
            skipped += 1;
            let _ = writeln!(report, "{name}: skipped, its start touches the stage or has no ground");
            continue;
        };
        let _ = writeln!(
            report,
            "{name}: hit {:.1} m/s, spin max {:.1}, energy rise {:.0} J, highest {:.1} m, up {:.2}, rpm after rest {:.0}, before the rescue {:.0}, moved {:.1}/{:.1} m{}, rescue code {:?} then {:.1} m{}{}{}",
            o.hit_speed.unwrap_or(f32::NAN),
            o.max_spin,
            o.energy_rise,
            o.highest,
            o.up,
            o.engine_after_rest * 30.0 / std::f32::consts::PI,
            o.engine_end * 30.0 / std::f32::consts::PI,
            o.moved[0],
            o.moved[1],
            if o.stuck { " (stuck)" } else if o.fell { " (fell off the mesh)" } else { "" },
            o.rescue_code,
            o.rescued_moved,
            if o.blocked { " (blocked ahead)" } else { "" },
            if o.faults.is_empty() { "" } else { "; BROKEN: " },
            o.faults.join(", ")
        );
        stuck += usize::from(o.stuck);
        if !o.faults.is_empty() {
            broken.push((name, o.faults));
        }
    }
    let _ = writeln!(
        report,
        "{label}: {} hits ({skipped} skipped, placed touching the stage), {} broken, {stuck} stuck after the hit, {:.0} s",
        hits.len(),
        broken.len(),
        t0.elapsed().as_secs_f64()
    );
    std::fs::create_dir_all(OUT).unwrap();
    std::fs::write(format!("{OUT}/sweep-{label}.txt"), &report).unwrap();
    eprintln!("{label}: {} hits, {} broken", hits.len(), broken.len());
    broken
}

/// The full sweep on both stages (minutes; `--ignored`): every hit kind at 30, 60, 100, 140 and 180 km/h, head-on
/// and at 30° and 60°. No run may break.
#[test]
#[ignore]
fn the_physical_car_survives_the_crash_sweep() {
    let speeds = [30.0, 60.0, 100.0, 140.0, 180.0].map(|k: f32| k / 3.6);
    let only = std::env::var("CRASH_ONLY").ok();
    let mut broken = Vec::new();
    for (rsf, car, label) in [(504, "Ford_Fiesta_Rally2_ngp7", "504"), (345, "Citroen_C2_GT_S1600_ngp6", "345")] {
        if only.as_deref().is_some_and(|o| o != label) {
            continue;
        }
        on_stage(rsf, car, |p, world, objects, line| {
            let hits = hits(world, objects, line, &speeds, &[0.0, 30.0, -60.0], 3);
            broken.extend(sweep(p, world, &hits, label));
        });
    }
    for (name, faults) in &broken {
        eprintln!("{name}: {}", faults.join(", "));
    }
    assert!(broken.is_empty(), "{} runs broke", broken.len());
}

/// One hit of the sweep by name (`CRASH_STAGE` 504 or 345, `CRASH_HIT` the name after the stage), its trace kept,
/// the contacts dumped over `CRASH_DUMP=t0,t1` (s): the diagnosis of a broken run.
#[test]
#[ignore]
fn one_crash() {
    let (Ok(stage), Ok(name)) = (std::env::var("CRASH_STAGE"), std::env::var("CRASH_HIT")) else { return };
    let speeds = [30.0, 60.0, 100.0, 140.0, 180.0].map(|k: f32| k / 3.6);
    let (rsf, car) = if stage == "345" { (345, "Citroen_C2_GT_S1600_ngp6") } else { (504, "Ford_Fiesta_Rally2_ngp7") };
    on_stage(rsf, car, |p, world, objects, line| {
        let hits = hits(world, objects, line, &speeds, &[0.0, 30.0, -60.0], 3);
        for name in name.split(',') {
            let hit = hits.iter().find(|h| h.name == name).expect("no such hit");
            let o = run_hit(p, world, hit, &format!("one-{stage}-{name}"), true);
            eprintln!("{name}: {o:?}");
        }
    });
}

/// What the sound makes of a run's emits as the live loop feeds it: the emits of each 7 ms period (the live step's
/// 1/720 s, five to a period) to [`rbr_sound::impact::Impacts`]; the times of the hits it plays and of the screams.
pub fn heard(emits: &[(f32, f32, CarDamage)]) -> (Vec<f32>, Vec<f32>) {
    use rbr_sound::voice::{Command, Crash, Shot};
    let period = rbr_recording::STEP_SECONDS;
    let mut impacts = rbr_sound::impact::Impacts::new(1.0, 1.0, 20, 2).with_crash([8, 8, 6, 5]);
    let (mut played, mut screams) = (Vec::new(), Vec::new());
    let last = emits.last().map_or(0, |e| (e.0 / period) as usize + 1);
    let mut next = 0;
    for n in 0..last {
        let from = next;
        while next < emits.len() && (emits[next].0 / period) as usize <= n {
            next += 1;
        }
        let hits: Vec<CarDamage> = emits[from..next].iter().map(|e| e.2).collect();
        for c in impacts.step(&hits, 10.0, true, None, |_| 0.0, || 0) {
            match c {
                Command::Crash { layer: Crash::Knock | Crash::Blow, .. } => played.push(n as f32 * period),
                Command::Shot { shot: Shot::Scream(_), .. } => screams.push(n as f32 * period),
                _ => {}
            }
        }
    }
    (played, screams)
}

/// The emits and what the sound makes of them for the hits of `CRASH_STAGE` named in `CRASH_HIT` (a comma list), a
/// report on stderr: the emits' count and forces, then the played hits' and screams' times.
#[test]
#[ignore]
fn crash_sound() {
    let (Ok(stage), Ok(name)) = (std::env::var("CRASH_STAGE"), std::env::var("CRASH_HIT")) else { return };
    let speeds = [30.0, 60.0, 100.0, 140.0, 180.0].map(|k: f32| k / 3.6);
    let (rsf, car) = if stage == "345" { (345, "Citroen_C2_GT_S1600_ngp6") } else { (504, "Ford_Fiesta_Rally2_ngp7") };
    on_stage(rsf, car, |p, world, objects, line| {
        let hits = hits(world, objects, line, &speeds, &[0.0, 30.0, -60.0], 3);
        if name == "list" {
            hits.iter().for_each(|h| eprintln!("{} from {:.1?} forward {:.2?}", h.name, h.from, h.forward));
        }
        for name in name.split(',') {
            let Some(hit) = hits.iter().find(|h| h.name == name) else { continue };
            let Some(o) = run_hit(p, world, hit, &format!("sound-{stage}-{name}"), false) else { continue };
            let forces: Vec<f32> = o.emits.iter().map(|e| e.2.force).collect();
            let top = forces.iter().copied().fold(0.0, f32::max);
            let (played, screams) = heard(&o.emits);
            // The emits in runs (a gap of 50 ms ends one): where it starts, its length in s, its count and strongest.
            let mut runs: Vec<(f32, f32, usize, f32)> = Vec::new();
            for &(t, _, CarDamage { force: f, .. }) in &o.emits {
                match runs.last_mut() {
                    Some(r) if t - (r.0 + r.1) < 0.05 => (r.1, r.2, r.3) = (t - r.0, r.2 + 1, r.3.max(f)),
                    _ => runs.push((t, 0.0, 1, f)),
                }
            }
            if let Some(dir) = std::env::var_os("CRASH_CSV") {
                let row = |(t, v, e): &(f32, f32, CarDamage)| {
                    let [x, y, z] = e.at;
                    format!("{t:.5},{:.1},{x:.2},{y:.2},{z:.2},{v:.1}\n", e.force)
                };
                let rows: String = o.emits.iter().map(row).collect();
                std::fs::write(PathBuf::from(dir).join(format!("{name}.csv")), rows).unwrap();
            }
            for (t, len, n, f) in &runs {
                eprintln!("    run at {t:.2} s for {len:.2} s: {n} emits, strongest {f:.0}");
            }
            let at = |v: &[f32]| v.iter().map(|t| format!("{t:.2}")).collect::<Vec<_>>().join(" ");
            eprintln!(
                "{name}: hit {:.1} m/s, {} emits over {:.0}..{top:.0}, {} hits played [{}], {} screams [{}]",
                o.hit_speed.unwrap_or(0.0),
                forces.len(),
                forces.iter().copied().fold(f32::MAX, f32::min),
                played.len(),
                at(&played),
                screams.len(),
                at(&screams),
            );
        }
    });
}

/// Per octant (signs of x, y, z), the area of each (functor table, zone).
type Histogram = std::collections::BTreeMap<(i8, i8, i8), std::collections::BTreeMap<(u8, u8), u32>>;

/// The zone and functor table the car model's maps give by octant of the surface points (the collision body's faces,
/// area-weighted) from the hull's centre (x left, y back, z up): the histogram per octant, for the octant fallback's table
/// (`rerbr_car_damage::zones::octant`).
#[test]
#[ignore]
fn zone_scan() {
    for (rsf, car) in [(504, "Ford_Fiesta_Rally2_ngp7"), (345, "Citroen_C2_GT_S1600_ngp6")] {
        on_stage(rsf, car, |p, _, _, _| {
            let zones = p.damage().unwrap().zones();
            let super::physical::Zones::Model { map, .. } = zones else { return eprintln!("{car}: octants") };
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for v in &map.vertices {
                for a in 0..3 {
                    lo[a] = lo[a].min(v[a]);
                    hi[a] = hi[a].max(v[a]);
                }
            }
            let c: [f32; 3] = std::array::from_fn(|a| 0.5 * (lo[a] + hi[a]));
            eprintln!("{car}: bounds {lo:.2?} {hi:.2?}");
            let mut hist: Histogram = Default::default();
            for f in &map.faces {
                if f[3] == 0xFF {
                    continue;
                }
                let v: Vec<Vec3> = (0..3).map(|k| Vec3::from_array(map.vertices[f[k] as usize])).collect();
                let area = (v[1] - v[0]).cross(v[2] - v[0]).length() * 0.5;
                let m = (v[0] + v[1] + v[2]) / 3.0;
                let q = [m.x - c[0], m.y - c[1], m.z - c[2]];
                let key = (q[0].signum() as i8, q[1].signum() as i8, q[2].signum() as i8);
                *hist.entry(key).or_default().entry(map.probe(m.to_array())).or_default() += (area * 1e4) as u32;
            }
            for (k, h) in hist {
                let mut v: Vec<_> = h.into_iter().collect();
                v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                let total: u32 = v.iter().map(|(_, n)| n).sum();
                let top: Vec<String> =
                    v.iter().take(6).map(|((t, z), n)| format!("t{t}/z{z}:{}%", n * 100 / total.max(1))).collect();
                eprintln!("{car} x{:+} y{:+} z{:+}: {}", k.0, k.1, k.2, top.join(" "));
            }
        });
    }
}
