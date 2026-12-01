//! The co-driver of the Pacenote plugin (`Plugins/Pacenote`, `notes/formats.md` "Pacenote plugin"): the
//! voices, the call styles and the distance calls a co-driver mod installs.
//!
//! - `PaceNote.ini` `[SETTINGS]`: `sounds` the voice, a folder under `sounds/` (`english\male\steve`, `Janne Laahanen
//!   EnNu A`), `muteReplayPacenotes`;
//! - a style, `config/pacenotes/<style>.ini` (`Rbr.ini`, `Numeric.ini`, `Descriptive.ini`): `[PACKAGE::<name>]`
//!   sections whose `file`, `file0`, `file1`, ... name package files, whose `[CATEGORY::<name>]` sections name category
//!   files, each path relative to the file naming it; the category files define the calls, `[PACENOTE::<NAME>]` with
//!   `id`, `Sounds`, `Snd<n>` (`[<label>::]<file>.ogg` in the voice's folder), `link` (the call said for a gap under
//!   about 10 m: `INTO`, `ONTO`, none) and `standard`, `column` for the plugin's editor. The style decides how a turn
//!   is counted: the same id is "six left" in one and "one left" in another. A call without `id=` is one of the
//!   plugin's own ([`super::notes::NAMED`]) or a 1.02 modifier;
//! - a range set, `config/ranges/<set>.ini`, the same tree with `[RANGE::<metres>]` calls;
//! - the editor's texts, `language/<language>/**/strings.ini` `[STRINGS]`, by call name (`EASYLEFT=6 Left`): how the
//!   installed style says each call (V3 packs install one style each, its corners in `packages/corners/strings.ini`).
//!
//! A call without a sound file plays 1.02's sample of its name (`CoDriver.ini`, `Numbers.ini`). The definition files
//! carry `;` comments after values and section names.
//!
//! Reads go through [`Files`]: the install's folder on disk ([`Disk`]), or the built-in pack's embedded data. Both
//! share one tree-walk, matched ignoring case as the game matches its DOS paths.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use super::notes::NAMED;
use crate::ini::{self, Section};
use crate::stage_files;

/// One call: its name, its takes (file names in the voice's folder) and its link call's name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Call {
    pub name: String,
    pub sounds: Vec<String>,
    pub link: Option<String>,
}

/// A style's calls by id and a range set's distance calls.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Calls {
    pub notes: HashMap<u32, Call>,
    /// The calls without an id that are no plugin call: the 1.02 modifiers (`NARROWS`, `WIDEOUT`), by name.
    pub named: HashMap<String, Call>,
    /// The distance calls by metres.
    pub ranges: BTreeMap<u32, Call>,
}

impl Calls {
    /// The call named `name`: by its id (a definition's own name, or a plugin call), else a modifier.
    pub fn by_name(&self, name: &str) -> Option<&Call> {
        self.notes.values().find(|c| c.name.eq_ignore_ascii_case(name)).or_else(|| self.named.get(name))
    }
}

/// A Pacenote plugin folder's bytes: the install's folder on disk, or the built-in pack's embedded data. Paths are
/// `/`- or `\`-separated, relative to the folder (`PaceNote.ini`, `sounds/steve/one_left.ogg`). Lookups through
/// [`resolve`] match ignoring case; `read` and `children` themselves match exactly.
pub trait Files {
    /// The file's bytes, or `None` when `path` names no file.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// The folder's immediate children (file and folder names), or `None` when `dir` names no folder (`""` is the
    /// plugin folder itself).
    fn children(&self, dir: &str) -> Option<Vec<String>>;
}

/// The install's plugin folder on disk.
pub struct Disk<'a> {
    root: &'a Path,
}

impl<'a> Disk<'a> {
    /// A [`Files`] reading under `root`.
    pub fn new(root: &'a Path) -> Disk<'a> {
        Disk { root }
    }
}

impl Files for Disk<'_> {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(path)).ok()
    }
    fn children(&self, dir: &str) -> Option<Vec<String>> {
        let mut out: Vec<String> = std::fs::read_dir(self.root.join(dir))
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        out.sort();
        Some(out)
    }
}

/// `path` (relative, `/`- or `\`-separated) resolved against `files`, matching ignoring case: the canonical
/// `/`-separated path, or `None`. A folder resolves like a file; callers decide which they wanted.
pub fn resolve(files: &impl Files, path: &str) -> Option<String> {
    let mut current = String::new();
    for part in path.split(['/', '\\']).filter(|p| !p.is_empty()) {
        let found = files.children(&current)?.into_iter().find(|c| c.eq_ignore_ascii_case(part))?;
        if !current.is_empty() {
            current.push('/');
        }
        current.push_str(&found);
    }
    Some(current)
}

/// A definition file's sections, with the `;` comments after values cut off (`name` is only in errors).
fn sections_of(bytes: &[u8], name: &str) -> Result<Vec<Section>, String> {
    let mut sections = ini::parse(&String::from_utf8_lossy(bytes)).map_err(|e| format!("{name}: {e}"))?;
    for section in &mut sections {
        for (_, value) in &mut section.entries {
            if let Some((kept, _)) = value.split_once(';') {
                *value = kept.trim().to_owned();
            }
        }
    }
    Ok(sections)
}

/// `PaceNote.ini`'s settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// The voice, `sounds` (a path under `sounds/`, `\` or `/`).
    pub voice: Option<String>,
    /// `muteReplayPacenotes`.
    pub mute_replay: bool,
    /// The editor's language, `language` (a folder under `language/`).
    pub language: Option<String>,
}

/// The plugin's folder under the install, when it has one.
pub fn plugin_dir(root: &Path) -> Option<PathBuf> {
    stage_files::in_dir(root, "Plugins\\Pacenote").filter(|p| p.is_dir())
}

/// `PaceNote.ini` of the plugin's folder `dir`.
pub fn settings(dir: &Path) -> Settings {
    settings_in(&Disk::new(dir))
}

/// [`settings`] of the plugin folder `files` read.
pub fn settings_in(files: &impl Files) -> Settings {
    let sections = resolve(files, "PaceNote.ini")
        .and_then(|path| files.read(&path))
        .map(|bytes| sections_of(&bytes, "PaceNote.ini"))
        .transpose()
        .ok()
        .flatten()
        .unwrap_or_default();
    let get = |key: &str| sections.iter().find_map(|s| s.get(key)).map(|v| v.trim().to_owned());
    Settings {
        voice: get("sounds").filter(|v| !v.is_empty()),
        mute_replay: get("muteReplayPacenotes").is_some_and(|v| v == "1"),
        language: get("language").filter(|v| !v.is_empty()),
    }
}

/// The plugin's call texts by call name in upper case (`EASYLEFT` = `6 Left`): every `strings.ini` under its language
/// folder (`PaceNote.ini`'s `language`, else the only folder under `language/`), the first text of a name kept.
/// Empty without one.
pub fn strings(dir: &Path) -> HashMap<String, String> {
    strings_in(&Disk::new(dir))
}

/// [`strings`] of the plugin folder `files` read.
pub fn strings_in(files: &impl Files) -> HashMap<String, String> {
    fn collect(files: &impl Files, prefix: &str, depth: usize, out: &mut Vec<String>) {
        let Some(children) = files.children(prefix) else { return };
        for name in children {
            let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            if files.children(&path).is_some() {
                if depth < 6 {
                    collect(files, &path, depth + 1, out);
                }
            } else if name.eq_ignore_ascii_case("strings.ini") {
                out.push(path);
            }
        }
    }
    let folder = settings_in(files).language.and_then(|l| resolve(files, &format!("language/{l}"))).or_else(|| {
        let children = files.children("language")?;
        let mut dirs = children.into_iter().filter(|n| files.children(&format!("language/{n}")).is_some());
        match (dirs.next(), dirs.next()) {
            (Some(only), None) => Some(format!("language/{only}")),
            _ => None,
        }
    });
    let mut paths = Vec::new();
    if let Some(folder) = folder {
        collect(files, &folder, 0, &mut paths);
    }
    let mut out = HashMap::new();
    for section in
        paths.iter().filter_map(|p| files.read(p)).filter_map(|bytes| sections_of(&bytes, "strings.ini").ok()).flatten()
    {
        if section.name.trim().eq_ignore_ascii_case("STRINGS") {
            for (key, value) in &section.entries {
                out.entry(key.trim().to_ascii_uppercase()).or_insert_with(|| value.trim().to_owned());
            }
        }
    }
    out
}

/// The voices under `sounds/`: the folders holding `.ogg` files, as paths from `sounds/` with `/`, sorted.
pub fn voices(dir: &Path) -> Vec<String> {
    voices_in(&Disk::new(dir))
}

/// [`voices`] of the plugin folder `files` read.
pub fn voices_in(files: &impl Files) -> Vec<String> {
    fn walk(files: &impl Files, prefix: &str, out: &mut Vec<String>) {
        let dir = if prefix.is_empty() { "sounds".to_owned() } else { format!("sounds/{prefix}") };
        let Some(children) = files.children(&dir) else { return };
        let mut has_ogg = false;
        for name in children {
            let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            if files.children(&format!("sounds/{path}")).is_some() {
                walk(files, &path, out);
            } else if name.to_ascii_lowercase().ends_with(".ogg") {
                has_ogg = true;
            }
        }
        if has_ogg && !prefix.is_empty() {
            out.push(prefix.to_owned());
        }
    }
    let mut out = Vec::new();
    walk(files, "", &mut out);
    out.sort();
    out
}

/// The voice `voice`'s folder (a path under `sounds/`, matched ignoring case).
pub fn voice_dir(dir: &Path, voice: &str) -> Option<PathBuf> {
    voice_dir_in(&Disk::new(dir), voice).map(|p| dir.join(p))
}

/// [`voice_dir`] of the plugin folder `files` read: the canonical `/`-separated path.
pub fn voice_dir_in(files: &impl Files, voice: &str) -> Option<String> {
    let path = resolve(files, &format!("sounds/{voice}"))?;
    files.children(&path)?;
    Some(path)
}

/// The styles: the `.ini` files of `config/pacenotes`, sorted.
pub fn styles(dir: &Path) -> Vec<String> {
    styles_in(&Disk::new(dir))
}

/// [`styles`] of the plugin folder `files` read.
pub fn styles_in(files: &impl Files) -> Vec<String> {
    ini_names(files, "config/pacenotes")
}

/// The range sets: the `.ini` files of `config/ranges`, sorted.
pub fn range_sets(dir: &Path) -> Vec<String> {
    range_sets_in(&Disk::new(dir))
}

/// [`range_sets`] of the plugin folder `files` read.
pub fn range_sets_in(files: &impl Files) -> Vec<String> {
    ini_names(files, "config/ranges")
}

fn ini_names(files: &impl Files, dir: &str) -> Vec<String> {
    let mut names: Vec<String> = files
        .children(dir)
        .map(|children| {
            children
                .into_iter()
                .filter(|n| n.to_ascii_lowercase().ends_with(".ini") && files.read(&format!("{dir}/{n}")).is_some())
                .collect()
        })
        .unwrap_or_default();
    names.sort_by_key(|n| n.to_ascii_lowercase());
    names
}

/// The calls of style `style` and range set `ranges` (file names in `config/pacenotes` and `config/ranges`). A call
/// defined twice keeps its first definition.
pub fn load(dir: &Path, style: &str, ranges: &str) -> Result<Calls, String> {
    load_in(&Disk::new(dir), style, ranges)
}

/// [`load`] of the plugin folder `files` read.
pub fn load_in(files: &impl Files, style: &str, ranges: &str) -> Result<Calls, String> {
    let mut calls = Calls::default();
    let style_file = resolve(files, &format!("config/pacenotes/{style}"))
        .ok_or_else(|| format!("config/pacenotes: no style {style}"))?;
    read_tree(files, &style_file, &mut calls, 0)?;
    let ranges_file = resolve(files, &format!("config/ranges/{ranges}"))
        .ok_or_else(|| format!("config/ranges: no range set {ranges}"))?;
    read_tree(files, &ranges_file, &mut calls, 0)?;
    Ok(calls)
}

/// Reads one definition file and the files it names, depth first in file order.
fn read_tree(files: &impl Files, path: &str, calls: &mut Calls, depth: usize) -> Result<(), String> {
    if depth > 8 {
        return Err(format!("{path}: files nested too deep"));
    }
    let bytes = files.read(path).ok_or_else(|| format!("{path}: not found"))?;
    let sections = sections_of(&bytes, path)?;
    let here = path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
    for section in &sections {
        let (kind, name) = section.name.split_once("::").unwrap_or(("", section.name.as_str()));
        let name = name.trim();
        match kind.trim().to_ascii_uppercase().as_str() {
            "PACKAGE" | "CATEGORY" => {
                for (key, value) in &section.entries {
                    if key.to_ascii_lowercase().starts_with("file") && !value.is_empty() {
                        let next = if here.is_empty() { value.clone() } else { format!("{here}/{value}") };
                        let file = resolve(files, &next)
                            .ok_or_else(|| format!("{path}: [{}] {key}: no {value}", section.name))?;
                        read_tree(files, &file, calls, depth + 1)?;
                    }
                }
            }
            "PACENOTE" => {
                let call = call(name, section);
                match section.get("id").and_then(|v| v.parse::<u32>().ok()) {
                    Some(id) => {
                        calls.notes.entry(id).or_insert(call);
                    }
                    None => match NAMED.iter().find(|(n, _)| *n == name) {
                        Some(&(_, id)) => {
                            calls.notes.entry(id).or_insert(call);
                        }
                        None => {
                            calls.named.entry(name.to_owned()).or_insert(call);
                        }
                    },
                }
            }
            "RANGE" => {
                if let Ok(metres) = name.parse::<u32>() {
                    calls.ranges.entry(metres).or_insert_with(|| call(name, section));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// A `[PACENOTE::...]` or `[RANGE::...]` section's call.
fn call(name: &str, section: &Section) -> Call {
    let count = section.get("Sounds").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let sounds = (0..count)
        .filter_map(|k| section.get(&format!("Snd{k}")))
        .map(|v| v.rsplit("::").next().unwrap_or(v).trim().to_owned())
        .filter(|v| !v.is_empty())
        .collect();
    let link = section.get("link").map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    Call { name: name.to_owned(), sounds, link }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, path: &str, text: &str) {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    #[test]
    fn a_style_reads_its_packages_categories_and_ranges() {
        let dir = std::env::temp_dir().join(format!("rbr-codriver-{}", std::process::id()));
        write(
            &dir,
            "config/pacenotes/Rbr.ini",
            "[PACKAGE::RBR]\nfile0=packages\\Corners.ini\nfile1=packages\\Links.ini\n",
        );
        write(&dir, "config/pacenotes/packages/Corners.ini", "[CATEGORY::CORNERS]\r\nfile=corners\\Numeric.ini\r\n");
        write(
            &dir,
            "config/pacenotes/packages/corners/Numeric.ini",
            "[PACENOTE::ONE_LEFT]\nid=0\nSounds=2\nSnd0=one_left.ogg\nSnd1=ONE::one_left2.ogg\nlink=INTO\n\
             [PACENOTE::OTHER]\nid=0\nSounds=1\nSnd0=x.ogg\n\
             [PACENOTE::FASTLEFT]\nid=4\t\t\t; legacy FASTLEFT\n",
        );
        write(
            &dir,
            "config/pacenotes/packages/Links.ini",
            "[PACENOTE::INTO]\nSounds=1\nSnd0=into1.ogg\n[PACENOTE::LONG]     ; legacy\nSounds=1\nSnd0=long1.ogg\nlink=\n\
             [PACENOTE::NARROWS]\nSounds=1\nSnd0=narrows1.ogg\n",
        );
        write(&dir, "config/ranges/Rbr.ini", "[PACKAGE::RBR]\nfile=packages\\Rbr.ini\n");
        write(
            &dir,
            "config/ranges/packages/Rbr.ini",
            "[RANGE::30]             ; legacy sound\n[RANGE::50]\nSounds=1\nSnd0=50_1.ogg\n",
        );
        let calls = load(&dir, "rbr.ini", "Rbr.ini").unwrap();
        let one = &calls.notes[&0];
        assert_eq!((one.name.as_str(), one.link.as_deref()), ("ONE_LEFT", Some("INTO")));
        assert_eq!(one.sounds, ["one_left.ogg", "one_left2.ogg"]);
        assert!(calls.notes[&4].sounds.is_empty());
        assert_eq!(calls.notes[&super::super::notes::id::LONG].link, None);
        assert_eq!(calls.by_name("INTO").unwrap().sounds, ["into1.ogg"]);
        assert_eq!(calls.by_name("NARROWS").unwrap().sounds, ["narrows1.ogg"]);
        assert_eq!(calls.ranges.keys().copied().collect::<Vec<_>>(), [30, 50]);
        assert_eq!(calls.ranges[&50].sounds, ["50_1.ogg"]);
        assert_eq!(styles(&dir), ["Rbr.ini"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn strings_come_from_the_language_folder() {
        let dir = std::env::temp_dir().join(format!("rbr-codriver-strings-{}", std::process::id()));
        write(
            &dir,
            "language/english/pacenotes/packages/corners/strings.ini",
            "\u{feff};\n[STRINGS]\nEASYLEFT=6 Left ; six\n",
        );
        write(&dir, "language/english/strings.ini", "[STRINGS]\nLEFT=Left\nEASYLEFT=other\n");
        // The only language folder serves without `language=`.
        let strings = strings(&dir);
        assert_eq!(strings["LEFT"], "Left");
        assert_eq!(
            strings["EASYLEFT"], "6 Left",
            "the deeper file sorts first: language/english/pacenotes before strings.ini"
        );
        // `language=` picks among several.
        write(&dir, "language/french/strings.ini", "[STRINGS]\nLEFT=Gauche\n");
        assert!(super::strings(&dir).is_empty());
        write(&dir, "PaceNote.ini", "[SETTINGS]\nlanguage=French\n");
        assert_eq!(super::strings(&dir)["LEFT"], "Gauche");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An in-memory plugin folder: the same tree-walk reads it, matched ignoring case.
    struct Memory {
        files: Vec<(&'static str, &'static str)>,
    }

    impl super::Files for Memory {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.files.iter().find(|(p, _)| *p == path).map(|(_, b)| b.as_bytes().to_vec())
        }
        fn children(&self, dir: &str) -> Option<Vec<String>> {
            let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
            let mut out: Vec<String> = self
                .files
                .iter()
                .filter_map(|(p, _)| p.strip_prefix(&prefix))
                .filter(|rest| !rest.is_empty())
                .map(|rest| rest.split('/').next().unwrap().to_owned())
                .collect();
            out.sort();
            out.dedup();
            if out.is_empty() {
                None
            } else {
                Some(out)
            }
        }
    }

    #[test]
    fn an_embedded_folder_reads_like_a_disk_folder() {
        let files = Memory {
            files: vec![
                ("PaceNote.ini", "[SETTINGS]\nsounds=Steve\nlanguage=english\n"),
                ("config/pacenotes/Rbr.ini", "[PACKAGE::RBR]\nfile=packages\\calls.ini\n"),
                ("config/pacenotes/packages/calls.ini", "[PACENOTE::ONE_LEFT]\nid=0\nSounds=1\nSnd0=one_left.ogg\n"),
                ("config/ranges/Rbr.ini", "[RANGE::50]\nSounds=1\nSnd0=fifty.ogg\n"),
                ("language/english/strings.ini", "[STRINGS]\nONE_LEFT=One left\n"),
                ("sounds/steve/one_left.ogg", "OggS fake"),
                ("sounds/steve/fifty.ogg", "OggS fake"),
            ],
        };
        // Case folds like the game's DOS paths, at every level.
        assert_eq!(super::resolve(&files, "CONFIG\\PACENOTES\\rbr.INI"), Some("config/pacenotes/Rbr.ini".into()));
        assert_eq!(super::settings_in(&files).voice.as_deref(), Some("Steve"));
        assert_eq!(super::voices_in(&files), ["steve"]);
        assert_eq!(super::voice_dir_in(&files, "STEVE").as_deref(), Some("sounds/steve"));
        assert_eq!(super::styles_in(&files), ["Rbr.ini"]);
        assert_eq!(super::strings_in(&files)["ONE_LEFT"], "One left");
        let calls = super::load_in(&files, "rbr.ini", "RBR.INI").unwrap();
        assert!(calls.notes.contains_key(&0));
        assert!(calls.ranges.contains_key(&50));
    }
}
