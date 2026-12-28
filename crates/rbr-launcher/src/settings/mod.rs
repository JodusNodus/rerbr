//! The settings file, `launcher-settings.ini` in the player's folder (`home`): the form read from it and written to it.

use rbr_formats::ini;
use rbr_gameplay::race_options::DamageLevel;
use rbr_input::bindings::Bindings;
use rbr_input::ffb;
use rbr_input::shifter::{CarBox, Engagement};
use rbr_render::camera_prefs::CameraPrefs;
use rbr_render::coords;
use rbr_render::glass::model::Switch;
use rbr_render::hud;
use rbr_render::mirrors::Rate;
use rbr_render::options::named;
use rbr_render::present::Present;
use rbr_render::renderer::{AntiAliasing, CockpitLighting, Detail, ReflectionScale};

use crate::catalog::{Car, TyreChoice, WEARS};
use crate::codriver_page::Codriver;
use crate::display_page::{FRAME_CAPS, HDR_PAPER_WHITES, HDR_PEAKS};
use crate::ghosts::GhostChoice;
use crate::graphics_page::{Grass, WetRoads, RENDER_SCALES};
use crate::hud_page;
use crate::physics::PhysicsProfile;
use crate::screen_page::{
    parse_aspect, ScreenUnits, SCREEN_DIAGONAL_RANGE, SCREEN_DISTANCE_RANGE, SCREEN_RADIUS_RANGE, TRIPLE_ANGLE_RANGE,
    TRIPLE_BEZEL_RANGE, TRIPLE_DIAGONAL_RANGE, TRIPLE_DISTANCE_RANGE,
};
use crate::sound_page::Sound;
use crate::time_of_day::StartTime;
#[cfg(test)]
use rbr_gameplay::weather::Preset;
#[cfg(test)]
use std::path::Path;

mod form;
pub mod keys;
mod tyres;
mod weather;

pub use form::{load, or_folder, read_settings};
pub use rbr_render::atmosphere::{Clouds, Fog, Rain};
pub use tyres::{CarTyres, TyreSet, TyreStart};
pub use weather::{parse_wetness, wetness_name, WeatherChoice, CLOUDS, FOGS, RAINS};

use keys::{choice, joined_ids, joined_names, on_off, text, Keys};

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
    pub sound: Sound,
    pub codriver: Codriver,
    pub hud: hud::options::Options,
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

impl Settings {
    /// Disc-less mode (phase 7): `no_install = on` with an empty install folder. Old files without the key
    /// mean what they did (empty is no game yet).
    pub fn no_install(&self) -> bool {
        self.no_install == Some(true) && self.install_folder.as_deref().is_none_or(|s| s.trim().is_empty())
    }

    #[cfg(test)]
    pub fn parse(text: &str) -> Settings {
        Settings::default().read(text)
    }

    /// As the file at `path` has them ([`Settings::read`]); one that is not there leaves everything out.
    pub fn read_file(&self, path: &std::path::Path) -> Settings {
        self.read(&String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()))
    }

    /// As the file's `text` has them; what it leaves out of the groups stays as it is.
    pub fn read(&self, text: &str) -> Settings {
        let sections = ini::sections(text);
        let keys = Keys::of(&sections);
        Settings {
            car: keys.get("car"),
            map: keys.number("map"),
            circuit: keys.number("circuit"),
            circuit_laps: keys.number("circuit_laps"),
            circuit_notes: keys.on_off("circuit_notes"),
            recent_cars: keys.names("recent_cars"),
            recent_maps: keys.ids("recent_maps"),
            favourite_cars: keys.names("favourite_cars"),
            favourite_maps: keys.ids("favourite_maps"),
            car_skins: crate::car_skins::parse(keys.names("car_skins")),
            car_tyres: CarTyres::new([
                (TyreSet::Classic, keys.names("classic_cars")),
                (TyreSet::Pro, keys.names("pro_cars")),
            ]),
            light_pod: keys.choice("light_pod"),
            stage_browser: crate::browser_state::State::read(&sections, "stage_browser"),
            car_browser: crate::browser_state::State::read(&sections, "car_browser"),
            weather: keys.parsed("weather", WeatherChoice::parse),
            wetness: keys.parsed("wetness", parse_wetness),
            fog: keys.choice("fog"),
            clouds: keys.choice("clouds"),
            precipitation: keys.choice("precipitation"),
            wear: keys
                .get("road_wear")
                .and_then(|v| WEARS.iter().position(|wear| *wear == v.as_str()))
                .map(|wear| wear as u32),
            gravel_setup_maps: keys.ids("gravel_setup_maps"),
            tyre: keys.get("tyre").and_then(|v| {
                if v == "auto" {
                    Some(TyreChoice::Auto)
                } else {
                    v.parse::<u32>().ok().filter(|n| *n <= 6).map(TyreChoice::Fixed)
                }
            }),
            tyre_start: keys.choice("tyre_start"),
            air: keys.parsed("air_temp", |v| v.parse().ok().filter(|t| crate::drive_page::AIRS.contains(&Some(*t)))),
            size: keys.parsed("size", parse_size),
            fov: keys.ranged("fov", coords::FOV_RANGE_DEGREES),
            chase_fov: keys.ranged("chase_fov", coords::FOV_RANGE_DEGREES),
            sound: self.sound.read(&keys),
            codriver: self.codriver.read(&keys),
            hud: hud_page::read(&self.hud, &keys),
            wipers: keys.parsed("wipers", Switch::parse),
            grass: keys.choice("grass"),
            windscreen: keys.on_off("windscreen"),
            motion_blur: keys.on_off("motion_blur"),
            relief: keys.on_off("road_relief"),
            render_scale: keys.offered("render_scale", &RENDER_SCALES),
            anti_aliasing: keys.one_of("anti_aliasing", &AntiAliasing::ALL, AntiAliasing::name),
            wet_roads: keys.choice("wet_roads"),
            detail: keys.choice("detail"),
            cockpit_lighting: keys.choice("cockpit_lighting"),
            upscale_textures: keys.on_off("upscale_textures"),
            present: keys.parsed("present", Present::parse),
            max_fps: keys.offered("max_fps", &FRAME_CAPS),
            mirrors: keys.parsed("mirrors", |word| match word {
                "off" => Some(false),
                "on" => Some(true),
                _ => named(&Rate::ALL, Rate::name, word).map(|_| true),
            }),
            reflection_rate: keys
                .one_of("reflection_updates", &Rate::ALL, Rate::name)
                // The old `mirrors` word's rate; its `off` is the mirrors', not the reflections'.
                .or_else(|| keys.one_of("mirrors", &Rate::ALL, Rate::name).filter(|rate| !rate.off())),
            reflection_scale: keys.one_of("reflection_resolution", &ReflectionScale::ALL, ReflectionScale::name),
            fullscreen: keys.on_off("fullscreen"),
            fullscreen_size: keys.parsed("fullscreen_size", |text| {
                if text == "native" {
                    Some(None)
                } else {
                    parse_size(text).map(Some)
                }
            }),
            triple: keys.on_off("triple"),
            triple_diagonal: keys.ranged("triple_diagonal", TRIPLE_DIAGONAL_RANGE),
            triple_bezel: keys.ranged("triple_bezel", TRIPLE_BEZEL_RANGE),
            triple_distance: keys.ranged("triple_distance", TRIPLE_DISTANCE_RANGE),
            triple_angle: match keys.get("triple_angle").as_deref() {
                None => None,
                Some("auto") => Some(None),
                Some(degrees) => degrees.parse::<f32>().ok().filter(|a| TRIPLE_ANGLE_RANGE.contains(a)).map(Some),
            },
            triple_monitors: keys.parsed("triple_monitors", parse_monitors),
            curved: keys.on_off("curved"),
            screen_diagonal: keys.ranged("screen_diagonal", SCREEN_DIAGONAL_RANGE),
            screen_radius: keys.ranged("screen_radius", SCREEN_RADIUS_RANGE),
            screen_distance: keys.ranged("screen_distance", SCREEN_DISTANCE_RANGE),
            screen_aspect: match keys.get("screen_aspect").as_deref() {
                None | Some("auto") => None,
                Some(text) => parse_aspect(text),
            },
            screen_units: keys.parsed("screen_units", ScreenUnits::parse),
            fov_from_screen: keys.on_off("fov_from_screen"),
            hdr: keys.on_off("hdr"),
            hdr_paper_white: keys.offered("hdr_paper_white", &HDR_PAPER_WHITES),
            hdr_peak: keys.offered("hdr_peak", &HDR_PEAKS),
            perf_log: keys.on_off("perf_log"),
            start_time: keys.parsed("start_time", StartTime::parse),
            callout_distance: keys.number("callout_distance"),
            marker_threshold: keys.number("marker_threshold"),
            damage: keys.choice("damage"),
            auto_gears: keys.on_off("auto_gears"),
            ghost: keys.get("ghost").map(|v| GhostChoice::parse(&v)),
            install_folder: keys.word("install_folder"),
            no_install: keys.on_off("no_install"),
            ngp_physics: keys.word("ngp_physics"),
            ngp_dll: keys.get("ngp_dll"),
            head_gasket: keys.number("head_gasket").filter(|v| *v >= 1),
            // A saved choice naming a retired experimental profile reads as the physical car
            // (`PhysicsProfile::parse`); explicit session flags are refused in `main` instead.
            physics: keys.choice("physics"),
            bindings: Bindings::parse(text),
            ffb: ffb::Options::parse(text),
            ffb_cars: ffb::CarSensitivity::parse(text),
            ffb_load: ffb::Loads::parse(text),
            camera: {
                // The launcher's own `hide_wheel` of before is the cockpit's `wheel = off`.
                let mut camera = CameraPrefs::parse(text);
                camera.cockpit.wheel &= keys.on_off("hide_wheel") != Some(true);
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
        let [units, shown] = hud_page::lines(&self.hud);
        let lines = [
            vec![
                ("car", self.car.clone()),
                ("map", self.map.and_then(text)),
                ("circuit", self.circuit.and_then(text)),
                ("circuit_laps", self.circuit_laps.and_then(text)),
                ("circuit_notes", self.circuit_notes.and_then(on_off)),
                ("recent_cars", joined_names(&self.recent_cars)),
                ("recent_maps", joined_ids(&self.recent_maps)),
                ("favourite_cars", joined_names(&self.favourite_cars)),
                ("favourite_maps", joined_ids(&self.favourite_maps)),
                ("car_skins", crate::car_skins::join(&self.car_skins)),
                ("classic_cars", joined_names(&self.car_tyres.on(TyreSet::Classic))),
                ("pro_cars", joined_names(&self.car_tyres.on(TyreSet::Pro))),
                ("light_pod", self.light_pod.and_then(choice)),
                ("weather", self.weather.as_ref().map(WeatherChoice::to_text)),
                ("wetness", self.wetness.map(wetness_name).map(str::to_owned)),
                ("fog", self.fog.and_then(choice)),
                ("clouds", self.clouds.and_then(choice)),
                ("precipitation", self.precipitation.and_then(choice)),
                ("gravel_setup_maps", joined_ids(&self.gravel_setup_maps)),
                ("road_wear", self.wear.map(|v| WEARS[v.min(2) as usize].to_owned())),
                (
                    "tyre",
                    self.tyre.map(|v| match v {
                        TyreChoice::Auto => "auto".to_owned(),
                        TyreChoice::Fixed(n) => n.to_string(),
                    }),
                ),
                ("tyre_start", self.tyre_start.and_then(choice)),
                ("air_temp", self.air.and_then(text)),
                ("size", self.size.map(|(w, h)| format!("{w}x{h}"))),
                ("fov", self.fov.and_then(text)),
                ("chase_fov", self.chase_fov.and_then(text)),
            ],
            self.sound.lines(),
            self.codriver.lines(),
            units,
            vec![("wipers", self.wipers.map(|v| v.name().to_owned()))],
            shown,
            vec![
                ("callout_distance", self.callout_distance.and_then(text)),
                ("marker_threshold", self.marker_threshold.and_then(text)),
                ("damage", self.damage.and_then(choice)),
                ("auto_gears", self.auto_gears.and_then(on_off)),
                ("ghost", self.ghost.as_ref().map(GhostChoice::to_text)),
                ("install_folder", self.install_folder.clone()),
                ("no_install", self.no_install.and_then(on_off)),
                ("ngp_physics", self.ngp_physics.clone()),
                ("ngp_dll", self.ngp_dll.clone()),
                ("head_gasket", self.head_gasket.and_then(text)),
                ("physics", self.physics.and_then(choice)),
                ("render_scale", self.render_scale.and_then(text)),
                ("anti_aliasing", self.anti_aliasing.map(|v| v.name().to_owned())),
                ("wet_roads", self.wet_roads.and_then(choice)),
                ("detail", self.detail.and_then(choice)),
                ("cockpit_lighting", self.cockpit_lighting.and_then(choice)),
                ("upscale_textures", self.upscale_textures.and_then(on_off)),
                ("present", self.present.map(|v| v.name().to_owned())),
                ("max_fps", self.max_fps.and_then(text)),
                ("mirrors", self.mirrors.and_then(on_off)),
                ("reflection_updates", self.reflection_rate.map(Rate::name)),
                ("reflection_resolution", self.reflection_scale.map(|s| s.name().to_owned())),
                ("fullscreen", self.fullscreen.and_then(on_off)),
                (
                    "fullscreen_size",
                    self.fullscreen_size.map(|size| size.map_or("native".to_owned(), |(w, h)| format!("{w}x{h}"))),
                ),
                ("triple", self.triple.and_then(on_off)),
                ("triple_diagonal", self.triple_diagonal.and_then(text)),
                ("triple_bezel", self.triple_bezel.and_then(text)),
                ("triple_distance", self.triple_distance.and_then(text)),
                (
                    "triple_angle",
                    self.triple_angle.map(|angle| angle.map_or_else(|| "auto".to_owned(), |a| a.to_string())),
                ),
                ("triple_monitors", self.triple_monitors.clone().map(|monitors| monitors.join(","))),
                ("curved", self.curved.and_then(on_off)),
                ("screen_diagonal", self.screen_diagonal.and_then(text)),
                ("screen_radius", self.screen_radius.and_then(text)),
                ("screen_distance", self.screen_distance.and_then(text)),
                ("screen_aspect", self.screen_aspect.map(|(w, h)| format!("{w}:{h}"))),
                ("screen_units", self.screen_units.map(|units| units.name().to_owned())),
                ("fov_from_screen", self.fov_from_screen.and_then(on_off)),
                ("hdr", self.hdr.and_then(on_off)),
                ("hdr_paper_white", self.hdr_paper_white.and_then(text)),
                ("hdr_peak", self.hdr_peak.and_then(text)),
                ("start_time", self.start_time.map(StartTime::to_text)),
                ("perf_log", self.perf_log.and_then(on_off)),
                ("grass", self.grass.and_then(choice)),
                ("windscreen", self.windscreen.and_then(on_off)),
                ("motion_blur", self.motion_blur.and_then(on_off)),
                ("road_relief", self.relief.and_then(on_off)),
            ],
        ];
        for (key, value) in lines.into_iter().flatten() {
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
    use rbr_render::hud::layout::Layout;
    use rbr_render::hud::pace::{CardMode, PaceCard};
    use rbr_render::hud::Parts;
    use rbr_sound::mixer::Listening;
    use rbr_sound::Volumes;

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
            sound: Sound {
                volumes: Volumes::parse("0.75,1.5,0.5,1,2,0,1").unwrap(),
                spatial: Listening::Headphones,
                intercom: true,
            },
            codriver: Codriver {
                on: false,
                voice: Some("Janne Laahanen EnNu A".into()),
                style: "Numeric.ini".into(),
                pack: Some("luppis".into()),
                builtin: Some("kokoro-daniel".into()),
            },
            hud: hud::options::Options {
                show: false,
                mph: true,
                fps: true,
                stack: 2,
                card: PaceCard { mode: CardMode::Card, scale: 150 },
                parts: Parts::hiding("progress,car").unwrap(),
                layout: Layout { scale: 125, ..Layout::parse("dash:-40,0").unwrap() },
            },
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

    /// `[launcher]`'s `lines`, read.
    fn read(lines: &str) -> Settings {
        Settings::parse(&format!("[launcher]\n{lines}\n"))
    }

    #[test]
    fn settings_round_trip() {
        let settings = full_settings();
        assert_eq!(Settings::parse(&settings.to_text()), settings);
        assert_eq!([Settings::parse(""), read("")], [Settings::default(), Settings::default()]);
    }

    /// Nor is it written back.
    #[test]
    fn an_unknown_key_is_ignored() {
        let settings = read("volumetrics = on");
        assert_eq!(settings, Settings::default());
        assert!(!settings.to_text().contains("volumetrics"));
    }

    #[test]
    fn a_telemetry_address_is_a_host_and_a_port() {
        for bad in ["", "127.0.0.1", "127.0.0.1:port", ":6776", "127.0.0.1:70000"] {
            assert_eq!(Settings::parse(&format!("[telemetry]\nudp = {bad}\n")).telemetry_udp, None, "{bad}");
        }
        // The Settings page's field, trimmed.
        assert_eq!(udp_address(" rig.local:20777 "), Some("rig.local:20777"));
    }

    /// An older `[ffb] sensitivity_car<id>` reads as `rsf-<id>`, losing to the section's own entry.
    #[test]
    fn an_older_sensitivity_moves_to_its_car() {
        let cars = |text| Settings::parse(text).ffb_cars.cars;
        assert_eq!(cars("[ffb]\nsensitivity_car24 = 1,2,3\n"), [("rsf-24".to_owned(), [1, 2, 3])].into());
        assert_eq!(
            cars("[ffb]\nsensitivity_car24 = 1,2,3\n[ffb_cars]\nrsf-24 = 90,100,110\n"),
            [("rsf-24".to_owned(), [90, 100, 110])].into()
        );
    }

    #[test]
    fn gearboxes_and_setups_keep_what_is_not_the_default() {
        let settings = full_settings();
        // A car without a gearbox is sequential; picking sequential forgets it.
        let mut gearboxes = settings.gearboxes;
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
        let mut setups = settings.setups.ngp;
        assert_eq!(setups.of("Skoda Fabia R5", "gravel"), Some("fast"));
        assert_eq!(setups.of("Skoda Fabia R5", "tarmac"), None);
        setups.set("Skoda Fabia R5", "gravel", None);
        setups.set("XSARA", "tarmac", None);
        assert_eq!(setups, Picks::default());
    }

    #[test]
    fn viewer_arguments_of_single_settings() {
        assert_eq!(clock_args(Some(5 * 60)), ["--clock", "05:00"]);
        assert!(clock_args(None).is_empty());
        assert_eq!(render_scale_args(67), ["--render-scale", "0.67"]);
        assert_eq!(render_scale_args(87), ["--render-scale", "0.87"]);
        assert!(render_scale_args(100).is_empty());
        // The frame's anti-aliasing: off only reaches the viewer at full size; below it the TAA must upscale.
        assert_eq!(anti_aliasing_args(100, AntiAliasing::Off), ["--anti-aliasing", "off"]);
        assert!(anti_aliasing_args(100, AntiAliasing::Taa).is_empty());
        assert!(anti_aliasing_args(75, AntiAliasing::Off).is_empty());
        let best = Path::new("/l").join("ghosts").join("Best_54.ghc");
        let ghost = |choice: GhostChoice| choice.viewer_args(Path::new("/l"), &best, &Default::default());
        assert_eq!(ghost(GhostChoice::Best)[..2], ["--best-ghost".to_owned(), best.display().to_string()]);
        assert!(ghost(GhostChoice::File("gone_54.ghc".into())).is_empty());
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

    /// A value that is out of range or not a word of its key keeps the default.
    #[test]
    fn a_wrong_value_keeps_the_default() {
        for line in [
            "map = abc",
            "weather = ",
            "wetness = soaked",
            "fog = mist",
            "clouds = storm",
            "precipitation = hail",
            "road_wear = old",
            // The key before `road_wear`, which always held one: it says nothing of a choice.
            "wear = worn",
            "tyre = 7",
            "size = 1920",
            "fov = 121",
            "fov = 29.9",
            "fov = wide",
            "chase_fov = 121",
            "engine_volume = ",
            "spatial_sound = on",
            "codriver_voice = ",
            "units = kph",
            "pace_stack = 9",
            "wipers = fast",
            "damage = hard",
            "auto_gears = yes",
            "install_folder = ",
            "head_gasket = 0",
            "head_gasket = -2",
            "physics = turbo",
            "render_scale = 0",
            "render_scale = 80",
            "anti_aliasing = msaa",
            "wet_roads = on",
            "detail = max",
            "cockpit_lighting = off",
            "max_fps = 100",
            "mirrors = 4",
            "reflection_updates = 4",
            "reflection_resolution = 60",
            "fullscreen_size = big",
            "triple = maybe",
            "triple_diagonal = 9",
            "triple_diagonal = 66",
            "triple_bezel = 61",
            "triple_distance = 29",
            "triple_angle = 91",
            "triple_angle = wide",
            "triple_monitors = HDMI-1,DP-1",
            "triple_monitors = A,B,C,D",
            "triple_monitors = A,,C",
            "curved = maybe",
            "screen_diagonal = 23",
            "screen_diagonal = 66",
            "screen_radius = 799",
            "screen_radius = 4001",
            "screen_distance = 29",
            "screen_aspect = auto",
            "screen_aspect = wide",
            "screen_aspect = 16:0",
            "screen_units = px",
            "screen_units = ",
            "fov_from_screen = yes",
            "start_time = 16:30",
            "perf_log = maybe",
            // Empty lists are empty.
            "recent_cars = ",
            "recent_maps = ",
        ] {
            assert_eq!(read(line), Settings::default(), "{line}");
        }
    }

    #[test]
    fn settings_parse_edges() {
        // The ends of the ranges.
        assert_eq!(["30", "120"].map(|v| read(&format!("fov = {v}")).fov), [Some(30.0), Some(120.0)]);
        assert_eq!(read("chase_fov = 100").chase_fov, Some(100.0));
        assert_eq!(["4", "8"].map(|v| read(&format!("pace_stack = {v}")).hud.stack), [4, 8]);
        assert_eq!(["50", "87"].map(|v| read(&format!("render_scale = {v}")).render_scale), [Some(50), Some(87)]);
        assert_eq!(read("head_gasket = 1").head_gasket, Some(1));
        assert_eq!(read("tyre = 6").tyre, Some(TyreChoice::Fixed(6)));
        assert_eq!(
            ["-1.5", "15"].map(|v| read(&format!("callout_distance = {v}")).callout_distance),
            [Some(-1.5), Some(15.0)]
        );
        assert_eq!(
            ["10", "65"].map(|v| read(&format!("triple_diagonal = {v}")).triple_diagonal),
            [Some(10.0), Some(65.0)]
        );
        assert_eq!(read("triple_bezel = 60").triple_bezel, Some(60.0));
        assert_eq!(read("triple_distance = 200").triple_distance, Some(200.0));
        assert_eq!(
            ["0", "45", "90", "auto"].map(|v| read(&format!("triple_angle = {v}")).triple_angle),
            [Some(Some(0.0)), Some(Some(45.0)), Some(Some(90.0)), Some(None)]
        );
        assert_eq!(
            ["24", "65"].map(|v| read(&format!("screen_diagonal = {v}")).screen_diagonal),
            [Some(24.0), Some(65.0)]
        );
        assert_eq!(
            ["800", "4000"].map(|v| read(&format!("screen_radius = {v}")).screen_radius),
            [Some(800.0), Some(4000.0)]
        );
        assert_eq!(read("screen_distance = 200").screen_distance, Some(200.0));
        // The words.
        assert_eq!(read("wetness = damp").wetness, Some(1));
        assert_eq!(read("fog = light").fog, Some(Fog::Light));
        assert_eq!(read("clouds = dimpled").clouds, Some(Clouds::Dimpled));
        assert_eq!(read("precipitation = none").precipitation, Some(Rain::None));
        assert_eq!(read("detail = high").detail, Some(Detail::High));
        assert_eq!(read("cockpit_lighting = low").cockpit_lighting, Some(CockpitLighting::Low));
        assert_eq!(read("wet_roads = medium").wet_roads, Some(WetRoads::Medium));
        assert_eq!(read("anti_aliasing = off").anti_aliasing, Some(AntiAliasing::Off));
        assert_eq!(read("anti_aliasing = taa").anti_aliasing, Some(AntiAliasing::Taa));
        assert_eq!(read("mirrors = off").mirrors, Some(false));
        assert_eq!(read("curved = on").curved, Some(true));
        assert_eq!(read("fov_from_screen = on").fov_from_screen, Some(true));
        assert_eq!(read("screen_aspect = 32:9").screen_aspect, Some((32, 9)));
        assert_eq!(read("screen_units = in").screen_units, Some(ScreenUnits::In));
        assert_eq!(read("screen_units = cm").screen_units, Some(ScreenUnits::Cm));
        assert_eq!(read("physics = ngp").physics, Some(PhysicsProfile::Ngp));
        assert_eq!(read("start_time = best").start_time, Some(StartTime::Moment(crate::time_of_day::Moment::Best)));
        assert_eq!(read("start_time = baked").start_time, Some(StartTime::Baked));
        assert_eq!(["mph", "kmh"].map(|v| read(&format!("units = {v}")).hud.mph), [true, false]);
        assert_eq!(read("car = ").car, Some(String::new()));
        // The wipers and the presentation in any case.
        assert_eq!(read("wipers = INTERMITTENT").wipers, Some(Switch::Intermittent));
        assert_eq!(read("present = FIFO").present, Some(Present::Fifo));
        // Any ghost word parses: empty and `off` are none, anything else a file.
        assert_eq!(["", "off"].map(|v| read(&format!("ghost = {v}")).ghost), [const { Some(GhostChoice::Off) }; 2]);
        assert_eq!(read("ghost = best").ghost, Some(GhostChoice::Best));
        assert_eq!(read("ghost = me_54.ghc").ghost, Some(GhostChoice::File("me_54.ghc".into())));
        // The weather: a preset, else the section of a season row.
        assert_eq!(read("weather = random").weather, Some(WeatherChoice::Preset(Preset::Random)));
        for row in ["dry", "21O_E_heavyfog_heavycloud"] {
            assert_eq!(read(&format!("weather = {row}")).weather, Some(WeatherChoice::Row(row.into())));
        }
        // Blanks and words that do not parse are skipped in a list.
        assert_eq!(read("recent_cars = A|| B |").recent_cars, ["A".to_owned(), "B".to_owned()]);
        assert_eq!(read("recent_maps = 54,,abc,129").recent_maps, [54, 129]);
        // The writer clamps the wear.
        assert_eq!(read("road_wear = worn").wear, Some(2));
        assert!(Settings { wear: Some(9), ..Default::default() }.to_text().contains("road_wear = worn\n"));
        assert_eq!(read("size = 1920x1080").size, Some((1920, 1080)));
        // Fullscreen's resolution: native or a size.
        for size in [None, Some((2560, 1440))] {
            let text = Settings { fullscreen_size: Some(size), ..Default::default() }.to_text();
            assert_eq!(Settings::parse(&text).fullscreen_size, Some(size), "{text}");
        }
    }

    #[test]
    fn volumes_parse_edges() {
        // A volume that is none keeps the default, one past the slider its end.
        let volumes = |lines: &str| read(lines).sound.volumes.list();
        assert_eq!(volumes("road_volume = 3\ngears_volume = loud\nknocks_volume = -1"), "1,1,1,1,2,1,1");
        // A file of before the levers: its four go to what they covered, the co-driver's less the trim it has now.
        let old = "volume = 0.8\nengine_volume = 0.5\ncodriver_volume = 1.61\neffects_volume = 1.25\ntyres_volume = 0";
        assert_eq!(volumes(old), "0.8,1,0.5,0.5,0,1.25,1.25");
    }

    /// What the HUD's parts and layout leave out is their default.
    #[test]
    fn hud_parts_and_layout_parse_edges() {
        // An empty hidden list reads as all shown, which the writer omits.
        assert_eq!(read("hud_hide = "), Settings::default());
        assert!(!read("hud_hide = ").to_text().contains("hud_hide"));
        // The telemetry parts are kept as their own list.
        let shown = read("hud_hide = car\nhud_show = tyres,trace");
        assert_eq!(Ok(shown.hud.parts), Parts::hiding("car").and_then(|p| p.with("tyres,trace", true)));
        assert!(shown.to_text().contains("hud_hide = car\nhud_show = tyres,trace\n"), "{}", shown.to_text());
        // The layout is the moved parts and the scale off 100 %.
        let moved = read("hud_scale = 125\nhud_layout = dash:-40,0");
        assert_eq!(Ok(moved.hud.layout), Layout::parse("dash:-40,0").map(|l| Layout { scale: 125, ..l }));
        assert!(moved.to_text().contains("hud_scale = 125\nhud_layout = dash:-40,0\n"), "{}", moved.to_text());
        assert_eq!(read("hud_scale = 900"), Settings::default());
        // Over other values either key speaks for both, and what does not parse leaves them.
        let over = |lines: &str| moved.read(&format!("[launcher]\n{lines}\n")).hud.layout;
        assert_eq!(over("hud_scale = 900"), Layout::default());
        assert_eq!(over("hud_layout = \nhud_scale = 80"), Layout { scale: 80, ..Layout::default() });
        assert_eq!([over("hud_scale = big"), over("hud_layout = dash")], [moved.hud.layout; 2]);
    }

    /// What older launchers wrote for what has another key or word now.
    #[test]
    fn older_keys_and_words_are_read() {
        // The launcher's `hide_wheel` is the cockpit's `wheel = off`.
        let hidden = read("hide_wheel = on");
        assert!(!hidden.camera.cockpit.wheel && read("hide_wheel = off").camera.cockpit.wheel);
        let text = hidden.to_text();
        assert!(text.contains("[camera]\nwheel = off\n") && !text.contains("hide_wheel"), "{text}");
        // The word the broken cover had.
        assert_eq!(read("clouds = light").clouds, Some(Clouds::Broken));
        // The mirrors' rate word is on at that rate, unless the rate has its own key; `off` is the mirrors' alone.
        let mirrors = |lines| {
            let settings = read(lines);
            (settings.mirrors, settings.reflection_rate, settings.reflection_scale)
        };
        assert_eq!(mirrors("mirrors = 2"), (Some(true), Some(Rate::ALL[1]), None));
        assert_eq!(mirrors("mirrors = off"), (Some(false), None, None));
        assert_eq!(mirrors("mirrors = 1\nreflection_updates = 3"), (Some(true), Some(Rate::ALL[2]), None));
        assert_eq!(
            mirrors("mirrors = on\nreflection_updates = 3\nreflection_resolution = 50"),
            (Some(true), Some(Rate::ALL[2]), Some(ReflectionScale::Half))
        );
        // 1.02's co-driver is gone: who chose it gets the built-in pack, whose record was a switch.
        let retail = read("codriver_voice = 1.02\ncodriver_pack = luppis");
        assert_eq!(retail.codriver.voice, None);
        assert_eq!(retail.codriver.pack.as_deref(), Some(crate::codriver_packs::BUILTIN_PACK));
        assert_eq!(read("builtin_pack = on").codriver.builtin.as_deref(), Some("on"));
    }
}
