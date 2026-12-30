//! The viewer's HUD: what it shows, a [`Readout`] (with the live HUD's state from [`model`]), and a look that paints
//! it, any [`Hud`]. [`Overlay`] draws the HUD over the frame with egui, through `egui-wgpu`, on a screen
//! [`REFERENCE_HEIGHT`] points high so that it scales with the window's height. [`stock::Stock`] is ours; another look
//! implements [`Hud`] and goes to [`Overlay::with_hud`] in its place.
//!
//! The readout carries the drive time (playback), speed (km/h or mph), gear, engine speed and the controls fed to the
//! step; and in live mode on `rbr-standalone` the game HUD's information: the race clock and the countdown, the split
//! record, the pace notes, the warning lamps, turbo and water temperature, the car's damage, the messages, the stage
//! progress and odometer, "WRONG WAY", the rally's false-start warning and the pace stack (off by default, as in
//! 1.02). The information and its timing follow the 1.02 HUD (`model`); any look can use the
//! pace-note symbols (`pace`), the split comparison and result texts (`splits`), and the clock, the countdown's calls
//! and the warnings' texts here. A recorded drive has none of the live records, so those are empty.
//!
//! Over any HUD the viewer draws the race's own screens, which are not the HUD's: a retire's tints, message boxes and
//! FAILED page (`retire`, through [`paint_readout`]), the rally-school lesson's brief, toasts and verdict (`school`)
//! and the pause menu (`pause`) with its pages, all made of `menu`.

use egui::{Pos2, Rect, Vec2};

use rbr_recording::splits::Splits;

use crate::live::RaceHud;
use crate::options::named;

pub mod camera_page;
pub mod ffb_page;
pub mod hud_page;
pub mod laps;
pub mod layout;
pub mod menu;
pub mod model;
pub mod options;
pub mod pace;
pub mod pause;
pub mod results;
pub mod retire;
pub mod school;
pub mod sound_page;
pub mod splits;
pub mod stock;
pub mod telemetry;

use model::HudView;
use rbr_lang::t;

/// The screen's height in points; one point is `height / REFERENCE_HEIGHT` pixels.
pub const REFERENCE_HEIGHT: f32 = 720.0;
/// m/s to km/h and to mph (the `CSigCarSensorData` receiver's factors, 3.6 and 2.2369363).
const KMH: f32 = 3.6;
const MPH: f32 = 2.236_936_3;

/// A look for the HUD.
pub trait Hud {
    /// Paints `readout` on `ctx`, whose screen is [`REFERENCE_HEIGHT`] points high, keeping to the parts it shows
    /// ([`Readout::parts`]). The race's screens are drawn over it ([`paint_readout`]).
    fn paint(&mut self, ctx: &egui::Context, readout: &Readout);

    /// Where the last paint drew `part` (one that carries itself, [`Part::carrier`]), for the HUD page's outline of
    /// it; `None` when it drew nothing or the look does not say.
    fn bounds(&self, _part: Part) -> Option<Rect> {
        None
    }
}

/// A part of the HUD the player can hide (`viewer --hud-hide`) or, for the telemetry parts, which are off unless
/// asked for, show (`--hud-show`). The race's calls and warnings (the countdown, FALSE START, WRONG WAY, the rally's
/// false-start warning) and the finish, result and retire pages always show with the HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The race clock and its penalties.
    Clock,
    /// The progress bar, the odometer and the distance to go.
    Progress,
    /// The pace-note symbol of each call.
    Pace,
    /// A passed split's time and difference, and the gap to the ghost.
    Splits,
    /// The rev dial, gear, speed, engine speed, water temperature and turbo pressure.
    Dash,
    /// The pedals and the steering.
    Inputs,
    /// The lit warning lamps and the damaged parts.
    Car,
    /// The stand-still and car-problem messages.
    Messages,
    /// The tyres' temperatures and wear (`telemetry`; live drives).
    Tyres,
    /// The trace of the pedals and the steering over the last seconds.
    Trace,
}

impl Part {
    /// The names of parts the HUD had (the camera's name, the g-force): kept settings that name one still load.
    pub const RETIRED: [&str; 2] = ["view", "g"];
    pub const ALL: [Part; 10] = [
        Part::Clock,
        Part::Progress,
        Part::Pace,
        Part::Splits,
        Part::Dash,
        Part::Inputs,
        Part::Car,
        Part::Messages,
        Part::Tyres,
        Part::Trace,
    ];

    /// The part's name in `--hud-hide` and `--hud-show`.
    pub const fn name(self) -> &'static str {
        match self {
            Part::Clock => "clock",
            Part::Progress => "progress",
            Part::Pace => "pace",
            Part::Splits => "splits",
            Part::Dash => "dash",
            Part::Inputs => "inputs",
            Part::Car => "car",
            Part::Messages => "messages",
            Part::Tyres => "tyres",
            Part::Trace => "trace",
        }
    }

    /// The part's name for the player (the pause menu's HUD page, the launcher's HUD parts).
    pub fn label(self) -> &'static str {
        match self {
            Part::Clock => t!("ingame.parts.clock"),
            Part::Progress => t!("ingame.parts.progress"),
            Part::Pace => t!("ingame.parts.pace"),
            Part::Splits => t!("ingame.parts.splits"),
            Part::Dash => t!("ingame.parts.dash"),
            Part::Inputs => t!("ingame.parts.inputs"),
            Part::Car => t!("ingame.parts.car"),
            Part::Messages => t!("ingame.parts.messages"),
            Part::Tyres => t!("ingame.parts.tyres"),
            Part::Trace => t!("ingame.parts.trace"),
        }
    }

    /// Whether the part shows unless hidden: every part but the telemetry.
    pub const fn by_default(self) -> bool {
        !matches!(self, Part::Tyres | Part::Trace)
    }
}

/// Whether each [`Part`] shows, by its index in [`Part::ALL`]; by default those of [`Part::by_default`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts(pub [bool; Part::ALL.len()]);

impl Default for Parts {
    fn default() -> Self {
        Parts(Part::ALL.map(Part::by_default))
    }
}

impl Parts {
    pub fn shows(&self, part: Part) -> bool {
        self.0[part as usize]
    }

    /// The default parts but those `list` names, comma-separated (`--hud-hide`).
    pub fn hiding(list: &str) -> Result<Parts, String> {
        Parts::default().with(list, false)
    }

    /// These parts with those `list` names, comma-separated, shown (`--hud-show`) or hidden (`--hud-hide`); a
    /// [`Part::RETIRED`] name names nothing.
    pub fn with(mut self, list: &str, shown: bool) -> Result<Parts, String> {
        for name in list.split(',').filter(|n| !n.is_empty() && !Part::RETIRED.contains(n)) {
            let part = named(&Part::ALL, Part::name, name).ok_or(format!("no HUD part {name}"))?;
            self.0[part as usize] = shown;
        }
        Ok(self)
    }

    /// The names of the parts hidden that show by default, comma-separated, or `None` without any.
    pub fn hidden(&self) -> Option<String> {
        self.changed(false)
    }

    /// The names of the parts shown that do not by default, comma-separated, or `None` without any.
    pub fn shown(&self) -> Option<String> {
        self.changed(true)
    }

    fn changed(&self, shown: bool) -> Option<String> {
        let off_default = |p: &Part| self.shows(*p) == shown && p.by_default() != shown;
        let names: Vec<&str> = Part::ALL.into_iter().filter(off_default).map(Part::name).collect();
        (!names.is_empty()).then(|| names.join(","))
    }
}

/// What the HUD shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Readout {
    /// Drive time at the shown frame, seconds: shown only without a race clock (playback).
    pub time: f64,
    /// The car's speed, m/s.
    pub speed: f32,
    /// Show the speed in mph instead of km/h (the game's speed unit option, global 0x1660d00).
    pub mph: bool,
    /// Rendered frames per second, smoothed over about half a second by the viewer. Ours: the original
    /// has no FPS counter. `None` hides it.
    pub fps: Option<f32>,
    /// The dashboard gear (R, N, 1, ...), when the source has it.
    pub gear: Option<String>,
    pub rpm: Option<f32>,
    /// The controls fed to the step: pedals 0 to 1, steering -1 (left) to 1 (right).
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub clutch: f32,
    pub steering: f32,
    /// The live process's race clock (RAC1).
    pub race: Option<RaceHud>,
    /// The live process's split record, when it sends one (`splits`).
    pub splits: Option<Splits>,
    /// The time behind the ghost (negative ahead of it) where the car is on the road, s (`crate::ghost`); `None`
    /// without a ghost near.
    pub ghost_gap: Option<f32>,
    /// The live HUD's state (`model`); empty in playback.
    pub state: HudView,
    /// The controls over the last seconds, oldest first (`telemetry`); empty while the part is hidden.
    pub trace: Vec<telemetry::TracePoint>,
    /// The parts shown, and where and how large.
    pub parts: Parts,
    pub layout: layout::Layout,
    /// The pace card's mode and size (`--pace-card`, `--pace-card-scale`).
    pub pace: pace::PaceCard,
}

impl Readout {
    /// The clock: the race clock ([`Clock::race`]) in live play, and in playback, which has no race clock, the drive
    /// time (the recording's steps of 7 ms from its first frame).
    pub fn clock(&self) -> Clock {
        match &self.race {
            Some(race) => Clock::race(race),
            None => Clock { title: t!("ingame.clock.drive_time"), time: clock_label(self.time), notes: Vec::new() },
        }
    }

    /// The speed in the chosen unit, and the unit's label.
    pub fn speed_in_unit(&self) -> (f32, &'static str) {
        if self.mph {
            (self.speed * MPH, "mph")
        } else {
            (self.speed * KMH, "km/h")
        }
    }
}

/// The clock's lines: its title, the time (`mm:ss.mmm`) and its notes, each a name and an amount.
#[derive(Debug, Clone, PartialEq)]
pub struct Clock {
    pub title: &'static str,
    pub time: String,
    pub notes: Vec<(&'static str, String)>,
}

impl Clock {
    /// The race clock: the race time, held at 0 until the go (the countdown has its own calls, [`countdown_call`]),
    /// then the penalties and the jump start.
    pub fn race(race: &RaceHud) -> Clock {
        let time = if !race.running && race.countdown > 0.0 { 0.0 } else { race.time };
        let mut notes = Vec::new();
        if race.penalties > 0.0 {
            notes.push((t!("ingame.clock.penalties"), format!("+{:.0} s", race.penalties)));
        }
        if race.jump_start {
            notes.push((t!("ingame.clock.jump_start"), "+10 s".to_owned()));
        }
        Clock { title: t!("ingame.clock.race_time"), time: clock_label(f64::from(time)), notes }
    }
}

/// `mm:ss.mmm`.
pub fn clock_label(seconds: f64) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// `m:ss.cc`.
pub fn time_label(seconds: f64) -> String {
    let hundredths = (seconds.max(0.0) * 100.0).round() as u64;
    format!("{}:{:02}.{:02}", hundredths / 6000, hundredths / 100 % 60, hundredths % 100)
}

/// The rally's warning after `count` false starts, in English the 1.02 texts (`bstrings.eng`'s `FSWAR_1` to `FSWAR_3`).
pub fn false_start_warning(count: u8) -> &'static str {
    match count {
        0 | 1 => t!("ingame.start.first_warning"),
        2 => t!("ingame.start.second_warning"),
        _ => t!("ingame.start.third_warning"),
    }
}

/// The countdown's big call: "3", "2", "1" in the last three seconds and "GO" for two seconds after the go (the
/// countdown sounds' windows in `HUD::Update`); "Get ready!" before them (ours: the game's message names the profile).
pub fn countdown_call(race: &RaceHud) -> Option<String> {
    if !race.running && race.countdown > 3.0 {
        Some(t!("ingame.start.get_ready").to_owned())
    } else if !race.running && race.countdown > 0.0 {
        Some(format!("{}", race.countdown.ceil() as u32))
    } else if race.running && race.countdown > -2.0 && !race.jump_start {
        Some("GO".to_owned())
    } else {
        None
    }
}

/// The screen the HUD and the menus lay out in, points, and the pixels in one: the part `region` (x, y, width and
/// height) of a target of `size` pixels, or all of it.
pub fn screen(region: Option<[u32; 4]>, size: (u32, u32)) -> (Rect, f32) {
    let [x, y, width, height] = region.unwrap_or([0, 0, size.0, size.1]).map(|pixels| pixels as f32);
    let scale = height.max(1.0) / REFERENCE_HEIGHT;
    (Rect::from_min_size(Pos2::new(x, y) / scale, Vec2::new(width, height) / scale), scale)
}

/// egui and its wgpu renderer for one target format, with the HUD it draws.
pub struct Overlay {
    context: egui::Context,
    /// What the menus' selection moves by.
    started: std::time::Instant,
    renderer: egui_wgpu::Renderer,
    hud: Box<dyn Hud>,
    /// The part of the target the HUD lays out in ([`Overlay::set_region`]), `None` all of it.
    region: Option<[u32; 4]>,
}

impl Overlay {
    /// The overlay with our HUD ([`stock::Stock`]) and its vector pace icons.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Overlay {
        Overlay::with_hud(device, format, Box::<stock::Stock>::default())
    }

    pub fn with_hud(device: &wgpu::Device, format: wgpu::TextureFormat, hud: Box<dyn Hud>) -> Overlay {
        let context = egui::Context::default();
        context.set_fonts(crate::fonts::definitions());
        Overlay {
            context,
            started: std::time::Instant::now(),
            renderer: egui_wgpu::Renderer::new(device, format, Default::default()),
            hud,
            region: None,
        }
    }

    /// The HUD's look, for where it drew its parts ([`Hud::bounds`]).
    pub fn hud(&self) -> &dyn Hud {
        &*self.hud
    }

    /// Lays the HUD out in the part `region` of the targets (x, y, width and height in pixels: a spanned triple
    /// display's centre screen or a curved panel's middle, `crate::triple`), `None` all of them.
    pub fn set_region(&mut self, region: Option<[u32; 4]>) {
        self.region = region;
    }

    /// Draws the HUD for `readout`, with the race's screens over it, over `target` (`size` pixels), keeping what is
    /// there.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        readout: &Readout,
    ) {
        self.draw_with(device, queue, encoder, target, size, |ctx, hud| paint_readout(ctx, hud, readout));
    }

    /// Draws what `ui` paints, given the HUD, over `target` (`size` pixels), keeping what is there.
    pub fn draw_with(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        mut ui: impl FnMut(&egui::Context, &mut dyn Hud),
    ) {
        let (screen, scale) = screen(self.region, size);
        let time = Some(self.started.elapsed().as_secs_f64());
        let mut input = egui::RawInput { screen_rect: Some(screen), time, ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
        let hud = &mut *self.hud;
        let mut output = self.context.run_pass(input, |ctx| ui(ctx, hud));
        let primitives = self.context.tessellate(output.shapes, output.pixels_per_point);
        let screen =
            egui_wgpu::ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: output.pixels_per_point };
        for (id, deltas) in output.textures_delta.set.drain() {
            for delta in deltas {
                self.renderer.update_texture(device, queue, id, &delta);
            }
        }
        // Only paint callbacks return command buffers, and the HUD has none.
        self.renderer.update_buffers(device, queue, encoder, &primitives, &screen);
        let pass = crate::gpu_util::colour_pass(encoder, "hud", target, wgpu::LoadOp::Load);
        self.renderer.render(&mut pass.forget_lifetime(), &primitives, &screen);
        // Applied (egui checks that no delta is dropped unapplied).
        for id in output.textures_delta.free.drain() {
            self.renderer.free_texture(&id);
        }
    }
}

/// `hud`'s HUD for `readout`, the retire's screens over it, and the rally-school's.
pub fn paint_readout(ctx: &egui::Context, hud: &mut dyn Hud, readout: &Readout) {
    hud.paint(ctx, readout);
    retire::paint(ctx, &readout.state, readout.splits.as_ref());
    school::paint(ctx, &readout.state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_minutes_seconds_and_hundredths() {
        assert_eq!(time_label(0.0), "0:00.00");
        assert_eq!(time_label(12.345), "0:12.35");
        assert_eq!(time_label(61.0), "1:01.00");
        assert_eq!(time_label(3599.999), "60:00.00");
        assert_eq!(time_label(-1.0), "0:00.00");
    }

    #[test]
    fn hidden_parts_round_trip_through_their_list() {
        assert_eq!(Parts::hiding(""), Ok(Parts::default()));
        assert_eq!(Parts::default().hidden(), None);
        let parts = Parts::hiding("inputs,clock").unwrap();
        assert!(!parts.shows(Part::Clock) && !parts.shows(Part::Inputs) && parts.shows(Part::Dash));
        assert_eq!(parts.hidden().as_deref(), Some("clock,inputs"));
        assert!(Parts::hiding("speedo").is_err());
        assert_eq!(Parts::hiding("view,g"), Ok(Parts::default()));
        // The telemetry parts are off unless shown, and listed only then.
        assert!(!Parts::default().shows(Part::Tyres) && Parts::default().shown().is_none());
        let parts = parts.with("tyres,trace", true).unwrap();
        assert!(parts.shows(Part::Tyres) && parts.shows(Part::Trace));
        assert_eq!((parts.hidden().as_deref(), parts.shown().as_deref()), (Some("clock,inputs"), Some("tyres,trace")));
        assert_eq!(parts.with("trace", false).unwrap().shown().as_deref(), Some("tyres"));
    }

    #[test]
    fn the_race_clock_holds_at_zero_until_the_go_then_shows_the_time_and_its_penalties() {
        let start = RaceHud { countdown: 3.24, ..Default::default() };
        assert_eq!(Clock::race(&start), Clock { title: "Race time", time: "00:00.000".to_owned(), notes: vec![] });
        let assisted = RaceHud { time: 75.5, countdown: -60.0, penalties: 10.0, running: true, jump_start: true };
        assert_eq!(
            Clock::race(&assisted),
            Clock {
                title: "Race time",
                time: "01:15.500".to_owned(),
                notes: vec![("Penalties", "+10 s".to_owned()), ("Jump start", "+10 s".to_owned())]
            }
        );
    }
}
