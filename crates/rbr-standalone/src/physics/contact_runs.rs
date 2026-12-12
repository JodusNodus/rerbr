//! The body's contacts on a real stage (RSF 504, Ford Fiesta Rally2): the physical car driven into a tree and a
//! large fixed object, dropped on its roof and dropped upright, each at the live step (1/720 s) and the car's own
//! (0.007 s). It must stop at the obstacle without passing through it, not gain energy, and rest on its roof or its
//! wheels above the ground. Traces go to `/tmp/rerbr-contacts/`. Skipped without the data env.

use std::fmt::Write as _;
use std::path::PathBuf;

use glam::{Mat3, Quat, Vec3};
use rbr_formats::car_pack;
use rerbr_car_contract::{CarControl, CarPhysics, CarPose, WorldQuery};

use super::contacts::Contacts;
use super::on_big_stack;
use crate::stage::stage_data;
use rerbr_contacts::Scenery;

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

/// The deepest of the box's 26 lattice points below the ground straight under it, m (negative: all above).
fn below_ground(car: &dyn CarPhysics, world: &dyn WorldQuery) -> f32 {
    let body = car.body();
    let pose = car.pose();
    let mut deepest = f32::MIN;
    for i in -1..=1 {
        for j in -1..=1 {
            for k in -1..=1 {
                let l = [i as f32, j as f32, k as f32];
                let local: [f32; 3] = std::array::from_fn(|a| body.shape.centre[a] + l[a] * body.shape.half[a]);
                let p = pose.to_world(local);
                if let Some(hit) = world.ground([p[0], p[1], p[2] + 3.0], [0.0, 0.0, -1.0], 6.0) {
                    deepest = deepest.max(hit.point[2] - p[2]);
                }
            }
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
}

/// Steps `car` from `pose` for `seconds` under `control` with the contacts; the trace to `name`.
#[allow(clippy::too_many_arguments)]
fn run(
    car: &mut rerbr_car_physics::Car,
    world: &mut dyn WorldQuery,
    scenery: &std::sync::Arc<Scenery>,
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
    };
    let mut trace = String::from("# t x y z speed up_z contacts deepest impulse energy_rise below_ground\n");
    let mut touched = false;
    let steps = (seconds / dt).round() as u32;
    let mut timed = 0u32;
    for k in 0..steps {
        car.step(dt, &control, world);
        let t0 = std::time::Instant::now();
        let c = contacts.step(car, world);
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
    std::fs::create_dir_all(OUT).unwrap();
    std::fs::write(format!("{OUT}/{name}.txt"), trace).unwrap();
    out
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
    if !root.join("rsfdata/cars").join(car_name).is_dir() {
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
        let mut car = super::physical::build(&data, &race, &chosen, "curve").unwrap();
        let t0 = std::time::Instant::now();
        let objects = rbr_physics::step::read::scenery(runner);
        let scenery = super::contacts::scenery(runner);
        eprintln!(
            "scenery: {} objects, {} fixed hulls, built in {:.0} ms",
            objects.len(),
            scenery.len(),
            t0.elapsed().as_secs_f64() * 1e3
        );
        let start = super::physical::start_pose(&car, runner);
        let mut world = rbr_physics::step::read::StageWorld::new(runner);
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
