//! `rbr-ac-cars inspect CAR_DIR` prints what the conversion reads of a car; `rbr-ac-cars acd-check CAR_DIR`
//! compares a car's `data.acd` (decrypted in memory) with its `data` folder, file by file.
use rbr_ac_cars::{
    car::AcCar,
    source::{CarData, Prefer},
};
use std::path::Path;

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("add") => return add(&args[1..]),
        Some("list-addable") => return list_addable(&args[1..]),
        Some("pack") => return pack(&args[1..]),
        _ => {}
    }
    let (cmd, dir) = match args.as_slice() {
        [c, d, ..] => (c.as_str(), Path::new(d)),
        _ => {
            return Err(
                "usage: rbr-ac-cars add CAR [--skin NAME] [--cars DIR] [--vehicles DIR] | list-addable [AC_ROOT] | spec CAR_DIR [--folder] --out FILE.json [--corpus DIR...] [--exclude NAME...] [--every N] | pack SPEC.json --out DIR [--provenance] | inspect|acd-check|convert|model CAR_DIR [--folder] --out DIR [--donor PACK | --corpus DIR... [--exclude NAME...] [--every N] [--provenance]]".into()
            )
        }
    };
    let prefer = if args.iter().any(|a| a == "--folder") { Prefer::Folder } else { Prefer::Archive };
    let name = dir
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    match cmd {
        "inspect" => {
            let data = CarData::open(dir, prefer)?;
            let car = AcCar::read(&name, &data)?;
            println!("{name} (from {}): {car:#?}", data.from);
            let (t, rpm) = car.peak_torque();
            println!("peak torque {t:.0} N·m at {rpm:.0} rpm");
            Ok(())
        }
        "acd-check" => {
            let (a, f) = (CarData::archive(dir)?, CarData::folder(&dir.join("data"))?);
            let (mut same, mut differ, mut only_acd, mut only_folder) = (0, Vec::new(), Vec::new(), Vec::new());
            for n in a.names() {
                match f.get(n) {
                    Some(b) if b == a.get(n).unwrap() => same += 1,
                    Some(_) => differ.push(n),
                    None => only_acd.push(n),
                }
            }
            only_folder.extend(f.names().into_iter().filter(|n| a.get(n).is_none()));
            println!(
                "{name}: {same} identical, differ {differ:?}, only in acd {only_acd:?}, only in folder {only_folder:?}"
            );
            Ok(())
        }
        "model" => {
            let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
            let out = flag("--out").ok_or("model needs --out DIR")?;
            let template = flag("--template").ok_or("model needs --template NGP_MODEL.sgc")?;
            let car = AcCar::read(&name, &CarData::open(dir, prefer)?)?;
            let options = rbr_ac_cars::model::Options {
                car: dir.to_owned(),
                template: template.into(),
                skin: flag("--skin").cloned(),
                name: flag("--name").cloned(),
                cancel: None,
            };
            let report = rbr_ac_cars::model::convert(&car, &options, Path::new(out))?;
            report.notes.iter().for_each(|n| println!("{n}"));
            println!("model written to {}", report.model.display());
            Ok(())
        }
        "spec" => {
            let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
            let out = flag("--out").ok_or("spec needs --out FILE.json")?;
            let made = rbr_ac_cars::spec::from_car_dir(dir, prefer)?;
            made.notes.iter().for_each(|n| println!("note: {n}"));
            // The version 2 car: the core filled from the installed pack nearest it (its ngp namespace, the
            // reference's values marked guess at the file's source).
            let mut car = made.car;
            let report = rbr_ngp_car::fill::fill_ngp(&mut car, &corpus(&args))?;
            report.notes.iter().for_each(|n| println!("note: {n}"));
            car.write(Path::new(out))?;
            println!("spec written to {out}");
            Ok(())
        }
        "convert" => {
            let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
            let out = flag("--out").ok_or("convert needs --out DIR")?;
            if args.iter().any(|a| a == "--median") {
                return Err("--median is gone: the fill uses the single nearest installed pack".into());
            }
            let made = rbr_ac_cars::spec::from_car_dir(dir, prefer)?;
            made.notes.iter().for_each(|n| println!("note: {n}"));
            let mut car = made.car;
            let peers = match flag("--donor") {
                // The donor is the one peer, prefiltered: the fill onto it, with its gear count and layout
                // checked here (the donor contract), as the old donor path refused them.
                Some(donor) => {
                    let (peers, skipped) = rbr_ngp_car::fill::load_peers(&[std::path::PathBuf::from(donor)]);
                    let peer =
                        peers.first().ok_or_else(|| format!("the donor pack does not load: {}", skipped.join("; ")))?;
                    let gears = car.driveline.gear_ratios.len();
                    if peer.gear_slots != gears + 2 {
                        return Err(format!(
                            "the donor has {} gear slots (reverse, neutral and {} gears), the car {gears} gears",
                            peer.gear_slots,
                            peer.gear_slots - 2
                        ));
                    }
                    let want_drive = match car.driveline.layout {
                        Some(rbr_car_spec::Layout::Fwd) => rbr_formats::car_specs::Drive::Front,
                        Some(rbr_car_spec::Layout::Rwd) => rbr_formats::car_specs::Drive::Rear,
                        _ => rbr_formats::car_specs::Drive::All,
                    };
                    if peer.specs.drive != want_drive {
                        return Err(format!(
                            "the donor's drive layout ({:?}) is not the car's ({:?})",
                            peer.specs.drive, car.driveline.layout
                        ));
                    }
                    peers
                }
                None => corpus(&args),
            };
            let report = rbr_ngp_car::fill::fill_ngp(&mut car, &peers)?;
            let files = rbr_ngp_car::export(&car)?;
            rbr_ngp_car::write_dir(&files, Path::new(out))?;
            print_report(&report, &car, &args, out);
            Ok(())
        }
        other => Err(format!("unknown command {other}")),
    }
}

/// The installed NGP packs to fill from: `--corpus DIR` (repeatable; default `$RBR_RSF/rsfdata/cars`), minus any whose
/// name contains an `--exclude` (a leave-one-out test), and with `--every N` every Nth pack by name only (a small
/// population, for the dependence test).
fn corpus(args: &[String]) -> Vec<rbr_ngp_car::fill::Peer> {
    let mut dirs: Vec<std::path::PathBuf> =
        args.windows(2).filter(|w| w[0] == "--corpus").map(|w| w[1].clone().into()).collect();
    if dirs.is_empty() {
        dirs = rbr_ngp_car::fill::default_dirs(std::env::var_os("RBR_RSF").map(std::path::PathBuf::from).as_deref());
    }
    let (mut peers, skipped) = rbr_ngp_car::fill::load_peers(&dirs);
    for w in args.windows(2).filter(|w| w[0] == "--exclude") {
        peers.retain(|p| !p.name.to_lowercase().contains(&w[1].to_lowercase()));
    }
    if let Some(n) =
        args.windows(2).find(|w| w[0] == "--every").and_then(|w| w[1].parse::<usize>().ok()).filter(|n| *n > 1)
    {
        peers = peers.into_iter().enumerate().filter(|(i, _)| i % n == 0).map(|(_, p)| p).collect();
    }
    println!("corpus: {} NGP cars ({} packs skipped)", peers.len(), skipped.len());
    peers
}

fn print_report(report: &rbr_ngp_car::fill::FillReport, car: &rbr_car_spec::car::Car, args: &[String], out: &str) {
    for (file, what, old, new) in &report.changes {
        println!("{file:24} {what:44} {old} -> {new}");
    }
    for note in &report.notes {
        println!("note: {note}");
    }
    if args.iter().any(|a| a == "--provenance") {
        for (field, source) in &car.provenance {
            println!("{field:48} {source:?}");
        }
        println!("fields without an entry: {:?} (the file's source)", car.source);
    }
    println!("{} values changed; pack written to {out}", report.changes.len());
}

/// `pack SPEC.json --out DIR`: a version 2 spec ([`rbr_car_spec::car::Car`]) exported to its NGP pack
/// (`rbr_ngp_car::export`: the namespace's text with each hole filled from the core). A version 1 file reads
/// upgraded but has no namespace to export, and is refused there.
fn pack(args: &[String]) -> Result<(), String> {
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let file = args.first().filter(|a| !a.starts_with("--")).ok_or("usage: rbr-ac-cars pack SPEC.json --out DIR")?;
    let out = Path::new(flag("--out").ok_or("pack needs --out DIR")?);
    let car = rbr_car_spec::car::Car::read(Path::new(file))?;
    if args.iter().any(|a| a == "--provenance") {
        for (field, source) in &car.provenance {
            println!("{field:48} {source:?}");
        }
        println!("fields without an entry: {:?} (the file's source)", car.source);
    }
    let files = rbr_ngp_car::export(&car)?;
    rbr_ngp_car::write_dir(&files, out)?;
    println!("pack written to {} ({} files)", out.display(), files.len());
    Ok(())
}

/// The NGP packs the physics is learnt from: RSF's and the added cars' own.
fn corpus_dirs(cars: &Path) -> Vec<std::path::PathBuf> {
    let rsf = std::env::var_os("RBR_RSF").map(std::path::PathBuf::from);
    let mut dirs = rbr_ngp_car::fill::default_dirs(rsf.as_deref());
    dirs.push(cars.join("rsfdata/cars"));
    dirs
}

/// `add CAR [--skin NAME] [--cars DIR] [--vehicles DIR]`: CAR is a car folder, or a name under
/// `$AC_ROOT/content/cars`; DIR the added cars' folder the template is read from (default the player's
/// `cars/`), and `--vehicles` the spec cars' folder the car is written to (default the player's `vehicles/`).
fn add(args: &[String]) -> Result<(), String> {
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let car = args
        .first()
        .filter(|a| !a.starts_with("--"))
        .ok_or("usage: rbr-ac-cars add CAR [--skin NAME] [--cars DIR] [--vehicles DIR]")?;
    let mut dir = Path::new(car).to_owned();
    if !dir.is_dir() {
        if let Some(root) = std::env::var_os("AC_ROOT") {
            dir = Path::new(&root).join("content/cars").join(car);
        }
    }
    let cars = match flag("--cars") {
        Some(d) => d.into(),
        None => rbr_ac_cars::add::cars_folder().ok_or("no player folder (HOME); pass --cars DIR")?,
    };
    let vehicles = match flag("--vehicles") {
        Some(d) => d.into(),
        None => rbr_ac_cars::add::vehicles_folder().ok_or("no player folder (HOME); pass --vehicles DIR")?,
    };
    let added = rbr_ac_cars::add::add(&dir, &cars, &vehicles, &corpus_dirs(&cars), flag("--skin").map(String::as_str))?;
    added.notes.iter().for_each(|n| println!("note: {n}"));
    println!("added {} on the template {} to {}/{}", added.name, added.template, vehicles.display(), added.id);
    Ok(())
}

/// `list-addable [AC_ROOT]`: the cars of the install that read and have peers for their drive layout and gear count.
fn list_addable(args: &[String]) -> Result<(), String> {
    let root = args.first().map(std::path::PathBuf::from).or_else(|| std::env::var_os("AC_ROOT").map(Into::into));
    let root = root.ok_or("list-addable needs AC_ROOT or the install's folder")?;
    let cars = rbr_ac_cars::add::cars_folder().unwrap_or_default();
    let (peers, _) = rbr_ngp_car::fill::load_peers(&corpus_dirs(&cars));
    let mut names: Vec<_> =
        std::fs::read_dir(root.join("content/cars")).map_err(|e| e.to_string())?.flatten().collect();
    names.sort_by_key(|e| e.file_name());
    for e in names {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(data) = CarData::open(&e.path(), Prefer::Archive) else { continue };
        let Ok(car) = AcCar::read(&name, &data) else { continue };
        let core = rbr_ac_cars::spec::to_core(&car);
        let ok = rbr_ngp_car::fill::Want::from_core(&core)
            .map(|w| rbr_ngp_car::fill::nearest_to(&peers, &w, 1).is_ok())
            .unwrap_or(false);
        if ok {
            println!("{name}\t{}", rbr_ac_cars::add::display_name(&e.path()));
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("rbr-ac-cars: {e}");
        std::process::exit(1);
    }
}
