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
    let car = Car::read(path).map_err(|e| format!("--car-spec {}: {e}", path.display()))?;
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
