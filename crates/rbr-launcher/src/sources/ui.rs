//! The Sources list on the Settings page, and its import of a disc image: the player's folder first, then each
//! source with what it gives, Rescan, Remove and its place in the order; Add folder… and Import disc image… under it.
//! A change is written to `sources.ini` at once and the form is loaded again (`Form::reload`).

use std::path::{Path, PathBuf};

use egui::{Align, Layout, RichText};

use super::{import, problem, List, Source, PLAYER};
use crate::catalog::Catalog;
use crate::job::Job;
use crate::kit::{self, Rows};
use crate::theme::{GOOD, TEXT_2, WARN};
use crate::Form;

/// The import running, and the last change's outcome.
#[derive(Default)]
pub struct Panel {
    job: Option<Job<Source>>,
    status: Option<Result<String, String>>,
    /// The imported source whose Remove asks whether its files go too.
    confirm: Option<PathBuf>,
    /// A disc image dropped on the window (the Add), to import once the player says so.
    offered: Option<PathBuf>,
}

/// A change asked on the list.
enum Change {
    Up(usize),
    Remove(usize, bool),
    Rescan,
}

impl Panel {
    /// Offers to import the disc image `image` (dropped on the window).
    pub fn offer(&mut self, image: PathBuf) {
        self.offered = Some(image);
    }

    /// Starts importing `image` into the player's folder `player`.
    pub fn import(&mut self, image: PathBuf, player: PathBuf) {
        self.status = None;
        self.job = Some(Job::start(move |report, cancel| import::import(&image, &player, report, cancel)));
    }

    /// Add folder… and Import disc image…, or the import's progress and Cancel; the source added, when one was. A
    /// folder that is no game folder is refused with the reason.
    pub fn add_ui(&mut self, ui: &mut egui::Ui, player: &Path, enabled: bool) -> Option<Source> {
        let mut added = None;
        ui.horizontal_wrapped(|ui| {
            if self.busy() {
                added = self.progress_ui(ui);
                return;
            }
            if let Some(image) = self.offered.clone() {
                let name = image.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(format!("Import the disc image {name}?"));
                if ui.add_enabled(enabled, egui::Button::new("Import")).clicked() {
                    self.offered = None;
                    self.import(image, player.to_owned());
                    return;
                }
                if ui.button("Not now").clicked() {
                    self.offered = None;
                }
                return;
            }
            ui.add_enabled_ui(enabled, |ui| {
                added = self.add_folder_button(ui);
                self.import_button(ui, player);
            });
        });
        self.status_ui(ui);
        added
    }

    /// Whether an import runs.
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// The import's progress and Cancel while it runs; the source imported, once it has.
    pub fn progress_ui(&mut self, ui: &mut egui::Ui) -> Option<Source> {
        let result = self.job.as_mut()?.ui(ui)?;
        self.job = None;
        let (status, added) = match result {
            Ok(source) => (Ok(format!("Imported {} into {}", source.label(), source.path.display())), Some(source)),
            Err(e) if e.ends_with("cancelled") => (Err("Import cancelled; nothing changed.".into()), None),
            Err(e) => (Err(e), None),
        };
        self.status = Some(status);
        added
    }

    /// Add folder…: the folder chosen as a source, when it is a game folder (else the reason, in the status).
    pub fn add_folder_button(&mut self, ui: &mut egui::Ui) -> Option<Source> {
        let tip = "An RBR or RallySimFans install: read in place, never written";
        if !ui.button("Add folder…").on_hover_text(tip).clicked() {
            return None;
        }
        let dir = PathBuf::from(crate::job::pick_folder("A Richard Burns Rally or RallySimFans folder")?);
        if let Some(why) = problem(&dir) {
            self.status = Some(Err(why));
            return None;
        }
        let source = Source::folder(dir);
        self.status = Some(Ok(format!("Added {}", source.label())));
        Some(source)
    }

    /// Import disc image…: the import of the image chosen into the player's folder `player` starts.
    pub fn import_button(&mut self, ui: &mut egui::Ui, player: &Path) {
        let tip = "The retail DVD's .iso: what ReRBR uses is copied into your files once";
        if ui.button("Import disc image…").on_hover_text(tip).clicked() {
            if let Some(image) = crate::job::pick_file("The Richard Burns Rally DVD image (.iso)") {
                self.import(PathBuf::from(image), player.to_owned());
            }
        }
    }

    /// The last change's outcome.
    pub fn status_ui(&self, ui: &mut egui::Ui) {
        match &self.status {
            Some(Ok(text)) => _ = ui.colored_label(GOOD, format!("✔ {text}")),
            Some(Err(text)) => _ = ui.add(egui::Label::new(RichText::new(format!("⚠ {text}")).color(WARN)).wrap()),
            None => {}
        }
    }
}

/// What a source gives that is listed from it: maps and cars, and the maps an earlier source gives instead.
fn counts(catalog: &Catalog, name: &str) -> String {
    let maps = catalog.found_in.values().filter(|all| all.first().is_some_and(|n| n == name)).count();
    let also = catalog.found_in.values().filter(|all| all.iter().skip(1).any(|n| n == name)).count();
    let cars = catalog.all_cars.iter().filter(|c| c.found_in.first().is_some_and(|n| n == name)).count();
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let mut text = format!("{}, {}", count(maps, "stage"), count(cars, "car"));
    if also > 0 {
        text += &format!(" · {} also in an earlier source", count(also, "stage"));
    }
    text
}

/// A source's row: its name, its folder, what it gives, and its buttons.
fn row(rows: &mut Rows, source: &Source, at: usize, catalog: &Catalog, running: bool) -> Option<Change> {
    let mut change = None;
    rows.full(|ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                let present = source.present();
                ui.label(RichText::new(if present { "✔" } else { "⚠" }).color(if present { GOOD } else { WARN }));
                ui.label(RichText::new(source.label()).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(!running, |ui| {
                        if ui.small_button("Remove").on_hover_text("Take it off the list").clicked() {
                            change = Some(Change::Remove(at, false));
                        }
                        if ui.small_button("Rescan").on_hover_text("Read its stages and cars again").clicked() {
                            change = Some(Change::Rescan);
                        }
                        if at > 0 && ui.small_button("⏶").on_hover_text("Earlier: its stages and cars win").clicked()
                        {
                            change = Some(Change::Up(at));
                        }
                    });
                });
            });
            let path = RichText::new(source.path.display().to_string()).font(crate::theme::mono(11.5)).color(TEXT_2);
            ui.add(egui::Label::new(path).truncate());
            let what = if source.present() { counts(catalog, &source.label()) } else { "Folder not found".into() };
            ui.label(RichText::new(what).size(12.0).color(TEXT_2));
        });
    });
    change
}

impl Form {
    /// The Sources list ([`super`]): the player's folder first, then the sources in order, and adding one.
    pub fn sources_section(&mut self, ui: &mut egui::Ui) {
        let running = self.child.is_some();
        let here = self.here();
        let list = self.sources.clone().unwrap_or_default();
        let mut change = None;
        // ReRBR drives without one: then nothing is listed as missing.
        let none = list.sources.is_empty();
        kit::panel(ui, |rows| {
            if none {
                return crate::settings_page::note(rows, TEXT_2, OPTIONAL);
            }
            rows.full(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("✔").color(GOOD));
                        ui.label(RichText::new(PLAYER).strong());
                        ui.label(RichText::new("always first").size(12.0).color(TEXT_2));
                    });
                    ui.label(RichText::new(counts(&self.catalog, PLAYER)).size(12.0).color(TEXT_2))
                        .on_hover_text("The stages, cars and co-drivers you added");
                });
            });
            for (at, source) in list.sources.iter().enumerate() {
                change = row(rows, source, at, &self.catalog, running).or(change.take());
            }
        });
        if let Some(path) = self.sources_ui.confirm.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Also delete the imported files in {}?", path.display()));
                let at = list.sources.iter().position(|s| s.path == path);
                if ui.button("Keep them").clicked() {
                    change = at.map(|at| Change::Remove(at, false));
                }
                if ui.button("Delete them").clicked() {
                    change = at.map(|at| Change::Remove(at, true));
                }
            });
        }
        ui.add_space(4.0);
        let added = self.sources_ui.add_ui(ui, &here, !running);
        if !none {
            kit::hint(ui, READ_ONLY);
        }
        let mut list = list;
        match change {
            Some(Change::Up(at)) => list.sources.swap(at - 1, at),
            // An imported source's files are its own: asked first.
            Some(Change::Remove(at, delete)) => {
                let source = &list.sources[at];
                let imported = source.path.starts_with(here.join(super::DIR));
                if imported && self.sources_ui.confirm.as_ref() != Some(&source.path) {
                    self.sources_ui.confirm = Some(source.path.clone());
                    return;
                }
                self.sources_ui.confirm = None;
                let source = list.sources.remove(at);
                if delete {
                    if let Err(e) = std::fs::remove_dir_all(&source.path) {
                        self.sources_ui.status = Some(Err(format!("{}: {e}", source.path.display())));
                    }
                }
            }
            Some(Change::Rescan) => {}
            None if added.is_none() => return,
            None => {}
        }
        if let Some(source) = added {
            list.put(source);
        }
        self.set_sources(list);
    }

    /// Keeps `list` (in `sources.ini` unless read-only) and loads the form again with it.
    pub fn set_sources(&mut self, list: List) {
        if !self.read_only {
            if let Err(e) = list.write(&self.here()) {
                self.sources_ui.status = Some(Err(e));
                return;
            }
        }
        self.sources = Some(list);
        self.reload = true;
    }
}

/// What an install gives, for a player without one.
const OPTIONAL: &str = "Optional. Add your Richard Burns Rally or RallySimFans install to drive its stages and cars \
                        too, and the game's rally school. ReRBR only reads it.";
/// What ReRBR does with the sources, under the list.
const READ_ONLY: &str = "ReRBR only reads your installs and never writes to them: its settings, saves, downloads and \
                         imported discs go to your files' folder. The first source that has a stage or car gives it.";
