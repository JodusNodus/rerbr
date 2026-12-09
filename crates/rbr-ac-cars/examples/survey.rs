//! `survey [CARS_DIR] [OUT_DIR] [--median]`: converts every car folder without a donor through the spec (`spec::from_car_dir`,
//! then the pack of the installed NGP car nearest it, `$RBR_RSF/rsfdata/cars`; `--median`: the launcher's path, the
//! median of the nearest seven) and prints `name<TAB>OK|error` per car. With OUT_DIR the packs are written under it,
//! else a temp folder is used and removed. `AC_ROOT` gives the default CARS_DIR.
use rbr_ac_cars::{
    car::AcCar,
    source::{CarData, Prefer},
};
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let median = std::env::args().any(|a| a == "--median");
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--median").collect();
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
    let (peers, _) = rbr_ac_cars::corpus::load(&rbr_ac_cars::corpus::default_dirs(rsf.as_deref()));
    let mut entries: Vec<_> = std::fs::read_dir(&cars).map_err(|e| e.to_string())?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let result = if median {
            CarData::open(&e.path(), Prefer::Archive)
                .and_then(|d| AcCar::read(&name, &d))
                .and_then(|car| rbr_ac_cars::convert::convert_synth(&car, &peers, &out.join(&name)))
        } else {
            rbr_ac_cars::spec::from_car_dir(&e.path(), Prefer::Archive).and_then(|made| {
                let mut report = rbr_ac_cars::convert::convert_spec(&made.spec, &peers, &out.join(&name))?;
                report.notes.extend(made.notes);
                Ok(report)
            })
        };
        match result {
            Ok(r) => println!(
                "{name}\tOK\t{}",
                r.notes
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
