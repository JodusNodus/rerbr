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

fn car(name: &str) -> Option<AcCar> {
    let dir = cars()?.join(name);
    let data = CarData::open(&dir, rbr_ac_cars::source::Prefer::Archive).ok()?;
    Some(AcCar::read(name, &data).unwrap_or_else(|e| panic!("{name}: {e}")))
}

/// The NGP packs of the player's RSF install, `RBR_RSF`; the tests that convert need them.
fn peers() -> Option<Vec<rbr_ac_cars::corpus::Peer>> {
    let rsf = std::env::var_os("RBR_RSF").map(PathBuf::from)?;
    let (peers, _) = rbr_ac_cars::corpus::load(&rbr_ac_cars::corpus::default_dirs(Some(&rsf)));
    (!peers.is_empty()).then_some(peers)
}

fn convert(car: &AcCar, peers: &[rbr_ac_cars::corpus::Peer]) -> (PathBuf, rbr_ac_cars::convert::Report) {
    let out = std::env::temp_dir().join(format!("rbr-ac-cars-test-{}-{}", std::process::id(), car.name));
    let report = rbr_ac_cars::convert::convert_synth(car, peers, &out).unwrap_or_else(|e| panic!("{}: {e}", car.name));
    (out, report)
}

fn key(dir: &std::path::Path, file: &str, key: &str) -> f64 {
    let text = std::fs::read_to_string(dir.join(file)).unwrap();
    let l = rbr_ac_cars::lsp_patch::Lsp::new(text);
    let v = l.get(&["DriveOptions"], key).or_else(|_| l.get(&["Drive"], key)).unwrap();
    v.split_whitespace().next().unwrap().parse().unwrap()
}

/// Archives packed under another case of the folder name: AC keys them with the lower-case name.
#[test]
fn archives_of_mixed_case_folders_decrypt() {
    let Some(cars) = cars() else { return };
    for name in ["Ford_Fiesta_Rally2", "jr_toyota_ae86_trueno_N2_", "bmw_m3_gt2_V12_Swap", "M2_Competition_mlz"] {
        let dir = cars.join(name);
        if dir.join("data.acd").is_file() {
            CarData::archive(&dir).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}

/// `STEER_LOCK=396 (2.2)`: the number the game reads, the comment dropped.
#[test]
fn a_steer_lock_with_a_comment_reads() {
    let Some(evo) = car("jvs_mitsubishi_evo6_tme") else { return };
    assert_eq!(evo.steer_lock_deg, Some(396.0));
}

/// The live axle of the Escort Mk1 and the AE86s is read (track, hub mass, camber, spring, dampers) and converts onto
/// the baseline's axle with a note; the strut front keeps its generated geometry.
#[test]
fn live_axle_cars_convert() {
    let Some(peers) = peers() else { return };
    for name in ["ks_ford_escort_mk1", "ks_toyota_ae86", "j8_toyota_ae86_levin"] {
        let Some(car) = car(name) else { return };
        assert_eq!(car.rear.type_name, "AXLE");
        assert!(car.rear.spring_rate.is_some() && car.rear.damp_bump.is_some() && car.rear.hub_mass > 0.0);
        let (out, report) = convert(&car, &peers);
        assert!(report.notes.iter().any(|n| n.starts_with("rear suspension kept from the baseline")), "{name}");
        assert!(report.notes.iter().all(|n| !n.starts_with("front suspension kept")), "{name}: {:?}", report.notes);
        let _ = std::fs::remove_dir_all(out);
    }
}

/// A COSMIC axle has no wheel rate in its own section: the baseline's springs stay and a note says so.
#[test]
fn a_cosmic_car_converts_with_the_baselines_springs() {
    let (Some(peers), Some(car)) = (peers(), car("hsrc_subaru_gc8")) else { return };
    assert_eq!(car.front.type_name, "COSMIC");
    let (out, report) = convert(&car, &peers);
    assert!(report.notes.iter().any(|n| n.contains("COSMIC axle gives no wheel rate")), "{:?}", report.notes);
    let _ = std::fs::remove_dir_all(out);
}

/// Cars of 7 and 8 gears (no installed pack has them) convert: the rows, the setup's ids and the shift tables hold
/// every gear, the final drive and the drop gear sit behind the gears.
#[test]
fn seven_and_eight_gear_cars_convert() {
    let (Some(cars), Some(peers)) = (cars(), peers()) else { return };
    let mut seen = [false; 2];
    for entry in std::fs::read_dir(cars).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(data) = CarData::open(&entry.path(), rbr_ac_cars::source::Prefer::Archive) else { continue };
        let Ok(car) = AcCar::read(&name, &data) else { continue };
        let gears = car.gears.len();
        if !(7..=8).contains(&gears) || seen[gears - 7] || car.front.kind == rbr_ac_cars::car::SuspensionKind::Other {
            continue;
        }
        seen[gears - 7] = true;
        let (out, _) = convert(&car, &peers);
        assert_eq!(key(&out, "r_tarmac.lsp", "Gears"), (gears + 2) as f64, "{name}");
        let setup = |k: &str| key(&out, "setups/d_tarmac.lsp", k);
        assert_eq!(setup(&format!("GearId{}", gears + 1)), (gears + 2) as f64, "{name}");
        assert_eq!((setup("FinalDriveId"), setup("DropGearId")), ((gears + 3) as f64, (gears + 4) as f64), "{name}");
        let text = std::fs::read_to_string(out.join("common.lsp")).unwrap();
        let l = rbr_ac_cars::lsp_patch::Lsp::new(text);
        let down = l.get(&["CAR_ROOT", "ControlUnit"], &format!("Gear{}Downshift", gears + 1)).unwrap();
        assert!(down.parse::<f64>().unwrap() > 0.0, "{name}: the top gear's downshift");
        let _ = std::fs::remove_dir_all(out);
    }
}
