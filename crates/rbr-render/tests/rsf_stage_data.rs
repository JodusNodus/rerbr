//! RSF stages of an RSF install (`RBR_RSF`) load their textures from their own folders. Skipped without it.

use rbr_render::stage::{self, Selection, Wear, Weather};
use std::path::PathBuf;

/// The requests the track plates of `track` in the stage folder `folder` load from (lower case); `None` without the
/// stage.
fn plates(folder: &str, track: &str, selection: Selection) -> Option<Vec<String>> {
    let Some(root) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("skipping: RBR_RSF not set");
        return None;
    };
    let maps = root.join("Maps");
    let dir = maps.join(folder);
    if !dir.is_dir() {
        eprintln!("skipping: no {folder}");
        return None;
    }
    let name = dir.join(track).to_string_lossy().into_owned();
    let mut stage = stage::load(&maps, &name, selection).expect("loads");
    stage.load_textures(&maps).expect("textures");
    assert!(stage.report.missing_textures.is_empty(), "{:?}", stage.report.missing_textures);
    let plates: Vec<String> = stage
        .textures
        .values()
        .map(|t| t.request.to_ascii_lowercase())
        .filter(|r| r.contains("tracktextureplate"))
        .collect();
    assert!(!plates.is_empty());
    Some(plates)
}

/// 245 Chirdonhead Snow's `O` has no remap lines and no track plates: it draws its `N` variant's snow, not its base
/// track's (22 Chirdonhead) summer plates (issue #24), at any wear (the snow is in `new` alone).
#[test]
fn a_snow_variant_without_its_own_plates_takes_its_sibling_variants() {
    for wear in [Wear::New, Wear::Worn] {
        let selection = Selection { wear, ..Selection::default() };
        for request in plates("245-Chirdonhead Snow", "track-245_O", selection).into_iter().flatten() {
            assert!(request.starts_with("track-245_n_textures"), "{wear:?}: {request}");
        }
    }
}

/// 176 Semetin 2009 ships its plates in `new` alone: at every wear it draws them, in the weather asked for, not its base
/// track's (41), whose atlas is laid out otherwise (grass across the road).
#[test]
fn a_stage_with_new_plates_alone_takes_them_at_every_wear() {
    for (weather, wear) in [(Weather::Dry, Wear::Worn), (Weather::Damp, Wear::Normal), (Weather::Wet, Wear::Worn)] {
        let selection = Selection { weather, wear, ..Selection::default() };
        let own = format!("track-176_m_textures\\{}\\new\\", weather.as_str());
        for request in plates("176-Semetin 2009", "track-176_M", selection).into_iter().flatten() {
            assert!(request.starts_with(&own), "{weather:?} {wear:?}: {request}");
        }
    }
}
