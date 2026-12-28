//! Locally owned co-driver voice packs and stage-note packs, so a complete setup works without RallySimFans:
//! the launcher's Add (`content`) and `launcher --import-codriver SRC` copy downloads into ReRBR's
//! own user content directories, where the launcher reads them in place of the RSF install's.
//!
//! The general launcher policy (user decision): ReRBR supports both (1) easy reuse of an existing RBR/RSF
//! installation read-only and (2) a complete setup without RSF, using retail+patch+NGP plus locally installed
//! content. Downloaded packs are COPIED into ReRBR-owned user content directories (`cars/` for car packs, here
//! `codrivers/` and `notes/`). Existing RSF content may be read in place. Player settings, saves and personal edits
//! always belong to ReRBR. This module applies that policy to co-driver voice/style/range and stage-note packs.
//!
//! Layout, each pack isolated so different `Rbr.ini` definitions never collide:
//! - `codrivers/<pack>/`: a Pacenote plugin's folder as `rbr_formats::pacenote::codriver` reads it (`PaceNote.ini`,
//!   `sounds/...`, `config/pacenotes/*.ini`, `config/ranges/*.ini` with their package/category trees, relative paths
//!   preserved);
//! - `notes/<pack>/`: stage-note INI files (the plugin's BTB/MyPacenotes format, `rbr_formats::pacenote::notes`),
//!   relative paths preserved; looked up recursively, so stage folders may nest.
//!
//! Sources: what the Add opens (`content::source`: a folder, or an archive of one) with a Pacenote plugin's folder, a
//! MyPacenotes folder, both, or a whole existing install to COPY from — never modified. A plugin is found up to 4
//! folders deep; note paths are always kept whole, so stage folders keep their names. A source holding several
//! installs (never inside a plugin) imports each as its own pack `<source> - <install folder>`, so call styles never
//! collide. Only relevant files are copied: `PaceNote.ini`, `config/**/*.ini`, voice audio (`sounds/`,
//! `.ogg`/`.wav`/`.mp3`/`.flac`/`.oga`) and parseable note INIs. No DLLs, executables or anything else. A failed import
//! leaves no active partial pack: everything is extracted to a temp folder beside the packs and renamed only when
//! validated. Existing packs are never overwritten: a taken name gets a `-2`, `-3` suffix. An audio-only download
//! without the style/range definitions it needs fails with an actionable error (or a pack listed with its missing
//! dependency), and never appears ready.

use std::path::Path;

use rbr_formats::pacenote::notes;

use crate::command::CodriverMods;
use crate::Form;

/// The folders in the player's folder with the owned packs.
pub const VOICES_DIR: &str = rbr_sound::custom_codriver::VOICES_DIR;
pub const NOTES_DIR: &str = "notes";
/// The built-in co-driver pack's reserved name in `codriver_pack` and the pack lists: Kokoro's bm_daniel voice,
/// installed like a downloaded pack on first run ([`builtin`]).
pub const BUILTIN_PACK: &str = rbr_sound::custom_codriver::BUILTIN_PACK;

type Fail = String;

/// What the notes summary follows besides the map and the scanned packs: the co-driver switch, the voice and the
/// style.
pub type NotesInputs = (bool, Option<String>, String);

/// Below this share of a style's calls with a file in the voice, the summary says the style is made for another
/// voice; a voice under it in every style is incomplete.
const FEW_CALLS: f32 = 0.6;

pub mod builtin;
pub mod catalog;
pub mod choices;
mod import;
mod scan;

pub use choices::{choices, Choice, Source};
pub use import::{cli, import, import_path, remove_notes, remove_voice};
use scan::check_voice;
pub(crate) use scan::walk;
pub use scan::{
    call_sets_differ, note_packs, pick_notes, voice_packs, NotePack, NoteSource, NotesPick, NotesSummary, VoicePack,
};

/// A voice source's name: an owned pack's, or the RallySimFans install.
pub fn source_name(pack: Option<&str>) -> &str {
    pack.unwrap_or("RallySimFans install")
}
impl Form {
    /// Re-reads the owned packs and points the co-driver at the chosen ones: the local voice pack
    /// (`codriver_pack`), else the RSF install's plugin; a missing local pack keeps the last lists and says so.
    /// Caches the RSF install's voices, the choices of every source and the note files of every source. Marks the
    /// notes summary for refresh (it refreshes on draw).
    pub fn rescan_codrivers(&mut self) {
        let home = self.here();
        self.owned_voices = voice_packs(&home);
        self.owned_notes = note_packs(&home);
        let root = self.game_root();
        let mods = CodriverMods::scan(&root);
        self.rsf_plugin = mods.is_some();
        // The choices of every source, the RSF install's and the ready owned packs', each voice in its best style.
        let owned = self.owned_voices.iter().filter(|p| p.problem.is_none());
        let plugins: Vec<(Option<&str>, CodriverMods)> = (mods.iter().map(|m| (None, m.clone())))
            .chain(owned.filter_map(|p| Some((Some(p.name.as_str()), CodriverMods::from_dir(p.dir.clone())?))))
            .collect();
        let ranges: Vec<String> = plugins.iter().map(|(_, m)| m.default_ranges()).collect();
        let sources: Vec<Source> = (plugins.iter().zip(&ranges))
            .map(|((pack, m), ranges)| Source {
                pack: *pack,
                dir: &m.dir,
                voices: &m.voices,
                styles: &m.styles,
                current: &self.codriver.style,
                ranges,
            })
            .collect();
        self.codriver_choices = choices(&sources);
        self.rsf_voices = mods.map(|mods| mods.voices).unwrap_or_default();
        // The owned packs first: they win a tie with the RSF install's MyPacenotes.
        self.note_sources = self.owned_notes.iter().map(|p| NoteSource::read(&p.dir, Some(&p.name))).collect();
        self.note_sources.extend(notes::my_pacenotes_dir(Path::new(root.trim())).map(|d| NoteSource::read(&d, None)));
        self.reselect_codriver();
    }

    /// Points the co-driver at the chosen pack after `codriver_pack` changed, from the packs as last scanned (a
    /// switch between the calls of a speaker re-reads one pack, not every one). Marks the notes summary for refresh.
    pub fn reselect_codriver(&mut self) {
        self.codriver_mods = self.active_mods();
        self.codriver_styles_differ =
            self.codriver_mods.as_ref().is_some_and(|mods| call_sets_differ(&mods.dir, &mods.styles, &mods.ranges).0);
        self.cached_notes_dirty = true;
    }

    /// Refreshes the cached summary of what the co-driver says on the selected stage when the map, the notes
    /// sources, the co-driver switch or voice, or an import changed it (never scanned per draw). It says what the
    /// launch passes: custom notes only play with a custom voice (the viewer only gets `--pacenotes` with one).
    pub fn refresh_notes_cache(&mut self) {
        let map = self.catalog.maps.get(self.map).map(|m| m.number).unwrap_or(0);
        if !self.cached_notes_dirty && self.cached_notes_map == map {
            return;
        }
        self.cached_notes_map = map;
        self.cached_notes_dirty = false;
        let found = self.catalog.map(map);
        let names = found.and_then(|m| m.stages.first()).map(|stage| self.stage_note_names(stage));
        let stage = found.map(|m| m.name()).unwrap_or_default();
        let voice = self.codriver_mods.as_ref().and_then(|m| m.voice(self.codriver.voice.as_deref()));
        let few = voice.as_deref().filter(|_| self.codriver.on).and_then(|v| self.few_calls(v));
        let mut summary = NotesSummary { stage, ..NotesSummary::default() };
        summary.text = match (self.codriver.on, voice) {
            (false, _) => "no co-driver, no notes are called".into(),
            (true, None) => "the built-in co-driver calls the stage's own notes".into(),
            (true, Some(voice)) => {
                // The built-in voice and a catalogued one by their names, others by their folder.
                let voice = match catalog::find(&voice) {
                    _ if self.codriver.pack.as_deref() == Some(BUILTIN_PACK) => builtin::NAME.to_owned(),
                    Some((_, v)) => v.person.to_owned(),
                    None => voice,
                };
                let refs: Vec<&str> = names.iter().flatten().map(String::as_str).collect();
                let pick = pick_notes(&self.note_sources, &refs);
                let count = pick.as_ref().and_then(|p| notes::read(&p.file).ok()).map(|notes| notes.len());
                match (pick, count) {
                    (Some(pick), Some(count)) => {
                        summary.file = Some(pick.file);
                        let s = if count == 1 { "" } else { "s" };
                        format!("{voice} calls {} ({count} note{s})", pick.label)
                    }
                    _ => format!("{voice} calls the stage's own notes"),
                }
            }
        };
        let lacks = self.voice_lacks();
        summary.offer_builtin = lacks.is_some();
        if let Some(lacks) = lacks.or(few) {
            summary.text.push_str(&format!("; {lacks}"));
        }
        self.notes_summary = summary;
    }

    /// Why the chosen voice cannot speak the notes: its pack or folder is gone, or it has a take for under
    /// [`FEW_CALLS`] of every style's calls. `None` with the co-driver off or the built-in pack chosen.
    fn voice_lacks(&self) -> Option<String> {
        if !self.codriver.on || self.codriver.pack.as_deref() == Some(BUILTIN_PACK) {
            return None;
        }
        let Some(mods) = &self.codriver_mods else {
            return self.codriver.pack.as_ref().map(|pack| format!("{pack} is not installed"));
        };
        let voice = mods.voice(self.codriver.voice.as_deref())?;
        match self.current_choice() {
            None if mods.voices.contains(&voice) => Some(format!("{voice} has no take for any call")),
            None => Some(format!("{voice} is not installed")),
            Some(c) if !c.fit.good() => Some(format!(
                "this voice has a take for only {} of {} calls: the rest are skipped",
                c.fit.have, c.fit.total
            )),
            Some(_) => None,
        }
    }

    /// Plays a style the chosen voice speaks: a saved one it does not (see [`Choice::repair`]) becomes its best,
    /// with a log line.
    pub fn repair_codriver_style(&mut self) {
        let Some(best) = self.current_choice().and_then(|c| c.repair(&self.codriver.style)).map(str::to_owned) else {
            return;
        };
        eprintln!("launcher: co-driver style {} does not fit the voice, playing {best}", self.codriver.style);
        self.codriver.style = best;
    }

    /// Chooses the built-in pack's voice, installing the pack first when it is gone.
    pub fn use_builtin_voice(&mut self) {
        if !builtin::present(&self.here()) {
            self.codriver_status = builtin::install(&self.here()).err().map(Err);
            self.rescan_codrivers();
        }
        (self.codriver.on, self.codriver.pack, self.codriver.voice) = (true, Some(BUILTIN_PACK.to_owned()), None);
    }

    /// Marks the summary dirty when the co-driver switch or the voice changed since `before`: it refreshes on the
    /// next draw, so repaint for it.
    pub fn invalidate_notes_cache(&mut self, ctx: &egui::Context, before: NotesInputs) {
        if before != self.notes_inputs() {
            self.cached_notes_dirty = true;
            ctx.request_repaint();
        }
    }

    /// What the notes summary depends on besides the map and the scanned packs.
    pub fn notes_inputs(&self) -> NotesInputs {
        (self.codriver.on, self.codriver.voice.clone(), self.codriver.style.clone())
    }

    /// `only 138 of 912 calls have a take: this style is made for another voice` when the voice has files for under
    /// [`FEW_CALLS`] of the calls the launch's style and range set define, else `None`.
    fn few_calls(&self, voice: &str) -> Option<String> {
        let mods = self.codriver_mods.as_ref()?;
        let calls =
            rbr_formats::pacenote::codriver::load(&mods.dir, &self.codriver.style, &mods.default_ranges()).ok()?;
        let (have, total) = rbr_formats::pacenote::codriver::coverage(&mods.dir, voice, &calls)?;
        let few = (have as f32) < FEW_CALLS * total as f32;
        few.then(|| format!("only {have} of {total} calls have a take: this style is made for another voice"))
    }

    /// The active co-driver plugin: the chosen local pack's folder (the built-in pack's, once it is
    /// installed and chosen), else the RSF install's. None uses the original 1.02 voice. A chosen pack
    /// listed as not ready, or failing validation, is refused: the viewer never gets a pack that cannot
    /// speak.
    pub fn active_mods(&self) -> Option<crate::command::CodriverMods> {
        if let Some(pack) = self.codriver.pack.as_deref() {
            let listed = self.owned_voices.iter().find(|p| p.name == pack).is_some_and(|p| p.problem.is_none());
            let dir = self.here().join(VOICES_DIR).join(pack);
            if listed && check_voice(&dir).is_ok() {
                return crate::command::CodriverMods::from_dir(dir);
            }
            return None;
        }
        crate::command::CodriverMods::scan(&self.game_root())
    }

    /// The notes the custom voice calls on the stage with catalogue `names` (see [`pick_notes`]), or `None` for the
    /// stage's own notes.
    pub fn resolve_notes(&self, names: &[&str]) -> Option<NotesPick> {
        pick_notes(&self.note_sources, names)
    }

    /// Aligns the voice and style choices with the newly active plugin after the pack changed: a kept
    /// choice the new plugin does not offer becomes the plugin's default (an unset voice plays the pack's), and a
    /// style the voice does not speak its best.
    pub fn normalize_codriver(&mut self) {
        let Some(mods) = self.codriver_mods.clone() else { return };
        if self.codriver.voice.as_deref().is_some_and(|v| !mods.voices.iter().any(|o| o == v)) {
            self.codriver.voice = None;
        }
        if !mods.styles.contains(&self.codriver.style) {
            self.codriver.style = mods
                .style_for(&self.codriver.style)
                .unwrap_or_else(|| rbr_sound::custom_codriver::DEFAULT_STYLE.into());
        }
        self.repair_codriver_style();
    }
}

#[cfg(test)]
mod tests {
    use super::import::publish;
    use super::scan::set_label;
    use super::*;
    use crate::content::source;
    use rbr_formats::pacenote::codriver;
    use std::fs::{self, File};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn imported(home: &Path, src: &Path) -> Result<Vec<String>, String> {
        import_path(home, src)
    }

    /// A minimal plugin source: one style, one range set, one voice take.
    fn plugin_source(dir: &Path) {
        write(&dir.join("PaceNote.ini"), "[SETTINGS]\nsounds=english/steve\n");
        write(&dir.join("config/pacenotes/Rbr.ini"), "[PACKAGE::RBR]\nfile=calls.ini\n");
        write(&dir.join("config/pacenotes/calls.ini"), "[PACENOTE::ONE_LEFT]\nid=0\nSounds=1\nSnd0=one_left.ogg\n");
        write(&dir.join("config/ranges/Rbr.ini"), "[RANGE::50]\nSounds=1\nSnd0=50_1.ogg\n");
        write(&dir.join("sounds/english/steve/one_left.ogg"), "OggS fake");
        write(&dir.join("sounds/english/steve/50_1.ogg"), "OggS fake");
        // Leftovers that must not ride along.
        write(&dir.join("PaceNote.dll"), "MZ fake");
        write(&dir.join("editor.exe"), "MZ fake");
    }

    fn notes_source(dir: &Path, stage: &str) {
        write(
            &dir.join(format!("{stage}/tanner.ini")),
            "[PACENOTES]\ncount = 1\n\n[P0]\ntype = 16\ndistance = 100.0\nflag = 0\n",
        );
    }

    #[test]
    fn an_extracted_plugin_folder_imports_and_loads() {
        let dir = crate::test_dir("codriver-folder");
        let src = dir.join("download");
        plugin_source(&src);
        let home = dir.join("home");
        let lines = imported(&home, &src).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        let pack = home.join(VOICES_DIR).join("download");
        assert!(pack.join("PaceNote.ini").is_file());
        assert!(pack.join("config/pacenotes/calls.ini").is_file());
        assert!(pack.join("sounds/english/steve/one_left.ogg").is_file());
        assert!(!pack.join("PaceNote.dll").exists());
        assert!(!pack.join("editor.exe").exists());
        // The copied files still load after the source is gone.
        fs::remove_dir_all(&src).unwrap();
        let calls = codriver::load(&pack, "Rbr.ini", "Rbr.ini").unwrap();
        assert!(calls.notes.contains_key(&0));
        assert!(calls.ranges.contains_key(&50));
        assert_eq!(codriver::voices(&pack), ["english/steve"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_wrapper_directory_and_a_direct_pacenote_folder_import() {
        let dir = crate::test_dir("codriver-wrapper");
        let inner = dir.join("download").join("wrapper");
        plugin_source(&inner.join("Pacenote"));
        let home = dir.join("home");
        // A wrapper directory around a direct Pacenote folder.
        let lines = imported(&home, &dir.join("download")).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(home.join(VOICES_DIR).join("download").join("PaceNote.ini").is_file());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_whole_install_is_a_copy_source_only() {
        let dir = crate::test_dir("codriver-install");
        let install = dir.join("rsf");
        plugin_source(&install.join("Plugins/Pacenote"));
        notes_source(&install.join("Plugins/NGPCarMenu/MyPacenotes"), "Tanner");
        // A game's folder: its stages' own notes and another plugin in it are not the player's.
        write(&install.join("Cars/Cars.ini"), "");
        notes_source(&install.join("Maps"), "Kormoran");
        plugin_source(&install.join("Extras/Pacenote"));
        let home = dir.join("home");
        let lines = imported(&home, &install).unwrap();
        assert_eq!(lines, ["Co-driver rsf: 2 call styles, 1 range sets.", "Stage notes rsf: 1 files."]);
        // The source is only read.
        assert!(install.join("Plugins/Pacenote/PaceNote.ini").is_file());
        let voice = home.join(VOICES_DIR).join("rsf");
        let notes = home.join(NOTES_DIR).join("rsf");
        assert!(voice.join("PaceNote.ini").is_file());
        assert!(tanner(&notes).is_some());
        // Its settings may put the notes outside the install.
        let elsewhere = dir.join("elsewhere");
        notes_source(&elsewhere, "Tanner");
        let settings = format!("[Default]\nMyPacenotesPath={}\n", elsewhere.display());
        write(&install.join("Plugins/NGPCarMenu.ini"), &settings);
        fs::remove_dir_all(install.join("Plugins/NGPCarMenu")).unwrap();
        imported(&home, &install).unwrap();
        assert!(tanner(&home.join(NOTES_DIR).join("rsf-2")).is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn audio_without_definitions_fails_actionably_and_leaves_nothing() {
        let dir = crate::test_dir("codriver-audio-only");
        let src = dir.join("voice");
        write(&src.join("sounds/english/steve/one_left.ogg"), "OggS fake");
        let home = dir.join("home");
        let err = imported(&home, &src).unwrap_err();
        assert!(err.contains("no call styles"), "{err}");
        assert!(!home.join(VOICES_DIR).exists() || fs::read_dir(home.join(VOICES_DIR)).unwrap().count() == 0);
        // A notes-only pack imports through the same entry point.
        let notes = dir.join("mynotes");
        notes_source(&notes, "Tanner");
        let lines = imported(&home, &notes).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(tanner(&home.join(NOTES_DIR).join("mynotes")).is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn packs_with_the_same_rbr_ini_stay_isolated() {
        let dir = crate::test_dir("codriver-isolated");
        for (pack, id) in [("a", 0), ("b", 7)] {
            let src = dir.join(pack);
            write(&src.join("config/pacenotes/Rbr.ini"), "[PACKAGE::RBR]\nfile=calls.ini\n");
            write(
                &src.join("config/pacenotes/calls.ini"),
                &format!("[PACENOTE::CALL_{pack}]\nid={id}\nSounds=1\nSnd0={pack}.ogg\n"),
            );
            write(&src.join("config/ranges/Rbr.ini"), "[RANGE::50]\nSounds=1\nSnd0=50_1.ogg\n");
            write(&src.join(format!("sounds/v/{pack}.ogg")), "OggS fake");
        }
        let home = dir.join("home");
        imported(&home, &dir.join("a")).unwrap();
        imported(&home, &dir.join("b")).unwrap();
        let (a, b) = (home.join(VOICES_DIR).join("a"), home.join(VOICES_DIR).join("b"));
        assert!(codriver::load(&a, "Rbr.ini", "Rbr.ini").unwrap().notes.contains_key(&0));
        // Without a PaceNote.ini the packs still default to their discovered voice.
        let voice = |dir: &Path| crate::command::CodriverMods::from_dir(dir.to_owned()).unwrap().voice(None);
        assert_eq!(voice(&a).as_deref(), Some("v"));
        assert_eq!(voice(&b).as_deref(), Some("v"));
        assert!(!codriver::load(&a, "Rbr.ini", "Rbr.ini").unwrap().notes.contains_key(&7));
        assert!(codriver::load(&b, "Rbr.ini", "Rbr.ini").unwrap().notes.contains_key(&7));
        assert!(!codriver::load(&b, "Rbr.ini", "Rbr.ini").unwrap().notes.contains_key(&0));
        // An existing pack is never overwritten: the same source again gets a new name.
        imported(&home, &dir.join("a")).unwrap();
        assert!(!home.join(VOICES_DIR).join("a-2").is_file());
        assert!(home.join(VOICES_DIR).join("a-2").is_dir());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn zip_wrapper_and_unsafe_paths() {
        let dir = crate::test_dir("codriver-zip");
        let src = dir.join("download");
        plugin_source(&src);
        // A ZIP with a wrapper directory.
        let archive = dir.join("Voice Pack.zip");
        {
            let file = File::create(&archive).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            // Info-ZIP's explicit directory entries, as real downloads have them.
            zip.add_directory("wrapper/", options).unwrap();
            for (rel, path) in walk(&src) {
                if path.is_dir() {
                    continue;
                }
                zip.start_file(format!("wrapper/{rel}"), options).unwrap();
                let bytes = fs::read(&path).unwrap();
                std::io::Write::write_all(&mut zip, &bytes).unwrap();
            }
            zip.finish().unwrap();
        }
        let home = dir.join("home");
        let lines = imported(&home, &archive).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        let pack = home.join(VOICES_DIR).join("Voice Pack");
        assert!(pack.join("PaceNote.ini").is_file());
        // An unsafe archive leaves no pack behind.
        let evil = dir.join("evil.zip");
        {
            let file = File::create(&evil).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("wrapper/../../evil.ini", options).unwrap();
            std::io::Write::write_all(&mut zip, b"[PACENOTES]\ncount = 0\n").unwrap();
            zip.start_file("wrapper/config/pacenotes/Rbr.ini", options).unwrap();
            std::io::Write::write_all(&mut zip, b"[PACKAGE::RBR]\nfile=calls.ini\n").unwrap();
            zip.finish().unwrap();
        }
        let before: Vec<String> = fs::read_dir(home.join(VOICES_DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        let _ = imported(&home, &evil);
        let after: Vec<String> = fs::read_dir(home.join(VOICES_DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(!after.iter().any(|n| n.starts_with("evil")), "{after:?}");
        assert_eq!(before.len(), after.len(), "{before:?} vs {after:?}");
        assert!(!dir.join("evil.ini").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn seven_z_and_notes_only_archives() {
        let dir = crate::test_dir("codriver-seven");
        let src = dir.join("notes-src");
        notes_source(&src.join("top"), "Tanner");
        let archive = dir.join("tanner-notes.7z");
        make_seven(&archive, &src);
        let home = dir.join("home");
        let lines = imported(&home, &archive).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(tanner(&home.join(NOTES_DIR).join("tanner-notes")).is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_parts_are_named_not_panics() {
        let dir = crate::test_dir("codriver-parts");
        let home = dir.join("home");
        // Ranges without styles (or voices) fail with the missing part, instead of indexing an empty list.
        let ranges_only = dir.join("ranges-only");
        write(&ranges_only.join("config/ranges/Rbr.ini"), "[RANGE::50]\nSounds=1\nSnd0=50_1.ogg\n");
        write(&ranges_only.join("sounds/english/steve/50_1.ogg"), "OggS fake");
        let err = imported(&home, &ranges_only).unwrap_err();
        assert!(err.contains("no call styles"), "{err}");
        // Styles without voices name the voices.
        let styles_only = dir.join("styles-only");
        write(&styles_only.join("config/pacenotes/Rbr.ini"), "[PACKAGE::RBR]\nfile=calls.ini\n");
        write(
            &styles_only.join("config/pacenotes/calls.ini"),
            "[PACENOTE::ONE_LEFT]\nid=0\nSounds=1\nSnd0=one_left.ogg\n",
        );
        let err = imported(&home, &styles_only).unwrap_err();
        assert!(err.contains("no voices"), "{err}");
        assert!(!home.join(VOICES_DIR).join("ranges-only").exists());
        assert!(!home.join(VOICES_DIR).join("styles-only").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn symlinks_are_neither_followed_nor_copied() {
        use std::os::unix::fs::symlink;
        let dir = crate::test_dir("codriver-symlinks");
        let src = dir.join("download");
        plugin_source(&src);
        // A loop back to the source itself, and a file link to another pack's file: neither is followed.
        symlink(&src, src.join("loop")).unwrap();
        symlink(src.join("PaceNote.ini"), src.join("sounds/english/steve/linked.ogg")).unwrap();
        let home = dir.join("home");
        imported(&home, &src).unwrap();
        let pack = home.join(VOICES_DIR).join("download");
        assert!(pack.join("PaceNote.ini").is_file());
        assert!(!pack.join("loop").exists());
        assert!(!pack.join("sounds/english/steve/linked.ogg").exists());
        // A symlinked pack folder is not listed as a pack either.
        symlink(home.join(VOICES_DIR).join("download"), home.join(VOICES_DIR).join("ghost")).unwrap();
        assert_eq!(voice_packs(&home).iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["download"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn single_stage_sources_keep_their_stage() {
        let dir = crate::test_dir("codriver-single-stage");
        let home = dir.join("home");
        let note = "[PACENOTES]\ncount = 1\n\n[P0]\ntype = 16\ndistance = 100.0\nflag = 0\n";
        // A bare stage folder: its own name stays over its notes.
        let folder = dir.join("Tanner");
        write(&folder.join("tanner.ini"), note);
        imported(&home, &folder).unwrap();
        assert!(tanner(&home.join(NOTES_DIR).join("Tanner")).is_some());
        // A single-stage archive: the stage folder is kept, not stripped as a wrapper.
        for (archive, make) in [("single.zip", true), ("single.7z", false)] {
            let path = dir.join(archive);
            if make {
                let file = File::create(&path).unwrap();
                let mut zip = zip::ZipWriter::new(file);
                let options = zip::write::SimpleFileOptions::default();
                zip.start_file("Tanner/tanner.ini", options).unwrap();
                std::io::Write::write_all(&mut zip, note.as_bytes()).unwrap();
                zip.finish().unwrap();
            } else {
                let mut out = sevenz_rust2::ArchiveWriter::create(&path).unwrap();
                let name = "Tanner/tanner.ini".to_owned();
                out.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(&name), Some(note.as_bytes())).unwrap();
                out.finish().unwrap();
            }
            imported(&home, &path).unwrap();
            let pack = home.join(NOTES_DIR).join("single");
            assert!(tanner(&pack).is_some(), "{archive}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The Tanner notes of any set in `dir`.
    fn tanner(dir: &Path) -> Option<PathBuf> {
        pick_notes(&[NoteSource::read(dir, None)], &["Tanner"]).map(|p| p.file)
    }

    /// A source folder with a note file per `rel`, each a valid note file.
    fn notes_folder(name: &str, files: &[&str]) -> PathBuf {
        let dir = crate::test_dir(name);
        for rel in files {
            write(&dir.join(rel), "[PACENOTES]\ncount = 1\n\n[P0]\ntype = 16\ndistance = 1.0\nflag = 0\n");
        }
        dir
    }

    /// The picked file below `dir`, for the stage called `stage`, with `/` separators on every platform.
    fn picked(sources: &[NoteSource], stage: &str, base: &Path) -> Option<String> {
        pick_notes(sources, &[stage])
            .map(|p| p.file.strip_prefix(base).unwrap().display().to_string().replace('\\', "/"))
    }

    /// A MyPacenotes-like folder (names as in an RSF install): each stage folder's files make the sets named by what
    /// they add to the stage's name; the set covering the most stages plays, `_default` exports make none, the
    /// highest edited copy plays.
    #[test]
    fn the_set_covering_the_most_stages_plays() {
        let dir = notes_folder("codriver-sets", &[]);
        let note = "[PACENOTES]\ncount = 1\n\n[P0]\ntype = 16\ndistance = 1.0\nflag = 0\n";
        for stage in ["Tanner", "Tanner II", "Mlynky"] {
            write(&dir.join(format!("{stage}/{stage} LuppisV3.ini")), note);
            write(&dir.join(format!("{stage}/{stage}_default.ini")), note);
        }
        write(&dir.join("Tanner/tanner.ini"), note);
        write(&dir.join("Mlynky/Mlynky - Tanner.ini"), note);
        write(&dir.join("Mlynky.ini"), note);
        // An edited copy is a later version of its set; a stage spelt otherwise in the file name still matches.
        write(&dir.join("Kormoran I/Kormoran I LuppisV3_1.ini"), note);
        write(&dir.join("Ul. Rajdowa/Ul_ Rajdowa LuppisV3.ini"), note);
        write(&dir.join("Tanner/Tanner LuppisV3_2.ini"), note);
        write(&dir.join("Tanner II/Tanner II LuppisV3_1.1.ini"), note);
        // A stage folder named otherwise than its files: the set the other stages' files share.
        write(&dir.join("Bareyo BTB/Bareyo LuppisV3.ini"), note);
        write(&dir.join("Haguenau 2012/Haugenau 2012 LuppisV3.ini"), note);
        write(&dir.join("Karowa 2009/Karowa 2009 Again LuppisV3_1.ini"), note);
        write(&dir.join("Readme.txt"), "not notes");
        let sources = [NoteSource::read(&dir, None)];
        let file = |stage| picked(&sources, stage, &dir);
        assert_eq!(file("Tanner II").as_deref(), Some("Tanner II/Tanner II LuppisV3_1.1.ini"));
        assert_eq!(file("Tanner").as_deref(), Some("Tanner/Tanner LuppisV3_2.ini"));
        assert_eq!(file("Kormoran I").as_deref(), Some("Kormoran I/Kormoran I LuppisV3_1.ini"));
        assert_eq!(file("Ul. Rajdowa").as_deref(), Some("Ul. Rajdowa/Ul_ Rajdowa LuppisV3.ini"));
        assert_eq!(file("Bareyo BTB").as_deref(), Some("Bareyo BTB/Bareyo LuppisV3.ini"));
        // Mlynky has LuppisV3 too; a stage with only a one-off file plays that.
        assert_eq!(file("mlynky").as_deref(), Some("Mlynky/Mlynky LuppisV3.ini"));
        write(&dir.join("Zetor/zetor.ini"), note);
        let sources = [NoteSource::read(&dir, None)];
        assert_eq!(picked(&sources, "Zetor", &dir).as_deref(), Some("Zetor/zetor.ini"));
        assert_eq!(pick_notes(&sources, &["Zetor"]).unwrap().label, "MyPacenotes");
        assert_eq!(picked(&sources, "Nowhere", &dir), None);
        assert_eq!(set_label(Some("pack"), ""), "pack");
        assert_eq!(set_label(Some("pack"), "LuppisV3"), "LuppisV3");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Stage counts add up over the sources; a set in an owned pack wins a tie; no candidate: the stage's own.
    #[test]
    fn the_most_stages_win_over_all_sources() {
        let owned = notes_folder("notes-count-owned", &["Tanner/Tanner Mine.ini", "Other/Other Mine.ini"]);
        let rsf = notes_folder("notes-count-rsf", &["Tanner/Tanner Big.ini", "A/A Big.ini", "B/B Big.ini"]);
        let sources = [NoteSource::read(&owned, Some("pack")), NoteSource::read(&rsf, None)];
        // Big covers three stages, Mine two: a one-off is not preferred.
        assert_eq!(pick_notes(&sources, &["Tanner"]).unwrap().file, rsf.join("Tanner/Tanner Big.ini"));
        // Counted over both sources: Mine gains a stage in the RSF install and ties Big at three; owned wins.
        write(
            &rsf.join("Third/Third Mine.ini"),
            "[PACENOTES]\ncount = 1\n\n[P0]\ntype = 16\ndistance = 1.0\nflag = 0\n",
        );
        let sources = [NoteSource::read(&owned, Some("pack")), NoteSource::read(&rsf, None)];
        assert_eq!(pick_notes(&sources, &["Tanner"]).unwrap().file, owned.join("Tanner/Tanner Mine.ini"));
        assert_eq!(pick_notes(&sources, &["Third"]).unwrap().file, rsf.join("Third/Third Mine.ini"));
        assert_eq!(pick_notes(&sources, &["Elsewhere"]), None);
        assert_eq!(pick_notes(&[], &["Tanner"]), None);
        // A file that does not parse is no candidate.
        write(&owned.join("Tanner/Tanner Mine.ini"), "not notes");
        let sources = [NoteSource::read(&owned, Some("pack")), NoteSource::read(&rsf, None)];
        assert_eq!(pick_notes(&sources, &["Tanner"]).unwrap().file, rsf.join("Tanner/Tanner Big.ini"));
        fs::remove_dir_all(&owned).unwrap();
        fs::remove_dir_all(&rsf).unwrap();
    }

    /// Within the set: the highest version, then an owned pack's file, then the newest.
    #[test]
    fn version_then_owned_then_newest_picks_the_file() {
        let a = notes_folder("notes-pick-a", &["Tanner/Tanner Set.ini", "Tanner/Tanner Set_2.ini"]);
        let b = notes_folder("notes-pick-b", &["Tanner/Tanner Set.ini"]);
        let rsf = notes_folder("notes-pick-rsf", &["Tanner/Tanner Set.ini"]);
        let pick = |sources: &[NoteSource]| pick_notes(sources, &["Tanner"]).unwrap().file;
        let sources = |list: &[(&PathBuf, Option<&str>)]| -> Vec<NoteSource> {
            list.iter().map(|(dir, name)| NoteSource::read(dir, *name)).collect()
        };
        // A higher version beats the owned pack's unversioned file.
        assert_eq!(pick(&sources(&[(&b, Some("b")), (&a, Some("a"))])), a.join("Tanner/Tanner Set_2.ini"));
        // The same version: owned before the RSF install.
        assert_eq!(pick(&sources(&[(&b, Some("b")), (&rsf, None)])), b.join("Tanner/Tanner Set.ini"));
        // Two owned packs, the same version: the newest file wins, whatever the pack order.
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let set_modified = |path: PathBuf, time| {
            fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
        };
        let a_file = a.join("Tanner/Tanner Set.ini");
        let b_file = b.join("Tanner/Tanner Set.ini");
        fs::remove_file(a.join("Tanner/Tanner Set_2.ini")).unwrap();
        set_modified(a_file.clone(), then);
        let both = sources(&[(&a, Some("a")), (&b, Some("b"))]);
        assert_eq!(pick(&both), b_file);
        set_modified(a_file.clone(), then + std::time::Duration::from_secs(7200));
        assert_eq!(pick(&both), a_file);
        for dir in [a, b, rsf] {
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_failed_combined_import_publishes_nothing() {
        let dir = crate::test_dir("codriver-atomic");
        let home = dir.join("home");
        // Audio alone is no voice pack: the notes beside it must not publish alone.
        let combo = dir.join("combo");
        write(&combo.join("sounds/english/steve/one_left.ogg"), "OggS fake");
        notes_source(&combo, "Tanner");
        let err = imported(&home, &combo).unwrap_err();
        assert!(err.contains("no call styles"), "{err}");
        // No pack, and nothing left of what was extracted.
        let left = || fs::read_dir(home.join(VOICES_DIR)).unwrap().count() + note_packs(&home).len();
        assert_eq!(left(), 0);
        // A cancelled import publishes nothing either.
        plugin_source(&combo);
        let src = source::open(&combo).unwrap();
        assert_eq!(import(&home, src.as_ref(), &AtomicBool::new(true)), Err("cancelled".into()));
        assert_eq!(left(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A ZIP archive of the folder `base` (relative paths kept whole).
    fn make_zip(archive: &Path, base: &Path) {
        let file = File::create(archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (rel, path) in walk(base) {
            zip.start_file(rel, options).unwrap();
            let bytes = fs::read(&path).unwrap();
            std::io::Write::write_all(&mut zip, &bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    /// A 7z archive of the folder `base`.
    fn make_seven(archive: &Path, base: &Path) {
        let mut out = sevenz_rust2::ArchiveWriter::create(archive).unwrap();
        for (rel, path) in walk(base) {
            let bytes = fs::read(&path).unwrap();
            out.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(&rel), Some(bytes.as_slice())).unwrap();
        }
        out.finish().unwrap();
    }

    /// A RAR archive of the folder `base`.
    fn make_rar(archive: &Path, base: &Path) {
        let mut out = rars::Builder::new(rars::ArchiveVersion::Rar50).solid(true);
        for (rel, path) in walk(base) {
            out.add_bytes(rel.into_bytes(), fs::read(&path).unwrap(), None, None).unwrap();
        }
        fs::write(archive, out.to_bytes().unwrap()).unwrap();
    }

    /// A download gives the same packs as a folder, a ZIP, a 7z and a RAR: one install with stage notes, and several.
    #[test]
    fn every_container_imports_the_same_packs() {
        let dir = crate::test_dir("codriver-containers");
        let one = dir.join("one/Voice");
        plugin_source(&one.join("Plugins/Pacenote"));
        notes_source(&one.join("MyPacenotes"), "Tanner");
        write(&one.join("Readme.ini"), "[ABOUT]\ntext = hello\n");
        let several = dir.join("several/Voice");
        two_installs(&several);
        notes_source(&several.join("MyPacenotes"), "Tanner");
        for (src, packs) in [(one, 2), (several, 3)] {
            let imports = |src: &Path| {
                let home = crate::test_dir("codriver-containers-home");
                let lines = imported(&home, src).unwrap();
                let files: Vec<String> = walk(&home).into_iter().map(|(rel, _)| rel).collect();
                (lines, files)
            };
            let folder = imports(&src);
            assert_eq!(folder.0.len(), packs, "{:?}", folder.0);
            for (ending, make) in [("zip", make_zip as fn(&Path, &Path)), ("7z", make_seven), ("rar", make_rar)] {
                let archive = src.with_extension(ending);
                make(&archive, &src);
                assert_eq!(imports(&archive), folder, "{ending}");
            }
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wrapper_plugin_layouts_import() {
        let dir = crate::test_dir("codriver-wrapper-layouts");
        let home = dir.join("home");
        // Folder sources: the plugin under a wrapper, as `Pacenote` or `Plugins/Pacenote`.
        for (case, plugin) in [("folder-pacenote", "wrapper/Pacenote"), ("folder-install", "wrapper/Plugins/Pacenote")]
        {
            let src = dir.join(case);
            plugin_source(&src.join(plugin));
            let lines = imported(&home, &src).unwrap();
            assert_eq!(lines.len(), 1, "{case}: {lines:?}");
            assert!(home.join(VOICES_DIR).join(case).join("PaceNote.ini").is_file(), "{case}");
        }
        // Archive sources: the same layouts, kept whole (the stage folder is never a wrapper).
        let zipped = dir.join("zipped-pacenote");
        plugin_source(&zipped.join("wrapper/Pacenote"));
        let archive = dir.join("zipped-pacenote.zip");
        make_zip(&archive, &zipped);
        let lines = imported(&home, &archive).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(home.join(VOICES_DIR).join("zipped-pacenote").join("PaceNote.ini").is_file());
        let install = dir.join("zipped-install");
        plugin_source(&install.join("wrapper/Plugins/Pacenote"));
        let archive = dir.join("zipped-install.7z");
        make_seven(&archive, &install);
        let lines = imported(&home, &archive).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(home.join(VOICES_DIR).join("zipped-install").join("PaceNote.ini").is_file());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Two installs nested like Janne Laahanen's pack: `English/<style>/Plugins/Pacenote`, each with its own config.
    fn two_installs(dir: &Path) {
        for (style, id) in [("Numeric A", 0), ("Hybrid B", 7)] {
            let plugin = dir.join(style).join("Plugins/Pacenote");
            plugin_source(&plugin);
            write(
                &plugin.join("config/pacenotes/calls.ini"),
                &format!("[PACENOTE::CALL]\nid={id}\nSounds=1\nSnd0=a.ogg\n"),
            );
            write(&dir.join(style).join("Audio/Game/sounds/x.ogg"), "OggS fake");
        }
    }

    fn has_call(home: &Path, pack: &str, id: u32) -> bool {
        let dir = home.join(VOICES_DIR).join(pack);
        codriver::load(&dir, "Rbr.ini", "Rbr.ini").unwrap().notes.contains_key(&id)
    }

    #[test]
    fn a_folder_with_several_installs_imports_each_as_a_pack() {
        let dir = crate::test_dir("codriver-multi-folder");
        let src = dir.join("English");
        two_installs(&src);
        let home = dir.join("home");
        let lines = imported(&home, &src).unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(has_call(&home, "English - Numeric A", 0) && !has_call(&home, "English - Numeric A", 7));
        assert!(has_call(&home, "English - Hybrid B", 7) && !has_call(&home, "English - Hybrid B", 0));
        assert!(!home.join(VOICES_DIR).join("English - Hybrid B/x.ogg").exists());
        // Again: taken names get a suffix.
        imported(&home, &src).unwrap();
        assert!(home.join(VOICES_DIR).join("English - Hybrid B-2").is_dir());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_archive_with_several_installs_imports_each_as_a_pack() {
        let dir = crate::test_dir("codriver-multi-zip");
        let src = dir.join("English");
        two_installs(&src);
        let archive = dir.join("English.zip");
        make_zip(&archive, &dir.join("English"));
        let home = dir.join("home");
        let lines = imported(&home, &archive).unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(has_call(&home, "English - Numeric A", 0) && has_call(&home, "English - Hybrid B", 7));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn many_installs_report_one_summary_line() {
        let dir = crate::test_dir("codriver-multi-many");
        let src = dir.join("Big");
        for n in 0..6 {
            plugin_source(&src.join(format!("s{n}/Plugins/Pacenote")));
        }
        let home = dir.join("home");
        let lines = imported(&home, &src).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("Co-driver Big: 6 packs (Big - s0, "), "{lines:?}");
        assert_eq!(fs::read_dir(home.join(VOICES_DIR)).unwrap().count(), 6);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_broken_install_is_reported_and_the_others_import() {
        let dir = crate::test_dir("codriver-multi-broken");
        let src = dir.join("English");
        two_installs(&src);
        // No definitions: audio only.
        write(&src.join("Broken/Plugins/Pacenote/sounds/v/a.ogg"), "OggS fake");
        let home = dir.join("home");
        let lines = imported(&home, &src).unwrap();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Failed co-driver English - Broken: ")), "{lines:?}");
        assert!(has_call(&home, "English - Numeric A", 0) && has_call(&home, "English - Hybrid B", 7));
        assert!(!home.join(VOICES_DIR).join("English - Broken").exists());
        // Cancelled: nothing is reported as a partial failure.
        let src = source::open(&src).unwrap();
        assert_eq!(import(&home, src.as_ref(), &AtomicBool::new(true)), Err("cancelled".into()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_single_install_in_a_wrapper_keeps_its_name() {
        let dir = crate::test_dir("codriver-single-nested");
        let src = dir.join("English");
        plugin_source(&src.join("Numeric A/Plugins/Pacenote"));
        write(&src.join("Numeric A/Audio/Game/sounds/x.ogg"), "OggS fake");
        let home = dir.join("home");
        let lines = imported(&home, &src).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(home.join(VOICES_DIR).join("English/PaceNote.ini").is_file());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_voice_archive_with_an_unrelated_ini_keeps_the_voice() {
        let dir = crate::test_dir("codriver-unrelated-ini");
        let home = dir.join("home");
        // A valid voice with an unrelated INI next to it: the voice imports alone, nothing pruned loudly.
        let src = dir.join("download");
        plugin_source(&src);
        write(&src.join("Extras/Readme.ini"), "[ABOUT]\ntext = hello\n");
        let archive = dir.join("voice.zip");
        make_zip(&archive, &src);
        let lines = imported(&home, &archive).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(home.join(VOICES_DIR).join("voice").join("PaceNote.ini").is_file());
        assert!(!home.join(NOTES_DIR).join("voice").exists());
        // A valid voice with a real note and an unrelated INI: both publish, the note kept.
        notes_source(&src, "Tanner");
        let archive = dir.join("both.zip");
        make_zip(&archive, &src);
        let lines = imported(&home, &archive).unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(tanner(&home.join(NOTES_DIR).join("both")).is_some());
        assert_eq!(fs::read_dir(home.join(NOTES_DIR).join("both")).unwrap().count(), 1);
        // A notes-only archive with no parseable notes still fails loudly and publishes nothing.
        let junk = dir.join("junk");
        write(&junk.join("Readme.ini"), "[ABOUT]\ntext = hello\n");
        let archive = dir.join("junk.zip");
        make_zip(&archive, &junk);
        let err = imported(&home, &archive).unwrap_err();
        assert!(err.contains("no stage notes"), "{err}");
        assert!(!home.join(NOTES_DIR).join("junk").exists());
        assert!(!home.join(VOICES_DIR).join("junk").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_or_cancelled_publish_leaves_no_pack() {
        let dir = crate::test_dir("codriver-rollback");
        let home = dir.join("home");
        let voice = dir.join("voice");
        plugin_source(&voice);
        // Cancelled once everything is extracted: the commit, checked immediately before renaming, refuses.
        let cancelled = publish(&home, "late", Some(voice.clone()), None, &AtomicBool::new(true));
        assert_eq!(cancelled, Err("cancelled".into()));
        assert!(voice.is_dir() && !home.join(VOICES_DIR).exists());
        // Notes that cannot be renamed (their folder is gone): the just-published voice is removed again, so a voice
        // and its notes are published both or neither.
        let gone = Some((dir.join("gone"), 1));
        let err = publish(&home, "pair", Some(voice.clone()), gone, &AtomicBool::new(false)).unwrap_err();
        assert!(!voice.exists() && !home.join(VOICES_DIR).join("pair").exists(), "{err}");
        assert!(!home.join(NOTES_DIR).join("pair").exists(), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn corrupt_packs_list_their_validation_problem() {
        let dir = crate::test_dir("codriver-corrupt-list");
        let home = dir.join("home");
        let broken = home.join(VOICES_DIR).join("broken");
        // A style naming a package file that is not there: the lists see no missing part, but loading dangles.
        write(&broken.join("config/pacenotes/Rbr.ini"), "[PACKAGE::RBR]\nfile=calls.ini\n");
        write(&broken.join("config/ranges/Rbr.ini"), "[RANGE::50]\nSounds=1\nSnd0=50_1.ogg\n");
        write(&broken.join("sounds/english/steve/50_1.ogg"), "OggS fake");
        let packs = voice_packs(&home);
        assert_eq!(packs.len(), 1);
        let problem = packs[0].problem.as_deref().expect("a dangling pack lists its problem");
        assert!(problem.contains("calls.ini"), "{problem}");
        // The same reason activation refuses with: the list and the activation agree.
        assert_eq!(check_voice(&broken).unwrap_err(), problem);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn default_voice_follows_the_installed_spelling() {
        let dir = crate::test_dir("codriver-default-voice");
        let src = dir.join("pack");
        plugin_source(&src);
        let mods = crate::command::CodriverMods::from_dir(src.clone()).unwrap();
        assert_eq!(mods.default_voice.as_deref(), Some("english/steve"));
        // A differently-cased setting with the other separator still resolves to the installed voice.
        write(&src.join("PaceNote.ini"), "[SETTINGS]\nsounds=ENGLISH\\STEVE\n");
        let mods = crate::command::CodriverMods::from_dir(src.clone()).unwrap();
        assert_eq!(mods.default_voice.as_deref(), Some("english/steve"));
        // A setting naming no installed voice falls back to the first installed voice.
        write(&src.join("PaceNote.ini"), "[SETTINGS]\nsounds=ghost/voice\n");
        let mods = crate::command::CodriverMods::from_dir(src.clone()).unwrap();
        assert_eq!(mods.default_voice.as_deref(), Some("english/steve"));
        // Without a setting the first installed voice speaks.
        fs::remove_file(src.join("PaceNote.ini")).unwrap();
        let mods = crate::command::CodriverMods::from_dir(src).unwrap();
        assert_eq!(mods.default_voice.as_deref(), Some("english/steve"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn owned_packs_list_with_their_problems() {
        use crate::job::Progress;
        let dir = crate::test_dir("codriver-list");
        let src = dir.join("voice");
        plugin_source(&src);
        let home = dir.join("home");
        imported(&home, &src).unwrap();
        let voices = voice_packs(&home);
        assert_eq!(voices.len(), 1);
        assert_eq!(voices[0].problem, None);
        let progress = Progress { step: "Importing", ..Progress::default() };
        assert_eq!(progress.line(), "Importing…");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// One style per file, one range set per file: identical files do not differ, a changed take does.
    #[test]
    fn differing_style_and_range_sets_are_detected() {
        let dir = crate::test_dir("codriver-differ");
        let write_style = |name: &str, take: &str| {
            write(
                &dir.join(format!("config/pacenotes/{name}")),
                &format!("[PACENOTE::ONE_LEFT]\nid=0\nSounds=1\nSnd0={take}\n"),
            );
        };
        let write_ranges = |name: &str, take: &str| {
            write(&dir.join(format!("config/ranges/{name}")), &format!("[RANGE::50]\nSounds=1\nSnd0={take}\n"));
        };
        write_style("A.ini", "a.ogg");
        write_style("Same.ini", "a.ogg");
        write_style("B.ini", "b.ogg");
        write_ranges("RA.ini", "ra.ogg");
        write_ranges("RB.ini", "rb.ogg");
        let (styles, ranges) = (codriver::styles(&dir), codriver::range_sets(&dir));
        assert!(!call_sets_differ(&dir, &["A.ini".into()], &ranges).0, "a single style cannot differ");
        assert!(!call_sets_differ(&dir, &["A.ini".into(), "Same.ini".into()], &ranges).0);
        assert!(call_sets_differ(&dir, &["A.ini".into(), "B.ini".into()], &ranges).0);
        assert!(!call_sets_differ(&dir, &styles, &["RA.ini".into()]).1, "a single range set cannot differ");
        assert!(call_sets_differ(&dir, &styles, &["RA.ini".into(), "RB.ini".into()]).1);
        // A missing file is skipped, not a difference.
        assert!(!call_sets_differ(&dir, &["A.ini".into(), "Missing.ini".into()], &ranges).0);
        assert!(!styles.is_empty() && !ranges.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }
}
