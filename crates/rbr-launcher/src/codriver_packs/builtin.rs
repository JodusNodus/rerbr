//! The built-in co-driver pack: SentientMattress's CC BY 4.0 "Rally Co-Driver Pacenote Cues", shipped as a
//! zip in the binary (`build.rs` zips `rbr-sound`'s `sounds/codriver/` sources) and installed like a downloaded
//! pack on first run. A normal owned pack afterwards: listed, previewed, driven and removed like any other.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::{Fail, BUILTIN_PACK};
use crate::job::Temp;

/// The pack's zip, built from the committed sources (never hand-made).
static ZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/builtin-pack.zip"));

/// Whether the player's folder has the pack installed.
pub fn present(home: &Path) -> bool {
    super::voice_packs(home).iter().any(|p| p.name == BUILTIN_PACK)
}

/// Installs the pack into the player's folder through the normal import path ([`super::import`]), so it validates
/// like a downloaded pack. Existing packs are never overwritten: with the pack (or its numbered sibling) already
/// there this reports it and installs nothing.
pub fn install(home: &Path) -> Result<Vec<String>, Fail> {
    if present(home) {
        return Ok(vec![format!("{BUILTIN_PACK} is already installed")]);
    }
    let temp = Temp::create(home, "builtin-pack")?;
    let zip = temp.0.join("Built-in.zip");
    std::fs::write(&zip, ZIP).map_err(|e| format!("{}: {e}", zip.display()))?;
    super::import(home, &zip, &AtomicBool::new(false))
}

/// Removes the pack and installs it again from the binary's zip.
pub fn reinstall(home: &Path) -> Result<Vec<String>, Fail> {
    super::remove_voice(home, BUILTIN_PACK)?;
    install(home)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The embedded zip imports as a validating pack named like the reserved pack.
    #[test]
    fn zip_installs_a_validating_pack() {
        let home = crate::test_dir("builtin-install");
        std::fs::create_dir_all(&home).unwrap();
        assert!(!present(&home));
        let lines = install(&home).unwrap();
        assert!(present(&home), "{lines:?}");
        let pack = super::super::voice_packs(&home).into_iter().find(|p| p.name == BUILTIN_PACK).unwrap();
        assert!(pack.problem.is_none(), "{:?}", pack.problem);
        assert_eq!(pack.voices, ["sentient-mattress"]);
        // Installing twice never overwrites: the second install reports, adding no sibling.
        let again = install(&home).unwrap();
        assert!(again.iter().any(|l| l.contains("already installed")), "{again:?}");
        assert_eq!(super::super::voice_packs(&home).iter().filter(|p| p.name == BUILTIN_PACK).count(), 1);
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// A deleted pack stays deleted: presence follows the folder, not the install record.
    #[test]
    fn deleted_pack_is_not_reinstalled_by_presence() {
        let home = crate::test_dir("builtin-delete");
        std::fs::create_dir_all(&home).unwrap();
        install(&home).unwrap();
        assert!(present(&home));
        super::super::remove_voice(&home, BUILTIN_PACK).unwrap();
        assert!(!present(&home));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
