//! The Graphics & sound page: the window, the camera, the HUD, the sound and the renderer's quality.

use crate::screen_page::Screens;
use egui::{ComboBox, DragValue};
use rbr_render::camera_prefs;
use rbr_render::coords;
use rbr_render::hud::layout::Layout;
use rbr_render::hud::model::STACK_MAX;
use rbr_render::hud::pace::{CardMode, PaceCard, CARD_SCALES};
use rbr_render::hud::{Part, Parts};
use rbr_render::mirrors::Rate;
use rbr_render::present::Present;
use rbr_render::renderer::{AntiAliasing, CockpitLighting, Detail, ReflectionScale, Reflections};
use rbr_sound::mixer::Listening;

use crate::kit;
use crate::pages::{combo, Choice};
use crate::responsive;
use crate::settings_page::{label_cell, row_tip};
use crate::Form;

/// The Quality section's choices: the renderer's additions (`viewer --enhance`), the wet roads (`--enhance wet` and
/// `--reflections`), the detail (`--detail`), the cockpit's light (`--cockpit-lighting`), the mirrors (`--mirrors`) and how often and how sharp the reflections
/// update (`--reflection-rate`, `--reflection-res`). Each is kept under its own key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Graphics {
    pub grass: Grass,
    /// The windscreen as glass from inside (`windscreen`).
    pub windscreen: bool,
    /// The near roads' relief (`relief`).
    pub relief: bool,
    /// The motion blur (`blur`), which no preset changes: a taste, off unless asked for.
    pub motion_blur: bool,
    pub wet_roads: WetRoads,
    pub detail: Detail,
    pub cockpit_lighting: CockpitLighting,
    pub mirrors: bool,
    /// How often the dynamic reflections update (`--reflection-rate`).
    pub reflection_rate: Rate,
    /// Their resolution (`--reflection-res`).
    pub reflection_scale: ReflectionScale,
}

/// A new install's choices: the Ultra preset.
pub const DEFAULT_GRAPHICS: Graphics = Quality::Ultra.graphics();

impl Default for Graphics {
    /// A new install's choices.
    fn default() -> Self {
        DEFAULT_GRAPHICS
    }
}

/// Our grass by the road (`--enhance grass-light` or `grass`, [`rbr_render::grass::Level`]): none, light (half the
/// clumps, to 100 m) or dense (all of them, to 300 m).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grass {
    Off,
    Light,
    Dense,
}

impl Choice for Grass {
    const ALL: &[Self] = &[Grass::Dense, Grass::Light, Grass::Off];
    fn name(self) -> &'static str {
        match self {
            Grass::Off => "off",
            Grass::Light => "light",
            Grass::Dense => "dense",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Grass::Off => "Off",
            Grass::Light => "Light",
            Grass::Dense => "Dense",
        }
    }
}

/// The wet roads: as in 1.02, or our film and puddles (`--enhance wet`) reflecting the baked stage and sky (low), and
/// the scenery on screen too, on the wet roads and the water (medium and high, `--reflections`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WetRoads {
    Off,
    Low,
    Medium,
    High,
}

impl WetRoads {
    /// The choices offered, in the launcher's order.
    pub const ALL: [WetRoads; 4] = [WetRoads::High, WetRoads::Medium, WetRoads::Low, WetRoads::Off];

    /// The viewer's screen-space reflections for it.
    pub fn reflections(self) -> Reflections {
        match self {
            WetRoads::Off | WetRoads::Low => Reflections::Off,
            WetRoads::Medium => Reflections::Medium,
            WetRoads::High => Reflections::High,
        }
    }
}

impl Choice for WetRoads {
    const ALL: &[Self] = &WetRoads::ALL;
    fn name(self) -> &'static str {
        match self {
            WetRoads::Off => "off",
            WetRoads::Low => "low",
            WetRoads::Medium => "medium",
            WetRoads::High => "high",
        }
    }
    fn label(self) -> &'static str {
        match self {
            WetRoads::Off => "Off",
            WetRoads::Low => "Low",
            WetRoads::Medium => "Medium",
            WetRoads::High => "High",
        }
    }
}

impl Choice for Detail {
    const ALL: &[Self] = &Detail::ALL;
    fn name(self) -> &'static str {
        Detail::name(self)
    }
    fn label(self) -> &'static str {
        match self {
            Detail::Low => "Low",
            Detail::High => "Normal",
            Detail::Ultra => "Sharper shadows",
        }
    }
}

impl Choice for CockpitLighting {
    const ALL: &[Self] = &CockpitLighting::ALL;
    fn name(self) -> &'static str {
        CockpitLighting::name(self)
    }
    fn label(self) -> &'static str {
        match self {
            CockpitLighting::Low => "Low",
            CockpitLighting::High => "High",
        }
    }
}

/// The Quality section's presets (their cost: `notes/renderer.md` "Cost on an M3 Pro").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Our lighting at low detail ([`Detail::Low`]) and the cockpit's light low, without grass, the roads' relief, the wet roads, the windscreen's glass, the
    /// mirrors or the live reflections ([`Rate::OFF`]: the car reflects the probes baked at load).
    Low,
    /// Our lighting, light grass and every addition but the windscreen's glass; the wet roads without the scenery's
    /// reflections, the reflections updated every third frame at half size, the cockpit's light low.
    Medium,
    High,
    /// High with the Ultra detail and dense grass.
    Ultra,
}

impl Quality {
    pub const ALL: [Quality; 4] = [Quality::Low, Quality::Medium, Quality::High, Quality::Ultra];

    /// Starting preset for a new install by GPU adapter type (`wgpu::DeviceType`): discrete GPUs start on High,
    /// integrated GPUs on Medium (M3 Pro hits 50–80 fps at 1080p Medium; users can drop to Low or raise to High/Ultra),
    /// and software/unknown adapters on Low.
    pub const fn for_device(device_type: wgpu::DeviceType) -> Quality {
        match device_type {
            wgpu::DeviceType::DiscreteGpu => Quality::High,
            wgpu::DeviceType::IntegratedGpu => Quality::Medium,
            wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Cpu | wgpu::DeviceType::Other => Quality::Low,
        }
    }

    /// Its choices.
    pub const fn graphics(self) -> Graphics {
        let high = Graphics {
            grass: Grass::Light,
            windscreen: true,
            relief: true,
            motion_blur: false,
            wet_roads: WetRoads::High,
            detail: Detail::High,
            cockpit_lighting: CockpitLighting::High,
            mirrors: true,
            reflection_rate: Rate::ALL[1],
            reflection_scale: ReflectionScale::ThreeQuarters,
        };
        match self {
            Quality::Low => Graphics {
                detail: Detail::Low,
                cockpit_lighting: CockpitLighting::Low,
                grass: Grass::Off,
                windscreen: false,
                relief: false,
                wet_roads: WetRoads::Off,
                mirrors: false,
                reflection_rate: Rate::OFF,
                reflection_scale: ReflectionScale::Half,
                ..high
            },
            Quality::Medium => Graphics {
                windscreen: false,
                wet_roads: WetRoads::Low,
                cockpit_lighting: CockpitLighting::Low,
                reflection_rate: Rate::ALL[2],
                reflection_scale: ReflectionScale::Half,
                ..high
            },
            Quality::High => high,
            Quality::Ultra => Graphics {
                detail: Detail::Ultra,
                grass: Grass::Dense,
                reflection_rate: Rate::ALL[0],
                reflection_scale: ReflectionScale::Full,
                ..high
            },
        }
    }

    /// Its choices over `kept`, whose motion blur stays.
    pub const fn over(self, kept: Graphics) -> Graphics {
        Graphics { motion_blur: kept.motion_blur, ..self.graphics() }
    }

    /// The preset `graphics` are, if any.
    pub fn of(graphics: Graphics) -> Option<Quality> {
        Quality::ALL.into_iter().find(|q| q.over(graphics) == graphics)
    }

    fn label(self) -> &'static str {
        match self {
            Quality::Low => "Low",
            Quality::Medium => "Medium",
            Quality::High => "High",
            Quality::Ultra => "Ultra",
        }
    }
}

/// The render scales the Graphics & sound page offers, percent of the window's width and height (`viewer --render-scale`): below
/// 100 the frame is drawn smaller and the temporal anti-aliasing upscales it, for
/// high refresh rates at 1440p and above. 100, the first, is the default.
pub const RENDER_SCALES: [u32; 5] = [100, 87, 75, 67, 50];

/// The render scale dropdown's choices: each scale with its anti-aliasing (`viewer --anti-aliasing`). Below 100
/// the temporal anti-aliasing must stay on to upscale; at 100 it either resolves the jittered frame or draws each
/// pixel as it is.
pub const RENDER_CHOICES: [(u32, AntiAliasing); 6] = [
    (100, AntiAliasing::Taa),
    (100, AntiAliasing::Off),
    (87, AntiAliasing::Taa),
    (75, AntiAliasing::Taa),
    (67, AntiAliasing::Taa),
    (50, AntiAliasing::Taa),
];

/// A render scale choice's label.
fn scale_label((percent, anti_aliasing): (u32, AntiAliasing)) -> String {
    match (percent, anti_aliasing) {
        (100, AntiAliasing::Taa) => "100% (TAA)".into(),
        (100, AntiAliasing::Off) => "100% (no TAA)".into(),
        (percent, _) => format!("{percent}%"),
    }
}

/// A reflection rate's label.
fn rate_label(rate: Rate) -> &'static str {
    match rate.every() {
        0 => "Off",
        1 => "Every frame",
        2 => "Every 2nd frame",
        _ => "Every 3rd frame",
    }
}

/// A reflection resolution's label.
fn reflection_scale_label(scale: ReflectionScale) -> &'static str {
    match scale {
        ReflectionScale::Half => "50 %",
        ReflectionScale::ThreeQuarters => "75 %",
        ReflectionScale::Full => "100 %",
    }
}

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

/// A frame cap's label.
fn cap_label(fps: u32) -> String {
    match fps {
        0 => "Off".into(),
        fps => format!("{fps} fps"),
    }
}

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

/// The loudest sound volume the viewer takes (`viewer --volume`).
pub const MAX_VOLUME: f32 = 4.0;

/// The loudest each sound group takes (`viewer --volumes`).
pub const MAX_GROUP_VOLUME: f32 = 2.0;

impl Form {
    /// The HDR switch and, on Windows and Linux with it on, the paper white and the peak (macOS's extended dynamic
    /// range follows the display's brightness by itself).
    fn hdr_rows(&mut self, rows: &mut kit::Rows) {
        let (hint, tip) = hdr_text();
        rows.switch_row("HDR", Some(hint), &mut self.hdr).on_hover_text(tip);
        if !self.hdr || cfg!(target_os = "macos") {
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
            combo(ui, "hdr paper white", None, &mut self.hdr_paper_white, &HDR_PAPER_WHITES, |n| nits_label(n, &auto))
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
            combo(ui, "hdr peak", None, &mut self.hdr_peak, &HDR_PEAKS, |n| nits_label(n, &auto)).on_hover_text(tip);
        });
    }

    /// The Graphics & sound page: the window, the camera and the HUD on the left; the renderer's quality and the sound
    /// on the right.
    pub fn graphics_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("graphics").auto_shrink([false, false]).show(ui, |ui| {
            kit::body(ui, |ui| {
                responsive::stacks(ui, responsive::PANE, |ui, group| match group {
                    0 => self.view_fields(ui),
                    _ => {
                        self.quality(ui);
                        ui.add_space(14.0);
                        self.sound(ui);
                    }
                });
            })
        });
    }

    fn view_fields(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Display", None);
        let logs = self.logs_dir().display().to_string();
        let can_upscale = crate::upscaler::available();
        kit::panel(ui, |rows| {
            let tip = "Fills the monitor, borderless: the compositor can show the frames directly";
            rows.switch_row("Fullscreen", None, &mut self.fullscreen).on_hover_text(tip);

            let fullscreen = self.fullscreen;
            let tip = if fullscreen {
                "The frame's size, stretched to fill the monitor: below Native the frames are cheaper and softer, the \
                 HUD stays sharp. One screen's only"
            } else {
                "The driving window's size"
            };
            let single = self.screens() == Screens::Single;
            row_tip(rows, "Resolution", tip, |ui| {
                if !fullscreen {
                    ComboBox::from_id_salt("size").height(320.0).selected_text(size_label(self.size)).show_ui(
                        ui,
                        |ui| {
                            for &size in &self.sizes {
                                ui.selectable_value(&mut self.size, size, size_label(size));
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
                    let selected = label(self.fullscreen_size);
                    let mut chosen = self.fullscreen_size;
                    ComboBox::from_id_salt("fullscreen size").height(320.0).selected_text(selected).show_ui(ui, |ui| {
                        for size in std::iter::once(None).chain(fullscreen_sizes(self.monitor).into_iter().map(Some)) {
                            ui.selectable_value(&mut chosen, size, label(size));
                        }
                    });
                    self.fullscreen_size = chosen;
                });
            });

            let tip = "Draws the 3D view at this share of the window's size, which the temporal anti-aliasing \
                       upscales to it over the frames: faster, for high refresh rates at 1440p and above; the lower, \
                       the softer, and fast-moving edges grow rougher. 100% (no TAA) draws each pixel as it is: the \
                       sharpest stills and cheapest frames, but jagged edges, shimmering cut-outs and no motion blur";
            let mut choice = (self.render_scale, self.anti_aliasing);
            rows.row("Render scale", |ui| {
                combo(ui, "render scale", None, &mut choice, &RENDER_CHOICES, scale_label).on_hover_text(tip);
            });
            (self.render_scale, self.anti_aliasing) = choice;

            let tip = if self.upscaler {
                "Upscales the car's and the stage's textures 4x (to at most 4096 texels a side), so the bonnet, the \
                 livery, the cockpit, the gravel and the signs stay sharp up close. The first drive with \
                 a car or on a stage waits while they are made; then they are kept and load at once"
            } else if can_upscale {
                "Needs the upscaler, about 50 MB: Download upscaler… gets it"
            } else {
                "Needs the upscaler, which Real-ESRGAN does not build for this platform"
            };
            if self.upscaler {
                rows.switch_row("Upscaled textures", None, &mut self.upscale_textures).on_hover_text(tip);
                if self.upscaler_cache_shown() {
                    rows.full(|ui| ui.horizontal_wrapped(|ui| self.upscaler_cache_ui(ui)).inner);
                }
            } else if can_upscale {
                rows.full(|ui| {
                    label_cell(ui, 130.0, "Upscaled textures").on_hover_text(tip);
                    ui.vertical(|ui| self.upscaler_download_ui(ui));
                });
            } else {
                rows.disabled_if(true, |rows| {
                    rows.switch_row(
                        "Upscaled textures",
                        Some("Not available on this platform"),
                        &mut self.upscale_textures,
                    )
                    .on_disabled_hover_text(tip)
                });
            }

            let (label, tip) = present_label(self.present);
            row_tip(rows, "Frame rate", "How frames reach the display, and the most frames a second drawn", |ui| {
                let tip_cap = "The most frames a second the driving window draws. Uncapped with the display's refresh \
                               rate here keeps the lowest lag without the GPU drawing frames the display never shows";
                combo(ui, "frame cap", None, &mut self.max_fps, &FRAME_CAPS, |fps| match fps {
                    0 => "No cap".into(),
                    fps => cap_label(fps),
                })
                .on_hover_text(tip_cap);
                ComboBox::from_id_salt("present")
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for &present in Present::OFFERED {
                            let (label, tip) = present_label(present);
                            ui.selectable_value(&mut self.present, present, label).on_hover_text(tip);
                        }
                    })
                    .response
                    .on_hover_text(tip);
            });

            if rbr_render::hdr_output::offered() {
                self.hdr_rows(rows);
            }

            rows.switch_row("FPS counter, top right", None, &mut self.hud.fps);

            let tip =
                "Writes how long each frame, each stage on the CPU and each pass on the GPU takes, once a second \
                       (a .log to paste in a bug report) and the last 600 frames at the end (a .trace.json for \
                       ui.perfetto.dev). Costs well under 0.2 ms a frame";
            let hint = self.perf_log.then(|| format!("In {logs}"));
            rows.switch_row("Performance log for each drive", hint.as_deref(), &mut self.perf_log).on_hover_text(tip);
        });

        self.screen_fields(ui);

        ui.add_space(14.0);
        kit::group_label(ui, "Camera", None);
        kit::panel(ui, |rows| {
            let tip = "The horizontal field of view of the in-car views and the free camera; the chase view has its \
                       own below. The pause menu's Camera page sets it too";
            match self.matched_fov() {
                Some(fov) => {
                    let tip = "Matched to your screen (Screen above): pick Manual there to set it here. Changing it \
                               on the pause menu's Camera page also switches to Manual";
                    let mut shown = fov.round();
                    rows.row("Field of view", |ui| {
                        ui.add_enabled_ui(false, |ui| slider(ui, &mut shown, coords::FOV_RANGE_DEGREES, "°", tip));
                    });
                }
                None => rows.row("Field of view", |ui| slider(ui, &mut self.fov, coords::FOV_RANGE_DEGREES, "°", tip)),
            }

            let tip = "The horizontal field of view of the chase view (65 by default). The pause menu's Camera page \
                       sets it too";
            rows.row("Chase field of view", |ui| slider(ui, &mut self.chase_fov, coords::FOV_RANGE_DEGREES, "°", tip));

            let mut cockpit = self.cockpit;
            let tip = "The in-car view's head: it keeps the horizon steadier over bumps. Off, the view is fixed to \
                       the car. The pause menu's Camera page sets it too";
            let read_only = self.read_only;
            rows.disabled_if(read_only, |rows| {
                rows.switch_row("Head motion in the car", None, &mut cockpit.head).on_hover_text(tip)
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

        ui.add_space(14.0);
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

    /// The Sound group: the master volume and each group's, 1 being the game's, and the car's sounds at their places.
    fn sound(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Sound", None);
        kit::panel(ui, |rows| {
            let list = [
                ("Volume", "1 is the game's volume", &mut self.volume, MAX_VOLUME),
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
            let tip =
                "The car as real ones were recorded. In the car: the engine's notes clear of the hiss, gears that whine by \
                       their teeth, single stones and knocks under the floor. From outside: a car that comes and goes, and its \
                       stones landing. Off: the game's sounds";
            row_tip(rows, "Rally sound (experimental)", tip, |ui| {
                kit::segmented(ui, "cabin sound", &mut self.cabin_sound, &[(false, "Off"), (true, "On")])
                    .on_hover_text(tip);
            });
        });
        ui.add_space(4.0);
        kit::hint(ui, "1 is the game's volume. Volume goes up to 4, each group up to 2.");
    }

    /// The Quality section: the presets, then each choice with its tip on hover.
    fn quality(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Quality", None);
        let g = &mut self.graphics;
        kit::panel(ui, |rows| {
            let tip = "Sets the choices below. Low: the sky, sun and shadows at low detail, cockpit lighting low, no live reflections, nothing else. Medium: all but Windscreen, with light grass, \
                       wet roads at low, cockpit lighting low, the reflections every third frame at 50 %. High: all but Sharper shadows, \
                       with light grass, the reflections every 2nd frame at 75 %. Ultra: all, with dense grass, \
                       the reflections every frame at 100 %. The render scale and motion blur \
                       stay as they are";
            rows.row("Preset", |ui| {
                ComboBox::from_id_salt("preset")
                    .selected_text(Quality::of(*g).map_or("Custom", Quality::label))
                    .show_ui(ui, |ui| {
                        for preset in Quality::ALL {
                            if ui.selectable_label(Quality::of(*g) == Some(preset), preset.label()).clicked() {
                                *g = preset.over(*g);
                            }
                        }
                    })
                    .response
                    .on_hover_text(tip);
            });

            let tip = "In wet weather, a film of water and puddles on the roads, the ground about them soaked. Low: \
                       they reflect the stage's baked reflections and the sky. Medium and High: also the scenery on \
                       screen, on the wet roads and on rivers and lakes, Medium grainier. Off: the game's wet roads. \
                       Each step up costs more frame time in the rain";
            rows.row("Wet roads", |ui| {
                combo(ui, "wet roads", None, &mut g.wet_roads, &WetRoads::ALL, WetRoads::label).on_hover_text(tip);
            });

            let tip = "Stones, grain and snow lumps on the road near the car, by its surface: lit by the sun and the \
                       headlights, the stones hiding the gaps behind them. About 0.1 ms a frame at 1080p";
            rows.switch_row("Road surface relief", None, &mut g.relief).on_hover_text(tip);

            let tip = "In the cockpit: the windscreen as real glass, a faint dust film and specks the sun lights up, \
                       wiper scratches and dried water spots. A fraction of a millisecond a frame";
            rows.switch_row("Windscreen glass effects", None, &mut g.windscreen).on_hover_text(tip);

            let tip = "A field of grass blades over the grassy ground within 40 m of the road, swaying in the wind, \
                       made on the graphics card every frame. Light: half the blades, as thick to about 40 m of the \
                       camera and fading out by 100 m; about 0.2 GB of video memory. Dense: all of them, as thick to \
                       about 200 m and fading out by 300 m; about 0.25 GB. Costly, Dense the most";
            rows.row("Grass by the road", |ui| {
                combo(ui, "grass", None, &mut g.grass, Grass::ALL, Grass::label).on_hover_text(tip);
            });

            let tip = "How fine the sky, sun and shadows are drawn. Low, for weak GPUs: softer sun shadows (half the \
                       texels) and fewer steps in the clouds and the ambient occlusion. Sharper shadows, for strong \
                       GPUs: sun shadows at twice the texels (sharper shadows of posts, cables and trunks), some more \
                       frame time, and video memory on long stages";
            rows.row("Lighting detail", |ui| {
                combo(ui, "detail", None, &mut g.detail, &Detail::ALL, Detail::label).on_hover_text(tip);
            });

            let tip = "The car's own shadow inside the cockpit: the sun patches through the windows. High: their edges \
                       soft. Low, for weak GPUs: harder, slightly stepped edges, most seen with a low sun. About 0.25 ms \
                       a frame at 1080p on a weak GPU, only in the cockpit view";
            rows.row("Cockpit lighting", |ui| {
                combo(
                    ui,
                    "cockpit lighting",
                    None,
                    &mut g.cockpit_lighting,
                    &CockpitLighting::ALL,
                    CockpitLighting::label,
                )
                .on_hover_text(tip);
            });

            let tip = "In the cockpit: the rear-view and door mirrors show the stage, the car and the cars behind. \
                       Costly in the rain, which they draw too. Off: they only reflect the sky. How often and how \
                       sharp: the two choices below";
            rows.switch_row("Mirrors", None, &mut g.mirrors).on_hover_text(tip);

            let tip = "How often the reflections update: the mirrors (each in turn) and the surroundings the car's \
                       paint and glass reflect. Every frame is the smoothest and costs the most. Off: no live reflections, \
                       the car reflects the stage as it was captured at load and the mirrors are off";
            rows.row("Reflection updates", |ui| {
                combo(ui, "reflection updates", None, &mut g.reflection_rate, &Rate::ALL, rate_label)
                    .on_hover_text(tip);
            });

            let tip = "How sharp the reflections are: the mirrors' images, the surroundings in \
                       the car's paint and glass (a cube of 128, 192 or 256 texels), and at 100 % the wet roads' \
                       reflections at full size (50 and 75 %: half). At 100 % the cockpit's bonnet and chrome mirror \
                       the surroundings as the outside view does. Costs frame time and video memory";
            rows.row("Reflection resolution", |ui| {
                combo(
                    ui,
                    "reflection resolution",
                    None,
                    &mut g.reflection_scale,
                    &ReflectionScale::ALL,
                    reflection_scale_label,
                )
                .on_hover_text(tip);
            });

            let tip = "Blurs what moves across the screen over a 1/120 s shutter: the road and the verges at speed, \
                       the scenery in a fast turn of the view. The car and the cockpit stay sharp. About 0.1 ms a \
                       frame at 1080p, 0.4 ms at 4K. The presets leave it as it is";
            let taa = self.anti_aliasing == AntiAliasing::Taa;
            rows.disabled_if(!taa, |rows| {
                rows.switch_row("Motion blur at speed", None, &mut g.motion_blur).on_hover_text(tip)
            })
            .on_disabled_hover_text(
                "Needs the temporal anti-aliasing (render scale 100% (TAA)): without its \
                                       history there is nothing to gather",
            );
        });
        ui.add_space(4.0);
        kit::hint(
            ui,
            "Our lighting's detail and additions. The stage's own meshes and textures always draw in full; sharp \
             distant textures, soft decals, flowing water, the soft car shadow and realistic tyre marks are always on.",
        );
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
mod fullscreen_size_tests {
    use super::fullscreen_sizes;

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
