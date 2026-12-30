//! The Display page: the driving window, its frames and HDR, the camera, and the screens the player drives on
//! (`screen_page`), which the field of view can follow.

use egui::ComboBox;
use rbr_lang::t;
use rbr_render::camera_prefs;
use rbr_render::coords;
use rbr_render::hud::camera_page::percent;
use rbr_render::options::Args;
use rbr_render::playback::CHASE_FOV_DEGREES;
use rbr_render::present::Present;

use crate::pages::combo;
use crate::screen_page::Screens;
use crate::settings::keys::{on_off, text, Keys, Line};
use crate::settings_page::{label_cell, row_tip};
use crate::{kit, responsive, Form};

/// A frame presentation's label and hover tip (`viewer --present`). macOS offers vsync and uncapped only
/// ([`Present::OFFERED`]), vsync the default.
fn present_label(present: Present) -> (&'static str, &'static str) {
    let mac = cfg!(target_os = "macos");
    match present {
        Present::Mailbox => (t!("display.present.fast"), t!("display.present.fast_tip")),
        Present::Fifo if mac => (t!("display.present.vsync_recommended"), t!("display.present.vsync_mac_tip")),
        Present::Fifo => (t!("display.present.vsync"), t!("display.present.vsync_tip")),
        Present::Immediate if mac => (t!("display.present.uncapped"), t!("display.present.uncapped_mac_tip")),
        Present::Immediate => (t!("display.present.uncapped_may_tear"), t!("display.present.uncapped_tip")),
    }
}

/// The frame caps offered, frames a second (`viewer --max-fps`); 0, the first, is none.
pub const FRAME_CAPS: [u32; 7] = [0, 30, 60, 90, 120, 144, 240];

/// The HDR paper whites offered, cd/m2 (`viewer --hdr-paper-white`); 0, the first, is the display's.
pub const HDR_PAPER_WHITES: [u32; 10] = [0, 80, 100, 120, 160, 203, 240, 280, 320, 400];
/// The HDR peaks offered, cd/m2 (`viewer --hdr-peak`); 0, the first, is the display's.
pub const HDR_PEAKS: [u32; 8] = [0, 400, 600, 800, 1000, 1400, 2000, 4000];

/// The driving window, its frames and HDR, and the camera's field of view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    /// The window's size when it does not fill the monitor (`viewer --size`).
    pub size: (u32, u32),
    /// Every view's horizontal field of view, degrees (`viewer --fov`).
    pub fov: f32,
    /// The chase view's (`viewer --chase-fov`).
    pub chase_fov: f32,
    pub present: Present,
    /// One of [`FRAME_CAPS`].
    pub max_fps: u32,
    /// The window fills the monitor (`viewer --fullscreen`).
    pub fullscreen: bool,
    /// Fullscreen's resolution (`viewer --resolution`), one of [`fullscreen_sizes`]; none: native.
    pub fullscreen_size: Option<(u32, u32)>,
    /// The window shows the highlights past an HDR display's SDR white (`viewer --hdr`).
    pub hdr: bool,
    /// HDR10's and scRGB's paper white, one of [`HDR_PAPER_WHITES`], and peak, one of [`HDR_PEAKS`].
    pub hdr_paper_white: u32,
    pub hdr_peak: u32,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            size: (1280, 720),
            fov: coords::FOV_DEGREES,
            chase_fov: CHASE_FOV_DEGREES,
            present: Present::default(),
            max_fps: 0,
            fullscreen: true,
            fullscreen_size: None,
            hdr: false,
            hdr_paper_white: 0,
            hdr_peak: 0,
        }
    }
}

impl Display {
    pub fn read(&self, keys: &Keys) -> Self {
        let resolution = |text: &str| match text {
            "native" => Some(None),
            size => parse_size(size).map(Some),
        };
        Display {
            size: keys.parsed("size", parse_size).unwrap_or(self.size),
            fov: keys.ranged("fov", coords::FOV_RANGE_DEGREES).unwrap_or(self.fov),
            chase_fov: keys.ranged("chase_fov", coords::FOV_RANGE_DEGREES).unwrap_or(self.chase_fov),
            present: keys.parsed("present", Present::parse).map_or(self.present, Present::offered),
            max_fps: keys.offered("max_fps", &FRAME_CAPS).unwrap_or(self.max_fps),
            fullscreen: keys.on_off("fullscreen").unwrap_or(self.fullscreen),
            fullscreen_size: keys.parsed("fullscreen_size", resolution).unwrap_or(self.fullscreen_size),
            hdr: keys.on_off("hdr").unwrap_or(self.hdr),
            hdr_paper_white: keys.offered("hdr_paper_white", &HDR_PAPER_WHITES).unwrap_or(self.hdr_paper_white),
            hdr_peak: keys.offered("hdr_peak", &HDR_PEAKS).unwrap_or(self.hdr_peak),
        }
    }

    /// The viewer's flags for the view, the frames, the window and HDR: `fov` is the in-car views', and only a `single`
    /// screen takes a resolution.
    pub fn args(&self, fov: f32, single: bool) -> [Args; 4] {
        let resolution = self.fullscreen_size.filter(|_| self.fullscreen && single);
        let nits = |nits: u32| Some(nits).filter(|nits| self.hdr && *nits > 0);
        [
            Args::default()
                .value("--size", Some(size_text(self.size)))
                .value("--fov", Some(fov))
                .value("--chase-fov", Some(self.chase_fov)),
            Args::default()
                .value("--present", Some(self.present.name()))
                .value("--max-fps", Some(self.max_fps).filter(|fps| *fps > 0)),
            Args::default().switch("--fullscreen", self.fullscreen).value("--resolution", resolution.map(size_text)),
            Args::default()
                .switch("--hdr", self.hdr)
                .value("--hdr-paper-white", nits(self.hdr_paper_white))
                .value("--hdr-peak", nits(self.hdr_peak)),
        ]
    }

    /// The view's, the frames', the window's and HDR's.
    pub fn lines(&self) -> [Vec<Line>; 4] {
        [
            vec![("size", text(size_text(self.size))), ("fov", text(self.fov)), ("chase_fov", text(self.chase_fov))],
            vec![("present", text(self.present.name())), ("max_fps", text(self.max_fps))],
            vec![
                ("fullscreen", on_off(self.fullscreen)),
                ("fullscreen_size", text(self.fullscreen_size.map_or_else(|| "native".to_owned(), size_text))),
            ],
            vec![
                ("hdr", on_off(self.hdr)),
                ("hdr_paper_white", text(self.hdr_paper_white)),
                ("hdr_peak", text(self.hdr_peak)),
            ],
        ]
    }
}

fn size_text((w, h): (u32, u32)) -> String {
    format!("{w}x{h}")
}

/// Parses `WxH`.
fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// The HDR switch's hint and hover text on this platform: what it needs to show.
fn hdr_text() -> (&'static str, &'static str) {
    if cfg!(target_os = "macos") {
        (t!("display.hdr.hint_mac"), t!("display.hdr.tip_mac"))
    } else if cfg!(target_os = "windows") {
        (t!("display.hdr.hint_windows"), t!("display.hdr.tip_windows"))
    } else {
        (t!("display.hdr.hint_linux"), t!("display.hdr.tip_linux"))
    }
}

/// An HDR level's label: `auto` for 0 (the display's), else its cd/m2.
fn nits_label(nits: u32, auto: &str) -> String {
    match nits {
        0 => auto.to_owned(),
        nits => format!("{nits} nits"),
    }
}

/// A frame cap's label.
fn cap_label(fps: u32) -> String {
    match fps {
        0 => t!("common.off").into(),
        fps => format!("{fps} fps"),
    }
}

/// A whole-number slider with its unit `suffix` and hover `tip`: full width when there is room, narrower in a
/// narrow column.
pub(crate) fn slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    tip: &str,
) {
    ui.spacing_mut().slider_width = (ui.available_width() - 70.0).clamp(100.0, 180.0);
    ui.add(egui::Slider::new(value, range).step_by(1.0).fixed_decimals(0).suffix(suffix)).on_hover_text(tip);
}

/// A slider over a whole percentage of the in-car views' choices, in the pause menu's steps and words.
fn percent_slider(ui: &mut egui::Ui, value: &mut u8) {
    ui.spacing_mut().slider_width = (ui.available_width() - 70.0).clamp(100.0, 180.0);
    let number = |text: &str| match text.trim().trim_end_matches('%').trim_end() {
        off if off.to_lowercase() == t!("common.off").to_lowercase() => Some(0.0),
        number => number.parse().ok(),
    };
    ui.add(
        egui::Slider::new(value, 0..=100)
            .step_by(f64::from(camera_prefs::PERCENT_STEP))
            .custom_formatter(|v, _| percent(v as u8))
            .custom_parser(number),
    );
}

impl Form {
    /// The Display page: the driving window and the camera on the left, the player's screens on the right.
    pub fn display_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("display").auto_shrink([false, false]).show(ui, |ui| {
            kit::body(ui, |ui| {
                responsive::stacks(ui, responsive::PANE, |ui, group| match group {
                    0 => {
                        self.display_fields(ui);
                        ui.add_space(14.0);
                        self.camera_fields(ui);
                    }
                    _ => self.screen_fields(ui),
                });
            })
        });
    }

    /// The Display group: the window, its frames and HDR.
    fn display_fields(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, t!("display.title"), None);
        kit::panel(ui, |rows| {
            let tip = t!("display.fullscreen_tip");
            rows.switch_row(t!("display.fullscreen"), None, &mut self.display.fullscreen).on_hover_text(tip);

            let fullscreen = self.display.fullscreen;
            let tip =
                if fullscreen { t!("display.resolution_fullscreen_tip") } else { t!("display.resolution_window_tip") };
            let single = self.screen.screens() == Screens::Single;
            row_tip(rows, t!("display.resolution"), tip, |ui| {
                if !fullscreen {
                    ComboBox::from_id_salt("size").height(320.0).selected_text(size_label(self.display.size)).show_ui(
                        ui,
                        |ui| {
                            for &size in &self.sizes {
                                ui.selectable_value(&mut self.display.size, size, size_label(size));
                            }
                        },
                    );
                    return;
                }
                ui.add_enabled_ui(single, |ui| {
                    let label = |size: Option<(u32, u32)>| match (size, self.monitor) {
                        (Some(size), _) => format!("{}p ({})", size.1, size_label(size)),
                        (None, Some(monitor)) => t!("display.native_size", size = size_label(monitor)),
                        (None, None) => t!("display.native").to_owned(),
                    };
                    let selected = label(self.display.fullscreen_size);
                    let mut chosen = self.display.fullscreen_size;
                    ComboBox::from_id_salt("fullscreen size").height(320.0).selected_text(selected).show_ui(ui, |ui| {
                        for size in std::iter::once(None).chain(fullscreen_sizes(self.monitor).into_iter().map(Some)) {
                            ui.selectable_value(&mut chosen, size, label(size));
                        }
                    });
                    self.display.fullscreen_size = chosen;
                });
            });

            let (label, tip) = present_label(self.display.present);
            row_tip(rows, t!("display.frame_rate"), t!("display.frame_rate_tip"), |ui| {
                let tip_cap = t!("display.frame_cap_tip");
                combo(ui, "frame cap", None, &mut self.display.max_fps, &FRAME_CAPS, |fps| match fps {
                    0 => t!("display.no_cap").into(),
                    fps => cap_label(fps),
                })
                .on_hover_text(tip_cap);
                ComboBox::from_id_salt("present")
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for &present in Present::OFFERED {
                            let (label, tip) = present_label(present);
                            ui.selectable_value(&mut self.display.present, present, label).on_hover_text(tip);
                        }
                    })
                    .response
                    .on_hover_text(tip);
            });

            if rbr_render::hdr_output::offered() {
                self.hdr_rows(rows);
            }
        });
    }

    /// The Camera group: the fields of view, the horizon lock, the shake and what the cockpit shows.
    fn camera_fields(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, t!("display.camera.title"), None);
        kit::panel(ui, |rows| {
            let tip = t!("display.camera.field_of_view_tip");
            match self.matched_fov() {
                Some(fov) => {
                    let tip = t!("display.camera.field_of_view_matched_tip");
                    let mut shown = fov.round();
                    rows.row(t!("display.camera.field_of_view"), |ui| {
                        ui.add_enabled_ui(false, |ui| slider(ui, &mut shown, coords::FOV_RANGE_DEGREES, "°", tip));
                    });
                }
                None => rows.row(t!("display.camera.field_of_view"), |ui| {
                    slider(ui, &mut self.display.fov, coords::FOV_RANGE_DEGREES, "°", tip)
                }),
            }

            let tip = t!("display.camera.chase_field_of_view_tip");
            rows.row(t!("display.camera.chase_field_of_view"), |ui| {
                slider(ui, &mut self.display.chase_fov, coords::FOV_RANGE_DEGREES, "°", tip)
            });

            let mut cockpit = self.cockpit;
            let lock = t!("display.camera.lock_to_horizon_tip");
            let shake = t!("display.camera.shake_tip");
            let read_only = self.read_only;
            rows.disabled_if(read_only, |rows| {
                for (label, value, tip) in [
                    (t!("display.camera.lock_to_horizon"), &mut cockpit.lock, lock),
                    (t!("display.camera.shake"), &mut cockpit.shake, shake),
                ] {
                    rows.row(label, |ui| ui.scope(|ui| percent_slider(ui, value)).response).on_hover_text(tip);
                }
            });

            let tip = t!("display.camera.cockpit_shows_tip");
            rows.disabled_if(read_only, |rows| {
                rows.full(|ui| {
                    label_cell(ui, 110.0, t!("display.camera.cockpit_shows")).on_hover_text(tip);
                    ui.horizontal_wrapped(|ui| {
                        let choices = [
                            (&mut cockpit.driver, t!("display.camera.drivers_arms")),
                            (&mut cockpit.codriver, t!("display.camera.codriver")),
                            (&mut cockpit.wheel, t!("display.camera.steering_wheel")),
                        ];
                        for (on, label) in choices {
                            ui.checkbox(on, label).on_hover_text(tip);
                        }
                    });
                });
            });
            if self.read_only {
                cockpit = self.cockpit;
            }
            if cockpit != self.cockpit {
                self.cockpit = cockpit;
                if let Err(e) = self.edit_camera(|prefs| prefs.cockpit = cockpit) {
                    self.status = e;
                }
            }

            rows.row(t!("display.camera.cameras"), |ui| self.camera_row(ui));
        });
        // Before the next group when they are one above the other.
        ui.add_space(14.0);
    }

    /// The HDR switch and, on Windows and Linux with it on, the paper white and the peak (macOS's extended dynamic
    /// range follows the display's brightness by itself).
    fn hdr_rows(&mut self, rows: &mut kit::Rows) {
        let (hint, tip) = hdr_text();
        rows.switch_row(t!("display.hdr.title"), Some(hint), &mut self.display.hdr).on_hover_text(tip);
        if !self.display.hdr || cfg!(target_os = "macos") {
            return;
        }
        let windows = cfg!(target_os = "windows");
        let standard = rbr_render::hdr_output::PAPER_WHITE;
        let (auto, tip) = if windows {
            (t!("display.hdr.windows_brightness").to_owned(), t!("display.hdr.paper_white_windows_tip"))
        } else {
            (t!("display.hdr.standard", nits = standard), t!("display.hdr.paper_white_tip"))
        };
        row_tip(rows, t!("display.hdr.paper_white"), tip, |ui| {
            combo(ui, "hdr paper white", None, &mut self.display.hdr_paper_white, &HDR_PAPER_WHITES, |n| {
                nits_label(n, &auto)
            })
            .on_hover_text(tip);
        });
        let peak = rbr_render::hdr_output::PEAK;
        let (auto, tip) = if windows {
            (t!("display.hdr.display_peak").to_owned(), t!("display.hdr.peak_windows_tip"))
        } else {
            (t!("display.hdr.standard", nits = peak), t!("display.hdr.peak_tip"))
        };
        row_tip(rows, t!("display.hdr.peak"), tip, |ui| {
            combo(ui, "hdr peak", None, &mut self.display.hdr_peak, &HDR_PEAKS, |n| nits_label(n, &auto))
                .on_hover_text(tip);
        });
    }

    /// The Cameras row: the driving window's camera keys, and "Reset this car's cameras" (its nudges in the
    /// settings file's `[camera]` section, `rbr_render::camera_prefs`).
    fn camera_row(&mut self, ui: &mut egui::Ui) {
        let Some(car) = self.car() else { return };
        let key = car.key.clone();
        let reset = ui
            .add_enabled(!self.read_only, egui::Button::new(t!("display.camera.reset")))
            .on_hover_text(t!("display.camera.reset_tip"));
        if reset.clicked() {
            let mut had = false;
            let reset = self.edit_camera(|prefs| {
                had = prefs.cars.contains_key(&key);
                prefs.set_nudges(&key, [Default::default(); 4]);
            });
            self.status = match reset {
                Ok(()) if had => t!("display.camera.were_reset", car = car.name),
                Ok(()) => t!("display.camera.not_adjusted", car = car.name),
                Err(e) => e,
            };
        }
    }

    /// Changes the settings file's `[camera]` section by `change`, the rest of the file kept.
    fn edit_camera(&self, change: impl FnOnce(&mut camera_prefs::CameraPrefs)) -> Result<(), String> {
        let edit = |file: &str| {
            let mut prefs = camera_prefs::CameraPrefs::parse(file);
            change(&mut prefs);
            prefs.replace_in(file)
        };
        rbr_formats::saves::edit_text(&self.paths.settings, edit)
            .map_err(|e| format!("{}: {e}", self.paths.settings.display()))
    }
}

fn size_label((w, h): (u32, u32)) -> String {
    format!("{w} x {h}")
}

/// Fullscreen's resolutions below the monitor's (`viewer --resolution`): the common heights in its shape, largest
/// first; 16:9 while the monitor is unknown.
pub fn fullscreen_sizes(monitor: Option<(u32, u32)>) -> Vec<(u32, u32)> {
    let (width, height) = monitor.unwrap_or((3840, 2160));
    let width_at =
        |side: u32| ((u64::from(width) * u64::from(side) + u64::from(height) / 2) / u64::from(height.max(1))) as u32;
    [2160, 1440, 1080, 900, 720].into_iter().filter(|&side| side < height).map(|side| (width_at(side), side)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_passes_the_levels_set_and_leaves_auto_to_the_display() {
        let args = |hdr, hdr_paper_white, hdr_peak| {
            let [.., args] = Display { hdr, hdr_paper_white, hdr_peak, ..Display::default() }.args(65.0, true);
            args.0.join(" ")
        };
        assert_eq!(args(false, 240, 600), "");
        assert_eq!(args(true, 0, 0), "--hdr");
        assert_eq!(args(true, 240, 600), "--hdr --hdr-paper-white 240 --hdr-peak 600");
        assert_eq!(args(true, 0, 1000), "--hdr --hdr-peak 1000");
    }

    #[test]
    fn fullscreen_sizes_keep_the_monitor_shape() {
        assert_eq!(
            fullscreen_sizes(Some((5120, 2880))),
            [(3840, 2160), (2560, 1440), (1920, 1080), (1600, 900), (1280, 720)]
        );
        assert_eq!(fullscreen_sizes(Some((2560, 1600))), [(2304, 1440), (1728, 1080), (1440, 900), (1152, 720)]);
        assert_eq!(fullscreen_sizes(None)[0], (2560, 1440));
    }
}
