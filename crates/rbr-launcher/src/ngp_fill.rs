//! NGP physics for the cars ReRBR installed: a pack's `car.json` is our core alone, so a car without an `ngp` namespace
//! is filled from the NGP packs the player has (`notes/ngp-fill.md`), once, on the form's load ([`update`]). The
//! player's own cars in `vehicles/` are left as they are.

use std::path::{Path, PathBuf};

use rbr_ngp_car::fill::{self, Peer};

use crate::official;

/// The reference pack a car's `ngp` namespace is filled from when the player has it, by the car's folder: the pack the
/// car's own physics was tuned on (`scripts/build-golf-car.sh` forces the same). Without it, the nearest pack.
const REFERENCE_PACKS: &[(&str, &str)] = &[("vw-golf-ii-gti-16v-gra", "VW Golf II GTI 16V GrpA")];

/// Fills the cars ReRBR installed in `home` that lack an `ngp` namespace (the packs' and [`official::copies`]) from the
/// NGP packs in `corpus`. The errors, one per car.
pub fn update(home: &Path, corpus: &[PathBuf]) -> Vec<String> {
    let packs = std::fs::read_dir(official::Kind::Car.dir(home)).into_iter().flatten().filter_map(Result::ok);
    fill_missing(packs.map(|e| e.path()).chain(official::copies(home)), corpus)
}

/// Whether the car in `folder` has a `car.json` without an `ngp` namespace (one that does not read does not).
fn lacks_ngp(folder: &Path) -> bool {
    rbr_ngp_car::read_car(&folder.join("car.json")).is_ok_and(|c| !c.namespaces.contains_key(rbr_ngp_car::NAMESPACE))
}

/// Fills the `ngp` namespace of each car of `folders` that lacks one, from the NGP packs in `corpus` (the peers are
/// loaded only when a car needs it; none, nothing changes). The errors, one per car.
fn fill_missing(folders: impl Iterator<Item = PathBuf>, corpus: &[PathBuf]) -> Vec<String> {
    let needing: Vec<PathBuf> = folders.filter(|folder| lacks_ngp(folder)).collect();
    if needing.is_empty() {
        return Vec::new();
    }
    let (mut peers, _) = fill::load_peers(corpus);
    // Packs converted from other games are no NGP car's data.
    peers.retain(|p| !p.name.ends_with(" (Assetto Corsa)") && !p.name.ends_with(" (DiRT Rally)"));
    if peers.is_empty() {
        return Vec::new();
    }
    let failed = |folder: &PathBuf| fill_car(folder, &peers).err().map(|e| format!("{}: {e}", folder.display()));
    needing.iter().filter_map(failed).collect()
}

/// Fills the `car.json` in `folder` from `peers`: its reference pack when they hold it, else the nearest, the car's
/// own core kept exactly (`rbr_ngp_car::fill_keeping_core`).
fn fill_car(folder: &Path, peers: &[Peer]) -> Result<(), String> {
    let path = folder.join("car.json");
    let car = rbr_ngp_car::read_car(&path)?;
    let reference = REFERENCE_PACKS.iter().find(|(name, _)| folder.ends_with(name)).map(|(_, pack)| *pack);
    let chosen = reference.and_then(|name| peers.iter().position(|p| p.name == name));
    let (kept, _) = match chosen {
        Some(at) => rbr_ngp_car::fill_keeping_core(&car, std::slice::from_ref(&peers[at])),
        None => rbr_ngp_car::fill_keeping_core(&car, peers),
    }?;
    let staged = path.with_file_name("car.json.new");
    kept.write(&staged)?;
    std::fs::rename(&staged, &path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Catalog, VEHICLES};
    use crate::content::kind::btb::tests::write;

    /// The checks' car's core filled from RSF's packs (`RBR_RSF`; skipped without either): the file keeps the core
    /// exactly and gains the `ngp` namespace; a second fill changes nothing, and the player's own car stays.
    #[test]
    fn the_fill_keeps_the_core_and_adds_ngp() {
        let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
        let Some(before) = rbr_car_spec::fixture::checks_spec() else { return };
        let corpus = fill::default_dirs(Some(&rsf));
        let home = crate::test_dir("ngp-fill");
        let id = REFERENCE_PACKS[0].0;
        let (folder, own) = (home.join(VEHICLES).join(id), home.join(VEHICLES).join("mine"));
        for folder in [&folder, &own] {
            write(&folder.join("Cars/golf/golf.sgc"), b"model");
            before.write(&folder.join("car.json")).unwrap();
        }
        write(&folder.join("builtin-version"), b"1");
        assert_eq!(update(&home, &corpus), Vec::<String>::new());
        let read = |folder: &Path| rbr_ngp_car::read_car(&folder.join("car.json")).unwrap();
        assert!(read(&own).namespaces.is_empty());
        let mut after = read(&folder);
        // Packs there (the Golf's own or the nearest): the fill happened; none: the file stayed.
        if fill::load_peers(&corpus).0.is_empty() {
            assert!(after.namespaces.is_empty());
            return;
        }
        assert!(after.namespaces.contains_key(rbr_ngp_car::NAMESPACE));
        after.namespaces.clear();
        assert_eq!(after, before, "the core stays exactly");
        let bytes = std::fs::read(folder.join("car.json")).unwrap();
        assert_eq!(update(&home, &corpus), Vec::<String>::new());
        assert_eq!(std::fs::read(folder.join("car.json")).unwrap(), bytes);
        let mut catalog = Catalog::default();
        catalog.add_vehicles(&home.join(VEHICLES), Path::new("/nonexistent"));
        let car = catalog.all_cars.iter().find(|c| c.key == crate::catalog::spec_key(id)).unwrap();
        assert!(!car.no_ngp, "{:?}", car.unavailable());
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// Without NGP packs the file stays as it is.
    #[test]
    fn without_packs_the_file_is_left_alone() {
        let home = crate::test_dir("ngp-fill-no-packs");
        let path = official::Kind::Car.dir(&home).join("t/car.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        rbr_car_spec::car::Car::new("t").write(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(update(&home, &[home.join("no-packs")]).is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
