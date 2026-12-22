//! Playing a BTB stage: a stage of its own, a folder stage (`rbr_formats::stage_files`) named `track-<number>_M` whose
//! files [`prepare`] writes into a folder of ours (`notes/btb.md` "Playing"). The RSF plugin makes the game load retail
//! map 41 instead; ReRBR has no file opener to hook, so nothing of map 41 is kept but what [`SKY_MAP`] says.

use crate::classic;
use crate::track::{Physics, Track};
use rbr_formats::{data::Data, ini, stage_files};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

/// The variant letter of a prepared stage's name: its files are the same whatever the weather, so there is one.
pub const LETTER: char = 'M';
/// The retail map whose presentation a BTB stage borrows: the weather rows (and their `TrackSettings.ini` sky sections,
/// `Season::of_btb`), the particles' wind and the time of day's site. One place to change it. Physics inputs
/// (wear, wetness, wet meshes, `.mat` entry) come from the row as for any stage.
pub const SKY_MAP: u32 = 41;
/// The stage whose `Maps/` files dress a BTB stage (`SKY_MAP`'s variant [`LETTER`]).
pub const SKY_STAGE: &str = "track-41_M";
/// The file naming the BTB folder a prepared folder was built from.
pub const SOURCE_FILE: &str = "btb.ini";
/// Raised when the built files change, so that the folders an older build prepared are built again.
const BUILD: u32 = 3;
/// The prepared files' extensions.
const EXTENSIONS: [&str; 7] = ["lbs", "dls", "mat", "trk", "col", "fnc", "ini"];
/// The files a BTB stage takes from the sky stage's embedded template, as it does under RSF (the plugin keeps
/// map 41's): its fence posts and stage `.ini`. Its characters come from the sky map too
/// (`rbr_render::stage::sky_map`). Both are embedded-only: the `.ini` is never read for a prepared BTB stage,
/// and the `.fnc`'s fence geometry is identical in the vanilla and RSF installs. Drop an extension here to
/// leave it out. A track folder's own fences ([`OWN_FENCES`]) take the `.fnc`'s place.
const RETAIL: [&str; 2] = ["fnc", "ini"];
/// A track folder's own `.fnc` (ours: the track maker's rally tapes and nets), prepared in place of map 41's. No other
/// BTB stage carries one (none of the 108 installed BTB folders, nor the RSF install's `RX_CONTENT/Tracks`, 6 Dec).
pub const OWN_FENCES: &str = "track-1_M.fnc";

/// The stage name of the BTB stage `number` prepared in `out`: `<out>/track-<number>_M`.
pub fn stage_name(out: &Path, number: u32) -> String {
    format!("{}/track-{number}_{LETTER}", out.display())
}

/// Writes `<out>/track-<number>_M.{lbs,dls,mat,trk,col}`, the [`RETAIL`] files copied from the embedded base
/// and `<out>/btb.ini` for `track`, and returns the stage name ([`stage_name`]). The plugin rebuilds the files
/// on every load; we keep them while `btb.ini` holds the same [`stamp`] of the track folder (half a second to
/// two on each load).
pub fn prepare(track: &Track, number: u32, _data: &Data, out: &Path) -> Result<String, String> {
    let name = stage_name(out, number);
    let source = format!(
        "[BTB]\nfolder={}\nstamp={}\nauto_circuit={}\n",
        track.folder.display(),
        stamp(&track.folder),
        track.auto_circuit
    );
    let built = EXTENSIONS.iter().all(|ext| Path::new(&format!("{name}.{ext}")).is_file());
    if built && std::fs::read_to_string(out.join(SOURCE_FILE)).is_ok_and(|text| text == source) {
        return Ok(name);
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let write = |ext: &str, bytes: Vec<u8>| {
        let path = format!("{name}.{ext}");
        std::fs::write(&path, bytes).map_err(|e| format!("{path}: {e}"))
    };
    write("lbs", classic::lbs(&track.spawn()?))?;
    write("dls", classic::dls(&track.stage_lines()?.1))?;
    write("mat", classic::mat(&track.surface_maps()?))?;
    write("trk", classic::trk_from(track, crate::D3dx::Windows)?)?;
    write("col", crate::col::build(track)?)?;
    for ext in RETAIL {
        write(ext, retail(&track.folder, ext)?)?;
    }
    // Last: a build cut short is not taken for a finished one.
    std::fs::write(out.join(SOURCE_FILE), source).map_err(|e| format!("{SOURCE_FILE}: {e}"))?;
    Ok(name)
}

/// The prepared stage's `ext` ([`RETAIL`]) for the track `folder`: its own fences ([`OWN_FENCES`]), else the embedded
/// base's file. Both are always ours: a prepared BTB stage's `.ini` is never read, and the `.fnc`'s fence geometry is
/// embedded-only (identical in the vanilla and RSF installs).
fn retail(folder: &Path, ext: &str) -> Result<Vec<u8>, String> {
    if let Some(own) = (ext == "fnc").then(|| stage_files::in_dir(folder, OWN_FENCES)).flatten() {
        return std::fs::read(&own).map_err(|e| format!("{}: {e}", own.display()));
    }
    Ok(rbr_formats::embedded::file(&format!("Maps\\{SKY_STAGE}.{ext}")).expect("embedded base").to_vec())
}

/// [`BUILD`] and the names, sizes and modification times of the files in the track `folder`, hashed.
fn stamp(folder: &Path) -> String {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let meta = entry.metadata().ok()?;
            meta.is_file().then(|| (entry.file_name(), meta.len(), meta.modified().ok()))
        })
        .collect();
    files.sort();
    let mut hasher = DefaultHasher::new();
    (BUILD, files).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The BTB folder a prepared stage folder (`<out>`, or the stage name's folder) was built from; `None` when it has no
/// `btb.ini` or the folder is gone.
pub fn source(stage_folder: &Path) -> Option<PathBuf> {
    let text = std::fs::read(stage_files::in_dir(stage_folder, SOURCE_FILE)?).ok()?;
    let sections = ini::parse(&String::from_utf8_lossy(&text)).ok()?;
    let folder = crate::track::find_entry(crate::track::find_section(&sections, "BTB")?, "folder")?;
    Some(PathBuf::from(folder)).filter(|f| f.is_dir())
}

/// The default session of a prepared circuit. An explicit lap rule takes priority.
pub fn free_roam(stage_name: &str) -> bool {
    stage_files::folder(stage_name)
        .and_then(source)
        .and_then(|folder| Track::open(&folder).ok())
        .is_some_and(|track| track.info.free_roam)
}

/// The Good and Bad weathers a stage names for itself (`track.ini` `weather_good`, `weather_bad`; [`TrackInfo::weather_good`]),
/// read from the folder the prepared stage `stage_name` was built from; none where it names none.
pub fn own_weather(stage_name: &str) -> [Option<String>; 2] {
    let read = || {
        let folder = source(stage_files::folder(stage_name)?)?;
        let text = std::fs::read(stage_files::in_dir(&folder, "track.ini")?).ok()?;
        crate::track::TrackInfo::parse(&ini::parse(&String::from_utf8_lossy(&text)).ok()?)
    };
    read().map_or([None, None], |info| [info.weather_good, info.weather_bad])
}

/// The `--surface` argument of the stage's physics: `track.ini` `physics=`; the plugin's `E14_4a1330` override.
pub fn surface(track: &Track) -> Option<&'static str> {
    Some(match track.info.physics()? {
        Physics::Gravel => "gravel",
        Physics::Tarmac => "tarmac",
        Physics::Snow => "snow",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_roam_requires_an_opted_in_ring() {
        for (keys, expected) in [("circuit=1", false), ("free_roam=1", false), ("circuit=1\nfree_roam=1", true)] {
            let sections = ini::parse(&format!("[INFO]\n{keys}\n")).unwrap();
            assert_eq!(crate::track::TrackInfo::parse(&sections).unwrap().free_roam, expected);
        }
    }

    #[test]
    fn a_stage_is_named_by_its_own_number() {
        let name = stage_name(Path::new("/files/btb/Pirttikulma"), 1_234_567);
        assert_eq!(name, "/files/btb/Pirttikulma/track-1234567_M");
        assert_eq!(stage_files::parts(&name), Some((1_234_567, LETTER)));
        assert_eq!(stage_files::folder(&name), Some(Path::new("/files/btb/Pirttikulma")));
    }

    #[test]
    fn source_reads_btb_ini() {
        let root = std::env::temp_dir().join(format!("rbr-btb-stage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (out, tracks) = (root.join("out"), root.join("tracks"));
        std::fs::create_dir_all(&out).unwrap();
        std::fs::create_dir_all(&tracks).unwrap();
        assert_eq!(source(&out), None);
        std::fs::write(out.join(SOURCE_FILE), format!("[BTB]\nfolder={}\n", tracks.display())).unwrap();
        assert_eq!(source(&out), Some(tracks.clone()));
        std::fs::remove_dir(&tracks).unwrap();
        assert_eq!(source(&out), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_folders_own_fences_replace_map_41s() {
        let root = std::env::temp_dir().join(format!("rbr-btb-fences-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let base = rbr_formats::embedded::file(&format!("Maps\\{SKY_STAGE}.fnc")).unwrap();
        assert_eq!(retail(&root, "fnc").unwrap(), base);
        std::fs::write(root.join(OWN_FENCES), [2, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(retail(&root, "fnc").unwrap(), [2, 0, 0, 0, 0, 0, 0, 0]);
        // The `.ini` stays the base's.
        let ini = rbr_formats::embedded::file(&format!("Maps\\{SKY_STAGE}.ini")).unwrap();
        assert_eq!(retail(&root, "ini").unwrap(), ini);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_stamp_follows_the_folders_files() {
        let root = std::env::temp_dir().join(format!("rbr-btb-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("track.ini"), "a").unwrap();
        let first = stamp(&root);
        assert_eq!(stamp(&root), first);
        std::fs::write(root.join("track.ini"), "ab").unwrap();
        assert_ne!(stamp(&root), first);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The embedded stage template `.ini` (`RBR_DATA`): minimal and unread (a prepared BTB stage's `.ini` is
    /// never read; `stage::load`'s `[TextureInfo]` read is the classic path), while the retail file still holds
    /// its 34 texture entries.
    #[test]
    fn embedded_stage_ini_is_minimal_and_retail_has_34_textures() {
        let embedded = rbr_formats::embedded::file("Maps\\track-41_M.ini").expect("embedded ini");
        let sections = rbr_formats::ini::parse(&String::from_utf8_lossy(embedded)).unwrap();
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].name, "TextureInfo");
        assert_eq!(sections[0].get("NumTextures"), Some("0"));
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        let retail = data.read("Maps\\track-41_M.ini").expect("retail ini");
        let retail = String::from_utf8_lossy(&retail);
        let textures = retail
            .lines()
            .filter(|l| {
                l.split_once('=').is_some_and(|(key, _)| {
                    key.strip_prefix("Texture").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
                })
            })
            .count();
        assert_eq!(textures, 34);
    }
}
