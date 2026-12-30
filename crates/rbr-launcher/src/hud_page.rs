//! The HUD page: what shows while driving, and the pace notes on the screen.

use egui::DragValue;
use rbr_lang::t;
use rbr_render::hud::layout::{Layout, SCALES};
use rbr_render::hud::model::STACK_MAX;
use rbr_render::hud::options::Options;
use rbr_render::hud::pace::{CardMode, PaceCard, CARD_SCALES};
use rbr_render::hud::{Part, Parts};

use crate::settings::keys::{on_off, text, Keys, Line};
use crate::settings_page::label_cell;
use crate::{kit, responsive, Form};

/// A HUD part's hover tip.
fn part_tip(part: Part) -> &'static str {
    match part {
        Part::Clock => t!("hud.tips.race_time"),
        Part::Progress => t!("hud.tips.progress"),
        Part::Pace => t!("hud.tips.pace_notes"),
        Part::Splits => t!("hud.tips.splits"),
        Part::Dash => t!("hud.tips.dial"),
        Part::Inputs => t!("hud.tips.inputs"),
        Part::Car => t!("hud.tips.car_status"),
        Part::Messages => t!("hud.tips.messages"),
        Part::Tyres => t!("hud.tips.tyres"),
        Part::Trace => t!("hud.tips.trace"),
    }
}

pub fn read(hud: &Options, keys: &Keys) -> Options {
    Options {
        show: keys.on_off("hud").unwrap_or(hud.show),
        mph: keys.one_of("units", &[false, true], units).unwrap_or(hud.mph),
        fps: keys.on_off("fps").unwrap_or(hud.fps),
        stack: keys.ranged("pace_stack", 0..=STACK_MAX).unwrap_or(hud.stack),
        card: PaceCard {
            mode: keys.one_of("pace_card", &CardMode::ALL, CardMode::name).unwrap_or(hud.card.mode),
            scale: keys.ranged("pace_card_scale", CARD_SCALES).unwrap_or(hud.card.scale),
        },
        parts: match (keys.get("hud_hide"), keys.get("hud_show")) {
            (None, None) => None,
            (hide, show) => Parts::hiding(&hide.unwrap_or_default())
                .and_then(|parts| parts.with(&show.unwrap_or_default(), true))
                .ok(),
        }
        .unwrap_or(hud.parts),
        layout: match (keys.get("hud_layout"), keys.number::<u16>("hud_scale")) {
            (None, None) => None,
            (list, scale) => Layout::parse(&list.unwrap_or_default())
                .map(|layout| Layout { scale: scale.filter(|s| SCALES.contains(s)).unwrap_or(100), ..layout })
                .ok(),
        }
        .unwrap_or(hud.layout),
    }
}

/// The HUD, its units and pace notes, then its parts' places.
pub fn lines(hud: &Options) -> [Vec<Line>; 2] {
    let scale = |percent: u16| Some(percent).filter(|percent| *percent != 100).and_then(text);
    [
        vec![
            ("hud", on_off(hud.show)),
            ("units", text(units(hud.mph))),
            ("fps", on_off(hud.fps)),
            ("pace_stack", text(hud.stack)),
            ("pace_card", text(hud.card.mode.name())),
            ("pace_card_scale", scale(hud.card.scale)),
        ],
        vec![
            ("hud_hide", hud.parts.hidden()),
            ("hud_show", hud.parts.shown()),
            ("hud_scale", scale(hud.layout.scale)),
            ("hud_layout", hud.layout.list()),
        ],
    ]
}

fn units(mph: bool) -> &'static str {
    if mph {
        "mph"
    } else {
        "kmh"
    }
}

impl Form {
    /// The HUD page: the HUD and its parts on the left, the pace notes on the right.
    pub fn hud_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("hud").auto_shrink([false, false]).show(ui, |ui| {
            kit::body(ui, |ui| {
                responsive::stacks(ui, responsive::PANE, |ui, group| match group {
                    0 => self.hud_parts(ui),
                    _ => self.hud_pace_notes(ui),
                });
            })
        });
    }

    /// The HUD group: the switch, the parts, the FPS counter and the speed unit.
    fn hud_parts(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, t!("hud.title"), None);
        kit::panel(ui, |rows| {
            rows.switch_row(t!("hud.title"), Some(t!("hud.shown_while_driving")), &mut self.hud.show);

            let tip = t!("hud.parts_tip");
            let show = self.hud.show;
            rows.full(|ui| {
                label_cell(ui, 84.0, t!("hud.parts")).on_hover_text(tip);
                ui.add_enabled_ui(show, |ui| {
                    ui.vertical(|ui| {
                        for (row, parts) in self.hud.parts.0.chunks_mut(2).zip(Part::ALL.chunks(2)) {
                            ui.horizontal(|ui| {
                                for (shown, part) in row.iter_mut().zip(parts) {
                                    let cell = egui::Layout::left_to_right(egui::Align::Center);
                                    ui.allocate_ui_with_layout(egui::vec2(150.0, 24.0), cell, |ui| {
                                        ui.set_min_width(150.0);
                                        ui.checkbox(shown, part.label()).on_hover_text(part_tip(*part));
                                    });
                                }
                            });
                        }
                    });
                });
            });

            rows.switch_row(t!("hud.fps_counter"), Some(t!("hud.at_the_top_right")), &mut self.hud.fps);

            rows.row(t!("hud.speed_unit"), |ui| {
                kit::segmented(ui, "speed unit", &mut self.hud.mph, &[(false, "km/h"), (true, "mph")]);
            });
        });
        // Before the next group when they are one above the other.
        ui.add_space(14.0);
    }

    /// The Pace notes group: the card and the stack.
    fn hud_pace_notes(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, t!("hud.pace_notes"), None);
        kit::panel(ui, |rows| {
            let tip = t!("hud.pace_card_tip");
            rows.row(t!("hud.pace_card"), |ui| {
                let modes = CardMode::ALL.map(|m| (m, m.label()));
                kit::segmented(ui, "pace card", &mut self.hud.card.mode, &modes).on_hover_text(tip);
                ui.add(DragValue::new(&mut self.hud.card.scale).range(CARD_SCALES).suffix(" %"));
            });

            let tip = t!("hud.pace_stack_tip");
            rows.row(t!("hud.pace_stack"), |ui| {
                ui.add(
                    DragValue::new(&mut self.hud.stack).range(0..=STACK_MAX).prefix(format!("{} ", t!("hud.stack"))),
                )
                .on_hover_text(tip);
            });
        });
    }
}
