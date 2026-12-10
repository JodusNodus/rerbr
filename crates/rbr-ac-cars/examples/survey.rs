//! `survey [CARS_DIR] [OUT_DIR] [--spec]`: converts every car folder through the core (`spec::from_car_dir`, then
//! the fill from the installed NGP car nearest it, `$RBR_RSF/rsfdata/cars`; `--spec`: the version 2 car written as
//! `<name>/car.json` under OUT_DIR, its init trees built on all surfaces to prove it runs) and prints
//! `name<TAB>OK|error` per car. With OUT_DIR the packs are written under it, else a temp folder is used and
//! removed. Peers are loaded once for the whole survey. `AC_ROOT` gives the default CARS_DIR.
use rbr_ac_cars::source::Prefer;
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let spec = std::env::args().any(|a| a == "--spec");
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--spec").collect();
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
        let result = rbr_ac_cars::spec::from_car_dir(&e.path(), Prefer::Archive).and_then(|made| {
            let mut car = made.car;
            let report = rbr_ngp_car::fill::fill_ngp(&mut car, &peers)?;
            let mut notes = made.notes;
            notes.extend(report.notes);
            if spec {
                for surface in ["tarmac", "gravel", "snow"] {
                    rbr_ngp_car::init_nodes(&car, surface)?;
                }
                let dir = out.join(&name);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                car.write(&dir.join("car.json"))?;
            } else {
                let files = rbr_ngp_car::export(&car)?;
                rbr_ngp_car::write_dir(&files, &out.join(&name))?;
            }
            Ok(notes)
        });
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
