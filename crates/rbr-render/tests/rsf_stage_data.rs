//! RSF stages of an RSF install (`RBR_RSF`) load their textures from their own folders. Skipped without it.

use rbr_render::stage::{self, Selection};
use std::path::PathBuf;

/// 245 Chirdonhead Snow's `O` has no remap lines and no track plates: it draws its `N` variant's snow, not its base
/// track's (22 Chirdonhead) summer plates (issue #24).
#[test]
fn a_snow_variant_without_its_own_plates_takes_its_sibling_variants() {
    let Some(root) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("skipping: RBR_RSF not set");
        return;
    };
    let maps = root.join("Maps");
    let folder = maps.join("245-Chirdonhead Snow");
    if !folder.is_dir() {
        eprintln!("skipping: no 245-Chirdonhead Snow");
        return;
    }
    let name = folder.join("track-245_O").to_string_lossy().into_owned();
    let mut stage = stage::load(&maps, &name, Selection::default()).expect("loads");
    stage.load_textures(&maps).expect("textures");
    assert!(stage.report.missing_textures.is_empty(), "{:?}", stage.report.missing_textures);
    let plates: Vec<&str> = stage
        .textures
        .values()
        .map(|t| t.request.as_str())
        .filter(|r| r.to_ascii_lowercase().contains("tracktextureplate"))
        .collect();
    assert!(!plates.is_empty());
    for request in plates {
        assert!(request.to_ascii_lowercase().starts_with("track-245_n_textures"), "{request}");
    }
}
