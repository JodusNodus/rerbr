//! The physical car's side of the slice-1 comparison (`notes/physical-car.md` item 1): for every RSF pack
//! (`RBR_CAR_PACKS`, else `RBR_RSF/rsfdata/cars`), one CSV row with the rest settle, standing-start
//! acceleration and declutched full-pedal braking from 100 km/h on the flat plane, at the game's step.
//! The NGP side is `rbr-standalone` on the flat pad (see the note's slice-1 summary); `harness/` scripts
//! there are not reused beyond their manoeuvre definitions, which `support` mirrors. `--engine curve|realistic`
//! picks the engine model (default `curve`).
//!
//! The run's tyre is our brush on the library's default compound (decision 2: the tyre is not part of the car,
//! and the car runs our tyre models only).

use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::support::{accelerate, brake_from_100, settle, FlatPlane};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut engine = "curve".to_owned();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--engine" if i + 1 < args.len() => {
                engine = args[i + 1].clone();
                i += 2;
            }
            other => {
                eprintln!("pace: unexpected argument {other} (usage: pace [--engine curve|realistic])");
                std::process::exit(2);
            }
        }
    }
    if !["curve", "realistic"].contains(&engine.as_str()) {
        eprintln!("pace: --engine {engine}: curve or realistic");
        std::process::exit(2);
    }
    let mut roots = Vec::new();
    if let Some(v) = std::env::var_os("RBR_CAR_PACKS") {
        roots.extend(std::env::split_paths(&v));
    }
    if roots.is_empty() {
        match std::env::var_os("RBR_RSF") {
            Some(rsf) => roots.push(std::path::PathBuf::from(rsf).join("rsfdata/cars")),
            None => {
                eprintln!("RBR_CAR_PACKS/RBR_RSF unset");
                std::process::exit(2);
            }
        }
    }
    println!("car,layout,mass_kg,rest_origin_m,rest_cg_m,rest_load_n,t60_s,t100_s,brake100_m,brake100_time_s");
    let mut paths = Vec::new();
    for root in &roots {
        if let Ok(entries) = std::fs::read_dir(root) {
            paths.extend(entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()));
        }
    }
    paths.sort();
    let mut world = FlatPlane;
    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let files = rbr_ngp_car::read_dir(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let spec = rbr_ngp_car::import(&name, &files).unwrap_or_else(|e| panic!("{name}: {e}")).car;
        let layout = format!("{:?}", spec.driveline.layout.unwrap_or(rbr_car_spec::Layout::Awd));
        let mass = spec.mass.unwrap_or(0.0);
        let build = || {
            let options = rerbr_car_physics::BuildOptions {
                tyres: rerbr_car_physics::default_tyres(),
                engine: engine.clone(),
                variant: None,
                setup: None,
            };
            rerbr_car_physics::build_with(&spec, options).unwrap_or_else(|e| panic!("{name}: {e}"))
        };
        let mut car = build();
        let rest = settle(&mut car, &mut world, 3.0);
        let mut car = build();
        let accel = accelerate(&mut car, &mut world, 30.0);
        let mut car = build();
        let brake = brake_from_100(&mut car, &mut world);
        let f = |v: Option<f32>| v.map(|x| format!("{x:.3}")).unwrap_or_default();
        println!(
            "{name},{layout},{mass:.0},{:.4},{:.4},{:.0},{},{},{},{}",
            rest.origin_height,
            rest.cg_height,
            rest.load_sum,
            f(accel.t60),
            f(accel.t100),
            f(brake.distance),
            f(brake.time),
        );
        let _ = car.body();
    }
}
