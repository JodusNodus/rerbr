//! The first start, four steps in the window's look: where the files go (`data_folder`), a Richard Burns Rally install
//! for its stages and cars too, if the player has one (the first source, `sources`), the cars and stages to download
//! (`Page::Pick`: the published packs as cards, then gvrc.de's list; `Page::News` for a player from before them), and what is still needed to drive (Settings'
//! readiness rows, `Page::Welcome`). Steps one and two come before there is a form, the others once it has loaded.

use std::path::{Path, PathBuf};

use egui::{Align, Layout, RichText, Ui};

use crate::data_folder::Chooser;
use crate::kit::{self, Rows};
use crate::official::catalogue;
use crate::official::gallery::size_text;
use crate::pages::Page;
use crate::sources::{self, List, Source};
use crate::theme::{self, GOOD, PAGE, TEXT, TEXT_2, TEXT_3, WARN};
use crate::Form;

/// The steps' column at most this wide, centred; the cards' step's.
const WIDTH: f32 = 640.0;
const PICK_WIDTH: f32 = 920.0;
const STEPS: [&str; 4] = ["Your files", "Richard Burns Rally", "Cars and stages", "Ready to drive"];

/// Steps one and two: the files' folder, then the first source.
#[derive(Default)]
pub struct Welcome {
    /// On step two.
    pub game: bool,
    /// The disc image's import and the outcome of Add folder….
    pub sources: sources::ui::Panel,
    /// The install found in the usual places, offered first.
    pub found: Option<PathBuf>,
    /// Why the saved list did not load.
    pub error: String,
}

impl Welcome {
    /// The steps offering `found` first; with a saved list that did not load (`error`), on step two saying why.
    pub fn new(found: Option<PathBuf>, error: String) -> Welcome {
        Welcome { game: !error.is_empty(), found, error, ..Welcome::default() }
    }

    /// Steps one and two over the window, the files being in `player`; the list chosen on step two.
    pub fn ui(&mut self, ctx: &egui::Context, player: &Path, folder: &mut Chooser) -> Option<List> {
        let mut list = None;
        page(ctx, |ui| match self.game {
            false => self.files_step(ui, player, folder),
            true => list = self.game_step(ui, player),
        });
        list
    }

    fn files_step(&mut self, ui: &mut Ui, player: &Path, folder: &mut Chooser) {
        steps(ui, 0);
        heading(
            ui,
            "Where should ReRBR keep your files?",
            "Your settings, saves and replays, and what you add: cars, stages, an imported disc. They can take tens \
             of GB, so choose a drive with room.",
        );
        let offered = Chooser::offered();
        kit::panel(ui, |rows| {
            rows.full(|ui| {
                ui.add(
                    egui::Label::new(RichText::new(player.display().to_string()).font(theme::mono(12.5))).truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if offered && ui.button("Change…").clicked() {
                        folder.change(player);
                    }
                });
            });
        });
        ui.add_space(4.0);
        kit::hint(ui, if offered { "You can move them later in Settings." } else { "RERBR_HOME sets this folder." });
        actions(ui, |ui| {
            if ui.add(kit::primary_button("Continue", None)).clicked() {
                self.game = true;
            }
        });
    }

    fn game_step(&mut self, ui: &mut Ui, player: &Path) -> Option<List> {
        let mut list = None;
        let one = |source| Some(List { sources: vec![source] });
        steps(ui, 1);
        heading(
            ui,
            "Do you have Richard Burns Rally?",
            "ReRBR drives without it, with cars, stages and physics of its own. If you have the game or RallySimFans, \
             add it to drive its stages and cars too. You can also do that later in Settings.",
        );
        let busy = self.sources.busy();
        if let Some(found) = &self.found {
            kit::group_label(ui, "Found on this computer", None);
            kit::panel(ui, |rows| {
                option(rows, "Richard Burns Rally with NGP", &found.display().to_string(), |ui| {
                    if ui.add_enabled(!busy, kit::primary_button("Use this folder", None)).clicked() {
                        list = one(Source::folder(found.clone()));
                    }
                });
            });
            ui.add_space(14.0);
            kit::group_label(ui, "Or add another", None);
        }
        let sources = &mut self.sources;
        kit::panel(ui, |rows| {
            rows.disabled_if(busy, |rows| {
                let folder = "Richard Burns Rally or RallySimFans. ReRBR only reads it and never changes it.";
                option(rows, "Your game folder", folder, |ui| {
                    if let Some(source) = sources.add_folder_button(ui) {
                        list = one(source);
                    }
                });
                let disc = "An .iso of the retail DVD. What ReRBR needs is copied into your files once.";
                option(rows, "The game's DVD image", disc, |ui| sources.import_button(ui, player));
            });
        });
        ui.add_space(8.0);
        if busy {
            ui.horizontal(|ui| {
                if let Some(source) = sources.progress_ui(ui) {
                    list = one(source);
                }
            });
        }
        sources.status_ui(ui);
        if !self.error.is_empty() {
            ui.add(egui::Label::new(RichText::new(&self.error).color(WARN)).wrap());
        }
        ui.add_space(24.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new("Back")).clicked() {
                self.game = false;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = "Continue without it";
                // The primary choice is the install found, when there is one.
                let without = match self.found {
                    Some(_) => ui.add_enabled(!busy, egui::Button::new(label)),
                    None => ui.add_enabled(!busy, kit::primary_button(label, None)),
                };
                if without.clicked() {
                    list = Some(List::default());
                }
            });
        });
        list
    }
}

impl Form {
    /// The first start's step three ([`Form::picks_ui`]); what is picked downloads while the last step shows.
    pub fn pick_page(&mut self, ui: &mut Ui) {
        let done = self.picks_ui(ui, "Skip", |ui| {
            steps(ui, 2);
            heading(
                ui,
                "Pick your cars and stages",
                "ReRBR's own cars and a stage to drive them on are ticked for you. Change that as you like: you can get \
                 more, or remove them, at any time.",
            );
        });
        if done.is_some() {
            catalogue::seen(&self.here(), None);
            self.page = Page::Welcome;
        }
    }

    /// The same for a player from before there were packs, at the start until it is answered once: put off, the sidebar's
    /// notice goes on naming them. Without a list, or with nothing in it for this player, the launcher opens as always.
    pub fn news_page(&mut self, ui: &mut Ui) {
        let nothing = match &*catalogue::LIST.lock().unwrap() {
            None => false,
            Some(Err(_)) => true,
            Some(Ok(_)) => self.picked_packs.is_none(),
        };
        if nothing && self.picked_packs().is_empty() {
            catalogue::seen(&self.here(), None);
            self.page = self.first_page();
            self.offer_cars();
            return ui.ctx().request_repaint();
        }
        let done = self.picks_ui(ui, "Not now", |ui| {
            heading(
                ui,
                "New: ReRBR's own cars and stages",
                "Made for ReRBR and free to download. They are ticked for you: change that as you like, or get them later \
                 with Get more cars and Get more stages.",
            );
        });
        match done {
            Some(true) => catalogue::seen(&self.here(), None),
            Some(false) => catalogue::put_off(&self.here()),
            None => return,
        }
        self.page = self.first_page();
    }

    /// ReRBR's own cars and stages as cards under `head`, gvrc.de's cars as a list under them, and one button that starts
    /// the download of what is picked, or `skip`. Whether something was downloaded, once the player goes on.
    fn picks_ui(&mut self, ui: &mut Ui, skip: &str, head: impl FnOnce(&mut Ui)) -> Option<bool> {
        let (packs, (cars, cars_size)) = (self.picked_packs(), self.picked_cars());
        let count = packs.len() + cars.len();
        let size = cars_size.map(|cars| cars + packs.iter().map(|e| e.size).sum::<u64>());
        let (mut get, mut on, mut clear) = (false, false, false);
        kit::footer(ui, "pick footer", |ui| {
            centred(ui, PICK_WIDTH, |ui| {
                right_to_left(ui, |ui| {
                    if count == 0 {
                        on = ui.add(kit::primary_button("Continue", None)).clicked();
                    } else {
                        get = ui.add(kit::primary_button("Download and continue", None)).clicked();
                        on = ui.button(skip).on_hover_text("Go on without downloading").clicked();
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let text = match (count, size) {
                            (0, _) => "Nothing picked".to_owned(),
                            (n, Some(size)) => format!("{n} picked · {}", size_text(size)),
                            (n, None) => format!("{n} picked"),
                        };
                        ui.label(RichText::new(text).color(TEXT_2));
                        clear = count > 0 && kit::link(ui, "Clear").clicked();
                    });
                });
            });
        });
        column(ui, PICK_WIDTH, |ui| {
            head(ui);
            kit::group_label(ui, "From ReRBR", None);
            self.pick_packs_ui(ui);
            ui.add_space(12.0);
            kit::group_label(ui, "From the community", None);
            kit::hint(ui, "Cars made for Richard Burns Rally's NGP mod, from gvrc.de. They come without pictures.");
            ui.add_space(8.0);
            self.cars_body(ui);
        });
        if clear {
            self.clear_picked();
        }
        if get {
            self.get_picked();
        }
        (get || on).then_some(get)
    }

    /// The first start's last step: what is still needed to drive, then on to Drive (or Settings, to finish later).
    pub fn welcome_page(&mut self, ui: &mut Ui) {
        let issue = self.readiness();
        let ready = issue.is_none();
        let getting = self.content.busy();
        // The rows don't cover a missing program: said under them.
        let incomplete = issue.filter(|_| self.missing_programs().next().is_some());
        column(ui, WIDTH, |ui| {
            steps(ui, 3);
            let bare = self.catalog.cars.is_empty() || self.catalog.maps.is_empty();
            let (title, about) = match (ready, getting) {
                (true, _) => ("Ready to drive", "You can start now, and change any of this later in Settings."),
                (false, true) => {
                    ("Almost ready", "What you picked is downloading. You can start driving as soon as it is in.")
                }
                (false, false) if bare => (
                    "You need a car and a stage",
                    "Go back to pick some, or get them here. You can also do this later.",
                ),
                (false, false) => (
                    "Almost ready",
                    "Each row says what is missing and how to fix it. You can also finish this later in Settings.",
                ),
            };
            heading(ui, title, about);
            self.readiness_panel(ui);
            if let Some(problem) = self.ngp_problem.clone().filter(|_| self.can_download_ngp()) {
                ui.add_space(14.0);
                if kit::panel(ui, |rows| crate::physics::ngp_row(rows, &problem, true)) {
                    self.ask_download_ngp();
                }
            }
            self.ngp_download_ui(ui);
            if let Some(issue) = &incomplete {
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(format!("⚠ {}", issue.text)).color(WARN)).wrap());
            }
            actions(ui, |ui| {
                let start = |ui: &mut Ui| ui.add_enabled(ready, kit::primary_button("Start driving", None)).clicked();
                if (ready || getting) && start(ui) {
                    self.page = Page::Drive;
                }
                if !ready && ui.button("Finish later").clicked() {
                    self.page = Page::Settings;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if !getting && ui.button("Back").clicked() {
                        self.page = Page::Pick;
                    }
                });
            });
        });
    }
}

/// A page of its own over the window, in its look, with [`column`]'s content.
pub fn page(ctx: &egui::Context, content: impl FnOnce(&mut Ui)) {
    theme::apply(ctx);
    let frame = egui::Frame::new().fill(PAGE);
    ctx.root_ui(|root| _ = egui::CentralPanel::default().frame(frame).show(root, |ui| column(ui, WIDTH, content)));
}

/// `content` in a centred column at most `width` wide, scrolling.
fn column(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical().id_salt("welcome").auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(48.0);
        centred(ui, width, content);
        ui.add_space(24.0);
    });
}

/// `content` in the middle of the window, at most `width` wide.
fn centred(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    let (window, space) = (ui.ctx().content_rect(), ui.available_rect_before_wrap());
    let width = (window.width() - 96.0).min(width);
    let min = egui::pos2(window.center().x - width / 2.0, space.top());
    let rect = egui::Rect::from_min_size(min, egui::vec2(width, space.height()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), content);
}

/// The steps, the ones done ticked and step `at` lit.
fn steps(ui: &mut Ui, at: usize) {
    ui.horizontal(|ui| {
        for (i, name) in STEPS.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("—").color(TEXT_3));
            }
            let (mark, color) = match i.cmp(&at) {
                std::cmp::Ordering::Less => ("✔".to_owned(), GOOD),
                std::cmp::Ordering::Equal => ((i + 1).to_string(), TEXT),
                std::cmp::Ordering::Greater => ((i + 1).to_string(), TEXT_3),
            };
            ui.label(RichText::new(format!("{mark}  {name}")).size(12.5).family(theme::medium()).color(color));
        }
    });
    ui.add_space(20.0);
}

/// A step's title and what it is about.
pub fn heading(ui: &mut Ui, title: &str, about: &str) {
    ui.label(RichText::new(title).font(theme::title()).color(TEXT));
    ui.add_space(6.0);
    ui.add(egui::Label::new(RichText::new(about).color(TEXT_2)).wrap());
    ui.add_space(20.0);
}

/// A choice's row: what it is, a line about it, and its button on the right.
fn option(rows: &mut Rows, label: &str, about: &str, button: impl FnOnce(&mut Ui)) {
    rows.full(|ui| {
        kit::label_over(ui, label, about, TEXT_2, 170.0);
        ui.with_layout(Layout::right_to_left(Align::Center), button);
    });
}

/// The step's buttons, right-aligned under it (added right to left).
pub fn actions(ui: &mut Ui, buttons: impl FnOnce(&mut Ui)) {
    ui.add_space(24.0);
    right_to_left(ui, buttons);
}

fn right_to_left(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), content));
}
