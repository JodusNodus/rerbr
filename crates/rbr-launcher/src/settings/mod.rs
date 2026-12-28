//! The settings file, `launcher-settings.ini` in the player's folder (`home`): the form read from it and written to it.

use std::str::FromStr;

use rbr_formats::ini;
use rbr_gameplay::race_options::DamageLevel;
use rbr_input::bindings::Bindings;
use rbr_input::ffb;
use rbr_input::shifter::{CarBox, Engagement};
use rbr_render::camera_prefs::CameraPrefs;
use rbr_render::coords;
use rbr_render::glass::model::Switch;
use rbr_render::hud::layout::{Layout, SCALES};
use rbr_render::hud::model::STACK_MAX;
use rbr_render::hud::pace::{CardMode, PaceCard, CARD_SCALES};
use rbr_render::hud::Parts;
use rbr_render::mirrors::Rate;
use rbr_render::options::named;
use rbr_render::present::Present;
use rbr_render::renderer::{AntiAliasing, CockpitLighting, Detail, ReflectionScale};
use rbr_sound::mixer::Listening;
use rbr_sound::volumes::{Lever, Volumes, CODRIVER, MOST, STEP};

use crate::catalog::{Car, TyreChoice, WEARS};
use crate::display_page::{FRAME_CAPS, HDR_PAPER_WHITES, HDR_PEAKS};
use crate::ghosts::GhostChoice;
use crate::graphics_page::{Grass, WetRoads, RENDER_SCALES};
use crate::pages::Choice;
use crate::physics::PhysicsProfile;
use crate::screen_page::{
    parse_aspect, ScreenUnits, SCREEN_DIAGONAL_RANGE, SCREEN_DISTANCE_RANGE, SCREEN_RADIUS_RANGE, TRIPLE_ANGLE_RANGE,
    TRIPLE_BEZEL_RANGE, TRIPLE_DIAGONAL_RANGE, TRIPLE_DISTANCE_RANGE,
};
use crate::time_of_day::StartTime;
#[cfg(test)]
use rbr_gameplay::weather::Preset;
#[cfg(test)]
use std::path::Path;

mod form;
mod tyres;
mod weather;

pub use form::{load, or_folder, read_settings};
pub use rbr_render::atmosphere::{Clouds, Fog, Rain};
pub use tyres::{CarTyres, TyreSet, TyreStart};
pub use weather::{parse_wetness, wetness_name, WeatherChoice, CLOUDS, FOGS, RAINS};

const DEFAULT_SIZE: (u32, u32) = (1280, 720);

/// `minutes` past midnight as `HH:MM`.
pub fn clock_text(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Parses `triple_monitors`' `LEFT,CENTRE,RIGHT` names; empty or unset is the one wide display.
fn parse_monitors(text: &str) -> Option<[String; 3]> {
    let mut parts = text.split(',').map(|part| part.trim().to_owned());
    let monitors = [parts.next()?, parts.next()?, parts.next()?];
    (parts.next().is_none() && monitors.iter().all(|name| !name.is_empty())).then_some(monitors)
}

/// Parses `WxH`.
fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// The launcher's last selection, the viewer's bindings and its force feedback (the `[ffb]` section).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub car: Option<String>,
    pub map: Option<u32>,
    /// The Circuit page's circuit (its map number) and session length (`circuit`, `circuit_laps`; 0 laps is free practice).
    pub circuit: Option<u32>,
    pub circuit_laps: Option<u32>,
    /// The pace notes on the Circuit page (`circuit_notes`; off unless set).
    pub circuit_notes: Option<bool>,
    /// The last cars (their names) and maps picked, newest first (`recent_cars = A|B`, `recent_maps = 54,129`).
    pub recent_cars: Vec<String>,
    pub recent_maps: Vec<u32>,
    /// The cars (their names) and stages starred, in the order starred (`favourite_cars = A|B`, `favourite_maps =
    /// 54,129`).
    pub favourite_cars: Vec<String>,
    pub favourite_maps: Vec<u32>,
    /// The skin chosen for each car, by its key (`car_skins = pack-evo:Red|IMPREZA03:none`; `none` is the model's own
    /// textures), as [`crate::car_skins`].
    pub car_skins: std::collections::BTreeMap<String, String>,
    /// The physical car's tyre set picked for each car, by its key.
    pub car_tyres: CarTyres,
    /// When the cars wear their lamp pods (`viewer --light-pod`).
    pub light_pod: Option<rbr_render::car::LightPod>,
    pub stage_browser: crate::browser_state::State,
    pub car_browser: crate::browser_state::State,
    pub weather: Option<WeatherChoice>,
    /// The road wetness over the weather row's (0 dry, 1 damp, 2 wet); none takes it from the weather.
    pub wetness: Option<u32>,
    /// Our fog over the stage; none takes it from the weather.
    pub fog: Option<Fog>,
    /// Our cloud cover over the stage; none takes it from the weather.
    pub clouds: Option<Clouds>,
    /// Our rain or snow over the stage; none takes it from the weather.
    pub precipitation: Option<Rain>,
    /// The road wear (`road_wear`): new, normal or worn; none takes the game's (drawn by the random weather, else
    /// new). The key `wear` before it always held a wear, so it is not read.
    pub wear: Option<u32>,
    /// Tarmac maps driven with the gravel car in Rally or Circuit.
    pub gravel_setup_maps: Vec<u32>,
    pub tyre: Option<TyreChoice>,
    /// What the physical car's tyres start at (`rbr-standalone --tyre-temp`).
    pub tyre_start: Option<TyreStart>,
    /// The physical car's air temperature, °C (`rbr-standalone --air-temp`); none takes the stage's.
    pub air: Option<i32>,
    pub size: Option<(u32, u32)>,
    /// Every view's horizontal field of view, degrees (`viewer --fov`).
    pub fov: Option<f32>,
    /// The chase view's field of view, degrees (`viewer --chase-fov`).
    pub chase_fov: Option<f32>,
    /// The volumes (`viewer --volumes`), a key for each lever.
    pub volumes: Option<Volumes>,
    /// What the player listens on (`viewer --spatial`); none is speakers.
    pub spatial_sound: Option<Listening>,
    /// The co-driver speaks over the helmets' intercom (`viewer --intercom`); none is off.
    pub intercom: Option<bool>,
    /// The co-driver calls the pace notes (`viewer --no-codriver` when off).
    pub codriver: Option<bool>,
    /// The co-driver pack's voice (none: the pack's) and its call style
    /// (`viewer --codriver-voice`, `--codriver-style`). The range set is the plugin's default and the stage notes
    /// are picked by themselves, so neither is saved.
    pub codriver_voice: Option<String>,
    pub codriver_style: Option<String>,
    /// The locally owned voice pack (`codriver_packs::VOICES_DIR`); none for the game folder's.
    pub codriver_pack: Option<String>,
    /// The built-in co-driver pack's install record: the voice it carried (`codriver_packs::builtin::VOICE`; `on`
    /// from before the voice was recorded). Installed once, never again over a deletion.
    pub builtin_pack: Option<String>,
    /// The HUD shown (`viewer --no-hud` when off).
    pub hud: Option<bool>,
    /// The speed in mph (`viewer --mph`), else km/h.
    pub mph: Option<bool>,
    /// The FPS counter (`viewer --fps`).
    pub fps: Option<bool>,
    /// The pace stack's notes (`viewer --pace-stack`, 0 to 8).
    pub pace_stack: Option<u8>,
    /// The pace card's mode and size (`viewer --pace-card`, `--pace-card-scale`), kept as `pace_card` and
    /// `pace_card_scale`.
    pub pace_card: Option<PaceCard>,
    /// The HUD's parts shown (`viewer --hud-hide`, `--hud-show`), kept as the hidden ones' list (`hud_hide`) and the
    /// shown telemetry's (`hud_show`).
    pub hud_hide: Option<Parts>,
    /// Where the HUD's parts stand and its scale (`viewer --hud-layout`, `--hud-scale`), kept as `hud_layout` and
    /// `hud_scale`.
    pub hud_layout: Option<Layout>,
    /// The wiper switch at the start (`viewer --wipers`).
    pub wipers: Option<Switch>,
    /// The Quality section's switches ([`Graphics`]), each kept under its name.
    pub grass: Option<Grass>,
    pub windscreen: Option<bool>,
    pub motion_blur: Option<bool>,
    /// Kept as `road_relief`.
    pub relief: Option<bool>,
    /// One of [`RENDER_SCALES`].
    pub render_scale: Option<u32>,
    /// The frame's anti-aliasing (`viewer --anti-aliasing`): `taa` or `off`, the latter only with a 100% render
    /// scale ([`graphics_page::RENDER_CHOICES`]). None reads as TAA.
    pub anti_aliasing: Option<AntiAliasing>,
    /// The wet roads (`viewer --enhance wet`, `--reflections`).
    pub wet_roads: Option<WetRoads>,
    /// The additions' detail (`viewer --detail`).
    pub detail: Option<Detail>,
    /// The cockpit interior's light (`viewer --cockpit-lighting`).
    pub cockpit_lighting: Option<CockpitLighting>,
    /// The car's and the stage's textures upscaled (`viewer --upscale-textures`).
    pub upscale_textures: Option<bool>,
    /// The driving window's frame presentation (`viewer --present`).
    pub present: Option<Present>,
    /// The driving window's frame cap (`viewer --max-fps`; 0: none), one of [`FRAME_CAPS`].
    pub max_fps: Option<u32>,
    /// The cockpit's mirrors drawn (`viewer --mirrors`). Files from before the reflection keys hold `1`, `2` or `3`
    /// (on, at that rate: [`Settings::reflection_rate`]) or `off`.
    pub mirrors: Option<bool>,
    /// How often the dynamic reflections update (`viewer --reflection-rate`; key `reflection_updates`).
    pub reflection_rate: Option<Rate>,
    /// Their resolution (`viewer --reflection-res`; key `reflection_resolution`).
    pub reflection_scale: Option<ReflectionScale>,
    /// The driving window fills the monitor (`viewer --fullscreen`).
    pub fullscreen: Option<bool>,
    /// Fullscreen's resolution (`viewer --resolution`; key `fullscreen_size`, `WxH` or `native`): `Some(None)` native.
    pub fullscreen_size: Option<Option<(u32, u32)>>,
    /// Triple screens (`viewer --triple`); off by default, the field of view is the centre screen's.
    pub triple: Option<bool>,
    /// Each screen's diagonal, inches (27 by default, 10 to 65).
    pub triple_diagonal: Option<f32>,
    /// The frame around each screen's image, millimetres (10 by default, 0 to 60).
    pub triple_bezel: Option<f32>,
    /// From the eye to the centre screen, centimetres (70 by default, 30 to 200).
    pub triple_distance: Option<f32>,
    /// The side screens' turn, degrees; `None` faces them at the eye (`auto`, the default; 0 to 90).
    pub triple_angle: Option<Option<f32>>,
    /// The three monitors' names (left, centre, right); none: one wide display.
    pub triple_monitors: Option<[String; 3]>,
    /// One curved panel (`viewer --curved`); off by default, triple wins when both are on.
    pub curved: Option<bool>,
    /// The curved or single screen's diagonal, inches (34 by default, 24 to 65).
    pub screen_diagonal: Option<f32>,
    /// The curved panel's radius, millimetres (1800 by default, 800 to 4000).
    pub screen_radius: Option<f32>,
    /// From the eye to the panel's middle, centimetres (70 by default, 30 to 200).
    pub screen_distance: Option<f32>,
    /// The aspect ratio the field-of-view math uses (`screen_page`): Auto, or `W:H`.
    pub screen_aspect: Option<(u32, u32)>,
    /// The distance sliders' units (`screen_page`); cm unless `in`.
    pub screen_units: Option<ScreenUnits>,
    /// The in-car views' field of view follows the screen's size and distance (`screen_page`); off by default.
    pub fov_from_screen: Option<bool>,
    /// The driving window shows the highlights past an HDR display's SDR white (`viewer --hdr`).
    pub hdr: Option<bool>,
    /// HDR10's and scRGB's paper white and peak, cd/m2 (`viewer --hdr-paper-white`, `--hdr-peak`; 0: the display's),
    /// one of [`HDR_PAPER_WHITES`] and [`HDR_PEAKS`].
    pub hdr_paper_white: Option<u32>,
    pub hdr_peak: Option<u32>,
    /// The viewer writes a performance log (`viewer --perf-log`, in the player's `logs` folder).
    pub perf_log: Option<bool>,
    /// The Custom weather's start time (`viewer --clock`).
    pub start_time: Option<StartTime>,
    pub callout_distance: Option<f32>,
    pub marker_threshold: Option<f32>,
    /// The Drive page's race options (`rbr_gameplay::race_options`).
    pub damage: Option<DamageLevel>,
    pub auto_gears: Option<bool>,
    /// The quick race's ghost (`off`, `best` or a `GhostCars` file name).
    pub ghost: Option<GhostChoice>,
    /// The RBR install folder (`crate::install`).
    pub install_folder: Option<String>,
    /// Disc-less mode (phase 7): empty `install_folder` is the player folder as the game folder. Old files
    /// without the key mean what they did (empty is no game yet).
    pub no_install: Option<bool>,
    /// NGP's `physics.rbz` (`rbr-standalone --ngp-physics`) when not the install folder's.
    pub ngp_physics: Option<String>,
    /// Selected NGP DLL; empty follows the installed plugin.
    pub ngp_dll: Option<String>,
    /// NGP's `headGasketDurability` (`rbr-standalone --head-gasket-durability`; 1, NGP's default, leaves the engine
    /// as it is).
    pub head_gasket: Option<i32>,
    /// The physics (`rbr-standalone --physics`); none for NGP 7's.
    pub physics: Option<PhysicsProfile>,
    pub bindings: Bindings,
    pub ffb: ffb::Options,
    /// Each car's own force-feedback sensitivity (`[ffb_cars]`, `rbr_input::ffb::CarSensitivity`): the viewer owns
    /// it while driving, the launcher carries it over and the Controls page edits it.
    pub ffb_cars: ffb::CarSensitivity,
    /// Each car's steering load per surface (`[ffb_load]`, `rbr_input::ffb::Loads`): the viewer tracks it, the
    /// launcher carries it over and shows it.
    pub ffb_load: ffb::Loads,
    /// The viewer's camera choices (`[camera]`, `rbr_render::camera_prefs`): the viewer writes them, the launcher
    /// carries them over and resets a car's.
    pub camera: CameraPrefs,
    /// Each car's gearbox for realistic shifting (`[gearbox]`).
    pub gearboxes: Gearboxes,
    /// The setup each car drives with on each surface (`[setup]`).
    pub setups: SetupChoices,
    /// NGP's UDP telemetry to `ADDR:PORT` (`[telemetry]`, `udp = 127.0.0.1:6776`; `rbr-standalone --telemetry-udp`);
    /// none sends nothing. Set on the Settings page or in the file.
    pub telemetry_udp: Option<String>,
    /// SimHub's packet to `ADDR:PORT` (`[telemetry]`, `simhub = 127.0.0.1:6778`; `rbr-standalone --simhub`), likewise.
    pub simhub: Option<String>,
}

const TELEMETRY: &str = "telemetry";

/// `[telemetry]`'s address `key`.
fn parse_telemetry(sections: &[ini::Section], key: &str) -> Option<String> {
    udp_address(sections.iter().find(|s| s.name == TELEMETRY)?.get(key)?).map(str::to_owned)
}

/// A telemetry address, trimmed: a host and a port after its last `:`; none for anything else.
pub fn udp_address(value: &str) -> Option<&str> {
    let value = value.trim();
    let (host, port) = value.rsplit_once(':')?;
    (!host.is_empty() && port.parse::<u16>().is_ok()).then_some(value)
}

/// Each car's gearbox for realistic shifting, the Drive page's choice by car name (`<car> = synchro|dog`, ours). A car
/// without one is sequential. A car whose spec
/// states its gearbox has that one ([`Gearboxes::for_car`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gearboxes(pub Vec<(String, CarBox)>);

const GEARBOX: &str = "gearbox";

/// A sequential gearbox, every car's until one is chosen.
pub const SEQUENTIAL: CarBox = CarBox { engagement: Engagement::Synchro, sequential: true };

impl Gearboxes {
    fn parse(sections: &[ini::Section]) -> Gearboxes {
        let Some(section) = sections.iter().find(|s| s.name == GEARBOX) else { return Gearboxes::default() };
        let boxes = section
            .entries
            .iter()
            .filter_map(|(car, value)| CarBox::parse_arg(value).filter(|b| !b.sequential).map(|b| (car.clone(), b)));
        Gearboxes(boxes.collect())
    }

    fn to_text(&self) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        let lines = self.0.iter().map(|(car, gearbox)| format!("{car} = {}\n", gearbox.arg()));
        format!("\n[{GEARBOX}]\n{}", lines.collect::<String>())
    }

    /// The gearbox of `car`.
    pub fn of(&self, car: &str) -> CarBox {
        self.0.iter().find(|(c, _)| c == car).map_or(SEQUENTIAL, |(_, b)| *b)
    }

    /// The gearbox `car` drives with: its spec's, else the player's pick.
    pub fn for_car(&self, car: &crate::catalog::Car) -> CarBox {
        car.gearbox.unwrap_or_else(|| self.of(&car.name))
    }

    pub fn set(&mut self, car: &str, gearbox: CarBox) {
        self.0.retain(|(c, _)| c != car);
        if !gearbox.sequential {
            self.0.push((car.to_owned(), gearbox));
        }
    }
}

/// Each physics has its own setups.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetupChoices {
    pub ngp: Picks,
    pub physical: Picks,
}

impl SetupChoices {
    fn parse(sections: &[ini::Section]) -> Self {
        let picks = |name| sections.iter().find(|s| s.name == name).map(Picks::parse).unwrap_or_default();
        let (ngp, mut physical) = (picks("setup"), picks("setup_physical"));
        // Until 2026-12-22 Physical could pick an NGP setup.
        physical.0.retain(|(_, _, name)| !name.starts_with("ngp/") && !name.starts_with("legacy/"));
        Self { ngp, physical }
    }

    fn to_text(&self) -> String {
        if self.ngp.0.is_empty() && self.physical.0.is_empty() {
            return String::new();
        }
        format!("\n[setup]\n{}\n[setup_physical]\n{}", self.ngp.lines(), self.physical.lines())
    }
}

/// A saved setup per car and surface. Absence means the surface default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picks(Vec<(String, String, String)>);

impl Picks {
    fn parse(section: &ini::Section) -> Self {
        let choices = section.entries.iter().filter_map(|(key, name)| {
            let (surface, car) = key.split_once(' ')?;
            let car = car.trim();
            (!car.is_empty() && !name.is_empty()).then(|| (car.to_owned(), surface.to_owned(), name.clone()))
        });
        Self(choices.collect())
    }

    fn lines(&self) -> String {
        self.0.iter().map(|(car, surface, name)| format!("{surface} {car} = {name}\n")).collect()
    }

    /// The setup `car` drives with on `surface`; `None` for the default.
    pub fn of(&self, car: &str, surface: &str) -> Option<&str> {
        self.0.iter().find(|(c, s, _)| c == car && s == surface).map(|(_, _, n)| n.as_str())
    }

    pub fn set(&mut self, car: &str, surface: &str, name: Option<&str>) {
        self.0.retain(|(c, s, _)| !(c == car && s == surface));
        if let Some(name) = name {
            self.0.push((car.to_owned(), surface.to_owned(), name.to_owned()));
        }
    }
}

/// The car of `cars` the first of `names` names, else the first that can start, else the first.
pub fn pick_car<'a>(cars: &[Car], names: impl IntoIterator<Item = &'a String>) -> usize {
    names
        .into_iter()
        .find_map(|name| cars.iter().position(|c| c.name == *name))
        .or_else(|| cars.iter().position(|c| c.unavailable().is_none()))
        .unwrap_or(0)
}

fn on_off(value: Option<String>) -> Option<bool> {
    match value?.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn on_off_text(value: Option<bool>) -> Option<String> {
    value.map(|v| if v { "on" } else { "off" }.to_owned())
}

/// A number as written.
fn text<T: ToString>(value: Option<T>) -> Option<String> {
    value.map(|v| v.to_string())
}

/// A [`Choice`]'s settings word.
fn choice<T: Choice>(value: Option<T>) -> Option<String> {
    value.map(|c| c.name().to_owned())
}

/// A `|` list of names, when any.
fn joined_names(names: &[String]) -> Option<String> {
    (!names.is_empty()).then(|| names.join("|"))
}

/// A `,` list of ids, when any.
fn joined_ids(ids: &[u32]) -> Option<String> {
    (!ids.is_empty()).then(|| ids.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
}

/// The `[launcher]` section's values, read once per key.
struct Launcher<'a> {
    section: Option<&'a ini::Section>,
}

impl Launcher<'_> {
    /// The key's text, when the section sets it.
    fn get(&self, key: &str) -> Option<String> {
        self.section.and_then(|s| s.get(key)).map(str::to_owned)
    }

    /// An `on`/`off` switch.
    fn on_off(&self, key: &str) -> Option<bool> {
        on_off(self.get(key))
    }

    /// A [`Choice`] by its settings word.
    fn choice<T: Choice>(&self, key: &str) -> Option<T> {
        self.get(key).as_deref().and_then(T::parse)
    }

    /// One of `all` by its `name`.
    fn one_of<T: Copy, N: AsRef<str>>(&self, key: &str, all: &[T], name: impl Fn(T) -> N) -> Option<T> {
        named(all, name, &self.get(key)?)
    }

    /// A value parsed from its text.
    fn parsed<T>(&self, key: &str, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
        self.get(key).as_deref().and_then(parse)
    }

    /// A number as written.
    fn number<T: FromStr>(&self, key: &str) -> Option<T> {
        self.get(key).and_then(|v| v.parse().ok())
    }

    /// A number within `range`.
    fn ranged<T: FromStr + PartialOrd>(&self, key: &str, range: std::ops::RangeInclusive<T>) -> Option<T> {
        self.number(key).filter(|v| range.contains(v))
    }

    /// The volumes. A file of before the levers has four besides the overall one, the co-driver's without the trim that
    /// voice has now, the effects' for what is the knocks and the surroundings, the tyres' for the road.
    fn volumes(&self) -> Option<Volumes> {
        let gain = |key: &str| {
            let most = MOST as f32 / 100.0;
            self.number(key).filter(|v: &f32| v.is_finite() && *v >= 0.0).map(|v| v.min(most))
        };
        let old = self.get(Lever::Road.key()).is_none();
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

    /// A word that must not be empty.
    fn word(&self, key: &str) -> Option<String> {
        self.get(key).filter(|v| !v.is_empty())
    }

    /// A `|` list of names, in file order.
    fn names(&self, key: &str) -> Vec<String> {
        self.get(key)
            .map(|v| v.split('|').map(str::trim).filter(|c| !c.is_empty()).map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// A `,` list of ids, in file order.
    fn ids(&self, key: &str) -> Vec<u32> {
        self.get(key).map(|v| v.split(',').filter_map(|m| m.trim().parse().ok()).collect()).unwrap_or_default()
    }
}

impl Settings {
    /// Disc-less mode (phase 7): `no_install = on` with an empty install folder. Old files without the key
    /// mean what they did (empty is no game yet).
    pub fn no_install(&self) -> bool {
        self.no_install == Some(true) && self.install_folder.as_deref().is_none_or(|s| s.trim().is_empty())
    }

    pub fn parse(text: &str) -> Settings {
        let sections = ini::sections(text);
        let launcher = Launcher { section: sections.iter().find(|s| s.name == "launcher") };
        // 1.02's co-driver is gone: a file that chose it gets the built-in pack.
        let voice = launcher.word("codriver_voice");
        let retail = voice.as_deref() == Some(rbr_sound::custom_codriver::RETAIL_VOICE);
        Settings {
            car: launcher.get("car"),
            map: launcher.number("map"),
            circuit: launcher.number("circuit"),
            circuit_laps: launcher.number("circuit_laps"),
            circuit_notes: launcher.on_off("circuit_notes"),
            recent_cars: launcher.names("recent_cars"),
            recent_maps: launcher.ids("recent_maps"),
            favourite_cars: launcher.names("favourite_cars"),
            favourite_maps: launcher.ids("favourite_maps"),
            car_skins: crate::car_skins::parse(launcher.names("car_skins")),
            car_tyres: CarTyres::new([
                (TyreSet::Classic, launcher.names("classic_cars")),
                (TyreSet::Pro, launcher.names("pro_cars")),
            ]),
            light_pod: launcher.choice("light_pod"),
            stage_browser: crate::browser_state::State::read(&sections, "stage_browser"),
            car_browser: crate::browser_state::State::read(&sections, "car_browser"),
            weather: launcher.parsed("weather", WeatherChoice::parse),
            wetness: launcher.parsed("wetness", parse_wetness),
            fog: launcher.choice("fog"),
            clouds: launcher.choice("clouds"),
            precipitation: launcher.choice("precipitation"),
            wear: launcher
                .get("road_wear")
                .and_then(|v| WEARS.iter().position(|wear| *wear == v.as_str()))
                .map(|wear| wear as u32),
            gravel_setup_maps: launcher.ids("gravel_setup_maps"),
            tyre: launcher.get("tyre").and_then(|v| {
                if v == "auto" {
                    Some(TyreChoice::Auto)
                } else {
                    v.parse::<u32>().ok().filter(|n| *n <= 6).map(TyreChoice::Fixed)
                }
            }),
            tyre_start: launcher.choice("tyre_start"),
            air: launcher
                .parsed("air_temp", |v| v.parse().ok().filter(|t| crate::drive_page::AIRS.contains(&Some(*t)))),
            size: launcher.parsed("size", parse_size),
            fov: launcher.ranged("fov", coords::FOV_RANGE_DEGREES),
            chase_fov: launcher.ranged("chase_fov", coords::FOV_RANGE_DEGREES),
            volumes: launcher.volumes(),
            spatial_sound: launcher.parsed("spatial_sound", Listening::parse),
            intercom: launcher.on_off("intercom"),
            codriver: launcher.on_off("codriver"),
            codriver_voice: voice.filter(|_| !retail),
            codriver_style: launcher.word("codriver_style"),
            codriver_pack: if retail {
                Some(crate::codriver_packs::BUILTIN_PACK.to_owned())
            } else {
                launcher.word("codriver_pack")
            },
            builtin_pack: launcher.word("builtin_pack"),
            hud: launcher.on_off("hud"),
            mph: launcher.get("units").and_then(|v| match v.as_str() {
                "mph" => Some(true),
                "kmh" => Some(false),
                _ => None,
            }),
            fps: launcher.on_off("fps"),
            pace_stack: launcher.number("pace_stack").filter(|n| *n <= STACK_MAX),
            pace_card: match (launcher.get("pace_card"), launcher.number::<u16>("pace_card_scale")) {
                (None, None) => None,
                (mode, scale) => Some(PaceCard {
                    mode: mode.and_then(|m| named(&CardMode::ALL, CardMode::name, &m)).unwrap_or_default(),
                    scale: scale.filter(|s| CARD_SCALES.contains(s)).unwrap_or(100),
                }),
            },
            hud_hide: match (launcher.get("hud_hide"), launcher.get("hud_show")) {
                (None, None) => None,
                (hide, show) => Parts::hiding(&hide.unwrap_or_default())
                    .and_then(|parts| parts.with(&show.unwrap_or_default(), true))
                    .ok(),
            },
            hud_layout: match (launcher.get("hud_layout"), launcher.number::<u16>("hud_scale")) {
                (None, None) => None,
                (list, scale) => Layout::parse(&list.unwrap_or_default())
                    .map(|layout| Layout { scale: scale.filter(|s| SCALES.contains(s)).unwrap_or(100), ..layout })
                    .ok(),
            },
            wipers: launcher.parsed("wipers", Switch::parse),
            grass: launcher.choice("grass"),
            windscreen: launcher.on_off("windscreen"),
            motion_blur: launcher.on_off("motion_blur"),
            relief: launcher.on_off("road_relief"),
            render_scale: launcher.number("render_scale").filter(|v| RENDER_SCALES.contains(v)),
            anti_aliasing: launcher.one_of("anti_aliasing", &AntiAliasing::ALL, AntiAliasing::name),
            wet_roads: launcher.choice("wet_roads"),
            detail: launcher.choice("detail"),
            cockpit_lighting: launcher.choice("cockpit_lighting"),
            upscale_textures: launcher.on_off("upscale_textures"),
            present: launcher.parsed("present", Present::parse),
            max_fps: launcher.number("max_fps").filter(|v| FRAME_CAPS.contains(v)),
            mirrors: launcher.parsed("mirrors", |word| match word {
                "off" => Some(false),
                "on" => Some(true),
                _ => named(&Rate::ALL, Rate::name, word).map(|_| true),
            }),
            reflection_rate: launcher
                .one_of("reflection_updates", &Rate::ALL, Rate::name)
                // The old `mirrors` word's rate; its `off` is the mirrors', not the reflections'.
                .or_else(|| launcher.one_of("mirrors", &Rate::ALL, Rate::name).filter(|rate| !rate.off())),
            reflection_scale: launcher.one_of("reflection_resolution", &ReflectionScale::ALL, ReflectionScale::name),
            fullscreen: launcher.on_off("fullscreen"),
            fullscreen_size: launcher.parsed("fullscreen_size", |text| {
                if text == "native" {
                    Some(None)
                } else {
                    parse_size(text).map(Some)
                }
            }),
            triple: launcher.on_off("triple"),
            triple_diagonal: launcher.ranged("triple_diagonal", TRIPLE_DIAGONAL_RANGE),
            triple_bezel: launcher.ranged("triple_bezel", TRIPLE_BEZEL_RANGE),
            triple_distance: launcher.ranged("triple_distance", TRIPLE_DISTANCE_RANGE),
            triple_angle: match launcher.get("triple_angle").as_deref() {
                None => None,
                Some("auto") => Some(None),
                Some(degrees) => degrees.parse::<f32>().ok().filter(|a| TRIPLE_ANGLE_RANGE.contains(a)).map(Some),
            },
            triple_monitors: launcher.parsed("triple_monitors", parse_monitors),
            curved: launcher.on_off("curved"),
            screen_diagonal: launcher.ranged("screen_diagonal", SCREEN_DIAGONAL_RANGE),
            screen_radius: launcher.ranged("screen_radius", SCREEN_RADIUS_RANGE),
            screen_distance: launcher.ranged("screen_distance", SCREEN_DISTANCE_RANGE),
            screen_aspect: match launcher.get("screen_aspect").as_deref() {
                None | Some("auto") => None,
                Some(text) => parse_aspect(text),
            },
            screen_units: launcher.parsed("screen_units", ScreenUnits::parse),
            fov_from_screen: launcher.on_off("fov_from_screen"),
            hdr: launcher.on_off("hdr"),
            hdr_paper_white: launcher.number("hdr_paper_white").filter(|v| HDR_PAPER_WHITES.contains(v)),
            hdr_peak: launcher.number("hdr_peak").filter(|v| HDR_PEAKS.contains(v)),
            perf_log: launcher.on_off("perf_log"),
            start_time: launcher.parsed("start_time", StartTime::parse),
            callout_distance: launcher.number("callout_distance"),
            marker_threshold: launcher.number("marker_threshold"),
            damage: launcher.choice("damage"),
            auto_gears: launcher.on_off("auto_gears"),
            ghost: launcher.get("ghost").map(|v| GhostChoice::parse(&v)),
            install_folder: launcher.word("install_folder"),
            no_install: launcher.on_off("no_install"),
            ngp_physics: launcher.word("ngp_physics"),
            ngp_dll: launcher.get("ngp_dll"),
            head_gasket: launcher.number("head_gasket").filter(|v| *v >= 1),
            // A saved choice naming a retired experimental profile reads as the physical car
            // (`PhysicsProfile::parse`); explicit session flags are refused in `main` instead.
            physics: launcher.choice("physics"),
            bindings: Bindings::parse(text),
            ffb: ffb::Options::parse(text),
            ffb_cars: ffb::CarSensitivity::parse(text),
            ffb_load: ffb::Loads::parse(text),
            camera: {
                // The launcher's own `hide_wheel` of before is the cockpit's `wheel = off`.
                let mut camera = CameraPrefs::parse(text);
                camera.cockpit.wheel &= launcher.on_off("hide_wheel") != Some(true);
                camera
            },
            gearboxes: Gearboxes::parse(&sections),
            setups: SetupChoices::parse(&sections),
            telemetry_udp: parse_telemetry(&sections, "udp"),
            simhub: parse_telemetry(&sections, "simhub"),
        }
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("[launcher]\n");
        let volume = |lever: Lever| (lever.key(), text(self.volumes.map(|v| v[lever])));
        for (key, value) in [
            ("car", self.car.clone()),
            ("map", text(self.map)),
            ("circuit", text(self.circuit)),
            ("circuit_laps", text(self.circuit_laps)),
            ("circuit_notes", on_off_text(self.circuit_notes)),
            ("recent_cars", joined_names(&self.recent_cars)),
            ("recent_maps", joined_ids(&self.recent_maps)),
            ("favourite_cars", joined_names(&self.favourite_cars)),
            ("favourite_maps", joined_ids(&self.favourite_maps)),
            ("car_skins", crate::car_skins::join(&self.car_skins)),
            ("classic_cars", joined_names(&self.car_tyres.on(TyreSet::Classic))),
            ("pro_cars", joined_names(&self.car_tyres.on(TyreSet::Pro))),
            ("light_pod", choice(self.light_pod)),
            ("weather", self.weather.as_ref().map(WeatherChoice::to_text)),
            ("wetness", self.wetness.map(wetness_name).map(str::to_owned)),
            ("fog", choice(self.fog)),
            ("clouds", choice(self.clouds)),
            ("precipitation", choice(self.precipitation)),
            ("gravel_setup_maps", joined_ids(&self.gravel_setup_maps)),
            ("road_wear", self.wear.map(|v| WEARS[v.min(2) as usize].to_owned())),
            (
                "tyre",
                self.tyre.map(|v| match v {
                    TyreChoice::Auto => "auto".to_owned(),
                    TyreChoice::Fixed(n) => n.to_string(),
                }),
            ),
            ("tyre_start", choice(self.tyre_start)),
            ("air_temp", text(self.air)),
            ("size", self.size.map(|(w, h)| format!("{w}x{h}"))),
            ("fov", text(self.fov)),
            ("chase_fov", text(self.chase_fov)),
            volume(Lever::Overall),
            volume(Lever::CoDriver),
            volume(Lever::Engine),
            volume(Lever::Gears),
            volume(Lever::Road),
            volume(Lever::Knocks),
            volume(Lever::Surroundings),
            ("spatial_sound", self.spatial_sound.map(|l| l.name().to_owned())),
            ("intercom", on_off_text(self.intercom)),
            ("codriver", on_off_text(self.codriver)),
            ("codriver_voice", self.codriver_voice.clone()),
            ("codriver_style", self.codriver_style.clone()),
            ("codriver_pack", self.codriver_pack.clone()),
            ("builtin_pack", self.builtin_pack.clone()),
            ("hud", on_off_text(self.hud)),
            ("units", self.mph.map(|v| if v { "mph" } else { "kmh" }.to_owned())),
            ("fps", on_off_text(self.fps)),
            ("pace_stack", text(self.pace_stack)),
            ("pace_card", self.pace_card.map(|c| c.mode.name().to_owned())),
            ("pace_card_scale", self.pace_card.filter(|c| c.scale != 100).map(|c| c.scale.to_string())),
            ("wipers", self.wipers.map(|v| v.name().to_owned())),
            ("hud_hide", self.hud_hide.and_then(|p| p.hidden())),
            ("hud_show", self.hud_hide.and_then(|p| p.shown())),
            ("hud_scale", self.hud_layout.filter(|l| l.scale != 100).map(|l| l.scale.to_string())),
            ("hud_layout", self.hud_layout.and_then(|l| l.list())),
            ("callout_distance", text(self.callout_distance)),
            ("marker_threshold", text(self.marker_threshold)),
            ("damage", choice(self.damage)),
            ("auto_gears", on_off_text(self.auto_gears)),
            ("ghost", self.ghost.as_ref().map(GhostChoice::to_text)),
            ("install_folder", self.install_folder.clone()),
            ("no_install", on_off_text(self.no_install)),
            ("ngp_physics", self.ngp_physics.clone()),
            ("ngp_dll", self.ngp_dll.clone()),
            ("head_gasket", text(self.head_gasket)),
            ("physics", choice(self.physics)),
            ("render_scale", text(self.render_scale)),
            ("anti_aliasing", self.anti_aliasing.map(|v| v.name().to_owned())),
            ("wet_roads", choice(self.wet_roads)),
            ("detail", choice(self.detail)),
            ("cockpit_lighting", choice(self.cockpit_lighting)),
            ("upscale_textures", on_off_text(self.upscale_textures)),
            ("present", self.present.map(|v| v.name().to_owned())),
            ("max_fps", text(self.max_fps)),
            ("mirrors", on_off_text(self.mirrors)),
            ("reflection_updates", self.reflection_rate.map(Rate::name)),
            ("reflection_resolution", self.reflection_scale.map(|s| s.name().to_owned())),
            ("fullscreen", on_off_text(self.fullscreen)),
            (
                "fullscreen_size",
                self.fullscreen_size.map(|size| size.map_or("native".to_owned(), |(w, h)| format!("{w}x{h}"))),
            ),
            ("triple", on_off_text(self.triple)),
            ("triple_diagonal", text(self.triple_diagonal)),
            ("triple_bezel", text(self.triple_bezel)),
            ("triple_distance", text(self.triple_distance)),
            ("triple_angle", self.triple_angle.map(|angle| angle.map_or_else(|| "auto".to_owned(), |a| a.to_string()))),
            ("triple_monitors", self.triple_monitors.clone().map(|monitors| monitors.join(","))),
            ("curved", on_off_text(self.curved)),
            ("screen_diagonal", text(self.screen_diagonal)),
            ("screen_radius", text(self.screen_radius)),
            ("screen_distance", text(self.screen_distance)),
            ("screen_aspect", self.screen_aspect.map(|(w, h)| format!("{w}:{h}"))),
            ("screen_units", self.screen_units.map(|units| units.name().to_owned())),
            ("fov_from_screen", on_off_text(self.fov_from_screen)),
            ("hdr", on_off_text(self.hdr)),
            ("hdr_paper_white", text(self.hdr_paper_white)),
            ("hdr_peak", text(self.hdr_peak)),
            ("start_time", self.start_time.map(StartTime::to_text)),
            ("perf_log", on_off_text(self.perf_log)),
            ("grass", choice(self.grass)),
            ("windscreen", on_off_text(self.windscreen)),
            ("motion_blur", on_off_text(self.motion_blur)),
            ("road_relief", on_off_text(self.relief)),
        ] {
            if let Some(v) = value {
                out.push_str(&format!("{key} = {v}\n"));
            }
        }
        out.push_str(&self.stage_browser.to_text("stage_browser"));
        out.push_str(&self.car_browser.to_text("car_browser"));
        out.push('\n');
        out.push_str(&self.bindings.to_text());
        out.push('\n');
        out.push_str(&self.ffb.to_text());
        out.push('\n');
        out.push_str(&self.ffb_cars.to_text());
        out.push('\n');
        out.push_str(&self.ffb_load.to_text());
        out.push('\n');
        out.push_str(&self.camera.to_text());
        out.push_str(&self.gearboxes.to_text());
        out.push_str(&self.setups.to_text());
        if self.telemetry_udp.is_some() || self.simhub.is_some() {
            out.push_str(&format!("\n[{TELEMETRY}]\n"));
        }
        for (key, to) in [("udp", &self.telemetry_udp), ("simhub", &self.simhub)] {
            if let Some(to) = to {
                out.push_str(&format!("{key} = {to}\n"));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{anti_aliasing_args, clock_args, render_scale_args};

    #[test]
    fn an_empty_dll_choice_preserves_automatic_discovery() {
        let settings = Settings::parse("[launcher]\nngp_dll = \n");
        assert_eq!(settings.ngp_dll.as_deref(), Some(""));
        assert_eq!(Settings::parse(&settings.to_text()).ngp_dll.as_deref(), Some(""));
        assert_eq!(Settings::default().ngp_dll, None);
    }

    /// Disc-less mode is one flag: old files without it still mean what they did.
    #[test]
    fn no_install_round_trips_and_defaults_to_install() {
        assert_eq!(Settings::default().no_install, None);
        assert_eq!(Settings::parse("").no_install, None);
        let on = Settings { no_install: Some(true), ..Settings::default() };
        let text = on.to_text();
        assert!(text.contains("no_install = on\n"), "{text}");
        assert_eq!(Settings::parse(&text).no_install, Some(true));
        assert_eq!(Settings::parse("[launcher]\nno_install = off\n").no_install, Some(false));
    }

    /// Every field set: `to_text` then `parse` is the identity, and `full_settings_golden` pins the text.
    fn full_settings() -> Settings {
        Settings {
            car: Some("COROLLA".into()),
            map: Some(54),
            circuit: Some(1654149),
            circuit_laps: Some(3),
            circuit_notes: Some(true),
            recent_cars: vec!["COROLLA".into(), "Mitsubishi Lancer Evo IX N4".into()],
            recent_maps: vec![54, 129],
            favourite_cars: vec!["XSARA".into(), "Mitsubishi Lancer Evo IX N4".into()],
            favourite_maps: vec![129, 54, 300],
            car_skins: [("IMPREZA03".to_owned(), "none".to_owned()), ("pack-evo".to_owned(), "Red".to_owned())].into(),
            car_tyres: CarTyres::new([
                (TyreSet::Classic, vec!["IMPREZA03".to_owned(), "pack-evo".to_owned()]),
                (TyreSet::Pro, vec!["spec-alpine".to_owned()]),
            ]),
            light_pod: Some(rbr_render::car::LightPod::On),
            stage_browser: Default::default(),
            car_browser: Default::default(),
            weather: Some(WeatherChoice::Preset(Preset::Bad)),
            wetness: Some(2),
            fog: Some(Fog::Heavy),
            clouds: Some(Clouds::Partly),
            precipitation: Some(Rain::Moderate),
            wear: Some(2),
            gravel_setup_maps: vec![41, 1627076],
            tyre: Some(TyreChoice::Fixed(5)),
            tyre_start: Some(TyreStart::Preheated),
            air: Some(-5),
            size: Some((1920, 1080)),
            fov: Some(72.5),
            chase_fov: Some(80.0),
            volumes: Some(Volumes::parse("0.75,1.5,0.5,1,2,0,1").unwrap()),
            spatial_sound: Some(Listening::Headphones),
            intercom: Some(true),
            codriver: Some(false),
            codriver_voice: Some("Janne Laahanen EnNu A".into()),
            codriver_style: Some("Numeric.ini".into()),
            codriver_pack: Some("luppis".into()),
            builtin_pack: Some("kokoro-daniel".into()),
            hud: Some(false),
            mph: Some(true),
            fps: Some(true),
            pace_stack: Some(2),
            pace_card: Some(PaceCard { mode: CardMode::Card, scale: 150 }),
            hud_hide: Some(Parts::hiding("progress,car").unwrap()),
            hud_layout: Some(Layout { scale: 125, ..Layout::parse("dash:-40,0").unwrap() }),
            wipers: Some(Switch::Intermittent),
            grass: Some(Grass::Dense),
            windscreen: Some(false),
            motion_blur: Some(true),
            relief: Some(false),
            render_scale: Some(75),
            anti_aliasing: Some(AntiAliasing::Off),
            wet_roads: Some(WetRoads::Low),
            detail: Some(Detail::Ultra),
            cockpit_lighting: Some(CockpitLighting::Low),
            upscale_textures: Some(true),
            present: Some(Present::Immediate),
            max_fps: Some(120),
            mirrors: Some(true),
            reflection_rate: Some(Rate::ALL[1]),
            reflection_scale: Some(ReflectionScale::ThreeQuarters),
            fullscreen: Some(false),
            fullscreen_size: Some(Some((2560, 1440))),
            triple: Some(true),
            triple_diagonal: Some(32.0),
            triple_bezel: Some(8.0),
            triple_distance: Some(65.0),
            triple_angle: Some(Some(45.0)),
            triple_monitors: Some(["HDMI-1".into(), "DP-1".into(), "HDMI-2".into()]),
            curved: Some(true),
            screen_diagonal: Some(38.0),
            screen_radius: Some(2300.0),
            screen_distance: Some(80.0),
            screen_aspect: Some((32, 9)),
            screen_units: Some(ScreenUnits::In),
            fov_from_screen: Some(true),
            hdr: Some(true),
            hdr_paper_white: Some(240),
            hdr_peak: Some(0),
            perf_log: Some(true),
            start_time: Some(StartTime::Baked),
            callout_distance: Some(0.5),
            marker_threshold: Some(12.5),
            damage: Some(DamageLevel::Realistic),
            auto_gears: Some(true),
            ghost: Some(GhostChoice::File("me_54.ghc".into())),
            install_folder: Some("/games/Richard Burns Rally".into()),
            no_install: None,
            ngp_physics: Some("/games/rbr-ngp/physics.rbz".into()),
            ngp_dll: Some("/games/ngp/Plugins/NGP.dll".into()),
            head_gasket: Some(10),
            physics: Some(PhysicsProfile::Physical),
            bindings: Bindings { input_rate: 500, ..Default::default() },
            ffb: ffb::Options { rate: 500, ..Default::default() },
            ffb_cars: ffb::CarSensitivity {
                cars: [("rsf-24".to_owned(), [90, 100, 110]), ("COROLLA".to_owned(), [120, 120, 130])].into(),
            },
            ffb_load: ffb::Loads::parse("[ffb_load]\nrsf-24 tarmac = 0,12,340\n"),
            camera: CameraPrefs::parse("[camera]\nview = bonnet\nrsf-24 chase = 0 0.5 -1\n"),
            gearboxes: Gearboxes(vec![(
                "Ford Escort Mk II".into(),
                CarBox { engagement: Engagement::Dog, sequential: false },
            )]),
            setups: SetupChoices {
                ngp: Picks(vec![
                    ("Skoda Fabia R5".into(), "gravel".into(), "fast".into()),
                    ("XSARA".into(), "tarmac".into(), "dry grip".into()),
                ]),
                physical: Picks::default(),
            },
            telemetry_udp: Some("192.168.1.20:6776".into()),
            simhub: Some("127.0.0.1:6778".into()),
        }
    }

    #[test]
    fn picker_state_is_saved_in_the_players_settings() {
        let state = crate::browser_state::State {
            collection: Some("country:FI".into()),
            query: "forest 50%".into(),
            sort: "newest".into(),
            filter: "2".into(),
            length: "1".into(),
            class: "FI".into(),
            source: "RallySimFans · BTB".into(),
            selected: Some("621".into()),
            scroll: 720.0,
        };
        let settings = Settings {
            stage_browser: state,
            car_browser: crate::browser_state::State {
                collection: Some("class:Group A".into()),
                query: "bmw".into(),
                selected: Some("BMW M3".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let restored = Settings::parse(&settings.to_text());
        assert_eq!(restored.stage_browser, settings.stage_browser);
        assert_eq!(restored.car_browser, settings.car_browser);
    }

    #[test]
    fn old_experimental_choices_save_as_physical_and_leave_session_profiles_distinct() {
        assert_eq!(Settings::default().physics.unwrap_or_default(), PhysicsProfile::Ngp);
        for name in ["experimental", "experimental-brush", "experimental-path", "physical"] {
            let settings = Settings::parse(&format!("[launcher]\nphysics = {name}\n"));
            assert_eq!(settings.physics, Some(PhysicsProfile::Physical));
            assert!(settings.to_text().lines().any(|line| line == "physics = physical"));
        }
        assert_eq!(PhysicsProfile::from_flag("experimental"), None);
        assert_ne!(PhysicsProfile::Physical.id().line(), PhysicsProfile::Ngp.id().line());
    }

    #[test]
    fn each_physics_keeps_its_own_setup_choices() {
        let text = "[setup]\ngravel Evo II = tarmac/Fast\n\n[setup_physical]\ngravel Evo II = ngp/tarmac/Fast\n\
                    snow Evo II = legacy/Ice\ntarmac Evo II = Loose\n";
        let setups = Settings::parse(text).setups;
        assert_eq!(setups.ngp.of("Evo II", "gravel"), Some("tarmac/Fast"));
        // An NGP setup picked on Physical before is the default.
        assert_eq!(["gravel", "snow", "tarmac"].map(|s| setups.physical.of("Evo II", s)), [None, None, Some("Loose")]);
        let settings = Settings { setups, ..Settings::default() };
        assert_eq!(Settings::parse(&settings.to_text()).setups, settings.setups);
        assert_eq!(Settings::parse("[setup]\ngravel Evo II = Fast\n").setups.physical, Picks::default());
    }

    #[test]
    fn settings_round_trip() {
        let settings = full_settings();
        let text = settings.to_text();
        assert!(
            text.ends_with(
                "\n[ffb_cars]\nCOROLLA = 120,120,130\nrsf-24 = 90,100,110\n\n[ffb_load]\nrsf-24 tarmac = 0,12,340\n\n\
                 [camera]\nview = bonnet\n\
                 rsf-24 chase = 0 0.5 -1\n\n[gearbox]\nFord Escort Mk II = dog\n\n\
                 [setup]\ngravel Skoda Fabia R5 = fast\ntarmac XSARA = dry grip\n\n[setup_physical]\n\n[telemetry]\nudp = 192.168.1.20:6776\n\
                 simhub = 127.0.0.1:6778\n"
            ),
            "{text}"
        );
        assert_eq!(Settings::parse(&text), settings);
        // An address without a port, or with a bad one, sends nothing.
        for bad in ["", "127.0.0.1", "127.0.0.1:port", ":6776", "127.0.0.1:70000"] {
            assert_eq!(Settings::parse(&format!("[telemetry]\nudp = {bad}\n")).telemetry_udp, None, "{bad}");
        }
        // The Settings page's field, trimmed.
        assert_eq!(udp_address(" rig.local:20777 "), Some("rig.local:20777"));
        // An older `[ffb] sensitivity_car<id>` reads as `rsf-<id>`, losing to the section's own entry.
        assert_eq!(
            Settings::parse("[ffb]\nsensitivity_car24 = 1,2,3\n[ffb_cars]\nrsf-24 = 90,100,110\n").ffb_cars.cars,
            [("rsf-24".to_owned(), [90, 100, 110])].into()
        );
        // A car without a gearbox is sequential; picking sequential forgets it.
        let mut gearboxes = settings.gearboxes.clone();
        assert_eq!(gearboxes.of("Skoda Fabia R5"), SEQUENTIAL);
        assert!(!gearboxes.of("Ford Escort Mk II").sequential);
        // A spec's gearbox wins over a pick saved before it was stated.
        let escort = crate::catalog::Car { name: "Ford Escort Mk II".into(), ..Default::default() };
        assert_eq!(gearboxes.for_car(&escort).arg(), "dog");
        let synchro = Some(CarBox { engagement: Engagement::Synchro, sequential: false });
        assert_eq!(gearboxes.for_car(&crate::catalog::Car { gearbox: synchro, ..escort }).arg(), "synchro");
        gearboxes.set("Ford Escort Mk II", SEQUENTIAL);
        assert_eq!(gearboxes, Gearboxes::default());
        // A setup is kept per car and surface; the default forgets it.
        let mut setups = settings.setups.ngp.clone();
        assert_eq!(setups.of("Skoda Fabia R5", "gravel"), Some("fast"));
        assert_eq!(setups.of("Skoda Fabia R5", "tarmac"), None);
        setups.set("Skoda Fabia R5", "gravel", None);
        setups.set("XSARA", "tarmac", None);
        assert_eq!(setups, Picks::default());
        assert_eq!(Settings::parse(&text), settings);
        assert!(text.contains("map = 54\ncircuit = 1654149\ncircuit_laps = 3\ncircuit_notes = on\nrecent_cars = COROLLA|Mitsubishi Lancer Evo IX N4\nrecent_maps = 54,129\nfavourite_cars = XSARA|Mitsubishi Lancer Evo IX N4\nfavourite_maps = 129,54,300\ncar_skins = IMPREZA03:none|pack-evo:Red\nclassic_cars = IMPREZA03|pack-evo\n"));
        assert!(text.contains("fov = 72.5\nchase_fov = 80\nvolume = 0.75\n"), "the game chase's camera page is gone");
        // Any other word is a season row's section, not a preset.
        assert_eq!(Settings::parse("[launcher]\nweather = dry\n").weather, Some(WeatherChoice::Row("dry".into())));
        assert_eq!(Settings::parse(""), Settings::default());
        // The built-in pack's install record round-trips.
        assert_eq!(Settings::parse("[launcher]\nbuiltin_pack = on\n").builtin_pack.as_deref(), Some("on"));
        let recorded = Settings { builtin_pack: Some("kokoro-daniel".into()), ..Settings::default() };
        let recorded_text = recorded.to_text();
        assert!(recorded_text.contains("builtin_pack = kokoro-daniel\n"), "{recorded_text}");
        assert_eq!(Settings::parse(&recorded_text), recorded);
        assert_eq!(Settings::parse("[launcher]\nchase_fov = 121\n").chase_fov, None);
        assert_eq!(Settings::parse("[launcher]\nchase_fov = 100\n").chase_fov, Some(100.0));
        // A volume that is none keeps the default, one past the slider its end.
        let volumes = |lines: &str| Settings::parse(&format!("[launcher]\n{lines}")).volumes.map(|v| v.list());
        assert_eq!(volumes("road_volume = 3\ngears_volume = loud\nknocks_volume = -1\n").unwrap(), "1,1,1,1,2,1,1");
        assert_eq!((volumes("engine_volume = \n"), volumes("size = 1x1\n")), (None, None));
        // A file of before the levers: its four go to what they covered, the co-driver's less the trim it has now.
        let old =
            "volume = 0.8\nengine_volume = 0.5\ncodriver_volume = 1.61\neffects_volume = 1.25\ntyres_volume = 0\n";
        assert_eq!(volumes(old).unwrap(), "0.8,1,0.5,0.5,0,1.25,1.25");
        assert_eq!(Settings::parse("[launcher]\nspatial_sound = on\n").spatial_sound, None);
        assert!(text.contains("codriver = off\ncodriver_voice = Janne Laahanen EnNu A\ncodriver_style = Numeric.ini\n"));
        assert!(
            text.contains(
                "codriver_style = Numeric.ini\ncodriver_pack = luppis\nbuiltin_pack = kokoro-daniel\nhud = off\n"
            ),
            "{text}"
        );
        // The old notes, range and particles keys are no longer read, and so not written back.
        let old = Settings::parse(
            "[launcher]\nnotes_pack = tanner-notes\nnotes_set = LuppisV3\nmy_pacenotes = off\ncodriver_ranges = Rbr.ini\n\
             particles = off\n",
        );
        assert_eq!(old, Settings::default());
        let saved = old.to_text();
        for key in ["notes_pack", "notes_set", "my_pacenotes", "codriver_ranges", "particles"] {
            assert!(!saved.contains(key), "{key}");
        }
        assert!(text.contains("hud = off\nunits = mph\nfps = on\npace_stack = 2\npace_card = card\npace_card_scale = 150\nwipers = intermittent\n"));
        assert!(text.contains("wipers = intermittent\nhud_hide = progress,car\n"), "{text}");
        assert!(
            text.contains("perf_log = on\ngrass = dense\nwindscreen = off\nmotion_blur = on\nroad_relief = off\n"),
            "{text}"
        );
        // The soft car shadow, the tyre marks, the cockpit light, our lighting and the working dials are always on:
        // their keys are no longer read, nor written back.
        let old = Settings::parse(
            "[launcher]\ncontact = off\nmarks = off\ncabin = off\nvolumetrics = on\nlighting = off\ndials = off\n",
        );
        assert_eq!(old, Settings::default());
        assert!(["contact", "marks", "cabin", "volumetrics", "lighting", "dials"]
            .iter()
            .all(|key| !old.to_text().contains(key)));
        assert!(text.contains("start_time = baked\nperf_log = on\n"), "{text}");
        assert_eq!(Settings::parse("[launcher]\nperf_log = maybe\n").perf_log, None);
        assert_eq!(Settings::parse("").perf_log, None);
        assert_eq!(Settings::parse("[launcher]\nstart_time = 16:30\n").start_time, None);
        assert_eq!(
            Settings::parse("[launcher]\nstart_time = best\n").start_time,
            Some(StartTime::Moment(crate::time_of_day::Moment::Best))
        );
        assert_eq!(Settings::parse("[launcher]\nstart_time = baked\n").start_time, Some(StartTime::Baked));
        assert_eq!(clock_args(Some(5 * 60)), ["--clock", "05:00"]);
        assert!(clock_args(None).is_empty());
        assert!(text.contains("render_scale = 75\nanti_aliasing = off\nwet_roads = low\ndetail = ultra\n"), "{text}");
        assert_eq!(Settings::parse("[launcher]\ndetail = high\n").detail, Some(Detail::High));
        let low = Settings::parse("[launcher]\ncockpit_lighting = low\n").cockpit_lighting;
        assert_eq!(low, Some(CockpitLighting::Low));
        assert_eq!(Settings::parse("[launcher]\nwet_roads = medium\n").wet_roads, Some(WetRoads::Medium));
        assert!(text.contains("present = immediate\nmax_fps = 120\nmirrors = on\nreflection_updates = 2\nreflection_resolution = 75\n"), "{text}");
        assert_eq!(Settings::parse("[launcher]\nmax_fps = 100\n").max_fps, None);
        assert!(
            text.contains(
                "triple = on\ntriple_diagonal = 32\ntriple_bezel = 8\ntriple_distance = 65\ntriple_angle = 45\n\
                 triple_monitors = HDMI-1,DP-1,HDMI-2\n"
            ),
            "{text}"
        );
        assert_eq!(Settings::parse("[launcher]\ntriple = maybe\n").triple, None);
        assert_eq!(Settings::parse("[launcher]\ntriple_angle = auto\n").triple_angle, Some(None));
        assert_eq!(Settings::parse("[launcher]\ntriple_angle = 45\n").triple_angle, Some(Some(45.0)));
        assert_eq!(Settings::parse("[launcher]\ntriple_angle = 91\n").triple_angle, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_aspect = 32:9\n").screen_aspect, Some((32, 9)));
        assert_eq!(Settings::parse("[launcher]\nscreen_aspect = auto\n").screen_aspect, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_aspect = wide\n").screen_aspect, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_aspect = 16:0\n").screen_aspect, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_units = in\n").screen_units, Some(ScreenUnits::In));
        assert_eq!(Settings::parse("[launcher]\nscreen_units = cm\n").screen_units, Some(ScreenUnits::Cm));
        assert_eq!(Settings::parse("[launcher]\nscreen_units = px\n").screen_units, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_units = \n").screen_units, None);
        assert_eq!(Settings::parse("[launcher]\ntriple_monitors = HDMI-1,DP-1\n").triple_monitors, None);
        assert_eq!(render_scale_args(67), ["--render-scale", "0.67"]);
        assert_eq!(render_scale_args(87), ["--render-scale", "0.87"]);
        assert!(render_scale_args(100).is_empty());
        assert_eq!(Settings::parse("[launcher]\nrender_scale = 0\n").render_scale, None);
        // The frame's anti-aliasing: off only reaches the viewer at full size; below it the TAA must upscale.
        assert_eq!(anti_aliasing_args(100, AntiAliasing::Off), ["--anti-aliasing", "off"].map(str::to_owned));
        assert!(anti_aliasing_args(100, AntiAliasing::Taa).is_empty());
        assert!(anti_aliasing_args(75, AntiAliasing::Off).is_empty());
        assert_eq!(Settings::parse("[launcher]\nanti_aliasing = off\n").anti_aliasing, Some(AntiAliasing::Off));
        assert_eq!(Settings::parse("[launcher]\nanti_aliasing = taa\n").anti_aliasing, Some(AntiAliasing::Taa));
        assert_eq!(Settings::parse("[launcher]\nanti_aliasing = msaa\n").anti_aliasing, None);
        assert_eq!(
            Settings::parse("[launcher]\nanti_aliasing = off\n").to_text().matches("anti_aliasing = off").count(),
            1
        );
        assert!(text.contains("damage = realistic\nauto_gears = on\n"));
        assert_eq!(
            Settings::parse("[launcher]\nweather = random\n").weather,
            Some(WeatherChoice::Preset(Preset::Random))
        );
        // A specific row is its section name, and the wetness and fog overrides round-trip (absent: from weather).
        assert_eq!(
            Settings::parse("[launcher]\nweather = 21O_E_heavyfog_heavycloud\n").weather,
            Some(WeatherChoice::Row("21O_E_heavyfog_heavycloud".into()))
        );
        assert!(
            text.contains("weather = bad\nwetness = wet\nfog = heavy\nclouds = partly\nprecipitation = moderate\n"),
            "{text}"
        );
        assert_eq!(Settings::parse(&text).weather, Some(WeatherChoice::Preset(Preset::Bad)), "{text}");
        assert_eq!((Settings::parse(&text).wetness, Settings::parse(&text).fog), (Some(2), Some(Fog::Heavy)));
        assert_eq!(Settings::parse("[launcher]\nweather = \nwetness = soaked\nfog = mist\n").weather, None);
        assert_eq!(Settings::parse("[launcher]\nwetness = damp\n").wetness, Some(1));
        assert_eq!(Settings::parse("[launcher]\nfog = light\n").fog, Some(Fog::Light));
        assert_eq!(
            (Settings::parse(&text).clouds, Settings::parse(&text).precipitation),
            (Some(Clouds::Partly), Some(Rain::Moderate))
        );
        assert_eq!(Settings::parse("[launcher]\nclouds = storm\nprecipitation = hail\n").clouds, None);
        assert_eq!(Settings::parse("[launcher]\nprecipitation = none\n").precipitation, Some(Rain::None));
        assert_eq!(Settings::parse("[launcher]\nghost = best\n").ghost, Some(GhostChoice::Best));
        let best = Path::new("/l").join("ghosts").join("Best_54.ghc");
        let args = GhostChoice::Best.viewer_args(Path::new("/l"), &best, &Default::default());
        assert_eq!(args[..2], ["--best-ghost".to_owned(), best.display().to_string()]);
        assert!(GhostChoice::File("gone_54.ghc".into())
            .viewer_args(Path::new("/l"), &best, &Default::default())
            .is_empty());
        assert_eq!(Settings::parse("[launcher]\ndamage = hard\nauto_gears = yes\n"), Settings::default());
        // The old 1.02 season's keys are no longer read.
        assert_eq!(
            Settings::parse("[launcher]\nchampionship_skill = champion\nchampionship_team = 5\n"),
            Settings::default()
        );
    }

    #[test]
    fn full_settings_golden() {
        // Every key in file order, every section: any move, rename or reword fails here.
        let text = full_settings().to_text();
        assert_eq!(
            text,
            concat!(
                "[launcher]\n",
                "car = COROLLA\n",
                "map = 54\n",
                "circuit = 1654149\n",
                "circuit_laps = 3\n",
                "circuit_notes = on\n",
                "recent_cars = COROLLA|Mitsubishi Lancer Evo IX N4\n",
                "recent_maps = 54,129\n",
                "favourite_cars = XSARA|Mitsubishi Lancer Evo IX N4\n",
                "favourite_maps = 129,54,300\n",
                "car_skins = IMPREZA03:none|pack-evo:Red\n",
                "classic_cars = IMPREZA03|pack-evo\n",
                "pro_cars = spec-alpine\n",
                "light_pod = on\n",
                "weather = bad\n",
                "wetness = wet\n",
                "fog = heavy\n",
                "clouds = partly\n",
                "precipitation = moderate\n",
                "gravel_setup_maps = 41,1627076\n",
                "road_wear = worn\n",
                "tyre = 5\n",
                "tyre_start = preheated\n",
                "air_temp = -5\n",
                "size = 1920x1080\n",
                "fov = 72.5\n",
                "chase_fov = 80\n",
                "volume = 0.75\n",
                "codriver_volume = 1.5\n",
                "engine_volume = 0.5\n",
                "gears_volume = 1\n",
                "road_volume = 2\n",
                "knocks_volume = 0\n",
                "surroundings_volume = 1\n",
                "spatial_sound = headphones\n",
                "intercom = on\n",
                "codriver = off\n",
                "codriver_voice = Janne Laahanen EnNu A\n",
                "codriver_style = Numeric.ini\n",
                "codriver_pack = luppis\n",
                "builtin_pack = kokoro-daniel\n",
                "hud = off\n",
                "units = mph\n",
                "fps = on\n",
                "pace_stack = 2\n",
                "pace_card = card\n",
                "pace_card_scale = 150\n",
                "wipers = intermittent\n",
                "hud_hide = progress,car\n",
                "hud_scale = 125\n",
                "hud_layout = dash:-40,0\n",
                "callout_distance = 0.5\n",
                "marker_threshold = 12.5\n",
                "damage = realistic\n",
                "auto_gears = on\n",
                "ghost = me_54.ghc\n",
                "install_folder = /games/Richard Burns Rally\n",
                "ngp_physics = /games/rbr-ngp/physics.rbz\n",
                "ngp_dll = /games/ngp/Plugins/NGP.dll\n",
                "head_gasket = 10\n",
                "physics = physical\n",
                "render_scale = 75\n",
                "anti_aliasing = off\n",
                "wet_roads = low\n",
                "detail = ultra\n",
                "cockpit_lighting = low\n",
                "upscale_textures = on\n",
                "present = immediate\n",
                "max_fps = 120\n",
                "mirrors = on\n",
                "reflection_updates = 2\n",
                "reflection_resolution = 75\n",
                "fullscreen = off\n",
                "fullscreen_size = 2560x1440\n",
                "triple = on\n",
                "triple_diagonal = 32\n",
                "triple_bezel = 8\n",
                "triple_distance = 65\n",
                "triple_angle = 45\n",
                "triple_monitors = HDMI-1,DP-1,HDMI-2\n",
                "curved = on\n",
                "screen_diagonal = 38\n",
                "screen_radius = 2300\n",
                "screen_distance = 80\n",
                "screen_aspect = 32:9\n",
                "screen_units = in\n",
                "fov_from_screen = on\n",
                "hdr = on\n",
                "hdr_paper_white = 240\n",
                "hdr_peak = 0\n",
                "start_time = baked\n",
                "perf_log = on\n",
                "grass = dense\n",
                "windscreen = off\n",
                "motion_blur = on\n",
                "road_relief = off\n",
                "\n",
                "[controls]\n",
                "shifting = simplified\n",
                "invert axes = \n",
                "input rate = 500\n",
                "throttle = ArrowUp\n",
                "throttle pad = \n",
                "brake = ArrowDown\n",
                "brake pad = \n",
                "steer left = ArrowLeft\n",
                "steer left pad = \n",
                "steer right = ArrowRight\n",
                "steer right pad = \n",
                "handbrake = Space\n",
                "handbrake pad = \n",
                "clutch = \n",
                "clutch pad = \n",
                "gear up = KeyA\n",
                "gear up pad = \n",
                "gear down = KeyZ\n",
                "gear down pad = \n",
                "restart = KeyR\n",
                "restart pad = \n",
                "call for help = KeyH\n",
                "call for help pad = \n",
                "wipers = KeyI\n",
                "wipers pad = \n",
                "headlights = KeyL\n",
                "headlights pad = \n",
                "ignition = KeyE\n",
                "ignition pad = \n",
                "reverse = \n",
                "reverse pad = \n",
                "neutral = \n",
                "neutral pad = \n",
                "gear 1 = \n",
                "gear 1 pad = \n",
                "gear 2 = \n",
                "gear 2 pad = \n",
                "gear 3 = \n",
                "gear 3 pad = \n",
                "gear 4 = \n",
                "gear 4 pad = \n",
                "gear 5 = \n",
                "gear 5 pad = \n",
                "gear 6 = \n",
                "gear 6 pad = \n",
                "gear 7 = \n",
                "gear 7 pad = \n",
                "look back = KeyB\n",
                "look back pad = \n",
                "camera = KeyC\n",
                "camera pad = \n",
                "pause = Escape\n",
                "pause pad = \n",
                "gauge mode = End\n",
                "gauge mode pad = \n",
                "\n",
                "[steering]\n",
                "stick_dead_zone = 5\n",
                "stick_saturation = 95\n",
                "stick_rise = 6.67\n",
                "stick_fall = 10\n",
                "stick_curve = 100\n",
                "stick_fade = 75\n",
                "stick_fade_speed = 180\n",
                "stick_slip_angle = 40\n",
                "key_rise = 2.5\n",
                "key_fall = 5\n",
                "\n",
                "[ffb]\n",
                "enabled = 1\n",
                "strength = 1\n",
                "inverse = 0\n",
                "dead_zone = 0\n",
                "dead_zone_threshold = 0\n",
                "rate = 500\n",
                "device = \n",
                "sensitivity_gravel = 100\n",
                "sensitivity_tarmac = 100\n",
                "sensitivity_snow = 100\n",
                "rotation = \n",
                "rotation_per_car = 0\n",
                "wheel_rotation = \n",
                "smoothing = 0\n",
                "tyres = 0\n",
                "surface = 0\n",
                "rev_lights = 1\n",
                "\n",
                "[ffb_cars]\n",
                "COROLLA = 120,120,130\n",
                "rsf-24 = 90,100,110\n",
                "\n",
                "[ffb_load]\n",
                "rsf-24 tarmac = 0,12,340\n",
                "\n",
                "[camera]\n",
                "view = bonnet\n",
                "rsf-24 chase = 0 0.5 -1\n",
                "\n",
                "[gearbox]\n",
                "Ford Escort Mk II = dog\n",
                "\n",
                "[setup]\n",
                "gravel Skoda Fabia R5 = fast\n",
                "tarmac XSARA = dry grip\n",
                "\n",
                "[setup_physical]\n",
                "\n",
                "[telemetry]\n",
                "udp = 192.168.1.20:6776\n",
                "simhub = 127.0.0.1:6778\n",
            )
        );
    }

    #[test]
    fn settings_parse_edges() {
        // Out-of-range numbers keep the default; the edges parse.
        assert_eq!(Settings::parse("[launcher]\nfov = 121\n").fov, None);
        assert_eq!(Settings::parse("[launcher]\nfov = 29.9\n").fov, None);
        assert_eq!(Settings::parse("[launcher]\nfov = 30\n").fov, Some(30.0));
        assert_eq!(Settings::parse("[launcher]\nfov = 120\n").fov, Some(120.0));
        assert_eq!(Settings::parse("[launcher]\nfov = wide\n").fov, None);
        assert_eq!(Settings::parse("[launcher]\npace_stack = 4\n").pace_stack, Some(4));
        // The launcher's `hide_wheel` of before becomes the cockpit's `wheel = off` and is not written again.
        let hidden = Settings::parse("[launcher]\nhide_wheel = on\n");
        assert!(!hidden.camera.cockpit.wheel);
        let text = hidden.to_text();
        assert!(text.contains("[camera]\nwheel = off\n") && !text.contains("hide_wheel"), "{text}");
        assert!(Settings::parse("[launcher]\nhide_wheel = off\n").camera.cockpit.wheel);
        assert_eq!(Settings::parse("[launcher]\npace_stack = 8\n").pace_stack, Some(8));
        assert_eq!(Settings::parse("[launcher]\npace_stack = 9\n").pace_stack, None);
        assert_eq!(Settings::parse("[launcher]\nrender_scale = 50\n").render_scale, Some(50));
        assert_eq!(Settings::parse("[launcher]\nrender_scale = 87\n").render_scale, Some(87));
        assert_eq!(Settings::parse("[launcher]\nrender_scale = 80\n").render_scale, None);
        assert_eq!(Settings::parse("[launcher]\nhead_gasket = 0\n").head_gasket, None);
        assert_eq!(Settings::parse("[launcher]\nhead_gasket = -2\n").head_gasket, None);
        assert_eq!(Settings::parse("[launcher]\nhead_gasket = 1\n").head_gasket, Some(1));
        assert_eq!(Settings::parse("[launcher]\nphysics = ngp\n").physics, Some(PhysicsProfile::Ngp));
        assert_eq!(Settings::parse("[launcher]\nphysics = turbo\n").physics, None);
        assert_eq!(Settings::parse("[launcher]\ntyre = 6\n").tyre, Some(TyreChoice::Fixed(6)));
        assert_eq!(Settings::parse("[launcher]\ntyre = 7\n").tyre, None);
        assert_eq!(Settings::parse("[launcher]\nmap = abc\n").map, None);
        assert_eq!(Settings::parse("[launcher]\ncallout_distance = -1.5\n").callout_distance, Some(-1.5));
        assert_eq!(Settings::parse("[launcher]\ncallout_distance = 15\n").callout_distance, Some(15.0));
        // Unknown choice words keep the default.
        assert_eq!(Settings::parse("[launcher]\nfog = mist\n").fog, None);
        assert_eq!(Settings::parse("[launcher]\nclouds = storm\n").clouds, None);
        // The word the broken cover had.
        assert_eq!(Settings::parse("[launcher]\nclouds = light\n").clouds, Some(Clouds::Broken));
        assert_eq!(Settings::parse("[launcher]\nclouds = dimpled\n").clouds, Some(Clouds::Dimpled));
        assert_eq!(Settings::parse("[launcher]\nprecipitation = hail\n").precipitation, None);
        assert_eq!(Settings::parse("[launcher]\nwetness = soaked\n").wetness, None);
        assert_eq!(Settings::parse("[launcher]\ndamage = hard\n").damage, None);
        assert_eq!(Settings::parse("[launcher]\ndetail = max\n").detail, None);
        assert_eq!(Settings::parse("[launcher]\ncockpit_lighting = off\n").cockpit_lighting, None);
        assert_eq!(Settings::parse("[launcher]\nwet_roads = on\n").wet_roads, None);
        assert_eq!(Settings::parse("[launcher]\nmirrors = 4\n").mirrors, None);
        assert_eq!(Settings::parse("[launcher]\nreflection_updates = 4\n").reflection_rate, None);
        assert_eq!(Settings::parse("[launcher]\nreflection_resolution = 60\n").reflection_scale, None);
        assert_eq!(Settings::parse("[launcher]\ntriple_diagonal = 9\n").triple_diagonal, None);
        assert_eq!(Settings::parse("[launcher]\ntriple_diagonal = 10\n").triple_diagonal, Some(10.0));
        assert_eq!(Settings::parse("[launcher]\ntriple_diagonal = 65\n").triple_diagonal, Some(65.0));
        assert_eq!(Settings::parse("[launcher]\ntriple_diagonal = 66\n").triple_diagonal, None);
        assert_eq!(Settings::parse("[launcher]\ntriple_bezel = 60\n").triple_bezel, Some(60.0));
        assert_eq!(Settings::parse("[launcher]\ntriple_bezel = 61\n").triple_bezel, None);
        assert_eq!(Settings::parse("[launcher]\ntriple_distance = 29\n").triple_distance, None);
        assert_eq!(Settings::parse("[launcher]\ntriple_distance = 200\n").triple_distance, Some(200.0));
        assert_eq!(Settings::parse("[launcher]\ntriple_angle = 0\n").triple_angle, Some(Some(0.0)));
        assert_eq!(Settings::parse("[launcher]\ntriple_angle = 90\n").triple_angle, Some(Some(90.0)));
        assert_eq!(Settings::parse("[launcher]\ntriple_angle = wide\n").triple_angle, None);
        assert_eq!(
            Settings::parse("[launcher]\ntriple_monitors = A,B,C\n").triple_monitors,
            Some(["A".into(), "B".into(), "C".into()])
        );
        assert_eq!(Settings::parse("[launcher]\ntriple_monitors = A,B,C,D\n").triple_monitors, None);
        assert_eq!(Settings::parse("[launcher]\ncurved = maybe\n").curved, None);
        assert_eq!(Settings::parse("[launcher]\ncurved = on\n").curved, Some(true));
        assert_eq!(Settings::parse("[launcher]\nscreen_diagonal = 23\n").screen_diagonal, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_diagonal = 24\n").screen_diagonal, Some(24.0));
        assert_eq!(Settings::parse("[launcher]\nscreen_diagonal = 65\n").screen_diagonal, Some(65.0));
        assert_eq!(Settings::parse("[launcher]\nscreen_diagonal = 66\n").screen_diagonal, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_radius = 799\n").screen_radius, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_radius = 800\n").screen_radius, Some(800.0));
        assert_eq!(Settings::parse("[launcher]\nscreen_radius = 4000\n").screen_radius, Some(4000.0));
        assert_eq!(Settings::parse("[launcher]\nscreen_radius = 4001\n").screen_radius, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_distance = 29\n").screen_distance, None);
        assert_eq!(Settings::parse("[launcher]\nscreen_distance = 200\n").screen_distance, Some(200.0));
        assert_eq!(Settings::parse("[launcher]\nfov_from_screen = on\n").fov_from_screen, Some(true));
        assert_eq!(Settings::parse("[launcher]\nfov_from_screen = yes\n").fov_from_screen, None);
        assert_eq!(Settings::parse("[launcher]\ntriple_monitors = A,,C\n").triple_monitors, None);
        assert_eq!(Settings::parse("[launcher]\nwipers = fast\n").wipers, None);
        // The wipers, the presentation and the mirrors parse case-insensitively.
        assert_eq!(Settings::parse("[launcher]\nwipers = INTERMITTENT\n").wipers, Some(Switch::Intermittent));
        assert_eq!(Settings::parse("[launcher]\npresent = FIFO\n").present, Some(Present::Fifo));
        assert_eq!(Settings::parse("[launcher]\nmirrors = off\n").mirrors, Some(false));
        // A file from before the reflection keys: a rate word is on at that rate, `off` is off.
        let old = Settings::parse("[launcher]\nmirrors = 2\n");
        assert_eq!((old.mirrors, old.reflection_rate, old.reflection_scale), (Some(true), Some(Rate::ALL[1]), None));
        let old = Settings::parse("[launcher]\nmirrors = off\n");
        assert_eq!((old.mirrors, old.reflection_rate), (Some(false), None));
        // The new rate key wins over the old word.
        let both = Settings::parse("[launcher]\nmirrors = 1\nreflection_updates = 3\n");
        assert_eq!((both.mirrors, both.reflection_rate), (Some(true), Some(Rate::ALL[2])));
        let new = Settings::parse("[launcher]\nmirrors = on\nreflection_updates = 3\nreflection_resolution = 50\n");
        assert_eq!(
            (new.mirrors, new.reflection_rate, new.reflection_scale),
            (Some(true), Some(Rate::ALL[2]), Some(ReflectionScale::Half))
        );
        // Missing keys keep the default; an empty file is the default settings.
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("[launcher]\n"), Settings::default());
        assert_eq!(Settings::parse("[launcher]\ncar = \n").car, Some(String::new()));
        // A saved `rsf_root` from before the one game folder is ignored on read and dropped on save.
        assert_eq!(Settings::parse("[launcher]\nrsf_root = /games/rsf\n"), Settings::default());
        assert!(!Settings::parse("[launcher]\nrsf_root = /games/rsf\n").to_text().contains("rsf_root"));
        // The units word is `mph`/`kmh`, not the field's name.
        assert_eq!(Settings::parse("[launcher]\nunits = mph\n").mph, Some(true));
        assert_eq!(Settings::parse("[launcher]\nunits = kmh\n").mph, Some(false));
        assert_eq!(Settings::parse("[launcher]\nunits = kph\n").mph, None);
        // Any ghost word parses: empty and `off` are none, anything else a file.
        assert_eq!(Settings::parse("[launcher]\n").ghost, None);
        assert_eq!(Settings::parse("[launcher]\nghost = \n").ghost, Some(GhostChoice::Off));
        assert_eq!(Settings::parse("[launcher]\nghost = off\n").ghost, Some(GhostChoice::Off));
        assert_eq!(
            Settings::parse("[launcher]\nghost = me_54.ghc\n").ghost,
            Some(GhostChoice::File("me_54.ghc".into()))
        );
        // Empty strings are dropped.
        assert_eq!(Settings::parse("[launcher]\ncodriver_voice = \n").codriver_voice, None);
        // A file that chose 1.02's co-driver, gone, gets the built-in pack.
        let retail = Settings::parse("[launcher]\ncodriver_voice = 1.02\ncodriver_pack = luppis\n");
        assert_eq!(retail.codriver_voice, None);
        assert_eq!(retail.codriver_pack.as_deref(), Some(crate::codriver_packs::BUILTIN_PACK));
        assert_eq!(Settings::parse("[launcher]\ninstall_folder = \n").install_folder, None);
        // Empty lists are empty; blanks and words that do not parse are skipped.
        assert_eq!(Settings::parse("[launcher]\nrecent_cars = \n").recent_cars, Vec::<String>::new());
        assert_eq!(
            Settings::parse("[launcher]\nrecent_cars = A|| B |\n").recent_cars,
            ["A".to_owned(), "B".to_owned()]
        );
        assert_eq!(Settings::parse("[launcher]\nrecent_maps = \n").recent_maps, Vec::<u32>::new());
        assert_eq!(Settings::parse("[launcher]\nrecent_maps = 54,,abc,129\n").recent_maps, [54, 129]);
        // An empty hidden list reads as all shown, which the writer omits.
        assert_eq!(Settings::parse("[launcher]\nhud_hide = \n").hud_hide, Some(Parts::default()));
        assert!(!Settings::parse("[launcher]\nhud_hide = \n").to_text().contains("hud_hide"));
        // The telemetry parts are kept as their own list.
        let shown = Settings::parse("[launcher]\nhud_hide = car\nhud_show = tyres,trace\n");
        assert_eq!(shown.hud_hide, Parts::hiding("car").and_then(|p| p.with("tyres,trace", true)).ok());
        assert!(shown.to_text().contains("hud_hide = car\nhud_show = tyres,trace\n"), "{}", shown.to_text());
        // The layout is the moved parts and the scale off 100 %.
        let moved = Settings::parse("[launcher]\nhud_scale = 125\nhud_layout = dash:-40,0\n");
        assert_eq!(moved.hud_layout, Layout::parse("dash:-40,0").map(|l| Layout { scale: 125, ..l }).ok());
        assert!(moved.to_text().contains("hud_scale = 125\nhud_layout = dash:-40,0\n"), "{}", moved.to_text());
        assert_eq!(Settings::parse("[launcher]\nhud_scale = 900\n").hud_layout, Some(Layout::default()));
        // The wear and the size: unknown words keep the default, and the writer clamps the wear. The old `wear` key
        // always held one, so it is not read.
        assert_eq!(Settings::parse("[launcher]\nroad_wear = worn\n").wear, Some(2));
        assert_eq!(Settings::parse("[launcher]\nroad_wear = old\n").wear, None);
        assert_eq!(Settings::parse("[launcher]\nwear = worn\n").wear, None);
        assert!(Settings { wear: Some(9), ..Default::default() }.to_text().contains("road_wear = worn\n"));
        assert_eq!(Settings::parse("[launcher]\nsize = 1920x1080\n").size, Some((1920, 1080)));
        // Fullscreen's resolution: native or a size, anything else unset (native).
        assert_eq!(Settings::parse("[launcher]\nfullscreen_size = native\n").fullscreen_size, Some(None));
        assert_eq!(
            Settings::parse("[launcher]\nfullscreen_size = 1920x1080\n").fullscreen_size,
            Some(Some((1920, 1080)))
        );
        assert_eq!(Settings::parse("[launcher]\nfullscreen_size = big\n").fullscreen_size, None);
        for size in [None, Some((2560, 1440))] {
            let text = Settings { fullscreen_size: Some(size), ..Default::default() }.to_text();
            assert_eq!(Settings::parse(&text).fullscreen_size, Some(size), "{text}");
        }
        assert_eq!(Settings::parse("[launcher]\nsize = 1920\n").size, None);
        // The weather: empty keeps the default, any other unknown word is a season row.
        assert_eq!(Settings::parse("[launcher]\nweather = \n").weather, None);
        assert_eq!(Settings::parse("[launcher]\nweather = dry\n").weather, Some(WeatherChoice::Row("dry".into())));
    }
}
