//! The base layer, compiled into the binary (`base/`, via `build.rs`): our own
//! replacements for the game files a disc-less run still reads (no retail data, no
//! game folder beside the exe). Paths mirror the game's DOS paths and archive members
//! are stored as loose files at their member path (e.g. `Misc/prime.lsp`).
//!
//! Small functional game data only (generated tables, `scripts/gen-base-tables.py`);
//! never assets. [`Data`](crate::data::Data) reads the existing layers by path and
//! falls back to these bytes, traced as `embedded`; [`Data::resolve`](crate::data::Data::resolve)
//! never returns them (they have no path).

include!(concat!(env!("OUT_DIR"), "/embedded_base.rs"));

/// The embedded file at `dos_path` (separators and case ignored, as the game reads
/// them), or `None`.
pub fn get(dos_path: &str) -> Option<&'static [u8]> {
    let want: Vec<&str> = dos_path.split(['\\', '/']).filter(|c| !c.is_empty()).collect();
    FILES
        .iter()
        .find(|(path, _)| {
            let have: Vec<&str> = path.split(['\\', '/']).filter(|c| !c.is_empty()).collect();
            have.len() == want.len()
                && have.iter().zip(&want).all(|(a, b)| a.eq_ignore_ascii_case(b))
        })
        .map(|(_, bytes)| *bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_ignores_case_and_separators() {
        // Whatever `base/` holds, a miss stays a miss, also with odd spelling.
        assert_eq!(get("No/Such/File.ini"), None);
        assert_eq!(get("\\\\No\\\\Such\\\\File.ini"), None);
        for (path, bytes) in FILES {
            assert_eq!(get(path), Some(*bytes));
            assert_eq!(get(&path.to_ascii_lowercase().replace('\\', "/")), Some(*bytes));
            assert_eq!(get(&path.to_ascii_uppercase().replace('\\', "/")), Some(*bytes));
        }
    }
}
