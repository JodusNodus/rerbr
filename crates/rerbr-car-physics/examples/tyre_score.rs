//! Measurements for scripts/tyre-calibrate.py. Only cloned tables change. A nonzero
//! trial reports just the cells it touches, plus the shared decision checks.
//! `--speeds CAR` supplies the flat-road peaks for harness/tyre_wet.py.
#[path = "common/probe.rs"]
mod probe;
#[allow(dead_code)]
#[path = "../tests/common/rig.rs"]
mod rig;

use glam::{Mat3, Vec3};
use rbr_car_spec::car::Car;
use rerbr_car_physics::{
    aero, air::Air, build_with, catalogue, defaults::GRAVITY, support::brake_from_100, BuildOptions,
};
use rerbr_tyre_model::catalogue::{of, types, Built, Set, Type};
use rerbr_tyre_model::grip::Ground;
use rerbr_tyre_model::rig::capacity;
use rerbr_tyre_model::wheel::{Force, Input, Surface};

fn trial(original: &Type, [pattern, wet, gravel, cross]: [f64; 4]) -> Type {
    let mut t = original.clone();
    let scale = |p: f64| 1.0 + p / 100.0;
    match t.name.as_str() {
        "rally-tarmac-dry" | "rally-tarmac-soft" | "rally-tarmac-wet" => {
            t.grip.tarmac.wet.side *= scale(if t.name == "rally-tarmac-wet" { wet } else { pattern });
            t.grip.gravel.dry.side *= scale(cross);
        }
        "rally-gravel-hard" | "rally-gravel-soft" => t.grip.gravel.wet.side *= scale(gravel),
        _ => {}
    }
    t
}

fn changed(before: &Type, after: &Type, tag: u32) -> bool {
    let m = rbr_formats::world::material(tag);
    let depth = m.soil_thickness();
    let here = |t: &Type| {
        t.grip.on(
            Ground::of(m.class, depth > 0.0),
            m.friction_static().into(),
            depth.into(),
            m.water_factor().into(),
            t.studded,
        )
    };
    here(before) != here(after)
}

// A comparison without a driver, load transfer, alignment, suspension or differential.
// Give each of the car's fitted tyres a quarter of weight plus aero load, all at the
// pure lateral peak. A flat-road estimate, not an upper bound on a banked corner.
fn ideal(spec: &Car, tyres: &[Built; 4], surface: Surface, kmh: f32) -> Result<f32, String> {
    let weight = spec.mass.ok_or("no mass")? as f32 * GRAVITY;
    let v = kmh / 3.6;
    let a = aero::Aero::build(spec);
    let down = -aero::forces(&a, Air::default().density(), v, 0.0, &Mat3::IDENTITY, [Vec3::ZERO; 2]).0.z;
    let mut sum = 0.0;
    for (i, t) in tyres.iter().enumerate() {
        let ax = &spec.tyres[i / 2];
        let x = Input {
            dt: 1.0 / 720.0,
            v_forward: v,
            radius: ax.radius.or(spec.tyre_radius).ok_or("no tyre radius")? as f32,
            width: ax.tread_width.or(ax.width).ok_or("no tyre width")? as f32,
            load: (weight + down) * 0.25,
            surface,
            ..Default::default()
        };
        sum += capacity(&catalogue::brush(t), &x, &Force { left: 1.0, ..Default::default() }).ok_or("no side peak")?;
    }
    Ok(sum / weight)
}

fn car(spec: &Car, ty: &Type, tag: u32, surface: Surface, emit: impl Fn(&str, f64)) -> Result<(), String> {
    let family = if ty.name.starts_with("rally-gravel-") { "gravel" } else { "tarmac" };
    let setup = spec.default_setup_for(family);
    let variant = spec.variant_for(family);
    let built = catalogue::sized_on(spec, ty, family, setup)?;
    emit("ideal_g", ideal(&spec.resolve(variant, setup)?, &built, surface, 60.0)?.into());
    let c = probe::corner(&probe::run(spec, family, None, ty, tag, "ramp-steer,60,0.08,0.65".parse()?)?)?;
    emit("lateral_g", c.lateral_g.abs());
    emit("kmh", c.kmh);
    emit("time_s", c.time);
    emit("steer", c.steer);
    emit("beta_deg", c.beta);
    emit("force_per_load", c.force_per_load.into());
    emit("peak_per_load", c.peak_per_load.into());
    for (wheel, pct) in ["fl", "fr", "rl", "rr", "front", "rear", "all"].into_iter().zip(c.usage) {
        if let Some(p) = pct {
            emit(&format!("{wheel}_pct"), p.into())
        }
    }
    let mut car = build_with(
        spec,
        BuildOptions {
            tyres: catalogue::boxes(&built),
            variant: variant.map(str::to_owned),
            setup: setup.map(str::to_owned),
            ..Default::default()
        },
    )?;
    let stop = brake_from_100(&mut car, &mut probe::pad::Pad(tag));
    if !stop.finite {
        return Err("invalid stop".into());
    }
    emit("stop_m", stop.distance.ok_or("failed to stop")?.into());
    Ok(())
}

fn measure(ty: &Type, tag: u32, cars: &[Car]) -> Result<(), String> {
    let t = &ty.name;
    let emit = |key: &str, v: f32| println!("{t}\t{tag}\t{key}\t{v}");
    let r = rig::fitted(ty, tag, None, None);
    emit("side", r.side());
    emit("brake", r.brake());
    emit("drive", r.drive());
    emit("locked", r.locked());
    let road = t.starts_with("rally-tarmac-");
    if !(road && matches!(tag, 37..=39 | 49 | 50) || t.starts_with("rally-gravel-") && matches!(tag, 49..=51)) {
        return Ok(());
    }
    for (what, values) in rig::shape(ty, tag) {
        for (i, v) in values.into_iter().enumerate() {
            emit(&format!("shape/{what}/{i}"), v)
        }
    }
    for i in 0..=180 {
        let angle = i as f32 * 0.5;
        let [fy, _, mz] = r.at(angle, 0.0);
        emit(&format!("fy/{angle}"), fy);
        emit(&format!("mz/{angle}"), mz);
    }
    for i in -50..=50 {
        let k = i as f32 / 50.0;
        emit(&format!("fx/{k}"), r.at(0.0, k)[1]);
        for angle in [2, 5, 8] {
            let [fy, fx, _] = r.at(angle as f32, k);
            emit(&format!("mixed/{angle}/{k}/fy"), fy);
            emit(&format!("mixed/{angle}/{k}/fx"), fx);
        }
    }
    if tag == 51 {
        // Croft-White's stage-speed shape and the low-speed wet gravel rig.
        // Match the sampling and loads in data/tyre-targets.csv.
        for (speed, load) in [(72.0, 4000.0), (5.4, 6700.0)] {
            let at = r.clone().kmh(speed).load(load);
            let curve: Vec<_> = (0..=160).map(|i| at.at(i as f32 * 0.25, 0.0)[0]).collect();
            let peak = curve.iter().copied().fold(0.0, f32::max);
            if speed == 72.0 {
                emit("gravel-cw-mu-y30-over-peak", curve[120] / peak);
                emit("gravel-cw-alpha90", curve.iter().position(|v| *v >= 0.9 * peak).unwrap() as f32 * 0.25);
            } else {
                for i in [10, 20, 40, 60] {
                    emit(&format!("gravel-wet-mu-y-a{}", i as f32 * 0.25), curve[i] / peak);
                }
            }
        }
    }
    if tag == 39 {
        for v in [49, 54, 69, 98, 138] {
            let at = r.clone().kmh(v as f32);
            let peak = at.side();
            emit(&format!("speed/{v}"), peak);
            if v == 54 {
                for angle in [20, 30, 90] {
                    emit(&format!("slide/{angle}"), at.at(angle as f32, 0.0)[0] / peak)
                }
            }
        }
    }
    for (i, spec) in cars.iter().enumerate() {
        car(spec, ty, tag, r.x.surface, |key, v| println!("{t}\t{tag}\tcar/{i}/{key}\t{v}"))
            .map_err(|why| format!("car {i} on {t} material {tag}: {why}"))?;
    }
    Ok(())
}

fn speeds(car: &Car) -> Result<(), String> {
    let setup = car.default_setup_for("tarmac");
    let spec = car.resolve(car.variant_for("tarmac"), setup)?;
    println!("tyre,material,kmh,ideal_g");
    for (name, tag) in [("rally-tarmac-dry", 37), ("rally-tarmac-wet", 39)] {
        let ty = rerbr_tyre_model::catalogue::by_name(name).unwrap();
        let wheels = catalogue::sized_on(car, ty, "tarmac", setup)?;
        let surface = rig::fitted(ty, tag, None, None).x.surface;
        for kmh in 25..=200 {
            let g = ideal(&spec, &wheels, surface, kmh as f32)?;
            println!("{name},{tag},{kmh},{g}");
        }
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if(|s| s == "--speeds").is_some() {
        return speeds(&probe::read(&args.next().ok_or("expected car spec or pack")?)?);
    }
    let p: [f64; 4] =
        std::array::from_fn(|_| args.next().expect("four percentage changes").parse().expect("percentage"));
    let cars = args.map(|path| probe::read(&path)).collect::<Result<Vec<_>, _>>()?;
    let tyres: Vec<_> = types().iter().map(|t| trial(t, p)).collect();
    let table = include_str!("../../../data/tyre-corners.csv");
    let run = |(original, ty): (&Type, &Type)| {
        for line in table.lines().skip(1) {
            let mut row = line.split(',');
            if row.next() != Some(ty.name.as_str()) {
                continue;
            }
            let tag = row.next().unwrap().parse().unwrap();
            if p == [0.0; 4] || changed(original, ty, tag) {
                measure(ty, tag, &cars)?
            }
        }
        Ok::<(), String>(())
    };
    let pairs = types().iter().zip(&tyres);
    if p == [0.0; 4] {
        // The script parallelises the trials. Spread the full baseline across tyres here.
        std::thread::scope(|s| {
            let jobs: Vec<_> = pairs.map(|pair| s.spawn(move || run(pair))).collect();
            jobs.into_iter().try_for_each(|job| job.join().unwrap())
        })?;
    } else {
        for pair in pairs {
            run(pair)?
        }
    }
    for (name, v) in rig::decisions(&tyres) {
        println!("-\t0\t{name}\t{v}")
    }
    for (kind, tag, share) in rig::CLASSIC {
        let [pro, classic] = [Set::Pro, Set::Classic].map(|set| {
            let ty = tyres.iter().find(|t| t.name == of(set, kind).name).unwrap();
            rig::fitted(ty, tag, None, None)
        });
        for (name, ratio) in [("side", classic.side() / pro.side()), ("brake", classic.brake() / pro.brake())] {
            println!("-\t{tag}\tclassic/{kind}/{name}\t{}", (ratio - share).abs() / rig::SHARE_TOLERANCE);
        }
    }
    Ok(())
}
