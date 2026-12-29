//! The picker for the stages of a game the player owns: DiRT Rally's and Assetto Corsa Rally's, converted into stages of
//! their own ([`crate::content::games`]). Two places open it, the cards on the Import page and the ones in Get more
//! stages. The player chooses the game folder (nothing is searched for), the routes it holds are read, listed by place,
//! and the ones ticked are converted as one Add run, so the progress line, Cancel, the toast and Last import are the
//! Add's.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use egui::{Align, Layout, RichText};

use crate::content::games::{self, Game, Place, Previews, Route};
use crate::job::{self, Job};
use crate::kit;
use crate::theme::*;
use crate::Form;

/// What the launcher says of a game.
struct Words {
    name: &'static str,
    /// The modal's title.
    title: &'static str,
    /// The card's text, and its button's hint.
    what: &'static str,
    hint: &'static str,
    /// What to choose, for the dialog and after a folder without the game.
    folder: &'static str,
    /// Why a folder with the game gave nothing.
    none: &'static str,
    /// What converting takes, below the list.
    takes: &'static str,
    /// What a converted stage takes on disk, GB.
    gb: f64,
}

impl Game {
    fn words(self) -> Words {
        match self {
            // Its textures are 0.4 to 0.75 GB and the rest 0.1 or so (`notes/dirt-rally.md`).
            Game::DirtRally => Words {
                name: "DiRT Rally or DiRT Rally 2.0",
                title: "Add DiRT Rally stages",
                what: "Rally stages and Pikes Peak, converted from your copy of the game. Choose its folder, then the \
                       stages.",
                hint: "Choose your DiRT Rally or DiRT Rally 2.0 folder, then the stages to convert. Nothing in it is \
                       changed.",
                folder: "Your DiRT Rally or DiRT Rally 2.0 folder",
                none: "it has no rally stages or Pikes Peak sections",
                takes: "Each stage takes 0.4 to 0.9 GB and up to a minute and a half to convert, picture included.",
                gb: 0.6,
            },
            Game::AssettoCorsaRally => Words {
                name: "Assetto Corsa Rally",
                title: "Add Assetto Corsa Rally stages",
                what: "The game's stages and the stage mods made for it, converted from your copy of the game. Choose \
                       its folder, then the stages.",
                hint: "Choose your Assetto Corsa Rally folder, then the stages to convert. Nothing in it is changed.",
                folder: "Your Assetto Corsa Rally folder",
                none: "it has no stages",
                takes:
                    "Each stage takes 0.3 to 1.2 GB and up to two minutes to convert, picture included. A large one \
                        needs 14 GB of memory meanwhile.",
                gb: 0.5,
            },
        }
    }
}

/// The state of a game's picker: the folder, what it holds and what is ticked.
#[derive(Default)]
struct Picker {
    from: Option<Place>,
    scan: Option<Job<Vec<Route>>>,
    routes: Option<Vec<Route>>,
    /// Why the folder gave nothing.
    problem: Option<String>,
    /// Ticked routes, by id.
    picked: BTreeSet<String>,
    /// The stage folders already in the player's `tracks`.
    added: BTreeSet<String>,
}

/// Each game's picker, and the one that is open.
#[derive(Default)]
pub struct Pickers {
    open: Option<Game>,
    games: [Picker; Game::ALL.len()],
}

impl Pickers {
    fn of(&mut self, game: Game) -> &mut Picker {
        &mut self.games[game as usize]
    }

    /// `game`'s picker open on a fixed folder and listing for the screenshots: three routes ticked, one added.
    pub fn screenshot(&mut self, game: Game) {
        let route = |place: &str, name: &str, km: f64| Route {
            id: name.into(),
            folder: name.into(),
            title: format!("{place}, {name}"),
            place: place.into(),
            name: name.into(),
            length: Some(km * 1000.),
            long: false,
        };
        let (folder, routes) = match game {
            Game::DirtRally => (
                "DiRT Rally",
                vec![
                    route("Finland", "Ouninpohja 1, long forward", 14.1),
                    route("Finland", "Ouninpohja 1, long reverse", 14.1),
                    route("Greece", "Ghymno 1, long forward", 9.7),
                    route("Greece", "Ghymno 1, long reverse", 9.7),
                    route("Greece", "Ghymno 1, first half forward", 4.8),
                    route("USA", "Pikes Peak, section 1", 6.3),
                    route("USA", "Pikes Peak, section 2", 6.5),
                ],
            ),
            Game::AssettoCorsaRally => (
                "Assetto Corsa Rally",
                vec![
                    route("Greece", "Loutraki Full Forward", 10.1),
                    route("Greece", "Loutraki Full Reverse", 10.1),
                    route("Sweden", "Vargasen Full Forward", 18.7),
                    route("Sweden", "Vargasen Full Reverse", 18.7),
                    route("Sweden", "Vargasen Cut 3 Forward", 10.5),
                    route("Wales", "Hafren South Full Forward", 5.1),
                ],
            ),
        };
        let picked = [&routes[0], &routes[2], &routes[4]].map(|r| r.id.clone()).into();
        let added = [routes[1].folder.clone()].into();
        let folder = PathBuf::from("/home/me/.steam/steam/steamapps/common").join(folder);
        let from = Some(Place { game, folder, mods: None });
        *self.of(game) = Picker { from, routes: Some(routes), picked, added, ..Picker::default() };
        self.open = Some(game);
    }
}

/// What the player asked for in the picker's body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    Folder,
    Mods,
}

impl Picker {
    /// Reads `from` on a thread of its own, forgetting the last one's routes and ticks.
    fn read(&mut self, from: Place) {
        *self = Picker { from: Some(from.clone()), ..Picker::default() };
        self.scan = Some(Job::start(move |_, _| {
            let routes = from.game.open(&from.folder, from.mods.as_deref())?.routes()?;
            if routes.is_empty() {
                return Err(from.game.words().none.into());
            }
            Ok(routes)
        }));
    }

    /// Takes the read's result once it is there.
    fn poll(&mut self) {
        match self.scan.as_mut().and_then(Job::result) {
            Some(Ok(routes)) => self.routes = Some(routes),
            Some(Err(why)) => self.problem = Some(why),
            None => return,
        }
        self.scan = None;
    }

    /// Marks the routes whose stage is in `tracks` and unticks them.
    fn mark_added(&mut self, tracks: &std::path::Path) {
        let Some(routes) = &self.routes else { return };
        self.added = routes.iter().filter(|r| tracks.join(&r.folder).exists()).map(|r| r.folder.clone()).collect();
        let added = &self.added;
        self.picked.retain(|id| routes.iter().any(|r| r.id == *id && !added.contains(&r.folder)));
    }

    /// The folder lines, the shortcuts and the routes by place; the folder the player wants to choose.
    fn body_ui(&mut self, ui: &mut egui::Ui) -> Option<Ask> {
        let mut ask = None;
        let words = self.from.as_ref().map(|from| from.game.words())?;
        if let Some(Place { game, folder, mods }) = &self.from {
            let mut line = |text: String, link: &str, asks: Ask| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if kit::link(ui, link).clicked() {
                            ask = Some(asks);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let text = RichText::new(text).font(mono(11.5)).color(TEXT_3);
                            ui.add(egui::Label::new(text).truncate());
                        });
                    });
                });
            };
            line(folder.display().to_string(), "Change folder…", Ask::Folder);
            if *game == Game::AssettoCorsaRally {
                let own = || "with the mods installed in it".to_owned();
                line(mods.as_ref().map_or_else(own, |m| m.display().to_string()), "Add a folder of mods…", Ask::Mods);
            }
            ui.add_space(10.0);
        }
        if self.scan.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading the folder…");
            });
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return ask;
        }
        if let Some(problem) = &self.problem {
            ui.add(egui::Label::new(RichText::new(problem).color(WARN)).wrap());
            ui.add_space(4.0);
            kit::hint(ui, &format!("Choose the folder {} is installed in.", words.name));
            return ask;
        }
        let Picker { routes: Some(routes), picked, added, .. } = self else { return ask };
        ui.horizontal(|ui| {
            ui.label(RichText::new("Pick").size(12.0).family(medium()).color(TEXT_2));
            if kit::link(ui, "each stage's long route").clicked() {
                let long = routes.iter().filter(|r| r.long && !added.contains(&r.folder));
                *picked = long.map(|r| r.id.clone()).collect();
            }
            if kit::link(ui, "none").clicked() {
                picked.clear();
            }
        });
        ui.add_space(8.0);
        for (at, group) in routes.chunk_by(|a, b| a.place == b.place).enumerate() {
            let ticked = group.iter().filter(|r| picked.contains(&r.id)).count();
            let routes = if group.len() == 1 { "route" } else { "routes" };
            let mut title = format!("{}  ·  {} {routes}", group[0].place, group.len());
            if ticked > 0 {
                title.push_str(&format!("  ·  {ticked} picked"));
            }
            let header = RichText::new(title).family(medium()).color(TEXT);
            // The first place is open, to show what a row is.
            egui::CollapsingHeader::new(header).id_salt(&group[0].place).default_open(at == 0).show(ui, |ui| {
                for route in group {
                    route_row(ui, route, picked, added.contains(&route.folder));
                }
            });
        }
        ui.add_space(10.0);
        kit::hint(ui, words.takes);
        ask
    }
}

/// A route's row: a tick, its name below its place, and its length (or "Added").
fn route_row(ui: &mut egui::Ui, route: &Route, picked: &mut BTreeSet<String>, added: bool) {
    ui.horizontal(|ui| {
        let mut on = added || picked.contains(&route.id);
        if ui.add_enabled(!added, egui::Checkbox::new(&mut on, &route.name)).changed() {
            if on {
                picked.insert(route.id.clone());
            } else {
                picked.remove(&route.id);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if added {
                ui.label(RichText::new("Added").size(12.0).color(GOOD));
            } else if let Some(length) = route.length {
                ui.label(RichText::new(format!("{:.1} km", length / 1000.0)).size(12.0).color(TEXT_3));
            }
        });
    });
}

impl Form {
    /// Opens `game`'s picker, asking for the game folder first when none was chosen; false when that was cancelled.
    pub fn open_game(&mut self, game: Game) -> bool {
        if self.games.of(game).from.is_none() && !self.choose_game_folder(game, Ask::Folder) {
            return false;
        }
        let tracks = self.here().join(rbr_btb::player::TRACKS);
        self.games.of(game).mark_added(&tracks);
        self.games.open = Some(game);
        true
    }

    /// Asks for `game`'s folder, or for one with mods of it, and reads it; false when the dialog was cancelled.
    fn choose_game_folder(&mut self, game: Game, ask: Ask) -> bool {
        let title = match ask {
            Ask::Folder => game.words().folder,
            Ask::Mods => "A folder with stage mods, unpacked",
        };
        let Some(chosen) = job::pick_folder(title).map(PathBuf::from) else { return false };
        let picker = self.games.of(game);
        let from = match (ask, picker.from.take()) {
            (Ask::Mods, Some(from)) => Place { mods: Some(chosen), ..from },
            (_, from) => Place { game, folder: chosen, mods: from.and_then(|from| from.mods) },
        };
        picker.read(from);
        true
    }

    /// The cards that open the pickers, on the Import page and in Get more stages; the game whose button was pressed.
    pub fn game_cards_ui(&self, ui: &mut egui::Ui) -> Option<Game> {
        let mut open = None;
        kit::panel(ui, |rows| {
            for game in Game::ALL {
                let words = game.words();
                rows.full(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let chosen = self.games.games[game as usize].from.is_some();
                        let label = if chosen { "Choose stages…" } else { "Choose folder…" };
                        let button = ui.add_enabled(self.child.is_none(), egui::Button::new(label));
                        if button.on_hover_text(words.hint).on_disabled_hover_text("Close the drive first").clicked() {
                            open = Some(game);
                        }
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(words.name).family(medium()).color(TEXT));
                                ui.label(RichText::new("your own install").font(mono(11.5)).color(TEXT_3));
                            });
                            ui.add(egui::Label::new(RichText::new(words.what).size(12.0).color(TEXT_2)).wrap());
                            ui.add_space(10.0);
                        });
                    });
                });
            }
        });
        open
    }

    /// The open picker.
    pub fn game_modal(&mut self, ctx: &egui::Context) {
        let Some(game) = self.games.open else { return };
        let words = game.words();
        let busy = self.content.busy() || self.child.is_some();
        let picker = self.games.of(game);
        picker.poll();
        let count = picker.picked.len();
        let (mut add, mut cancel, mut ask) = (false, false, None);
        let result = kit::modal(
            ctx,
            "game stages",
            words.title,
            Some("Converted from your own install, which isn't changed."),
            |ui| ask = picker.body_ui(ui),
            |ui| {
                let label = match count {
                    0 => "Add stages".to_owned(),
                    1 => "Add 1 stage".to_owned(),
                    n => format!("Add {n} stages"),
                };
                add = ui.add_enabled(count > 0 && !busy, kit::primary_button(&label, None)).clicked();
                cancel = ui.button("Cancel").clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| match (busy, count) {
                    (true, _) => _ = ui.label(RichText::new("Wait for the other add to finish").color(WARN)),
                    (_, 0) => {}
                    (_, n) => _ = ui.label(RichText::new(format!("About {:.1} GB", n as f64 * words.gb)).color(TEXT_2)),
                });
            },
        );
        if let Some(ask) = ask {
            self.choose_game_folder(game, ask);
        }
        if add {
            self.games.open = None;
            self.add_game_stages(game);
        } else if cancel || result.closed() {
            self.games.open = None;
        }
    }

    /// Converts the ticked routes as the Add's run.
    fn add_game_stages(&mut self, game: Game) {
        let picker = self.games.of(game);
        let (Some(from), Some(routes)) = (picker.from.clone(), &picker.routes) else { return };
        let picks: Vec<Route> = routes.iter().filter(|r| picker.picked.contains(&r.id)).cloned().collect();
        picker.picked.clear();
        let home = self.here();
        let previews = self.stage_previews();
        self.start_run(move |report, cancel| games::add(&home, &from, &picks, previews.as_ref(), report, cancel));
    }

    /// What makes each stage's picture: the viewer beside the launcher, with the game folders it drives with. None when
    /// there is no viewer (the stage's card then shows its driveline).
    fn stage_previews(&self) -> Option<Previews> {
        let viewer = self.paths.viewer.clone();
        viewer.is_file().then(|| Previews { viewer, maps: self.paths.data.join("Maps"), env: self.child_env() })
    }
}
