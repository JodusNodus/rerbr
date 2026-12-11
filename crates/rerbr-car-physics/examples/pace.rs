//! The physical car's side of the slice-1 comparison (`notes/physical-car.md` item 1): for every RSF pack
//! (`RBR_CAR_PACKS`, else `RBR_RSF/rsfdata/cars`), one CSV row with the rest settle, standing-start
//! acceleration and declutched full-pedal braking from 100 km/h on the flat plane, at the game's step.
//! The NGP side is `rbr-standalone` on the flat pad (see the note's slice-1 summary); `harness/` scripts
//! there are not reused beyond their manoeuvre definitions, which `support` mirrors. `--engine curve|realistic`
//! picks the engine model (default `curve`).
//!
//! `--tyre brush-default|brush-ngp|ngp` picks the run's tyre (decision 2: the tyre is not part of the car):
//! our brush on the library's default compound, our brush calibrated from the pack's tarmac tyre tables, or
//! NGP's tyre itself. The last two read the installed NGP DLL's preset tables at run time and the pack's
//! per-wheel Tyre values from its files (`rbr_tyre::pack`); nothing of NGP's goes into the car spec.

use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::support::{accelerate, brake_from_100, settle, FlatPlane};
use rerbr_tyre_model::wheel::Tyre;

const WHEELS: [&str; 4] = ["CAR_WHEEL_LF", "CAR_WHEEL_RF", "CAR_WHEEL_LB", "CAR_WHEEL_RB"];

/// One key's value under a label suffix in a pack file's text, read the way `rbr-ngp-car`'s scan reads keys.
fn value(text: &str, under: &[&str], key: &str) -> Option<f32> {
    let entries = rbr_ngp_car::scan::entries(text).ok()?;
    let entry = entries.iter().find(|e| e.key == key && e.under(under))?;
    entry.texts(text).first()?.parse().ok()
}

/// The four pack wheels of a pack from its files: each wheel's Tyre block in `tarmac.lsp` (the pad's
/// surface, the race's dry tarmac tyre kind 0 stands for in the presets) and the common file's inverse mass.
fn pack_wheels(files: &[rbr_ngp_car::PackFile], name: &str) -> Result<[rbr_tyre::pack::PackWheel; 4], String> {
    let text = |want: &str| {
        files
            .iter()
            .find(|f| f.name == want)
            .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
            .ok_or_else(|| format!("{name}: no {want}"))
    };
    let tarmac = text("tarmac.lsp")?;
    let common = text("common.lsp")?;
    let inverse_mass = value(&common, &["CAR_ROOT"], "InverseMass").ok_or_else(|| format!("{name}: no InverseMass"))?;
    let get = |t: &str, wheel: &str, key: &str| value(t, &["Wheel", wheel, "Tyre"], key).unwrap_or(0.0);
    Ok(std::array::from_fn(|i| {
        let w = WHEELS[i];
        rbr_tyre::pack::PackWheel {
            carcass_radius: get(&tarmac, w, "CarcassRadius_NGP"),
            tread_depth: get(&tarmac, w, "TreadDepth_NGP"),
            tread_width: get(&tarmac, w, "TreadWidth_NGP"),
            carcass_width: get(&tarmac, w, "CarcassWidth_NGP"),
            sidewall_height: get(&tarmac, w, "SideWallHeight_NGP"),
            carcass_thickness: get(&tarmac, w, "CarcassThickness_NGP"),
            tread_coverage: get(&tarmac, w, "TreadCoverage_NGP"),
            pressure_ratio: get(&tarmac, w, "PressureRatio_NGP"),
            carcass_stiffness_lateral: get(&tarmac, w, "CarcassStiffnessLateral_NGP"),
            carcass_stiffness_torsional: get(&tarmac, w, "CarcassStiffnessTorsional_NGP"),
            vertical_stiffness: get(&tarmac, w, "CarcassStiffnessVertical_NGP"),
            reference_friction: get(&tarmac, w, "Performance_NGP"),
            inverse_mass,
        }
    }))
}

/// One car's tyres under a choice, built once (the brush calibration is the expensive part) and cloned
/// into fresh wheel tyres for each of the run's builds.
enum CarTyres {
    Default,
    Ngp(Box<[rbr_tyre::Wheel; 4]>),
    BrushNgp(Box<[rerbr_tyre_model::wheel::BrushCompound; 4]>),
}

impl CarTyres {
    fn boxes(&self) -> [Box<dyn Tyre>; 4] {
        match self {
            CarTyres::Default => rerbr_car_physics::default_tyres(),
            CarTyres::Ngp(wheels) => {
                std::array::from_fn(|i| Box::new(rbr_tyre::ngp::Ngp::new(&wheels[i])) as Box<dyn Tyre>)
            }
            CarTyres::BrushNgp(compounds) => {
                std::array::from_fn(|i| Box::new(rerbr_tyre_model::wheel::Brush::new(compounds[i])) as Box<dyn Tyre>)
            }
        }
    }
}

fn car_tyres(
    choice: &str,
    tables: Option<&rbr_formats::ngp::Tables>,
    files: &[rbr_ngp_car::PackFile],
    name: &str,
) -> Result<CarTyres, String> {
    match choice {
        "brush-default" => Ok(CarTyres::Default),
        "brush-ngp" | "ngp" => {
            let tables = tables.ok_or("the NGP tables were not loaded")?;
            let pack = pack_wheels(files, name)?;
            let wheels: [rbr_tyre::Wheel; 4] =
                std::array::from_fn(|i| rbr_tyre::pack::wheel_from_tables(tables, 0, i as u32, &pack[i]));
            match choice {
                "ngp" => Ok(CarTyres::Ngp(Box::new(wheels))),
                _ => {
                    let mut compounds = [rerbr_tyre_model::wheel::default_compound(); 4];
                    for i in 0..4 {
                        compounds[i] = rbr_tyre::pack::brush_compound(&wheels[i], &rbr_tyre::Tuning::MODEL)
                            .map_err(|e| format!("{name}: {e}"))?;
                    }
                    Ok(CarTyres::BrushNgp(Box::new(compounds)))
                }
            }
        }
        other => Err(format!("--tyre {other}: brush-default, brush-ngp or ngp")),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut choice = "brush-default".to_owned();
    let mut engine = "curve".to_owned();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--tyre" if i + 1 < args.len() => {
                choice = args[i + 1].clone();
                i += 2;
            }
            "--engine" if i + 1 < args.len() => {
                engine = args[i + 1].clone();
                i += 2;
            }
            other => {
                eprintln!(
                    "pace: unexpected argument {other} (usage: pace [--tyre brush-default|brush-ngp|ngp] [--engine curve|realistic])"
                );
                std::process::exit(2);
            }
        }
    }
    if !["brush-default", "brush-ngp", "ngp"].contains(&choice.as_str()) {
        eprintln!("pace: --tyre {choice}: brush-default, brush-ngp or ngp");
        std::process::exit(2);
    }
    if !["curve", "realistic"].contains(&engine.as_str()) {
        eprintln!("pace: --engine {engine}: curve or realistic");
        std::process::exit(2);
    }
    // The NGP preset tables, read once from the installed DLL (only the NGP choices need them).
    let tables = if choice == "brush-default" {
        None
    } else {
        let data = rbr_formats::data::Data::from_env().unwrap_or_else(|| {
            eprintln!("pace: RBR_DATA/RBR_RSF unset (the NGP DLL is found through them)");
            std::process::exit(2);
        });
        Some(rbr_formats::ngp::load(&data).unwrap_or_else(|e| {
            eprintln!("pace: {e}");
            std::process::exit(2);
        }))
    };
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
        let prepared = car_tyres(&choice, tables, &files, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        let build = || {
            let options = rerbr_car_physics::BuildOptions {
                tyres: prepared.boxes(),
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
