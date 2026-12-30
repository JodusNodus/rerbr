//! The game's files as it sees them: every container of the install, the mods' over the game's own, by package path
//! (`/Game/Environments/...`).
use crate::container::Container;
use crate::kit::{self, Kit};
use crate::package::Scripts;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// A file in a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    container: u16,
    chunk: u32,
}

pub struct Content {
    containers: Vec<Container>,
    /// How many of them are the game's own: they come first.
    game: usize,
    /// By lower-case path without extension, then by extension. Unreal's names have no case.
    files: HashMap<String, Files>,
    pub scripts: Scripts,
    /// The stages the mods hold in the form they are built from.
    pub kits: Vec<Kit>,
}

/// What a package has: its own file (`.uasset`, `.umap`) and its bulk data (`.ubulk`).
#[derive(Clone, Default)]
struct Files {
    /// The path as the container writes it.
    path: String,
    /// Every container's version of it, the one in force last.
    packages: Vec<Entry>,
    bulk: Option<Entry>,
}

/// The `.utoc` files of `folder`, and of the folders in it where `deep`, by name.
fn tables(folder: &Path, deep: bool, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> =
        std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() && deep {
            tables(&path, deep, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("utoc")) {
            out.push(path);
        }
    }
}

/// The package path (`/Game/A/B`) and extension of a container's file (`../../../acr/Content/A/B.uasset`); a plugin's
/// content is mounted under the plugin's name.
fn package_path(file: &str) -> Option<(String, &str)> {
    let (path, extension) = file.rsplit_once('.')?;
    let path = path.trim_start_matches("../");
    let (root, rest) = path.split_once("/Content/")?;
    let root = match root.rsplit_once("/Plugins/") {
        Some((_, plugin)) => plugin.rsplit('/').next()?,
        None if root.eq_ignore_ascii_case("Engine") => "Engine",
        None => "Game",
    };
    Some((format!("/{root}/{rest}"), extension))
}

/// The game's folder in a Steam library.
const STEAM_FOLDER: &str = "Assetto Corsa Rally";
/// The table of the engine's own names, which every install has.
const GLOBAL: &str = "global.utoc";

/// The folder with the containers of the install at `path`: the game's folder, or one on the way down to it.
fn paks(path: &Path) -> Option<PathBuf> {
    ["", "Paks", "Content/Paks", "acr/Content/Paks"]
        .map(|p| path.join(p))
        .into_iter()
        .find(|p| p.join(GLOBAL).is_file())
}

/// The game's folder in the Steam libraries.
pub fn find() -> Option<PathBuf> {
    rbr_btb_writer::steam::games(STEAM_FOLDER).into_iter().find(|game| paks(game).is_some())
}

impl Content {
    /// The containers of the install at `path`: the game's own, over them the mods in the folders beside them
    /// (`Paks/~mods`), and over those the ones in the folders `mods`.
    pub fn open(path: &Path, mods: &[PathBuf]) -> Result<Content, String> {
        let paks = paks(path).ok_or_else(|| format!("{}: Assetto Corsa Rally isn't in this folder", path.display()))?;
        let (mut game, mut all) = (Vec::new(), Vec::new());
        tables(&paks, false, &mut game);
        tables(&paks, true, &mut all);
        all.retain(|table| !game.contains(table));
        mods.iter().for_each(|folder| tables(folder, true, &mut all));
        let global = paks.join(GLOBAL);
        game.retain(|table| *table != global);
        let scripts = Scripts::read(&Container::open(&global)?)?;
        let mut kits = Vec::new();
        mods.iter().for_each(|folder| kit::find(folder, &mut kits));
        let mut content = Content { containers: Vec::new(), game: game.len(), files: HashMap::new(), scripts, kits };
        for table in game.iter().chain(&all) {
            content.add(Container::open(table)?)?;
        }
        Ok(content)
    }

    fn add(&mut self, container: Container) -> Result<(), String> {
        let index = u16::try_from(self.containers.len()).map_err(|_| "too many containers")?;
        for (file, chunk) in container.files() {
            let Some((path, extension)) = package_path(file) else { continue };
            let entry = Entry { container: index, chunk: *chunk };
            let files = self.files.entry(path.to_lowercase()).or_default();
            match extension {
                // A mod's package replaces the game's whole: its bulk data is its own.
                "uasset" | "umap" => {
                    if files.bulk.is_some_and(|e| e.container != index) {
                        files.bulk = None;
                    }
                    files.packages.push(entry);
                    files.path = path;
                }
                "ubulk" => files.bulk = Some(entry),
                _ => {}
            }
        }
        self.containers.push(container);
        Ok(())
    }

    fn find(&self, path: &str) -> Option<&Files> {
        self.files.get(&path.to_lowercase())
    }

    pub fn has(&self, path: &str) -> bool {
        self.find(path).is_some_and(|f| !f.packages.is_empty())
    }

    /// The package file of `path`.
    pub fn package(&self, path: &str) -> Result<Entry, String> {
        self.versions(path).last().copied().ok_or_else(|| format!("{path} is not installed"))
    }

    /// The package file of `path` in every container that has one, the one in force last: each mod brings its own copy of
    /// the game's lists.
    pub fn versions(&self, path: &str) -> &[Entry] {
        self.find(path).map_or(&[], |f| &f.packages)
    }

    /// The bulk data (`.ubulk`) of the package `path`.
    pub fn bulk(&self, path: &str) -> Option<Entry> {
        self.find(path).and_then(|f| f.bulk)
    }

    pub fn size(&self, entry: Entry) -> Result<u64, String> {
        self.containers[usize::from(entry.container)].size(entry.chunk)
    }

    pub fn read(&self, entry: Entry, range: Range<u64>) -> Result<Vec<u8>, String> {
        self.containers[usize::from(entry.container)].read(entry.chunk, range)
    }

    /// The container file that holds `entry`.
    pub fn container(&self, entry: Entry) -> &Path {
        &self.containers[usize::from(entry.container)].path
    }

    /// Whether the package file of `path` in force is a mod's.
    pub fn is_mods(&self, path: &str) -> bool {
        self.package(path).is_ok_and(|e| usize::from(e.container) >= self.game)
    }

    /// The packages whose path starts with `prefix`, sorted.
    pub fn under(&self, prefix: &str) -> Vec<&str> {
        let prefix = prefix.to_lowercase();
        let mut out: Vec<&str> = self
            .files
            .iter()
            .filter(|(key, f)| key.starts_with(&prefix) && !f.packages.is_empty())
            .map(|(_, f)| f.path.as_str())
            .collect();
        out.sort_unstable();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_named_by_its_mount() {
        let of = |f: &str| package_path(f).map(|(p, e)| (p, e.to_owned()));
        let is = |p: &str, e: &str| Some((p.to_owned(), e.to_owned()));
        assert_eq!(of("../../../acr/Content/Levels/A.umap"), is("/Game/Levels/A", "umap"));
        assert_eq!(of("../../../Engine/Content/Basic/Cube.uasset"), is("/Engine/Basic/Cube", "uasset"));
        assert_eq!(of("../../../Engine/Plugins/Runtime/Water/Content/M.uasset"), is("/Water/M", "uasset"));
        assert_eq!(of("../../../acr/Config/A.ini"), None);
    }

    #[test]
    fn a_mods_package_replaces_the_games_with_its_bulk_data() {
        let install = crate::testing::Install::new("content");
        let game: [(&str, &[u8]); 3] =
            [("acr/Content/A.uasset", b"game"), ("acr/Content/A.ubulk", b"pixels"), ("acr/Content/B.uasset", b"b")];
        install.add("pakchunk0", &game);
        // By name it would come before the game's own.
        install.add("Mods/first", &[("acr/Content/a.uasset", b"mod")]);
        let content = install.open();
        let read = |path: &str| content.package(path).and_then(|e| content.read(e, 0..content.size(e)?));
        assert_eq!(read("/Game/A"), Ok(b"mod".to_vec()));
        assert_eq!(content.versions("/Game/A").len(), 2);
        assert!(content.bulk("/Game/A").is_none(), "the game's pixels are not the mod's");
        assert_eq!(read("/Game/B"), Ok(b"b".to_vec()));
        assert_eq!(["/Game/A", "/Game/B", "/Game/C"].map(|p| content.is_mods(p)), [true, false, false]);
        assert!(Content::open(&install.folder.join("acr/Content/Paks/Mods"), &[]).is_err());
    }
}
