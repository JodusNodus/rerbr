//! The built-in co-driver pack: Kokoro-82M's (Apache-2.0) voice bm_daniel rendered offline by
//! `scripts/codriver-tts/build_pack.py`, shipped as a zip in the binary (`build.rs` zips `rbr-sound`'s `sounds/codriver/` sources) and installed like a downloaded
//! pack on first run. A normal owned pack afterwards: listed, previewed, driven and removed like any other.

use std::path::Path;

use super::{Fail, BUILTIN_PACK};
use crate::job::Temp;

/// The pack's zip, built from the committed sources (never hand-made).
static ZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/builtin-pack.zip"));

/// The voice folder the zip carries: the install record (`Settings::builtin_pack`) that tells this pack from an
/// earlier built-in one.
pub const VOICE: &str = "kokoro-daniel";
/// Who speaks it in the choices (the folder and the settings keep [`VOICE`]); [`label`] is what the player reads.
pub const NAME: &str = "Daniel (built in)";

/// The voice's name on the page and in the summary.
pub fn label() -> &'static str {
    rbr_lang::t!("codriver.built_in_voice")
}

/// Whether the player's folder has the pack installed.
pub fn present(home: &Path) -> bool {
    super::voice_packs(home).iter().any(|p| p.name == BUILTIN_PACK)
}

/// Installs the pack into the player's folder through the normal import path ([`super::import_path`]), so it validates
/// like a downloaded pack. Existing packs are never overwritten: with the pack (or its numbered sibling) already
/// there this reports it and installs nothing.
pub fn install(home: &Path) -> Result<Vec<String>, Fail> {
    if present(home) {
        return Ok(vec![format!("{BUILTIN_PACK} is already installed")]);
    }
    let temp = Temp::create(home, "builtin-pack")?;
    let zip = temp.0.join("Built-in.zip");
    std::fs::write(&zip, ZIP).map_err(|e| format!("{}: {e}", zip.display()))?;
    super::import_path(home, &zip)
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

    /// The pack's styles list as the launcher's scan sees them: the default and four more, each calling the corners
    /// its own way (the Calls, Said as and Grades the page offers), the default style first to play.
    #[test]
    fn the_styles_list_with_their_calls() {
        use super::super::choices::{choices, Kind, Source};
        let home = crate::test_dir("builtin-styles");
        std::fs::create_dir_all(&home).unwrap();
        install(&home).unwrap();
        let pack = super::super::voice_packs(&home).into_iter().find(|p| p.name == BUILTIN_PACK).unwrap();
        assert_eq!(pack.styles.len(), 5, "{:?}", pack.styles);
        assert!(
            super::super::call_sets_differ(&pack.dir, &pack.styles, &pack.ranges).0,
            "the Corner numbers row shows"
        );
        let mods = crate::command::CodriverMods::from_dir(pack.dir.clone()).unwrap();
        assert_eq!(mods.style_for("Rbr.ini").as_deref(), Some("Rbr.ini"));
        assert_eq!(mods.style_for("Numeric.ini").as_deref(), Some("Rbr.ini"), "an unknown style plays the default");
        let ladder = |style: &str| {
            let (dir, voices, styles) = (&pack.dir, &pack.voices, &pack.styles);
            let source = Source { pack: Some(BUILTIN_PACK), dir, voices, styles, current: style, ranges: "Rbr.ini" };
            let found = choices(&[source]);
            assert_eq!(found.len(), 1, "{style}");
            assert!(found[0].complete(), "{style}");
            // Every style has a take for each call: a tie, so the current one plays.
            assert_eq!(found[0].fit.style, style);
            assert!(found[0].fits.iter().all(|f| f.good() && f.have == f.total), "{:?}", found[0].fits);
            found[0].ladder.clone().unwrap()
        };
        let default = ladder("Rbr.ini");
        assert_eq!(
            (default.text().as_str(), default.said.as_str()),
            ("Hairpin, One, Two, Three, Four, Five, Six, Flat", "Six left")
        );
        assert_eq!(default.kind(), Kind::Numbers);
        let swapped = ladder("Numeric-Swapped.ini");
        assert!(swapped.same_grades(&default) && swapped.direction_first(), "{swapped:?}");
        let descending = ladder("Numeric-Descending.ini");
        assert_eq!(descending.text(), "Hairpin, Six, Five, Four, Three, Two, One, Flat");
        assert!(!descending.direction_first());
        let both = ladder("Numeric-Descending-Swapped.ini");
        assert!(both.same_grades(&descending) && both.direction_first());
        let words = ladder("Descriptive.ini");
        assert_eq!(words.text(), "Hairpin, Bad, Square, K, Medium, Fast, Easy, Flat");
        assert_eq!(words.kind(), Kind::Words);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
