//! `--car-tests --ct-tests ffb` (measurement tooling, `notes/physical-car.md` "Force feedback, three physics"): the
//! wheel force of each pack car under NGP, the experimental profile and our physical car on the same pad schedules.
//! One CSV per car, physics and schedule in `OUT/ffb/`, one row per step: the control, the torque before NGP's curve
//! (NGP's own filtered torque, or ours from `Car::steering`), the same torque rebuilt from the front tyres as the
//! viewer's "from the tyres" model reads it (`rbr_ffb::tyre_ffb::Levers`, NGP's cars only), the force through NGP's
//! curve at the car's sensitivity, and the state they answer (speed, lateral g, yaw rate, front slip angles and
//! loads). Nothing here steps or writes the physics differently from the other closeness tests.
//!
//! The road's texture (`--ffb-surface`) is not in the physical car's force here: it is the force the car gives.

use std::fmt::Write as _;
use std::path::Path;

use rbr_formats::data::Data;
use rerbr_car_contract::{CarControl, CarPhysics, WorldQuery};
use rerbr_car_tests::manoeuvre::{Manoeuvre, Pad, PadSense};
use rerbr_car_tests::schedules::pedal;

use super::{bench_stage_world, boot_ngp, place_physical, prepare_tyres, Entry, NoWorld, PadPlane};
use crate::args::Args;
use crate::physics::ngp_car::NgpCar;
use crate::physics::physical::{build_physical_car, Rest};
use crate::profile::Profile;
use crate::stage::StageData;

/// The pad schedules: the manoeuvre text of `--manoeuvre` (kind, km/h, amplitude, extra) and the file's name. The
/// ramp is the slow sweep to the grip limit and past it (1.5 % of lock a second), the steps and sines are open loop.
const SCHEDULES: [(&str, &str); 11] = [
    ("ramp60", "ramp-steer,60,0.015"),
    ("ramp100", "ramp-steer,100,0.015"),
    ("step15", "step-steer,80,0.15"),
    ("step40", "step-steer,80,0.4"),
    ("sine05", "sine-steer,80,0.15,0.5"),
    ("sine1", "sine-steer,80,0.15,1"),
    ("sine2", "sine-steer,80,0.15,2"),
    ("sine1big", "sine-steer,80,0.4,1"),
    ("slow05", "sine-steer,10,0.5,0.5"),
    ("circle", "power-in-turn,80,0.2"),
    ("brake", "brake-in-turn,80,0.2,0.4"),
];
/// The standstill schedule's length, s, and its steering sine's frequency (Hz) and amplitude (lock).
const REST_RUN: f32 = 13.0;
/// The steering stays still this long, s: NGP's car after a restore mutes its force for about 4 s (the override timer).
const REST_STILL: f32 = 5.0;
const REST_HZ: f32 = 0.5;
const REST_AMP: f32 = 1.0;
const HEADER: &str = "t,since,speed,steer,thr,brk,torque,torque_tyres,torque_pneu,force,force_tyres,sens,glat,yaw,beta,alpha_l,alpha_r,fz_l,fz_r,fy_l,fy_r,mz_l,mz_r,rack";

pub(super) fn run(
    args: &mut Args,
    data: &Data,
    stage: &StageData,
    entries: &[Entry],
    tables: Option<&'static rbr_formats::ngp::Tables>,
    out_dir: &Path,
) -> Result<(), String> {
    let dir = out_dir.join("ffb");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let surface = args.surface.unwrap_or("tarmac");
    let kind = args.tyre.unwrap_or_else(|| crate::boot::default_tyre(surface));
    let tyre = args.ct_tyre.clone().unwrap_or_else(|| "catalogue".to_string());
    let engine = args.ct_engine.clone().unwrap_or_else(|| "curve".to_string());
    let clutch_help = args.aids.clutch_help;
    let physical_dt = args.ct_step.unwrap_or(1.0 / 720.0);
    // `RERBR_FFB_ONLY=a,b`: only these schedules (the names above, and `rest`).
    let only = std::env::var("RERBR_FFB_ONLY").ok();
    let want = |name: &str| only.as_ref().is_none_or(|o| o.split(',').any(|n| n == name));
    let man = |text: &str| text.parse::<Manoeuvre>().map_err(|e| format!("ffb schedule {text}: {e}"));
    for entry in entries {
        let key = entry.name.replace([' ', '/'], "_");
        let mut plane: Option<(PadPlane, rerbr_car_contract::CarPose, f32)> = None;
        for (label, profile) in [("ngp", Profile::NGP), ("experimental", Profile::EXPERIMENTAL)] {
            eprintln!("ffb: {} {label}", entry.name);
            let (mut ngp, snapshot) = boot_ngp(args, data, stage, entry, clutch_help, profile)?;
            let mut no_world = NoWorld;
            ngp.reset(&snapshot);
            let start = ngp.pose();
            for _ in 0..720 {
                ngp.step(ngp.dt(), &CarControl::default(), &mut no_world);
            }
            if plane.is_none() {
                let (_, hit) = bench_stage_world(ngp.runner(), start.position);
                let tag =
                    hit.as_ref().map(|h| h.surface_tags[0]).or_else(|| ngp.wheels().iter().find_map(|w| w.surface));
                let tag = tag.ok_or("the pad's surface: no wheel on the ground")?;
                let z = hit.as_ref().map_or(0.0, |h| h.point[2]);
                let soil = hit.map_or(0.0, |h| h.soil_depth);
                let s = rbr_physics::step::read::StageWorld::new(ngp.runner()).surface(tag);
                plane = Some((PadPlane { z, surface: s, tag, soil }, start, z));
            }
            ngp.keep_steer_torques();
            let dt = ngp.dt();
            for (name, text) in SCHEDULES.into_iter().filter(|(name, _)| want(name)) {
                ngp.reset(&snapshot);
                ngp.keep_steer_torques();
                let levers = rbr_ffb::tyre_ffb::Levers::default();
                let csv = drive(&mut ngp, &mut no_world, dt, man(text)?, &mut ngp_after(dt, &levers));
                write(&dir, &format!("{key}-{label}-{surface}-{name}.csv"), &csv)?;
            }
            if !want("rest") {
                continue;
            }
            ngp.reset(&snapshot);
            ngp.keep_steer_torques();
            let levers = rbr_ffb::tyre_ffb::Levers::default();
            let csv = rest(&mut ngp, &mut no_world, dt, &mut ngp_after(dt, &levers));
            write(&dir, &format!("{key}-{label}-{surface}-rest.csv"), &csv)?;
        }
        let Some((plane, start, ground_z)) = plane else { continue };
        eprintln!("ffb: {} physical ({tyre}, step {physical_dt})", entry.name);
        let prepared =
            prepare_tyres(&entry.spec, tables, &entry.files, &entry.name, &tyre, &format!("{surface}.lsp"), kind)?;
        let sens = Rest::of(&entry.spec, surface, [100; 3]).sensitivity;
        let fresh = || -> Result<(rerbr_car_physics::Car, PadPlane), String> {
            let mut car = build_physical_car(&entry.spec, &prepared, &engine, surface, None)?;
            place_physical(&mut car, &start, ground_z);
            let mut world = plane.clone();
            car.settle(physical_dt, &mut world, 2.0);
            Ok((car, world))
        };
        for (name, text) in SCHEDULES.into_iter().filter(|(name, _)| want(name)) {
            let (mut car, mut world) = fresh()?;
            let csv = drive(&mut car, &mut world, physical_dt, man(text)?, &mut physical_after(physical_dt, sens));
            write(&dir, &format!("{key}-physical-{surface}-{name}.csv"), &csv)?;
        }
        if !want("rest") {
            continue;
        }
        let (mut car, mut world) = fresh()?;
        let csv = rest(&mut car, &mut world, physical_dt, &mut physical_after(physical_dt, sens));
        write(&dir, &format!("{key}-physical-{surface}-rest.csv"), &csv)?;
    }
    eprintln!("ffb: wrote {}", dir.display());
    Ok(())
}

fn write(dir: &Path, name: &str, text: &str) -> Result<(), String> {
    let path = dir.join(name);
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// What one step's row is made of besides the torques and forces.
struct Row<'a> {
    t: f64,
    since: f32,
    control: &'a CarControl,
    torque: f32,
    tyres: Option<f32>,
    /// The tyres' own part of `tyres` (the pneumatic trail's moment alone, no mechanical trail).
    pneu: Option<f32>,
    force: f32,
    force_tyres: Option<f32>,
    sens: f32,
    alpha: [f32; 2],
    /// The front tyres' lateral force (N) and aligning moment (N m: NGP's is force times its pneumatic trail).
    fy: [f32; 2],
    mz: [f32; 2],
}

fn row<C: CarPhysics>(out: &mut String, car: &C, before: &mut Option<[f32; 3]>, dt: f32, r: Row) {
    const GRAVITY: f32 = 9.81;
    let pose = car.pose();
    let glat = before.map_or(0.0, |prev| {
        let a: [f32; 3] =
            std::array::from_fn(|i| (pose.velocity[i] - prev[i]) / dt + if i == 2 { GRAVITY } else { 0.0 });
        let left = pose.rotate([1.0, 0.0, 0.0]);
        (a[0] * left[0] + a[1] * left[1] + a[2] * left[2]) / GRAVITY
    });
    *before = Some(pose.velocity);
    let f = pose.forward();
    let [vx, vy, _] = pose.velocity;
    let beta = if vx.hypot(vy) < 0.5 { 0.0 } else { (f[0] * vy - f[1] * vx).atan2(f[0] * vx + f[1] * vy).to_degrees() };
    let wheels = car.wheels();
    let opt = |x: Option<f32>| x.map_or(String::new(), |x| format!("{x:.4}"));
    let _ = writeln!(
        out,
        "{:.5},{:.4},{:.4},{:.4},{:.3},{:.3},{:.3},{},{},{:.5},{},{:.2},{:.4},{:.5},{:.3},{:.3},{:.3},{:.1},{:.1},{:.1},{:.1},{:.2},{:.2},{:.5}",
        r.t,
        r.since,
        pose.speed(),
        -r.control.steering,
        r.control.throttle,
        r.control.brake,
        r.torque,
        opt(r.tyres),
        opt(r.pneu),
        r.force,
        opt(r.force_tyres),
        r.sens,
        glat,
        car.body().angular_velocity[2],
        beta,
        r.alpha[0].to_degrees(),
        r.alpha[1].to_degrees(),
        wheels[0].load,
        wheels[1].load,
        r.fy[0],
        r.fy[1],
        r.mz[0],
        r.mz[1],
        car.steering().rack,
    );
}

/// What a run's rows read after each step: the car, the row's text, the control, the seconds into the run, the
/// run's clock and the last velocity (the lateral g's difference).
type After<'a, C> = dyn FnMut(&C, &mut String, &CarControl, f32, f64, &mut Option<[f32; 3]>) + 'a;

/// A pad manoeuvre's run as `run_pad` takes it, to its end.
fn drive<C: CarPhysics>(
    car: &mut C,
    world: &mut dyn WorldQuery,
    dt: f32,
    man: Manoeuvre,
    after: &mut After<C>,
) -> String {
    let per = (0.007 / dt).round().max(1.0) as u32;
    let mut pad = Pad::new(man);
    let mut out = format!("{HEADER}\n");
    let mut before = None;
    let mut t = 0.0f64;
    let start = car.pose().position;
    let mut spun = 0.0f64;
    for step in (100_000u32..).take((600.0 / f64::from(dt)) as usize) {
        let drive = car.drive();
        let sense = PadSense { pose: car.pose(), gear: drive.gear, engine: drive.engine_speed };
        let limit = if drive.rev_limit > 0.0 { drive.rev_limit } else { f32::INFINITY };
        let c = pad.control(step, per, limit, &sense);
        let control = CarControl {
            throttle: pedal(c.throttle),
            brake: pedal(c.brake),
            steering: c.steering,
            flags: c.flags,
            ..Default::default()
        };
        car.step(dt, &control, world);
        t += f64::from(dt);
        if let Some(since) = pad.since() {
            after(car, &mut out, &control, since, t, &mut before);
        }
        if pad.done() {
            break;
        }
        // The ramp's stops, as `run_pad`'s: a sustained spin or too far from the start.
        let pose = car.pose();
        let f = pose.forward();
        let [vx, vy, _] = pose.velocity;
        let beta = if pose.speed() > 3.0 && vx.hypot(vy) > 0.5 {
            (f[0] * vy - f[1] * vx).atan2(f[0] * vx + f[1] * vy).abs()
        } else {
            0.0
        };
        spun = if beta > 60.0f32.to_radians() { spun + f64::from(dt) } else { 0.0 };
        let off = (pose.position[0] - start[0]).hypot(pose.position[1] - start[1]);
        if spun > 1.0 || off > 1200.0 {
            break;
        }
    }
    out
}

/// The standstill run: the foot brake on, the steering still for [`REST_STILL`] s, then a sine of the full lock.
fn rest<C: CarPhysics>(car: &mut C, world: &mut dyn WorldQuery, dt: f32, after: &mut After<C>) -> String {
    let mut out = format!("{HEADER}\n");
    let mut before = None;
    for k in 0..(f64::from(REST_RUN) / f64::from(dt)) as usize {
        let t = k as f32 * dt;
        let wave =
            if t < REST_STILL { 0.0 } else { REST_AMP * (std::f32::consts::TAU * REST_HZ * (t - REST_STILL)).sin() };
        let control = CarControl { brake: 1.0, steering: -wave, ..Default::default() };
        car.step(dt, &control, world);
        after(car, &mut out, &control, t, f64::from(t), &mut before);
    }
    out
}

fn ngp_after<'a>(
    dt: f32,
    levers: &'a rbr_ffb::tyre_ffb::Levers,
) -> impl FnMut(&NgpCar, &mut String, &CarControl, f32, f64, &mut Option<[f32; 3]>) + 'a {
    move |car, out, control, since, t, before| {
        let runner = car.runner();
        let torque = car.steering().steering_torque;
        levers.fold(runner, &car.take_steer_torques());
        let tyres = levers.torque(runner);
        let scratches = rbr_physics::step::read::replay_scratches(runner);
        let alpha = std::array::from_fn(|k| {
            let [lat, long, _] = scratches[k].contact_velocity;
            lat.atan2(long.abs()).abs()
        });
        let sens = rbr_physics::step::read::ffb_inputs(runner).max_torque;
        let r = Row {
            t,
            since,
            control,
            torque,
            tyres: Some(tyres),
            pneu: Some(rbr_ffb::tyre_ffb::torque(runner, 0.0)),
            force: rbr_physics::step::read::ffb_force(runner, torque),
            force_tyres: Some(rbr_physics::step::read::ffb_force(runner, tyres)),
            sens,
            alpha,
            fy: std::array::from_fn(|k| scratches[k].lateral_force),
            mz: std::array::from_fn(|k| scratches[k].lateral_force * scratches[k].pneumatic_trail),
        };
        row(out, car, before, dt, r);
    }
}

fn physical_after<'a>(
    dt: f32,
    sens: f32,
) -> impl FnMut(&rerbr_car_physics::Car, &mut String, &CarControl, f32, f64, &mut Option<[f32; 3]>) + 'a {
    move |car, out, control, since, t, before| {
        let torque = car.steering().steering_torque;
        let wheels = car.wheels();
        let alpha = std::array::from_fn(|k| wheels[k].lateral_slip.atan().abs());
        let r = Row {
            t,
            since,
            control,
            torque,
            tyres: None,
            pneu: None,
            force: rbr_physics::car_body::ffb_curve::curve(torque, false, sens),
            force_tyres: None,
            sens,
            alpha,
            fy: std::array::from_fn(|k| wheels[k].lateral_force),
            mz: std::array::from_fn(|k| wheels[k].aligning_moment),
        };
        row(out, car, before, dt, r);
    }
}
