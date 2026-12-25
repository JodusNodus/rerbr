//! NGP physics for the cars ReRBR installed: a pack's `car.json` is our core alone and its `ngp.json` the car's own NGP
//! values (`rbr_ngp_car::own`), which are laid over one of the NGP packs the player has (`notes/ngp-fill.md`), once, on
//! the form's load ([`update`]). The player's own cars in `vehicles/` are left as they are.

use std::path::{Path, PathBuf};

use rbr_ngp_car::fill::{self, Peer};
use rbr_ngp_car::own::{Own, FILE};

use crate::official;

/// Gives the cars ReRBR installed in `home` that lack an `ngp` namespace (the packs' and [`official::copies`]) theirs,
/// over the NGP packs in `corpus`. The errors, one per car.
pub fn update(home: &Path, corpus: &[PathBuf]) -> Vec<String> {
    let packs = std::fs::read_dir(official::Kind::Car.dir(home)).into_iter().flatten().filter_map(Result::ok);
    fill_missing(packs.map(|e| e.path()).chain(official::copies(home)), corpus)
}

/// Whether the car in `folder` states its NGP values but has no `ngp` namespace yet (one that does not read does not).
fn lacks_ngp(folder: &Path) -> bool {
    folder.join(FILE).is_file()
        && rbr_ngp_car::read_car(&folder.join("car.json"))
            .is_ok_and(|c| !c.namespaces.contains_key(rbr_ngp_car::NAMESPACE))
}

/// [`update`] for the cars in `folders` (the packs are loaded only when a car needs one; none, nothing changes).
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

/// Lays the `ngp.json` in `folder` over a pack of `peers` into its `car.json`, the core kept exactly.
fn fill_car(folder: &Path, peers: &[Peer]) -> Result<(), String> {
    let path = folder.join("car.json");
    let car = Own::read(&folder.join(FILE))?.lay_over(&rbr_ngp_car::read_car(&path)?, peers)?;
    let staged = path.with_file_name("car.json.new");
    car.write(&staged)?;
    std::fs::rename(&staged, &path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Catalog, VEHICLES};
    use crate::content::kind::btb::tests::write;

    /// The checks' car's core with its NGP values over RSF's packs (`RBR_RSF`; skipped without either): the file keeps the
    /// core exactly and gains the `ngp` namespace; a second update changes nothing, and the player's own car stays.
    #[test]
    fn the_fill_keeps_the_core_and_adds_ngp() {
        let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
        let Some(before) = rbr_car_spec::fixture::checks_spec() else { return };
        let corpus = fill::default_dirs(Some(&rsf));
        let (peers, _) = fill::load_peers(&corpus);
        if peers.is_empty() {
            return;
        }
        let own_values = serde_json::to_vec(&Own::of(&before, &Default::default(), &peers).unwrap()).unwrap();
        let home = crate::test_dir("ngp-fill");
        let id = "vw-golf-ii-gti-16v-gra";
        let (folder, own) = (home.join(VEHICLES).join(id), home.join(VEHICLES).join("mine"));
        for folder in [&folder, &own] {
            write(&folder.join("Cars/golf/golf.sgc"), b"model");
            before.write(&folder.join("car.json")).unwrap();
            write(&folder.join(FILE), &own_values);
        }
        write(&folder.join("builtin-version"), b"1");
        assert_eq!(update(&home, &corpus), Vec::<String>::new());
        let read = |folder: &Path| rbr_ngp_car::read_car(&folder.join("car.json")).unwrap();
        assert!(read(&own).namespaces.is_empty());
        let mut after = read(&folder);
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
        write(&path.with_file_name(FILE), br#"{"format": 1, "files": {}}"#);
        let bytes = std::fs::read(&path).unwrap();
        assert!(update(&home, &[home.join("no-packs")]).is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
