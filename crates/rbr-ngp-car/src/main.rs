//! `ngp-car coverage PACK...` prints which keys of each pack the core owns; `ngp-car import PACK OUT.json` writes the car;
//! `ngp-car export CAR.json OUT_DIR` writes the pack back; `ngp-car fill CAR.json OUT.json [--corpus DIR...]` fills a
//! car that has no `ngp` namespace from the installed packs nearest it (default `$RBR_RSF/rsfdata/cars`);
//! `ngp-car own CAR.json ngp.json [--grip SURFACE=FRONT,REAR...]` writes the car's own NGP values (`own`) and `ngp-car lay CAR.json ngp.json
//! OUT.json [--reference NAME]` lays them over an installed pack; `ngp-car pose PACK T_LF T_RF T_LR T_RR` prints the
//! wheels' poses at strut travels.

use rbr_ngp_car::{coverage, export, import, read_dir, write_dir};
use std::path::Path;

fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The value after `name` in the arguments.
fn option(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

/// The folders of installed packs: each `--corpus`, else `$RBR_RSF`'s.
fn corpus(args: &[String]) -> Vec<std::path::PathBuf> {
    let dirs: Vec<std::path::PathBuf> =
        args.windows(2).filter(|w| w[0] == "--corpus").map(|w| w[1].clone().into()).collect();
    match dirs.is_empty() {
        true => rbr_ngp_car::fill::default_dirs(std::env::var_os("RBR_RSF").map(std::path::PathBuf::from).as_deref()),
        false => dirs,
    }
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
            let (mut peers, skipped) = rbr_ngp_car::fill::load_peers(&corpus(rest));
            // `--reference NAME`: the one peer whose name is NAME (a car the user picks as the base, not the nearest).
            if let Some(name) = option(rest, "--reference") {
                peers.retain(|p| p.name == name);
                if peers.is_empty() {
                    return Err(format!("no installed pack named {name}"));
                }
            }
            for s in &skipped {
                eprintln!("skipped: {s}");
            }
            let mut car = rbr_ngp_car::read_car(Path::new(&args[1]))?;
            // `--keep-core`: the source's own core with the filled pack as plain text, for a core the pack's holes
            // cannot read.
            let report = if rest.iter().any(|a| a == "--keep-core") {
                let (kept, report) = rbr_ngp_car::fill_keeping_core(&car, &peers)?;
                car = kept;
                report
            } else {
                rbr_ngp_car::fill::fill_ngp(&mut car, &peers)?
            };
            for note in &report.notes {
                println!("note: {note}");
            }
            car.write(Path::new(&args[2]))?;
            println!("filled from {} ({} packs skipped)", report.reference, skipped.len());
            Ok(())
        }
        Some("own") if args.len() >= 3 => {
            let rest = &args[3..];
            let car = rbr_ngp_car::read_car(Path::new(&args[1]))?;
            // `--grip SURFACE=FRONT,REAR`, each surface's.
            let grip = rest.windows(2).filter(|w| w[0] == "--grip").map(|w| {
                let (surface, axles) = w[1].split_once('=')?;
                let (front, rear) = axles.split_once(',')?;
                Some((surface.to_owned(), [front.parse().ok()?, rear.parse().ok()?]))
            });
            let grip = grip.collect::<Option<_>>().ok_or("--grip SURFACE=FRONT,REAR")?;
            let own = rbr_ngp_car::own::Own::of(&car, &grip, &rbr_ngp_car::fill::load_peers(&corpus(rest)).0)?;
            let text = serde_json::to_string_pretty(&own).map_err(|e| e.to_string())?;
            std::fs::write(&args[2], text + "\n").map_err(|e| format!("{}: {e}", args[2]))
        }
        Some("lay") if args.len() >= 4 => {
            let rest = &args[4..];
            let car = rbr_ngp_car::read_car(Path::new(&args[1]))?;
            let (mut peers, _) = rbr_ngp_car::fill::load_peers(&corpus(rest));
            if let Some(name) = option(rest, "--reference") {
                peers.retain(|p| p.name == name);
            }
            rbr_ngp_car::own::Own::read(Path::new(&args[2]))?.lay_over(&car, &peers)?.write(Path::new(&args[3]))
        }
        Some("export") if args.len() == 3 => {
            let car = rbr_ngp_car::read_car(Path::new(&args[1]))?;
            write_dir(&export(&car)?, Path::new(&args[2]))
        }
        _ => Err("usage: ngp-car coverage PACK... | import PACK OUT.json | export CAR.json OUT_DIR | fill CAR.json OUT.json [--corpus DIR...] [--reference NAME] [--keep-core] | own CAR.json ngp.json [--grip SURFACE=FRONT,REAR...] | lay CAR.json ngp.json OUT.json [--reference NAME] | pose PACK T_LF T_RF T_LR T_RR (the wheels' poses at strut travels, m; `-` for the rest travel)".into()),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("ngp-car: {e}");
        std::process::exit(2);
    }
}
