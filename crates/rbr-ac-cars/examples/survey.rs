//! `survey [CARS_DIR] [OUT_DIR] [--median] [--spec]`: converts every car folder without a donor through the spec (`spec::from_car_dir`,
//! then the pack of the installed NGP car nearest it, `$RBR_RSF/rsfdata/cars`; `--median`: the launcher's path, the
//! median of the nearest seven; `--spec`: the version 2 car of `spec::car_from_spec`, written as `<name>/car.json`
//! under OUT_DIR, its init trees built for tarmac to prove it runs) and prints `name<TAB>OK|error` per car. With OUT_DIR the packs are written under it,
//! else a temp folder is used and removed. `AC_ROOT` gives the default CARS_DIR.
use rbr_ac_cars::{
    car::AcCar,
    source::{CarData, Prefer},
};
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let median = std::env::args().any(|a| a == "--median");
    let spec = std::env::args().any(|a| a == "--spec");
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--median" && a != "--spec").collect();
    let cars = args
        .first()
        .filter(|a| !a.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("AC_ROOT").map(|r| PathBuf::from(r).join("content/cars")));
    let cars = cars.ok_or("survey needs CARS_DIR or AC_ROOT")?;
    let out = args
        .get(1)
        .filter(|a| !a.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("rbr-ac-survey"));
    let rsf = std::env::var_os("RBR_RSF").map(PathBuf::from);
    let (peers, _) = rbr_ngp_car::fill::load_peers(&rbr_ngp_car::fill::default_dirs(rsf.as_deref()));
    let mut entries: Vec<_> = std::fs::read_dir(&cars).map_err(|e| e.to_string())?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let result = if spec {
            rbr_ac_cars::spec::from_car_dir(&e.path(), Prefer::Archive).and_then(|made| {
                let (car, notes) = rbr_ac_cars::spec::car_from_spec(&made.spec, &peers)?;
                // The car must build its init trees (what --car-spec runs) on every surface.
                for surface in ["tarmac", "gravel", "snow"] {
                    rbr_ngp_car::init_nodes(&car, surface)?;
                }
                let dir = out.join(&name);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                car.write(&dir.join("car.json"))?;
                let mut all = notes;
                all.extend(made.notes);
                Ok(all)
            })
        } else if median {
            CarData::open(&e.path(), Prefer::Archive)
                .and_then(|d| AcCar::read(&name, &d))
                .and_then(|car| rbr_ac_cars::convert::convert_synth(&car, &peers, &out.join(&name)))
                .map(|r| r.notes)
        } else {
            rbr_ac_cars::spec::from_car_dir(&e.path(), Prefer::Archive).and_then(|made| {
                let mut report = rbr_ac_cars::convert::convert_spec(&made.spec, &peers, &out.join(&name))?;
                report.notes.extend(made.notes);
                Ok(report.notes)
            })
        };
        match result {
            Ok(notes) => println!(
                "{name}\tOK\t{}",
                notes
                    .iter()
                    .filter(|n| n.contains("kept") || n.starts_with("displacement") || n.starts_with("no frontal"))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" | ")
            ),
            Err(err) => println!("{name}\t{}", err.replace('\n', " ")),
        }
    }
    if args.get(1).is_none_or(|a| a.is_empty()) {
        let _ = std::fs::remove_dir_all(&out);
    }
    Ok(())
}
