//! The Championship page's setup screen: the presets on the left and the builder on the right, a saved championship
//! as a Continue bar on top, the live summary and Start in the pinned footer.

use egui::{Align, Color32, DragValue, Layout, Margin, RichText, Sense, Slider, Stroke, Ui, Vec2};
use rbr_formats::saves::is_file_name_part;
use rbr_season::config::{Damage, Daylight, Length, Preset, Skill, Surface, Surfaces, Weather};
use rbr_season::team::team_offers;

use super::common::{panel_frame, row, BAD};
use super::view::*;
use super::*;
use crate::kit;
use crate::pages::{combo, Choice};
use crate::settings::TyreSet;
use crate::theme::*;

/// The preset the setup opens on.
const FIRST_PRESET: Preset = Preset::Weekend;
/// The presets' column.
const PRESETS_WIDTH: f32 = 250.0;

impl ChampionshipPage {
    /// The setup screen: the presets, the builder, Continue for a saved championship, Start.
    pub(super) fn entry_ui(&mut self, ui: &mut Ui, env: Env) -> Option<Request> {
        let mut request = None;
        if self.config.is_none() {
            self.open_builder(FIRST_PRESET, env.cars, env.default_car, env.seed);
        } else if self.config == self.applied && self.car != Some(env.default_car) && env.default_car < env.cars.len() {
            // Untouched since its preset was applied: the builder keeps following the Drive page's car.
            self.car = None;
            let preset = self.builder.map_or(FIRST_PRESET, |b| b.preset);
            self.open_builder(preset, env.cars, env.default_car, env.seed);
        }
        let preset = self.builder.map_or(FIRST_PRESET, |b| b.preset);
        let car = self.car.unwrap_or(env.default_car);
        let stages = self.pool.as_mut().and_then(|p| p.stages().map(<[_]>::to_vec));
        let progress = self.pool.as_ref().and_then(Pool::progress);
        let saved = self.saved_event(env.here, env.profile);
        let mut edited = self.config.clone()?;
        let classes = classes(env.cars);
        let (driving, status) = (self.driving, self.status.clone());
        let teams = self.ai.as_ref().map_or_else(|_| Vec::new(), |(_, roster)| team_offers(roster));
        let ai_error = self.ai.as_ref().err().cloned();
        let mut left_out = std::mem::take(&mut self.left_out);
        let planned = (!self.plan.rallies.is_empty()).then(|| self.plan.rallies.clone());
        let plan_ready = self.plan.ready() || !self.plan.own();
        let mut start = false;

        let subtitle = t!("championship.subtitle");
        kit::page_header(ui, t!("championship.title"), Some(subtitle), |ui| {
            let tip = t!("championship.profile.tip");
            kit::hint(ui, t!("championship.profile.hint"));
            let edit = egui::TextEdit::singleline(env.profile)
                .desired_width(130.0)
                .hint_text(t!("championship.profile.your_name"));
            ui.add_enabled(!driving, edit).on_hover_text(tip);
            env.profile.retain(|c| is_file_name_part(c.encode_utf8(&mut [0; 4])));
            ui.label(RichText::new(t!("championship.profile.label")).color(TEXT_2)).on_hover_text(tip);
        });

        // What blocks Start, first reason first.
        let fit = stages.as_deref().map(|s| eligible(&edited, s).len());
        let blocked = if let Some(e) = &ai_error {
            Some(t!("championship.blocked.ai_unread", error = e))
        } else if let Some((done, total)) = progress {
            Some(t!("championship.blocked.reading_lengths", done = done, total = total))
        } else if fit == Some(0) {
            Some(t!("championship.blocked.no_fit").to_owned())
        } else if !plan_ready {
            Some(t!("championship.blocked.legs_need_stage").to_owned())
        } else if !is_file_name_part(env.profile) {
            Some(t!("championship.blocked.no_name").to_owned())
        } else if driving {
            Some(t!("championship.blocked.driving").to_owned())
        } else if fit.is_none() {
            Some(t!("championship.blocked.reading_stages").to_owned())
        } else {
            None
        };
        let all = class_cars(env.cars, &edited.class);
        let field = all.iter().filter(|k| !left_out.contains(k)).count().max(1).min(all.len());
        kit::footer(ui, "championship-setup-footer", |ui| {
            let width = ui.available_width();
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(width * 0.55, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.label(RichText::new(preset_text(preset).0).family(semibold()).color(TEXT));
                    let line = match &planned {
                        Some(rallies) => plan_summary(&edited, rallies),
                        None => summary(&edited, stages.as_deref()),
                    };
                    ui.label(RichText::new(line).size(12.0).color(TEXT_2));
                    let class = label_class(&edited.class);
                    let drivers = match field {
                        0 | 1 => t!("championship.field_your_car", class = class),
                        n => t!("championship.field_cars", count = n, class = class),
                    };
                    let line = match fit.filter(|&n| n > 0) {
                        Some(n) => format!("{drivers} {}", t!("championship.stages_fit", count = n)),
                        None => drivers,
                    };
                    ui.label(RichText::new(line).size(12.0).color(TEXT_3));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    start = ui
                        .add_enabled(blocked.is_none(), kit::primary_button(t!("championship.start"), None))
                        .clicked();
                    ui.add_space(12.0);
                    if let Some(reason) = &blocked {
                        if progress.is_some() {
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                        }
                        kit::status_dot(ui, WARN, reason);
                    }
                    if saved.is_some() {
                        kit::status_dot(ui, WARN, &t!("championship.replaces", profile = env.profile));
                    }
                    if !status.is_empty() {
                        kit::status_dot(ui, WARN, &status);
                    }
                });
            });
        });

        let mut abandon = false;
        let mut picked = None;
        // The three panes side by side need the presets beside two columns of settings rows; below
        // that the presets, the Event and the Rules stack, each full width.
        let narrow_at = PRESETS_WIDTH + 20.0 + 2.0 * crate::responsive::COLUMN;
        kit::body(ui, |ui| {
            let narrow = ui.available_width() < narrow_at;
            egui::ScrollArea::vertical().id_salt("championship").auto_shrink([false, false]).show(ui, |ui| {
                if let Some(saved) = &saved {
                    self.continue_bar(ui, saved, &env, &mut abandon);
                    ui.add_space(18.0);
                }
                if narrow {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        preset_title(ui, preset);
                        ui.add_space(2.0);
                        kit::group_label(
                            ui,
                            if saved.is_some() { t!("championship.or_new") } else { t!("championship.new") },
                            None,
                        );
                        picked = preset_list(ui, preset);
                        ui.add_space(8.0);
                        if self.settings_ui(ui, &env, car, &classes, &teams, &mut edited, &mut left_out, true) {
                            request = Some(Request::BrowseCar);
                        }
                        ui.add_space(8.0);
                        if let Some(stages) = &stages {
                            self.plan.follow(&edited, stages);
                            let slot = itinerary_editor(ui, &mut self.plan, &edited, stages, plan_ready);
                            if let Some(slot) = slot {
                                self.picking = Some(slot);
                                request = Some(Request::BrowseStage);
                            }
                        }
                    });
                } else {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(Vec2::new(PRESETS_WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                            kit::group_label(
                                ui,
                                if saved.is_some() { t!("championship.or_new") } else { t!("championship.new") },
                                None,
                            );
                            picked = preset_list(ui, preset);
                        });
                        ui.add_space(20.0);
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - 4.0);
                            ui.spacing_mut().item_spacing.y = 6.0;
                            preset_title(ui, preset);
                            ui.add_space(8.0);
                            if self.settings_ui(ui, &env, car, &classes, &teams, &mut edited, &mut left_out, false) {
                                request = Some(Request::BrowseCar);
                            }
                            ui.add_space(8.0);
                            if let Some(stages) = &stages {
                                self.plan.follow(&edited, stages);
                                let slot = itinerary_editor(ui, &mut self.plan, &edited, stages, plan_ready);
                                if let Some(slot) = slot {
                                    self.picking = Some(slot);
                                    request = Some(Request::BrowseStage);
                                }
                            }
                        });
                    });
                }
            });
        });
        // The footer was drawn before the body changed the settings: draw once more for it.
        if self.config.as_ref() != Some(&edited) || self.left_out != left_out {
            ui.ctx().request_repaint();
        }
        if self.abandoning {
            match abandon_modal(ui.ctx(), env.profile) {
                Some(true) => {
                    self.abandoning = false;
                    self.leave_event(env.here, env.profile);
                    return None;
                }
                Some(false) => self.abandoning = false,
                None => {}
            }
        }
        self.config = Some(edited);
        self.left_out = left_out;
        if abandon {
            self.abandoning = true;
        }
        if let Some(preset) = picked {
            self.open_builder(preset, env.cars, env.default_car, env.seed);
        }
        if let Some(stages) = stages.filter(|_| start) {
            let tyres = env.cars.get(car).map_or_else(TyreSet::default, |car| env.car_tyres.borrow().of(car));
            let physics = env.physics.with_tyres(tyres).season_physics();
            self.start_event(env.here, env.profile, env.cars, &stages, env.archive, physics);
        }
        request
    }
}

impl ChampionshipPage {
    /// A saved championship: where it stands, Abandon… and Continue.
    fn continue_bar(&mut self, ui: &mut Ui, saved: &Result<Saved, String>, env: &Env, abandon: &mut bool) {
        kit::group_label(ui, t!("championship.yours"), None);
        // A season of another physics line is not continued on this one (the saved line is its stamp).
        let refusal = saved
            .as_ref()
            .ok()
            .filter(|s| s.physics.line() != env.physics.on_season(&s.physics))
            .map(|s| launch::other_line(&s.physics, &env.physics.on_season(&s.physics)));
        panel_frame().inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    match saved {
                        Ok(Saved { place, physics }) => {
                            ui.label(RichText::new(place).family(medium()).color(TEXT));
                            let under = t!("championship.saved_under", profile = env.profile);
                            // A season keeps the physics line it started on: named when it is not NGP's.
                            let on =
                                if physics.is_ngp() { under } else { format!("{under} · {}", physics.line_label()) };
                            ui.label(RichText::new(on).size(12.0).color(TEXT_2));
                            if let Some(why) = &refusal {
                                kit::status_dot(ui, WARN, why);
                            }
                        }
                        Err(e) => _ = ui.colored_label(WARN, t!("championship.saved_unread", error = e)),
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let go = ui.add_enabled(
                        saved.is_ok() && refusal.is_none(),
                        kit::primary_button(t!("common.continue"), None),
                    );
                    if go.clicked() {
                        self.continue_event(env.here, env.profile, env.renamed);
                    }
                    let go = ui.add_enabled(!self.driving, egui::Button::new(t!("championship.abandon.open")));
                    *abandon |= go.on_hover_text(t!("championship.abandon.tip")).clicked();
                });
            });
        });
    }

    /// The Event panel: the car, its class and field, the surface, the time of day and the weather. Whether
    /// Browse was clicked on the car.
    #[allow(clippy::too_many_arguments)]
    fn event_panel(
        ui: &mut Ui,
        env: &Env,
        car: usize,
        classes: &[String],
        config: &mut EventConfig,
        left_out: &mut Vec<String>,
    ) -> bool {
        let mut browse = false;
        let width = 150.0;
        kit::group_label(ui, t!("championship.event"), None);
        kit::panel(ui, |rows| {
            let info = (env.car_info)(car);
            row(rows, t!("common.car"), "", |ui| {
                browse = kit::link(ui, t!("championship.change_car")).clicked();
                let (name, _, favourite) =
                    info.clone().unwrap_or_else(|| (t!("championship.no_car").to_owned(), String::new(), false));
                let mut job = egui::text::LayoutJob::default();
                let font = egui::FontSelection::Default;
                if favourite {
                    RichText::new("★ ").color(crate::browser::STAR).append_to(
                        &mut job,
                        ui.style(),
                        font.clone(),
                        Align::Min,
                    );
                }
                RichText::new(name).color(TEXT).append_to(&mut job, ui.style(), font, Align::Min);
                ui.add(egui::Label::new(job).truncate());
            });
            if let Some((_, detail, _)) = &info {
                rows.hint(detail);
            }
            row(rows, t!("common.class"), t!("championship.class_tip"), |ui| {
                let label = |c: String| if c.is_empty() { t!("championship.no_class").to_owned() } else { c };
                combo(ui, "championship-class", width, &mut config.class, classes, label);
            });
            row(rows, t!("championship.models.label"), t!("championship.models.tip"), |ui| {
                models_menu(ui, env.cars, &config.class, left_out)
            });
            row(rows, t!("common.surface"), "", |ui| {
                let surfaces = [Surface::Gravel, Surface::Tarmac, Surface::Snow].map(Surfaces::Only);
                let all = [surfaces[0], surfaces[1], surfaces[2], Surfaces::Mixed];
                combo(ui, "championship-surface", width, &mut config.surfaces, &all, |s| match s {
                    Surfaces::Only(Surface::Gravel) => t!("common.gravel"),
                    Surfaces::Only(Surface::Tarmac) => t!("common.tarmac"),
                    Surfaces::Only(Surface::Snow) => t!("common.snow"),
                    Surfaces::Mixed => t!("championship.mixed_by_rally"),
                });
            });
            if env.physics.is_physical() {
                if let Some(car) = env.cars.get(car) {
                    row(rows, t!("championship.tyre_set.label"), crate::drive_page::tyre_set_help(), |ui| {
                        let mut set = env.car_tyres.borrow().of(car);
                        combo(ui, "championship-tyre-set", width, &mut set, TyreSet::ALL, TyreSet::label);
                        env.car_tyres.borrow_mut().pick(car, set);
                    });
                }
                rows.hint(t!("championship.tyre_set.hint"));
            }
            row(rows, t!("championship.daylight.label"), "", |ui| {
                let all = [Daylight::Day, Daylight::Realistic, Daylight::Night];
                combo(ui, "championship-daylight", width, &mut config.daylight, &all, |d| match d {
                    Daylight::Day => t!("championship.daylight.day"),
                    Daylight::Realistic => t!("championship.daylight.realistic"),
                    Daylight::Night => t!("championship.daylight.night"),
                });
            });
            row(rows, t!("common.weather"), t!("championship.weather.tip"), |ui| {
                let all = [Weather::Dry, Weather::Changeable, Weather::Wet];
                combo(ui, "championship-weather", width, &mut config.weather, &all, |w| match w {
                    Weather::Dry => t!("championship.weather.dry"),
                    Weather::Changeable => t!("championship.weather.changeable"),
                    Weather::Wet => t!("championship.weather.wet"),
                });
            });
        });
        browse
    }

    /// The Rules panel: the difficulty, the field, the damage, the skill, the team and the rally's switches.
    fn rules_panel(ui: &mut Ui, teams: &[rbr_season::team::TeamOffer], config: &mut EventConfig) {
        let width = 150.0;
        kit::group_label(ui, t!("championship.rules"), None);
        kit::panel(ui, |rows| {
            row(rows, t!("championship.difficulty.label"), "", |ui| {
                ui.label(RichText::new(difficulty_word(config.difficulty)).family(medium()).color(TEXT));
                ui.spacing_mut().slider_width = 110.0;
                ui.add(Slider::new(&mut config.difficulty, 0.0..=1.0).show_value(false));
            });
            row(rows, t!("championship.field"), "", |ui| {
                ui.spacing_mut().slider_width = 110.0;
                let (before, after) =
                    around(config.field_size, &t!("championship.field_size", count = config.field_size));
                ui.add(Slider::new(&mut config.field_size, 1..=30).prefix(before).suffix(after));
            });
            row(rows, t!("championship.damage.label"), "", |ui| {
                let all = [Damage::Off, Damage::Reduced, Damage::Realistic];
                combo(ui, "championship-damage", width, &mut config.damage, &all, |d| match d {
                    Damage::Off => t!("common.off"),
                    Damage::Reduced => t!("championship.damage.reduced"),
                    Damage::Realistic => t!("championship.damage.realistic"),
                });
            });
            row(rows, t!("championship.skill.label"), t!("championship.skill.tip"), |ui| {
                let all = [Skill::Rookie, Skill::Professional, Skill::Champion];
                combo(ui, "championship-skill", width, &mut config.skill, &all, skill_word);
            });
            rows.hint(&t!("championship.help_when_stuck", help = assistance_note(config.skill)));
            if !teams.is_empty() {
                let mut team = config.team as usize;
                row(rows, t!("championship.team"), t!("championship.team_tip"), |ui| {
                    let name = |i: usize| {
                        teams.iter().find(|t| t.index as usize == i).map_or(String::new(), |t| t.name.clone())
                    };
                    let indexes: Vec<usize> = teams.iter().map(|t| t.index as usize).collect();
                    combo(ui, "championship-team", width, &mut team, &indexes, name);
                });
                config.team = team as u8;
                if let Some(offer) = teams.iter().find(|t| t.index as usize == team) {
                    rows.hint(&offer.crew);
                }
            }
            let restart = t!("championship.super_rally.tip");
            row(rows, t!("championship.super_rally.label"), restart, |ui| _ = kit::switch(ui, &mut config.restart));
            let power = t!("championship.power_stage.tip");
            row(rows, t!("championship.power_stage.label"), power, |ui| _ = kit::switch(ui, &mut config.power_stage));
            let adaptive = t!("championship.adaptive.tip");
            row(rows, t!("championship.adaptive.label"), adaptive, |ui| _ = kit::switch(ui, &mut config.adaptive));
            rows.hint(t!("championship.adaptive.hint"));
        });
    }

    /// The setting panels: the event and the rules (`stacked`: one above the other, else side by side), then the
    /// length and the seed. Whether Browse was clicked on the car.
    #[allow(clippy::too_many_arguments)]
    fn settings_ui(
        &mut self,
        ui: &mut Ui,
        env: &Env,
        car: usize,
        classes: &[String],
        teams: &[rbr_season::team::TeamOffer],
        config: &mut EventConfig,
        left_out: &mut Vec<String>,
        stacked: bool,
    ) -> bool {
        let browse = if stacked {
            let browse = Self::event_panel(ui, env, car, classes, config, left_out);
            ui.add_space(10.0);
            Self::rules_panel(ui, teams, config);
            browse
        } else {
            let mut browse = false;
            ui.columns(2, |cols| {
                browse = Self::event_panel(&mut cols[0], env, car, classes, config, left_out);
                Self::rules_panel(&mut cols[1], teams, config);
            });
            browse
        };
        ui.add_space(14.0);
        kit::group_label(ui, t!("common.length"), None);
        kit::panel(ui, |rows| {
            row(rows, t!("common.length"), "", |ui| length_row(ui, &mut config.length));
            row(rows, t!("championship.seed.label"), t!("championship.seed.tip"), |ui| {
                if kit::link(ui, t!("championship.seed.new")).clicked() {
                    config.seed = config.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                }
                ui.add(DragValue::new(&mut config.seed));
            });
        });
        browse
    }
}

/// The preset's title and what it is, above the settings.
fn preset_title(ui: &mut Ui, preset: Preset) {
    ui.label(RichText::new(preset_text(preset).0).size(15.0).family(semibold()).color(TEXT));
    ui.label(RichText::new(preset_text(preset).1).color(TEXT_2));
}

/// The presets as a list of radio rows; the one clicked.
fn preset_list(ui: &mut Ui, selected: Preset) -> Option<Preset> {
    let mut clicked = None;
    panel_frame().show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.set_width(ui.available_width());
        let last = Preset::ALL.len() - 1;
        for (k, &preset) in Preset::ALL.iter().enumerate() {
            let (title, _, detail) = preset_text(preset);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::click());
            let radius = |on: bool| if on { 9 } else { 0 };
            let corners = egui::CornerRadius {
                nw: radius(k == 0),
                ne: radius(k == 0),
                sw: radius(k == last),
                se: radius(k == last),
            };
            let on = preset == selected;
            let fill = match (on, response.hovered()) {
                (true, _) => white(15),
                (false, true) => white(8),
                _ => Color32::TRANSPARENT,
            };
            let painter = ui.painter();
            painter.rect_filled(rect.shrink(1.0), corners, fill);
            if k > 0 {
                painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0, LINE));
            }
            let centre = egui::pos2(rect.left() + 21.0, rect.center().y);
            painter.circle_stroke(centre, 7.0, Stroke::new(1.5, if on { ACCENT } else { CHECK_BORDER }));
            if on {
                painter.circle_filled(centre, 3.5, ACCENT);
            }
            let name = painter.layout_no_wrap(title.to_owned(), egui::FontId::new(13.0, medium()), TEXT);
            let sub = painter.layout_no_wrap(
                detail.to_owned(),
                egui::FontId::new(12.0, egui::FontFamily::Proportional),
                TEXT_2,
            );
            let top = rect.center().y - (name.size().y + sub.size().y + 3.0) / 2.0;
            let x = rect.left() + 38.0;
            let below = top + name.size().y + 3.0;
            painter.galley(egui::pos2(x, top), name, TEXT);
            painter.galley(egui::pos2(x, below), sub, TEXT_2);
            if response.has_focus() {
                painter.rect_stroke(rect.shrink(1.0), corners, Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(preset);
            }
        }
    });
    clicked
}

/// The itinerary editor in a collapsible section; the slot to pick a stage for, if asked.
fn itinerary_editor(
    ui: &mut Ui,
    plan: &mut super::plan::Plan,
    config: &EventConfig,
    stages: &[StageRef],
    ready: bool,
) -> Option<super::plan::Slot> {
    let rallies = plan.rallies.len();
    let count: usize = plan.rallies.iter().flat_map(|r| r.legs.iter()).map(Vec::len).sum();
    let mut parts = vec![
        t!("championship.plan.title").to_owned(),
        t!("championship.rallies", count = rallies),
        t!("championship.stages", count = count),
    ];
    if !ready {
        parts.push(t!("championship.plan.needs_stage").to_owned());
    }
    let title = RichText::new(parts.join(" · ")).size(12.0).family(medium()).color(if ready { TEXT_2 } else { WARN });
    let mut slot = None;
    egui::CollapsingHeader::new(title).id_salt("championship-itinerary-editor").default_open(false).show(ui, |ui| {
        ui.add_space(4.0);
        slot = super::plan::plan_ui(ui, plan, config, stages);
    });
    slot
}

/// The confirmation to abandon the saved championship: `Some(true)` to abandon, `Some(false)` to keep it.
fn abandon_modal(ctx: &egui::Context, profile: &str) -> Option<bool> {
    let mut choice = None;
    let closed = kit::modal(
        ctx,
        "championship-abandon",
        t!("championship.abandon.question"),
        Some(t!("championship.abandon.detail")),
        |ui| {
            ui.label(RichText::new(t!("championship.abandon.warning", profile = profile)).color(TEXT_LABEL));
        },
        |ui| {
            if ui.add(egui::Button::new(RichText::new(t!("championship.abandon.confirm")).color(BAD))).clicked() {
                choice = Some(true);
            }
            if ui.add(egui::Button::new(t!("championship.abandon.keep"))).clicked() {
                choice = Some(false);
            }
        },
    );
    choice.or(closed.closed().then_some(false))
}

/// A preset's card: its name, what it is and its shape.
fn preset_text(preset: Preset) -> (&'static str, &'static str, &'static str) {
    match preset {
        Preset::QuickRally => (
            t!("championship.preset.quick_rally.name"),
            t!("championship.preset.quick_rally.what"),
            t!("championship.preset.quick_rally.shape"),
        ),
        Preset::Weekend => (
            t!("championship.preset.rally_weekend.name"),
            t!("championship.preset.rally_weekend.what"),
            t!("championship.preset.rally_weekend.shape"),
        ),
        Preset::Championship => (
            t!("championship.preset.short_championship.name"),
            t!("championship.preset.short_championship.what"),
            t!("championship.preset.short_championship.shape"),
        ),
        Preset::Season => (
            t!("championship.preset.season.name"),
            t!("championship.preset.season.what"),
            t!("championship.preset.season.shape"),
        ),
    }
}

/// What stands before and after `n` in `text`, for a control that shows the number itself.
fn around(n: u8, text: &str) -> (String, String) {
    let (before, after) = text.split_once(&n.to_string()).unwrap_or(("", text));
    (before.to_owned(), after.to_owned())
}

/// The rallies, each rally's legs (days) and its stages.
fn length_row(ui: &mut Ui, length: &mut Length) {
    let Length { rallies, legs, stages } = length;
    ui.horizontal(|ui| {
        let (before, after) = around(*rallies, &t!("championship.rallies", count = rallies));
        ui.add(DragValue::new(rallies).range(1..=12).prefix(before).suffix(after))
            .on_hover_text(t!("championship.rallies_tip"));
        let (before, after) = around(*legs, &t!("championship.legs", count = legs));
        ui.add(DragValue::new(legs).range(1..=3).prefix(before).suffix(after))
            .on_hover_text(t!("championship.legs_tip"));
        let text = if *rallies > 1 {
            t!("championship.stages_each", count = stages)
        } else {
            t!("championship.stages", count = stages)
        };
        let (before, after) = around(*stages, &text);
        ui.add(DragValue::new(stages).range(2..=20).prefix(before).suffix(after));
    });
    *stages = (*stages).max(*legs);
}

/// The field's models: a menu of the class's, each to keep in or leave out; the last one stays.
fn models_menu(ui: &mut Ui, cars: &[crate::catalog::Car], class: &str, left_out: &mut Vec<String>) {
    let all = class_cars(cars, class);
    let kept = all.iter().filter(|k| !left_out.contains(k)).count();
    let label = match (kept, all.len()) {
        (_, 0) => t!("championship.models.yours").to_owned(),
        (k, n) if k == n || k == 0 => t!("championship.models.all", count = n),
        (k, n) => t!("championship.models.some", kept = k, count = n),
    };
    ui.add_enabled_ui(all.len() > 1, |ui| {
        ui.menu_button(label, |ui| {
            for key in &all {
                let mut keep = !left_out.contains(key);
                let last = keep && kept <= 1;
                let name = super::view::car_name(cars, key);
                if ui.add_enabled(!last, egui::Checkbox::new(&mut keep, name)).changed() {
                    match keep {
                        true => left_out.retain(|k| k != key),
                        false => left_out.push(key.clone()),
                    }
                }
            }
        });
    });
}
