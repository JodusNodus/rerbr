//! The car's spec, the boot walk's input for the car's files (C5, `notes/car-model.md`): from `--car-spec`, from a
//! pack (pack -> spec), or from a retail slot's physics folder in NGP's `physics.rbz`. The walk builds the car's files
//! for the surface from it (`rbr_ngp_car::init_nodes`, inside the boot). No pack text is rendered or written. A spec
//! without an `ngp` namespace is refused for NGP's boot (the faithful init needs it), not for our physical car.

use rbr_car_spec::car::Car;
use rbr_formats::car_pack;
use std::path::Path;

/// The car spec at `path` (`--car-spec`); with `ngp` (NGP's boot) it needs its `ngp` namespace, as
/// [`rbr_ngp_car::init_nodes`] needs it; our physical car's build does not.
pub fn from_spec(path: &Path, ngp: bool) -> Result<Car, String> {
    let car = rbr_ngp_car::read_car(path).map_err(|e| format!("--car-spec {e}"))?;
    if ngp && !car.namespaces.contains_key(rbr_ngp_car::NAMESPACE) {
        return Err(format!(
            "--car-spec {}: the spec has no `ngp` namespace; the faithful physics needs it (import a pack with `ngp-car import`)",
            path.display()
        ));
    }
    Ok(car)
}

/// `pack` as a spec (`rbr_ngp_car::import`): normal pack loading, so the gate drives the spec path.
pub fn from_pack(pack: &car_pack::Pack) -> Result<Car, String> {
    let name = pack.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let files: Vec<rbr_ngp_car::PackFile> =
        pack.files()?.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect();
    Ok(rbr_ngp_car::import(&name, &files).map_err(|e| format!("{}: {e}", pack.path().display()))?.car)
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
