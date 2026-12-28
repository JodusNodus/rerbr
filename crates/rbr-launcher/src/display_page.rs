//! The Display page: the driving window, its frames and HDR, the camera, and the screens the player drives on
//! (`screen_page`), which the field of view can follow.

use egui::ComboBox;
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
        Present::Mailbox => (
            "Fast, no tearing (recommended)",
            "Shows the newest frame at each refresh: no tearing, and no wait for the refresh (where the system has no \
             such mode, this is vsync)",
        ),
        Present::Fifo if mac => (
            "Vsync (recommended)",
            "Each frame waits for the display's refresh: no tearing, and no more frames drawn than the display shows \
             (macOS has no tear-free mode without the wait)",
        ),
        Present::Fifo => {
            ("Vsync", "Each frame waits for the display's refresh: a frame just too slow for one refresh waits for two")
        }
        Present::Immediate if mac => (
            "Uncapped",
            "Shows each frame as soon as it is drawn: the lowest lag, with the GPU drawing as many frames as it can \
             (the frame cap holds it to the display's rate); fullscreen, it may tear",
        ),
        Present::Immediate => (
            "Uncapped (may tear)",
            "Shows each frame as soon as it is drawn: the lowest lag, but it tears where the compositor allows tearing \
             (Hyprland with an immediate window rule); elsewhere it shows like the fast mode",
        ),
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
        (
            "Highlights past the display's white",
            "On a display with extended dynamic range (a MacBook Pro's, a Pro Display XDR, an HDR monitor with High \
             Dynamic Range on in System Settings) the sun, the lamps and their glints show brighter than its white, \
             as far as its brightness allows; the rest of the frame and the HUD show as without. Elsewhere the \
             drive shows as without it",
        )
    } else if cfg!(target_os = "windows") {
        (
            "Needs Use HDR on in Windows' display settings",
            "On an HDR display the sun, the lamps and their glints show brighter than its white (HDR10); the rest \
             of the frame and the HUD show as without. Turn on Use HDR in Settings, System, Display first: without \
             it the drive shows SDR and its loading screen says so",
        )
    } else {
        (
            "Needs a Wayland desktop with HDR on",
            "On an HDR display the sun, the lamps and their glints show brighter than its white (HDR10); the rest \
             of the frame and the HUD show as without. It needs a Wayland session with HDR on in the display \
             settings (KDE Plasma 6, GNOME 48 or later) or gamescope, and a driver with HDR (a recent Mesa). \
             Elsewhere (X11) the drive shows SDR and its loading screen says so",
        )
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
        0 => "Off".into(),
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
        off if off.eq_ignore_ascii_case("off") => Some(0.0),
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
        kit::group_label(ui, "Display", None);
        kit::panel(ui, |rows| {
            let tip = "Fills the monitor, borderless: the compositor can show the frames directly";
            rows.switch_row("Fullscreen", None, &mut self.display.fullscreen).on_hover_text(tip);

            let fullscreen = self.display.fullscreen;
            let tip = if fullscreen {
                "The frame's size, stretched to fill the monitor: below Native the frames are cheaper and softer, the \
                 HUD stays sharp. One screen's only"
            } else {
                "The driving window's size"
            };
            let single = self.screen.screens() == Screens::Single;
            row_tip(rows, "Resolution", tip, |ui| {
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
                        (None, Some(monitor)) => format!("Native ({})", size_label(monitor)),
                        (None, None) => "Native".to_owned(),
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
            row_tip(rows, "Frame rate", "How frames reach the display, and the most frames a second drawn", |ui| {
                let tip_cap = "The most frames a second the driving window draws. Uncapped with the display's refresh \
                               rate here keeps the lowest lag without the GPU drawing frames the display never shows";
                combo(ui, "frame cap", None, &mut self.display.max_fps, &FRAME_CAPS, |fps| match fps {
                    0 => "No cap".into(),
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
        kit::group_label(ui, "Camera", None);
        kit::panel(ui, |rows| {
            let tip = "The horizontal field of view of the in-car views and the free camera; the chase view has its \
                       own below. The pause menu's Camera page sets it too";
            match self.matched_fov() {
                Some(fov) => {
                    let tip =
                        "Matched to your screen (Screen on this page): pick Manual there to set it here. Changing \
                               it on the pause menu's Camera page also switches to Manual";
                    let mut shown = fov.round();
                    rows.row("Field of view", |ui| {
                        ui.add_enabled_ui(false, |ui| slider(ui, &mut shown, coords::FOV_RANGE_DEGREES, "°", tip));
                    });
                }
                None => rows
                    .row("Field of view", |ui| slider(ui, &mut self.display.fov, coords::FOV_RANGE_DEGREES, "°", tip)),
            }

            let tip = "The horizontal field of view of the chase view (65 by default). The pause menu's Camera page \
                       sets it too";
            rows.row("Chase field of view", |ui| {
                slider(ui, &mut self.display.chase_fov, coords::FOV_RANGE_DEGREES, "°", tip)
            });

            let mut cockpit = self.cockpit;
            let lock =
                "Keeps the cockpit, bonnet and bumper views level when the car leans and bounces. Turn it up if \
                        you get motion sick. Off, the view is fixed to the car. The pause menu's Camera page sets it \
                        too";
            let shake = "How much bumps and braking throw your head around in the cockpit view. Turn it down if you \
                         get motion sick. The pause menu's Camera page sets it too";
            let read_only = self.read_only;
            rows.disabled_if(read_only, |rows| {
                for (label, value, tip) in
                    [("Lock to horizon", &mut cockpit.lock, lock), ("Camera shake", &mut cockpit.shake, shake)]
                {
                    rows.row(label, |ui| ui.scope(|ui| percent_slider(ui, value)).response).on_hover_text(tip);
                }
            });

            let tip = "What the cockpit view shows: the driver's arms on the wheel, the co-driver beside you, and the \
                       car's steering wheel (leave it out when driving with a wheel of your own). The pause menu's \
                       Camera page sets them too";
            rows.disabled_if(read_only, |rows| {
                rows.full(|ui| {
                    label_cell(ui, 110.0, "Cockpit shows").on_hover_text(tip);
                    ui.horizontal_wrapped(|ui| {
                        let choices = [
                            (&mut cockpit.driver, "Driver's arms"),
                            (&mut cockpit.codriver, "Co-driver"),
                            (&mut cockpit.wheel, "Steering wheel"),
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

            rows.row("Cameras", |ui| self.camera_row(ui));
        });
        // Before the next group when they are one above the other.
        ui.add_space(14.0);
    }

    /// The HDR switch and, on Windows and Linux with it on, the paper white and the peak (macOS's extended dynamic
    /// range follows the display's brightness by itself).
    fn hdr_rows(&mut self, rows: &mut kit::Rows) {
        let (hint, tip) = hdr_text();
        rows.switch_row("HDR", Some(hint), &mut self.display.hdr).on_hover_text(tip);
        if !self.display.hdr || cfg!(target_os = "macos") {
            return;
        }
        let windows = cfg!(target_os = "windows");
        let standard = rbr_render::hdr_output::PAPER_WHITE;
        let (auto, tip) = if windows {
            (
                "Windows' SDR brightness".to_owned(),
                "How bright white, the HUD and the menus show. Windows' SDR brightness (Settings, System, Display, \
                 HDR) matches the desktop; raise it in a bright room, lower it in a dark one",
            )
        } else {
            (
                format!("Standard ({standard} nits)"),
                "How bright white, the HUD and the menus show: HDR10's reference is 203 nits. Raise it in a bright \
                 room, lower it in a dark one",
            )
        };
        row_tip(rows, "HDR paper white", tip, |ui| {
            combo(ui, "hdr paper white", None, &mut self.display.hdr_paper_white, &HDR_PAPER_WHITES, |n| {
                nits_label(n, &auto)
            })
            .on_hover_text(tip);
        });
        let peak = rbr_render::hdr_output::PEAK;
        let (auto, tip) = if windows {
            (
                "The display's".to_owned(),
                "The brightest the display shows, where the sun and the lamps peak. Its DisplayHDR rating is a good \
                 start (DisplayHDR 600: 600 nits). Too high and the brightest highlights clip to white, too low and \
                 they look dull. The display's is what it tells Windows, which is sometimes wrong",
            )
        } else {
            (
                format!("Standard ({peak} nits)"),
                "The brightest the display shows, where the sun and the lamps peak. Its DisplayHDR rating is a good \
                 start (DisplayHDR 600: 600 nits). Too high and the brightest highlights clip to white, too low and \
                 they look dull. Linux does not tell games the display's peak: the standard is HDR10's common \
                 1000 nits, which the compositor fits to the display",
            )
        };
        row_tip(rows, "HDR peak brightness", tip, |ui| {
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
            .add_enabled(!self.read_only, egui::Button::new("Reset this car's cameras"))
            .on_hover_text("While driving: C changes the view (kept for the next drive); the pause menu's Camera moves it for this car");
        if reset.clicked() {
            let mut had = false;
            let reset = self.edit_camera(|prefs| {
                had = prefs.cars.contains_key(&key);
                prefs.set_nudges(&key, [Default::default(); 4]);
            });
            self.status = match reset {
                Ok(()) if had => format!("{}: cameras reset", car.name),
                Ok(()) => format!("{}: cameras not adjusted", car.name),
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
