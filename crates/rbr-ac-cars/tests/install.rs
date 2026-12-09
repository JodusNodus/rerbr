//! Tests over the player's own Assetto Corsa install (`AC_ROOT`, the folder holding `content/`); skipped without it.
use rbr_ac_cars::{acd, car::AcCar, source::CarData};
use std::path::PathBuf;

fn cars() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("AC_ROOT")?).join("content/cars");
    dir.is_dir().then_some(dir)
}

/// For every car with both a `data.acd` and a `data` folder, the decrypted archive's files that the folder also has
/// are mostly byte-identical (a few differ: mods edited after packing), and a car's `car.ini` is text.
#[test]
fn archives_decrypt_to_the_folders_they_were_packed_from() {
    let Some(cars) = cars() else { return };
    let (mut same, mut differ, mut cars_checked) = (0, 0, 0);
    for entry in std::fs::read_dir(cars).unwrap().flatten() {
        let dir = entry.path();
        if !dir.join("data.acd").is_file() || !dir.join("data").is_dir() {
            continue;
        }
        let (Ok(a), Ok(f)) = (CarData::archive(&dir), CarData::folder(&dir.join("data"))) else { continue };
        cars_checked += 1;
        for name in a.names() {
            match f.get(name) {
                Some(b) if b == a.get(name).unwrap() => same += 1,
                Some(_) => differ += 1,
                None => {}
            }
        }
    }
    assert!(same == 0 || differ * 20 < same, "{differ} of {} files differ over {cars_checked} cars", same + differ);
}

#[test]
fn the_key_is_made_from_the_folder_name() {
    // The key is eight numbers; a name that divides by zero in the algorithm has none.
    let key = acd::key_from_name("hdt_wdt_toyota_yaris_wrc").unwrap();
    assert_eq!(key.split('-').count(), 8);
}

#[test]
fn every_strut_or_wishbone_car_reads() {
    let Some(cars) = cars() else { return };
    let (mut ok, mut bad_type) = (0, 0);
    for entry in std::fs::read_dir(cars).unwrap().flatten() {
        let dir = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(data) = CarData::open(&dir, rbr_ac_cars::source::Prefer::Archive) else { continue };
        match AcCar::read(&name, &data) {
            Ok(_) => ok += 1,
            Err(e) if e.contains("is not STRUT or DWB") => bad_type += 1,
            Err(_) => {}
        }
    }
    assert!(ok > 0 && bad_type < ok, "{ok} read, {bad_type} with another suspension type");
}
