//! `rbr-ac-cars inspect CAR_DIR` prints what the conversion reads of a car; `rbr-ac-cars acd-check CAR_DIR`
//! compares a car's `data.acd` (decrypted in memory) with its `data` folder, file by file.
use rbr_ac_cars::{
    car::AcCar,
    source::{CarData, Prefer},
};
use std::path::Path;

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, dir) = match args.as_slice() {
        [c, d, ..] => (c.as_str(), Path::new(d)),
        _ => {
            return Err(
                "usage: rbr-ac-cars inspect|acd-check|convert CAR_DIR [--folder] [--donor PACK --out DIR]".into()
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
        "convert" => {
            let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
            let donor = flag("--donor").ok_or("convert needs --donor PACK_DIR")?;
            let out = flag("--out").ok_or("convert needs --out DIR")?;
            let data = CarData::open(dir, prefer)?;
            let car = AcCar::read(&name, &data)?;
            let report = rbr_ac_cars::convert::convert(&car, Path::new(donor), Path::new(out))?;
            for (file, what, old, new) in &report.changes {
                println!("{file:24} {what:44} {old} -> {new}");
            }
            for note in &report.notes {
                println!("note: {note}");
            }
            println!("{} values changed; pack written to {out}", report.changes.len());
            Ok(())
        }
        other => Err(format!("unknown command {other}")),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("rbr-ac-cars: {e}");
        std::process::exit(1);
    }
}
