//! `--car-spec FILE`: a v2 car spec (`notes/car-model.md`) as the car. The faithful physics still reads an NGP pack, so
//! the spec's pack is written to a temporary folder (the pack loader takes paths, not bytes) and removed on drop; the
//! car init runs unchanged on it. A spec without an `ngp` namespace is refused: the faithful init needs it.

use rbr_car_spec::car::Car;
use std::path::{Path, PathBuf};

/// The temporary folder holding a spec's pack.
pub struct SpecPack(PathBuf);

impl SpecPack {
    pub fn write(spec: &Path) -> Result<SpecPack, String> {
        let car = Car::read(spec).map_err(|e| format!("--car-spec {}: {e}", spec.display()))?;
        if !car.namespaces.contains_key(rbr_ngp_car::NAMESPACE) {
            return Err(format!(
                "--car-spec {}: the spec has no `ngp` namespace; the faithful physics needs it (import a pack with `ngp-car import`)",
                spec.display()
            ));
        }
        let files = rbr_ngp_car::export(&car).map_err(|e| format!("--car-spec {}: {e}", spec.display()))?;
        let dir = std::env::temp_dir().join(format!("rbr-car-spec-{}", std::process::id()));
        let pack = SpecPack(dir);
        rbr_ngp_car::write_dir(&files, &pack.0)?;
        Ok(pack)
    }

    pub fn dir(&self) -> &Path {
        &self.0
    }
}

impl Drop for SpecPack {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
