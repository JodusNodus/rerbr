//! The content sources (`notes/sources.md`): the game folders the stages, cars, sounds and the rally school come
//! from, in the player's order, kept in `<player>/sources.ini` ([`FILE`]). The player's folder (its `tracks/`,
//! `cars/` and co-driver packs) is not in the file: it is always the first row.
//!
//! Every source here is of the RBR family: an RBR install, a RallySimFans install, or a disc image imported once
//! ([`import`]) into `<player>/sources/<name>/`. Installs are read in place and never written. `Data` takes them as
//! layers in list order ([`List::game_folders`]); where two have the same stage or car, the first one's is listed and
//! the others are "also in" (`catalog::Catalog::found_in`). An empty list is the disc-less setup (phase 7).
//!
//! Before the list, the settings file's `install_folder` was the one game folder (and `no_install = on` none): a
//! player folder without `sources.ini` takes its list from those ([`List::load`]). The launcher still writes
//! `install_folder` (the first source) and `no_install` beside the list for the scripts that read them.

use std::path::{Path, PathBuf};

use rbr_formats::ini;

use crate::settings::Settings;

pub mod import;
pub mod ui;

/// The list's file in the player's folder.
pub const FILE: &str = "sources.ini";
/// The folder in the player's folder holding the imported sources, one folder each.
pub const DIR: &str = "sources";
/// The player's folder's row's name (the catalog's "also in" names it so too).
pub const PLAYER: &str = "Your files";

/// What a source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An RBR install (1.0 or 1.02), read in place.
    Rbr,
    /// A RallySimFans install, read in place.
    Rsf,
    /// A disc image imported into the player's folder ([`import`]).
    Disc,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Rbr, Kind::Rsf, Kind::Disc];

    fn word(self) -> &'static str {
        match self {
            Kind::Rbr => "rbr",
            Kind::Rsf => "rsf",
            Kind::Disc => "disc",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Rbr => "RBR install",
            Kind::Rsf => "RallySimFans",
            Kind::Disc => "Imported disc",
        }
    }

    /// The kind of the game folder `dir`: RallySimFans' when it has `rsfdata/`, else RBR's.
    pub fn of(dir: &Path) -> Kind {
        if dir.join("rsfdata").is_dir() {
            Kind::Rsf
        } else {
            Kind::Rbr
        }
    }
}

/// One source: its kind, its folder and, for an imported disc, the image's file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub kind: Kind,
    pub path: PathBuf,
    pub image: Option<String>,
}

impl Source {
    /// An install folder, its kind found from its files.
    pub fn folder(path: PathBuf) -> Source {
        Source { kind: Kind::of(&path), path, image: None }
    }

    /// The name lists show: the kind and the folder's (or the image's) name.
    pub fn label(&self) -> String {
        let name = self.image.clone().or_else(|| Some(self.path.file_name()?.to_string_lossy().into_owned()));
        match name {
            Some(name) => format!("{}: {name}", self.kind.label()),
            None => self.kind.label().to_owned(),
        }
    }

    /// Whether its folder is there (a removed drive's is not: listed as unavailable, kept).
    pub fn present(&self) -> bool {
        self.path.is_dir()
    }
}

/// Why `dir` is not a game folder a source can be, in the player's words; none when it is one.
pub fn problem(dir: &Path) -> Option<String> {
    if !dir.is_dir() {
        return Some("There is no such folder.".into());
    }
    let has = |name: &str| rbr_formats::cars::resolve(dir, name).is_some_and(|p| p.is_dir());
    (!has("Maps") || !has("Cars")).then(|| {
        "This is not a Richard Burns Rally folder: choose the one with Cars and Maps in it, or import the disc.".into()
    })
}

/// The sources in the player's order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct List {
    pub sources: Vec<Source>,
}

impl List {
    pub fn parse(text: &str) -> List {
        let sections = ini::parse(text).unwrap_or_default();
        let sources = sections
            .iter()
            .filter(|s| s.name.eq_ignore_ascii_case("source"))
            .filter_map(|s| {
                let path = PathBuf::from(s.get("path")?.trim());
                let kind = s.get("kind").and_then(|w| Kind::ALL.into_iter().find(|k| k.word() == w.trim()));
                let image = s.get("image").map(|i| i.trim().to_owned()).filter(|i| !i.is_empty());
                Some(Source { kind: kind.unwrap_or_else(|| Kind::of(&path)), path, image })
            })
            .collect();
        List { sources }
    }

    pub fn to_text(&self) -> String {
        let mut text =
            String::from("; ReRBR's content sources, first to last: the first one's stage or car is used.\n");
        for source in &self.sources {
            text += &format!("\n[source]\nkind = {}\npath = {}\n", source.kind.word(), source.path.display());
            if let Some(image) = &source.image {
                text += &format!("image = {image}\n");
            }
        }
        text
    }

    /// The list of the player's folder `player`; without its file, the one the settings' `install_folder` (or
    /// `no_install`) gave; none when neither is set (the first start).
    pub fn load(player: &Path, settings: &Settings) -> Option<List> {
        if let Ok(text) = std::fs::read_to_string(player.join(FILE)) {
            return Some(List::parse(&text));
        }
        let folder = settings.install_folder.as_deref().map(str::trim).filter(|f| !f.is_empty());
        match folder {
            Some(folder) => Some(List { sources: vec![Source::folder(PathBuf::from(folder))] }),
            None => settings.no_install().then(List::default),
        }
    }

    /// Adds `source` last, or in the place of the listed one with its folder (an import run again).
    pub fn put(&mut self, source: Source) {
        match self.sources.iter_mut().find(|s| s.path == source.path) {
            Some(listed) => *listed = source,
            None => self.sources.push(source),
        }
    }

    /// Writes the list to the player's folder `player`.
    pub fn write(&self, player: &Path) -> Result<(), String> {
        let path = player.join(FILE);
        rbr_formats::saves::write_atomic(&path, self.to_text().as_bytes())
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The game folders in list order: the sources whose folder is there, or the first one when none is (it then
    /// fails to load and says why, as a missing install did).
    pub fn game_folders(&self) -> Vec<&Source> {
        let present: Vec<&Source> = self.sources.iter().filter(|s| s.present()).collect();
        if present.is_empty() {
            self.sources.first().into_iter().collect()
        } else {
            present
        }
    }

    /// The settings' `install_folder` and `no_install` for this list (kept for the scripts that read them).
    pub fn settings_keys(&self) -> (Option<String>, Option<bool>) {
        match self.sources.first() {
            Some(first) => (Some(first.path.display().to_string()), None),
            None => (None, Some(true)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A settings file with `install_folder` gives one source of the folder's kind; `no_install` an empty list;
    /// neither none. A list written is read back the same, and the file wins over the settings.
    #[test]
    fn the_list_migrates_from_the_install_folder_and_round_trips() {
        let player = crate::test_dir("sources-migrate");
        let rsf = player.join("Richard Burns Rally");
        std::fs::create_dir_all(rsf.join("rsfdata")).unwrap();
        let settings = Settings::parse(&format!("[launcher]\ninstall_folder = {}\n", rsf.display()));
        let list = List::load(&player, &settings).unwrap();
        assert_eq!(list.sources, [Source { kind: Kind::Rsf, path: rsf.clone(), image: None }]);
        assert_eq!(list.settings_keys(), (Some(rsf.display().to_string()), None));
        assert_eq!(List::load(&player, &Settings::parse("[launcher]\nno_install = on\n")), Some(List::default()));
        assert_eq!(List::default().settings_keys(), (None, Some(true)));
        assert_eq!(List::load(&player, &Settings::default()), None);

        let disc = Source { kind: Kind::Disc, path: player.join(DIR).join("RBR"), image: Some("RBR.iso".into()) };
        let both = List { sources: vec![list.sources[0].clone(), disc] };
        both.write(&player).unwrap();
        assert_eq!(List::load(&player, &Settings::default()), Some(both.clone()));
        assert_eq!(List::load(&player, &settings), Some(both.clone()));
        assert_eq!(both.sources[1].label(), "Imported disc: RBR.iso");
        // The imported folder is not there: only the RSF install is a game folder.
        assert_eq!(both.game_folders(), [&both.sources[0]]);
        std::fs::remove_dir_all(&player).unwrap();
    }

    #[test]
    fn a_folder_without_cars_and_maps_is_no_source() {
        let dir = crate::test_dir("sources-problem");
        assert!(problem(&dir.join("none")).unwrap().starts_with("There is no such folder"));
        std::fs::create_dir_all(dir.join("cars")).unwrap();
        assert!(problem(&dir).unwrap().starts_with("This is not a Richard Burns Rally folder"));
        std::fs::create_dir_all(dir.join("Maps")).unwrap();
        assert_eq!(problem(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
