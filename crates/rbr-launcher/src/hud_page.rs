//! The HUD page: what shows while driving, and the pace notes on the screen.

use egui::DragValue;
use rbr_render::hud::layout::{Layout, SCALES};
use rbr_render::hud::model::STACK_MAX;
use rbr_render::hud::options::Options;
use rbr_render::hud::pace::{CardMode, PaceCard, CARD_SCALES};
use rbr_render::hud::{Part, Parts};

use crate::settings::keys::{on_off, text, Keys, Line};
use crate::settings_page::label_cell;
use crate::{kit, responsive, Form};

/// Each HUD part's hover tip, by [`Part::ALL`].
const PART_TIPS: [&str; Part::ALL.len()] = [
    "The race time and its penalties",
    "The progress bar with the splits, the distance driven and the distance to go",
    "The symbol of each call at the top",
    "The time and difference as each split is passed, and the running gap to the ghost",
    "The rev dial, which flashes at the shift point, with the gear, speed, revs, water and turbo",
    "The pedal arcs inside the dial and the steering under it",
    "The lit warning lamps and the damaged parts at the bottom left, shown only when there are any",
    "The stand-still and car-problem messages",
    "Each tyre's temperature and wear beside the dial: green at its best, blue too cold for full grip, red too hot",
    "A running chart of the pedals and the steering over the last 10 seconds",
];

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
        kit::group_label(ui, "HUD", None);
        kit::panel(ui, |rows| {
            rows.switch_row("HUD", Some("Shown while driving"), &mut self.hud.show);

            let tip = "The countdown, false start, wrong way and the finish and result pages always show with the HUD";
            let show = self.hud.show;
            rows.full(|ui| {
                label_cell(ui, 84.0, "Parts").on_hover_text(tip);
                ui.add_enabled_ui(show, |ui| {
                    ui.vertical(|ui| {
                        let parts: Vec<_> = Part::ALL.into_iter().zip(PART_TIPS).collect();
                        for (row, parts) in self.hud.parts.0.chunks_mut(2).zip(parts.chunks(2)) {
                            ui.horizontal(|ui| {
                                for (shown, (part, tip)) in row.iter_mut().zip(parts) {
                                    let cell = egui::Layout::left_to_right(egui::Align::Center);
                                    ui.allocate_ui_with_layout(egui::vec2(150.0, 24.0), cell, |ui| {
                                        ui.set_min_width(150.0);
                                        ui.checkbox(shown, part.label()).on_hover_text(*tip);
                                    });
                                }
                            });
                        }
                    });
                });
            });

            rows.switch_row("FPS counter", Some("At the top right"), &mut self.hud.fps);

            rows.row("Speed unit", |ui| {
                kit::segmented(ui, "speed unit", &mut self.hud.mph, &[(false, "km/h"), (true, "mph")]);
            });
        });
        // Before the next group when they are one above the other.
        ui.add_space(14.0);
    }

    /// The Pace notes group: the card and the stack.
    fn hud_pace_notes(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Pace notes", None);
        kit::panel(ui, |rows| {
            let tip =
                "The call being driven to, in a card under the progress bar for as long as it matters: the way left \
                       to it, and with Card + then the next note when it follows closely";
            rows.row("Pace card", |ui| {
                let modes = CardMode::ALL.map(|m| (m, m.label()));
                kit::segmented(ui, "pace card", &mut self.hud.card.mode, &modes).on_hover_text(tip);
                ui.add(DragValue::new(&mut self.hud.card.scale).range(CARD_SCALES).suffix(" %"));
            });

            let tip = "Classic: the next notes stacked at the right of the screen (0: none)";
            rows.row("Pace stack", |ui| {
                ui.add(DragValue::new(&mut self.hud.stack).range(0..=STACK_MAX).prefix("stack ")).on_hover_text(tip);
            });
        });
    }
}
