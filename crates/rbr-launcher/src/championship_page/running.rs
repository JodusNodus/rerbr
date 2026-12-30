//! The championship under way: the header, the itinerary strip, the next step on the left (its one primary button in
//! the pinned footer) and the standings on the right, with the bulletins and the season's cards.

use egui::{Align, ComboBox, Layout, RichText, Ui, Vec2};
use rbr_gameplay::setup::SeasonSetup;
use rbr_season::event::{Event, Standing, Turn, POINTS, POWER_POINTS};

use super::cards::*;
use super::common::{card, card_title, clock, gap, ordinal, park_card, row, text_of};
use super::results::*;
use super::table::{table, Cell, Col, Line};
use super::view::*;
use super::*;
use crate::kit;
use crate::pages::WARN as WARN_COLOR;
use crate::theme::*;

/// Below this body width the step and the standings stack, each full width, instead of standing side by
/// side.
const NARROW: f32 = 900.0;

/// The left column's share of the body when it stands beside the standings.
const LEFT: f32 = 0.46;

impl ChampionshipPage {
    /// The championship under way: the header, the itinerary strip, the next step's card, the standings and the
    /// pinned footer with the step's primary button.
    pub(super) fn event_ui(&mut self, ui: &mut Ui, env: Env) -> Option<Request> {
        let run = self.run.as_ref()?;
        let event = run.event.clone();
        let rally = rally_of(&event);
        let standings = event.rally_standings(rally);
        let points = (event.rallies.len() > 1).then(|| event.points());
        let news = if last_stage(&event).is_some() { event.bulletins(rally) } else { Vec::new() };
        if header_ui(ui, &event, &standings, env.cars) {
            self.view = View::Entry;
            return None;
        }
        let mut request = self.footer_ui(ui, &env, &event, rally);
        // The stage picked on the itinerary, else the last one driven while it is news.
        let picked = self.shown.filter(|&(r, s)| r == rally && s < driven(&event, rally).len());
        let key = match event.turn {
            Turn::Welcome { rally } | Turn::RallyOver { rally } => (rally, 0, 0),
            Turn::Stage { rally, stage } => (rally, stage, 1),
            Turn::Service { rally, stage, .. } => (rally, stage, 2),
            Turn::EventOver => (rally, 0, 3),
        };
        let scroll = self.strip_at != Some(key);
        self.strip_at = Some(key);
        kit::body(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("championship").auto_shrink([false, false]).show(ui, |ui| {
                if let Some(stage) = strip_ui(ui, &event, rally, picked.map(|(_, s)| s), scroll) {
                    self.shown = Some((rally, stage));
                    self.stage_times = true;
                }
                totals_ui(ui, &event, rally);
                ui.add_space(14.0);
                let width = ui.available_width();
                if width < NARROW {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        request =
                            self.left_ui(ui, &env, &event, &standings, points.as_deref(), &news).or(request.take());
                    });
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        self.right_ui(ui, env.cars, &event, rally, &standings, points.as_deref(), picked);
                    });
                } else {
                    let origin = ui.cursor().min;
                    let gutter = 20.0;
                    let left = (width - gutter) * LEFT;
                    let column = |x: f32, w: f32| {
                        egui::UiBuilder::new()
                            .max_rect(egui::Rect::from_min_size(egui::pos2(x, origin.y), Vec2::new(w, 100_000.0)))
                            .layout(Layout::top_down(Align::Min))
                    };
                    let used_left = ui
                        .scope_builder(column(origin.x, left), |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            request =
                                self.left_ui(ui, &env, &event, &standings, points.as_deref(), &news).or(request.take());
                        })
                        .response
                        .rect;
                    let used_right = ui
                        .scope_builder(column(origin.x + left + gutter, width - left - gutter), |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            self.right_ui(ui, env.cars, &event, rally, &standings, points.as_deref(), picked);
                        })
                        .response
                        .rect;
                    ui.allocate_rect(used_left.union(used_right), egui::Sense::hover());
                }
            });
        });
        request
    }

    /// The standings: the stage's result lines and table, then the season's points. `picked` is the stage
    /// picked on the itinerary, if it is one the standings' times can show.
    #[allow(clippy::too_many_arguments)]
    fn right_ui(
        &mut self,
        ui: &mut Ui,
        cars: &[Car],
        event: &Event,
        rally: usize,
        standings: &[Standing],
        points: Option<&[Standing]>,
        picked: Option<(usize, usize)>,
    ) {
        let latest = last_stage(event);
        let stage = picked.or(latest).map(|(_, s)| (s, picked.is_some()));
        let mut times = self.stage_times && stage.is_some();
        if standings_ui(ui, event, rally, standings, cars, stage, &mut times) {
            self.shown = None;
        }
        self.stage_times = times;
        if let Some(points) = points {
            ui.add_space(12.0);
            kit::group_label(ui, t!("championship.season_points"), None);
            points_ui(ui, event, points);
        }
    }

    /// The left column: the step's card (welcome, next stage, service, the rally's result, the championship's),
    /// the bulletins and the season's calendar.
    #[allow(clippy::too_many_arguments)]
    fn left_ui(
        &mut self,
        ui: &mut Ui,
        env: &Env,
        event: &Event,
        standings: &[Standing],
        points: Option<&[Standing]>,
        news: &[String],
    ) -> Option<Request> {
        let mut request = None;
        match event.turn {
            Turn::Welcome { rally } => {
                kit::group_label(ui, t!("championship.the_rally"), None);
                self.welcome_ui(ui, event, rally);
            }
            Turn::Stage { rally, stage } => {
                kit::group_label(ui, t!("championship.next_stage"), None);
                request = self.stage_ui(ui, env, event, rally, stage);
            }
            Turn::Service { .. } if rejoin(event).is_some() => {
                kit::group_label(ui, t!("championship.service"), None);
                self.rejoin_ui(ui, event);
            }
            Turn::Service { stage, minutes, .. } => {
                let title = t!("championship.service_after", n = stage + 1);
                let mut setup = false;
                let strings = self.strings.as_ref();
                kit::group_label(ui, t!("championship.service_park"), None);
                let done = card(ui, |ui| {
                    let done = self
                        .park
                        .as_mut()
                        .and_then(|park| park_card(ui, park, strings, &title, minutes as f32 * 60.0, &mut setup));
                    if self.park.is_none() {
                        ui.colored_label(TEXT_2, text_of(strings, "NSERVICE"));
                    }
                    done
                });
                if setup {
                    request = Some(Request::Setup);
                }
                if let Some((penalty, damage)) = done {
                    self.service_done(env.here, env.profile, penalty, damage);
                }
            }
            Turn::RallyOver { rally } => {
                kit::group_label(ui, t!("championship.your_result"), None);
                self.rally_over_ui(ui, event, rally, standings);
            }
            Turn::EventOver => {
                kit::group_label(ui, t!("championship.your_result"), None);
                self.event_over_ui(ui, event, standings, points);
            }
        }
        if !self.status.is_empty() {
            ui.colored_label(WARN_COLOR, &self.status);
        }
        if !news.is_empty() {
            ui.add_space(10.0);
            let title = if matches!(event.turn, Turn::RallyOver { .. }) {
                t!("championship.news.during_rally")
            } else {
                t!("championship.news.since_last_stage")
            };
            bulletins_ui(ui, title, news, &mut self.news_all);
        }
        if points.is_some() {
            ui.add_space(12.0);
            kit::group_label(ui, t!("championship.calendar"), None);
            calendar_ui(ui, event);
        }
        request
    }

    fn welcome_ui(&mut self, ui: &mut Ui, event: &Event, rally: usize) {
        let Some(r) = event.rallies.get(rally) else { return };
        let (surfaces, length) = surfaces_and_length(&r.stages);
        let services = r.stages.iter().filter(|s| s.service_after.is_some()).count();
        card(ui, |ui| {
            card_title(ui, &t!("championship.welcome", rally = r.name));
            let mut parts = vec![
                t!("championship.rally_stages", count = r.stages.len()),
                km(length),
                surfaces,
                t!("championship.services", count = services),
            ];
            parts.extend(r.stages.first().map(|s| t!("championship.first_start", time = clock_hm(s.clock))));
            ui.colored_label(TEXT_2, parts.join(" · "));
            ui.colored_label(TEXT_2, t!("championship.car_new"));
            if let Some(line) = title_line(event) {
                ui.add_space(4.0);
                ui.colored_label(WARN, line);
            }
        });
    }

    /// The end-of-leg service a car retired under Super Rally waits out: it is rebuilt, nothing to repair, and
    /// restarts the next leg.
    fn rejoin_ui(&mut self, ui: &mut Ui, event: &Event) {
        let Some(next) = rejoin(event) else { return };
        card(ui, |ui| {
            card_title(ui, t!("championship.super_rally.label"));
            ui.label(t!("championship.super_rally.rebuilt", n = next + 1));
            ui.colored_label(TEXT_2, t!("championship.super_rally.charge"));
        });
    }

    /// The stage's card: its length, road, start and time of day, the rally's gaps and start order, and the tyres
    /// and setup (kept without a service before).
    fn stage_ui(&mut self, ui: &mut Ui, env: &Env, event: &Event, rally: usize, stage: usize) -> Option<Request> {
        let mut request = None;
        let next = event.rallies.get(rally)?.stages.get(stage)?;
        let kind = surface_kind(next.stage.surface);
        let choosing = self.choice_before(rally, stage);
        // The tyres by the drive's physics: the physical car's names, without the ones it runs as another.
        let physics = env.physics;
        let tyre = physics.tyre_kind(self.next_tyre());
        let road = road_line(event, rally, stage);
        let rivals = (stage > 0).then(|| rivals_line(event, rally)).flatten();
        let title = format!("SS{} · {}", stage + 1, next.stage.name);
        let facts = format!(
            "{} · {} · {} · {}",
            km(next.stage.length),
            pool::surface_word(next.stage.surface),
            road_state(next.conditions),
            t!("championship.starts", time = clock_hm(next.clock), part = time_word(next.clock))
        );
        let facts = match self.temperatures {
            Some([air, road]) => {
                format!("{facts} · {}", t!("championship.temperatures", air = air, road = road))
            }
            None => facts,
        };
        kit::panel(ui, |rows| {
            rows.full(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add_space(9.0);
                    ui.label(RichText::new(title).size(14.0).family(semibold()).color(TEXT));
                    ui.label(RichText::new(facts).color(TEXT_2));
                    ui.add_space(9.0);
                });
            });
            for (label, text) in [(t!("championship.position"), rivals), (t!("championship.start_order"), road)] {
                if let Some(text) = text {
                    row(rows, label, "", |ui| _ = ui.label(RichText::new(text).color(TEXT)));
                }
            }
            row(rows, t!("championship.tyres"), "", |ui| {
                if choosing {
                    ComboBox::from_id_salt("championship-tyre")
                        .width(200.0)
                        .selected_text(physics.tyre_label(tyre))
                        .show_ui(ui, |ui| {
                            let own = |t: &&u32| physics.tyre_kind(**t) == **t;
                            for &t in rbr_season::rally::tyre_choices(kind).iter().filter(own) {
                                if ui.selectable_label(t == tyre, physics.tyre_label(t)).clicked() {
                                    self.tyre = Some(t);
                                }
                            }
                        });
                } else {
                    let mut text = t!("championship.tyres_kept", tyre = physics.tyre_label(tyre));
                    let [lf, rf, lr, rr] = self.next_wear().map(|w| 100.0 * w);
                    if lf + rf + lr + rr > 0.0 {
                        let (front, rear) = (0.5 * (lf + rf), 0.5 * (lr + rr));
                        let (front, rear) = (format!("{front:.0}"), format!("{rear:.0}"));
                        text += &format!(" · {}", t!("championship.tyres_worn", front = front, rear = rear));
                    }
                    ui.label(RichText::new(text).color(TEXT_2));
                }
            });
            row(rows, t!("championship.setup"), "", |ui| {
                if !choosing {
                    ui.label(RichText::new(t!("championship.setup_kept", n = stage)).color(TEXT_2));
                    return;
                }
                if ui.button(t!("championship.edit_setup")).clicked() {
                    request = Some(Request::Setup);
                }
                let saved = (env.saved)(kind);
                let rows = SeasonSetup::rows(saved.iter().map(|(id, _)| id.clone()));
                if !rows.contains(&self.setup) {
                    self.setup = SeasonSetup::Current;
                }
                let label = |row: &SeasonSetup| match row {
                    SeasonSetup::Saved(id) => {
                        saved.iter().find(|(i, _)| i == id).map_or(id.clone(), |(_, l)| l.clone())
                    }
                    _ => row.label(),
                };
                ComboBox::from_id_salt("championship-setup").width(170.0).selected_text(label(&self.setup)).show_ui(
                    ui,
                    |ui| {
                        for row in rows {
                            if ui.selectable_label(row == self.setup, label(&row)).clicked() {
                                self.setup = row;
                            }
                        }
                    },
                );
            });
        });
        if let Some(penalty) = self.run.as_ref().map(|r| r.penalty).filter(|p| *p > 0.0) {
            ui.colored_label(ERROR, t!("championship.late", seconds = format_args!("{penalty:.0}")));
        }
        request
    }

    /// The pinned footer: the step's summary on the left and its primary button on the right (the park has its
    /// own in its card).
    fn footer_ui(&mut self, ui: &mut Ui, env: &Env, event: &Event, rally: usize) -> Option<Request> {
        let mut request = None;
        if matches!(event.turn, Turn::Service { .. }) && rejoin(event).is_none() {
            return None;
        }
        kit::footer(ui, "championship-footer", |ui| {
            let width = ui.available_width();
            // The actions beside the summary need room; below that the summary keeps its row and the
            // secondary row (the trials and why the step cannot start) goes under it.
            if width < NARROW {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(width * 0.5, 0.0), Layout::top_down(Align::Min), |ui| {
                        self.footer_summary(ui, event, rally);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        request = self.footer_primary(ui, env, event, rally);
                    });
                });
                if matches!(event.turn, Turn::Stage { .. } | Turn::RallyOver { .. }) {
                    ui.horizontal(|ui| {
                        request = self.footer_extra(ui, env, event, rally).or(request.take());
                    });
                }
            } else {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(width * 0.5, 0.0), Layout::top_down(Align::Min), |ui| {
                        self.footer_summary(ui, event, rally);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        request = self.footer_actions(ui, env, event, rally);
                    });
                });
            }
        });
        request
    }

    /// The footer's summary: the step's two lines for the turn.
    fn footer_summary(&self, ui: &mut Ui, event: &Event, rally: usize) {
        ui.spacing_mut().item_spacing.y = 3.0;
        let (title, line) = self.footer_text(event, rally);
        ui.label(RichText::new(title).family(semibold()).color(TEXT));
        ui.label(RichText::new(line).size(12.0).color(TEXT_2));
    }

    /// The footer's actions for the turn: the primary button, the trials and why the step cannot start.
    fn footer_actions(&mut self, ui: &mut Ui, env: &Env, event: &Event, rally: usize) -> Option<Request> {
        let mut request = self.footer_primary(ui, env, event, rally);
        request = self.footer_extra(ui, env, event, rally).or(request);
        request
    }

    /// The footer's primary button for the turn (added right to left): what moves the championship on.
    fn footer_primary(&mut self, ui: &mut Ui, env: &Env, event: &Event, rally: usize) -> Option<Request> {
        let mut request = None;
        match event.turn {
            Turn::Welcome { .. } => {
                if ui.add(kit::primary_button(t!("championship.start_rally"), None)).clicked() {
                    self.turn_done(env.here, env.profile);
                }
            }
            Turn::Stage { stage, .. } => request = self.drive_button(ui, env, stage),
            Turn::Service { .. } => {
                let next = rejoin(event).unwrap_or(0);
                if ui.add(kit::primary_button(&t!("championship.restart_on", n = next + 1), None)).clicked() {
                    self.turn_done(env.here, env.profile);
                }
            }
            Turn::RallyOver { .. } => self.over_next(ui, env, event, rally),
            Turn::EventOver => {
                ui.add_space(0.0);
                if ui.add(kit::primary_button(t!("championship.new"), None)).clicked() {
                    self.leave_event(env.here, env.profile);
                }
                ui.label(RichText::new(t!("championship.back_to_presets")).size(12.0).color(TEXT_3));
            }
        }
        request
    }

    /// The footer's secondary row for the turn: the practice trials and why the step cannot start.
    fn footer_extra(&mut self, ui: &mut Ui, env: &Env, event: &Event, rally: usize) -> Option<Request> {
        let mut request = None;
        match event.turn {
            Turn::Stage { .. } => self.drive_status(ui, env),
            Turn::RallyOver { .. } => request = self.over_trials(ui, env, event, rally),
            _ => {}
        }
        request
    }

    /// The footer's two lines for the turn.
    fn footer_text(&self, event: &Event, rally: usize) -> (String, String) {
        let Some(r) = event.rallies.get(rally) else { return (String::new(), String::new()) };
        match event.turn {
            Turn::Welcome { .. } => (t!("championship.welcome", rally = r.name), step(event)),
            Turn::Stage { stage, .. } => match r.stages.get(stage) {
                Some(s) => {
                    let mut parts = vec![
                        km(s.stage.length),
                        pool::surface_word(s.stage.surface).to_owned(),
                        road_state(s.conditions).to_owned(),
                    ];
                    parts.extend(road_place(event, rally, stage));
                    (format!("SS{} · {}", stage + 1, s.stage.name), parts.join(" · "))
                }
                None => (String::new(), String::new()),
            },
            Turn::Service { .. } => (t!("championship.super_rally.label").to_owned(), step(event)),
            Turn::RallyOver { .. } => match event.rallies.get(rally + 1) {
                Some(next) => {
                    let (surfaces, length) = surfaces_and_length(&next.stages);
                    (
                        t!("championship.next_rally_line", n = rally + 2, rally = next.name),
                        format!("{surfaces} · {} · {}", km(length), t!("championship.practice_first")),
                    )
                }
                None => (t!("championship.last_rally_over").to_owned(), t!("championship.on_to_result").to_owned()),
            },
            Turn::EventOver => (t!("championship.over").to_owned(), String::new()),
        }
    }

    /// The footer's primary Drive button for the next stage (added right to left). Whether it was pressed.
    fn drive_button(&mut self, ui: &mut Ui, env: &Env, stage: usize) -> Option<Request> {
        let mut request = None;
        let refused = self.season_refusal(env);
        let enabled = !self.driving && env.blocker.is_none() && refused.is_none();
        let go =
            ui.add_enabled(enabled, kit::primary_button(&t!("championship.drive_stage", n = stage + 1), Some("↵")));
        // Enter on a focused control presses it instead.
        let enter = ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if go.clicked() || (enabled && enter) {
            match self.stage_start(env.here) {
                Ok(start) => request = Some(Request::Launch(start)),
                Err(e) => self.status = e,
            }
        }
        request
    }

    /// Why the next stage cannot be driven: the dots beside the Drive button.
    fn drive_status(&self, ui: &mut Ui, env: &Env) {
        if self.driving {
            crate::kit::status_dot(ui, TEXT_3, t!("championship.being_driven"));
        } else if let Some(issue) = env.blocker {
            crate::kit::status_dot(ui, WARN, &issue.text);
        } else if let Some(why) = self.season_refusal(env) {
            crate::kit::status_dot(ui, WARN, &why);
        }
    }

    /// Why the season under way cannot be driven on the drive's physics ([`Env::refusal`]).
    fn season_refusal(&self, env: &Env) -> Option<String> {
        env.refusal(&self.run.as_ref()?.event.physics)
    }

    /// The footer's primary button at a rally's end: Next rally (or the final result).
    fn over_next(&mut self, ui: &mut Ui, env: &Env, event: &Event, rally: usize) {
        let next = event.rallies.get(rally + 1);
        let label = match next {
            Some(next) => t!("championship.next_rally", rally = next.name),
            None => t!("championship.to_result").to_owned(),
        };
        if ui.add_enabled(!self.driving, kit::primary_button(&label, None)).clicked() {
            self.turn_done(env.here, env.profile);
        }
    }

    /// The footer's secondary row at a rally's end: the two practice trials and why they cannot start.
    /// Whether a trial was asked for.
    fn over_trials(&mut self, ui: &mut Ui, env: &Env, event: &Event, rally: usize) -> Option<Request> {
        let mut request = None;
        let next = event.rallies.get(rally + 1);
        if next.is_some() {
            // The game's two trials (`S_YARD_TRIAL`, `S_STAGE_TRIAL`): practice that is not recorded.
            for (label, yard, tip) in [
                (t!("championship.stage_trial"), false, t!("championship.stage_trial_tip")),
                (t!("championship.yard_trial"), true, t!("championship.yard_trial_tip")),
            ] {
                let trial = ui.add_enabled(!self.driving && env.blocker.is_none(), egui::Button::new(label));
                if trial.on_hover_text(tip).clicked() {
                    match self.trial(yard) {
                        Ok(start) => request = Some(Request::Launch(start)),
                        Err(e) => self.status = e,
                    }
                }
            }
            if let Some(issue) = env.blocker.filter(|_| !self.driving) {
                crate::kit::status_dot(ui, WARN, &issue.text);
            }
        }
        request
    }

    /// The rally's result: where the player finished, the points, the podium and the season's fight.
    fn rally_over_ui(&mut self, ui: &mut Ui, event: &Event, rally: usize, lines: &[Standing]) {
        let name = event.rallies.get(rally).map_or(t!("championship.the_rally"), |r| r.name.as_str());
        let out = place(lines).is_none();
        let retired = driven(event, rally).iter().rposition(|(p, _)| p.is_some_and(|p| p.retired)).filter(|_| out);
        let wins = stage_winners(event, rally);
        let mine = wins.iter().filter(|w| **w == Some(None)).count();
        card(ui, |ui| {
            match retired {
                Some(stage) => card_title(ui, &t!("championship.out_of_rally", rally = name, n = stage + 1)),
                None => card_title(ui, &t!("championship.rally_is_over", rally = name)),
            }
            if let Some((at, of)) = place(lines) {
                let finish = t!("championship.finished", place = ordinal(at), drivers = of);
                let points = t!("championship.points_long", count = lines[at - 1].points);
                let text = format!("{finish} · {points}");
                ui.label(RichText::new(text).size(15.0).family(semibold()).color(WARN));
            }
            if let Some(line) = title_line(event).filter(|_| rally + 1 < event.rallies.len()) {
                ui.colored_label(TEXT_2, line);
            }
            if mine > 0 {
                ui.colored_label(TEXT_2, t!("championship.stages_won", won = mine, count = wins.len()));
            }
        });
        podium_ui(ui, event, lines);
    }

    /// The championship's end: the champion or the player's finish, the record and the podium.
    fn event_over_ui(&mut self, ui: &mut Ui, event: &Event, rally: &[Standing], points: Option<&[Standing]>) {
        let season = points.is_some();
        let lines = points.unwrap_or(rally);
        card(ui, |ui| {
            card_title(ui, if season { t!("championship.season_over") } else { t!("championship.over") });
            if let Some(at) = lines.iter().position(|l| l.entrant.is_none()) {
                let total = lines[at].points;
                let text = match (at, season) {
                    (0, true) => t!("championship.champion_with", count = total),
                    (0, false) => t!("championship.you_won").to_owned(),
                    (_, true) => {
                        t!("championship.finished_with", place = ordinal(at + 1), drivers = lines.len(), count = total)
                    }
                    (_, false) if lines[at].total.is_none() => t!("championship.you_retired").to_owned(),
                    (_, false) => t!("championship.finished_end", place = ordinal(at + 1), drivers = lines.len()),
                };
                ui.label(RichText::new(text).size(15.0).family(semibold()).color(WARN));
                if let Some(winner) = lines.first().filter(|l| l.entrant.is_some()) {
                    let who = driver(event, winner.entrant);
                    let line = if season {
                        t!("championship.champion_line", driver = who, count = winner.points)
                    } else {
                        t!("championship.winner_line", driver = who)
                    };
                    ui.colored_label(TEXT_2, line);
                }
                if season {
                    ui.colored_label(TEXT_2, record_line(&record(event, None)));
                }
            }
        });
        if !season {
            podium_ui(ui, event, rally);
        }
    }
}

/// The last stage driven in the turn's rally, while its result is news (not at a welcome or the championship's end).
fn last_stage(event: &Event) -> Option<(usize, usize)> {
    let rally = match event.turn {
        Turn::Stage { rally, stage } if stage > 0 => rally,
        Turn::Service { rally, .. } | Turn::RallyOver { rally } => rally,
        _ => return None,
    };
    let done = driven(event, rally).len();
    Some((rally, done.checked_sub(1)?))
}

/// The time of day a clock reads as.
fn time_word(hours: f32) -> &'static str {
    match hours {
        h if h < 5.5 => t!("championship.time_of_day.night"),
        h if h < 10.0 => t!("championship.time_of_day.morning"),
        h if h < 14.0 => t!("championship.time_of_day.midday"),
        h if h < 17.5 => t!("championship.time_of_day.afternoon"),
        h if h < 20.0 => t!("championship.time_of_day.evening"),
        h if h < 21.5 => t!("championship.time_of_day.dusk"),
        _ => t!("championship.time_of_day.night"),
    }
}

/// The player's place in the start order: "14th on the road", none without a road order.
fn road_place(event: &Event, rally: usize, stage: usize) -> Option<String> {
    let at = event.start_order(rally, stage).iter().position(Option::is_none)?;
    Some(t!("championship.road.place", place = ordinal(at + 1)))
}

/// The stage card's road line: "14th on the road · worn road", none without a road order.
fn road_line(event: &Event, rally: usize, stage: usize) -> Option<String> {
    let place = road_place(event, rally, stage)?;
    let wear = [t!("championship.road.fresh"), t!("championship.road.used"), t!("championship.road.worn")];
    Some(format!("{place} · {}", wear[event.road_wear(rally, stage) as usize % 3]))
}

/// The bulletins' lines shown without "show all".
const NEWS_SHOWN: usize = 8;

/// The news since the player's last stage: the last few lines, or all of them.
fn bulletins_ui(ui: &mut Ui, title: &str, news: &[String], all: &mut bool) {
    kit::group_label(ui, title, None);
    kit::panel(ui, |rows| {
        let hidden = if *all { 0 } else { news.len().saturating_sub(NEWS_SHOWN) };
        for line in &news[hidden..] {
            rows.full(|ui| _ = ui.add(egui::Label::new(RichText::new(line).color(TEXT_LIST)).wrap()));
        }
        if news.len() > NEWS_SHOWN {
            rows.full(|ui| {
                *all ^= kit::link(ui, if *all { t!("championship.news.fewer") } else { t!("championship.news.all") })
                    .clicked()
            });
        }
    });
}

/// The stage card's rally line: the player's place and the gaps to the drivers either side, "3rd · 4.2 s behind
/// T. Moreau · 6.1 s ahead of D. Novak"; none while the player has no total.
fn rivals_line(event: &Event, rally: usize) -> Option<String> {
    let r = rivals(&event.rally_standings(rally))?;
    let mut parts = vec![if r.place == 1 { t!("championship.leading").to_owned() } else { ordinal(r.place) }];
    if let Some((who, by)) = r.ahead {
        parts.push(t!("championship.behind", gap = seconds(by), driver = driver(event, who)));
    }
    if let Some((who, by)) = r.behind {
        parts.push(t!("championship.ahead", gap = seconds(by), driver = driver(event, who)));
    }
    Some(parts.join(" · "))
}

/// The rally's top three with their totals and gaps.
fn podium_ui(ui: &mut Ui, event: &Event, lines: &[Standing]) {
    let best = lines.first().and_then(|l| l.total).unwrap_or(0.0);
    let cols =
        [Col::new("", 30.0, false), Col::new("", 0.0, false), Col::new("", 84.0, true), Col::new("", 70.0, true)];
    let rows = lines
        .iter()
        .take(3)
        .enumerate()
        .map_while(|(at, line)| {
            let total = line.total?;
            Some(Line {
                cells: vec![
                    Cell::num(format!("{}", at + 1), WARN),
                    Cell::text(driver(event, line.entrant), if line.entrant.is_none() { TEXT } else { TEXT_LIST }),
                    Cell::num(clock(total), TEXT),
                    Cell::num(gap(total, best), TEXT_2),
                ],
                you: line.entrant.is_none(),
                tip: None,
            })
        })
        .collect();
    table(ui, "championship-podium", &cols, rows, 200.0);
}

/// The player's season in a line: "2 rally wins · 4 podiums · 11 stage wins · 1 retirement".
fn record_line(r: &Record) -> String {
    let mut parts = vec![
        t!("championship.record.wins", count = r.wins),
        t!("championship.record.podiums", count = r.podiums),
        t!("championship.record.stage_wins", count = r.stage_wins),
    ];
    if r.retirements > 0 {
        parts.push(t!("championship.record.retirements", count = r.retirements));
    }
    parts.join(" · ")
}

/// A season's title fight: the player's place in the points, the gap to the leader (or the lead over second), and the
/// points still to win, "3rd in the season · 12 pts behind H. Weber · 60 pts still to win"; none outside a season or
/// before any points.
pub(super) fn title_line(event: &Event) -> Option<String> {
    let lines = event.points();
    if event.rallies.len() < 2 || lines.iter().all(|l| l.points == 0) {
        return None;
    }
    let at = lines.iter().position(|l| l.entrant.is_none())?;
    let left = (0..event.rallies.len()).filter(|&r| !rally_over(event, r)).count() as u32;
    let bonus = if event.config.power_stage { POWER_POINTS[0] } else { 0 };
    let still = left * (POINTS[0] + bonus);
    let (mine, leader) = (lines[at].points, lines[0].points);
    let mut parts = vec![t!("championship.place_in_season", place = ordinal(at + 1))];
    if at > 0 {
        parts.push(t!("championship.points_behind", count = leader - mine, driver = driver(event, lines[0].entrant)));
    } else if let Some(second) = lines.get(1) {
        parts.push(t!(
            "championship.points_ahead",
            count = mine - second.points,
            driver = driver(event, second.entrant)
        ));
    }
    if left > 0 {
        parts.push(t!("championship.points_left", count = still));
    }
    Some(parts.join(" · "))
}
