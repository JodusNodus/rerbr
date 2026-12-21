//! The car's spec, the boot walk's input for the car's files (C5, `notes/car-model.md`): from `--car-spec`, from a
//! pack (pack -> spec), or from a retail slot's physics folder in NGP's `physics.rbz` (`rbr_ngp_car::import_retail`). The walk builds the car's files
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
