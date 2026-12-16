//! The car init's parsed files from a car spec (`--car-spec`, and every pack car: pack -> spec -> init,
//! `notes/car-model.md` step 3): the four trees the boot's loader takes for the surface
//! (`rbr_ngp_car::init_nodes`). No pack text is rendered or written. A spec without an `ngp` namespace is
//! refused: the faithful init needs it.

use rbr_car_spec::car::Car;
use rbr_formats::car_pack;
use rbr_formats::lsp::Node;
use std::collections::BTreeMap;
use std::path::Path;

/// A v2 spec with an `ngp` namespace, as [`rbr_ngp_car::init_nodes`] needs.
fn spec(path: &Path) -> Result<Car, String> {
    let car = rbr_ngp_car::read_car(path).map_err(|e| format!("--car-spec {e}"))?;
    if !car.namespaces.contains_key(rbr_ngp_car::NAMESPACE) {
        return Err(format!(
            "--car-spec {}: the spec has no `ngp` namespace; the faithful physics needs it (import a pack with `ngp-car import`)",
            path.display()
        ));
    }
    Ok(car)
}

/// The init trees for `surface` built from the spec at `path`, and the car's name from the spec.
pub fn from_spec(path: &Path, surface: &str) -> Result<(String, BTreeMap<String, Vec<Node>>), String> {
    let car = spec(path)?;
    let name = car.name.clone();
    let nodes = rbr_ngp_car::init_nodes(&car, surface).map_err(|e| format!("--car-spec {}: {e}", path.display()))?;
    Ok((name, nodes))
}

/// The init trees for `surface` built from `pack` through its spec (`rbr_ngp_car::import`): normal pack
/// loading, so the gate drives the spec path.
pub fn from_pack(pack: &car_pack::Pack, surface: &str) -> Result<BTreeMap<String, Vec<Node>>, String> {
    let name = pack.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let files: Vec<rbr_ngp_car::PackFile> =
        pack.files()?.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect();
    let done = rbr_ngp_car::import(&name, &files).map_err(|e| format!("{}: {e}", pack.path().display()))?;
    rbr_ngp_car::init_nodes(&done.car, surface)
}

/// A retail slot car as a spec: the files of its physics folder `dir` (`Physics/s_i2003/`, the exe's table) in NGP's
/// `physics.rbz` at `archive` (separators and case as the archive stores them), imported as a pack's
/// (`rbr_ngp_car::import`), so every car loads through its spec.
pub fn retail(archive: &Path, dir: &str) -> Result<Car, String> {
    use std::io::Read;
    let mut zip = rbr_formats::rbz::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let prefix = dir.replace('\\', "/").to_ascii_lowercase();
    let mut files = Vec::new();
    for k in 0..zip.len() {
        let mut entry = zip.by_index(k).map_err(|e| format!("{}: {e}", archive.display()))?;
        let name = entry.name().map_err(|e| format!("{}: {e}", archive.display()))?.replace('\\', "/");
        let Some(rest) = name.to_ascii_lowercase().strip_prefix(&prefix).map(|_| name[prefix.len()..].to_owned())
        else {
            continue;
        };
        if rest.is_empty() || rest.ends_with('/') {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| format!("{}/{name}: {e}", archive.display()))?;
        files.push(rbr_ngp_car::PackFile { name: rest, bytes });
    }
    if files.is_empty() {
        return Err(format!("{}: no files under {dir}", archive.display()));
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let name = prefix.trim_end_matches('/').rsplit('/').next().unwrap_or(&prefix).to_owned();
    Ok(rbr_ngp_car::import(&name, &files).map_err(|e| format!("{}/{dir}: {e}", archive.display()))?.car)
}
