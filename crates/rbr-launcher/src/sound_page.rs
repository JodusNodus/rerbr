//! The Sound page: the volumes, and what the player listens on.

use rbr_render::options::Args;
use rbr_sound::mixer::Listening;
use rbr_sound::volumes::{Lever, Volumes, CODRIVER, MOST, STEP};

use crate::settings::keys::{on_off, on_off_word, text, Keys, Line};
use crate::settings_page::row_tip;
use crate::{kit, responsive, Form};

/// The page's choices.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sound {
    /// A key for each lever (`viewer --volumes`).
    pub volumes: Volumes,
    /// What the player listens on, for the car's sounds at their places on it (`viewer --spatial`).
    pub spatial: Listening,
    /// The co-driver speaks over the helmets' intercom (`viewer --intercom`).
    pub intercom: bool,
}

impl Sound {
    pub fn read(&self, keys: &Keys) -> Self {
        Sound {
            volumes: read_volumes(keys).unwrap_or(self.volumes),
            spatial: keys.parsed("spatial_sound", Listening::parse).unwrap_or(self.spatial),
            intercom: keys.on_off("intercom").unwrap_or(self.intercom),
        }
    }

    /// The viewer's flags for a drive.
    pub fn args(&self) -> Args {
        Args::default()
            .value("--volumes", Some(self.volumes.list()))
            .changed("--spatial", self.spatial, Listening::name)
            .value("--intercom", self.intercom.then_some("on"))
    }

    /// The viewer's flags for a replay, each one said: they are over the saved drive's.
    pub fn replay_args(&self) -> Args {
        Args::default()
            .value("--spatial", Some(self.spatial.name()))
            .value("--volumes", Some(self.volumes.list()))
            .value("--intercom", Some(on_off_word(self.intercom)))
    }

    pub fn lines(&self) -> Vec<Line> {
        let mut lines = Lever::ALL.map(|lever| (lever.key(), text(self.volumes[lever]))).to_vec();
        lines.extend([("spatial_sound", text(self.spatial.name())), ("intercom", on_off(self.intercom))]);
        lines
    }
}

/// The volumes, none without a single one. A file of before the levers has four besides the overall one, the
/// co-driver's without the trim that voice has now, the effects' for what is the knocks and the surroundings, the
/// tyres' for the road.
fn read_volumes(keys: &Keys) -> Option<Volumes> {
    let gain = |key: &str| {
        let most = MOST as f32 / 100.0;
        keys.number(key).filter(|v: &f32| v.is_finite() && *v >= 0.0).map(|v| v.min(most))
    };
    let old = keys.get(Lever::Road.key()).is_none();
    let mut volumes = Volumes::default();
    let mut any = false;
    for lever in Lever::ALL {
        let key = match lever {
            Lever::Gears if old => "engine_volume",
            Lever::Road if old => "tyres_volume",
            Lever::Knocks | Lever::Surroundings if old => "effects_volume",
            _ => lever.key(),
        };
        let Some(gain) = gain(key) else { continue };
        any = true;
        volumes[lever] = gain;
        if old {
            let own = if lever == Lever::CoDriver { gain / CODRIVER } else { gain };
            volumes.set_percent(lever, (own * 100.0 / STEP as f32).round() as i32 * STEP);
        }
    }
    any.then_some(volumes)
}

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
                    let mut percent = self.sound.volumes.percent(lever);
                    let slider = egui::Slider::new(&mut percent, 0..=MOST).step_by(f64::from(STEP)).suffix(" %");
                    if ui.add(slider).on_hover_text(lever.covers()).changed() {
                        self.sound.volumes.set_percent(lever, percent);
                    }
                });
            }
            rows.full(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let changed = self.sound.volumes != Volumes::default();
                    if ui.add_enabled(changed, egui::Button::new("Reset to 100 %")).clicked() {
                        self.sound.volumes = Volumes::default();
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
                kit::segmented(ui, "listening", &mut self.sound.spatial, &choices).on_hover_text(tip);
            });
        });
        if self.sound.spatial == Listening::Headphones {
            ui.add_space(4.0);
            kit::hint(ui, "Turn off the headset's own surround sound: the game does it now. Not for speakers.");
        }
    }
}
