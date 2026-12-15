//! `ngp-car coverage PACK...` prints which keys of each pack the core owns; `ngp-car import PACK OUT.json` writes the car;
//! `ngp-car export CAR.json OUT_DIR` writes the pack back; `ngp-car fill CAR.json OUT.json [--corpus DIR...]` fills a
//! car that has no `ngp` namespace from the installed packs nearest it (default `$RBR_RSF/rsfdata/cars`).

use rbr_ngp_car::{coverage, export, import, read_dir, write_dir};
use std::path::Path;

fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("coverage") if args.len() > 1 => {
            let mut all = coverage::Coverage::default();
            let mut families = std::collections::BTreeMap::<&str, coverage::Count>::new();
            println!("{:<44} {:>6} {:>6} {:>6} {:>7}", "pack", "core", "ns", "core %", "derived");
            let (mut over, mut kept, mut views) = (0, 0, 0);
            for p in &args[1..] {
                let done = import(&name(Path::new(p)), &read_dir(Path::new(p))?)?;
                let (o, k) = (coverage::overrides(&done.car), done.report.kept.len());
                (over, kept) = (over + o, kept + k);
                views += coverage::derived(&done.car);
                let c = coverage::of(&done.car);
                let t = c.total();
                println!(
                    "{:<44} {:>6} {:>6} {:>5.1}% {:>7}",
                    name(Path::new(p)),
                    t.core,
                    t.namespace,
                    100.0 * t.core as f64 / t.total().max(1) as f64,
                    coverage::derived(&done.car)
                );
                for (k, v) in &c.by_file {
                    let a = all.by_file.entry(k).or_default();
                    (a.core, a.namespace) = (a.core + v.core, a.namespace + v.namespace);
                }
                for (k, v) in &c.by_family {
                    let a = families.entry(k).or_default();
                    (a.core, a.namespace) = (a.core + v.core, a.namespace + v.namespace);
                }
            }
            println!("\nall packs: {views} derived views; {over} per-surface overrides held by the core, {kept} claimable keys kept verbatim (a surface differing where the field is not layered)");
            println!("\nall packs, by file");
            for (k, v) in &all.by_file {
                println!("{k:<24} core {:>6}  namespace {:>7}", v.core, v.namespace);
            }
            println!("\nall packs, by family");
            for (k, v) in &families {
                println!("{k:<24} core {:>6}  namespace {:>7}", v.core, v.namespace);
            }
            Ok(())
        }
        Some("import") if args.len() == 3 => {
            let p = Path::new(&args[1]);
            let done = import(&name(p), &read_dir(p)?)?;
            for (id, why) in &done.report.unclaimed {
                eprintln!("left in the namespace: {id}: {why}");
            }
            done.car.write(Path::new(&args[2]))
        }
        Some("pose") if args.len() == 6 => {
            let p = Path::new(&args[1]);
            let travels: Vec<Option<f32>> = args[2..].iter().map(|t| t.parse().ok()).collect();
            let travels = [travels[0], travels[1], travels[2], travels[3]];
            for (w, pose) in rbr_ngp_car::poses_at(&name(p), &read_dir(p)?, travels)?.iter().enumerate() {
                println!("{w} {pose:?}");
            }
            Ok(())
        }
        Some("fill") if args.len() >= 3 => {
            let rest = &args[3..];
            let mut dirs: Vec<std::path::PathBuf> =
                rest.windows(2).filter(|w| w[0] == "--corpus").map(|w| w[1].clone().into()).collect();
            if dirs.is_empty() {
                dirs = rbr_ngp_car::fill::default_dirs(
                    std::env::var_os("RBR_RSF").map(std::path::PathBuf::from).as_deref(),
                );
            }
            let (mut peers, skipped) = rbr_ngp_car::fill::load_peers(&dirs);
            // `--reference NAME`: the one peer whose name is NAME (a car the user picks as the base, not the nearest).
            if let Some(w) = rest.windows(2).find(|w| w[0] == "--reference") {
                peers.retain(|p| p.name == w[1]);
                if peers.is_empty() {
                    return Err(format!("no installed pack named {}", w[1]));
                }
            }
            for s in &skipped {
                eprintln!("skipped: {s}");
            }
            let mut car = rbr_ngp_car::read_car(Path::new(&args[1]))?;
            let report = rbr_ngp_car::fill::fill_ngp(&mut car, &peers)?;
            for note in &report.notes {
                println!("note: {note}");
            }
            if rest.iter().any(|a| a == "--keep-core") {
                // The source's own core with the filled pack as plain text: for a core the pack's holes cannot read.
                let frozen = rbr_ngp_car::frozen_namespace(&car)?;
                car = rbr_ngp_car::read_car(Path::new(&args[1]))?;
                car.namespaces.insert(rbr_ngp_car::NAMESPACE.to_owned(), frozen);
            }
            car.write(Path::new(&args[2]))?;
            println!("filled from {} ({} packs skipped)", report.reference, skipped.len());
            Ok(())
        }
        Some("export") if args.len() == 3 => {
            let car = rbr_ngp_car::read_car(Path::new(&args[1]))?;
            write_dir(&export(&car)?, Path::new(&args[2]))
        }
        _ => Err("usage: ngp-car coverage PACK... | import PACK OUT.json | export CAR.json OUT_DIR | fill CAR.json OUT.json [--corpus DIR...] [--reference NAME] [--keep-core] | pose PACK T_LF T_RF T_LR T_RR (the wheels' poses at strut travels, m; `-` for the rest travel)".into()),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("ngp-car: {e}");
        std::process::exit(2);
    }
}
