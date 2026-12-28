//! The command line (`--help`'s [`USAGE`]).

use glam::Vec3;
use rbr_formats::car_pack;
use rbr_input::bindings::Bindings;
use rbr_input::ffb;
use rbr_input::nav::Nav;
use rbr_input::shifter::CarBox;
use rbr_recording::realtime::{force_parts, FORCE_PARTS};
use rbr_render::atmosphere::{Clouds, Fog, Rain};
use rbr_render::camera::FreeFly;
use rbr_render::coords;
use rbr_render::damage::{self, Zones};
use rbr_render::ghost;
use rbr_render::glass;
use rbr_render::hud::layout::{Layout, SCALES};
use rbr_render::hud::model::STACK_MAX;
use rbr_render::hud::pace::{CardMode, PaceCard, CARD_SCALES};
use rbr_render::hud::Parts;
use rbr_render::mirrors::Rate;
use rbr_render::playback::CHASE_FOV_DEGREES;
use rbr_render::present::Present;
use rbr_render::relight;
use rbr_render::renderer::{AntiAliasing, CockpitLighting, DebugView, Detail, Enhance, ReflectionScale, Reflections};
use rbr_render::stage::{Selection, Sky, Wear, Weather};
use rbr_render::triple::{Curved, Rig, Screens};
use rbr_render::views::CarView;
use rbr_sound::mixer::Listening;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Args {
    pub stage: Option<String>,
    /// A stage folder's latitude and longitude when it states them, country code, name and whether it is a snow
    /// stage, where the clock places it (`relight::site`).
    pub stage_place: (Option<(f32, f32)>, Option<String>, String, bool),
    pub car: Option<String>,
    /// `--rsf-car`: an RSF car in slot 5, read in place (`rbr_formats::rsf::select`).
    pub rsf_car: Option<String>,
    /// `--car-year`, or the `--rsf-car`'s year from RSF's car data: headlamp type, `Car::set_lights`).
    pub car_year: Option<u32>,
    /// The `--car-spec`'s lamps, where it states them (`Car::set_lights`, `Stage::backlight`).
    pub car_lights: rbr_render::lights::CarLights,
    /// `--tyre N`: the fitted tyre (the game's 0 to 6), which picks the car's wheel set and its tyres' tread
    /// (`scene::fitted`); without it the `--live` command's `--tyre`.
    pub tyre: Option<u32>,
    /// `--tyres ours|model`: the car's rubber, ours made for the fitted tyre (`rbr_render::car::tyre`, the default)
    /// or the model's own.
    pub tyres_ours: bool,
    /// A pack car in slot 5, read in place ([`car_pack::Flags`]). The launcher resolves every pack car to these;
    /// `--rsf-car` stays as the developer entry for an RSF install.
    pub pack_car: car_pack::Flags,
    pub drive: Option<PathBuf>,
    pub at: Option<u32>,
    /// `--at-periods N`: payload periods (7 ms) each `--at` frame of a live screenshot stands for (default 1).
    pub at_periods: u32,
    /// `--at-drive`: the recording whose controls the `--at` payloads send, each the control of the step it feeds.
    pub at_drive: Option<PathBuf>,
    pub live: Option<Vec<String>>,
    pub bindings: Bindings,
    /// The wheel's force feedback in live mode (the `--bindings` file's `[ffb]` section).
    pub ffb: ffb::Options,
    /// The `--bindings` file, which also keeps each car's force-feedback sensitivities (`ffb::CarSensitivity`).
    pub bindings_file: Option<PathBuf>,
    pub screenshot: Option<PathBuf>,
    /// `--video FILE` renders a replay offline to a video file (the live command runs it with
    /// `--replay-pace free`, so it needs `--replay`); `--video-fps N` its frames per second. A path ending in
    /// `.webp` writes an animated WebP clip (no sound); `--video-span FROM,TO` encodes only the game seconds in
    /// `[FROM, TO]` (no sound either).
    pub video: Option<PathBuf>,
    pub video_fps: f32,
    /// `--video-span FROM,TO`: only the game seconds in `[FROM, TO]` are encoded (the render stops after TO).
    pub video_span: Option<(f32, f32)>,
    pub camera: Option<FreeFly>,
    /// `--edit FILE` (with `--serve`): the stage's edits in FILE, which the socket's `edit` command changes and saves
    /// (`crate::edit`).
    pub edit: Option<PathBuf>,
    /// `--serve SOCKET`: a Unix socket taking JSON-line commands (`crate::serve`); `--headless` without a window, `--watch`
    /// reloading the stage when its folder changes.
    pub serve: Option<PathBuf>,
    pub headless: bool,
    pub watch: bool,
    /// `--props-index FILE`: the props library's index, for the library models `shot` draws (with `--edit`).
    pub props_index: Option<PathBuf>,
    /// `--map-data DIR`: the track-maker stage's project folder for the `map` command's imagery (the orthophoto,
    /// the LiDAR backdrop and the OSM overlay); else the installed stage's `tm-build.json` `source` names it.
    pub map_data: Option<PathBuf>,
    /// `--flyby AHEAD,SIDE,HEIGHT`: the screenshot's camera stands that far ahead of the car, to its right and above it
    /// (m) at each frame, looking at the car.
    pub flyby: Option<[f32; 3]>,
    /// `--size`: the screenshot size, and the window's in pixels.
    pub size: Option<(u32, u32)>,
    /// `--resolution WxH`: the window's frame drawn at most this size, in the window's shape, and stretched over it
    /// (`rbr_render::stretch`); a single screen's only, none: the window's size.
    pub resolution: Option<(u32, u32)>,
    /// `--fov`: the horizontal field of view of the cameras but the chase (`--chase-fov`), radians.
    pub fov: f32,
    /// `--chase-fov`: the chase's horizontal field of view, radians (default [`CHASE_FOV_DEGREES`]).
    pub chase_fov: f32,
    /// `--cameras`: the file with the player's camera choices (`camera_prefs`).
    pub cameras: Option<PathBuf>,
    pub selection: Selection,
    /// `--view`: the camera view a drive starts in (else the one last chosen).
    pub view: Option<CarView>,
    /// `--damage`: the damage zones the car is dented for.
    pub damage: Option<Zones>,
    /// `--no-sound` and `--volume`: the live drive's sound, and its volume (linear, 1 = the game's).
    pub sound: bool,
    pub volume: f32,
    /// `--volumes E,C,F,T`: the player's group volumes (engine, co-driver, effects, tyres; linear, 1 each).
    pub volumes: rbr_sound::mixer::Volumes,
    /// `--spatial`: the car's sounds at their places on it, for speakers or headphones (experimental).
    pub spatial: Option<Listening>,
    /// `--cabin-sound on`: the car as a rally cabin sounds (`rbr_sound::cabin`, experimental).
    pub cabin_sound: bool,
    /// `--intercom on`: the co-driver speaks over the helmets' intercom (`rbr_sound::Player::set_intercom`).
    pub intercom: bool,
    /// `--no-codriver`: the pace notes off.
    pub codriver: bool,
    /// `--default-bank`: a pack car with an FMOD bank plays the generated default bank instead (a pack car
    /// without one always does), for A/B renders.
    pub default_bank: bool,
    /// `--codriver-mod`: the Pacenote plugin whose co-driver says the notes (`rbr_sound::custom_codriver`); without it
    /// the built-in pack.
    pub codriver_mod: Option<rbr_sound::custom_codriver::Choice>,
    /// `--crack`: damage events (code, functor index) that crack the windows.
    pub cracks: Vec<(u32, u32)>,
    /// `--textures`: a texture pack replacing stage and car textures.
    pub textures: Option<PathBuf>,
    /// `--upscale-textures DIR`: the car's and the stage's textures upscaled ([`rbr_render::upscale`]), DIR the
    /// upscaler's folder.
    pub upscale: Option<PathBuf>,
    /// `--cache DIR`: what the load works out and keeps between loads ([`rbr_render::foliage::use_cache`]).
    pub cache: Option<PathBuf>,
    /// `--enhance`: the renderer's options ([`Enhance::NAMES`]); `--mirrors` the cockpit's mirrors; `--reflection-rate`
    /// and `--reflection-res` how often the dynamic reflections update and at what resolution (by `--detail` when not
    /// given: high every 3rd frame at 50 %, ultra every frame at 100 %); `--anti-aliasing` the frame's anti-aliasing;
    /// `--reflections` the screen-space reflections; `--detail` the additions' detail; `--cockpit-lighting` the
    /// cockpit interior's light.
    pub enhance: Enhance,
    /// `--clock HH:MM`: the sun, its light and the ambient at that local solar time on the stage's rally
    /// (`relight::daylight`); the stage at night (`Atmosphere::night`) once the sun is 6 degrees down. Without it the
    /// stage starts at its bake's sun and hour (`relight::Clock::new`).
    pub clock: Option<f32>,
    /// `--sun WORD`: the sun where a moment of the day puts it (`relight::Moment`, best light and golden hour where the sun reaches the
    /// stage's road, `relight::Clock::best`); `--clock` over it.
    pub sun: Option<relight::Moment>,
    pub relight: bool,
    /// `--fog off|light|heavy`: our fog over the section's (`Atmosphere::fog`).
    pub fog: Option<Fog>,
    /// `--clouds clear|partly|light|heavy`: our cloud cover over the section's (`Atmosphere::clouds`).
    pub clouds: Option<Clouds>,
    /// `--ambient SHARE`: the sky's ambient light as a share of the sky tables' (`Atmosphere::ambient_share`), 0 to 2;
    /// the renderer's default is 0.5.
    pub ambient: Option<f32>,
    /// `--precipitation none|light|moderate|heavy`: our rain or snow over the section's (`Atmosphere::rain`), in the
    /// sky, the particles, the glass and the sound; without it the scene's rule (`scene::load`).
    pub precipitation: Option<Rain>,
    /// `--render-scale`: the share of the window's width and height the frame is drawn at (`Renderer::set_render_scale`).
    pub render_scale: f32,
    /// `--present`: how the window presents its frames; `--max-fps`: the drawn frames per second, at most.
    pub present: Present,
    pub max_fps: Option<f32>,
    /// `--pacing on|off`: frames start no faster than the GPU finishes them, for the input latency (`pacer`; on).
    pub pacing: bool,
    /// `--fullscreen`: the window fills its monitor, borderless (`--size` is then the size it leaves fullscreen at).
    pub fullscreen: bool,
    /// `--triple DIAGONAL,BEZEL,DISTANCE[,ANGLE]`: triple screens (`rbr_render::triple`), the window split in three (a
    /// spanned display) unless `--triple-monitors` names a window's monitor each: left, centre and right.
    /// `--curved DIAGONAL,RADIUS,DISTANCE`: a curved panel, drawn as one flat view warped onto its curve.
    /// `--screen-aspect W:H`: the physical aspect of one screen (the curved panel's whole image, or each triple
    /// screen), used wherever the screens' geometry needs it instead of the pixels' aspect.
    pub screens: Option<Screens>,
    pub screen_aspect: Option<f32>,
    pub triple_monitors: Option<[String; 3]>,
    /// `--hdr`: the window shows the highlights past the display's SDR white where it can (`hdr_output::choose`).
    pub hdr: bool,
    /// `--hdr-paper-white NITS`, `--hdr-peak NITS`: the light HDR10 and scRGB show the paper white and the brightest
    /// at, else the display's (Windows), else HDR10's reference (`hdr_output::Levels`).
    pub hdr_paper_white: Option<f32>,
    pub hdr_peak: Option<f32>,
    /// `--title`: what the loading screen names (the launcher's stage and car), else the stage's file name.
    pub title: Option<String>,
    /// `--no-particles` clears it.
    pub particles: bool,
    /// `--frames`: frames to time before the screenshot; `--profile`: per stage too.
    pub frames: u32,
    pub profile: bool,
    /// `--perf-log DIR`: the performance log's folder (`rbr_render::perf_log`).
    pub perf_log: Option<PathBuf>,
    /// `--sequence N` (with `--screenshot` and a drive): N frames, each one drive frame on, as `<stem>-NNN.png`.
    pub sequence: u32,
    /// `--sequence-step N`: drive frames between the sequence's frames (12 under NGP for 60 a second).
    pub sequence_step: isize,
    /// `--time`: the screenshot's time in seconds.
    pub time: f32,
    /// `--birdstrike`: every bird-strike item loads; `--rescue-at`: the step the rescue helicopter is called at.
    pub birdstrike: bool,
    pub rescue_at: Option<u32>,
    /// `--recovery-at`: a recovery's scene from this step on, for the car on its left (1) or right side, or stuck.
    pub recovery_at: Option<(u32, Option<f32>)>,
    /// `--seed`: the race start's seed of `rand()` and `LuaRandom`.
    pub seed: u32,
    /// `--quit-after S`: the window closes itself after S seconds, as on Escape (unattended runs); counted from the
    /// race's first go with `go+S`, from its end with `end+S`.
    pub quit_after: Option<(f32, QuitFrom)>,
    /// `--no-fences` clears it.
    pub fences: bool,
    /// The working dials of a community car with RBRHUD gauges (`rbr_render::dials`); `--no-dials` clears it. `--gauge-mode N`:
    /// the gauge mode they start in (1 on; the gauge mode key cycles it).
    pub dials: bool,
    pub gauge_mode: u32,
    /// `--hide-wheel`: the cockpit's steering wheel is not drawn.
    pub hide_wheel: bool,
    /// `--light-pod`: when the car wears its lamp pod and extra lamps.
    pub light_pod: rbr_render::car::LightPod,
    /// `--chart camera|up`: a colour chart in the view, facing the eye or lying flat (`rbr_render::grade_chart`).
    pub chart: Option<rbr_render::grade_chart::Facing>,
    /// `--light`: a screenshot also writes the light it showed, cd/m2, and the eye's adaptation
    /// (`rbr_render::renderer::Light`).
    pub light: bool,
    /// The engine's reflections follow the roadside (`rbr_render::roadside`); `--no-roadside` keeps 1.02's.
    pub roadside: bool,
    /// `--wipers`: the wiper switch at the start (`glass::model::Switch`).
    pub wipers: glass::model::Switch,
    /// `--look-back`: the screenshot's chases look behind the car.
    pub look_back: bool,
    /// `--pause-menu MOVES`: the screenshot shows the pause menu, opened and then moved through `MOVES` (`u` up, `d`
    /// down, `l` left, `r` right, `e` select, `b` back; `-` none).
    pub pause_menu: Option<Vec<Nav>>,
    /// `--no-hud`, `--mph`, `--fps`, `--pace-stack`, `--hud-hide` and `--hud-show`.
    pub hud: HudOptions,
    /// `--ghost`, `--save-ghost`, `--best-ghost` and `--ghost-weather`.
    pub ghost: Option<PathBuf>,
    pub save_ghost: Option<PathBuf>,
    pub best_ghost: Option<PathBuf>,
    /// `--save-replay FILE` (with `--live`): the live drive's replay written to FILE.
    pub save_replay: Option<PathBuf>,
    /// `--replay FILE`: the replay watched (`replay::expand`), its frames in place of the live drive.
    pub replay: Option<PathBuf>,
    pub ghost_weather: rbr_formats::ghost::Weather,
    /// `--car-gearbox`: the car's gearbox for realistic shifting; `--grind-sound`: its grind.
    pub car_gearbox: Option<CarBox>,
    pub grind_sound: Option<PathBuf>,
    /// `--car-lock DEG`: the car's lock-to-lock rotation (`rbr_input::wheel_rotation::car_degrees` of its setup), the
    /// wheel's when the rotation is per car.
    pub car_lock: Option<u16>,
}

/// The standalone's marker callout distance from the live command (`--callout-distance`, the launcher's setting).
pub fn callout_time(command: &[String]) -> f32 {
    command
        .iter()
        .position(|a| a == "--callout-distance")
        .and_then(|i| command.get(i + 1)?.parse().ok())
        .unwrap_or(rbr_gameplay::markers::MarkerSettings::default().callout_distance)
}

/// What `--quit-after`'s seconds count from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QuitFrom {
    /// The window's opening (`S`).
    Open,
    /// The live race's first go (`go+S`).
    Go,
    /// The live race's end (`end+S`).
    End,
}

/// Whether the HUD is drawn, its speed unit, and whether it shows the frame rate.
#[derive(Debug, Clone, Copy)]
pub struct HudOptions {
    pub show: bool,
    pub mph: bool,
    pub fps: bool,
    /// `--pace-stack N`: the pace stack's notes (`PN_STACK`, 0 to 8 here, 4 in the game; 0, its default, hides it).
    pub stack: u8,
    /// `--pace-card off|card|then`, `--pace-card-scale PERCENT`: the pace card (ours, `rbr_render::hud::pace`).
    pub card: PaceCard,
    /// `--hud-hide LIST`, `--hud-show LIST`: the HUD's parts shown (`rbr_render::hud::Part`), all but the telemetry by
    /// default.
    pub parts: Parts,
    /// `--hud-layout PART:X,Y;...`, `--hud-scale PERCENT`: where the parts stand and how large
    /// (`rbr_render::hud::layout`).
    pub layout: Layout,
}

impl Default for HudOptions {
    fn default() -> Self {
        HudOptions {
            show: true,
            mph: false,
            fps: false,
            stack: 0,
            card: PaceCard::default(),
            parts: Parts::default(),
            layout: Layout::default(),
        }
    }
}

/// The options without flags: the viewer's defaults. `codriver_mod` stays `None` here; [`parse_args`] resolves the
/// built-in pack.
impl Default for Args {
    fn default() -> Self {
        Args {
            stage: None,
            stage_place: (None, None, String::new(), false),
            car: None,
            rsf_car: None,
            car_year: None,
            car_lights: Default::default(),
            tyre: None,
            tyres_ours: true,
            pack_car: car_pack::Flags::default(),
            drive: None,
            at: None,
            at_periods: 1,
            at_drive: None,
            live: None,
            bindings: Bindings::default(),
            ffb: ffb::Options::default(),
            bindings_file: None,
            screenshot: None,
            video: None,
            video_fps: 60.0,
            video_span: None,
            camera: None,
            edit: None,
            serve: None,
            headless: false,
            watch: false,
            props_index: None,
            map_data: None,
            flyby: None,
            size: None,
            fov: coords::FOV_DEGREES.to_radians(),
            chase_fov: CHASE_FOV_DEGREES.to_radians(),
            cameras: None,
            selection: Selection::default(),
            view: None,
            damage: None,
            sound: true,
            volume: 1.0,
            volumes: rbr_sound::mixer::Volumes::default(),
            spatial: None,
            cabin_sound: false,
            intercom: false,
            codriver: true,
            default_bank: false,
            codriver_mod: None,
            cracks: Vec::new(),
            textures: None,
            upscale: None,
            cache: None,
            enhance: Enhance::default(),
            clock: None,
            sun: None,
            relight: true,
            fog: None,
            clouds: None,
            ambient: None,
            precipitation: None,
            render_scale: 1.0,
            present: Present::default(),
            max_fps: None,
            pacing: true,
            fullscreen: false,
            resolution: None,
            screens: None,
            screen_aspect: None,
            triple_monitors: None,
            hdr: false,
            hdr_paper_white: None,
            hdr_peak: None,
            title: None,
            particles: true,
            frames: 0,
            profile: false,
            perf_log: None,
            sequence: 0,
            sequence_step: 1,
            time: 0.0,
            birdstrike: false,
            rescue_at: None,
            recovery_at: None,
            seed: 0,
            quit_after: None,
            fences: true,
            dials: true,
            gauge_mode: 1,
            hide_wheel: false,
            light_pod: rbr_render::car::LightPod::default(),
            chart: None,
            light: false,
            roadside: true,
            wipers: glass::model::Switch::default(),
            look_back: false,
            pause_menu: None,
            hud: HudOptions::default(),
            ghost: None,
            save_ghost: None,
            best_ghost: None,
            save_replay: None,
            replay: None,
            ghost_weather: Default::default(),
            car_gearbox: None,
            grind_sound: None,
            car_lock: None,
        }
    }
}

/// `--help`'s text.
pub const USAGE: &str = "usage: RBR_DATA=<install> [RBR_PATCH=<patch>] viewer [STAGE] [OPTIONS] [--live COMMAND...]
  STAGE: track-NN_X (default track-10_O), a RallySimFans stage folder, or the path of its files without the extension
  car:        --car NAME [--rsf-car ID|PACK | --car-pack DIR|--car-spec FILE --car-model PATH [--car-bank PATH] [--car-volumes M,E,T,X,G,B,F,I,W,D] [--car-key KEY]] [--car-skin DIR|none]
              [--car-year YEAR]  --tyre 0..6  --tyres ours|model
              --damage ZONE:VALUE,...  --crack CODE:INDEX,...
  drive:      --drive RECORDING  --at STEP  --at-periods N  --at-drive RECORDING  --live COMMAND... (the rest of the line)
              --bindings INI  --ghost FILE  --save-ghost FILE  --best-ghost FILE  --ghost-weather WORDS
              --car-gearbox synchro|dog|sequential  --grind-sound WAV  --car-lock DEG
              --save-replay FILE (with --live)  --replay FILE [ARGS...] (watches a replay, extras override)
  edit:       --edit FILE  (with --serve: a track-maker stage folder's track-1_M; the socket's `edit` command changes and
              saves the edits in FILE, the edits `rbr-track-maker build --edits` applies)
              --props-index FILE  (with --edit: the props library's index, `rbr-track-maker props-index`, for the library
              models `shot` draws)
              --map-data DIR  (with --edit: the stage's project folder for the `map` command's ortho, LiDAR and OSM layers)
  serve:      --serve SOCKET [--headless] [--watch]  (JSON-line commands on a Unix socket: goto, camera, shot, map, objects, where, edit, reload, load, state, quit)
  view:       --view NAME  --cameras INI  --fov DEG  --chase-fov DEG  --camera EX,EY,EZ,FX,FY,FZ  --flyby AHEAD,SIDE,HEIGHT  --size WxH  --fullscreen  --resolution WxH  --look-back
              --triple DIAGONAL,BEZEL,DISTANCE[,ANGLE|auto] (inches, mm, cm, degrees)  --triple-monitors LEFT,CENTRE,RIGHT
              --curved DIAGONAL,RADIUS,DISTANCE (inches, mm, cm)  --screen-aspect W:H|DECIMAL
              --title TEXT  --pause-menu MOVES  --debug-view MODE  --chart camera|up  --light  --tone hue|channel
  look:       --weather dry|damp|wet  --wear new|normal|worn  --sky ROW  --fog off|light|heavy  --wipers off|intermittent|continuous|auto
              --clouds clear|partly|light|heavy  --ambient SHARE  --precipitation none|light|moderate|heavy
              --present mailbox|fifo|immediate  --max-fps N  --pacing on|off  --hdr  --hdr-paper-white NITS  --hdr-peak NITS
              --enhance LIST  --mirrors on|off  --reflection-rate 1|2|3|off  --reflection-res 50|75|100  --anti-aliasing taa|off  --reflections high|medium|low|off  --detail low|high|ultra  --cockpit-lighting low|high  --render-scale S  --textures DIR  --upscale-textures DIR  --cache DIR  --no-particles  --no-fences  --no-dials  --gauge-mode N  --hide-wheel  --light-pod auto|on|off
              --clock HH:MM  --sun best|golden|midday|dusk|night  --no-relight
  sound, HUD: --no-sound  --no-roadside  --volume V  --volumes E,C,F,T  --spatial off|speakers|headphones  --cabin-sound on|off  --intercom on|off  --no-codriver  --default-bank  --no-hud  --mph  --fps
              --codriver-mod DIR  --codriver-voice NAME  --codriver-style FILE  --codriver-ranges FILE  --pacenotes FILE
              --pace-card off|card|then  --pace-card-scale 50..200  --pace-stack N  --hud-hide clock,progress,pace,splits,dash,inputs,car,messages  --hud-show tyres,trace
              --hud-layout PART:X,Y;...  --hud-scale 50..200
  events:     --birdstrike  --rescue-at STEP  --recovery-at STEP,left|right|stuck  --seed N
  runs:       --screenshot PNG  --video FILE[.webp]  --video-fps N  --video-span FROM,TO  --frames N  --profile  --perf-log DIR  --sequence N  --sequence-step N  --time S  --quit-after S|go+S|end+S
  -V, --version  print the version
  -h, --help  print this text";

/// Parses `--screen-aspect`'s `W:H` or decimal: the physical aspect of one screen, above 0.
pub fn parse_aspect(text: &str) -> Option<f32> {
    let aspect = match text.split_once(':') {
        Some((w, h)) => {
            let (w, h) = (w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?);
            w / h
        }
        None => text.trim().parse::<f32>().ok()?,
    };
    aspect.is_finite().then_some(aspect).filter(|a| *a > 0.0)
}

/// `flag`'s light in cd/m2 (`value`), in `range`.
fn nits(value: Option<String>, flag: &str, range: std::ops::RangeInclusive<f32>) -> Result<f32, String> {
    let value = value.ok_or_else(|| format!("{flag} needs cd/m2 (nits)"))?;
    value
        .parse()
        .ok()
        .filter(|n| range.contains(n))
        .ok_or_else(|| format!("{flag} {value}: needs cd/m2 (nits) from {} to {}", range.start(), range.end()))
}

pub fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args::default();
    // Parsed into `a.screens`, `a.enhance` and `a.codriver_mod` after the loop.
    let (mut triple, mut curved) = (None, None);
    let mut enhance = Enhance::default();
    let mut mirrors = false;
    let (mut mirrors_rate, mut reflection_rate, mut reflection_scale) = (None, None, None);
    let mut anti_aliasing = AntiAliasing::default();
    let mut reflections = Reflections::default();
    let mut detail = Detail::default();
    let mut cockpit_lighting = CockpitLighting::default();
    let mut debug_view = DebugView::default();
    let mut channel_tone = false;
    let mut choice = rbr_sound::custom_codriver::Choice::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            "--version" | "-V" => {
                println!("viewer {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--no-particles" => a.particles = false,
            "--no-fences" => a.fences = false,
            "--no-dials" => a.dials = false,
            "--hide-wheel" => a.hide_wheel = true,
            "--light-pod" => {
                let value = args.next().ok_or("--light-pod needs auto, on or off")?;
                a.light_pod =
                    rbr_render::car::LightPod::parse(&value).ok_or(format!("--light-pod {value}: auto, on or off"))?;
            }
            "--chart" => {
                let value = args.next().ok_or("--chart needs camera or up")?;
                let facing = rbr_render::grade_chart::Facing::parse(&value);
                a.chart = Some(facing.ok_or(format!("--chart {value}: camera or up"))?);
            }
            "--light" => a.light = true,
            "--no-roadside" => a.roadside = false,
            "--gauge-mode" => {
                let value = args.next().ok_or("--gauge-mode needs a mode, 1 on")?;
                a.gauge_mode = value.parse().ok().filter(|&n| n >= 1).ok_or(format!("--gauge-mode {value}: 1 on"))?;
            }
            "--look-back" => a.look_back = true,
            "--fullscreen" => a.fullscreen = true,
            "--triple" => {
                let value = args.next().ok_or("--triple needs DIAGONAL,BEZEL,DISTANCE[,ANGLE]")?;
                triple = Some(Rig::parse(&value).ok_or_else(|| {
                    format!("--triple {value}: needs inches, mm and cm above 0 (bezel 0 or more) and auto or 0 to 90 degrees")
                })?);
            }
            "--curved" => {
                let value = args.next().ok_or("--curved needs DIAGONAL,RADIUS,DISTANCE")?;
                curved = Some(Curved::parse(&value).ok_or_else(|| {
                    format!("--curved {value}: needs inches, mm and cm above 0, the diagonal under half the circle")
                })?);
            }
            "--screen-aspect" => {
                let value = args.next().ok_or("--screen-aspect needs W:H or a decimal")?;
                a.screen_aspect = Some(
                    parse_aspect(&value)
                        .ok_or_else(|| format!("--screen-aspect {value}: needs W:H or a decimal above 0"))?,
                );
            }
            "--triple-monitors" => {
                let value = args.next().ok_or("--triple-monitors needs LEFT,CENTRE,RIGHT")?;
                let names: Vec<String> = value.split(',').map(|name| name.trim().to_owned()).collect();
                let names = <[String; 3]>::try_from(names).ok().filter(|names| names.iter().all(|n| !n.is_empty()));
                a.triple_monitors = Some(names.ok_or_else(|| format!("--triple-monitors {value}: needs three names"))?);
            }
            "--hdr" => a.hdr = true,
            "--hdr-paper-white" => a.hdr_paper_white = Some(nits(args.next(), "--hdr-paper-white", 40.0..=1000.0)?),
            "--hdr-peak" => a.hdr_peak = Some(nits(args.next(), "--hdr-peak", 100.0..=10000.0)?),
            "--title" => a.title = Some(args.next().ok_or("--title needs a text")?),
            "--pause-menu" => {
                let value = args.next().ok_or("--pause-menu needs moves (u, d, l, r, e, b) or -")?;
                let nav = |c| match c {
                    'u' => Ok(Nav::Up),
                    'd' => Ok(Nav::Down),
                    'l' => Ok(Nav::Left),
                    'r' => Ok(Nav::Right),
                    'e' => Ok(Nav::Select),
                    'b' => Ok(Nav::Back),
                    c => Err(format!("--pause-menu: {c}?")),
                };
                a.pause_menu = Some(value.chars().filter(|&c| c != '-').map(nav).collect::<Result<_, _>>()?);
            }
            "--wipers" => {
                let value = args.next().ok_or("--wipers needs off, intermittent, continuous or auto")?;
                a.wipers = glass::model::Switch::parse(&value).ok_or(format!("--wipers: {value}?"))?;
            }
            "--save-replay" => a.save_replay = Some(PathBuf::from(args.next().ok_or("--save-replay needs a file")?)),
            "--replay" => a.replay = Some(PathBuf::from(args.next().ok_or("--replay needs a file")?)),
            "--ghost" => a.ghost = Some(PathBuf::from(args.next().ok_or("--ghost needs a ghost file")?)),
            "--save-ghost" => a.save_ghost = Some(PathBuf::from(args.next().ok_or("--save-ghost needs a file")?)),
            "--best-ghost" => a.best_ghost = Some(PathBuf::from(args.next().ok_or("--best-ghost needs a file")?)),
            "--ghost-weather" => {
                a.ghost_weather = ghost::parse_weather(&args.next().ok_or("--ghost-weather needs eight words")?)?
            }
            "--video" => a.video = Some(PathBuf::from(args.next().ok_or("--video needs a path")?)),
            "--video-fps" => {
                let value = args.next().ok_or("--video-fps needs a rate")?;
                a.video_fps = value
                    .parse()
                    .ok()
                    .filter(|r: &f32| r.is_finite() && *r > 0.0)
                    .ok_or_else(|| format!("--video-fps {value}: needs a rate per second"))?;
            }
            "--video-span" => {
                let value = args.next().ok_or("--video-span needs FROM,TO seconds")?;
                let (from, to) = value.split_once(',').ok_or(format!("--video-span {value}: needs FROM,TO"))?;
                let parsed = |s: &str| s.parse::<f32>().ok().filter(|n| n.is_finite());
                match (parsed(from), parsed(to)) {
                    (Some(from), Some(to)) if from >= 0.0 && to > from => a.video_span = Some((from, to)),
                    _ => return Err(format!("--video-span {value}: needs FROM,TO seconds with 0 <= FROM < TO")),
                }
            }
            "--screenshot" => {
                let path = args.next().ok_or("--screenshot needs a path")?;
                a.screenshot = Some(PathBuf::from(path));
            }
            "--camera" => {
                let value = args.next().ok_or("--camera needs ex,ey,ez,fx,fy,fz")?;
                let numbers = value
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<Vec<f32>, _>>()
                    .map_err(|e| format!("--camera {value}: {e}"))?;
                let [ex, ey, ez, fx, fy, fz] = numbers[..] else {
                    return Err(format!("--camera {value}: needs six numbers"));
                };
                a.camera = Some(FreeFly::looking_along(Vec3::new(ex, ey, ez), Vec3::new(fx, fy, fz)));
            }
            "--serve" => a.serve = Some(PathBuf::from(args.next().ok_or("--serve needs a socket path")?)),
            "--headless" => a.headless = true,
            "--watch" => a.watch = true,
            "--edit" => a.edit = Some(PathBuf::from(args.next().ok_or("--edit needs a file")?)),
            "--props-index" => a.props_index = Some(PathBuf::from(args.next().ok_or("--props-index needs a file")?)),
            "--map-data" => a.map_data = Some(PathBuf::from(args.next().ok_or("--map-data needs a folder")?)),
            "--flyby" => {
                let value = args.next().ok_or("--flyby needs ahead,side,height")?;
                let numbers = value.split(',').map(str::parse).collect::<Result<Vec<f32>, _>>();
                let numbers = numbers.map_err(|e| format!("--flyby {value}: {e}"))?;
                a.flyby =
                    Some(<[f32; 3]>::try_from(numbers).map_err(|_| format!("--flyby {value}: needs three numbers"))?);
            }
            "--size" | "--resolution" => {
                let value = args.next().ok_or_else(|| format!("{arg} needs WxH"))?;
                let parsed = value
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|&(w, h): &(u32, u32)| w > 0 && h > 0);
                let size = Some(parsed.ok_or_else(|| format!("{arg} {value}: needs WxH"))?);
                if arg == "--size" {
                    a.size = size;
                } else {
                    a.resolution = size;
                }
            }
            "--fov" => {
                let value = args.next().ok_or("--fov needs degrees")?;
                let range = coords::FOV_RANGE_DEGREES;
                let degrees = value.parse().ok().filter(|degrees| range.contains(degrees));
                let degrees: f32 = degrees
                    .ok_or_else(|| format!("--fov {value}: needs {} to {} degrees", range.start(), range.end()))?;
                a.fov = degrees.to_radians();
            }
            "--chase-fov" => {
                let value = args.next().ok_or("--chase-fov needs degrees")?;
                let range = coords::FOV_RANGE_DEGREES;
                let degrees: f32 = value.parse().ok().filter(|degrees| range.contains(degrees)).ok_or_else(|| {
                    format!("--chase-fov {value}: needs {} to {} degrees", range.start(), range.end())
                })?;
                a.chase_fov = degrees.to_radians();
            }
            "--cameras" => a.cameras = Some(PathBuf::from(args.next().ok_or("--cameras needs a file")?)),
            "--view" => {
                let value = args.next().ok_or("--view needs a view name")?;
                a.view = Some(CarView::parse(&value).ok_or_else(|| {
                    let names: Vec<&str> = CarView::ALL.iter().map(|v| v.name()).collect();
                    format!("unknown view {value}; use {}", names.join(", "))
                })?);
            }
            "--car" => {
                let name = args.next().ok_or("--car needs a car name")?;
                a.car = Some(name);
            }
            "--rsf-car" => a.rsf_car = Some(args.next().ok_or("--rsf-car needs a pack or an id")?),
            "--car-year" => {
                let value = args.next().ok_or("--car-year needs a year")?;
                a.car_year = Some(value.parse().map_err(|_| format!("--car-year: {value} is not a year"))?);
            }
            "--tyre" => {
                let value = args.next().ok_or("--tyre needs a tyre, 0 to 6")?;
                let tyre = value.parse().ok().filter(|tyre| *tyre <= 6);
                a.tyre = Some(tyre.ok_or_else(|| format!("--tyre {value}: needs 0 to 6"))?);
            }
            "--tyres" => {
                a.tyres_ours = match args.next().as_deref() {
                    Some("ours") => true,
                    Some("model") => false,
                    other => return Err(format!("--tyres {}: needs ours or model", other.unwrap_or_default())),
                };
            }
            flag @ ("--car-pack" | "--car-spec" | "--car-model" | "--car-bank" | "--car-volumes" | "--car-key"
            | "--car-skin") => {
                let value = args.next().ok_or(format!("{flag} needs a value"))?;
                assert!(a.pack_car.take(flag, &value));
            }
            "--drive" => {
                let path = args.next().ok_or("--drive needs a recording file")?;
                a.drive = Some(PathBuf::from(path));
            }
            "--live" => {
                a.live = Some(args.by_ref().collect());
            }
            "--bindings" => {
                let path = args.next().ok_or("--bindings needs a file")?;
                let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
                a.bindings = Bindings::parse(&text);
                a.ffb = ffb::Options::parse(&text);
                a.bindings_file = Some(PathBuf::from(path));
            }
            "--car-gearbox" => {
                let value = args.next().ok_or("--car-gearbox needs synchro, dog or sequential")?;
                a.car_gearbox =
                    Some(CarBox::parse_arg(&value).ok_or(format!("--car-gearbox {value}: synchro|dog|sequential"))?);
            }
            "--car-lock" => {
                let value = args.next().ok_or("--car-lock needs degrees")?;
                a.car_lock = Some(value.parse().map_err(|_| format!("--car-lock {value}: degrees"))?);
            }
            "--grind-sound" => a.grind_sound = Some(PathBuf::from(args.next().ok_or("--grind-sound needs a WAV")?)),
            "--debug-view" => {
                let value = args.next().ok_or("--debug-view needs a mode")?;
                debug_view = DebugView::parse(&value)
                    .ok_or(format!("--debug-view {value}: use {}", DebugView::MODES.join(", ")))?;
            }
            "--tone" => {
                let value = args.next().ok_or("--tone needs hue or channel")?;
                channel_tone = match value.as_str() {
                    "hue" => false,
                    "channel" => true,
                    _ => return Err(format!("--tone {value}: hue or channel")),
                };
            }
            "--damage" => {
                let value = args.next().ok_or("--damage needs zone:value pairs")?;
                a.damage = Some(damage::parse_zones(&value).map_err(|e| format!("--damage: {e}"))?);
            }
            "--crack" => {
                let value = args.next().ok_or("--crack needs code:index pairs")?;
                a.cracks = damage::parse_events(&value).map_err(|e| format!("--crack: {e}"))?;
            }
            "--mirrors" => {
                let value = args.next().ok_or("--mirrors needs on or off")?;
                // 1, 2 and 3 are the rate of before `--reflection-rate`: on, at that rate.
                (mirrors, mirrors_rate) = match value.as_str() {
                    "on" => (true, None),
                    "off" => (false, None),
                    _ => (true, Some(Rate::parse(&value).ok_or(format!("--mirrors {value}: on or off"))?)),
                };
            }
            "--reflection-rate" => {
                let value = args.next().ok_or("--reflection-rate needs 1, 2, 3 or off")?;
                reflection_rate =
                    Some(Rate::parse(&value).ok_or(format!("--reflection-rate {value}: 1, 2, 3 or off"))?);
            }
            "--reflection-res" => {
                let value = args.next().ok_or("--reflection-res needs 50, 75 or 100")?;
                reflection_scale =
                    Some(ReflectionScale::parse(&value).ok_or(format!("--reflection-res {value}: 50, 75 or 100"))?);
            }
            "--anti-aliasing" => {
                let value = args.next().ok_or("--anti-aliasing needs taa or off")?;
                anti_aliasing = AntiAliasing::parse(&value).ok_or(format!("--anti-aliasing {value}: taa or off"))?;
            }
            "--reflections" => {
                let value = args.next().ok_or("--reflections needs high, medium, low or off")?;
                reflections =
                    Reflections::parse(&value).ok_or(format!("--reflections {value}: high, medium, low or off"))?;
            }
            "--detail" => {
                let value = args.next().ok_or("--detail needs low, high or ultra")?;
                detail = Detail::parse(&value).ok_or(format!("--detail {value}: low, high or ultra"))?;
            }
            "--cockpit-lighting" => {
                let value = args.next().ok_or("--cockpit-lighting needs low or high")?;
                cockpit_lighting =
                    CockpitLighting::parse(&value).ok_or(format!("--cockpit-lighting {value}: low or high"))?;
            }
            "--enhance" => {
                let value = args.next().ok_or("--enhance needs a list")?;
                enhance = Enhance::parse(&value)
                    .ok_or_else(|| format!("--enhance {value}: use all or {}", Enhance::NAMES.join(", ")))?;
            }
            "--no-relight" => a.relight = false,
            "--clock" => {
                let value = args.next().ok_or("--clock needs HH:MM")?;
                let hour = value
                    .split_once(':')
                    .and_then(|(h, m)| Some(h.parse::<f32>().ok()? + m.parse::<f32>().ok()? / 60.0))
                    .ok_or(format!("--clock {value}: use HH:MM"))?;
                a.clock = Some(hour);
            }
            "--sun" => {
                let value = args.next().ok_or("--sun needs a moment")?;
                a.sun = Some(relight::Moment::parse(&value).ok_or(format!("--sun {value}: use a moment of the day"))?);
            }
            "--time" => {
                let value = args.next().ok_or("--time needs seconds")?;
                a.time = value.parse().map_err(|e| format!("--time {value}: {e}"))?;
            }
            "--render-scale" => {
                let value = args.next().ok_or("--render-scale needs a share")?;
                a.render_scale = value
                    .parse()
                    .ok()
                    .filter(|s| (0.25..=1.0).contains(s))
                    .ok_or_else(|| format!("--render-scale {value}: use 0.25 to 1"))?;
            }
            "--present" => {
                let value = args.next().ok_or("--present needs a mode")?;
                a.present =
                    Present::parse(&value).ok_or(format!("--present {value}: use mailbox, fifo or immediate"))?;
            }
            "--pacing" => {
                a.pacing = match args.next().as_deref() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--pacing needs on or off".into()),
                };
            }
            "--max-fps" => {
                let value = args.next().ok_or("--max-fps needs a rate")?;
                a.max_fps = Some(
                    value
                        .parse()
                        .ok()
                        .filter(|r: &f32| *r >= 10.0)
                        .ok_or_else(|| format!("--max-fps {value}: use 10 or more"))?,
                );
            }
            "--frames" => {
                let value = args.next().ok_or("--frames needs a count")?;
                a.frames = value.parse().map_err(|e| format!("--frames {value}: {e}"))?;
            }
            "--profile" => a.profile = true,
            "--perf-log" => a.perf_log = Some(PathBuf::from(args.next().ok_or("--perf-log needs a folder")?)),
            "--sequence" => {
                let value = args.next().ok_or("--sequence needs a count")?;
                a.sequence = value.parse().map_err(|e| format!("--sequence {value}: {e}"))?;
            }
            "--sequence-step" => {
                let value = args.next().ok_or("--sequence-step needs a count")?;
                a.sequence_step = value.parse().map_err(|e| format!("--sequence-step {value}: {e}"))?;
            }
            "--textures" => {
                let path = args.next().ok_or("--textures needs a pack folder")?;
                a.textures = Some(PathBuf::from(path));
            }
            "--upscale-textures" => {
                a.upscale = Some(PathBuf::from(args.next().ok_or("--upscale-textures needs the upscaler's folder")?));
            }
            "--cache" => a.cache = Some(PathBuf::from(args.next().ok_or("--cache needs a folder")?)),
            "--no-sound" => a.sound = false,
            "--volume" => {
                let value = args.next().ok_or("--volume needs a number")?;
                a.volume = value
                    .parse()
                    .ok()
                    .filter(|v: &f32| (0.0..=4.0).contains(v))
                    .ok_or_else(|| format!("--volume {value}: needs 0 to 4"))?;
            }
            "--volumes" => {
                a.volumes = rbr_sound::mixer::Volumes::parse(&args.next().ok_or("--volumes needs E,C,F,T")?)?
            }
            "--spatial" => {
                let value = args.next().ok_or("--spatial needs off, speakers or headphones")?;
                a.spatial = match value.as_str() {
                    "off" => None,
                    other => Some(
                        Listening::parse(other)
                            .ok_or_else(|| format!("--spatial {other}: needs off, speakers or headphones"))?,
                    ),
                };
            }
            "--cabin-sound" | "--intercom" => {
                let on = match args.next().as_deref() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err(format!("{arg} needs on or off")),
                };
                *(if arg == "--intercom" { &mut a.intercom } else { &mut a.cabin_sound }) = on;
            }
            "--no-codriver" => a.codriver = false,
            "--default-bank" => a.default_bank = true,
            flag if rbr_sound::custom_codriver::Choice::FLAGS.contains(&flag) => {
                choice.set(flag, args.next().ok_or_else(|| format!("{flag} needs a value"))?)
            }
            "--no-hud" => a.hud.show = false,
            "--mph" => a.hud.mph = true,
            "--fps" => a.hud.fps = true,
            "--pace-stack" => {
                let value = args.next().ok_or("--pace-stack needs 0 to 8")?;
                a.hud.stack = value
                    .parse()
                    .ok()
                    .filter(|n| *n <= STACK_MAX)
                    .ok_or(format!("--pace-stack {value}: 0 to {STACK_MAX}"))?;
            }
            "--pace-card" => {
                let value = args.next().ok_or("--pace-card needs off, card or then")?;
                a.hud.card.mode = CardMode::parse(&value).ok_or(format!("--pace-card {value}: off, card or then"))?;
            }
            "--pace-card-scale" => {
                let value = args.next().ok_or("--pace-card-scale needs a percentage")?;
                let wrong =
                    || format!("--pace-card-scale {value}: {} to {} (percent)", CARD_SCALES.start(), CARD_SCALES.end());
                a.hud.card.scale = value.parse().ok().filter(|s| CARD_SCALES.contains(s)).ok_or_else(wrong)?;
            }
            "--hud-hide" | "--hud-show" => {
                let list = args.next().ok_or(format!("{arg} needs a list of HUD parts"))?;
                a.hud.parts = a.hud.parts.with(&list, arg == "--hud-show")?;
            }
            "--hud-layout" => {
                let scale = a.hud.layout.scale;
                a.hud.layout =
                    Layout { scale, ..Layout::parse(&args.next().ok_or("--hud-layout needs PART:X,Y;...")?)? };
            }
            "--hud-scale" => {
                let value = args.next().ok_or("--hud-scale needs a percentage")?;
                let wrong = || format!("--hud-scale {value}: {} to {} (percent)", SCALES.start(), SCALES.end());
                a.hud.layout.scale = value.parse().ok().filter(|s| SCALES.contains(s)).ok_or_else(wrong)?;
            }
            "--at-drive" => a.at_drive = Some(PathBuf::from(args.next().ok_or("--at-drive needs a recording")?)),
            "--at" => {
                let value = args.next().ok_or("--at needs a step counter")?;
                a.at = Some(value.parse().map_err(|e| format!("--at {value}: {e}"))?);
            }
            "--at-periods" => {
                let value = args.next().ok_or("--at-periods needs a count")?;
                a.at_periods =
                    value.parse().ok().filter(|n| *n >= 1).ok_or(format!("--at-periods {value}: 1 or more"))?;
            }
            "--sky" => {
                let value = args.next().ok_or("--sky needs a weather row (54O_E_lightrain_heavycloud)")?;
                a.selection.sky =
                    Some(Sky::parse(&value).ok_or_else(|| format!("--sky {value}: not a weather section"))?);
            }
            "--ambient" => {
                let value = args.next().ok_or("--ambient needs a share of the sky's light, 0 to 2")?;
                a.ambient = Some(
                    value
                        .parse()
                        .ok()
                        .filter(|v: &f32| (0.0..=2.0).contains(v))
                        .ok_or(format!("--ambient {value}: 0 to 2"))?,
                );
            }
            "--fog" => {
                let value = args.next().ok_or("--fog needs off, light or heavy")?;
                a.fog = Some(Fog::parse(&value).ok_or_else(|| format!("--fog {value}: use off, light or heavy"))?);
            }
            "--precipitation" => {
                let value = args.next().ok_or("--precipitation needs none, light, moderate or heavy")?;
                a.precipitation = Some(
                    Rain::parse(&value)
                        .ok_or_else(|| format!("--precipitation {value}: use none, light, moderate or heavy"))?,
                );
            }
            "--clouds" => {
                let value = args.next().ok_or("--clouds needs clear, partly, light or heavy")?;
                a.clouds = Some(
                    Clouds::parse(&value)
                        .ok_or_else(|| format!("--clouds {value}: use clear, partly, light or heavy"))?,
                );
            }
            "--weather" => {
                let value = args.next().ok_or("--weather needs dry, damp or wet")?;
                a.selection.weather =
                    Weather::parse(&value).ok_or_else(|| format!("unknown weather {value}; use dry, damp or wet"))?;
            }
            "--wear" => {
                let value = args.next().ok_or("--wear needs new, normal or worn")?;
                a.selection.wear =
                    Wear::parse(&value).ok_or_else(|| format!("unknown wear {value}; use new, normal or worn"))?;
            }
            "--birdstrike" => a.birdstrike = true,
            "--quit-after" => {
                let value = args.next().ok_or("--quit-after needs seconds")?;
                let (seconds, from) = match value.split_once('+') {
                    Some(("go", s)) => (s, QuitFrom::Go),
                    Some(("end", s)) => (s, QuitFrom::End),
                    _ => (value.as_str(), QuitFrom::Open),
                };
                a.quit_after = Some((seconds.parse().map_err(|e| format!("--quit-after {value}: {e}"))?, from));
            }
            "--seed" => {
                let value = args.next().ok_or("--seed needs a number")?;
                a.seed = value.parse().map_err(|e| format!("--seed {value}: {e}"))?;
            }
            "--rescue-at" => {
                let value = args.next().ok_or("--rescue-at needs a step counter")?;
                a.rescue_at = Some(value.parse().map_err(|e| format!("--rescue-at {value}: {e}"))?);
            }
            "--recovery-at" => {
                let value = args.next().ok_or("--recovery-at needs STEP,left|right|stuck")?;
                let wrong = || format!("--recovery-at {value}: not STEP,left|right|stuck");
                let (step, way) = value.split_once(',').ok_or_else(wrong)?;
                let side = match way {
                    "left" => Some(1.0),
                    "right" => Some(-1.0),
                    "stuck" => None,
                    _ => return Err(wrong()),
                };
                a.recovery_at = Some((step.parse().map_err(|_| wrong())?, side));
            }
            option if option.starts_with("--") => return Err(format!("unknown option {option}\n{USAGE}")),
            _ => {
                if a.stage.replace(arg).is_some() {
                    return Err("more than one stage named".to_owned());
                }
            }
        }
    }
    a.screens = match (triple, curved) {
        (Some(_), Some(_)) => return Err("--curved takes no --triple".to_owned()),
        (None, Some(_)) if a.triple_monitors.is_some() => return Err("--curved takes no --triple-monitors".to_owned()),
        (triple, curved) => triple.map(Screens::Triple).or(curved.map(Screens::Curved)),
    };
    // A video renders its replay back to back: the live command runs it with `--replay-pace free`.
    // A replay screenshot runs the same way: headless, the answers read back to back (`scene::start_live`).
    if a.video.is_some() && a.screenshot.is_some() {
        return Err("--video takes no --screenshot".to_owned());
    }
    if let Some(command) = a.live.as_mut().filter(|_| a.video.is_some() || a.screenshot.is_some()) {
        if command.iter().any(|a| a == "--replay") && !command.iter().any(|a| a == "--replay-pace") {
            command.extend(["--replay-pace".to_owned(), "free".to_owned()]);
        }
        if a.video.is_some() && !command.iter().any(|a| a == "--replay") {
            return Err("--video needs --replay in the live command (it renders a replay)".to_owned());
        }
    }
    a.pack_car.check(a.rsf_car.is_some())?;
    // A stage folder (RallySimFans, `rbr_formats::rsf`): its default variant. One it cannot load (encrypted) says why.
    a.stage = match a.stage.take() {
        Some(dir) if Path::new(&dir).is_dir() => {
            let rsf = rbr_formats::rsf::open(Path::new(&dir))?;
            if let Some(problem) = &rsf.problem {
                return Err(format!("RSF stage {}: {problem}", rsf.id));
            }
            let letter = rsf.default_variant().ok_or(format!("{dir}: no stage variant"))?;
            a.stage_place =
                (None, rsf.country.clone(), rsf.name.clone(), rsf.surface == Some(rbr_formats::rsf::Surface::Snow));
            Some(rsf.stage(letter))
        }
        stage => stage,
    };
    // A BTB stage (a prepared `track-<n>_M`): its folder's `track.ini`.
    if let Some(track) = a.stage.as_deref().and_then(rbr_render::stage::btb_track) {
        let name = Some(track.info.name.trim()).filter(|n| !n.is_empty()).unwrap_or(&track.name).to_owned();
        let snow = rbr_btb::stage::surface(&track) == Some("snow");
        // Without its own `countrycode`, the RSF stage list's country for its number, as the launcher's (`btb::list`).
        let listed = || {
            let number = rbr_formats::stage_files::parts(a.stage.as_deref()?)?.0;
            let root = std::env::var_os("RBR_RSF")?;
            rbr_formats::rsf::stage_list(Path::new(&root)).remove(&number)?.remove("short_country")
        };
        let country = track.info.country.clone().or_else(listed);
        let country = country.map(|c| c.trim().to_uppercase()).filter(|c| !c.is_empty());
        a.stage_place = (track.info.place.map(|[lat, lon]| (lat as f32, lon as f32)), country, name, snow);
    }
    // The force model is the stepping process's (`rbr-standalone --ffb-tyres`, `--ffb-surface`, `--ffb-parts`, `--physics`): with
    // the tyres' the wheel maps it as a line, and on the physical car always.
    let live = a.live.as_deref().unwrap_or_default();
    let given = |flag: &str| live.iter().any(|a| a == flag);
    (a.ffb.tyres, a.ffb.surface) = (given("--ffb-tyres"), given("--ffb-surface"));
    let parts = live.windows(2).find(|w| w[0] == "--ffb-parts").and_then(|w| force_parts(&w[1])).unwrap_or(0);
    a.ffb.parts = FORCE_PARTS.map(|(_, bit)| parts & bit != 0);
    a.ffb.physical = live.windows(2).any(|w| w[0] == "--physics" && rbr_recording::physics::is_physical(&w[1]));
    // Without the flags the reflections update and draw as the detail does.
    let (rate, scale) = match detail {
        Detail::Low | Detail::High => (Rate::default(), ReflectionScale::default()),
        Detail::Ultra => (Rate::ALL[0], ReflectionScale::Full),
    };
    let rate = reflection_rate.or(mirrors_rate).unwrap_or(rate);
    a.enhance = Enhance {
        // The live reflections off take the mirrors with them.
        mirrors: mirrors && !rate.off(),
        reflection_rate: rate,
        reflection_scale: reflection_scale.unwrap_or(scale),
        anti_aliasing,
        reflections,
        detail,
        cockpit_lighting,
        debug_view,
        channel_tone,
        ..enhance
    };
    a.codriver_mod = choice.resolve();
    if (a.headless || a.watch) && a.serve.is_none() {
        return Err("--headless and --watch need --serve SOCKET".to_owned());
    }
    if a.edit.is_some() && a.serve.is_none() {
        return Err(
            "--edit: the editing window was removed; --edit works with --serve SOCKET (its `edit` command)".to_owned()
        );
    }
    if a.props_index.is_some() && a.edit.is_none() {
        return Err("--props-index needs --edit".to_owned());
    }
    if a.map_data.is_some() && a.edit.is_none() {
        return Err("--map-data needs --edit".to_owned());
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Args, String> {
        parse_args(line.split_whitespace().map(str::to_owned))
    }

    /// The wheel's force is a line on the physical car's drive with or without `--ffb-tyres`, NGP's curve else.
    #[test]
    fn the_physical_cars_live_command_makes_the_wheels_force_a_line() {
        let ffb = |live: &str| parse(&format!("--live {live}")).unwrap().ffb;
        for (live, linearity, physical) in [
            ("--physics physical --ffb-surface 1", 100, true),
            ("--physics physical", 100, true),
            ("--physics ngp --ffb-surface 1", 0, false),
            ("--physics ngp --ffb-tyres 25", 100, false),
            ("--ffb-surface 1", 0, false),
        ] {
            let o = ffb(live);
            assert_eq!((o.linearity(), o.physical), (linearity, physical), "{live}");
        }
        assert_eq!(ffb("--physics physical --ffb-parts shafts,column").parts, [true, false, true]);
    }

    /// Every viewer command in the launcher's golden (`rbr-launcher/src/testdata/commands.txt`, what `rerbr
    /// --command` prints) parses, and the flags it gives land.
    #[test]
    fn the_launchers_commands_parse() {
        let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rbr-launcher/src/testdata/commands.txt");
        let golden = std::fs::read_to_string(golden).unwrap();
        let bindings = std::env::temp_dir().join(format!("viewer-args-{}.ini", std::process::id()));
        std::fs::write(&bindings, "").unwrap();
        let cases: Vec<&str> = golden.split("== ").skip(1).collect();
        assert!(cases.len() > 10);
        for case in cases {
            let (name, lines) = case.split_once('\n').unwrap();
            let mut words: Vec<String> = lines.lines().filter(|l| !l.starts_with("RBR_")).map(str::to_owned).collect();
            if let Some(at) = words.iter().position(|w| w == "--bindings") {
                words[at + 1] = bindings.display().to_string();
            }
            let given = |flag: &str| words.iter().take_while(|w| *w != "--live").position(|w| w == flag);
            let value = |flag: &str| given(flag).map(|at| words[at + 1].as_str());
            let args = parse_args(words.clone().into_iter()).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(args.stage.as_deref(), Some(words[0].as_str()), "{name}");
            assert_eq!(args.car.as_deref(), value("--car"), "{name}");
            let degrees = |flag| value(flag).map(|v| v.parse::<f32>().unwrap().to_radians());
            assert_eq!(Some(args.fov), degrees("--fov"), "{name}");
            assert_eq!(Some(args.chase_fov), degrees("--chase-fov"), "{name}");
            assert_eq!(args.enhance.detail.name(), value("--detail").unwrap(), "{name}");
            let cockpit = value("--cockpit-lighting").unwrap_or("high");
            assert_eq!(args.enhance.cockpit_lighting.name(), cockpit, "{name}");
            assert_eq!(args.light_pod.name(), value("--light-pod").unwrap_or("auto"), "{name}");
            assert_eq!(args.fullscreen, given("--fullscreen").is_some(), "{name}");
            assert_eq!(args.hud.show, given("--no-hud").is_none(), "{name}");
            assert_eq!(args.codriver, given("--no-codriver").is_none(), "{name}");
            assert_eq!(args.screens.is_some(), given("--triple").or(given("--curved")).is_some(), "{name}");
            assert_eq!(args.bindings_file.as_deref(), Some(bindings.as_path()), "{name}");
            let live = &words[words.iter().position(|w| w == "--live").unwrap() + 1..];
            assert_eq!(args.live.as_deref(), Some(live), "{name}");
        }
        let _ = std::fs::remove_file(&bindings);
    }

    #[test]
    fn edit_works_with_serve_only() {
        assert!(parse("track-54_E --edit e.json --serve /tmp/s.sock --headless").is_ok());
        assert!(parse("track-54_E --edit e.json").err().is_some_and(|e| e.contains("--serve")));
    }

    #[test]
    fn serve_takes_a_socket_and_headless_and_watch_need_it() {
        let args = parse("track-54_E --serve /tmp/s.sock --headless --watch").unwrap();
        assert_eq!(args.serve.as_deref(), Some(std::path::Path::new("/tmp/s.sock")));
        assert!(args.headless && args.watch);
        assert!(parse("track-54_E --headless").is_err());
        assert!(parse("track-54_E --watch").is_err());
    }

    #[test]
    fn quit_after_counts_from_the_opening_the_go_or_the_end() {
        let quit = |line: &str| parse(line).unwrap().quit_after;
        assert_eq!(quit("--quit-after 5"), Some((5.0, QuitFrom::Open)));
        assert_eq!(quit("--quit-after go+90"), Some((90.0, QuitFrom::Go)));
        assert_eq!(quit("--quit-after end+2.5"), Some((2.5, QuitFrom::End)));
        assert!(parse("--quit-after start+5").is_err());
    }

    #[test]
    fn debug_view_defaults_to_off_and_names_its_modes() {
        assert_eq!(parse("track-54_E").unwrap().enhance.debug_view, DebugView::default());
        assert_eq!(parse("track-54_E --debug-view cabin-sky").unwrap().enhance.debug_view, DebugView::Sky);
        assert_eq!(parse("--debug-view cabin-near").unwrap().enhance.debug_view, DebugView::Near);
        assert_eq!(parse("--debug-view cabin-contact").unwrap().enhance.debug_view, DebugView::Contact);
        assert_eq!(parse("--debug-view cabin-light").unwrap().enhance.debug_view, DebugView::Light);
        assert_eq!(parse("--debug-view cabin-albedo").unwrap().enhance.debug_view, DebugView::Albedo);
        assert_eq!(parse("--debug-view cabin-sun").unwrap().enhance.debug_view, DebugView::Sun);
        for bad in ["--debug-view sky", "--debug-view 1"] {
            let error = match parse(bad) {
                Ok(_) => panic!("{bad} parsed"),
                Err(error) => error,
            };
            for mode in DebugView::MODES {
                assert!(error.contains(mode), "{error}");
            }
        }
        assert!(parse("--debug-view").is_err());
    }

    #[test]
    fn forcing_the_default_bank_is_opt_in() {
        assert!(!parse("track-54_E").unwrap().default_bank);
        assert!(parse("track-54_E --default-bank").unwrap().default_bank);
    }

    #[test]
    fn the_pace_card_is_on_with_its_then_chip_by_default() {
        let card = parse("track-54_E").unwrap().hud.card;
        assert_eq!((card.mode, card.scale), (CardMode::CardThen, 100));
        let card = parse("track-54_E --pace-card card --pace-card-scale 150").unwrap().hud.card;
        assert_eq!((card.mode, card.scale), (CardMode::Card, 150));
        assert!(parse("track-54_E --pace-card big").is_err() && parse("track-54_E --pace-card-scale 20").is_err());
    }

    #[test]
    fn volumes_default_to_one_each() {
        let volumes = parse("track-54_E").unwrap().volumes;
        assert_eq!(volumes, rbr_sound::mixer::Volumes::default());
        let volumes = parse("--volumes 0.5,1,2,0").unwrap().volumes;
        assert_eq!((volumes.engine, volumes.codriver, volumes.effects, volumes.tyres), (0.5, 1.0, 2.0, 0.0));
        for bad in ["--volumes 1,1,1", "--volumes 1,1,1,1,1", "--volumes 1,x,1,1", "--volumes"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    /// A replay's own choice gives way to the one watching it, off too (`replay::expand` puts it later).
    #[test]
    fn spatial_is_off_by_default_and_the_last_one_counts() {
        assert_eq!(parse("track-54_E").unwrap().spatial, None);
        assert_eq!(parse("track-54_E --spatial speakers").unwrap().spatial, Some(Listening::Speakers));
        assert_eq!(parse("--spatial off --spatial headphones").unwrap().spatial, Some(Listening::Headphones));
        assert_eq!(parse("--spatial headphones --spatial off").unwrap().spatial, None);
        for bad in ["--spatial on", "--spatial"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_cabin_sound_is_off_by_default_and_the_last_one_counts() {
        assert!(!parse("track-54_E").unwrap().cabin_sound);
        assert!(parse("--cabin-sound off --cabin-sound on").unwrap().cabin_sound);
        assert!(!parse("--cabin-sound on --cabin-sound off").unwrap().cabin_sound);
        assert!(!parse("track-54_E").unwrap().intercom);
        let both = parse("--cabin-sound off --intercom on").unwrap();
        assert!(both.intercom && !both.cabin_sound);
        for bad in ["--cabin-sound", "--cabin-sound loud", "--intercom"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_chase_fov_defaults_to_65_and_takes_the_same_range() {
        assert_eq!(parse("track-54_E").unwrap().chase_fov, 65.0f32.to_radians());
        assert_eq!(parse("track-54_E --chase-fov 90 --fov 75").unwrap().chase_fov, 90.0f32.to_radians());
        for bad in ["--chase-fov 29", "--chase-fov 121", "--chase-fov wide", "--chase-fov"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn fov_is_horizontal_degrees_within_the_range() {
        assert_eq!(parse("track-54_E").unwrap().fov, 50.0f32.to_radians());
        assert_eq!(parse("track-54_E --fov 75 --car COROLLA").unwrap().fov, 75.0f32.to_radians());
        assert_eq!(parse("--fov 30").unwrap().fov, 30.0f32.to_radians());
        assert_eq!(parse("--fov 120").unwrap().fov, 120.0f32.to_radians());
        for bad in ["--fov 29.5", "--fov 121", "--fov wide", "--fov NaN", "--fov"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn flyby_and_at_periods_parse() {
        let args = parse("--flyby 9,2.5,0.7 --at-periods 5").unwrap();
        assert_eq!((args.flyby, args.at_periods), (Some([9.0, 2.5, 0.7]), 5));
        let args = parse("track-54_E").unwrap();
        assert_eq!((args.flyby, args.at_periods), (None, 1));
        for bad in ["--flyby 1,2", "--flyby 1,2,3,4", "--flyby a,b,c", "--flyby", "--at-periods 0", "--at-periods x"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn video_runs_its_replay_free() {
        let args = parse("track-54_E --video out.mp4 --live foo --replay drive.rrp").unwrap();
        assert_eq!((args.video, args.video_fps), (Some(PathBuf::from("out.mp4")), 60.0));
        assert_eq!(
            args.live,
            Some(vec![
                "foo".to_owned(),
                "--replay".to_owned(),
                "drive.rrp".to_owned(),
                "--replay-pace".to_owned(),
                "free".to_owned()
            ])
        );
        let args = parse("--video out.mp4 --video-fps 30 --live foo --replay d.rrp").unwrap();
        assert_eq!(args.video_fps, 30.0);
        assert!(parse("--video out.mp4 --live foo").is_err());
        for bad in ["--video", "--video-fps 0", "--video-fps x", "--video-fps"] {
            assert!(parse(&format!("track-54_E {bad} --live foo --replay d.rrp")).is_err(), "{bad}");
        }
    }

    #[test]
    fn screenshot_runs_its_replay_free() {
        let args = parse("track-54_E --screenshot out.png --at 10 --live foo --replay drive.rrp").unwrap();
        assert_eq!(args.live.as_deref().unwrap()[3..], ["--replay-pace".to_owned(), "free".to_owned()]);
        // A live drive's screenshot steps in lockstep: no pace added.
        let args = parse("track-54_E --screenshot out.png --at 10 --live foo --boot").unwrap();
        assert!(!args.live.unwrap().iter().any(|a| a == "--replay-pace"));
        // An explicit pace stays.
        let args = parse("track-54_E --screenshot out.png --live foo --replay d.rrp --replay-pace clock").unwrap();
        assert_eq!(args.live.unwrap().iter().filter(|a| *a == "--replay-pace").count(), 1, "no second --replay-pace");
    }

    #[test]
    fn the_sun_is_a_moment_of_the_day() {
        assert_eq!(parse("track-54_E --sun golden").unwrap().sun, Some(relight::Moment::Golden));
        assert_eq!(parse("track-54_E").unwrap().sun, None);
        assert!(parse("track-54_E --sun 17:00").is_err());
    }

    #[test]
    fn video_span_parses() {
        assert_eq!(parse("track-54_E").unwrap().video_span, None);
        let args = parse("--video-span 12.5,20").unwrap();
        assert_eq!(args.video_span, Some((12.5, 20.0)));
        for bad in [
            "--video-span 20,12.5",
            "--video-span 12.5,12.5",
            "--video-span -1,20",
            "--video-span 12.5",
            "--video-span a,b",
            "--video-span NaN,20",
            "--video-span",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn precipitation_parses() {
        assert_eq!(parse("track-54_E").unwrap().precipitation, None);
        assert_eq!(parse("track-54_E --precipitation light").unwrap().precipitation, Some(Rain::Light));
        assert_eq!(parse("--precipitation moderate").unwrap().precipitation, Some(Rain::Moderate));
        assert!(parse("--precipitation hail").is_err());
    }

    #[test]
    fn present_defaults_to_the_systems_uncapped_windowed() {
        let args = parse("track-54_E").unwrap();
        assert_eq!((args.present, args.max_fps, args.fullscreen), (Present::default(), None, false));
        assert!(parse("--fullscreen").unwrap().fullscreen);
        let rig = Rig { diagonal: 27.0, bezel: 10.0, distance: 70.0, angle: None };
        assert_eq!(parse("--triple 27,10,70,auto").unwrap().screens, Some(Screens::Triple(rig)));
        assert_eq!(parse("track-10_O").unwrap().screens, None);
        let panel = Curved { diagonal: 49.0, radius: 1800.0, distance: 70.0 };
        assert_eq!(parse("--curved 49,1800,70").unwrap().screens, Some(Screens::Curved(panel)));
        for bad in ["--curved 49,1800", "--curved 49,300,70", "--curved 49,1800,70 --triple 27,10,70"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse("--curved 49,1800,70 --triple-monitors DP-1,DP-2,HDMI-A-1").is_err());
        assert!(parse("--triple 27,10").is_err() && parse("--triple-monitors DP-1,DP-2").is_err());
        let monitors = parse("--triple 27,10,70 --triple-monitors DP-1,DP-2,HDMI-A-1").unwrap().triple_monitors;
        assert_eq!(monitors, Some(["DP-1", "DP-2", "HDMI-A-1"].map(String::from)));
        assert!(!args.hdr && parse("--hdr").unwrap().hdr);
        let hdr = parse("--hdr --hdr-paper-white 240 --hdr-peak 600").unwrap();
        assert_eq!((hdr.hdr_paper_white, hdr.hdr_peak), (Some(240.0), Some(600.0)));
        for bad in ["--hdr-peak 50", "--hdr-peak", "--hdr-paper-white 2000", "--hdr-paper-white NaN"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let args = parse("--present immediate --max-fps 144").unwrap();
        assert_eq!((args.present, args.max_fps), (Present::Immediate, Some(144.0)));
        for bad in ["--present vsync", "--present", "--max-fps 5", "--max-fps NaN", "--max-fps"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn screen_aspect_takes_width_over_height_or_a_decimal() {
        assert_eq!(parse("track-10_O").unwrap().screen_aspect, None);
        assert_eq!(parse("--screen-aspect 32:9").unwrap().screen_aspect, Some(32.0 / 9.0));
        assert_eq!(parse("--screen-aspect 16:9").unwrap().screen_aspect, Some(16.0 / 9.0));
        assert_eq!(parse("--screen-aspect 2.389").unwrap().screen_aspect, Some(2.389));
        assert_eq!(parse("--screen-aspect 1").unwrap().screen_aspect, Some(1.0));
        for bad in [
            "--screen-aspect 16:9:4",
            "--screen-aspect 16:0",
            "--screen-aspect 0:9",
            "--screen-aspect -16:9",
            "--screen-aspect wide",
            "--screen-aspect 0",
            "--screen-aspect -1",
            "--screen-aspect NaN",
            "--screen-aspect inf",
            "--screen-aspect",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn anti_aliasing_defaults_to_taa() {
        assert_eq!(parse("track-54_E").unwrap().enhance.anti_aliasing, AntiAliasing::Taa);
        let args = parse("--anti-aliasing off --enhance all").unwrap();
        assert_eq!(args.enhance.anti_aliasing, AntiAliasing::Off);
        for bad in ["--anti-aliasing 4x", "--anti-aliasing"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reflections_default_to_high() {
        assert_eq!(parse("track-54_E").unwrap().enhance.reflections, Reflections::High);
        assert_eq!(parse("--reflections medium").unwrap().enhance.reflections, Reflections::Medium);
        assert_eq!(parse("--reflections low").unwrap().enhance.reflections, Reflections::Low);
        assert_eq!(parse("--reflections off --enhance all").unwrap().enhance.reflections, Reflections::Off);
        for bad in ["--reflections on", "--reflections"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    /// Old replays' `--enhance` lists name removed switches (`lighting`, `cabin`, `anisotropy`, `decals`, `water`,
    /// `contact`, `marks`, `particles`, `volumetrics`): they still load.
    #[test]
    fn the_removed_enhance_names_are_ignored() {
        let old = "anisotropy,cabin,contact,decals,lighting,marks,particles,volumetrics,water";
        assert_eq!(
            parse(&format!("track-54_E --enhance {old}")).unwrap().enhance,
            parse("track-54_E").unwrap().enhance
        );
        let wet = parse(&format!("track-54_E --enhance {old},wet")).unwrap().enhance;
        assert_eq!(wet, parse("track-54_E --enhance wet").unwrap().enhance);
    }

    #[test]
    fn cockpit_lighting_defaults_to_high() {
        let of = |line: &str| parse(line).map(|a| a.enhance.cockpit_lighting);
        assert_eq!(of("track-54_E"), Ok(CockpitLighting::High));
        assert_eq!(of("--cockpit-lighting low"), Ok(CockpitLighting::Low));
        assert!(of("--cockpit-lighting off").is_err() && of("--cockpit-lighting").is_err());
    }

    #[test]
    fn the_light_pod_goes_by_the_light_unless_told() {
        let of = |line: &str| parse(line).map(|a| a.light_pod.name());
        assert_eq!(of("track-54_E"), Ok("auto"));
        assert_eq!(of("--light-pod on"), Ok("on"));
        assert!(of("--light-pod dusk").is_err() && of("--light-pod").is_err());
    }

    #[test]
    fn detail_defaults_to_high() {
        assert_eq!(parse("track-54_E").unwrap().enhance.detail, Detail::High);
        assert_eq!(parse("--detail ultra --enhance all").unwrap().enhance.detail, Detail::Ultra);
        assert_eq!(parse("--detail low").unwrap().enhance.detail, Detail::Low);
        for bad in ["--detail medium", "--detail"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reflection_flags_default_by_detail() {
        let of = |line: &str| {
            let e = parse(line).unwrap().enhance;
            (e.mirrors, e.reflection_rate.every(), e.reflection_scale.name())
        };
        assert_eq!(of("track-54_E"), (false, 3, "50"));
        assert_eq!(of("--detail ultra"), (false, 1, "100"));
        assert_eq!(of("--mirrors on --reflection-rate 2 --reflection-res 75"), (true, 2, "75"));
        // Off takes the mirrors with it.
        assert_eq!(of("--mirrors on --reflection-rate off"), (false, 0, "50"));
        // The old rate word means on, and sets the rate unless the new flag is there.
        assert_eq!(of("--mirrors 2"), (true, 2, "50"));
        assert_eq!(of("--mirrors 1 --reflection-rate 3 --detail ultra"), (true, 3, "100"));
        assert_eq!(of("--mirrors 2 --mirrors off"), (false, 3, "50"));
        for bad in ["--mirrors 4", "--mirrors", "--reflection-rate 0", "--reflection-rate", "--reflection-res 60"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn render_scale_is_a_share() {
        assert_eq!(parse("track-54_E").unwrap().render_scale, 1.0);
        assert_eq!(parse("--render-scale 0.67").unwrap().render_scale, 0.67);
        for bad in
            ["--render-scale 0.2", "--render-scale 1.5", "--render-scale", "--render-scale half", "--render-scale auto"]
        {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    /// The pack-car flags forward to `car_pack::Flags` (`car_pack` tests their combinations).
    #[test]
    fn pack_car_flags_forward() {
        let args = parse("--car-pack /p --car-model /r/Cars/evo/evo.sgc --car-bank /r/b.bank --car-key k").unwrap();
        assert_eq!(
            parse("--car ZR --car-skin /s/Red").unwrap().pack_car.skin,
            Some(car_pack::Skin::Dir("/s/Red".into()))
        );
        assert_eq!(parse("--car-skin none").unwrap().pack_car.skin, Some(car_pack::Skin::Original));
        assert_eq!(
            args.pack_car,
            car_pack::Flags {
                pack: Some(PathBuf::from("/p")),
                spec: None,
                model: Some(PathBuf::from("/r/Cars/evo/evo.sgc")),
                bank: Some(PathBuf::from("/r/b.bank")),
                volumes: None,
                key: Some("k".into()),
                skin: None,
            }
        );
        assert!(parse("--car-pack /p").is_err());
        assert!(parse("--car-pack /p --car-model /r/Cars/evo/evo.sgc --rsf-car 24").is_err());
        // A spec car forwards the same way, with `--car-spec` in place of `--car-pack`.
        let spec = parse("--car-spec /cars/specs/evo.json --car-model /r/Cars/evo/evo.sgc --car-key spec-evo").unwrap();
        assert_eq!(spec.pack_car.spec, Some(PathBuf::from("/cars/specs/evo.json")));
        assert_eq!(spec.pack_car.pack, None);
        assert!(parse("--car-spec /cars/specs/evo.json").is_err());
        assert!(parse("--car-spec /cars/specs/evo.json --car-model /r/Cars/evo/evo.sgc --rsf-car 24").is_err());
    }

    #[test]
    fn codriver_mod_takes_its_options() {
        let builtin = rbr_sound::custom_codriver::builtin_plugin();
        assert_eq!(parse("track-54_E").unwrap().codriver_mod.map(|c| c.plugin), builtin, "the built-in pack");
        let args = parse("--codriver-mod /p --codriver-voice a/b --codriver-style N.ini --pacenotes /n.ini").unwrap();
        let m = args.codriver_mod.unwrap();
        assert_eq!((m.plugin, m.voice.as_deref(), m.style.as_str()), (PathBuf::from("/p"), Some("a/b"), "N.ini"));
        assert_eq!((m.ranges.as_str(), m.notes), ("Rbr.ini", Some(PathBuf::from("/n.ini"))));
        for bad in ["--codriver-mod", "--codriver-mod /p --codriver-voice"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
