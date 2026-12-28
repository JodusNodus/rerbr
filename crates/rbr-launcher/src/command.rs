//! The viewer command Start runs: the selection resolved to a stage and weather, the viewer's and
//! `rbr-standalone`'s arguments, and the viewer as a child process.

use std::path::{Path, PathBuf};
use std::process::Command;

use rbr_formats::car_pack;
use rbr_formats::fmod_ini;
use rbr_formats::pacenote::codriver;
use rbr_formats::rsf::stage_list;
use rbr_formats::saves::SaveDir;
use rbr_gameplay::crt::CrtRand;
use rbr_gameplay::markers::MarkerSettings;
use rbr_gameplay::race_options::{DriverAids, RaceOptions};
use rbr_gameplay::weather::{self, Draws, Preset, Weather};
use rbr_input::shifter::{CarBox, Shifting};
use rbr_render::car::LightPod;
use rbr_render::glass::model::Switch;
use rbr_render::renderer::{AntiAliasing, CockpitLighting, Detail, Enhance, Reflections};
use rbr_render::triple::{Curved, Rig};
use rbr_school::Lesson;
use rbr_sound::mixer::Listening;
use rbr_sound::Volumes;

use crate::catalog::{self, Car, Stage, TyreChoice};
use crate::ghosts;
use crate::graphics_page::{Graphics, Grass, WetRoads};
use crate::hud_page::HudChoice;
use crate::screen_page::Screens;
use crate::settings::{clock_text, wetness_name, Clouds, Fog, Rain, TyreStart};
use crate::times::Road;
use crate::{pages::Choice, Form};

/// The `--ffb-tyres` value the launcher passes, mm (the switch for the force from the tyres; the physical car ignores
/// the number, its force is about its own steering lines, and NGP's cars take their own trail).
const TYRES_TRAIL_MM: &str = "25";

/// The weight of the ground's texture added to the force from the tyres (`rbr-standalone --ffb-surface`).
const SURFACE_WEIGHT: &str = "1";

/// The id of the Playground's pack ([`crate::official`]).
const PLAYGROUND: &str = "playground";

/// Whether the physical car's soft tyre (20-60 °C) grips better than its medium tarmac (50-90 °C) or hard gravel one
/// (50-100 °C) over a stage on a road of `road` started at `start`, °C. From the Fiesta Rally2 under the autopilot at a person's pace on RSF 179 (5 km
/// and 9 km): the medium wins from (60, 33) up, they are level at (35, 54), the soft wins at (60, 15) and (35, 47)
/// (`notes/tyre-catalogue.md` "Two dry tarmac tyres"); gravel the same ("Auto on dry gravel").
fn soft_grips(start: i32, road: i32) -> bool {
    start + road < 90
}

/// The physical car's Auto tyre for the game's `tyre`: on a dry road (0 tarmac, 3 gravel) the soft one next to it where
/// [`soft_grips`].
pub fn tyre_by_temperature(tyre: u32, start: i32, road: i32) -> u32 {
    if matches!(tyre, 0 | 3) && soft_grips(start, road) {
        tyre + 1
    } else {
        tyre
    }
}

/// `rbr-standalone`'s air, road and tyre temperatures for the physical car; none where the stage gives none.
pub fn temperature_args(temperatures: Option<[i32; 2]>, start: TyreStart) -> Vec<String> {
    let Some([air, road]) = temperatures else { return Vec::new() };
    [("--air-temp", air), ("--road-temp", road), ("--tyre-temp", start.celsius(air))]
        .into_iter()
        .flat_map(|(flag, celsius)| [flag.to_owned(), celsius.to_string()])
        .collect()
}

/// The viewer's `--clock` arguments for a start time, none for the stage's own light.
pub fn clock_args(start: Option<u32>) -> Vec<String> {
    start.map_or_else(Vec::new, |minutes| vec!["--clock".into(), clock_text(minutes)])
}

/// The Environment's extra arguments: the viewer's `--sky` (the row's words) and
/// `--fog`, `--clouds` and `--precipitation` (ours, still editable with a ghost), and `rbr-standalone`'s `--wetness` (the override; a ghost keeps its
/// own wetness). The viewer's `--weather` word and the auto tyre already follow the override through the weather.
///
/// The first list goes to the viewer, the second to `rbr-standalone`.
pub fn environment_args(
    section: Option<String>,
    fog: Option<Fog>,
    clouds: Option<Clouds>,
    precipitation: Option<Rain>,
    wetness: Option<u32>,
    ghosted: bool,
) -> (Vec<String>, Vec<String>) {
    let flags = [
        ("--sky", section),
        ("--fog", fog.map(|v| v.name().to_owned())),
        ("--clouds", clouds.map(|v| v.name().to_owned())),
        ("--precipitation", precipitation.map(|v| v.name().to_owned())),
    ];
    let viewer = flags.into_iter().filter_map(|(flag, v)| Some([flag.to_owned(), v?])).flatten().collect();
    let standalone = wetness
        .filter(|_| !ghosted)
        .map_or_else(Vec::new, |wetness| vec!["--wetness".to_owned(), wetness_name(wetness).to_owned()]);
    (viewer, standalone)
}

/// The viewer's `--perf-log` into `dir`, when the form has the performance log on.
fn perf_log_args(on: bool, dir: &Path) -> Vec<String> {
    if on {
        vec!["--perf-log".to_owned(), dir.display().to_string()]
    } else {
        Vec::new()
    }
}

/// The viewer's `--hdr` when on, with the paper white and the peak (cd/m2) where set (0: the display's).
fn hdr_args(on: bool, paper_white: u32, peak: u32) -> Vec<String> {
    if !on {
        return Vec::new();
    }
    let mut args = vec!["--hdr".to_owned()];
    for (flag, nits) in [("--hdr-paper-white", paper_white), ("--hdr-peak", peak)] {
        if nits > 0 {
            args.extend([flag.to_owned(), nits.to_string()]);
        }
    }
    args
}

/// The viewer's triple-screen arguments for `rig`: `--triple` with the rig's text when on (windowed or
/// fullscreen), and `--triple-monitors` with the three monitors' names when on, fullscreen and set (one
/// borderless fullscreen window a monitor; without it, triple renders into the one window split in thirds).
pub fn triple_args(rig: Option<Rig>, monitors: Option<&[String; 3]>, fullscreen: bool) -> Vec<String> {
    let Some(rig) = rig else { return Vec::new() };
    let mut args = vec!["--triple".to_owned(), rig.arg()];
    if fullscreen {
        if let Some(monitors) = monitors {
            args.extend(["--triple-monitors".to_owned(), monitors.join(",")]);
        }
    }
    args
}

/// The viewer's `--curved` arguments for `panel`: none for a flat screen or triple (the viewer refuses both).
pub fn curved_args(panel: Option<Curved>) -> Vec<String> {
    panel.map_or_else(Vec::new, |panel| vec!["--curved".to_owned(), panel.arg()])
}

/// The viewer's `--screen-aspect` for `aspect`: none when Auto, or for a single flat screen (a curved panel or
/// triple screens draw each of their views at it).
pub fn screen_aspect_args(aspect: Option<(u32, u32)>, curved_or_triple: bool) -> Vec<String> {
    match (aspect, curved_or_triple) {
        (Some((w, h)), true) => vec!["--screen-aspect".to_owned(), format!("{w}:{h}")],
        _ => Vec::new(),
    }
}

/// The viewer's `--anti-aliasing` arguments for `anti_aliasing` at `percent`: `--anti-aliasing off` only at full
/// size without the temporal anti-aliasing; below 100% the TAA must stay on to upscale.
pub fn anti_aliasing_args(percent: u32, anti_aliasing: AntiAliasing) -> Vec<String> {
    match (percent, anti_aliasing) {
        (100, AntiAliasing::Off) => vec!["--anti-aliasing".into(), AntiAliasing::Off.name().to_owned()],
        _ => Vec::new(),
    }
}

/// The viewer's `--render-scale` arguments for `percent`, none at full size.
pub fn render_scale_args(percent: u32) -> Vec<String> {
    match percent {
        100 => Vec::new(),
        percent => vec!["--render-scale".into(), (f64::from(percent) / 100.0).to_string()],
    }
}

/// The `viewer --enhance` list of the additions `graphics` turn on (empty with none).
pub fn enhance_list(graphics: &Graphics) -> String {
    let on = |name: &str| match name {
        "blur" => graphics.motion_blur,
        "grass" => graphics.grass == Grass::Dense,
        "grass-light" => graphics.grass == Grass::Light,
        "relief" => graphics.relief,
        "windscreen" => graphics.windscreen,
        "wet" => graphics.wet_roads != WetRoads::Off,
        _ => false,
    };
    Enhance::NAMES.into_iter().filter(|name| on(name)).collect::<Vec<_>>().join(",")
}

/// The Pacenote plugin in play: its folder and the voices, styles and range sets it offers.
#[derive(Debug, Clone, PartialEq)]
pub struct CodriverMods {
    pub dir: PathBuf,
    pub voices: Vec<String>,
    pub styles: Vec<String>,
    pub ranges: Vec<String>,
    /// A locally owned pack's default voice (`PaceNote.ini`'s, else its first discovered voice): what an unset
    /// choice plays, so packs without a `PaceNote.ini` still speak. None for the RSF install, whose unset choice
    /// stays `PaceNote.ini`'s.
    pub default_voice: Option<String>,
}

/// Whether the installed voice `have` is the configured one `wanted`: case-insensitively, with `\` and `/`
/// meaning the same folder, so a stale-cased `PaceNote.ini` still resolves to the installed spelling.
fn voices_equal(have: &str, wanted: &str) -> bool {
    let normal = |v: &str| v.replace('\\', "/").to_ascii_lowercase();
    normal(have) == normal(wanted)
}

impl CodriverMods {
    /// The range set the voice calls distances with: the plugin's `DEFAULT_RANGES` when it offers it (any case),
    /// else its first.
    pub fn default_ranges(&self) -> String {
        let default = rbr_sound::custom_codriver::DEFAULT_RANGES;
        self.ranges
            .iter()
            .find(|r| r.eq_ignore_ascii_case(default))
            .or(self.ranges.first())
            .map_or(default, |r| r.as_str())
            .to_owned()
    }

    /// The style that plays when `wanted` is set: it (any case) when the plugin has it, else the default style
    /// (a pack with several styles starts on its default, whatever sorts first), else the first.
    pub fn style_for(&self, wanted: &str) -> Option<String> {
        let named = |name: &str| self.styles.iter().find(|s| s.eq_ignore_ascii_case(name));
        named(wanted).or_else(|| named(rbr_sound::custom_codriver::DEFAULT_STYLE)).or(self.styles.first()).cloned()
    }

    /// The plugin of the game folder `root`, or `None` without one.
    pub fn scan(root: &str) -> Option<Self> {
        let dir = codriver::plugin_dir(Path::new(root.trim()))?;
        let (voices, styles, ranges) = (codriver::voices(&dir), codriver::styles(&dir), codriver::range_sets(&dir));
        Some(Self { dir, voices, styles, ranges, default_voice: None })
    }

    /// The plugin in the folder `dir` itself (a locally owned pack): its voices, styles and range sets. The
    /// default voice is the installed voice matching `PaceNote.ini`'s (case-insensitively, `\` or `/`), else
    /// the first installed voice: a stale or foreign setting never names a voice that is not there.
    pub fn from_dir(dir: PathBuf) -> Option<Self> {
        let (voices, styles, ranges) = (codriver::voices(&dir), codriver::styles(&dir), codriver::range_sets(&dir));
        let configured = codriver::settings(&dir).voice;
        let default_voice = match configured {
            Some(wanted) => {
                voices.iter().find(|v| voices_equal(v, &wanted)).cloned().or_else(|| voices.first().cloned())
            }
            None => voices.first().cloned(),
        };
        Some(Self { dir, voices, styles, ranges, default_voice })
    }

    /// The voice `choice` names: the plugin's default when unset.
    pub fn voice(&self, choice: Option<&str>) -> Option<String> {
        choice.map(str::to_owned).or_else(|| self.default_voice.clone()).or_else(|| codriver::settings(&self.dir).voice)
    }
}

/// The viewer's co-driver mod arguments without the stage notes: the plugin with the voice, style and range set.
pub fn codriver_base_args(mods: &CodriverMods, voice: Option<&str>, style: &str) -> Vec<String> {
    let Some(voice) = mods.voice(voice) else { return Vec::new() };
    ["--codriver-mod", &mods.dir.display().to_string()]
        .into_iter()
        .chain(["--codriver-voice", &voice, "--codriver-style", style, "--codriver-ranges", &mods.default_ranges()])
        .map(str::to_owned)
        .collect()
}

/// The viewer command Start runs: the selection resolved to a stage and weather, and every argument the viewer
/// and `rbr-standalone` take for a boot launch.
pub struct ViewerLaunch {
    pub stage: Stage,
    pub car: Car,
    pub options: RaceOptions,
    pub weather: Weather,
    pub tyre: u32,
    pub size: (u32, u32),
    pub fov: f32,
    /// The chase view's field of view, degrees (`viewer --chase-fov`).
    pub chase_fov: f32,
    pub volumes: Volumes,
    pub spatial: Listening,
    pub intercom: bool,
    pub codriver: bool,
    pub hud: HudChoice,
    pub graphics: Graphics,
    pub wipers: Switch,
    pub standalone: PathBuf,
    pub data: PathBuf,
    pub marker: MarkerSettings,
    pub bindings: Option<PathBuf>,
    pub setup: Option<PathBuf>,
    /// The skin chosen for the car (`--car-skin`); none leaves the model's own textures, or RSF's selection.
    pub skin: Option<car_pack::Skin>,
    /// A rally school lesson (`--school N`): the lesson's tyre, and with car 5 its setup; without `--tyre`,
    /// `--setup`, `--surface`, `--championship` and `--season-row`.
    pub school: Option<Lesson>,
    /// The volumes the player's `AudioFMOD.ini` sets for the car's sound ([`catalog::with_player_sound`]; `--car-volumes`).
    pub sound: Option<fmod_ini::Volumes>,
}

#[cfg(test)]
impl Default for ViewerLaunch {
    /// Filler for the tests' struct update syntax.
    fn default() -> Self {
        Self {
            stage: Stage::default(),
            car: Car::default(),
            options: RaceOptions::default(),
            weather: Weather {
                map: 0,
                row: None,
                letter: 0,
                cloud: 0,
                cloud_letter: 0,
                preset: 0,
                wetness: 0,
                wear: 0,
            },
            tyre: 0,
            size: (0, 0),
            fov: 0.0,
            chase_fov: 0.0,
            volumes: Volumes::default(),
            spatial: Listening::default(),
            intercom: false,
            codriver: false,
            hud: HudChoice::default(),
            graphics: Graphics::default(),
            wipers: Switch::default(),
            standalone: PathBuf::new(),
            data: PathBuf::new(),
            marker: MarkerSettings::default(),
            bindings: None,
            setup: None,
            skin: None,
            school: None,
            sound: None,
        }
    }
}

impl ViewerLaunch {
    /// The argument vector: the viewer's flags, then `rbr-standalone`'s after the second `--live`.
    fn args(&self, viewer_extra: impl IntoIterator<Item = String>) -> Vec<String> {
        let ViewerLaunch {
            stage,
            car,
            options,
            weather,
            tyre,
            size,
            fov,
            chase_fov,
            volumes,
            spatial,
            intercom,
            codriver,
            hud,
            graphics,
            wipers,
            standalone,
            data,
            marker,
            bindings,
            setup,
            skin,
            school,
            sound,
        } = self;
        // The folder the viewer loads: an archive car's own, a pack or spec car's model folder; then the flags
        // resolving it, empty for an archive car.
        let folder = match &car.physics {
            catalog::Physics::Pack(_) | catalog::Physics::Spec(_) => {
                car.model.as_ref().ok().map(|m| m.folder()).filter(|f| !f.is_empty()).unwrap_or(&car.name).to_owned()
            }
            catalog::Physics::Archive => car.name.clone(),
        };
        let mut args: Vec<String> = vec![stage.name.clone(), "--car".into(), folder];
        args.extend(pack_car_args(car, skin.as_ref(), *sound));
        // The year picks the car's headlamp type.
        args.extend(car.year.iter().flat_map(|year| ["--car-year".to_owned(), year.to_string()]));
        args.extend(vec![
            "--weather".into(),
            weather.mat_words().1.into(),
            "--size".into(),
            format!("{}x{}", size.0, size.1),
            "--fov".into(),
            fov.to_string(),
            "--chase-fov".into(),
            chase_fov.to_string(),
            "--volumes".into(),
            volumes.list(),
        ]);
        if *spatial != Listening::default() {
            args.extend(["--spatial".into(), spatial.name().into()]);
        }
        if *intercom {
            args.extend(["--intercom".into(), "on".into()]);
        }
        if !codriver {
            args.push("--no-codriver".into());
        }
        if !hud.show {
            args.push("--no-hud".into());
        }
        if hud.mph {
            args.push("--mph".into());
        }
        args.extend(["--wipers".into(), wipers.name().into()]);
        if hud.fps {
            args.push("--fps".into());
        }
        if hud.stack > 0 {
            args.extend(["--pace-stack".into(), hud.stack.to_string()]);
        }
        if hud.card != Default::default() {
            args.extend(["--pace-card".into(), hud.card.mode.name().into()]);
            args.extend(["--pace-card-scale".into(), hud.card.scale.to_string()]);
        }
        if let Some(list) = hud.parts.hidden() {
            args.extend(["--hud-hide".into(), list]);
        }
        if let Some(list) = hud.parts.shown() {
            args.extend(["--hud-show".into(), list]);
        }
        if hud.layout.scale != 100 {
            args.extend(["--hud-scale".into(), hud.layout.scale.to_string()]);
        }
        if let Some(list) = hud.layout.list() {
            args.extend(["--hud-layout".into(), list]);
        }
        if let Some(path) = bindings {
            let path = path.display().to_string();
            args.extend(["--bindings".into(), path.clone(), "--cameras".into(), path]);
        }
        let enhance = enhance_list(graphics);
        if !enhance.is_empty() {
            args.extend(["--enhance".into(), enhance]);
        }
        args.extend(viewer_extra);
        args.extend([
            "--live".into(),
            standalone.display().to_string(),
            "--live".into(),
            "--boot".into(),
            "--weather".into(),
            options.weather.id().to_string(),
            "--wear".into(),
            catalog::WEARS[weather.wear.min(2) as usize].into(),
        ]);
        if school.is_none() {
            args.extend(["--tyre".into(), tyre.to_string()]);
        }
        args.extend(["--stage".into(), stage.name.clone()]);
        if matches!(car.physics, catalog::Physics::Archive) {
            args.extend(["--car".into(), car.slot.to_string()]);
        }
        if let Some(lesson) = school {
            args.extend(["--school".into(), lesson.index().to_string()]);
        }
        args.extend([
            "--data".into(),
            data.display().to_string(),
            "--callout-distance".into(),
            marker.callout_distance.to_string(),
            "--marker-threshold".into(),
            marker.marker_threshold.to_string(),
        ]);
        if school.is_none() {
            if let (Preset::Random, Some(row)) = (options.weather, weather.row) {
                args.extend(["--season-row".into(), row.to_string()]);
            }
        }
        let on_off = |on: bool| if on { "on" } else { "off" }.to_owned();
        let aids = options.aids;
        args.extend([
            "--damage".into(),
            options.damage.name().into(),
            "--auto-gears".into(),
            on_off(aids.auto_gears),
            "--gear-guard".into(),
            on_off(aids.gear_guard),
            "--neutral-lock".into(),
            on_off(aids.neutral_lock),
            "--clutch-help".into(),
            on_off(aids.clutch_help),
        ]);
        if let (None, Some(path)) = (school, setup) {
            args.extend(["--setup".into(), path.display().to_string()]);
        }
        args.extend(pack_car_args(car, None, None));
        args
    }
}

/// The flags resolving a car in the viewer, `rbr-standalone` and `rbr-sound` ([`Car::flags`]): its pack or
/// spec, model, bank and saved key; an archive car has only the `skin` chosen for it. The `sound` volumes are the
/// viewer's and `rbr-sound`'s.
pub fn pack_car_args(car: &Car, skin: Option<&car_pack::Skin>, sound: Option<fmod_ini::Volumes>) -> Vec<String> {
    car_pack::Flags { volumes: sound, ..car.flags(skin) }.argv()
}

/// The viewer's `--save-replay` for a live start: the drive's replay in `replays/` of the player's folder `home`,
/// named by the start's nanoseconds and the stage. The stepping process appends its frames to it
/// (`rbr-standalone --replay-out`), and `viewer --replay` watches it again.
// No date crate in the workspace: the name carries seconds since the epoch, which sort it with the others.
pub fn replay_args(home: &Path, stage: &str) -> Vec<String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    // A community stage is its folder's path: the replay takes the file name.
    let name = Path::new(stage).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| stage.into());
    let stage: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let path = home.join("replays").join(format!("{stamp}-{stage}.rrp"));
    vec!["--save-replay".to_owned(), path.display().to_string()]
}

/// The viewer's arguments for realistic shifting: the car's gearbox (`--car-gearbox`) and the grind from
/// RBRControls' folder in the game folder `root`, `Shifter_Error.wav` (or the `.wav.sample` RBRControls ships it
/// as; `--grind-sound`).
pub fn shifter_args(gearbox: CarBox, root: &Path) -> Vec<String> {
    let mut args = vec!["--car-gearbox".into(), gearbox.arg().into()];
    if root.as_os_str().is_empty() {
        return args;
    }
    let dir = root.join("Plugins").join("RBRControls");
    let grind =
        ["Shifter_Error.wav", "Shifter_Error.wav.sample"].map(|n| dir.join(n)).into_iter().find(|p| p.is_file());
    if let Some(wav) = grind {
        args.extend(["--grind-sound".into(), wav.display().to_string()]);
    }
    args
}

/// What a launch drives: the car, its tyre and setup (`None` leaves `--tyre` and `--setup` out), and the rally
/// school lesson (`--school N`: the lesson's tyre, and with car 5 its setup).
struct LaunchCar {
    car: catalog::Car,
    tyre: Option<u32>,
    setup: Option<PathBuf>,
    school: Option<Lesson>,
}

impl Form {
    /// Resolves the current preset into its stage variant and weather row: the random weather's from the next draw of
    /// the stream (`rand`), without taking it.
    pub fn selection(&self) -> Result<(catalog::Stage, Weather), String> {
        self.selection_from(&mut self.rand.clone()).map(|(stage, weather, _)| (stage, weather))
    }

    /// Resolves the Environment choices into the stage, the weather and the preset the launch runs as: a specific
    /// row runs like Random with that row (the chosen wear set after), and the Custom weather's wetness replaces its
    /// base's. A saved ghost brings its own weather, and the launch keeps the user's preset.
    fn selection_from(&self, rand: &mut CrtRand) -> Result<(catalog::Stage, Weather, Preset), String> {
        let map =
            self.catalog.maps.get(self.map).map(|m| m.number).ok_or("no stage yet: add one on Library > Stages")?;
        if let Some((stage, weather)) = self.ghost_weather() {
            return Ok((stage, weather, self.options.weather));
        }
        let season = self.catalog.maps[self.map].season(&self.season);
        let row = self.weather_row.as_deref().and_then(|s| catalog::row_by_section(&season, map, s));
        let (preset, draws, specific) = match row.filter(|_| self.clouds.is_none()) {
            // The Custom weather: our sky over the stage's good weather, or its bad one on a damp or wet road
            // (its light and textures made for the wet), with the chosen wear.
            None if self.clouds.is_some() => (self.custom_base(), Draws::default(), true),
            Some(k) => (Preset::Random, Draws { row: Some(k), wear: 1 }, true),
            None if self.options.weather == Preset::Random => (
                Preset::Random,
                weather::random_draws(&season, map, rand)
                    .ok_or(format!("map {map} has no season row (the original stops at its int3)"))?,
                false,
            ),
            None => (self.options.weather, Draws::default(), false),
        };
        let (stage, mut weather) = self.catalog.stage_weather(&self.season, map, preset, draws)?;
        // The chosen wear where the stage offers it; else the game's (`quick_race`: Good and Bad new, Random its draw),
        // and new for a specific row (`Draws` takes the random weather's 1 or 2).
        match self.wear.filter(|w| self.stage_wears(&stage.name).contains(w)) {
            Some(wear) => weather.wear = wear,
            None if specific => weather.wear = 0,
            None => {}
        }
        if self.custom() {
            if let Some(wetness) = self.wetness {
                weather.wetness = wetness.min(2);
            }
        }
        Ok((stage, weather, preset))
    }

    /// Whether the weather is Custom (a cloud cover chosen): ours over the stage, its fog, rain, wetness and time of
    /// day too; else the game's variant as authored, at the hour it was baked at.
    pub(crate) fn custom(&self) -> bool {
        self.clouds.is_some()
    }

    /// The road wears `stage` offers (`stage_wear::offered`), read on first use.
    pub(crate) fn stage_wears(&self, stage: &str) -> Vec<u32> {
        let mut known = self.stage_wears.borrow_mut();
        known.entry(stage.to_owned()).or_insert_with(|| crate::stage_wear::offered(&self.data, stage)).clone()
    }

    /// The Custom weather's base: the stage's good weather on a dry road, its bad weather on a damp or wet one.
    pub(crate) fn custom_base(&self) -> Preset {
        if self.wetness.unwrap_or(0) >= 1 {
            Preset::Bad
        } else {
            Preset::Good
        }
    }

    /// The air's and the road's temperature on `weather`'s stage at `minutes` past midnight, °C: `chosen` where the
    /// player set the air's, else the estimate (`air`), under the sky's `clouds` where the Custom weather gives them.
    pub(crate) fn temperatures(
        &self,
        weather: &Weather,
        minutes: u32,
        clouds: Option<Clouds>,
        chosen: Option<i32>,
    ) -> Option<[i32; 2]> {
        let map = self.catalog.map(weather.map)?;
        let (site, snow) = (crate::time_of_day::site(map), map.surface() == 2);
        // A damp or wet road's sky is heavy cloud, as the season row's third cover is.
        let clouded = weather.wetness > 0 || clouds.map_or(weather.cloud == 3, |clouds| clouds == Clouds::Heavy);
        let air = chosen.unwrap_or_else(|| crate::air::temperature(site, minutes, clouded, snow));
        Some([air, air + crate::air::road_over_air(site, minutes, clouded, snow)])
    }

    /// The quick race's air and road temperatures, °C, in `weather`: at the Custom weather's time of day, else the
    /// season's start clock.
    pub(crate) fn drive_temperatures(&self, weather: &Weather, chosen: Option<i32>) -> Option<[i32; 2]> {
        let site = self.catalog.map(weather.map).map(crate::time_of_day::site);
        let custom = site.filter(|_| self.custom()).and_then(|site| self.start_time.minutes(site));
        let minutes = custom.or_else(|| weather::start_clock(weather.cloud_letter).map(|s| (s / 60.0) as u32));
        self.temperatures(weather, minutes.unwrap_or(12 * 60), self.clouds, chosen)
    }

    /// The tyre the drive runs: the choice, Auto the game's for the surface and the road's wetness, as the drive's
    /// physics runs it (`PhysicsProfile::tyre_kind`). The physical car's Auto on a dry road takes the soft tyre where the
    /// road and the start leave the other under its window ([`tyre_by_temperature`]).
    pub fn tyre_id(&self, weather: &Weather) -> Result<u32, String> {
        let physical = self.drive_physics().is_physical();
        let tyre = match self.tyre {
            TyreChoice::Auto => match weather::tyre_kind(self.car_surface(), weather.wetness)
                .ok_or("the map surface and wetness have no tyre mapping")?
            {
                tyre if physical => self
                    .drive_temperatures(weather, self.air)
                    .map_or(tyre, |[air, road]| tyre_by_temperature(tyre, self.tyre_start.celsius(air), road)),
                tyre => tyre,
            },
            TyreChoice::Fixed(id) if id <= 6 => id,
            TyreChoice::Fixed(id) => return Err(format!("tyre {id}: expected 0 through 6")),
        };
        Ok(self.drive_physics().tyre_kind(tyre))
    }

    pub fn start(&mut self) {
        let mut rand = self.rand;
        if let Some(args) = self.start_args(&mut rand) {
            if self.spawn(args) {
                self.rand = rand;
            }
        }
    }

    /// The viewer's arguments for the quick race Start runs, drawing the random weather from `rand`, with the
    /// Environment's sky, fog and wetness.
    pub fn start_args(&mut self, rand: &mut CrtRand) -> Option<Vec<String>> {
        let (stage, weather, preset) = self.selection_from(rand).ok()?;
        // Only the quick race races and keeps a ghost (`rbr_gameplay::ghost::clears`: the championship clears it).
        let words = weather.ghost_words(&self.season);
        // A ghost needs one timed stage result.
        let free_roam = self.catalog.maps[self.map].free_roam();
        let ghost = if free_roam || self.page == crate::pages::Page::Circuit {
            Vec::new()
        } else {
            // The best ghost is one per physics line (a patch keeps it), car class and road.
            let class = crate::times::class_of(self.car().and_then(|c| c.group.as_deref()));
            let road = Road::parse(weather.mat_words().1).unwrap_or(Road::Dry);
            let best =
                ghosts::best_ghost(&self.here(), &self.drive_physics().id().line().text(), &class, road, stage.map);
            self.ghost.viewer_args(&self.records(), &best, &words)
        };
        // The quick race keeps the stage record and the personal best in the game's save files of the player's folder.
        let saves = SaveDir::new(&self.records()).path.display().to_string();
        let mut extra = vec!["--saves".to_owned(), saves, "--profile".to_owned(), self.championship.profile.clone()];
        // The Custom weather's Time of day is the quick race's: the viewer draws the stage at it and gives the start
        // board its clock (`--sun`). The Stage weather and a championship stage keep the stage's own light and the
        // season's start clock.
        let custom = self.custom();
        let sun = if custom { self.start_time.sun_args() } else { Vec::new() };
        let viewer_extra = [ghost, sun].concat();
        // The Environment: the exact sky of the row or the Custom weather's base, and the Custom weather's fog, clouds,
        // rain and wetness (a ghost keeps its own wetness).
        let (sky_fog, wetness_args) = environment_args(
            weather.section(&self.catalog.maps[self.map].season(&self.season)),
            self.fog.filter(|_| custom),
            self.clouds,
            self.precipitation.filter(|_| custom),
            self.wetness.filter(|_| custom),
            self.ghost_weather().is_some(),
        );
        let viewer_extra = [viewer_extra, sky_fog].concat();
        extra.extend(wetness_args);
        if self.drive_physics().is_physical() {
            extra.extend(temperature_args(self.drive_temperatures(&weather, self.air), self.tyre_start));
        }
        let options = RaceOptions { weather: preset, ..self.options };
        // A circuit is a session of laps (or free practice).
        if self.page == crate::pages::Page::Circuit && !free_roam {
            let laps = if self.circuit.laps == 0 { "open".to_owned() } else { self.circuit.laps.to_string() };
            extra.extend(["--laps".to_owned(), laps]);
        }
        // The quick race drives with the Drive page's setup (read again, a championship may have put its own).
        self.select_setup();
        if let Err(e) = self.setup.prepare_start() {
            self.status = e;
            return None;
        }
        self.launch_args(stage, options, weather, extra, viewer_extra)
    }

    /// The viewer's arguments for `stage`; `extra` goes to `rbr-standalone`, `viewer_extra` to the viewer. `None`, with
    /// the status saying why, when it cannot start.
    pub(crate) fn launch_args(
        &mut self,
        stage: catalog::Stage,
        options: RaceOptions,
        weather: Weather,
        extra: Vec<String>,
        viewer_extra: Vec<String>,
    ) -> Option<Vec<String>> {
        let (stage, extra) = self.btb_launch(stage, extra)?;
        // Our physical car boots the stage alone: it needs neither NGP's DLL nor its archive.
        let physical = self.drive_physics().is_physical();
        if let Some(problem) = self.ngp_dll.problem(&self.data, &self.game_root()).filter(|_| !physical) {
            self.status = problem;
            return None;
        }
        let tyre = self.tyre_id(&weather).ok()?;
        let Some(car) = self.car().cloned() else {
            self.status = "no car: the game folder has none NGP drives".into();
            return None;
        };
        self.select_setup();
        let setup = match self.setup.current_file(&self.here()) {
            Ok(setup) => setup,
            Err(e) => {
                self.status = format!("setup: {e}");
                return None;
            }
        };
        self.launch_with(
            stage,
            LaunchCar { car, tyre: Some(tyre), setup, school: None },
            options,
            weather,
            extra,
            viewer_extra,
        )
    }

    /// The Playground, the free roam stage a setup is tested on, where it is installed and can start: the pack's
    /// ([`PLAYGROUND`], or the player's own copy listed for it), else a stage named so, as a local build is.
    fn playground(&self) -> Option<&catalog::Map> {
        let pack = self.packs.iter().find(|p| p.id == PLAYGROUND);
        let from_pack = |m: &catalog::Map| {
            let folder = m.btb().and_then(|b| b.folder.file_name());
            pack.zip(folder).is_some_and(|(pack, folder)| folder.eq_ignore_ascii_case(&pack.folder))
        };
        let maps = || self.catalog.maps.iter().filter(|m| m.free_roam() && m.problem().is_none());
        maps().find(|m| from_pack(m)).or_else(|| maps().find(|m| m.name().to_lowercase().contains("playground")))
    }

    /// Why the Car setup page's Test drive cannot start.
    pub(crate) fn test_drive_blocker(&self) -> Option<String> {
        let none =
            || "Download the Playground on Library > Stages with Get more stages… to test a setup on it.".to_owned();
        self.launch_blocker().map(|issue| issue.text).or_else(|| self.playground().is_none().then(none))
    }

    /// Drives the Car setup page's car on the Playground with the values as edited, saved or not.
    pub(crate) fn test_drive(&mut self) {
        if let Some(args) = self.test_drive_args() {
            self.spawn(args);
        }
    }

    /// The viewer's arguments for the test drive: good dry weather and the spec being edited (its surface, the Auto
    /// tyre for it). The selected stage, car and setup stay as they are.
    fn test_drive_args(&mut self) -> Option<Vec<String>> {
        let map = self.playground()?.number;
        let surface = self.car_surface();
        let car = self.catalog.cars.get(self.setup_car.unwrap_or(self.car))?.clone();
        let draws = Draws { row: None, wear: 0 };
        let started =
            self.catalog.stage_weather(&self.season, map, Preset::Good, draws).and_then(|(stage, weather)| {
                let tyre = self.tyre_id(&weather)?;
                Ok((stage, weather, tyre))
            });
        let (stage, weather, tyre) = match started {
            Ok(started) => started,
            Err(e) => {
                self.status = e;
                return None;
            }
        };
        let (stage, extra) = self.btb_launch_on(stage, surface, Vec::new())?;
        let options = RaceOptions { weather: Preset::Good, ..self.options };
        let driven = self.setup.drive_draft();
        let args = match self.setup.current_file(&self.here()) {
            Ok(setup) => {
                let launch = LaunchCar { car, tyre: Some(tyre), setup, school: None };
                self.launch_with(stage, launch, options, weather, extra, Vec::new())
            }
            Err(e) => {
                self.status = format!("setup: {e}");
                None
            }
        };
        self.setup.restore_driven(driven);
        args
    }

    /// Starts a rally school lesson like a quick race: `lesson` on its map's `M` variant on good weather with the
    /// lesson's tyre, in the Drive page's car (`rbr-standalone --school N`, with `--car` or `--car-pack`); without
    /// the flags `--school` refuses (`--tyre`, `--setup`, `--surface`, `--championship`). The result goes to the
    /// profile's saves (`--saves`, `--profile`).
    pub fn start_school(&mut self, lesson: Lesson) {
        if let Some(args) = self.school_args(lesson) {
            self.spawn(args);
        }
    }

    /// The viewer command [`start_school`](Self::start_school) starts, or `None` with the reason in the status.
    fn school_args(&mut self, lesson: Lesson) -> Option<Vec<String>> {
        // Like `rbr-standalone --school` without `--weather`: the good weather, new wear.
        let draws = Draws { row: None, wear: 0 };
        let (stage, weather) = match self.catalog.stage_weather(&self.season, lesson.map(), Preset::Good, draws) {
            Ok(found) => found,
            Err(e) => {
                self.status = e;
                return None;
            }
        };
        let Some(car) = self.car().cloned() else {
            self.status = "no car on the Drive page".into();
            return None;
        };
        let saves = SaveDir::new(&self.records()).path.display().to_string();
        let extra = vec!["--saves".into(), saves, "--profile".into(), self.championship.profile.clone()];
        let options = RaceOptions { weather: Preset::Good, ..self.options };
        let launch = LaunchCar { car, tyre: None, setup: None, school: Some(lesson) };
        self.launch_with(stage, launch, options, weather, extra, Vec::new())
    }

    /// The viewer command for `stage`: the shifter and co-driver arguments, the bindings, the setup and every
    /// viewer and `rbr-standalone` argument around them ([`LaunchCar`]: what the launch drives).
    fn launch_with(
        &mut self,
        stage: catalog::Stage,
        launch: LaunchCar,
        mut options: RaceOptions,
        weather: Weather,
        extra: Vec<String>,
        mut viewer_extra: Vec<String>,
    ) -> Option<Vec<String>> {
        let LaunchCar { car, tyre, setup, school } = launch;
        let catalog::Sound { car, volumes: sound, problem } =
            catalog::with_player_sound(car, &self.here(), Path::new(&self.game_root()));
        let car = &car;
        let physics = self.drive_physics();
        if let Some(reason) = physics.refusal(car) {
            self.status = reason.to_owned();
            return None;
        }
        if self.bindings.shifting == Shifting::Realistic {
            // The driver's own clutch and gears.
            options.aids = DriverAids { auto_gears: false, gear_guard: false, neutral_lock: false, clutch_help: false };
            viewer_extra.extend(shifter_args(self.gearboxes.for_car(car), Path::new(&self.game_root())));
        }
        // A circuit session has no pace notes unless the Circuit page asks for them: no voice, no symbols, no stack.
        let notes = !self.catalog.map(stage.map).is_some_and(catalog::Map::free_roam)
            && (self.page != crate::pages::Page::Circuit || self.circuit.pace_notes);
        let codriver = self.codriver && notes;
        let mut hud = self.hud;
        if !notes {
            hud.stack = 0;
            hud.parts.0[rbr_render::hud::Part::Pace as usize] = false;
        }
        if let Some(mods) = self.codriver_mods.as_ref().filter(|_| codriver) {
            // The stage's names for the note lookup: RSF's aliases where there are any, then the launcher's own
            // catalogue names, so the lookup works without an RSF stage list.
            let names = self.stage_note_names(&stage);
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            let mut args = codriver_base_args(mods, self.codriver_voice.as_deref(), &self.codriver_style);
            // The notes picked for the stage (the owned packs' or the RSF install's MyPacenotes).
            if let Some(pick) = self.resolve_notes(&refs).filter(|_| !args.is_empty()) {
                args.extend(["--pacenotes".into(), pick.file.display().to_string()]);
            }
            viewer_extra.extend(args);
        }
        // Read-only, the file already holds the selection and the bindings, when there is one.
        let saved = self.save() || self.read_only && self.paths.settings.is_file();
        let bindings = saved.then_some(self.paths.settings.as_path());
        let launch = ViewerLaunch {
            stage: stage.clone(),
            car: car.clone(),
            options,
            weather,
            tyre: tyre.unwrap_or(0),
            size: self.size,
            fov: self.drive_fov(),
            chase_fov: self.chase_fov,
            volumes: self.volumes,
            spatial: self.spatial_sound,
            intercom: self.intercom,
            codriver,
            hud,
            graphics: self.graphics,
            wipers: self.wipers,
            standalone: self.paths.standalone.clone(),
            data: self.paths.data.clone(),
            marker: self.marker,
            bindings: bindings.map(Path::to_path_buf),
            setup,
            skin: self.skins.choice(car),
            school,
            sound,
        };
        viewer_extra.extend(replay_args(&self.here(), &stage.name));
        self.append_display_args(&mut viewer_extra);
        // The loading screen names the stage and the car (a school lesson: the lesson and the car).
        let map = match school {
            Some(lesson) => format!("Rally school lesson {}", lesson.index() + 1),
            None => self.catalog.map(stage.map).map_or(stage.name.clone(), catalog::Map::name),
        };
        viewer_extra.extend(["--title".into(), format!("{map} · {}", car.name)]);
        if let Some(lock) = self.setup.steering_lock() {
            viewer_extra.extend(["--car-lock".into(), rbr_input::wheel_rotation::car_degrees(lock).to_string()]);
        }
        let mut args = launch.args(viewer_extra);
        args.extend(extra);
        if physics.reads_ngp_archive(car) {
            args.extend(["--ngp-physics".to_owned(), self.ngp_archive()]);
        }
        let sensitivity = self.ffb_cars.of(Some(&car.key), self.ffb.sensitivity);
        if sensitivity != [100; 3] {
            let [gravel, tarmac, snow] = sensitivity;
            args.extend(["--ffb-sensitivity".to_owned(), format!("{gravel},{tarmac},{snow}")]);
        }
        if self.head_gasket > 1 {
            args.extend(["--head-gasket-durability".to_owned(), self.head_gasket.to_string()]);
        }
        args.extend(physics.args(car));
        // The realistic engine's calibrations are kept between drives (`rbr_engine::set_calibration_cache`).
        if physics != crate::physics::PhysicsProfile::Ngp {
            args.extend([
                "--engine-cache".to_owned(),
                self.here().join(crate::home::CACHE).join("engine").display().to_string(),
            ]);
        }
        // The physical car's force is always its tyres', a straight line at the wheel, with or without the switch (the
        // viewer reads `--physics physical`; the standalone takes the trail it suggests without `--ffb-tyres`), the road's
        // bumps in it. The road texture is NGP's, with the tyres' switch.
        if self.ffb.tyres {
            args.extend(["--ffb-tyres".to_owned(), TYRES_TRAIL_MM.to_owned()]);
        }
        if self.ffb.surface && self.ffb.tyres && !physics.is_physical() {
            args.extend(["--ffb-surface".to_owned(), SURFACE_WEIGHT.to_owned()]);
        }
        // The stick's and the keys' steering (ours, `rbr_gameplay::steering`): flags, so a replay steps with them.
        args.extend(self.bindings.steering.stepping_args());
        for (flag, to) in [("--telemetry-udp", &self.telemetry_udp), ("--simhub", &self.simhub)] {
            if let Some(to) = crate::settings::udp_address(to) {
                args.extend([flag.to_owned(), to.to_owned()]);
            }
        }
        self.sound_problem = problem;
        Some(args)
    }

    /// Display settings belong to the viewer, before the live command.
    fn append_display_args(&self, args: &mut Vec<String>) {
        args.extend(render_scale_args(self.render_scale));
        args.extend(anti_aliasing_args(self.render_scale, self.anti_aliasing));
        let reflections = self.graphics.wet_roads.reflections();
        if reflections != Reflections::default() {
            args.extend(["--reflections".into(), reflections.name().to_owned()]);
        }
        if self.graphics.detail != Detail::default() {
            args.extend(["--detail".into(), self.graphics.detail.name().to_owned()]);
        }
        let cockpit = self.graphics.cockpit_lighting;
        if cockpit != CockpitLighting::default() {
            args.extend(["--cockpit-lighting".into(), cockpit.name().to_owned()]);
        }
        let pod = self.skins.light_pod;
        if pod != LightPod::default() {
            args.extend(["--light-pod".into(), pod.name().to_owned()]);
        }
        args.extend(["--present".into(), self.present.name().to_owned()]);
        if self.max_fps > 0 {
            args.extend(["--max-fps".into(), self.max_fps.to_string()]);
        }
        args.extend([
            "--mirrors".into(),
            if self.graphics.mirrors { "on" } else { "off" }.into(),
            "--reflection-rate".into(),
            self.graphics.reflection_rate.name(),
            "--reflection-res".into(),
            self.graphics.reflection_scale.name().to_owned(),
        ]);
        if self.fullscreen {
            args.push("--fullscreen".into());
            if let Some((w, h)) = self.fullscreen_size.filter(|_| self.screens() == Screens::Single) {
                args.extend(["--resolution".into(), format!("{w}x{h}")]);
            }
        }
        args.extend(triple_args(self.triple_rig(), self.triple_monitors(), self.fullscreen));
        args.extend(curved_args(self.curved_panel()));
        args.extend(screen_aspect_args(self.screen_aspect, self.screens() != Screens::Single));
        args.extend(hdr_args(self.hdr, self.hdr_paper_white, self.hdr_peak));
        args.extend(perf_log_args(self.perf_log, &self.logs_dir()));
        if self.upscale_textures && self.upscaler {
            args.extend(["--upscale-textures".into(), self.upscaler_dir().display().to_string()]);
        }
        args.extend(["--cache".into(), self.here().join(crate::home::CACHE).display().to_string()]);
    }

    /// The stage's names for the stage-note lookup: RSF's aliases where there are any (its stage list's name and
    /// a community stage's own), then the launcher's own catalogue names (the map's name, the game's title and the
    /// stage variant), so the lookup works without an RSF stage list.
    pub fn stage_note_names(&self, stage: &catalog::Stage) -> Vec<String> {
        let root = self.game_root();
        let listed = stage_list(Path::new(root.trim())).remove(&stage.map).and_then(|mut e| e.remove("name"));
        let map = self.catalog.map(stage.map);
        listed
            .into_iter()
            .chain(map.and_then(catalog::Map::community).map(|s| s.name.clone()))
            .chain(map.map(catalog::Map::name))
            .chain(catalog::title(stage.map).map(str::to_owned))
            .chain([stage.name.clone()])
            .fold(Vec::new(), |mut seen: Vec<String>, name| {
                if !name.is_empty() && !seen.contains(&name) {
                    seen.push(name);
                }
                seen
            })
    }
    /// The viewer as a child process with `args`: the game and the RSF install in its environment, without
    /// `RBR_PATCH` when the install folder is the game.
    pub(crate) fn viewer_command(&self, args: &[String]) -> Command {
        let mut command = Command::new(&self.paths.viewer);
        command.args(args).envs(self.child_env());
        if self.paths.patch.is_none() {
            command.env_remove("RBR_PATCH");
        }
        // A panic's backtrace in the log (`crash`).
        if std::env::var_os("RUST_BACKTRACE").is_none() {
            command.env("RUST_BACKTRACE", "1");
        }
        command
    }

    /// Tells SimHub about ReRBR ([`crate::simhub`]); a failure is said in the status and stops nothing.
    pub(crate) fn register_simhub(&mut self) {
        if let Err(e) = crate::simhub::register(&self.here()) {
            eprintln!("launcher: {e}");
            self.status = e;
        }
    }

    /// Runs the viewer with `args`; whether it started.
    pub(crate) fn spawn(&mut self, args: Vec<String>) -> bool {
        eprintln!("launcher: {} {}", self.paths.viewer.display(), args.join(" "));
        // The sound the start could not give the car (`catalog::with_player_sound`), said beside the run's status, which
        // the viewer's exit keeps ([`Form::poll`]): the player sees it when the game window closes.
        let problem = self.sound_problem.clone().inspect(|p| eprintln!("launcher: sound: {p}"));
        let title = rbr_recording::replay::DriveArgs::split(&args).title().unwrap_or_default();
        let mut command = self.viewer_command(&args);
        match self.crash.start(&self.logs_dir(), title) {
            Ok(log) => _ = command.stderr(log),
            Err(e) => eprintln!("launcher: no drive log: {e}"),
        }
        if args.iter().any(|a| a == "--simhub") {
            self.register_simhub();
        }
        self.controls.release();
        self.times_drive_started(&args);
        match command.spawn() {
            Ok(child) => {
                let problem = problem.map(|p| format!("; sound: {p}")).unwrap_or_default();
                self.status = format!("viewer running (pid {}){problem}", child.id());
                self.child = Some(child);
                true
            }
            Err(e) => {
                self.crash.cancel();
                self.status = format!("{}: {e}", self.paths.viewer.display());
                false
            }
        }
    }

    /// Notes the viewer's exit.
    pub fn poll(&mut self) {
        self.upscaler_cache_tick();
        let replay = self.replays.job.is_some();
        if let Some(child) = &mut self.child {
            let mut failed = false;
            match child.try_wait() {
                Ok(Some(status)) => {
                    // Stop is the player's own end of the drive.
                    failed = !status.success() && !self.crash.stopped;
                    let problem = self.sound_problem.take().map(|p| format!("; sound: {p}")).unwrap_or_default();
                    self.status = format!("viewer exited ({status}){problem}");
                    self.crash.finished(status);
                    self.replays.finished(status.success());
                    self.child = None;
                }
                Ok(None) => {}
                Err(e) => {
                    failed = true;
                    self.status = format!("viewer: {e}");
                    self.replays.finished(false);
                    self.child = None;
                }
            }
            if self.child.is_none() {
                // The pause menu's Camera, HUD, Sound and Force feedback pages may have changed them.
                let saved = crate::settings::read_settings(&self.paths.settings);
                self.cockpit = saved.camera.cockpit;
                // Changed on the Camera page while it followed the screen: set by hand from now on.
                let fov = saved.fov.unwrap_or(self.fov);
                self.fov_from_screen &= fov == self.fov;
                self.fov = fov;
                self.chase_fov = saved.chase_fov.unwrap_or(self.chase_fov);
                self.hud.parts = saved.hud_hide.unwrap_or(self.hud.parts);
                self.hud.layout = saved.hud_layout.unwrap_or(self.hud.layout);
                self.volumes = saved.volumes.unwrap_or(self.volumes);
                self.spatial_sound = saved.spatial_sound.unwrap_or(self.spatial_sound);
                self.ffb_cars = saved.ffb_cars;
                self.ffb_load = saved.ffb_load;
                self.ffb.settings.strength = saved.ffb.settings.strength;
                self.ffb.smoothing = saved.ffb.smoothing;
                (self.ffb.tyres, self.ffb.surface) = (saved.ffb.tyres, saved.ffb.surface);
                if !replay {
                    self.championship.stage_closed(&self.here(), &self.championship.profile.clone(), failed);
                    self.controls.read_last_drive(&self.logs_dir());
                }
                self.times_drive_closed();
                self.replays.refresh(&self.here());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use crate::graphics_page::{Quality, DEFAULT_GRAPHICS};
    use crate::physics::PhysicsProfile;
    use crate::settings::{load, read_settings, Settings, TyreSet, SEQUENTIAL};
    use crate::{install, test_start as start, Paths, Start, SETTINGS_FILE};
    use rbr_formats::data::Data;
    use rbr_gameplay::race_options::{DamageLevel, DriverAids};
    use rbr_gameplay::weather::Season;
    use rbr_input::shifter::Engagement;
    use rbr_render::hud::layout::Layout;
    use rbr_render::hud::pace::{CardMode, PaceCard};
    use rbr_render::hud::Parts;
    use std::path::PathBuf;

    /// A non-empty environment variable.
    fn env(key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.is_empty())
    }

    /// A non-empty environment variable as a path.
    fn env_path(key: &str) -> Option<PathBuf> {
        std::env::var_os(key).map(PathBuf::from)
    }

    /// The flag's value in a launch's arguments.
    fn value(args: &[String], flag: &str) -> Option<String> {
        args.iter().position(|a| a == flag).map(|i| args[i + 1].clone())
    }

    /// The viewer command a form starts, with the tests' seed.
    fn launch(form: &mut Form) -> Vec<String> {
        form.start_args(&mut CrtRand::srand(1234)).unwrap()
    }

    /// A launch with the fields every argument test shares; the tests set the rest.
    fn base() -> ViewerLaunch {
        ViewerLaunch {
            size: (1280, 720),
            fov: 65.0,
            chase_fov: 65.0,
            codriver: true,
            graphics: Quality::Low.graphics(),
            wipers: Switch::Off,
            standalone: PathBuf::from("/b/rbr-standalone"),
            data: PathBuf::from("/d"),
            ..Default::default()
        }
    }

    /// The arguments after `--live`, for `rbr-standalone`.
    fn standalone_part(args: &[String]) -> &[String] {
        &args[args.iter().position(|a| a == "--live").unwrap()..]
    }

    /// A read-only form over the real game files from `text`, with its scratch folder; none unless `RBR_DATA`,
    /// `RBR_PATCH` and `RBR_RSF` are set, and with `ngp` also `RBR_NGP_PHYSICS`.
    fn real_form(tag: &str, text: &str, ngp: bool) -> Option<(PathBuf, Form)> {
        let (data, patch, _) = (env("RBR_DATA")?, env("RBR_PATCH")?, env("RBR_RSF")?);
        if ngp {
            env("RBR_NGP_PHYSICS")?;
        }
        let here = crate::test_dir(tag);
        let start = start(here.join(SETTINGS_FILE), Some(PathBuf::from(data)), Some(PathBuf::from(patch)));
        let mut form = load(&start, Settings::parse(text)).unwrap();
        form.read_only = true;
        Some((here, form))
    }

    #[test]
    fn gravel_car_on_tarmac_follows_the_map_through_edit_auto_tyres_and_start() {
        use crate::pages::Page;
        let text = "[launcher]\ncar = Ford Fiesta Rally2\nmap = 41\nphysics = physical\ngravel_setup_maps = 41,10\n";
        let Some((here, mut form)) = real_form("gravel-car", text, false) else { return };
        assert_eq!(form.catalog.maps[form.map].surface(), 1);
        assert_eq!(form.car_surface(), 0);
        let args = launch(&mut form);
        let standalone = standalone_part(&args);
        assert_eq!(value(standalone, "--surface").as_deref(), Some("gravel"));
        assert_eq!(standalone.iter().filter(|s| *s == "--surface").count(), 1);
        // Auto's gravel tyre, the soft one on a road too cool for the hard one.
        assert_eq!(value(standalone, "--tyre").as_deref(), Some("4"));
        form.tyre = TyreChoice::Fixed(2);
        assert_eq!(value(standalone_part(&launch(&mut form)), "--tyre").as_deref(), Some("2"));
        form.open_setup();
        assert_eq!(form.car_surface(), 0);
        form.page = Page::Cars;
        form.open_car_setup(form.car);
        assert_eq!(form.car_surface(), 0);
        form.page = Page::Championship;
        assert_eq!(form.car_surface(), 1);
        form.open_setup();
        assert_eq!(form.car_surface(), 1);
        form.page = Page::Drive;
        form.map = form.catalog.map_index(10).unwrap();
        assert_eq!(form.car_surface(), 2);
        form.map = form.catalog.map_index(42).unwrap();
        assert_eq!(form.car_surface(), 1);
        assert_eq!(value(standalone_part(&launch(&mut form)), "--surface"), None);
        form.circuit.map = Some(41);
        form.page = Page::Circuit;
        form.open_setup();
        assert_eq!(form.setup_map().unwrap().number, 41);
        assert_eq!(form.car_surface(), 0);
        std::fs::remove_dir_all(here).unwrap();
    }

    /// The test drive's stage is the pack's, whatever a stage calls itself; the player's own copy in its place; without the
    /// pack a local build by its name; and with none the button says where to get it.
    #[test]
    fn the_playground_is_the_packs_stage_else_a_local_build() {
        use crate::official::{Kind, MANIFEST};
        let home = crate::test_dir("playground-pack");
        let stage = |folder: &Path, title: &str| {
            crate::content::kind::btb::tests::synthetic_stage(folder, title);
            let track = format!("[INFO]\nname={title}\ncircuit=1\nfree_roam=1\n");
            std::fs::write(folder.join("track.ini"), track).unwrap();
        };
        let found = || {
            let settings = Settings { no_install: Some(true), ..Settings::default() };
            let form =
                load(&Start { read_only: true, ..start(home.join(SETTINGS_FILE), None, None) }, settings).unwrap();
            form.playground().map(|m| m.btb().unwrap().folder.clone())
        };
        assert_eq!(found(), None);
        let local = home.join("tracks/A playground of mine");
        stage(&local, "Playground build");
        assert_eq!(found(), Some(local));
        let pack = Kind::Stage.dir(&home).join("Yard");
        stage(&pack, "The Yard");
        std::fs::write(
            pack.join(MANIFEST),
            crate::official::tests::manifest("1.0.0", 1).replace("yard\"", "playground\""),
        )
        .unwrap();
        assert_eq!(found(), Some(pack));
        let own = home.join("tracks/Yard");
        stage(&own, "The Yard");
        assert_eq!(found(), Some(own));
    }

    /// Test drive takes the edited values without saving them, on the spec being edited, and leaves what Start drives.
    /// With no Playground installed there is none. `RBR_PLAYGROUND_TRACK` (its track folder) runs the launch itself.
    #[test]
    fn a_test_drive_takes_the_edited_setup_to_the_playground() {
        use crate::pages::Page;
        let text = "[launcher]\ncar = Ford Fiesta Rally2\nmap = 41\nphysics = physical\ngravel_setup_maps = 41\n";
        let Some((here, mut form)) = real_form("test-drive", text, false) else { return };
        form.page = Page::Drive;
        form.open_setup();
        form.select_setup();
        assert!(form.playground().is_none() && form.test_drive_args().is_none());
        form.setup.physical_step("corners.LF.spring_rate", 1).unwrap();
        form.setup.drive_with(None);
        let driven = form.setup.drive_draft();
        let edited = form.setup.current_file(&here).unwrap().expect("the edited values have a file");
        assert!(std::fs::read_to_string(edited).unwrap().contains("corners.LF.spring_rate"));
        form.setup.restore_driven(driven);
        assert_eq!(form.setup.current_file(&here).unwrap(), None, "Start still drives the default");
        std::fs::remove_dir_all(&here).unwrap();

        let Some(track) = env_path("RBR_PLAYGROUND_TRACK") else { return };
        let here = crate::test_dir("test-drive-playground");
        let to = here.join("tracks").join(track.file_name().unwrap());
        std::fs::create_dir_all(&to).unwrap();
        for file in std::fs::read_dir(&track).unwrap().flatten().filter(|f| f.path().is_file()) {
            std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
        let start = start(here.join(SETTINGS_FILE), env_path("RBR_DATA"), env_path("RBR_PATCH"));
        let mut form = load(&start, Settings::parse(text)).unwrap();
        form.read_only = true;
        form.page = Page::Drive;
        form.open_setup();
        form.select_setup();
        form.setup.physical_step("corners.LF.spring_rate", 1).unwrap();
        let map = form.map;
        let args = form.test_drive_args().unwrap_or_else(|| panic!("{}", form.status));
        let standalone = standalone_part(&args);
        eprintln!("{}", args.join(" "));
        assert!(value(&args, "--title").unwrap().contains("Playground"));
        assert_eq!(value(standalone, "--surface").as_deref(), Some("gravel"), "the spec being edited");
        assert_eq!(value(standalone, "--tyre").as_deref(), Some("3"));
        assert!(value(standalone, "--setup").unwrap().ends_with("setup-current.json"));
        assert_eq!((form.map, form.page), (map, Page::Setup));
        std::fs::remove_dir_all(here).unwrap();
    }

    /// Saved settings and the viewer command Start runs for them (`testdata/commands.txt`): the pages may move,
    /// the command stays. Needs `RBR_DATA`, `RBR_PATCH`, `RBR_NGP_PHYSICS` and `RBR_RSF` (unsaved, the last two are
    /// the defaults); `{ngp}` and `{rsf}` are theirs. `RBR_LAUNCHER_BLESS=1` writes the file.
    const COMMAND_CASES: [(&str, &str); 19] = [
        ("defaults", ""),
        ("fullscreen at a resolution", "[launcher]\nfullscreen = on\nfullscreen_size = 1920x1080\n"),
        (
            "everything changed",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\nweather = bad\nroad_wear = worn\ntyre = 5\n\
             size = 1920x1080\nfov = 72.5\nchase_fov = 80\nvolume = 0.75\ncodriver = off\nhud = off\nunits = mph\nfps = on\n\
             pace_stack = 2\npace_3d = on\nwipers = intermittent\ncallout_distance = 0.5\nmarker_threshold = 12.5\n\
             damage = realistic\nauto_gears = on\nlight_pod = on\n\
             ghost = best\nrender_scale = 75\nreflections = off\npresent = immediate\nfullscreen = off\nhdr = on\nhdr_paper_white = 240\nhdr_peak = 1400\nstart_time = dusk\n",
        ),
        (
            "random weather, realistic shifting",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 71\nweather = random\nsize = 1280x720\n\
             [controls]\nshifting = realistic\n",
        ),
        ("NGP", "[launcher]\ncar = COROLLA\nmap = 33\nngp_physics = {ngp}\nweather = good\n"),
        (
            "RSF car on a retail stage",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\nngp_physics = {ngp}\nghost = best\n",
        ),
        (
            "triple screens",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\ntriple = on\ntriple_diagonal = 32\n\
             triple_bezel = 8\ntriple_distance = 65\ntriple_angle = 45\nfullscreen = off\n",
        ),
        (
            "triple screens on three monitors",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\ntriple = on\n\
             triple_monitors = HDMI-1,DP-1,HDMI-2\n",
        ),
        (
            "curved screen",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\ncurved = on\nscreen_diagonal = 38\n\
             screen_radius = 2300\nscreen_distance = 80\nfullscreen = off\n",
        ),
        (
            "curved screen, field of view matched",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\ncurved = on\nscreen_diagonal = 49\n\
             screen_radius = 1800\nscreen_distance = 70\nfov_from_screen = on\nsize = 3840x1080\nfullscreen = off\n",
        ),
        (
            "curved screen with a chosen aspect",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\ncurved = on\nscreen_diagonal = 49\n\
             screen_radius = 1800\nscreen_distance = 70\nscreen_aspect = 32:9\nfullscreen = off\n",
        ),
        (
            "triple screens with a chosen aspect",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\ntriple = on\ntriple_diagonal = 27\n\
             triple_bezel = 10\ntriple_distance = 70\nscreen_aspect = 16:9\nfullscreen = off\n",
        ),
        (
            "single screen with a chosen aspect",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\nscreen_diagonal = 49\n\
             screen_distance = 70\nscreen_aspect = 32:9\nfullscreen = off\n",
        ),
        (
            "single screen, field of view matched",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\nscreen_diagonal = 27\nscreen_distance = 70\n\
             fov_from_screen = on\nsize = 1920x1080\nfullscreen = off\n",
        ),
        (
            "curved and triple on: triple wins",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\ncurved = on\ntriple = on\nfullscreen = off\n",
        ),
        (
            "force feedback sensitivity",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\nhead_gasket = 10\n[ffb]\n\
             sensitivity_gravel = 70\nsensitivity_snow = 130\nsensitivity_car24 = 90,100,110\n",
        ),
        (
            "force feedback per car",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\nhead_gasket = 10\n[ffb]\n\
             sensitivity_gravel = 70\nsensitivity_snow = 130\n[ffb_cars]\nrsf-24 = 80,90,100\n",
        ),
        (
            "force feedback per car, its steering load tracked",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\nhead_gasket = 10\n[ffb]\n\
             sensitivity_gravel = 70\nsensitivity_snow = 130\n[ffb_cars]\nrsf-24 = 80,90,100\n\
             [ffb_load]\nrsf-24 gravel = 0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,6000\n",
        ),
        (
            "UDP telemetry",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\n[telemetry]\nudp = 127.0.0.1:6776\n\
             simhub = 127.0.0.1:6778\n",
        ),
    ];

    /// The commands the other pages start, in the same file: a lesson, a championship's stage and a replay's export.
    const OTHER_COMMANDS: [(&str, &str, Command); 3] = [
        (
            "school lesson",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nvolume = 0.75\nspatial_sound = headphones\nintercom = on\n\
             hud_hide = inputs\nhud_show = trace\nhud_scale = 125\nhud_layout = dash:-40,0\nmirrors = off\n\
             fullscreen = off\n",
            |form| form.school_args(Lesson::new(2)?),
        ),
        (
            "championship stage",
            "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nngp_physics = {ngp}\nclouds = heavy\nwetness = wet\ntyre = 2\n\
             start_time = night\ncockpit_lighting = low\nwet_roads = medium\nperf_log = on\nmax_fps = 120\n",
            |form| {
                form.championship_args(crate::championship_page::StageStart {
                    map: 71,
                    conditions: rbr_season::event::Conditions::Wet,
                    clock: 16.5,
                    tyre: 5,
                    setup: rbr_gameplay::setup::SeasonSetup::Current,
                    damage: rbr_season::config::Damage::Reduced,
                    args: vec!["--championship".to_owned(), "rookie".to_owned()],
                })
            },
        ),
        (
            "replay exported",
            "[launcher]\nvolume = 0.75\nspatial_sound = headphones\nintercom = on\nsize = 1280x720\n",
            |form| {
                let (replay, video) = (form.here().join("replays/1-track.rrp"), form.here().join("videos/1.mp4"));
                let video = Some((video.as_path(), (1920, 1080), 60));
                let (spatial, volumes, intercom) = (form.spatial_sound, form.volumes, form.intercom);
                Some(crate::replay_page::viewer_args(&replay, "chase", spatial, volumes, intercom, video))
            },
        ),
    ];

    /// A page's command, `None` with the reason in the status.
    type Command = fn(&mut Form) -> Option<Vec<String>>;

    #[test]
    fn hdr_passes_the_levels_set_and_leaves_auto_to_the_display() {
        assert!(hdr_args(false, 240, 600).is_empty());
        assert_eq!(hdr_args(true, 0, 0), ["--hdr"]);
        assert_eq!(hdr_args(true, 240, 600), ["--hdr", "--hdr-paper-white", "240", "--hdr-peak", "600"]);
        assert_eq!(hdr_args(true, 0, 1000), ["--hdr", "--hdr-peak", "1000"]);
    }

    /// A rally school lesson's command: `--school N` with car 5 on the lesson's stage, without the flags
    /// `--school` refuses (tyre, setup, surface, championship, season row), and with the viewer's car.
    #[test]
    fn school_args_carry_the_lesson_without_its_refused_flags() {
        use rbr_school::Lesson;
        let lesson = Lesson::new(2).unwrap();
        let stage = Stage { name: "track-83_M".into(), map: 83, letter: 'M' };
        let car = Car { name: "IMPREZA03".into(), slot: 5, key: "IMPREZA03".into(), ..Car::default() };
        let weather =
            Weather { map: 83, row: Some(0), letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0, wear: 0 };
        let args = ViewerLaunch {
            stage,
            car,
            options: RaceOptions { weather: Preset::Good, ..RaceOptions::default() },
            weather,
            tyre: lesson.tyre(),
            school: Some(lesson),
            ..base()
        }
        .args([]);
        let standalone = standalone_part(&args);
        let viewer = &args[..args.len() - standalone.len()];
        assert_eq!(viewer[1..3], ["--car", "IMPREZA03"]);
        assert_eq!(value(standalone, "--school"), Some("2".into()));
        assert_eq!(value(standalone, "--stage"), Some("track-83_M".into()));
        assert_eq!(value(standalone, "--car"), Some("5".into()));
        for refused in ["--tyre", "--setup", "--surface", "--car-pack", "--championship", "--season-row"] {
            assert!(!standalone.contains(&refused.to_owned()), "{refused} refused: {args:?}");
        }
    }

    /// A school lesson in a pack car names the pack to `rbr-standalone` too, still without a setup.
    #[test]
    fn school_args_carry_a_pack_cars_pack() {
        use rbr_school::Lesson;
        let lesson = Lesson::new(2).unwrap();
        let car = Car {
            name: "Mitsubishi Lancer Evo IX N4".into(),
            slot: 5,
            physics: catalog::Physics::Pack("/rsf/rsfdata/cars/evo".into()),
            model_path: Some("/rsf/Cars/evo_IX/evo_IX.sgc".into()),
            key: "rsf-24".into(),
            ..Car::default()
        };
        let args = ViewerLaunch {
            stage: Stage { name: "track-83_M".into(), map: 83, letter: 'M' },
            car,
            tyre: lesson.tyre(),
            standalone: PathBuf::from("/b/rbr-standalone"),
            data: PathBuf::from("/d"),
            setup: Some(PathBuf::from("/l/setup-current.lsp")),
            school: Some(lesson),
            ..Default::default()
        }
        .args([]);
        let standalone = standalone_part(&args);
        assert_eq!(value(standalone, "--car-pack"), Some("/rsf/rsfdata/cars/evo".into()));
        assert_eq!(value(standalone, "--school"), Some("2".into()));
        for refused in ["--car", "--tyre", "--setup"] {
            assert!(!standalone.contains(&refused.to_owned()), "{refused}: {args:?}");
        }
    }

    /// A pack car goes to the viewer and to `rbr-standalone` as its pack, in its slot.
    #[test]
    fn viewer_args_name_a_pack_cars_pack() {
        let stage = Stage { name: "track-54_E".into(), map: 54, letter: 'E' };
        let car = Car {
            name: "Mitsubishi Lancer Evo IX N4".into(),
            slot: 5,
            physics: catalog::Physics::Pack("/rsf/rsfdata/cars/evo".into()),
            model: Ok(rbr_formats::car_pack::Model {
                entry: rbr_formats::car_pack::model_entry("evo_IX", "evo_IX"),
                fallback: None,
            }),
            model_path: Some("/rsf/Cars/evo_IX/evo_IX.sgc".into()),
            key: "rsf-24".into(),
            ..Car::default()
        };
        assert_eq!(car.unavailable(), None);
        let weather =
            Weather { map: 54, row: Some(162), letter: 4, cloud: 1, cloud_letter: 0, preset: 0, wetness: 1, wear: 0 };
        let args = ViewerLaunch {
            stage,
            car,
            weather,
            tyre: 4,
            bindings: Some(PathBuf::from("/l/launcher-settings.ini")),
            setup: Some(PathBuf::from("/l/setup-current.lsp")),
            ..base()
        }
        .args([]);
        assert_eq!(
            args[1..9],
            [
                "--car",
                "evo_IX",
                "--car-pack",
                "/rsf/rsfdata/cars/evo",
                "--car-model",
                "/rsf/Cars/evo_IX/evo_IX.sgc",
                "--car-key",
                "rsf-24"
            ]
        );
        assert_eq!(value(&args, "--car-key").as_deref(), Some("rsf-24"));
        let standalone = standalone_part(&args);
        assert!(!standalone.contains(&"--car".to_owned()), "a pack car races in slot 5, named by its pack");
        assert!(standalone.contains(&"--car-pack".to_owned()));
    }

    /// The `AudioFMOD.ini` volumes go to the viewer, which plays the sound; `rbr-standalone` gets none.
    #[test]
    fn the_ini_volumes_go_to_the_viewer_only() {
        let car = Car {
            physics: catalog::Physics::Pack("/p".into()),
            model_path: Some("/r/Cars/evo/evo.sgc".into()),
            key: "k".into(),
            ..Car::default()
        };
        let sound = fmod_ini::Volumes { master: 0.5, ..Default::default() };
        let args = ViewerLaunch { car, sound: Some(sound), ..base() }.args([]);
        assert_eq!(value(&args, "--car-volumes"), Some(sound.to_arg()));
        assert!(!standalone_part(&args).contains(&"--car-volumes".to_owned()));
        assert!(!base().args([]).contains(&"--car-volumes".to_owned()));
    }

    /// A spec car starts with `--car-spec` in place of `--car-pack`, in the viewer's flags and in
    /// `rbr-standalone`'s alike, with its model, bank, key and year, racing in slot 5 (no `--car`).
    #[test]
    fn a_spec_car_starts_with_car_spec() {
        let car = Car {
            name: "Evo Spec".into(),
            slot: car_pack::SLOT,
            physics: catalog::Physics::Spec("/h/vehicles/evo/car.json".into()),
            model: Ok(car_pack::Model { entry: car_pack::model_entry("evo", "evo"), fallback: None }),
            model_path: Some(PathBuf::from("/h/vehicles/evo/Cars/evo/evo.sgc")),
            key: "spec-evo".into(),
            group: Some("Rally 2".into()),
            year: Some(2019),
            bank: Some(PathBuf::from("/h/vehicles/evo/AudioFMOD/evo.bank")),
            added: true,
            ..Car::default()
        };
        let stage = Stage { name: "track-54_E".into(), map: 54, letter: 'E' };
        let args = ViewerLaunch { stage, car: car.clone(), ..base() }.args([]);
        assert_eq!(value(&args, "--car").as_deref(), Some("evo"));
        assert_eq!(value(&args, "--car-spec").as_deref(), Some("/h/vehicles/evo/car.json"));
        assert_eq!(value(&args, "--car-model").as_deref(), Some("/h/vehicles/evo/Cars/evo/evo.sgc"));
        assert_eq!(value(&args, "--car-bank").as_deref(), Some("/h/vehicles/evo/AudioFMOD/evo.bank"));
        assert_eq!(value(&args, "--car-key").as_deref(), Some("spec-evo"));
        assert_eq!(value(&args, "--car-year").as_deref(), Some("2019"));
        assert!(!args.contains(&"--car-pack".to_owned()));
        let standalone = standalone_part(&args);
        assert_eq!(value(standalone, "--car-spec").as_deref(), Some("/h/vehicles/evo/car.json"));
        assert!(!standalone.contains(&"--car-pack".to_owned()));
        assert!(!standalone.contains(&"--car".to_owned()), "a spec car races in slot 5");
        // The setup goes to `--setup` with the car, as for a pack car; none for the default.
        assert!(!standalone.contains(&"--setup".to_owned()));
        let setup = Some(PathBuf::from("/h/setup-current.lsp"));
        let args =
            ViewerLaunch { stage: Stage { name: "track-54_E".into(), map: 54, letter: 'E' }, car, setup, ..base() }
                .args([]);
        assert_eq!(value(standalone_part(&args), "--setup").as_deref(), Some("/h/setup-current.lsp"));
        assert_eq!(value(standalone_part(&args), "--car-spec").as_deref(), Some("/h/vehicles/evo/car.json"));
    }

    /// A chosen skin goes to the viewer for any car, not to the physics program, and none sends nothing.
    #[test]
    fn the_chosen_skin_goes_to_the_viewer() {
        let car = Car { slot: 6, name: "COROLLA".into(), key: "COROLLA".into(), ..Car::default() };
        let launch = |skin| ViewerLaunch { car: car.clone(), skin, ..Default::default() }.args([]);
        let (none, dir) = (launch(None), launch(Some(car_pack::Skin::Dir(PathBuf::from("/h/skins/COROLLA/Red")))));
        assert_eq!(value(&none, "--car-skin"), None);
        assert_eq!(value(&dir, "--car-skin").as_deref(), Some("/h/skins/COROLLA/Red"));
        assert_eq!(value(&launch(Some(car_pack::Skin::Original)), "--car-skin").as_deref(), Some("none"));
        assert!(!standalone_part(&dir).contains(&"--car-skin".to_owned()));
    }

    #[test]
    fn viewer_args_include_game_weather_wear_and_tyre() {
        let stage = Stage { name: "track-54_O".into(), map: 54, letter: 'O' };
        let car = Car { slot: 6, name: "COROLLA".into(), key: "COROLLA".into(), ..Car::default() };
        let weather =
            Weather { map: 54, row: Some(167), letter: 3, cloud: 3, cloud_letter: 2, preset: 4, wetness: 2, wear: 2 };
        let options = RaceOptions { weather: Preset::Bad, ..RaceOptions::default() };
        let args = ViewerLaunch {
            stage: stage.clone(),
            car: car.clone(),
            options,
            weather,
            tyre: 5,
            size: (1280, 720),
            fov: 65.0,
            chase_fov: 65.0,
            volumes: Volumes::parse("0.5,1,0.5,1,2,1.5,0").unwrap(),
            spatial: Listening::Headphones,
            intercom: true,
            codriver: false,
            hud: HudChoice {
                show: false,
                mph: true,
                fps: true,
                stack: 3,
                card: PaceCard { mode: CardMode::Card, scale: 125 },
                parts: Parts::hiding("inputs,car").unwrap().with("trace", true).unwrap(),
                layout: Layout { scale: 125, ..Layout::parse("dash:-40,0").unwrap() },
            },
            graphics: Quality::Low.graphics(),
            wipers: Switch::Continuous,
            standalone: PathBuf::from("/b/rbr-standalone"),
            data: PathBuf::from("/d"),
            bindings: Some(PathBuf::from("/l/launcher-settings.ini")),
            setup: Some(PathBuf::from("/l/setup-current.lsp")),
            ..Default::default()
        }
        .args([]);
        assert_eq!(
            args.join(" "),
            "track-54_O --car COROLLA --weather wet --size 1280x720 --fov 65 --chase-fov 65 --volumes 0.5,1,0.5,1,2,1.5,0 --spatial headphones --intercom on --no-codriver \
             --no-hud --mph --wipers continuous --fps --pace-stack 3 --pace-card card --pace-card-scale 125 --hud-hide inputs,car --hud-show trace --hud-scale 125 --hud-layout dash:-40,0 --bindings /l/launcher-settings.ini \
             --cameras /l/launcher-settings.ini --live /b/rbr-standalone --live --boot --weather 2 --wear worn --tyre 5 \
             --stage track-54_O --car 6 --data /d --callout-distance 4 --marker-threshold 25 \
             --damage safe --auto-gears off --gear-guard on --neutral-lock off --clutch-help on --setup /l/setup-current.lsp"
        );
        let options = RaceOptions {
            weather: Preset::Random,
            damage: DamageLevel::Realistic,
            aids: DriverAids { auto_gears: true, gear_guard: false, neutral_lock: true, clutch_help: false },
        };
        let args = ViewerLaunch {
            stage,
            car,
            options,
            weather,
            tyre: 5,
            volumes: Volumes::parse("0.5,1,1,1,1,1,1").unwrap(),
            graphics: Graphics { motion_blur: true, ..Quality::Low.graphics() },
            wipers: Switch::Auto,
            ..base()
        }
        .args([])
        .join(" ");
        assert!(args.contains("--boot --weather 1 --wear worn"), "{args}");
        assert!(args.contains("--enhance blur --live "), "{args}");
        assert!(
            args.ends_with(
                "--season-row 167 --damage realistic --auto-gears on --gear-guard off --neutral-lock on --clutch-help off"
            ),
            "{args}"
        );
    }

    /// The Environment's extra arguments: the row's exact sky, our fog, clouds and rain for the viewer, the wetness
    /// override for `rbr-standalone` (a ghost keeps its own wetness, while the fog, clouds and rain stay editable).
    #[test]
    fn environment_args_name_the_sky_fog_clouds_rain_and_wetness() {
        let (viewer, standalone) = environment_args(
            Some("54O_E_heavyfog_heavycloud".into()),
            Some(Fog::Heavy),
            Some(Clouds::Partly),
            Some(Rain::None),
            Some(2),
            false,
        );
        assert_eq!(
            viewer,
            ["--sky", "54O_E_heavyfog_heavycloud", "--fog", "heavy", "--clouds", "partly", "--precipitation", "none"]
        );
        assert_eq!(standalone, ["--wetness", "wet"]);
        let (viewer, standalone) = environment_args(None, None, None, None, None, false);
        assert!(viewer.is_empty() && standalone.is_empty());
        let (viewer, standalone) = environment_args(
            Some("54M_norain_partcloud".into()),
            Some(Fog::Off),
            Some(Clouds::Heavy),
            Some(Rain::Heavy),
            Some(0),
            true,
        );
        assert_eq!(
            viewer,
            ["--sky", "54M_norain_partcloud", "--fog", "off", "--clouds", "heavy", "--precipitation", "heavy"]
        );
        assert!(standalone.is_empty());
    }

    /// The wetness override changes the viewer's `--weather` word (it replaces the weather's wetness after
    /// selection; the auto tyre and `rbr-standalone --wetness` follow the same weather).
    #[test]
    fn the_wetness_override_changes_the_viewer_weather_word() {
        let stage = Stage { name: "track-54_O".into(), map: 54, letter: 'O' };
        let car = Car { slot: 6, name: "COROLLA".into(), key: "COROLLA".into(), ..Car::default() };
        let weather = |wetness| Weather {
            map: 54,
            row: Some(7),
            letter: 3,
            cloud: 3,
            cloud_letter: 1,
            preset: 4,
            wetness,
            wear: 1,
        };
        let word = |wetness| {
            let args =
                ViewerLaunch { stage: stage.clone(), car: car.clone(), weather: weather(wetness), tyre: 3, ..base() }
                    .args([]);
            let at = args.iter().position(|a| a == "--weather").unwrap();
            args[at + 1].clone()
        };
        assert_eq!(word(0), "dry");
        assert_eq!(word(2), "wet");
    }

    /// A specific row resolves like Random with that row: the chosen wear is set after where the stage offers it, the
    /// wetness override replaces the row's, and the launch runs as Random. The presets take the chosen wear too; the
    /// random weather draws its own without one. A section that is not the map's falls back to Good at
    /// load. Needs no game data.
    #[test]
    fn a_specific_row_resolves_like_random_with_the_chosen_wear_and_override() {
        use crate::catalog::{Map, Stage};
        use crate::settings::WeatherChoice;
        use rbr_gameplay::weather::Row;
        let season = || Season {
            rows: vec![
                Row { map: 54, letter: 3, cloud: 3, cloud_letter: 1, preset: 4, wetness: 2 },
                Row { map: 54, letter: 3, cloud: 1, cloud_letter: 0, preset: 2, wetness: 1 },
                Row { map: 54, letter: 3, cloud: 3, cloud_letter: 1, preset: 4, wetness: 0 },
            ],
            nice: vec![0],
            bad: vec![1],
            sky: None,
        };
        let catalog = || Catalog {
            cars: Vec::new(),
            all_cars: Vec::new(),
            unlisted: Vec::new(),
            renamed: Vec::new(),
            found_in: Default::default(),
            maps: vec![Map {
                number: 54,
                stages: vec![Stage { name: "track-54_O".into(), map: 54, letter: 'O' }],
                origin: catalog::Origin::Retail,
            }],
        };
        let section = catalog::environment_rows(&season(), 54)[1].1.clone();
        assert_eq!(section, "54O_M_norain_partcloud");
        let here = crate::test_dir("command-environment");
        let paths = || Paths {
            data: here.join("data"),
            patch: None,
            layers: Vec::new(),
            rsf: None,
            viewer: PathBuf::from("/bin/viewer"),
            standalone: PathBuf::from("/bin/rbr-standalone"),
            settings: here.join(SETTINGS_FILE),
        };
        // The stage offers every wear (as retail track-54_O does), or none.
        let form_with = |settings: &Settings, wears: Vec<u32>| {
            let form = Form::new(
                catalog(),
                settings,
                paths(),
                Data::new(here.join("data"), None),
                season(),
                install::Folder::default(),
            );
            form.stage_wears.borrow_mut().insert("track-54_O".into(), wears);
            form
        };
        let form = |settings: &Settings| form_with(settings, vec![0, 1, 2]);
        let settings = Settings {
            map: Some(54),
            weather: Some(WeatherChoice::Row(section.clone())),
            wetness: Some(2),
            fog: Some(Fog::Heavy),
            wear: Some(2),
            ..Settings::default()
        };
        let row = form(&settings);
        assert_eq!(row.weather_row.as_deref(), Some(section.as_str()));
        assert_eq!(row.options.weather, Preset::Random);
        let (stage, weather, preset) = row.selection_from(&mut CrtRand::srand(1)).unwrap();
        assert_eq!((stage.name.as_str(), preset), ("track-54_O", Preset::Random));
        // The stage's weather keeps the row's wetness; the saved one is the Custom weather's.
        assert_eq!((weather.row, weather.wear, weather.wetness), (Some(1), 2, 1));
        assert_eq!(weather.section(&row.season).as_deref(), Some(section.as_str()));
        assert_eq!(weather.mat_words(), ("worn", "damp"));
        // A stage whose wears are alike runs the row new, and so does no choice.
        let wear = |form: Form| form.selection_from(&mut CrtRand::srand(1)).unwrap().1.wear;
        assert_eq!(wear(form_with(&settings, Vec::new())), 0);
        assert_eq!(wear(form(&Settings { wear: None, ..settings.clone() })), 0);
        // The random weather draws its wear unless one is chosen (srand(1) draws worn); the good weather is new.
        let random = Settings { weather: Some(WeatherChoice::Preset(Preset::Random)), ..settings.clone() };
        assert_eq!(wear(form(&Settings { wear: None, ..random.clone() })), 2);
        assert_eq!(wear(form(&Settings { wear: Some(1), ..random.clone() })), 1);
        assert_eq!(wear(form_with(&Settings { wear: Some(0), ..random }, Vec::new())), 2);
        let good = Settings { weather: Some(WeatherChoice::Preset(Preset::Good)), ..settings.clone() };
        assert_eq!(wear(form(&Settings { wear: None, ..good.clone() })), 0);
        assert_eq!(wear(form(&good)), 2);
        // A section that is not the map's falls back to Good at load.
        let settings = Settings { weather: Some(WeatherChoice::Row("21O_E_heavyfog_heavycloud".into())), ..settings };
        let fallen = form(&settings);
        assert_eq!(fallen.weather_row, None);
        assert_eq!(fallen.options.weather, Preset::Good);
        // The Custom weather (a cloud cover) leaves the row: the good weather on a dry road, the bad on a wet one,
        // both with the chosen wear.
        for (wetness, preset) in [(0, Preset::Good), (2, Preset::Bad)] {
            let custom = Settings {
                weather: Some(WeatherChoice::Row(section.clone())),
                wetness: Some(wetness),
                clouds: Some(Clouds::Broken),
                precipitation: Some(Rain::Heavy),
                ..settings.clone()
            };
            let (_, weather, chosen) = form(&custom).selection_from(&mut CrtRand::srand(1)).unwrap();
            assert_eq!((chosen, weather.wear, weather.wetness), (preset, 2, wetness));
        }
        std::fs::remove_dir_all(&here).unwrap();
    }

    /// A specific row's start carries its sky, fog, wetness and season row, and the wetness override changes the
    /// viewer's weather word. Needs `RBR_DATA`, `RBR_PATCH`, `RBR_NGP_PHYSICS` and `RBR_RSF`.
    #[test]
    fn the_performance_log_goes_to_the_logs_folder_when_on() {
        let dir = Path::new("/l/logs");
        assert_eq!(perf_log_args(true, dir), ["--perf-log", "/l/logs"]);
        assert!(perf_log_args(false, dir).is_empty());
    }

    /// A circuit session starts with no pace notes unless the Circuit page asks for them: no voice, no note symbol, no
    /// stack; and it passes its laps and no ghost. The Drive page's start keeps them. Needs the same variables.
    #[test]
    fn a_circuit_starts_without_pace_notes_unless_asked() {
        let settings = "[launcher]\nmap = 54\ncodriver = on\npace_stack = 3\nhud_hide = inputs\n";
        let Some((_, mut form)) = real_form("command-circuit-notes", settings, true) else { return };
        form.map = form.catalog.map_index(54).unwrap();
        let args = |form: &mut Form| form.start_args(&mut CrtRand::srand(1)).unwrap();
        let drive = args(&mut form);
        assert_eq!(value(&drive, "--pace-stack").as_deref(), Some("3"));
        assert!(drive.iter().all(|a| a != "--laps"));
        form.page = crate::pages::Page::Circuit;
        form.circuit.laps = 3;
        let circuit = args(&mut form);
        assert!(circuit.iter().any(|a| a == "--no-codriver"), "no voice");
        assert_eq!(value(&circuit, "--pace-stack"), None, "no stack");
        let hidden = value(&circuit, "--hud-hide").unwrap();
        assert!(hidden.split(',').any(|p| p == "pace") && hidden.contains("inputs"), "{hidden}");
        assert_eq!(value(&circuit, "--laps").as_deref(), Some("3"));
        form.circuit.pace_notes = true;
        let asked = args(&mut form);
        assert_eq!(value(&asked, "--pace-stack").as_deref(), Some("3"));
        assert!(asked.iter().all(|a| a != "--no-codriver"));
    }

    #[test]
    fn a_specific_row_starts_with_its_sky_and_the_overrides() {
        let Some((here, mut form)) = real_form("command-row-start", "[launcher]\nmap = 54\n", true) else { return };
        form.map = form.catalog.map_index(54).unwrap();
        let rows = {
            let map = &form.catalog.maps[form.map];
            catalog::environment_rows(&map.season(&form.season), map.number)
        };
        assert!(rows.len() > 1);
        form.weather_row = Some(rows[1].1.clone());
        form.wetness = Some(2);
        form.fog = Some(Fog::Heavy);
        form.precipitation = Some(Rain::Heavy);
        form.start_time = crate::time_of_day::StartTime::Moment(crate::time_of_day::Moment::Dusk);
        form.wear = Some(1);
        let split = |args: Vec<String>| {
            let live = args.iter().position(|a| a == "--live").unwrap();
            let standalone = args[live..].to_vec();
            (args[..live].to_vec(), standalone)
        };
        // The stage's weather is the row as authored: the Custom fog, rain, wetness and time stay out.
        let (_, weather) = form.selection().unwrap();
        let (viewer, standalone) = split(form.start_args(&mut CrtRand::srand(1)).unwrap());
        assert_eq!(value(&viewer, "--sky"), weather.section(&form.season));
        for flag in ["--fog", "--clouds", "--precipitation", "--sun"] {
            assert_eq!(value(&viewer, flag), None, "{flag}");
        }
        assert_eq!(weather.wetness, 1);
        assert_eq!(value(&viewer, "--weather").as_deref(), Some("damp"));
        assert_eq!(value(&standalone, "--wetness"), None);
        assert_eq!(value(&standalone, "--wear").as_deref(), Some("normal"));
        assert_eq!(value(&standalone, "--season-row"), weather.row.map(|row| row.to_string()));
        // The Custom weather takes them all over the bad weather (a wet road).
        form.clouds = Some(Clouds::Broken);
        let (_, weather) = form.selection().unwrap();
        let (viewer, standalone) = split(form.start_args(&mut CrtRand::srand(1)).unwrap());
        assert_eq!(value(&viewer, "--sky"), weather.section(&form.season));
        assert_eq!(value(&viewer, "--fog").as_deref(), Some("heavy"));
        assert_eq!(value(&viewer, "--clouds").as_deref(), Some("broken"));
        assert_eq!(value(&viewer, "--precipitation").as_deref(), Some("heavy"));
        form.precipitation = Some(Rain::Moderate);
        let (viewer, _) = split(form.start_args(&mut CrtRand::srand(1)).unwrap());
        assert_eq!(value(&viewer, "--precipitation").as_deref(), Some("moderate"));
        form.precipitation = Some(Rain::Heavy);
        assert_eq!(value(&viewer, "--sun").as_deref(), Some("dusk"));
        assert_eq!(value(&viewer, "--weather").as_deref(), Some("wet"));
        assert_eq!(value(&standalone, "--wetness").as_deref(), Some("wet"));
        assert_eq!(value(&standalone, "--weather").as_deref(), Some("2"));
        assert_eq!(value(&standalone, "--wear").as_deref(), Some("normal"));
        let lock = viewer.iter().position(|a| a == "--car-lock").map(|at| viewer[at + 1].clone());
        assert_eq!(lock, form.setup.steering_lock().map(|l| rbr_input::wheel_rotation::car_degrees(l).to_string()));
        std::fs::remove_dir_all(&here).unwrap();
    }

    #[test]
    fn codriver_args_name_the_mod_and_voice() {
        let tmp = crate::test_dir("command-codriver");
        let plugin = tmp.join("Plugins/Pacenote");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(plugin.join("PaceNote.ini"), "[SETTINGS]\nsounds=english/steve\n").unwrap();
        let mods = CodriverMods::scan(&tmp.display().to_string()).unwrap();
        let args = |voice| codriver_base_args(&mods, voice, "Rbr.ini").join(" ");
        let head = format!("--codriver-mod {} --codriver-voice", mods.dir.display());
        let tail = "--codriver-style Rbr.ini --codriver-ranges Rbr.ini";
        assert_eq!(args(None), format!("{head} english/steve {tail}"));
        assert_eq!(args(Some("Janne")), format!("{head} Janne {tail}"));
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    /// Triple screens reach the viewer as `--triple` with the rig's text, and `--triple-monitors` with the three
    /// names when on, fullscreen and set; off, nothing.
    #[test]
    fn triple_args_name_the_rig_and_its_monitors() {
        use rbr_render::triple::Rig;
        let rig = Rig { diagonal: 27.0, bezel: 10.0, distance: 70.0, angle: None };
        let monitors = ["HDMI-1".to_owned(), "DP-1".to_owned(), "HDMI-2".to_owned()];
        assert!(triple_args(None, None, true).is_empty());
        assert!(triple_args(None, Some(&monitors), true).is_empty());
        assert_eq!(triple_args(Some(rig), None, true), ["--triple", &rig.arg()]);
        assert_eq!(triple_args(Some(rig), None, false), ["--triple", &rig.arg()]);
        let turned = Rig { angle: Some(45.0), ..rig };
        assert_eq!(
            triple_args(Some(turned), Some(&monitors), true),
            ["--triple", "27,10,70,45", "--triple-monitors", "HDMI-1,DP-1,HDMI-2"]
        );
        // Windowed, the monitors stay out: triple renders into the one window split in thirds.
        assert_eq!(triple_args(Some(turned), Some(&monitors), false), ["--triple", "27,10,70,45"]);
    }

    /// A curved panel reaches the viewer as `--curved` with its text; a flat screen or triple, nothing.
    #[test]
    fn curved_args_name_the_panel() {
        let panel = Curved { diagonal: 34.0, radius: 1800.0, distance: 70.0 };
        assert!(curved_args(None).is_empty());
        assert_eq!(curved_args(Some(panel)), ["--curved", &panel.arg()]);
    }

    /// A chosen aspect reaches the viewer as `--screen-aspect` for a curved panel or triple screens; Auto, or a
    /// single flat screen, nothing.
    #[test]
    fn screen_aspect_args_name_the_chosen_aspect_for_curved_or_triple() {
        assert!(screen_aspect_args(None, true).is_empty());
        assert!(screen_aspect_args(None, false).is_empty());
        assert!(screen_aspect_args(Some((32, 9)), false).is_empty());
        assert_eq!(screen_aspect_args(Some((16, 9)), true), ["--screen-aspect", "16:9"]);
        assert_eq!(screen_aspect_args(Some((32, 9)), true), ["--screen-aspect", "32:9"]);
    }

    #[test]
    fn the_enhance_list_names_what_the_viewer_takes() {
        assert_eq!(enhance_list(&Quality::Low.graphics()), "");
        assert_eq!(enhance_list(&DEFAULT_GRAPHICS), "grass,relief,wet,windscreen");
        // Ultra is every addition.
        assert_eq!(Enhance::parse(&enhance_list(&Quality::Ultra.graphics())), Enhance::parse("all,grass"));
        for preset in Quality::ALL {
            assert_eq!(Quality::of(preset.graphics()), Some(preset));
        }
        assert_eq!(Quality::of(Graphics { grass: Grass::Off, ..DEFAULT_GRAPHICS }), None);
        // The motion blur is off until asked for, and no preset's business.
        let blurred = Graphics { motion_blur: true, ..Quality::Low.graphics() };
        assert_eq!(enhance_list(&blurred), "blur");
        assert_eq!(Quality::of(blurred), Some(Quality::Low));
        assert!(Quality::High.over(blurred).motion_blur);
        assert_eq!(Quality::for_device(wgpu::DeviceType::DiscreteGpu), Quality::High);
        assert_eq!(Quality::for_device(wgpu::DeviceType::IntegratedGpu), Quality::Medium);
        assert_eq!(Quality::for_device(wgpu::DeviceType::Cpu), Quality::Low);
        assert_eq!(Quality::for_device(wgpu::DeviceType::VirtualGpu), Quality::Low);
        assert_eq!(Quality::for_device(wgpu::DeviceType::Other), Quality::Low);
    }

    /// Realistic shifting takes the car's gearbox and the grind from RBRControls' folder.
    #[test]
    fn shifter_args_read_the_grind() {
        let root = crate::test_dir("command-shifter");
        let dir = root.join("Plugins").join("RBRControls");
        std::fs::create_dir_all(&dir).unwrap();
        let dog = CarBox { engagement: Engagement::Dog, sequential: false };
        assert_eq!(shifter_args(dog, &root), ["--car-gearbox", "dog"]);
        assert_eq!(shifter_args(SEQUENTIAL, Path::new("")), ["--car-gearbox", "sequential"]);
        std::fs::write(dir.join("Shifter_Error.wav.sample"), []).unwrap();
        let grind = dir.join("Shifter_Error.wav.sample").display().to_string();
        assert_eq!(shifter_args(dog, &root), ["--car-gearbox".to_owned(), "dog".into(), "--grind-sound".into(), grind]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The soft tyre where the road and the start are cool, the medium or hard where they are hot; what the standalone is
    /// told follows the start, never under the air's.
    #[test]
    fn the_soft_tyre_and_the_flags_follow_the_temperatures() {
        let picks = [(60, 33), (60, 54), (60, 15), (35, 47), (0, 15)].map(|(start, road)| soft_grips(start, road));
        assert_eq!(picks, [false, false, true, true, true]);
        // Medium to soft and hard to soft on a cool dry road only; damp, wet and snow tyres stay.
        assert_eq!([0, 1, 2, 3, 4, 5, 6].map(|tyre| tyre_by_temperature(tyre, 35, 33)), [1, 1, 2, 4, 4, 5, 6]);
        assert_eq!([0, 3].map(|tyre| tyre_by_temperature(tyre, 35, 55)), [0, 3]);
        let args = |air, start| temperature_args(Some([air, air + 12]), start).join(" ");
        assert_eq!(args(14, TyreStart::Cold), "--air-temp 14 --road-temp 26 --tyre-temp 14");
        assert_eq!(args(14, TyreStart::Heated), "--air-temp 14 --road-temp 26 --tyre-temp 35");
        assert_eq!(args(14, TyreStart::Preheated), "--air-temp 14 --road-temp 26 --tyre-temp 60");
        assert_eq!(args(38, TyreStart::Heated), "--air-temp 38 --road-temp 50 --tyre-temp 38");
        assert!(temperature_args(None, TyreStart::Heated).is_empty());
    }

    /// The Time of day reaches a quick race's viewer (which gives the start board its clock), and not a championship stage (`launch_args`,
    /// for a plain championship stage), which keeps the stage's own light and the season's start clock.
    #[test]
    fn the_time_of_day_is_the_quick_races_only() {
        let text = "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\nclouds = partly\nstart_time = night\n";
        let Some((here, mut form)) = real_form("command-clock", text, false) else { return };
        let quick = launch(&mut form);
        assert_eq!(value(&quick, "--sun").as_deref(), Some("night"));
        assert!(!quick.iter().any(|a| a == "--clock" || a == "--start-time"), "{quick:?}");
        let (stage, weather) = form.selection().unwrap();
        let stage_args = vec!["--championship".to_owned(), "rookie".to_owned()];
        let rally = form.launch_args(stage, form.options, weather, stage_args, Vec::new()).unwrap();
        assert!(!rally.iter().any(|a| a == "--sun" || a == "--clock" || a == "--start-time"), "{rally:?}");
        std::fs::remove_dir_all(&here).unwrap();
    }

    /// The physical physics reaches `rbr-standalone` (after `--live`) in a quick race, a championship stage
    /// and a school lesson; NGP's, the default, adds nothing.
    #[test]
    fn the_physics_reaches_the_stepping_process() {
        // The car's group and year go with the model where the catalog has them: an RSF car both, an added car its
        // group, an archive car neither.
        let rsf = Car { group: Some("Rally 2".into()), year: Some(2019), ..Car::default() };
        let added = Car { group: Some("Group A8".into()), added: true, ..Car::default() };
        assert!(PhysicsProfile::Ngp.args(&rsf).is_empty());
        let realistic = ["--physics", "physical"];
        let with = |extra: &[&str]| realistic.iter().chain(extra).map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(PhysicsProfile::Physical.args(&rsf), with(&["--car-group", "Rally 2", "--car-year", "2019"]));
        assert_eq!(PhysicsProfile::Physical.args(&added), with(&["--car-group", "Group A8"]));
        assert_eq!(PhysicsProfile::Physical.args(&Car::default()), with(&[]));
        let (Some(data), Some(patch), Some(_)) = (env("RBR_DATA"), env("RBR_PATCH"), env("RBR_RSF")) else {
            return;
        };
        let here = crate::test_dir("command-physics");
        // `rerbr --physics` drives over the saved choice for the session; the saved choice stays.
        let physical = Some(PhysicsProfile::Physical);
        // An older file's `tyre_tuning` is not read: no drive is tuned.
        let tuned = "physics = ngp\ntyre_tuning = gravel=0.9,response=1.5\n";
        for (line, session, wanted) in [
            ("", None, None),
            ("physics = ngp\n", None, None),
            ("physics = physical\n", None, Some("physical")),
            ("physics = physical\n", Some(PhysicsProfile::Ngp), None),
            ("physics = ngp\n", Some(PhysicsProfile::Physical), Some("physical")),
            // A saved choice naming a retired profile selects the physical car.
            ("physics = experimental\n", None, Some("physical")),
            ("physics = experimental\ntyre_tuning = gravel=0.9\n", None, Some("physical")),
            ("physics = experimental-brush\n", None, Some("physical")),
            ("physics = experimental-path-full\n", None, Some("physical")),
            ("physics = ngp-path\n", None, Some("physical")),
            (tuned, physical, Some("physical")),
            ("physics = experimental-path\n", None, Some("physical")),
            ("physics = ngp\nforce_path = on\n", None, None),
        ] {
            let text = format!("[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\nghost = best\n{line}");
            let start = Start {
                physics: session,
                ..start(here.join(SETTINGS_FILE), Some(PathBuf::from(&data)), Some(PathBuf::from(&patch)))
            };
            let mut form = load(&start, Settings::parse(&text)).unwrap();
            form.read_only = true;
            assert_eq!(
                form.physics == PhysicsProfile::Ngp,
                line.is_empty() || line.starts_with("physics = ngp\n"),
                "{text}"
            );
            assert_eq!(form.drive_physics() == PhysicsProfile::Ngp, wanted.is_none(), "{text}");
            let quick = form.start_args(&mut CrtRand::srand(1234)).unwrap();
            // Every physics races and keeps its own best ghost (`--best-ghost`), under its line (a patch keeps it).
            let at = quick.iter().position(|a| a == "--best-ghost").expect(&text);
            let id = form.drive_physics().id().line().text();
            assert!(quick[at + 1].contains(&format!("ghosts/{id}/")), "{text}: {quick:?}");
            let (stage, weather) = form.selection().unwrap();
            let stage_args = vec!["--championship".to_owned(), "rookie".to_owned()];
            let rally = form.launch_args(stage, form.options, weather, stage_args, Vec::new()).unwrap();
            let school = form.school_args(Lesson::new(0).unwrap()).unwrap();
            let picked = form.car().cloned().unwrap();
            assert!(picked.group.is_some() && picked.year.is_some(), "{picked:?}");
            let (group, year) = match wanted {
                Some(_) => (picked.group.clone(), picked.year.map(|y| y.to_string())),
                None => (None, None),
            };
            for args in [&quick, &rally, &school] {
                let live = args.iter().position(|a| a == "--live").unwrap();
                assert_eq!(value(&args[live..], "--physics").as_deref(), wanted, "{text}: {args:?}");
                assert_eq!(value(&args[live..], "--car-group"), group, "{text}: {args:?}");
                assert_eq!(value(&args[live..], "--car-year"), year, "{text}: {args:?}");
                assert!(!args[..live].contains(&"--physics".to_owned()), "{args:?}");
                assert!(!args.contains(&"--tyre-tuning".to_owned()), "{text}: {args:?}");
                // The calibrations are kept in the player's cache folder for every physics but NGP's own.
                let cache = value(&args[live..], "--engine-cache");
                assert_eq!(cache.is_some(), wanted.is_some(), "{text}: {args:?}");
                assert!(cache.is_none_or(|c| c.ends_with("cache/engine") || c.ends_with("cache\\engine")), "{args:?}");
            }
        }
        std::fs::remove_dir_all(&here).unwrap();
    }

    /// The force feedback from the tyres reaches `rbr-standalone` (after `--live`) with its trail and the surface's
    /// weight (that only with it); off, the command has none.
    #[test]
    fn the_tyres_force_reaches_the_standalone() {
        let text = "[launcher]\ncar = Mitsubishi Lancer Evo IX N4\nmap = 54\n";
        for (tyres, trail) in [(false, None), (true, Some("25".to_owned()))] {
            let Some((_, mut form)) = real_form("command-ffb-tyres", text, false) else { return };
            (form.ffb.tyres, form.ffb.surface) = (tyres, true);
            let args = launch(&mut form);
            let standalone = standalone_part(&args);
            assert_eq!(value(standalone, "--ffb-tyres"), trail, "{args:?}");
            assert_eq!(value(standalone, "--ffb-surface"), trail.as_ref().map(|_| "1".to_owned()), "{args:?}");
            assert_eq!(value(&args[..args.len() - standalone.len()], "--ffb-tyres"), None, "{args:?}");
        }
    }

    /// The physical car's preview builds a command `rbr-standalone --physics physical --live` takes: the profile, the
    /// player's aids, the Drive page's setup and the tyres' force (its trail when the switch is on, else the standalone's; a
    /// line at the wheel either way), without the road's texture, with the saves, the profile, the replay, the ghosts and the UDP telemetry as every physics, without what it refuses (the
    /// force trials); a retail slot car drives on it with NGP's archive, which holds its physics folder.
    #[test]
    fn the_physical_car_starts_with_a_command_the_standalone_takes() {
        let rsf = Car { group: Some("Rally 2".into()), year: Some(2019), ..Car::default() };
        let args = ["--physics", "physical", "--car-group", "Rally 2", "--car-year", "2019"];
        assert_eq!(PhysicsProfile::Physical.args(&rsf), args.map(String::from));
        // It keeps its own seasons, under its own line; NGP's seasons are NGP's.
        assert!(PhysicsProfile::Physical.keeps_championship());
        assert_eq!(PhysicsProfile::Physical.season_physics().text(), "physical@0.1.0");
        assert_eq!(PhysicsProfile::Ngp.season_physics(), rbr_season::event::ngp_physics());
        let pack = Car { physics: catalog::Physics::Pack("/p".into()), ..Car::default() };
        let archive = Car { physics: catalog::Physics::Archive, ..Car::default() };
        // Every mode (a quick rally, a circuit, the school, a championship) drives the pack car and the retail slot car;
        // the physical car reads NGP's archive for the slot car only, where its physics folder is.
        for profile in [PhysicsProfile::Physical, PhysicsProfile::Ngp] {
            assert_eq!(profile.refusal(&pack), None);
            assert_eq!(profile.refusal(&archive), None);
            assert!(profile.reads_ngp_archive(&archive));
        }
        assert!(!PhysicsProfile::Physical.reads_ngp_archive(&pack));
        assert!(PhysicsProfile::Ngp.reads_ngp_archive(&pack));
        // A spec car with no NGP data drives on the physical car only: every other profile says so before the start.
        let bare = Car { physics: catalog::Physics::Spec("/v/car.json".into()), no_ngp: true, ..Car::default() };
        assert_eq!(PhysicsProfile::Physical.refusal(&bare), None);
        for profile in PhysicsProfile::ALL.iter().filter(|p| **p != PhysicsProfile::Physical) {
            assert!(profile.refusal(&bare).is_some_and(|r| r.contains("no NGP data")), "{profile:?}");
            assert_eq!(profile.refusal(&Car { no_ngp: false, ..bare.clone() }), None);
        }

        // Retail stage 54 in the Fiesta Rally2 pack, every refused option asked for in the settings.
        let text =
            "[launcher]\ncar = Ford Fiesta Rally2\nmap = 54\nghost = best\nauto_gears = on\nphysics = physical\n\
             [ffb]\ntyres = 1\nsurface = 1\n[telemetry]\nudp = 127.0.0.1:6776\nsimhub = 127.0.0.1:6778\n";
        for tyres in [true, false] {
            let Some((here, mut form)) = real_form("command-physical", text, false) else { return };
            assert_eq!(form.car().map(|c| c.name.as_str()), Some("Ford Fiesta Rally2"));
            form.ffb.tyres = tyres;
            form.options.damage = if tyres { DamageLevel::Safe } else { DamageLevel::Off };
            let args = launch(&mut form);
            let standalone = standalone_part(&args);
            let viewer = &args[..args.len() - standalone.len()];
            assert_eq!(value(standalone, "--physics").as_deref(), Some("physical"), "{args:?}");
            // It boots the stage alone: no NGP archive (and no NGP.dll, which the form here has none of).
            assert!(!standalone.contains(&"--ngp-physics".to_owned()), "{args:?}");
            // The damage level the player chose reaches the physical car, whose damage rules run at it (the end page and
            // the HUD follow; the service park and `--damage-in` are the championship's, which it refuses).
            let level = if tyres { "safe" } else { "off" };
            assert_eq!(value(standalone, "--damage").as_deref(), Some(level), "{args:?}");
            // The player's automatic gears reach the physical car, whose aids act in front of it.
            assert_eq!(value(standalone, "--auto-gears").as_deref(), Some("on"), "{args:?}");
            assert_eq!(value(standalone, "--ffb-tyres"), tyres.then(|| TYRES_TRAIL_MM.to_owned()), "{args:?}");
            assert_eq!(value(standalone, "--ffb-surface"), None, "{args:?}");
            // The air is the stage's unless it is chosen, the road follows the sun over it, and the tyres start at 35 °C
            // unless the Drive page says else.
            let number = |args: &[String], flag| value(standalone_part(args), flag).unwrap().parse::<i32>().unwrap();
            let temps = |args: &[String]| ["--air-temp", "--road-temp", "--tyre-temp"].map(|flag| number(args, flag));
            let [air, road, start] = temps(&args);
            assert!(road >= air && start == 35, "{args:?}");
            (form.air, form.tyre_start) = (Some(-5), TyreStart::Cold);
            assert_eq!(temps(&launch(&mut form)), [-5, road - air - 5, -5]);
            (form.air, form.tyre_start) = (None, TyreStart::default());
            assert!(value(standalone, "--car-pack").is_some_and(|p| p.contains("Ford_Fiesta_Rally2_ngp7")));
            // The UDP telemetry reaches it (the packet is filled from its own state).
            assert_eq!(value(standalone, "--telemetry-udp").as_deref(), Some("127.0.0.1:6776"), "{args:?}");
            assert_eq!(value(standalone, "--simhub").as_deref(), Some("127.0.0.1:6778"), "{args:?}");
            for refused in ["--tyre-tuning", "--aero", "--laps", "--school", "--championship"] {
                assert!(!standalone.contains(&refused.to_owned()), "{refused}: {args:?}");
            }
            // The saves, the replay and the ghosts are kept under the physical car's own physics id.
            for kept in ["--saves", "--profile"] {
                assert!(standalone.contains(&kept.to_owned()), "{kept}: {args:?}");
            }
            for kept in ["--save-replay", "--best-ghost"] {
                assert!(viewer.contains(&kept.to_owned()), "{kept}: {args:?}");
            }
            let at = viewer.iter().position(|a| a == "--best-ghost").unwrap();
            assert!(viewer[at + 1].contains("ghosts/physical@0.1.0/"), "{args:?}");
            // The default setup sends none; an edited one (`current_file`'s) goes to `--setup` as it does for NGP's car.
            assert!(!standalone.contains(&"--setup".to_owned()), "{args:?}");
            form.setup.physical_step("corners.LF.spring_rate", 1).unwrap();
            let file = form.setup.current_file(&here).unwrap().expect("an edited setup has a file");
            // The physical car's setup is the spec's own JSON.
            assert_eq!(file, here.join("setup-current.json"));
            assert!(rbr_car_spec::car::Setup::from_json(&std::fs::read_to_string(&file).unwrap()).is_ok());
            let (stage, weather, _) = form.selection_from(&mut CrtRand::srand(1234)).unwrap();
            let car = form.car().cloned().unwrap();
            let tyre = form.tyre_id(&weather).ok();
            let launch = LaunchCar { car, tyre, setup: Some(file.clone()), school: None };
            let args = form.launch_with(stage, launch, form.options, weather, Vec::new(), Vec::new()).unwrap();
            let sent = value(standalone_part(&args), "--setup");
            assert_eq!(sent.as_deref(), file.to_str(), "{args:?}");
            assert_eq!(value(standalone_part(&args), "--physics").as_deref(), Some("physical"));
            // A snow stage starts too.
            form.map = form.catalog.maps.iter().position(|m| m.surface() == 2).unwrap();
            assert!(form.start_args(&mut CrtRand::srand(1234)).is_some(), "{}", form.status);
            // A school lesson starts in the same pack car: its own `--school`, the physical profile, the pack's car, and
            // none of the lesson's refused flags (the lesson's car-5 setup is NGP's, so the car keeps its own).
            let args = form.school_args(rbr_school::Lesson::new(2).unwrap()).unwrap();
            let standalone = standalone_part(&args);
            assert_eq!(value(standalone, "--school").as_deref(), Some("2"), "{args:?}");
            assert_eq!(args.iter().filter(|a| *a == "--school").count(), 1, "{args:?}");
            assert_eq!(value(standalone, "--physics").as_deref(), Some("physical"), "{args:?}");
            assert!(value(standalone, "--car-pack").is_some_and(|p| p.contains("Ford_Fiesta_Rally2_ngp7")), "{args:?}");
            assert!(!standalone.contains(&"--setup".to_owned()), "{args:?}");
            // A championship stage starts in the same pack car with the rally's flags and the edited setup, as the spec's
            // JSON (the stage's surface picks the setup; no `--setup` is the car's default for it).
            let (stage, weather) = form.selection().unwrap();
            let rally: Vec<String> =
                ["--championship", "rookie", "--damage-in", "D", "--damage-out", "O", "--result-out", "R"]
                    .map(String::from)
                    .to_vec();
            let args = form.launch_args(stage, form.options, weather, rally, Vec::new()).unwrap();
            let standalone = standalone_part(&args);
            assert_eq!(value(standalone, "--physics").as_deref(), Some("physical"), "{args:?}");
            for (flag, want) in [("--championship", "rookie"), ("--damage-in", "D"), ("--result-out", "R")] {
                assert_eq!(value(standalone, flag).as_deref(), Some(want), "{args:?}");
            }
            assert!(value(standalone, "--car-pack").is_some_and(|p| p.contains("Ford_Fiesta_Rally2_ngp7")), "{args:?}");
            // The setup is per surface: the tarmac edit does not reach this snow stage (the car's snow default is sent as none),
            // an edit on the snow page does.
            assert!(!standalone.contains(&"--setup".to_owned()), "{args:?}");
            form.setup.physical_step("corners.LF.spring_rate", 1).unwrap();
            let (stage, weather) = form.selection().unwrap();
            let rally = vec!["--championship".to_owned(), "rookie".to_owned()];
            let args = form.launch_args(stage, form.options, weather, rally, Vec::new()).unwrap();
            assert!(
                value(standalone_part(&args), "--setup").is_some_and(|p| p.ends_with("setup-current.json")),
                "{args:?}"
            );
            std::fs::remove_dir_all(&here).unwrap();
        }
    }

    /// The Classic tyres, picked for a car, are a profile of their own to `rbr-standalone`, with its own ghosts; Pro and
    /// Classic have their own kinds. Another car stays on Pro. The school drives the Pro tyres, and a season under way the ones it started on.
    #[test]
    fn the_tyre_set_picks_the_profile_but_not_the_school_s_or_a_season_s() {
        use crate::championship_page::fixture;
        use crate::pages::Page;
        let text = "[launcher]\ncar = Ford Fiesta Rally2\nmap = 54\nghost = best\nphysics = physical\ntyre = 1\n";
        for (set, profile, kind) in [(TyreSet::Pro, "physical", "1"), (TyreSet::Classic, "physical-classic", "0")] {
            let Some((here, mut form)) = real_form("command-tyre-set", text, false) else { return };
            assert_eq!(form.drive_physics(), PhysicsProfile::Physical, "Pro until another is picked");
            let car = form.car().unwrap().clone();
            form.car_tyres.pick(&car, set);
            // Kept in the settings file, for that car only.
            form.read_only = false;
            assert!(form.save());
            form.read_only = true;
            assert_eq!(read_settings(&form.paths.settings).car_tyres.of(&car), set);
            let picked = form.car;
            form.car = usize::from(picked == 0);
            assert_eq!(form.drive_physics(), PhysicsProfile::Physical, "another car");
            form.car = picked;
            let args = launch(&mut form);
            let standalone = standalone_part(&args);
            assert_eq!(value(standalone, "--physics").as_deref(), Some(profile), "{args:?}");
            assert_eq!(value(standalone, "--tyre").as_deref(), Some(kind), "{args:?}");
            let ghosts = format!("ghosts/{profile}@0.1.0/");
            assert!(args.iter().any(|a| a.contains(&ghosts)), "{args:?}");
            form.page = Page::School;
            assert_eq!(form.drive_physics(), PhysicsProfile::Physical);
            form.page = Page::Championship;
            assert_eq!(form.drive_physics().name(), profile, "a new season's");
            for season in [PhysicsProfile::Physical, PhysicsProfile::PhysicalClassic] {
                let mut event = fixture::fixture_event();
                event.physics = season.season_physics();
                form.championship.screenshot_event(event);
                assert_eq!(form.drive_physics(), season);
                let args = launch(&mut form);
                assert_eq!(value(standalone_part(&args), "--physics").as_deref(), Some(season.name()), "{args:?}");
            }
            std::fs::remove_dir_all(&here).unwrap();
        }
    }

    /// A stage of a season started on another physics line does not start, and says why: the season keeps its line (a
    /// season of NGP's on the physical car, and the physical car's on NGP's).
    #[test]
    fn a_season_of_another_physics_line_does_not_start_a_stage() {
        use crate::championship_page::{fixture, launch, StageStart};
        let stage = || StageStart {
            map: 54,
            conditions: rbr_season::event::Conditions::Dry,
            clock: 12.0,
            tyre: 4,
            setup: rbr_gameplay::setup::SeasonSetup::Current,
            damage: rbr_season::config::Damage::Off,
            args: vec!["--championship".to_owned(), "rookie".to_owned()],
        };
        for (drive, season) in
            [(PhysicsProfile::Physical, PhysicsProfile::Ngp), (PhysicsProfile::Ngp, PhysicsProfile::Physical)]
        {
            let text = format!("[launcher]\ncar = Ford Fiesta Rally2\nmap = 54\nphysics = {}\n", drive.name());
            let Some((here, mut form)) = real_form("command-season-line", &text, false) else { return };
            assert_eq!(form.drive_physics(), drive);
            let mut event = fixture::fixture_event();
            event.physics = season.season_physics();
            form.championship.screenshot_event(event);
            form.start_championship_stage(stage());
            assert_eq!(form.status, launch::other_line(&season.season_physics(), &drive.season_physics()));
            assert!(form.child.is_none());
            std::fs::remove_dir_all(&here).unwrap();
        }
    }

    #[test]
    fn the_viewer_command_follows_the_saved_settings() {
        let (Some(data), Some(patch), Some(ngp), Some(rsf)) =
            (env("RBR_DATA"), env("RBR_PATCH"), env("RBR_NGP_PHYSICS"), env("RBR_RSF"))
        else {
            return;
        };
        let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/commands.txt");
        let mut cases = Vec::new();
        let race: Command = |form| form.start_args(&mut CrtRand::srand(1234));
        let races = COMMAND_CASES.map(|(name, text)| (name, text, race));
        for (n, (name, text, command)) in races.into_iter().chain(OTHER_COMMANDS).enumerate() {
            let text = text.replace("{ngp}", &ngp).replace("{rsf}", &rsf);
            let here = crate::test_dir(&format!("command-case-{n}"));
            let settings = here.join(SETTINGS_FILE);
            std::fs::write(&settings, &text).unwrap();
            let start = start(settings.clone(), Some(PathBuf::from(&data)), Some(PathBuf::from(&patch)));
            let mut form = load(&start, Settings::parse(&text)).unwrap();
            form.read_only = true;
            let args = command(&mut form).unwrap_or_else(|| panic!("{name}: {}", form.status));
            let env: Vec<String> = form.child_env().iter().map(|(k, v)| format!("{k}={}", v.display())).collect();
            let lines = env.into_iter().chain(args);
            let mut case: String = lines.map(|line| line + "\n").collect();
            if let Some(dll) = form.ngp_dll.resolved(&form.data, &form.game_root()) {
                case = case.replace(&dll.display().to_string(), "<ngp-dll>");
            }
            case = case.replace(&here.display().to_string(), "<here>");
            for (path, tag) in [(&data, "<data>"), (&patch, "<patch>"), (&ngp, "<ngp>"), (&rsf, "<rsf>")] {
                case = case.replace(path.as_str(), tag);
            }
            // What the install ships: a pack is its folder or its zip, the grind sound a `.wav` or a `.wav.sample`.
            case = case.replace(".zip\n", "\n").replace(".wav.sample", ".wav");
            // The replay's name carries the start's nanoseconds: keep the stage, drop the time.
            if let Some(at) = case.find("--save-replay\n") {
                let start = at + "--save-replay\n".len();
                let end = start + case[start..].find('\n').unwrap_or(case[start..].len());
                let stamp =
                    "replays/".len() + case[start..end].find("replays/").expect("a replay in the player's replays");
                let dash = case[start + stamp..end].find('-').expect("seconds, then the stage");
                case.replace_range(start + stamp..start + stamp + dash, "<time>");
            }
            // The golden is Linux's and Windows': macOS presents with vsync by default.
            if cfg!(target_os = "macos") {
                case = case.replace("--present\nfifo\n", "--present\nmailbox\n");
            }
            cases.push((name, case));
            let _ = std::fs::remove_dir_all(&here);
        }
        if std::env::var_os("RBR_LAUNCHER_BLESS").is_some() {
            let text: String = cases.iter().map(|(name, case)| format!("== {name}\n{case}")).collect();
            std::fs::write(&golden, text).unwrap();
            return;
        }
        let expected = std::fs::read_to_string(&golden).unwrap();
        let expected: Vec<(&str, &str)> =
            expected.split("== ").skip(1).filter_map(|block| block.split_once('\n')).collect();
        for (name, case) in &cases {
            let found = expected.iter().find(|(n, _)| n == name).map(|(_, c)| *c);
            assert_eq!(found, Some(case.as_str()), "{name}");
        }
    }

    /// The installed voice and Tanner notes reach the viewer; choosing another voice or disabling calls changes
    /// the mod's arguments, not the stepping process's.
    #[test]
    fn the_builtin_codriver_is_the_default_on_tanner() {
        let (Some(data), Some(patch), Some(ngp), Some(rsf)) =
            (env_path("RBR_DATA"), env_path("RBR_PATCH"), env_path("RBR_NGP_PHYSICS"), env_path("RBR_RSF"))
        else {
            return;
        };
        let Some(mods) = CodriverMods::scan(&rsf.to_string_lossy()) else { return };
        let Some(voice) = mods.voice(None) else { return };
        let here = crate::test_dir("command-tanner-codriver");
        let start = start(here.join(SETTINGS_FILE), Some(data), Some(patch));
        let settings =
            Settings { map: Some(54), ngp_physics: Some(ngp.to_string_lossy().into_owned()), ..Settings::default() };
        let mut form = load(&start, settings).unwrap();
        form.read_only = true;
        // Fresh settings: the built-in pack installs and drives, retail install or not.
        assert_eq!(form.codriver_pack.as_deref(), Some(crate::codriver_packs::BUILTIN_PACK));
        let installed = here.join(crate::codriver_packs::VOICES_DIR).join(crate::codriver_packs::BUILTIN_PACK);
        assert!(installed.join("PaceNote.ini").is_file());
        let defaults = launch(&mut form);
        assert_eq!(value(&defaults, "--codriver-mod"), Some(installed.display().to_string()));
        assert_eq!(value(&defaults, "--codriver-voice"), Some(crate::codriver_packs::builtin::VOICE.to_owned()));
        // The notes are picked by themselves: the set covering the most stages (LuppisV3 in an RSF install).
        let notes = form.resolve_notes(&["Tanner"]);
        assert_eq!(value(&defaults, "--pacenotes"), notes.map(|p| p.file.display().to_string()));
        let stepping = defaults[defaults.iter().position(|a| a == "--live").unwrap()..].to_vec();

        // An explicitly chosen voice of the install's plugin drives it.
        form.codriver_pack = None;
        form.codriver_voice = Some(voice.clone());
        form.reselect_codriver();
        let retail = launch(&mut form);
        assert_eq!(value(&retail, "--codriver-mod"), Some(mods.dir.display().to_string()));
        assert_eq!(value(&retail, "--codriver-voice"), Some(voice.clone()));

        form.codriver_voice = Some(voice.clone());
        form.codriver_style = "Numeric.ini".into();
        form.note_sources.clear();
        let custom = launch(&mut form);
        assert_eq!(value(&custom, "--codriver-voice"), Some(voice));
        assert_eq!(value(&custom, "--codriver-style").as_deref(), Some("Numeric.ini"));
        assert_eq!(value(&custom, "--codriver-ranges").as_deref(), Some("Rbr.ini"));
        assert!(value(&custom, "--pacenotes").is_none());
        assert_eq!(&custom[custom.iter().position(|a| a == "--live").unwrap()..], stepping);

        form.codriver_voice = None;
        form.codriver = false;
        let muted = launch(&mut form);
        assert!(muted.iter().any(|a| a == "--no-codriver"));
        assert!(value(&muted, "--codriver-mod").is_none());
        std::fs::remove_dir_all(here).unwrap();
    }

    /// Without a chosen pack, a locally owned voice pack and Tanner notes reach the viewer on the same flags;
    /// the imported choices persist in the settings and work after the sources are removed. The stepping
    /// process's arguments never change.
    #[test]
    fn local_codriver_packs_drive_without_rsf() {
        use crate::codriver_packs;
        use rbr_formats::pacenote::codriver;
        let (Some(data), Some(patch), Some(ngp)) =
            (env_path("RBR_DATA"), env_path("RBR_PATCH"), env_path("RBR_NGP_PHYSICS"))
        else {
            return;
        };
        let root = crate::test_dir("command-local-codriver");
        let write = |path: PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
        };
        // A voice download: an extracted folder with a wrapper directory.
        let download = root.join("download").join("wrapper");
        write(download.join("PaceNote.ini"), "[SETTINGS]\nsounds=english/steve\n");
        write(download.join("config/pacenotes/Rbr.ini"), "[PACKAGE::RBR]\nfile=calls.ini\n");
        write(download.join("config/pacenotes/calls.ini"), "[PACENOTE::ONE_LEFT]\nid=0\nSounds=1\nSnd0=one_left.ogg\n");
        write(download.join("config/ranges/Rbr.ini"), "[RANGE::50]\nSounds=1\nSnd0=50_1.ogg\n");
        write(download.join("sounds/english/steve/one_left.ogg"), "OggS fake");
        // A notes-only download: a MyPacenotes folder.
        let notes_src = root.join("notes-download");
        write(
            notes_src.join("Tanner/tanner.ini"),
            "[PACENOTES]\ncount = 1\n\n[P0]\ntype = 16\ndistance = 100.0\nflag = 0\n",
        );
        // The player's folder owns the copies; the chosen packs drive over the game folder's plugin.
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        codriver_packs::import_path(&home, &root.join("download")).unwrap();
        codriver_packs::import_path(&home, &notes_src).unwrap();
        let start = start(home.join(SETTINGS_FILE), Some(data), Some(patch));
        let settings = Settings {
            map: Some(54),
            ngp_physics: Some(ngp.to_string_lossy().into_owned()),
            codriver_pack: Some("download".into()),
            ..Settings::default()
        };
        // The choices persist: written and read back.
        let text = settings.to_text();
        assert!(text.contains("codriver_pack = download\n"), "{text}");
        assert_eq!(Settings::parse(&text).codriver_pack.as_deref(), Some("download"));
        let mut form = load(&start, settings).unwrap();
        form.read_only = true;
        assert!(form.codriver_mods.is_some());
        // Only the owned packs: an installed MyPacenotes would out-cover them (LuppisV3).
        form.note_sources =
            form.owned_notes.iter().map(|p| codriver_packs::NoteSource::read(&p.dir, Some(&p.name))).collect();
        let args = launch(&mut form);
        let pack = home.join(codriver_packs::VOICES_DIR).join("download");
        assert_eq!(value(&args, "--codriver-mod"), Some(pack.display().to_string()));
        assert_eq!(value(&args, "--codriver-voice").as_deref(), Some("english/steve"));
        let notes = home.join(codriver_packs::NOTES_DIR).join("notes-download/Tanner/tanner.ini");
        assert_eq!(value(&args, "--pacenotes"), Some(notes.display().to_string()));
        assert!(value(&args, "--pacenotes").is_some());
        let stepping = args[args.iter().position(|a| a == "--live").unwrap()..].to_vec();
        assert!(!stepping.iter().any(|a| a == "--codriver-mod" || a == "--pacenotes"));
        // Imported choices work after the sources are removed.
        std::fs::remove_dir_all(root.join("download")).unwrap();
        std::fs::remove_dir_all(&notes_src).unwrap();
        form.rescan_codrivers();
        assert!(codriver::load(&pack, "Rbr.ini", "Rbr.ini").unwrap().notes.contains_key(&0));
        let again = launch(&mut form);
        assert_eq!(value(&again, "--codriver-mod"), Some(pack.display().to_string()));
        assert_eq!(&again[again.iter().position(|a| a == "--live").unwrap()..], stepping);
        // Mute keeps working with local packs chosen.
        form.codriver = false;
        let muted = launch(&mut form);
        assert!(muted.iter().any(|a| a == "--no-codriver"));
        assert!(value(&muted, "--codriver-mod").is_none());
        // Switching packs normalizes stale choices: the old voice and style do not travel along.
        let second = root.join("second");
        write(second.join("config/pacenotes/Voice.ini"), "[PACKAGE::V]\nfile=z-calls.ini\n");
        write(second.join("config/pacenotes/z-calls.ini"), "[PACENOTE::ONE_LEFT]\nid=0\nSounds=1\nSnd0=one_left.ogg\n");
        write(second.join("config/ranges/Voice.ini"), "[RANGE::50]\nSounds=1\nSnd0=50_1.ogg\n");
        write(second.join("sounds/other/ann/one_left.ogg"), "OggS fake");
        codriver_packs::import_path(&home, &second).unwrap();
        form.codriver = true;
        form.codriver_voice = Some("english/steve".into());
        form.codriver_style = "Rbr.ini".into();
        form.codriver_pack = Some("second".into());
        form.rescan_codrivers();
        form.normalize_codriver();
        assert_eq!(form.codriver_voice, None);
        assert_eq!(form.codriver_style, "Voice.ini");
        // The pack without a PaceNote.ini speaks its discovered voice, and the normalized choices save.
        let switched = launch(&mut form);
        assert_eq!(value(&switched, "--codriver-voice").as_deref(), Some("other/ann"));
        assert_eq!(value(&switched, "--codriver-ranges").as_deref(), Some("Voice.ini"));
        form.read_only = false;
        assert!(form.save());
        let saved = std::fs::read_to_string(home.join(SETTINGS_FILE)).unwrap();
        assert!(saved.contains("codriver_pack = second\n"), "{saved}");
        assert!(!saved.contains("codriver_voice"), "{saved}");
        assert!(saved.contains("codriver_style = Voice.ini\n"), "{saved}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_stick_s_speed_fade_reaches_the_steering_flag() {
        let Some((here, mut form)) = real_form(
            "command-stick-fade",
            "[steering]\nstick_fade = 55\nstick_fade_speed = 180\nstick_slip_angle = 25\n",
            false,
        ) else {
            return;
        };
        let args = launch(&mut form);
        assert_eq!(value(&args, "--stick-steering").as_deref(), Some("6.67,10,100,55,50,25"));
        std::fs::remove_dir_all(here).unwrap();
    }

    // A live end-to-end test of a built event through the launcher's turns (the old two-stage 1.02 season test's
    // successor) is still to write: it needs the events' stage launch (`Form::start_championship_stage`) and `Event` wired
    // for the service and bulletins.
}
