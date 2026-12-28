//! The Sound page: the volumes, and what the player listens on.

use rbr_sound::mixer::Listening;
use rbr_sound::volumes::{Lever, Volumes, MOST, STEP};

use crate::settings_page::row_tip;
use crate::{kit, responsive, Form};

impl Form {
    /// The Sound page: the volumes on the left, the listening on the right.
    pub fn sound_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("sound").auto_shrink([false, false]).show(ui, |ui| {
            kit::body(ui, |ui| {
                responsive::stacks(ui, responsive::PANE, |ui, group| match group {
                    0 => self.volumes(ui),
                    _ => self.listening(ui),
                });
            })
        });
    }

    /// The Volume group: a slider for each lever, in percent, and one button back to 100 %.
    fn volumes(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Volume", None);
        kit::panel(ui, |rows| {
            for lever in Lever::ALL {
                row_tip(rows, lever.name(), lever.covers(), |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 70.0).clamp(120.0, 220.0);
                    let mut percent = self.volumes.percent(lever);
                    let slider = egui::Slider::new(&mut percent, 0..=MOST).step_by(f64::from(STEP)).suffix(" %");
                    if ui.add(slider).on_hover_text(lever.covers()).changed() {
                        self.volumes.set_percent(lever, percent);
                    }
                });
            }
            rows.full(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let changed = self.volumes != Volumes::default();
                    if ui.add_enabled(changed, egui::Button::new("Reset to 100 %")).clicked() {
                        self.volumes = Volumes::default();
                    }
                });
            });
        });
        ui.add_space(4.0);
        kit::hint(ui, "To set them by ear, pause a drive and open Sound: your last seconds play while you move them.");
        // Before the next group when they are one above the other.
        ui.add_space(14.0);
    }

    /// The Listening group: speakers or headphones.
    fn listening(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Listening", None);
        kit::panel(ui, |rows| {
            let tip =
                "You hear each of the car's sounds from its place: the engine where the car has it, the exhaust behind, a wheel \
                       at its corner. Speakers: from the left and right. Headphones: also from the front, back, above \
                       and below";
            row_tip(rows, "Listening on", tip, |ui| {
                let choices = Listening::ALL.map(|listening| (listening, listening.label()));
                kit::segmented(ui, "listening", &mut self.spatial_sound, &choices).on_hover_text(tip);
            });
        });
        if self.spatial_sound == Listening::Headphones {
            ui.add_space(4.0);
            kit::hint(ui, "Turn off the headset's own surround sound: the game does it now. Not for speakers.");
        }
    }
}
