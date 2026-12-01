//! The built-in co-driver pack: Kokoro-82M's (Apache-2.0) voice bm_daniel rendered offline by
//! `scripts/codriver-tts/build_pack.py`, shipped as a zip in the binary (`build.rs` zips `rbr-sound`'s `sounds/codriver/` sources) and installed like a downloaded
//! pack on first run. A normal owned pack afterwards: listed, previewed, driven and removed like any other.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::{Fail, BUILTIN_PACK};
use crate::job::Temp;

/// The pack's zip, built from the committed sources (never hand-made).
static ZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/builtin-pack.zip"));

/// The voice folder the zip carries: the install record (`Settings::builtin_pack`) that tells this pack from an
/// earlier built-in one.
pub const VOICE: &str = "kokoro-daniel";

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

/// Replaces an installed built-in pack (an earlier voice) with this one.
pub fn replace(home: &Path) -> Result<Vec<String>, Fail> {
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
        assert_eq!(pack.voices, [VOICE]);
        // Installing twice never overwrites: the second install reports, adding no sibling.
        let again = install(&home).unwrap();
        assert!(again.iter().any(|l| l.contains("already installed")), "{again:?}");
        assert_eq!(super::super::voice_packs(&home).iter().filter(|p| p.name == BUILTIN_PACK).count(), 1);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
