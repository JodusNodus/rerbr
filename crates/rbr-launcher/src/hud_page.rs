//! The HUD page: what shows while driving, and the pace notes on the screen.

use egui::DragValue;
use rbr_render::hud::layout::Layout;
use rbr_render::hud::model::STACK_MAX;
use rbr_render::hud::pace::{CardMode, PaceCard, CARD_SCALES};
use rbr_render::hud::{Part, Parts};

use crate::settings_page::label_cell;
use crate::{kit, responsive, Form};

/// The HUD's options (`viewer --no-hud`, `--mph`, `--fps`, `--pace-stack`, `--hud-hide`, `--hud-show`), and the
/// cockpit's working dials (`--no-dials`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudChoice {
    pub show: bool,
    pub mph: bool,
    pub fps: bool,
    /// The pace stack's notes, 0 to 8 (the game's `PN_STACK` stops at 4; 0, its default, hides it).
    pub stack: u8,
    /// The pace card (`--pace-card`, `--pace-card-scale`).
    pub card: PaceCard,
    /// The working dials of the RSF cars with RBRHUD gauges in the install (on by default).
    pub dials: bool,
    /// The HUD's parts shown (all but the telemetry by default).
    pub parts: Parts,
    /// Where they stand and how large (`--hud-layout`, `--hud-scale`), set on the pause menu's HUD page while
    /// driving and passed on from the file.
    pub layout: Layout,
}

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

impl Default for HudChoice {
    fn default() -> Self {
        HudChoice {
            show: true,
            mph: false,
            fps: false,
            stack: 0,
            card: PaceCard::default(),
            dials: true,
            parts: Parts::default(),
            layout: Layout::default(),
        }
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

    /// The HUD group: the switch, the parts, the working dials and the speed unit.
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

            let tip = "Needles, lights and displays that follow the car in the cockpit, from the RBRHUD gauges in the \
                       RSF install";
            rows.switch_row("Working dials", Some("RSF cars"), &mut self.hud.dials).on_hover_text(tip);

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
