//! The car's spec, the physical car's input and what a spec setup is read over: from `--car-spec`, or a pack's import.
//! NGP's boot reads a pack's own files, and makes a car's with no pack from its spec (`rbr_ngp_car::init_nodes`), so a
//! spec without an `ngp` namespace is refused for NGP's boot, not for our physical car.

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

/// `pack` as a spec (`rbr_ngp_car::import`).
pub fn from_pack(pack: &car_pack::Pack) -> Result<Car, String> {
    let name = pack.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let files: Vec<rbr_ngp_car::PackFile> =
        pack.files()?.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect();
    Ok(rbr_ngp_car::import(&name, &files).map_err(|e| format!("{}: {e}", pack.path().display()))?.car)
}
