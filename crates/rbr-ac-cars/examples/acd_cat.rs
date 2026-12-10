//! `acd_cat CAR_DIR FILE...`: prints files of a car's data (the archive decrypted in memory, else the folder).
use rbr_ac_cars::source::{CarData, Prefer};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, files) = args.split_first().ok_or("usage: acd_cat CAR_DIR FILE...")?;
    let data = CarData::open(std::path::Path::new(dir), Prefer::Archive)?;
    for f in files {
        println!("=== {f}\n{}", data.text(f).ok_or(format!("no {f}"))?);
    }
    Ok(())
}
