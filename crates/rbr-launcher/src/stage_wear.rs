//! The road wears a stage variant really has (ours), for the Drive page's Wear choice. A wear is a `.mat` entry per
//! wetness (`mat::select`) and a ground texture folder (`<track>_textures\<weather>\<wear>\`, through the
//! TextureFilenameMaps, a community stage's base track last as the viewer reads them). Many stages ship identical
//! entries, remap the wear folders to the same files, or have one folder only (`notes/gameplay.md` "Weather"). A wear
//! is offered when its grip and its textures differ from every earlier wear's and its textures are there; with fewer
//! than two offered, the stage has no Wear choice.

use rbr_formats::data::Data;
use rbr_formats::mat::{self, MatRun};
use rbr_formats::stage_textures::FilenameMap;
use rbr_formats::{rbz, rsf, stage_files};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const WEARS: [&str; 3] = ["new", "normal", "worn"];
const WETNESS: [&str; 3] = ["dry", "damp", "wet"];

/// What a wear loads: its `.mat` runs per wetness, and each ground texture's resolved file (`None`: not there).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Print<'a> {
    grip: [Option<&'a [MatRun]>; 3],
    textures: BTreeMap<(&'a str, &'a str), Option<String>>,
}

/// The wears (0 new, 1 normal, 2 worn) `stage` offers; empty when fewer than two differ or its `.mat` does not read.
pub fn offered(data: &Data, stage: &str) -> Vec<u32> {
    let Ok(bytes) = stage_files::read(data, stage, "mat") else { return Vec::new() };
    let Ok(mat) = mat::parse(&bytes) else { return Vec::new() };
    let track = stage_files::name(stage).to_ascii_lowercase();
    let folder = stage_files::folder(stage);
    // A community stage's requests are tried last as its base retail track's, as the viewer does (`rsf::base_track`).
    let base = folder.zip(stage_files::parts(stage)).and_then(|(folder, (id, _))| {
        let rest = track.strip_prefix(&format!("track-{id}_"))?;
        Some(format!("track-{}_{rest}", rsf::base_track(folder, id)?))
    });
    let mut files = texture_files(data, folder, &track);
    if let Some(base) = &base {
        files.extend(texture_files(data, None, base));
    }
    let map = texture_map(data, stage);
    distinct(&WEARS.map(|wear| print(&mat.entries, &track, base.as_deref(), &files, &map, wear)))
}

/// The first of each group of equal prints, dropping those missing textures another wear has; empty under two.
fn distinct(prints: &[Print; 3]) -> Vec<u32> {
    let present = |p: &Print| p.textures.values().filter(|f| f.is_some()).count();
    let most = prints.iter().map(present).max().unwrap_or(0);
    let mut kept: Vec<u32> = Vec::new();
    for (k, p) in prints.iter().enumerate() {
        if present(p) == most && kept.iter().all(|&j| prints[j as usize] != *p) {
            kept.push(k as u32);
        }
    }
    if kept.len() < 2 {
        kept.clear();
    }
    kept
}

/// The print of `wear` over every ground texture any wear names (in `files` or the map's requests).
fn print<'a>(
    entries: &'a [mat::MatEntry],
    track: &str,
    base: Option<&str>,
    files: &'a BTreeSet<String>,
    map: &'a FilenameMap,
    wear: &str,
) -> Print<'a> {
    let grip = WETNESS.map(|wet| mat::select(entries, wear, wet).map(|k| entries[k].runs.as_slice()));
    let prefix = format!("{track}_textures\\");
    let ground = files.iter().map(String::as_str).chain(map.pairs().map(|(k, _)| k)).filter_map(|path| {
        let mut parts = path.strip_prefix(&prefix)?.splitn(3, '\\');
        let (wet, w, file) = (parts.next()?, parts.next()?, parts.next()?);
        (WETNESS.contains(&wet) && WEARS.contains(&w) && !file.is_empty()).then_some((wet, file))
    });
    let textures = ground
        .map(|(wet, file)| {
            let own = format!("{prefix}{wet}\\{wear}\\{file}");
            let on_base = base.map(|base| format!("{base}_textures\\{wet}\\{wear}\\{file}"));
            let found = [Some(own), on_base].into_iter().flatten().find_map(|request| {
                let resolved = map.resolve(&request).to_ascii_lowercase();
                (resolved != request || files.contains(&request)).then_some(resolved)
            });
            ((wet, file), found)
        })
        .collect();
    Print { grip, textures }
}

/// The texture files of `track` (in `folder`, else the install's `Maps`), as lower-case requests
/// (`track-10_o_textures\dry\new\x.dds`): its archive's entries and its loose folder's.
fn texture_files(data: &Data, folder: Option<&Path>, track: &str) -> BTreeSet<String> {
    let archive = format!("{track}_textures.rbz");
    let loose = format!("{track}_textures");
    let find = |file: &str| match folder {
        Some(dir) => stage_files::in_dir(dir, file),
        None => data.resolve(&format!("Maps\\{file}")),
    };
    let request = |path: &str| path.replace('/', "\\").to_ascii_lowercase();
    let mut files: BTreeSet<String> = find(&archive)
        .and_then(|path| rbz::open(&path).ok())
        .map(|zip| zip.file_names().filter_map(Result::ok).map(|name| request(&name)).collect())
        .unwrap_or_default();
    if let Some(dir) = find(&loose) {
        for wet in WETNESS {
            for wear in WEARS {
                let sub = dir.join(wet).join(wear);
                for name in std::fs::read_dir(&sub).into_iter().flatten().flatten() {
                    let name = name.file_name().to_string_lossy().to_ascii_lowercase();
                    files.insert(format!("{loose}\\{wet}\\{wear}\\{name}"));
                }
            }
        }
    }
    files
}

/// `TextureFilenameMap.dat` with a community stage's `TextureFilenameMap<id>.ini` over it, as the viewer reads them.
fn texture_map(data: &Data, stage: &str) -> FilenameMap {
    let retail = data.read("Maps\\TextureFilenameMap.dat").and_then(|bytes| FilenameMap::parse(&bytes).ok());
    let map = retail.unwrap_or_else(|| FilenameMap::parse_rsf(""));
    match (stage_files::folder(stage), stage_files::parts(stage)) {
        (Some(folder), Some((id, _))) => {
            map.overlaid(rsf::texture_map(folder, id).unwrap_or_else(|_| FilenameMap::parse_rsf("")))
        }
        _ => map,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &[MatRun] = &[MatRun { width: 16, height: 16, cells: [1; 256] }];
    const B: &[MatRun] = &[MatRun { width: 16, height: 16, cells: [2; 256] }];

    fn p(grip: &'static [MatRun], file: Option<&str>) -> Print<'static> {
        Print { grip: [Some(grip); 3], textures: BTreeMap::from([(("dry", "road.dds"), file.map(str::to_owned))]) }
    }

    #[test]
    fn offers_the_wears_that_differ_and_are_there() {
        let (a, b) = (A, B);
        // Retail: all three differ.
        assert_eq!(distinct(&[p(a, Some("n")), p(b, Some("m")), p(b, Some("w"))]), [0, 1, 2]);
        // Remapped to the same files with the same grip (Loch Ard): no choice.
        assert!(distinct(&[p(a, Some("n")), p(a, Some("n")), p(a, Some("n"))]).is_empty());
        // Grip only: normal equals new.
        assert_eq!(distinct(&[p(a, None), p(a, None), p(b, None)]), [0, 2]);
        // No normal folder (Livadija): normal is left out though its grip differs.
        assert_eq!(distinct(&[p(a, Some("n")), p(b, None), p(b, Some("w"))]), [0, 2]);
    }

    /// The retail stages (`RBR_DATA`, `RBR_PATCH`) offer all three wears or none: 54 of the 86 do; Mont Blanc (maps 41 to
    /// 46), map 4 and the unlisted maps from 68 have one grip table and one texture set for every wear.
    #[test]
    fn retail_stages_offer_all_wears_or_none() {
        let Some(data) = Data::from_env() else { return };
        let Ok(names) = std::fs::read_dir(data.install().join("Maps")) else { return };
        let mut stages: Vec<String> = names
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".lbs").map(str::to_owned))
            .filter(|name| stage_files::parts(name).is_some())
            .collect();
        stages.sort();
        assert_eq!(stages.len(), 86);
        let (all, none): (Vec<_>, Vec<_>) = stages.iter().partition(|stage| offered(&data, stage) == [0, 1, 2]);
        assert_eq!(all.len(), 54);
        assert!(none.iter().all(|stage| offered(&data, stage).is_empty()));
        let map = |stage: &str| stage_files::parts(stage).map_or(0, |(map, _)| map);
        assert!(
            none.iter().all(|stage| [4, 41, 42, 43, 44, 45, 46].contains(&map(stage)) || map(stage) >= 68),
            "{none:?}"
        );
    }

    /// RallySimFans stages (`RBR_RSF`), where installed: all three wears; new and worn without a normal folder; none
    /// where the wear folders are remapped to the same files and the grip is alike.
    #[test]
    fn rsf_stages_offer_what_they_ship() {
        let (Some(data), Some(rsf)) = (Data::from_env(), std::env::var_os("RBR_RSF")) else { return };
        let maps = Path::new(&rsf).join("Maps");
        for (folder, track, wears) in [
            ("101-Autiovaara II", "track-101_O", &[0, 1, 2][..]),
            ("118-Livadija", "track-118_O", &[0, 2][..]),
            ("127-Loch Ard", "track-127_O", &[][..]),
        ] {
            let dir = maps.join(folder);
            if dir.join(format!("{track}.mat")).is_file() {
                assert_eq!(offered(&data, &dir.join(track).display().to_string()), wears, "{folder}");
            }
        }
    }
}
