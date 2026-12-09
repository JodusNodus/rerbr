//! Every RSF pack through the car and back (`RBR_RSF`; skipped without it).

use rbr_car_spec::car::Car;
use rbr_ngp_car::scan::{atof, is_number};
use rbr_ngp_car::{export, import, read_dir, PackFile};
use std::path::PathBuf;

fn packs() -> Option<Vec<PathBuf>> {
    let root = PathBuf::from(std::env::var_os("RBR_RSF")?).join("rsfdata/cars");
    let mut dirs: Vec<PathBuf> =
        std::fs::read_dir(root).ok()?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.is_dir()).collect();
    dirs.sort();
    (!dirs.is_empty()).then_some(dirs)
}

/// How a file differs from its original: nothing, only in white space and the text of numbers the physics reads the same
/// (`Ok`), or really (`Err` with the first difference).
fn compare(a: &PackFile, b: &PackFile) -> Result<bool, String> {
    if a.bytes == b.bytes {
        return Ok(true);
    }
    let (ta, tb) = (String::from_utf8_lossy(&a.bytes), String::from_utf8_lossy(&b.bytes));
    let (wa, wb): (Vec<&str>, Vec<&str>) = (ta.split_whitespace().collect(), tb.split_whitespace().collect());
    if wa.len() != wb.len() {
        return Err(format!("{}: {} tokens against {}", a.name, wa.len(), wb.len()));
    }
    for (x, y) in wa.iter().zip(&wb) {
        let same = x == y || (is_number(x) && is_number(y) && atof(x).to_bits() == atof(y).to_bits());
        if !same {
            return Err(format!("{}: `{x}` against `{y}`", a.name));
        }
    }
    Ok(false)
}

#[test]
fn every_rsf_pack_round_trips() {
    let Some(packs) = packs() else {
        eprintln!("RBR_RSF unset: skipped");
        return;
    };
    let (mut identical, mut files, mut unclaimed) = (0, 0, 0);
    for dir in &packs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let pack = read_dir(dir).unwrap();
        let done = import(&name, &pack).unwrap_or_else(|e| panic!("{name}: {e}"));
        unclaimed += done.report.unclaimed.len();
        // The three groups: the geometry (and its rest pose), the diffs, the setup ranges.
        for w in 0..4 {
            let s = &done.car.suspension[w];
            assert!(s.lower_arm_pivot.is_some() && !s.top_mounts.is_empty(), "{name}: wheel {w}'s geometry");
            let pose = s.at_init.as_ref().unwrap_or_else(|| panic!("{name}: wheel {w} has no rest pose"));
            assert!(pose.camber.abs() < 0.2 && pose.toe.abs() < 0.2, "{name}: wheel {w} {pose:?}");
            assert!((pose.wheel_centre[2] - pose.contact[2] - done.car.tyre_radius.unwrap()).abs() < 1e-9);
        }
        assert!(
            done.car.driveline.diffs.rear.kind.is_some() || done.car.driveline.diffs.front.kind.is_some(),
            "{name}"
        );
        assert!(done.car.setup.contains_key("corners.LF.spring_rate"), "{name}: setup ranges");
        assert!(done.car.driveline.gear_engage_time.is_some(), "{name}: shift times");
        // Through JSON as a file would be.
        let car = Car::from_json(&done.car.to_json()).unwrap();
        assert_eq!(car, done.car, "{name}: the car changes through JSON");
        let back = export(&car).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back.len(), pack.len(), "{name}: files");
        for (a, b) in pack.iter().zip(&back) {
            assert_eq!(a.name, b.name);
            files += 1;
            identical += compare(a, b).unwrap_or_else(|e| panic!("{name}: {e}")) as usize;
        }
    }
    eprintln!(
        "{} packs, {files} files, {identical} byte-identical, {unclaimed} slots left in the namespace",
        packs.len()
    );
}
