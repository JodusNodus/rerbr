//! The body's contacts on a real stage (RSF 504, Ford Fiesta Rally2): the physical car driven into a tree and a
//! large fixed object, dropped on its roof and dropped upright, each at the live step (1/720 s) and the car's own
//! (0.007 s). It must stop at the obstacle without passing through it, not gain energy, and rest on its roof or its
//! wheels above the ground. Traces go to `/tmp/rerbr-contacts/`. Skipped without the data env.

use std::fmt::Write as _;
use std::path::PathBuf;

use glam::{Mat3, Quat, Vec3};
use rbr_formats::car_pack;
use rerbr_car_contract::{CarControl, CarPhysics, CarPose, WorldQuery};

use super::contacts::{Contacts, StageObjects};
use super::on_big_stack;
use crate::stage::stage_data;

const OUT: &str = "/tmp/rerbr-contacts";

/// The total energy: translation, rotation and height.
fn energy(car: &dyn CarPhysics) -> f32 {
    let body = car.body();
    let pose = car.pose();
    let r = Mat3::from_quat(Quat::from_array(pose.orientation));
    let w = Vec3::from_array(body.angular_velocity);
    let cg = Vec3::from_array(pose.to_world(body.cg));
    let v = Vec3::from_array(pose.velocity) + (r * w).cross(cg - Vec3::from_array(pose.position));
    let [roll, pitch, yaw] = body.inertia;
    0.5 * body.mass * v.length_squared()
        + 0.5 * (pitch * w.x * w.x + roll * w.y * w.y + yaw * w.z * w.z)
        + body.mass * rerbr_car_physics::defaults::GRAVITY * cg.z
}

/// The points of the body the crash detectors look at, in the body frame: the hull's vertices, else the box's 27 lattice
/// points.
pub(super) fn body_points(car: &dyn CarPhysics) -> Vec<[f32; 3]> {
    if let Some(hull) = car.body_hull() {
        return hull.to_vec();
    }
    let body = car.body();
    (-1..=1)
        .flat_map(|i| (-1..=1).flat_map(move |j| (-1..=1).map(move |k| [i as f32, j as f32, k as f32])))
        .map(|l| std::array::from_fn(|a| body.shape.centre[a] + l[a] * body.shape.half[a]))
        .collect()
}

/// The deepest of the body's points below the ground straight under it, m (negative: all above).
fn below_ground(car: &dyn CarPhysics, world: &dyn WorldQuery) -> f32 {
    let pose = car.pose();
    let mut deepest = f32::MIN;
    for local in body_points(car) {
        let p = pose.to_world(local);
        if let Some(hit) = world.ground([p[0], p[1], p[2] + 3.0], [0.0, 0.0, -1.0], 6.0) {
            deepest = deepest.max(hit.point[2] - p[2]);
        }
    }
    deepest
}

/// A pose heading along `dir` (horizontal) at `at`, moving at `speed` along it.
fn heading(at: [f32; 3], dir: Vec3, speed: f32) -> CarPose {
    let theta = dir.x.atan2(-dir.y);
    let q = Quat::from_rotation_z(theta);
    CarPose { position: at, orientation: q.to_array(), velocity: (dir * speed).to_array() }
}

struct Run {
    max_speed_after: f32,
    final_speed: f32,
    energy_rise: f32,
    deepest: f32,
    contact_steps: u32,
    max_impulse: f32,
    contact_us: f64,
    end: CarPose,
    /// The most props awake at once, the largest car-prop impulse in a step (N s), and the props moved at the end.
    props_awake: usize,
    max_prop_impulse: f32,
    moved: Vec<rerbr_contacts::PropPose>,
    /// The car's speed just before its first prop contact, and 0.1 s after it.
    speed_at_prop: Option<f32>,
    speed_after_prop: Option<f32>,
    /// The car-prop impulses' sum over the run, N s.
    prop_impulse_sum: f32,
}

/// Steps `car` from `pose` for `seconds` under `control` with the contacts; the trace to `name`.
#[allow(clippy::too_many_arguments)]
fn run(
    car: &mut rerbr_car_physics::Car,
    world: &mut dyn WorldQuery,
    scenery: &StageObjects,
    pose: CarPose,
    dt: f32,
    seconds: f32,
    control: CarControl,
    name: &str,
) -> Run {
    car.place(pose);
    let mut contacts = Contacts::new(scenery.clone());
    let e0 = energy(car);
    let mut out = Run {
        max_speed_after: 0.0,
        final_speed: 0.0,
        energy_rise: f32::MIN,
        deepest: f32::MIN,
        contact_steps: 0,
        max_impulse: 0.0,
        contact_us: 0.0,
        end: pose,
        props_awake: 0,
        max_prop_impulse: 0.0,
        moved: Vec::new(),
        speed_at_prop: None,
        speed_after_prop: None,
        prop_impulse_sum: 0.0,
    };
    let mut prop_hit_step = None;
    let mut trace = String::from("# t x y z speed up_z contacts deepest impulse energy_rise below_ground\n");
    let mut touched = false;
    let steps = (seconds / dt).round() as u32;
    let mut timed = 0u32;
    for k in 0..steps {
        car.step(dt, &control, world);
        let speed_before = car.pose().speed();
        let t0 = std::time::Instant::now();
        let c = contacts.step(dt, car, world);
        out.contact_us += t0.elapsed().as_secs_f64() * 1e6;
        timed += 1;
        let pose = car.pose();
        assert!(
            pose.position.iter().chain(&pose.velocity).chain(&pose.orientation).all(|v| v.is_finite()),
            "{name}: non-finite at {k}"
        );
        if c.count > 0 {
            touched = true;
            out.contact_steps += 1;
            out.max_impulse = out.max_impulse.max(c.impulse);
        }
        out.props_awake = out.props_awake.max(c.props_awake);
        out.max_prop_impulse = out.max_prop_impulse.max(c.prop_impulse);
        out.prop_impulse_sum += c.prop_impulse;
        if c.prop_impulse > 0.0 && out.speed_at_prop.is_none() {
            out.speed_at_prop = Some(speed_before);
            prop_hit_step = Some(k);
        }
        if prop_hit_step.is_some_and(|h| k == h + (0.1 / dt).round() as u32) {
            out.speed_after_prop = Some(car.pose().speed());
        }
        if touched {
            out.max_speed_after = out.max_speed_after.max(pose.speed());
        }
        let rise = energy(car) - e0;
        out.energy_rise = out.energy_rise.max(rise);
        let below = if k % 8 == 0 || k + 1 == steps { below_ground(car, world) } else { f32::MIN };
        if k + 1 >= steps * 3 / 4 {
            out.deepest = out.deepest.max(below);
        }
        if k % 8 == 0 {
            let up = pose.rotate([0.0, 0.0, 1.0])[2];
            let _ = writeln!(
                trace,
                "{:.4} {:.3} {:.3} {:.3} {:.3} {up:.3} {} {:.4} {:.1} {rise:.0} {below:.3}",
                (k + 1) as f32 * dt,
                pose.position[0],
                pose.position[1],
                pose.position[2],
                pose.speed(),
                c.count,
                c.deepest,
                c.impulse
            );
        }
    }
    out.contact_us /= f64::from(timed.max(1));
    out.final_speed = car.pose().speed();
    out.end = car.pose();
    out.moved = contacts.moved_props().collect();
    std::fs::create_dir_all(OUT).unwrap();
    std::fs::write(format!("{OUT}/{name}.txt"), trace).unwrap();
    out
}

#[test]
fn the_booted_stage_s_scenery_reads_its_grids() {
    let (Some(_), Some(root), Some(ngp)) = (
        rbr_formats::data::Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let car_name = "Ford_Fiesta_Rally2_ngp7";
    if !root.join("rsfdata/cars").join(format!("{car_name}.zip")).is_file() {
        eprintln!("{car_name} not installed; skipped");
        return;
    }
    let argv = format!(
        "--autopilot /tmp/x --boot --rsf-stage 504 --rsf-car {car_name} --physics physical --ngp-physics {}",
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
        let objects = rbr_physics::step::read::scenery(live.runner());
        assert!(objects.len() > 100, "a stage's trees, rocks and posts: {}", objects.len());
        assert!(objects.iter().all(|o| !o.vertices.is_empty() && o.vertices.len() <= 30));
        assert!(objects.iter().any(|o| o.inverse_mass == 0.0), "fixed scenery");
    })
    .unwrap();
}

#[test]
fn the_physical_car_s_body_meets_the_stage() {
    let (Some(_), Some(root), Some(ngp)) = (
        rbr_formats::data::Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let car_name = "Ford_Fiesta_Rally2_ngp7";
    if !root.join("rsfdata/cars").join(format!("{car_name}.zip")).is_file() {
        eprintln!("{car_name} not installed; skipped");
        return;
    }
    let argv = format!(
        "--autopilot /tmp/x --boot --rsf-stage 504 --rsf-car {car_name} --physics physical --ngp-physics {}",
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
        let boot = handle
            .start_pose()
            .unwrap_or_else(|| rbr_physics::step::read::car_pose(runner));
        super::physical::use_body_hull(&mut car, &data, &race, boot, &handle);
        let t0 = std::time::Instant::now();
        let objects = rbr_physics::step::read::scenery(runner);
        let scenery = super::contacts::scenery(&handle);
        eprintln!(
            "scenery: {} objects, {} fixed hulls, {} props, built in {:.0} ms",
            objects.len(),
            scenery.fixed.len(),
            scenery.props.len(),
            t0.elapsed().as_secs_f64() * 1e3
        );
        let start = super::physical::start_pose(&car, boot, &handle);
        let mut world = rbr_world::StageWorld::new(&handle);
        let lift = car.origin_height_at_init() + 0.05;
        let ground_at = |world: &dyn WorldQuery, x: f32, y: f32| {
            world.ground([x, y, start.position[2] + 50.0], [0.0, 0.0, -1.0], 100.0).map(|h| h.point[2])
        };
        let at = Vec3::from_array(start.position);
        // The obstacles: the nearest fixed tree-like object (under 0.8 m across, over 2 m tall, 15 to 80 m from
        // the start) and the nearest large one (over 2 m across, 15 m to 1 km), approached from the start's side.
        let extent = |o: &rbr_physics::step::read::SceneryObject| {
            let q = Quat::from_array(o.orientation);
            let w: Vec<Vec3> = o.vertices.iter().map(|v| q * Vec3::from_array(*v)).collect();
            let lo = w.iter().copied().fold(Vec3::splat(f32::MAX), Vec3::min);
            let hi = w.iter().copied().fold(Vec3::splat(f32::MIN), Vec3::max);
            (Vec3::from_array(o.position) + (lo + hi) * 0.5, hi - lo)
        };
        let pick = |want: &dyn Fn(Vec3) -> bool, far: f32| {
            objects
                .iter()
                .filter(|o| o.inverse_mass == 0.0)
                .map(&extent)
                .filter(|(c, size)| {
                    let d = (c.truncate() - at.truncate()).length();
                    (15.0..far).contains(&d) && want(*size)
                })
                .min_by(|a, b| (a.0 - at).length().total_cmp(&(b.0 - at).length()))
        };
        let tree = pick(&|s| s.x.max(s.y) < 0.8 && s.z > 2.0, 80.0).expect("a tree near the start");
        let wall = pick(&|s| s.x.max(s.y) > 2.0 && s.z > 0.8, 1000.0).expect("a large object near the start");
        let mut report = String::new();
        for dt in [1.0 / 720.0, 0.007] {
            let label = if dt < 0.005 { "720hz" } else { "7ms" };
            for (what, (centre, size), speed) in [("tree", tree, 20.0), ("wall", wall, 15.0)] {
                let dir = (centre - at).truncate().normalize().extend(0.0);
                // From 12 m short of the object's near face, aimed at its centre.
                let reach = size.x.max(size.y) * 0.5;
                let from = centre - dir * (12.0 + reach);
                let z = ground_at(&world, from.x, from.y).unwrap() + lift;
                // Aim the car's centre (not its rear-axle origin) at the object: shift the origin back by the cg.
                let pose = heading([from.x, from.y, z], dir, speed);
                let cg = pose.rotate(car.body().cg);
                let pose = CarPose { position: [from.x - cg[0], from.y - cg[1], z], ..pose };
                let name = format!("{what}-{label}");
                let r = run(&mut car, &mut world, &scenery, pose, dt, 3.0, CarControl::default(), &name);
                let body = car.body();
                let cg_end = Vec3::from_array(r.end.to_world(body.cg));
                let front_reach = body.shape.half[1] - body.shape.centre[1] + body.cg[1];
                // How far past the object's near face the car's centre went (negative: short of it).
                let past = (cg_end - centre).dot(dir) + reach;
                let line = format!(
                    "{name}: object at {:.1},{:.1} size {:.2}x{:.2}x{:.2}; {speed} m/s in; after contact max {:.2} m/s, \
                     end {:.2} m/s; centre {past:.2} m past the near face (front {front_reach:.2} m ahead of it); \
                     energy rise max {:.0} J; contact steps {}, max impulse {:.0} N s; contacts {:.1} us/step",
                    centre.x, centre.y, size.x, size.y, size.z,
                    r.max_speed_after, r.final_speed, r.energy_rise, r.contact_steps, r.max_impulse, r.contact_us
                );
                eprintln!("{line}");
                report += &line;
                report.push('\n');
                assert!(r.contact_steps > 0, "{name}: no contact");
                assert!(past < 0.0, "{name}: the car's centre went through the object");
                assert!(r.max_speed_after <= speed * 1.02 + 0.5, "{name}: faster after the contact");
                assert!(r.energy_rise < 0.01 * body.mass * speed * speed + 500.0, "{name}: energy gained");
            }
            // On its roof: the start pose turned half a turn about its forward axis, 1.5 m up, dropped.
            let ground = ground_at(&world, at.x, at.y).unwrap();
            let roll = Quat::from_array(start.orientation) * Quat::from_rotation_y(std::f32::consts::PI);
            let roof = CarPose { position: [at.x, at.y, ground + 1.5 + lift], orientation: roll.to_array(), velocity: [0.0; 3] };
            for (what, pose) in [("roof", roof), ("drop", CarPose { position: [at.x, at.y, ground + 2.0 + lift], ..start })] {
                let name = format!("{what}-{label}");
                let r = run(&mut car, &mut world, &scenery, pose, dt, 4.0, CarControl { brake: 1.0, ..Default::default() }, &name);
                let up = r.end.rotate([0.0, 0.0, 1.0])[2];
                let line = format!(
                    "{name}: end {:.3} m/s, up.z {up:.2}, deepest box point below the ground over the last second {:.3} m, \
                     energy rise max {:.0} J; contact steps {}, contacts {:.1} us/step",
                    r.final_speed, r.deepest, r.energy_rise, r.contact_steps, r.contact_us
                );
                eprintln!("{line}");
                report += &line;
                report.push('\n');
                assert!(r.final_speed < 0.3, "{name}: still moving");
                assert!(r.deepest < 0.03, "{name}: sunk {} m into the ground", r.deepest);
                assert!(r.energy_rise < 200.0, "{name}: energy gained");
                if what == "roof" {
                    assert!(up < -0.5 && r.contact_steps > 0, "{name}: not resting on its roof");
                }
            }
        }
        std::fs::write(format!("{OUT}/report.txt"), report).unwrap();
    })
    .unwrap();
}

/// The Fiesta coasting at 15 m/s into the nearest prop of each kind on RSF 504 (a 10 kg stake, a 2000 kg post, a
/// 2000 kg log, by the world's masses), at 1/720 s and 7 ms: the prop is thrown, the car loses speed by about the
/// momentum it gave, nothing goes non-finite or faster than the hit can make it, and the prop comes to rest.
#[test]
fn the_physical_car_throws_props() {
    let (Some(_), Some(root), Some(ngp)) = (
        rbr_formats::data::Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let car_name = "Ford_Fiesta_Rally2_ngp7";
    if !root.join("rsfdata/cars").join(format!("{car_name}.zip")).is_file() {
        eprintln!("{car_name} not installed; skipped");
        return;
    }
    let argv = format!(
        "--autopilot /tmp/x --boot --rsf-stage 504 --rsf-car {car_name} --physics physical --ngp-physics {}",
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
        let boot = handle
            .start_pose()
            .unwrap_or_else(|| rbr_physics::step::read::car_pose(runner));
        super::physical::use_body_hull(&mut car, &data, &race, boot, &handle);
        let objects = rbr_physics::step::read::scenery(runner);
        let stage_objects = super::contacts::scenery(&handle);
        let start = super::physical::start_pose(&car, boot, &handle);
        let mut world = rbr_world::StageWorld::new(&handle);
        let lift = car.origin_height_at_init() + 0.05;
        let at = Vec3::from_array(start.position);
        let mass = car.body().mass;
        // The nearest prop of each kind 20 m to 2 km from the start with the ground under it and its run-up, and no
        // fixed object in the run-up's corridor.
        let extent = |o: &rbr_physics::step::read::SceneryObject| {
            let q = Quat::from_array(o.orientation);
            let w: Vec<Vec3> = o.vertices.iter().map(|v| Vec3::from_array(o.position) + q * Vec3::from_array(*v)).collect();
            let lo = w.iter().copied().fold(Vec3::splat(f32::MAX), Vec3::min);
            let hi = w.iter().copied().fold(Vec3::splat(f32::MIN), Vec3::max);
            ((lo + hi) * 0.5, hi - lo)
        };
        let ground_at = |world: &dyn WorldQuery, p: Vec3| {
            world.ground([p.x, p.y, p.z + 5.0], [0.0, 0.0, -1.0], 10.0).map(|h| h.point[2])
        };
        let fixed: Vec<Vec3> = objects.iter().filter(|o| o.inverse_mass == 0.0).map(|o| extent(o).0).collect();
        let props: Vec<_> = objects.iter().filter(|o| o.inverse_mass > 0.0).collect();
        let pick = |want: &dyn Fn(f32, Vec3) -> bool| {
            props
                .iter()
                .map(|o| (o, extent(o)))
                .filter(|(o, (c, size))| {
                    let d = (c.truncate() - at.truncate()).length();
                    if !(20.0..2000.0).contains(&d) || !want(1.0 / o.inverse_mass, *size) {
                        return false;
                    }
                    let dir = (*c - at).truncate().normalize().extend(0.0);
                    let clear = |p: Vec3| ground_at(&world, p).is_some_and(|g| (g - c.z).abs() < 2.0);
                    let lane = |f: &Vec3| {
                        let r = *f - *c;
                        let along = -r.dot(dir);
                        (0.0..15.0).contains(&along) && (r + dir * along).truncate().length() < 2.5
                    };
                    (0..=6).all(|k| clear(*c - dir * (2.0 * k as f32))) && !fixed.iter().any(lane)
                })
                .min_by(|a, b| (a.1 .0 - at).length().total_cmp(&(b.1 .0 - at).length()))
                .map(|(o, (c, size))| (o.handle, 1.0 / o.inverse_mass, c, size))
        };
        type Want<'a> = &'a dyn Fn(f32, Vec3) -> bool;
        let kinds: [(&str, Want); 3] = [
            ("stake", &|m, _| m < 50.0),
            ("post", &|m, s| m > 1000.0 && s.x.max(s.y) < 0.3 && s.z > 0.8),
            ("log", &|m, s| m > 1000.0 && s.x.max(s.y) > 2.0),
        ];
        let picked: Vec<_> = kinds.iter().map(|(what, want)| (*what, pick(*want))).collect();
        let mut report = String::new();
        for dt in [1.0 / 720.0, 0.007] {
            let label = if dt < 0.005 { "720hz" } else { "7ms" };
            for &(what, prop) in &picked {
                let Some((handle, prop_mass, centre, size)) = prop else {
                    eprintln!("no {what} with a clear run-up; skipped");
                    continue;
                };
                let speed = 15.0;
                let dir = (centre - at).truncate().normalize().extend(0.0);
                let from = centre - dir * 12.0;
                let z = ground_at(&world, from).unwrap() + lift;
                let pose = heading([from.x, from.y, z], dir, speed);
                let cg = pose.rotate(car.body().cg);
                let pose = CarPose { position: [from.x - cg[0], from.y - cg[1], z], ..pose };
                let name = format!("prop-{what}-{label}");
                let r = run(&mut car, &mut world, &stage_objects, pose, dt, 6.0, CarControl::default(), &name);
                let hit = r.moved.iter().find(|p| p.handle == handle);
                let thrown = hit.map_or(0.0, |p| (Vec3::from_array(p.position) - centre).length());
                let line = format!(
                    "{name}: {prop_mass:.0} kg {:.2}x{:.2}x{:.2} at {:.1},{:.1}; car {:.2} m/s at the hit, {:.2} 0.1 s later, {:.2} at the end; \
                     prop moved {thrown:.2} m (props moved {}, awake at most {}); car-prop impulse max {:.0} N s a step, {:.0} in all; \
                     energy rise max {:.0} J; contacts {:.1} us/step",
                    size.x, size.y, size.z, centre.x, centre.y,
                    r.speed_at_prop.unwrap_or(f32::NAN), r.speed_after_prop.unwrap_or(f32::NAN), r.final_speed,
                    r.moved.len(), r.props_awake, r.max_prop_impulse, r.prop_impulse_sum, r.energy_rise, r.contact_us
                );
                eprintln!("{line}");
                report += &line;
                report.push('\n');
                assert!(r.speed_at_prop.is_some(), "{name}: the car never met the prop");
                assert!(thrown > 0.2, "{name}: the prop did not move");
                assert!(r.max_speed_after <= speed * 1.02 + 0.5, "{name}: faster after the contact");
                assert!(r.energy_rise < 0.01 * mass * speed * speed + 500.0, "{name}: energy gained");
            }
        }
        std::fs::write(format!("{OUT}/props.txt"), report).unwrap();
    })
    .unwrap();
}

/// The hull the physical car collides as is the car model's collision body, placed as the viewer places the model on
/// our car: its lowest point over the wheels' contact level at rest, its length and width against the wheelbase, the
/// track and the tyres (`notes/physical-car.md` "Body contacts"). Skipped without the data env.
#[test]
fn the_physical_car_s_hull_sits_where_the_model_is_drawn() {
    let (Some(_), Some(root), Some(ngp)) = (
        rbr_formats::data::Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    for car_name in ["Ford_Fiesta_Rally2_ngp7", "Citroen_C2_GT_S1600_ngp6", "Alpine_A110_Rally_RGT_ngp6"] {
        if !root.join("rsfdata/cars").join(format!("{car_name}.zip")).is_file() {
            eprintln!("{car_name} not installed; skipped");
            continue;
        }
        let argv = format!(
            "--autopilot /tmp/x --boot --rsf-stage 504 --rsf-car {car_name} --physics physical --ngp-physics {}",
            ngp.display()
        );
        let env = |name| std::env::var_os(name).map(PathBuf::from);
        let mut args =
            crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root.clone())).unwrap();
        on_big_stack(move || {
            let data = rbr_formats::data::Data::new(args.data.clone(), env("RBR_PATCH"));
            let rsf = args.rsf.clone().unwrap();
            let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
            args.stage = rsf.stage(weather.letter_char());
            let stage = stage_data(&data, &args.stage, car_pack::SLOT).unwrap();
            let (data, race) = crate::race::race(&args, data, &stage, car_pack::SLOT).unwrap();
            let live = crate::live::Live::boot(&data, &args.stage, &race, &stage, Default::default(), false).unwrap();
            let chosen = super::physical::race_car(&race, None).unwrap();
            let mut car = super::physical::build(&race, &chosen, crate::profile::Profile::PHYSICAL.engine).unwrap();
            let box_shape = car.body().shape;
            let wheels = car.wheels().map(|w| w.pose.centre());
            let contact_z = -car.origin_height_at_init();
            let model = crate::boot::car_model_body(&data, &race).unwrap();
            let mesh = &model.vertices;
            let design = car.wheels().map(|w| w.pose.centre());
            assert_eq!(design, wheels);
            let handle = live.runner().world_handle();
            let boot = handle
                .start_pose()
                .unwrap_or_else(|| rbr_physics::step::read::car_pose(live.runner()));
            let fit = super::physical::fit_body_hull(&mut car, &data, &race, boot, &handle).unwrap();
            let wheelbase = wheels[0][1].abs().max(wheels[2][1].abs()) + 0.0;
            let wb = (wheels[0][1] - wheels[2][1]).abs();
            let track = [(wheels[0][0] - wheels[1][0]).abs(), (wheels[2][0] - wheels[3][0]).abs()];
            let span = |a: usize| fit.high[a] - fit.low[a];
            eprintln!(
                "{car_name}: mesh {} vertices; model wheels {:?}; hull offset {:?}; our wheels {wheels:?}; contact level z {contact_z:.3}\n  \
                 hull low {:?} high {:?}; lowest over the contact level {:.3} m; length {:.2} (wheelbase {wb:.2}, {wheelbase:.2}), \
                 width {:.2} (tracks {track:?}), height {:.2}; the box was {:?}",
                mesh.len(),
                model.wheels,
                fit.offset,
                fit.low,
                fit.high,
                fit.low[2] - contact_z,
                span(1),
                span(0),
                span(2),
                box_shape,
            );
            let t = rerbr_contacts::BodyTemplate::of_hull(car.body_hull().unwrap()).unwrap();
            eprintln!("  template: {} vertices, {} planes, {} samples", t.vertices(), t.planes(), t.samples());
            // Settled at the start the hull stands this far over the ground under it.
            let start = super::physical::start_pose(&car, boot, &handle);
            let mut world = rbr_world::StageWorld::new(&handle);
            car.place(start);
            car.settle(1.0 / 720.0, &mut world, 2.0);
            let pose = car.pose();
            let ground = world.ground([pose.position[0], pose.position[1], pose.position[2] + 3.0], [0.0, 0.0, -1.0], 6.0);
            let lowest = car.body_hull().unwrap().iter().map(|v| v[2]).fold(f32::MAX, f32::min);
            let clearance = pose.position[2] + lowest - ground.unwrap().point[2];
            eprintln!("  settled: the hull's lowest point {clearance:.3} m over the ground under the origin");
            assert!((0.15..0.35).contains(&clearance), "{car_name}: {clearance}");
        })
        .unwrap();
    }
}
