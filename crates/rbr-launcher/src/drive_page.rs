//! The Drive page: the quick race's car and stage, conditions, race options, the previews and Start.

use egui::{Align, Color32, ComboBox, CornerRadius, Frame, Key, Layout, Margin, RichText, Sense, Stroke, Ui};
use rbr_gameplay::race_options::{DamageLevel, Skill};
use rbr_gameplay::weather::{self, Preset, Weather};
use rbr_input::shifter::{CarBox, Engagement, Shifting};
use rbr_render::glass::model::Switch;

use crate::browser::{self, STAR};
use crate::car_browser::{self, Target};
use crate::catalog::{self, TyreChoice};
use crate::ghosts::{self, GhostChoice};
use crate::kit::{self, Rows};
use crate::pages::{combo, Choice, Issue};
use crate::physics::{self, PhysicsProfile};
use crate::responsive;
use crate::settings::{Clouds, Fog, Rain, TyreSet, TyreStart, CLOUDS, FOGS, RAINS, SEQUENTIAL};
use crate::stage_browser::{self, Action, StageRow};
use crate::theme::{self, ERROR, LINE, PANEL, TEXT, TEXT_2, TEXT_3, TEXT_LABEL, WARN};
use crate::time_of_day::{self, StartTime};
use crate::Form;

/// The gap between a page's columns.
/// A dropdown's width in a row of a column.
pub(crate) const DROPDOWN: f32 = 170.0;

/// The Sky look's dropdown: its names are short, so it is narrower than [`DROPDOWN`], leaving room for
/// Adjust… beside it.
const SKY_DROPDOWN: f32 = 120.0;

/// The Weather combo's choice: a game preset, or one season row of the map (its section).
#[derive(Debug, Clone, PartialEq, Eq)]
enum WeatherSel {
    Preset(Preset),
    Row(String),
}

/// A Custom weather look: our clouds, rain or snow and fog, and the road's wetness (0 dry, 1 damp, 2 wet).
#[derive(Clone, Copy)]
struct Look {
    name: &'static str,
    /// The name on a snow stage, where it snows.
    snowy: &'static str,
    clouds: Clouds,
    rain: Rain,
    fog: Fog,
    wetness: u32,
}

const fn look(names: [&'static str; 2], clouds: Clouds, rain: Rain, fog: Fog, wetness: u32) -> Look {
    Look { name: names[0], snowy: names[1], clouds, rain, fog, wetness }
}

impl Look {
    fn name(self, snowy: bool) -> &'static str {
        if snowy {
            self.snowy
        } else {
            self.name
        }
    }
}

/// The Custom weather's looks, the third (Fair, [`Form::apply_look`]) the one Custom starts on.
fn looks(snowy: bool) -> [Look; 8] {
    let light_fog = if snowy { Fog::Light } else { Fog::Off };
    [
        look(["Sunny"; 2], Clouds::Clear, Rain::None, Fog::Off, 0),
        look(["Mackerel sky"; 2], Clouds::Dimpled, Rain::None, Fog::Off, 0),
        look(["Fair"; 2], Clouds::Partly, Rain::None, Fog::Off, 0),
        look(["Cloudy"; 2], Clouds::Broken, Rain::None, Fog::Off, 0),
        look(["Overcast"; 2], Clouds::Heavy, Rain::None, Fog::Off, 0),
        look(["Drizzle", "Flurries"], Clouds::Heavy, Rain::Light, light_fog, 1),
        look(["Rain", "Snow"], Clouds::Heavy, Rain::Heavy, Fog::Off, 2),
        look(["Foggy"; 2], Clouds::Broken, Rain::None, Fog::Heavy, 1),
    ]
}

impl Form {
    /// Sets the Custom weather to `look` (the Stage weather's choice is kept for going back to it).
    fn apply_look(&mut self, look: Look) {
        self.custom.clouds = Some(look.clouds);
        self.custom.precipitation = Some(look.rain);
        self.custom.fog = Some(look.fog);
        self.custom.wetness = Some(look.wetness);
    }

    /// The Custom look the clouds, rain, fog and wetness make, `None` for an own mix.
    fn look(&self) -> Option<&'static str> {
        let now = (self.custom.clouds, self.custom.precipitation, self.custom.fog, self.custom.wetness);
        let snowy = self.snowy();
        let look =
            looks(snowy).into_iter().find(|l| now == (Some(l.clouds), Some(l.rain), Some(l.fog), Some(l.wetness)));
        look.map(|l| l.name(snowy))
    }

    /// Whether what falls is snow: a snow stage's (the viewer's emitter, `Rain::chosen`).
    fn snowy(&self) -> bool {
        self.catalog.maps.get(self.map).is_some_and(|m| m.surface() == 2)
    }

    /// For the screenshots: the Custom weather on the Rain look at the default time of day, and with `adjust` its controls open on an own mix.
    pub(crate) fn screenshot_custom_weather(&mut self, adjust: bool) {
        self.apply_look(looks(self.snowy())[6]);
        self.custom.start_time = StartTime::default();
        self.weather_adjust = adjust;
        if adjust {
            self.custom.precipitation = Some(Rain::Light);
        }
    }
}

/// A row of a panel with a hover text on its label.
pub(crate) fn labelled<R>(rows: &mut Rows, label: &str, tip: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    rows.full(|ui| {
        ui.label(RichText::new(label).color(TEXT_LABEL)).on_hover_text(tip);
        ui.with_layout(Layout::right_to_left(Align::Center), control).inner
    })
}

/// The text under a card's picture.
#[derive(Default)]
pub(crate) struct CardText {
    pub meta: String,
    pub notes: Vec<(String, Color32)>,
}

/// A card: the picture (given its width), then the name and a line of facts under a divider; whether it was clicked.
pub(crate) fn card(
    ui: &mut Ui,
    favourite: bool,
    name: &str,
    picture: impl FnOnce(&mut Ui, f32, CornerRadius) -> CardText,
) -> bool {
    let shown = Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(10).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width();
        ui.set_width(width);
        let text = picture(ui, width, CornerRadius { nw: 9, ne: 9, sw: 0, se: 0 });
        let top = ui.available_rect_before_wrap().top();
        ui.painter().hline(ui.max_rect().x_range(), top, Stroke::new(1.0, LINE));
        Frame::new().inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
            ui.set_width(width - 28.0);
            ui.spacing_mut().item_spacing.y = 3.0;
            let mut job = egui::text::LayoutJob::default();
            let font = egui::FontSelection::FontId(egui::FontId::new(15.0, theme::semibold()));
            if favourite {
                RichText::new("★ ").color(STAR).append_to(&mut job, ui.style(), font.clone(), Align::Min);
            }
            RichText::new(name).color(TEXT).append_to(&mut job, ui.style(), font, Align::Min);
            ui.add(egui::Label::new(job).truncate());
            ui.add(egui::Label::new(RichText::new(&text.meta).size(12.5).color(TEXT_2)).truncate());
            for (note, colour) in &text.notes {
                ui.add(egui::Label::new(RichText::new(note).size(12.0).color(*colour)).wrap());
            }
        });
    });
    let id = ui.scope_id().with(("card", name));
    ui.interact(shown.response.rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// What the footer shows left of the actions.
pub(crate) struct Summary {
    pub title: String,
    pub sub: String,
    /// Why there is nothing to drive, in place of `sub`.
    pub problem: Option<String>,
    /// The title's hover text.
    pub hover: Option<String>,
}

impl Form {
    /// The pinned footer of Rally, Circuit and School: the summary, what blocks the action with its fix, the
    /// experimental note, and the primary action (with a key `hint`: Enter too, and Stop while the viewer runs). True when the action was asked for.
    pub(crate) fn launch_footer(
        &mut self,
        ui: &mut Ui,
        id: &str,
        summary: Summary,
        blocker: Option<Issue>,
        label: &str,
        hint: Option<&str>,
    ) -> bool {
        let mut pressed = false;
        // The physics it runs on is said here, where a drive starts.
        let sub = match summary.sub.as_str() {
            "" => String::new(),
            sub => format!("{sub} · {}", self.drive_physics().label()),
        };
        kit::footer(ui, id, |ui| {
            // What blocks the action, with its fix; the last event (`status`) is on the sidebar's status line.
            if let Some(issue) = blocker.as_ref().filter(|_| self.child.is_none() || hint.is_none()) {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(WARN, &issue.text);
                    if let Some(fix) = issue.fix {
                        if ui.button(fix.label()).clicked() {
                            self.apply(fix);
                        }
                    }
                });
                ui.add_space(8.0);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = ui.add_enabled(blocker.is_none(), kit::primary_button(label, hint));
                let button = if hint.is_some() { button.on_hover_text("Enter starts too") } else { button };
                // Enter on a focused control presses it instead.
                let enter =
                    hint.is_some() && ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(Key::Enter));
                pressed = blocker.is_none() && (button.clicked() || enter);
                let stop = egui::Button::new(RichText::new("Stop").size(14.0)).min_size(egui::vec2(80.0, 38.0));
                if hint.is_some() && self.child.is_some() && ui.add(stop).clicked() {
                    // Our own child: the viewer, which ends its stepping process with it.
                    if let Some(child) = &mut self.child {
                        let _ = child.kill();
                    }
                    self.crash.stopped = true;
                }
                ui.add_space(12.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let title = ui.add(
                            egui::Label::new(RichText::new(&summary.title).family(theme::medium()).color(TEXT))
                                .truncate(),
                        );
                        if let Some(hover) = &summary.hover {
                            title.on_hover_text(hover);
                        }
                        let (text, color) = match &summary.problem {
                            Some(problem) => (problem, WARN),
                            None => (&sub, TEXT_2),
                        };
                        ui.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).truncate());
                    });
                });
            });
        });
        pressed
    }

    /// A page's body of `n` columns, each given its rect.
    pub(crate) fn browser_frame(&mut self, ui: &mut Ui, page: fn(&mut Form, &mut Ui)) {
        // The browsers keep the narrower padding of the pages not yet restyled.
        ui.add_space(14.0);
        Frame::new().inner_margin(Margin { left: 14, right: 4, top: 0, bottom: 8 }).show(ui, |ui| page(self, ui));
    }

    /// The Rally page: the car, the stage and the conditions in three columns, Start pinned below.
    pub fn drive_page(&mut self, ui: &mut Ui) {
        if self.stage_browser.open && self.stage_browser.target == Target::Drive {
            return self.browser_frame(ui, Form::stage_browser_page);
        }
        if self.car_browser.open && self.car_browser.target == Target::Drive {
            return self.browser_frame(ui, Form::car_browser_page);
        }
        kit::page_header(ui, "Rally", Some("Drive one stage in any car."), |_| {});
        let summary = self.rally_summary();
        let blocker = self.blocker();
        if self.launch_footer(ui, "rally footer", summary, blocker, "Start", Some("↵")) {
            self.start();
        }
        kit::body(ui, |ui| {
            responsive::flow(ui, "rally", responsive::COLUMN, 3, |ui, group| match group {
                0 => {
                    self.car_column(ui, Target::Drive);
                    self.car_rows(ui);
                }
                1 => self.stage_column(ui),
                _ => self.conditions_column(ui, "Stage's own", false),
            });
        });
    }

    /// The summary of the drive: car and stage, then the stage's facts and the conditions.
    fn rally_summary(&self) -> Summary {
        let Some(map) = self.catalog.maps.get(self.map) else {
            return Summary { title: "No stage yet".into(), sub: String::new(), problem: None, hover: None };
        };
        let car = self.car_browser.row(self.car).map(|r| r.title.clone());
        let title = match car {
            Some(car) => format!("{car} · {}", map.name()),
            None => map.name().to_owned(),
        };
        match self.selection() {
            Ok((stage, weather)) => {
                let mut parts = Vec::new();
                if map.free_roam() {
                    parts.push("Free roam".to_owned());
                } else if let Some(row) = self.stage_browser.row(self.map) {
                    parts.extend(row.km.map(|km| format!("{km:.1} km")));
                    parts.push(stage_browser::SURFACES[row.surface as usize].to_owned());
                }
                parts.push(self.conditions_summary(&weather));
                Summary { title, sub: parts.join(" · "), problem: None, hover: Some(stage.name.clone()) }
            }
            Err(reason) => Summary { title, sub: String::new(), problem: Some(reason), hover: None },
        }
    }

    /// The conditions in a few words: the weather, the time of day when it is ours, the road.
    pub(crate) fn conditions_summary(&self, weather: &Weather) -> String {
        let wear = catalog::WEARS[weather.wear.min(2) as usize];
        let mut parts = vec![self.weather_name()];
        if self.custom.on() {
            parts.push(self.custom.start_time.label().to_owned());
        }
        parts.push(weather.mat_words().1.to_owned());
        parts.push(format!("{wear} wear"));
        parts.join(" · ")
    }

    /// The Car column: its card, the favourites and, with the H-shifter, the gearbox.
    pub(crate) fn car_column(&mut self, ui: &mut Ui, target: Target) {
        kit::group_label(ui, "Car", None);
        if self.catalog.cars.is_empty() {
            ui.colored_label(WARN, "No cars yet: add some on Library > Cars with Get more cars…");
            return;
        }
        let Some(selected) = self.car_browser.row(self.car) else { return };
        let (title, detail) = (selected.title.clone(), selected.detail());
        let favourite = self.favourite_cars.contains(&selected.name);
        let root = self.game_root();
        let open = card(ui, favourite, &title, |ui, width, radius| {
            let car = &self.catalog.cars[self.car];
            let error = self.previews.car_picture(ui, car, self.skins.choice(car), &root, width, radius);
            let mut notes = Vec::new();
            notes.extend(error.map(|e| (format!("No car model: {e}"), ERROR)));
            if let Some(stand_in) = car.model.as_ref().ok().and_then(|m| m.fallback.as_ref()) {
                notes.push((format!("Stand-in model: {stand_in}"), TEXT_3));
            }
            CardText { meta: detail, notes }
        });
        if open {
            self.car_browser.open_on(target, self.car, &self.favourite_cars, None);
        }
        let suggested = self.car().is_some_and(|car| self.drive_physics().suggests_ours(car));
        if suggested && physics::suggestion(ui) {
            // The choice is the player's from here on, over a `--physics` session.
            (self.physics, self.session_physics) = (PhysicsProfile::Physical, None);
        }
    }

    /// The Circuit page restores the Rally map between frames, including while editing a setup.
    pub(crate) fn setup_map(&self) -> Option<&catalog::Map> {
        use crate::pages::Page;
        if self.page == Page::Setup && self.setup_from == Page::Circuit {
            self.circuit.session.map.and_then(|number| self.catalog.map(number))
        } else {
            self.catalog.maps.get(self.map)
        }
    }

    /// Mixed stages have one declared surface. The player can take the gravel car onto a
    /// tarmac stage without changing the map's materials, weather or championship setup.
    pub(crate) fn car_surface(&self) -> u32 {
        self.setup_map().map_or(0, |map| self.car_surface_for(map))
    }

    pub(crate) fn car_surface_for(&self, map: &catalog::Map) -> u32 {
        use crate::pages::Page;
        let page = if self.page == Page::Setup { self.setup_from } else { self.page };
        if matches!(page, Page::Drive | Page::Circuit | Page::Cars)
            && map.surface() == 1
            && self.road.gravel_maps.contains(&map.number)
        {
            0
        } else {
            map.surface()
        }
    }

    fn car_surface_row(&mut self, rows: &mut Rows) {
        let Some(map) = self.catalog.maps.get(self.map).filter(|m| m.surface() == 1) else { return };
        let mut gravel = self.road.gravel_maps.contains(&map.number);
        let tip = "Shared by NGP and Physical on this stage. Changes the car’s brakes, suspension and Auto tyres. \
                   Gravel is useful on mixed roads. A tyre picked by hand stays selected.";
        let changed = labelled(rows, "Car spec", tip, |ui| {
            kit::segmented(ui, "car surface", &mut gravel, &[(false, "Tarmac"), (true, "Gravel")]).changed()
        });
        if changed {
            self.road.gravel_maps.retain(|&id| id != map.number);
            if gravel {
                self.road.gravel_maps.push(map.number);
            }
        }
    }

    /// The gearbox and setup rows of the car.
    pub(crate) fn car_rows(&mut self, ui: &mut Ui) {
        if self.car().is_none() {
            return;
        }
        let mut edit = false;
        kit::panel(ui, |rows| {
            if self.bindings.shifting == Shifting::Realistic {
                self.gearbox_row(rows);
            }
            self.car_surface_row(rows);
            self.select_setup();
            let tip =
                "Remembered separately for each car, spec and physics model. Each physics model has its own setups.";
            labelled(rows, "Setup", tip, |ui| {
                let width = (ui.available_width() - 60.0).clamp(120.0, 230.0);
                ui.allocate_ui_with_layout(egui::vec2(width, 26.0), Layout::left_to_right(Align::Center), |ui| {
                    edit = self.setup.choice_ui(ui, width);
                });
            });
        });
        if edit {
            self.open_setup();
        }
    }

    /// Realistic shifting's gearbox of the car: its spec's where that states one, else the player's, kept for the car.
    fn gearbox_row(&mut self, rows: &mut Rows) {
        let Some((car, stated)) = self.car().map(|c| (c.name.clone(), c.gearbox)) else { return };
        if let Some(gearbox) = stated {
            labelled(rows, "Gearbox", "The gearbox this car has, from its specification", |ui| {
                ui.label(gearbox_label(gearbox))
            });
            return;
        }
        let tip = "This car does not say its gearbox: pick it here, kept for this car. Sequential: gear up and gear \
                   down. H-pattern: the lever, with the clutch or matched revs; dog gears go in without the clutch \
                   within a wider range of revs than synchro ones";
        let mut gearbox = self.gearboxes.of(&car);
        labelled(rows, "Gearbox", tip, |ui| {
            _ = combo(ui, "gearbox", DROPDOWN, &mut gearbox, &GEARBOXES, |g| match g {
                SEQUENTIAL => "Not known: sequential",
                g => gearbox_label(g),
            })
        });
        if gearbox != self.gearboxes.of(&car) {
            self.gearboxes.set(&car, gearbox);
        }
    }

    /// The Stage column: its card, the favourites, and the race's ghost and damage.
    fn stage_column(&mut self, ui: &mut Ui) {
        kit::group_label(ui, "Stage", None);
        let Some(selected) = self.stage_browser.row(self.map) else { return };
        let (name, favourite) = (selected.name.clone(), self.favourite_maps.contains(&selected.number));
        let open = card(ui, favourite, &name, |ui, width, radius| {
            let map = &self.catalog.maps[self.map];
            match self.previews.stage_picture(ui, map, width, radius) {
                Some((meta, problem)) => CardText {
                    meta: if map.free_roam() { "No timer or pace notes. Drive anywhere.".into() } else { meta },
                    notes: problem.map(|p| (format!("Cannot load: {p}"), ERROR)).into_iter().collect(),
                },
                None => CardText::default(),
            }
        });
        if open {
            self.stage_browser.open_on(self.map, &self.favourite_maps, None);
        }
        let free_roam = self.catalog.maps[self.map].free_roam();
        if !free_roam {
            if let Some(best) = self.best_line(ui.ctx()) {
                kit::hint(ui, &best);
            }
        }
        kit::group_label(ui, if free_roam { "Free roam" } else { "Race" }, None);
        kit::panel(ui, |rows| {
            if !free_roam {
                self.ghost_row(rows);
            }
            self.damage_rows(rows);
        });
    }

    /// The Conditions column: the weather and the time of day, then Road and tyres. `fold` folds Road and tyres
    /// into one row (the Circuit page).
    pub(crate) fn conditions_column(&mut self, ui: &mut Ui, own: &str, fold: bool) {
        kit::group_label(ui, "Conditions", None);
        if self.catalog.maps.get(self.map).is_none() {
            ui.colored_label(WARN, "No stage yet: add one on Library > Stages");
            return;
        }
        kit::panel(ui, |rows| {
            self.conditions_rows(rows, own);
            if fold {
                self.folded_road_rows(rows);
            }
        });
        if !fold {
            kit::group_label(ui, "Road and tyres", None);
            kit::panel(ui, |rows| self.road_rows(rows));
        }
    }

    /// Road and tyres as one row that opens the real controls (the Circuit page).
    fn folded_road_rows(&mut self, rows: &mut Rows) {
        let summary = match self.selection() {
            Ok((_, weather)) => {
                let wear = catalog::WEARS[weather.wear.min(2) as usize];
                let tyre = match self.road.tyre {
                    TyreChoice::Auto => "Auto",
                    TyreChoice::Fixed(t) => self.drive_physics().tyre_label(t),
                };
                let tyre = match self.drive_physics().tyres() {
                    TyreSet::Pro => tyre.to_owned(),
                    TyreSet::Classic => format!("Classic · {tyre}"),
                };
                sentence(&format!("{} · {} · {tyre}", weather.mat_words().1, sentence(wear)))
            }
            Err(_) => String::new(),
        };
        let open = self.circuit.road_open;
        let arrow = if open { "▼" } else { "▶" };
        let clicked = rows.full(|ui| {
            let label =
                ui.add(egui::Label::new(RichText::new("Road and tyres").color(TEXT_LABEL)).sense(Sense::click()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let arrow =
                    ui.add(egui::Label::new(RichText::new(arrow).size(10.0).color(TEXT_3)).sense(Sense::click()));
                let text = ui.add(egui::Label::new(RichText::new(&summary).color(TEXT_2)).sense(Sense::click()));
                label.clicked() || arrow.clicked() || text.clicked()
            })
            .inner
        });
        if clicked {
            self.circuit.road_open = !open;
        }
        if open {
            self.road_rows(rows);
        }
    }

    /// The weather and the time of day.
    fn conditions_rows(&mut self, rows: &mut Rows, own: &str) {
        // A saved ghost brings its own weather (`E18_ConnGhostMemory::Dispatch`): the wetness and the wear
        // follow it, while the time of day and our sky stay editable.
        let ghost = self.ghost_weather();
        let tip = "Stage weather: the game's presets (good, bad, or random as the game draws it from the stage's \
                   season), or one of the stage's own season rows, exactly as authored. Custom: our sky over the \
                   stage's good weather, from a few looks or set by hand (needs the Sky and Clouds additions)";
        let mut custom = self.custom.clouds.is_some();
        labelled(rows, "Weather", tip, |ui| {
            _ = kit::segmented(ui, "weather mode", &mut custom, &[(false, own), (true, "Custom")])
        });
        if custom != self.custom.clouds.is_some() {
            // Custom's other choices stay for going back to it (the Stage weather does not read them).
            if custom {
                self.apply_look(looks(self.snowy())[2]);
            } else {
                self.custom.clouds = None;
            }
        }

        if custom {
            let base = weather::name(self.custom_base());
            let tip = format!(
                "Sets the clouds, the rain or snow, the fog and the road's wetness, over the stage's {base} weather: \
                 its baked light and road; the bad weather's on a damp or wet road"
            );
            let snowy = self.snowy();
            let selected = self.look();
            labelled(rows, "Sky", &tip, |ui| {
                let mut picked = None;
                ComboBox::from_id_salt("sky look")
                    .width(SKY_DROPDOWN)
                    .selected_text(selected.unwrap_or("Own mix"))
                    .show_ui(ui, |ui| {
                        for look in looks(snowy) {
                            let name = look.name(snowy);
                            if ui.selectable_label(selected == Some(name), name).clicked() {
                                picked = Some(look);
                            }
                        }
                    });
                ui.toggle_value(&mut self.weather_adjust, "Adjust…");
                if let Some(look) = picked {
                    self.apply_look(look);
                }
            });
            rows.hint(&format!("over the stage's {base} weather"));
            if self.weather_adjust {
                labelled(rows, "Clouds", "", |ui| {
                    combo(ui, "clouds", DROPDOWN, &mut self.custom.clouds, &CLOUDS.map(Some), |clouds| {
                        clouds.map_or("Clear", Clouds::label)
                    });
                });
                let (falls, tip) = if snowy {
                    ("Snow", "What falls and is heard")
                } else {
                    ("Rain", "What falls and is heard; snow on a snow stage")
                };
                labelled(rows, falls, tip, |ui| {
                    combo(ui, "precipitation", DROPDOWN, &mut self.custom.precipitation, &RAINS.map(Some), |rain| {
                        rain.unwrap_or(Rain::None).label()
                    });
                });
                let tip = "Ours, over any weather (needs the Sky addition in Graphics), not the game's: off, light, \
                           moderate or heavy";
                labelled(rows, "Fog", tip, |ui| {
                    combo(ui, "fog", DROPDOWN, &mut self.custom.fog, &FOGS.map(Some), |fog| {
                        fog.unwrap_or(Fog::Off).label()
                    });
                });
            }
        } else {
            labelled(rows, "Stage weather", "", |ui| {
                if let Some((_, weather)) = &ghost {
                    ui.label(format!("from the ghost: {}", weather_label(weather)));
                    return;
                }
                let map = &self.catalog.maps[self.map];
                let season = map.season(&self.season);
                let season_rows = catalog::environment_rows(&season, map.number);
                let mut selected = match self.weather_row.clone() {
                    Some(section) if season_rows.iter().any(|(_, s, _)| s == &section) => WeatherSel::Row(section),
                    _ => WeatherSel::Preset(self.options.weather),
                };
                let selected_text = match &selected {
                    WeatherSel::Preset(preset) => weather::name(*preset).to_owned(),
                    WeatherSel::Row(section) => season_rows
                        .iter()
                        .find(|(_, s, _)| s == section)
                        .map(|(_, _, label)| label.clone())
                        .unwrap_or_else(|| weather::name(self.options.weather).to_owned()),
                };
                ComboBox::from_id_salt("weather").width(DROPDOWN).selected_text(selected_text).show_ui(ui, |ui| {
                    for preset in [Preset::Good, Preset::Random, Preset::Bad] {
                        ui.selectable_value(&mut selected, WeatherSel::Preset(preset), weather::name(preset));
                    }
                    for (_, section, label) in &season_rows {
                        ui.selectable_value(&mut selected, WeatherSel::Row(section.clone()), label);
                    }
                });
                match selected {
                    WeatherSel::Preset(preset) => {
                        self.options.weather = preset;
                        self.weather_row = None;
                    }
                    WeatherSel::Row(section) => self.weather_row = Some(section),
                }
            });
        }

        // The physical car's air: the stage's own estimate, or one set by hand.
        if self.drive_physics().is_physical() {
            if let Ok((_, weather)) = self.selection() {
                let stage = self.drive_temperatures(&weather, None);
                let tip = "The air at the tyres, brakes and radiator. Auto: the stage's own, by its place, season, \
                           hour and clouds. The sun heats the road over it";
                labelled(rows, "Air temperature", tip, |ui| {
                    combo(ui, "air", DROPDOWN, &mut self.road.air, &AIRS, |air| match (air, stage) {
                        (Some(air), _) => format!("{air} °C"),
                        (None, Some([air, _])) => format!("Auto — {air} °C"),
                        (None, None) => "Auto".to_owned(),
                    });
                });
                if let Some([_, road]) = self.drive_temperatures(&weather, self.road.air) {
                    rows.hint(&format!("Road {road} °C"));
                }
            }
        }

        if custom {
            let tip = "Ours: relights the stage at a moment of its rally's day, solved from where the sun stands on \
                       that date: the sun, its light and shadows, and dusk and night lit by the car's lamps. As baked \
                       is the sun the stage's light was baked with";
            labelled(rows, "Time of day", tip, |ui| _ = self.time_of_day_box(ui).on_hover_text(tip));
            let site = time_of_day::site(&self.catalog.maps[self.map]);
            let start = self.custom.start_time.minutes(site);
            rows.full(|ui| {
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    time_of_day::sun_arc(ui, ui.available_width(), site, start);
                    ui.add_space(8.0);
                });
            });
        }
    }

    /// The road, the tyre with its warmers, and the wipers.
    fn road_rows(&mut self, rows: &mut Rows) {
        // The Stage weather's wetness is the variant's: not shown.
        let ghost = self.ghost_weather();
        let tip = "The road's wetness over the weather's: its grip, the viewer's road, the auto tyre and \
                   rbr-standalone follow it";
        if let Some((_, weather)) = &ghost {
            labelled(rows, "Wetness", tip, |ui| {
                _ = ui.label(format!("following the ghost: {}", weather.mat_words().1))
            });
        } else if self.custom.on() {
            let mut wetness = self.custom.wetness.unwrap_or(0).min(2);
            labelled(rows, "Wetness", tip, |ui| {
                kit::segmented(ui, "wetness", &mut wetness, &[(0, "Dry"), (1, "Damp"), (2, "Wet")]);
            });
            self.custom.wetness = Some(wetness);
        }

        // The wears the stage really has (`stage_wear`); none when they are all alike. Drawn is the random weather's.
        let wear_tip = "The road surface: new, normal or worn (the stage's grip table and textures). Drawn: the \
                        random weather's, normal or worn as the game draws it";
        if let Some((_, weather)) = &ghost {
            labelled(rows, "Wear", wear_tip, |ui| {
                _ = ui.label(format!("following the ghost: {}", weather.mat_words().0))
            });
        } else if let Ok((stage, weather)) = self.selection() {
            let offered = self.stage_wears(&stage.name);
            if !offered.is_empty() {
                let drawn = !self.custom.on() && self.weather_row.is_none() && self.options.weather == Preset::Random;
                let names = catalog::WEARS.map(sentence);
                let options: Vec<(Option<u32>, &str)> = drawn
                    .then_some((None, "Drawn"))
                    .into_iter()
                    .chain(offered.iter().map(|&w| (Some(w), names[w as usize].as_str())))
                    .collect();
                // An unoffered choice shows what runs: the draw, else the weather's wear.
                let shown = self.road.wear.filter(|w| offered.contains(w)).or((!drawn).then_some(weather.wear));
                let mut wear = shown;
                labelled(rows, "Wear", wear_tip, |ui| _ = kit::segmented(ui, "wear", &mut wear, &options));
                if wear != shown {
                    self.road.wear = wear;
                }
            }
        }

        if self.drive_physics().is_physical() {
            let sets = TyreSet::ALL.iter().map(|&set| (set, set.label())).collect::<Vec<_>>();
            if let Some(car) = self.catalog.cars.get(self.car) {
                let mut set = self.car_tyres.of(car);
                labelled(rows, "Tyre set", TYRE_SET_HELP, |ui| _ = kit::segmented(ui, "tyre set", &mut set, &sets));
                self.car_tyres.pick(car, set);
            }
        }
        let default_tyre = self.selection().ok().and_then(|(_, weather)| self.tyre_id(&weather).ok());
        // The tyres the drive's physics has (`PhysicsProfile::tyre_kind`): the physical car those of its set.
        let physics = self.drive_physics();
        let offered = |tyre: &TyreChoice| !matches!(tyre, TyreChoice::Fixed(kind) if physics.tyre_kind(*kind) != *kind);
        let tyres: Vec<TyreChoice> = TYRES.into_iter().filter(offered).collect();
        let tip = if physics == PhysicsProfile::PhysicalClassic {
            "Auto picks by the surface and the road's wetness. The tarmac and gravel tyres work at 35 to 80 °C"
        } else if physics.is_physical() {
            "Auto picks by the surface, the road's wetness and the temperatures. Tarmac soft works at 20 to 60 °C: \
             cool roads and tyres that start cold. Tarmac medium works at 50 to 90 °C: hot roads, long stages and \
             preheated tyres; the soft one overheats there"
        } else {
            "Auto follows the car spec and road wetness"
        };
        labelled(rows, "Tyres", tip, |ui| {
            combo(ui, "tyre", DROPDOWN, &mut self.road.tyre, &tyres, |tyre| match tyre {
                TyreChoice::Auto => default_tyre
                    .map_or_else(|| "Auto".to_owned(), |tyre| format!("Auto — {}", physics.tyre_label(tyre))),
                TyreChoice::Fixed(fixed) => physics.tyre_label(fixed).to_owned(),
            });
        });
        // The physical car's tyres that have a temperature: all but the snow tyre.
        let has_heat = |tyre| rerbr_tyre_model::catalogue::for_kind(tyre).thermal.is_some();
        if physics.is_physical() && default_tyre.is_some_and(has_heat) {
            let tip = "What the tyres start at. Cold: no warmers, the air's temperature. 35 °C: the most the WRC \
                       allows. 60 °C: fully preheated. Below its working temperature a tarmac tyre loses 0.5 % of \
                       its grip per degree; on gravel it hardly differs";
            let options = TyreStart::ALL.iter().map(|&start| (start, start.label())).collect::<Vec<_>>();
            labelled(rows, "Tyre warmers", tip, |ui| {
                _ = kit::segmented(ui, "tyre start", &mut self.road.tyre_start, &options);
            });
        }

        let tip = "The wiper switch at the start; auto follows the rain and the mud on the glass. I steps it while \
                   driving";
        labelled(rows, "Wipers", tip, |ui| {
            combo(ui, "wipers", DROPDOWN, &mut self.wipers, &Switch::ALL, |switch| sentence(switch.name()));
        });
    }

    /// The Car damage row, with what calling for help costs.
    pub(crate) fn damage_rows(&mut self, rows: &mut Rows) {
        let penalty = self.options.assist_settings().penalty();
        let timed = !self.catalog.maps.get(self.map).is_some_and(catalog::Map::free_roam);
        let tip = if timed {
            format!("Off, Safe, Reduced or Realistic. Calling for help costs {penalty} s at this level")
        } else {
            "Off, Safe, Reduced or Realistic".to_owned()
        };
        labelled(rows, "Car damage", &tip, |ui| {
            combo(ui, "damage", DROPDOWN, &mut self.options.damage, &DamageLevel::ALL, DamageLevel::label)
                .on_hover_text(&tip);
        });
        if timed {
            rows.hint(&format!("Calling for help costs {penalty} s at this level"));
        }
    }

    /// Makes car `index` of the catalog the car, and the most recent pick.
    pub(crate) fn choose_car(&mut self, index: usize) {
        self.car = index;
        browser::remember(&mut self.recent_cars, self.catalog.cars[index].name.clone());
    }

    /// The car browser in place of the page's body: the Drive page's car, or the car a new season drives.
    pub(crate) fn car_browser_page(&mut self, ui: &mut egui::Ui) {
        let root = self.game_root();
        let env = car_browser::Env {
            cars: &self.catalog.cars,
            favourites: &self.favourite_cars,
            recent: &self.recent_cars,
            previews: &mut self.previews,
            skins: &mut self.skins,
            root: &root,
            heading: String::new(),
        };
        let target = self.car_browser.target;
        match self.car_browser.ui(ui, env) {
            Some(car_browser::Action::Choose(index)) => {
                match target {
                    Target::Drive | Target::Circuit => self.choose_car(index),
                    Target::Championship => self.championship.pick_car(index, &self.catalog.cars),
                }
                self.car_browser.open = false;
            }
            Some(car_browser::Action::Favourite(name)) => match self.favourite_cars.iter().position(|n| *n == name) {
                Some(at) => drop(self.favourite_cars.remove(at)),
                None => self.favourite_cars.push(name),
            },
            Some(car_browser::Action::Back) => self.car_browser.open = false,
            // The Cars page's.
            Some(
                car_browser::Action::Remove(_)
                | car_browser::Action::GetMore
                | car_browser::Action::GetMoreSkins
                | car_browser::Action::Setups(_),
            )
            | None => {}
        }
    }

    /// Makes map `index` of the catalog the stage, and the most recent pick.
    pub(crate) fn choose_stage(&mut self, index: usize) {
        self.map = index;
        browser::remember(&mut self.recent_maps, self.catalog.maps[index].number);
        self.validate_weather_row();
    }

    /// Drops the specific weather row when it is not the new stage's: the choice falls back to Good.
    pub(crate) fn validate_weather_row(&mut self) {
        let Some(map) = self.catalog.maps.get(self.map) else {
            self.weather_row = None;
            return;
        };
        let valid = self
            .weather_row
            .as_deref()
            .is_some_and(|section| catalog::row_by_section(&map.season(&self.season), map.number, section).is_some());
        if !valid && self.weather_row.is_some() {
            self.weather_row = None;
            self.options.weather = Preset::Good;
        }
    }

    /// The Weather choice as the summary shows it: the specific row's label, else the preset's name (a saved
    /// ghost brings its own weather, as the row below the fields says).
    fn weather_name(&self) -> String {
        if self.ghost_weather().is_some() {
            return weather::name(self.options.weather).to_owned();
        }
        if self.custom.clouds.is_some() {
            return self.look().unwrap_or("custom").to_owned();
        }
        if let Some(section) = &self.weather_row {
            let Some(map) = self.catalog.maps.get(self.map) else {
                return weather::name(self.options.weather).to_owned();
            };
            let season = map.season(&self.season);
            if let Some(k) = catalog::row_by_section(&season, map.number, section) {
                return catalog::row_label(&season.rows[k]);
            }
        }
        weather::name(self.options.weather).to_owned()
    }

    /// The stage browser in place of the page's body.
    pub(crate) fn stage_browser_page(&mut self, ui: &mut egui::Ui) {
        let records = self.records();
        let (catalog, season) = (&self.catalog, &self.season);
        let facts = |row: &StageRow| {
            let weather = |preset| {
                let found = catalog.stage_weather(season, row.number, preset, weather::Draws::default());
                found.map_or("none".to_owned(), |(_, w)| w.mat_words().1.to_owned())
            };
            let (good, bad) = (weather(Preset::Good), weather(Preset::Bad));
            let weathers = if good == bad { good } else { format!("good {good} · bad {bad}") };
            let mut facts = vec![("Weather", weathers)];
            if !catalog.maps[row.index].free_roam() {
                let ghost = if ghosts::ghost_files(&records, row.number).is_empty() {
                    "none yet"
                } else {
                    "kept from your drives"
                };
                facts.push(("Ghost", ghost.to_owned()));
            }
            facts.extend(catalog.also_in_fact(row.number));
            facts
        };
        let env = stage_browser::Env {
            maps: &self.catalog.maps,
            favourites: &self.favourite_maps,
            recent: &self.recent_maps,
            previews: &mut self.previews,
            facts: &facts,
        };
        match self.stage_browser.ui(ui, env) {
            Some(Action::Choose(index)) => {
                match self.stage_browser.target {
                    Target::Drive | Target::Circuit => self.choose_stage(index),
                    Target::Championship => self.championship.pick_stage(self.catalog.maps[index].number),
                }
                self.stage_browser.open = false;
            }
            Some(Action::Favourite(number)) => match self.favourite_maps.iter().position(|&n| n == number) {
                Some(at) => drop(self.favourite_maps.remove(at)),
                None => self.favourite_maps.push(number),
            },
            Some(Action::Back) => self.stage_browser.open = false,
            None => {}
        }
    }

    /// The Ghost row: the best one and the saved ones of the map.
    fn ghost_row(&mut self, rows: &mut Rows) {
        let Some(entry) = self.catalog.maps.get(self.map) else {
            return;
        };
        let map = entry.number;
        let records = self.records();
        let map_season = entry.season(&self.season).into_owned();
        // A saved ghost with the weather its words bring on this map's season (`Season::ghost_weather`).
        let ghost_label = |g: GhostChoice| match g {
            GhostChoice::Off => "Off".to_owned(),
            GhostChoice::Best => "Best (per stage, class and road)".to_owned(),
            GhostChoice::File(f) => {
                let weather = ghosts::ghost_words(&records, &f).and_then(|w| map_season.ghost_weather(map, &w));
                let name = ghosts::ghost_name(&f);
                weather.map_or_else(|| name.clone(), |w| format!("{name} — {}", weather_label(&w)))
            }
        };
        let tip = "Best: race the fastest finished drive on this stage with this physics, car class and road, replaced when you beat it";
        let choices: Vec<GhostChoice> = [GhostChoice::Off, GhostChoice::Best]
            .into_iter()
            .chain(ghosts::ghost_files(&records, map).into_iter().map(GhostChoice::File))
            .collect();
        labelled(rows, "Ghost", tip, |ui| {
            combo(ui, "ghost", DROPDOWN, &mut self.ghost, &choices, ghost_label).on_hover_text(tip);
        });
    }
}

/// The Gearbox row's choices.
const GEARBOXES: [CarBox; 3] = [
    SEQUENTIAL,
    CarBox { engagement: Engagement::Synchro, sequential: false },
    CarBox { engagement: Engagement::Dog, sequential: false },
];

impl Choice for DamageLevel {
    const ALL: &[Self] = &DamageLevel::ALL;
    fn name(self) -> &'static str {
        DamageLevel::name(self)
    }
    fn label(self) -> &'static str {
        match self {
            DamageLevel::Off => "Off",
            DamageLevel::Safe => "Safe",
            DamageLevel::Reduced => "Reduced",
            DamageLevel::Realistic => "Realistic",
        }
    }
}

impl Choice for Skill {
    const ALL: &[Self] = &Skill::ALL;
    fn name(self) -> &'static str {
        Skill::name(self)
    }
    fn label(self) -> &'static str {
        Skill::label(self)
    }
}

fn gearbox_label(gearbox: CarBox) -> &'static str {
    match gearbox {
        CarBox { sequential: true, .. } => "Sequential",
        CarBox { engagement: Engagement::Synchro, .. } => "H-pattern, synchro",
        CarBox { engagement: Engagement::Dog, .. } => "H-pattern, dog",
    }
}

/// The Air temperature row's choices, °C: the stage's own, or one of these.
pub(crate) const AIRS: [Option<i32>; 11] =
    [None, Some(-10), Some(-5), Some(0), Some(5), Some(10), Some(15), Some(20), Some(25), Some(30), Some(35)];

/// The Tyre row's choices: the game's tyre, or one of 0 through 6.
/// What the tyre sets are (the physical car's).
pub(crate) const TYRE_SET_HELP: &str = "Pro: today's rally tyres. Classic: like the 1970s' and 80s', with less grip \
     (about 15 % on tarmac, 10 % on gravel and 5 % on snow), a slower turn-in and a gentler slide. Times, ghosts and \
     records are kept apart";

const TYRES: [TyreChoice; 8] = [
    TyreChoice::Auto,
    TyreChoice::Fixed(0),
    TyreChoice::Fixed(1),
    TyreChoice::Fixed(2),
    TyreChoice::Fixed(3),
    TyreChoice::Fixed(4),
    TyreChoice::Fixed(5),
    TyreChoice::Fixed(6),
];

/// A race weather in a few words: the stage letter, the surface wetness and the tyre wear.
fn weather_label(weather: &Weather) -> String {
    let (wear, wetness) = weather.mat_words();
    format!("{}, {wetness}, {wear} wear", weather.stage())
}

impl Form {
    /// The Time of day box: the moments, then the bake's sun.
    fn time_of_day_box(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ComboBox::from_id_salt("time of day")
            .width(DROPDOWN)
            .selected_text(self.custom.start_time.label())
            .show_ui(ui, |ui| {
                for start in StartTime::all() {
                    ui.selectable_value(&mut self.custom.start_time, start, start.label());
                }
            })
            .response
    }
}

/// Our own dropdown words in sentence case: "new" as "New".
fn sentence(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drizzle_has_clear_air_and_damp_grip() {
        let drizzle = looks(false)[5];
        assert_eq!((drizzle.rain, drizzle.fog, drizzle.wetness), (Rain::Light, Fog::Off, 1));
        assert_eq!(looks(true)[5].fog, Fog::Light);
    }
}
