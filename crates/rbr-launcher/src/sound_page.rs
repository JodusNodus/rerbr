//! The Sound page: the volumes, and how the car sounds.

use rbr_sound::mixer::Listening;

use crate::settings_page::row_tip;
use crate::{kit, responsive, Form};

/// The loudest sound volume the viewer takes (`viewer --volume`).
pub const MAX_VOLUME: f32 = 4.0;

/// The loudest each sound group takes (`viewer --volumes`).
pub const MAX_GROUP_VOLUME: f32 = 2.0;

impl Form {
    /// The Sound page: the volumes on the left, the car's sound on the right.
    pub fn sound_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("sound").auto_shrink([false, false]).show(ui, |ui| {
            kit::body(ui, |ui| {
                responsive::stacks(ui, responsive::PANE, |ui, group| match group {
                    0 => self.volumes(ui),
                    _ => self.car_sound(ui),
                });
            })
        });
    }

    /// The Volume group: the master volume and each group's, 1 being the game's.
    fn volumes(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Volume", None);
        kit::panel(ui, |rows| {
            let list = [
                ("Overall", "1 is the game's volume", &mut self.volume, MAX_VOLUME),
                (
                    "Engine",
                    "The engine, the gearbox whine, and an FMOD car's whole sound",
                    &mut self.engine_volume,
                    MAX_GROUP_VOLUME,
                ),
                (
                    "Co-driver",
                    "The pace notes, the countdown and the damage calls",
                    &mut self.codriver_volume,
                    MAX_GROUP_VOLUME,
                ),
                (
                    "Effects",
                    "The turbo, pops, impacts, weather and the rest",
                    &mut self.effects_volume,
                    MAX_GROUP_VOLUME,
                ),
                ("Tyres", "Rolling, rumble and gravel", &mut self.tyres_volume, MAX_GROUP_VOLUME),
            ];
            for (label, tip, value, max) in list {
                row_tip(rows, label, tip, |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 70.0).clamp(120.0, 220.0);
                    ui.add(egui::Slider::new(value, 0.0..=max).max_decimals(2)).on_hover_text(tip);
                });
            }
        });
        ui.add_space(4.0);
        kit::hint(ui, "1 is the game's volume. Overall goes up to 4, each group up to 2.");
        // Before the next group when they are one above the other.
        ui.add_space(14.0);
    }

    /// The Car group: as real ones were recorded, and its sounds at their places.
    fn car_sound(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Car", None);
        kit::panel(ui, |rows| {
            let tip =
                "The car as real ones were recorded. In the car: the engine's notes clear of the hiss, gears that whine by \
                       their teeth, single stones and knocks under the floor. From outside: a car that comes and goes, and its \
                       stones landing. Off: the game's sounds";
            row_tip(rows, "Rally sound (experimental)", tip, |ui| {
                kit::segmented(ui, "cabin sound", &mut self.cabin_sound, &[(false, "Off"), (true, "On")])
                    .on_hover_text(tip);
            });
            let tip = "Each of the car's sounds from its place on it: the engine ahead, the exhaust behind, a wheel's \
                       at its corner. Speakers: left and right only. Headphones: also front, back, above and below; \
                       turn off the headset's own surround. Off: the game's mix. For the cockpit view most of all";
            row_tip(rows, "Positional sound (experimental)", tip, |ui| {
                let choices = [
                    (None, "Off"),
                    (Some(Listening::Speakers), "Speakers"),
                    (Some(Listening::Headphones), "Headphones"),
                ];
                kit::segmented(ui, "spatial sound", &mut self.spatial_sound, &choices).on_hover_text(tip);
            });
        });
    }
}
