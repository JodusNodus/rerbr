//! The command line (`--help`'s [`USAGE`]).

use glam::Vec3;
use rbr_formats::car_pack;
use rbr_input::bindings::Bindings;
use rbr_input::ffb;
use rbr_input::nav::Nav;
use rbr_input::shifter::CarBox;
use rbr_render::atmosphere::{Clouds, Fog, Rain};
use rbr_render::camera::FreeFly;
use rbr_render::car::LightPod;
use rbr_render::coords;
use rbr_render::damage::{self, Zones};
use rbr_render::ghost;
use rbr_render::glass::model::Switch;
use rbr_render::grade_chart::Facing;
use rbr_render::hud::layout::{Layout, SCALES};
use rbr_render::hud::model::STACK_MAX;
use rbr_render::hud::pace::{CardMode, PaceCard, CARD_SCALES};
use rbr_render::hud::Parts;
use rbr_render::mirrors::Rate;
use rbr_render::options::{named, Flag};
use rbr_render::playback::CHASE_FOV_DEGREES;
use rbr_render::present::Present;
use rbr_render::relight::Moment;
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
    /// `--no-sound`: the live drive's sound off.
    pub sound: bool,
    /// `--volumes O,C,E,G,R,K,S`: the player's volumes (`rbr_sound::volumes`; linear, 1 each).
    pub volumes: rbr_sound::Volumes,
    /// `--spatial speakers|headphones`: what the player listens on, for the car's sounds at their places on it.
    pub spatial: Listening,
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
    pub sun: Option<Moment>,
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
    pub light_pod: LightPod,
    /// `--chart camera|up`: a colour chart in the view, facing the eye or lying flat (`rbr_render::grade_chart`).
    pub chart: Option<Facing>,
    /// `--light`: a screenshot also writes the light it showed, cd/m2, and the eye's adaptation
    /// (`rbr_render::renderer::Light`).
    pub light: bool,
    /// The engine's reflections follow the roadside (`rbr_render::roadside`); `--no-roadside` keeps 1.02's.
    pub roadside: bool,
    /// `--wipers`: the wiper switch at the start (`Switch`).
    pub wipers: Switch,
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
            volumes: rbr_sound::Volumes::default(),
            spatial: Listening::default(),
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
            light_pod: LightPod::default(),
            chart: None,
            light: false,
            roadside: true,
            wipers: Switch::default(),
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
  sound, HUD: --no-sound  --no-roadside  --volumes O,C,E,G,R,K,S  --spatial speakers|headphones  --intercom on|off  --no-codriver  --default-bank  --no-hud  --mph  --fps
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

/// Parses `WxH`, both above 0.
fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?)).filter(|&(w, h)| w > 0 && h > 0)
}

/// Parses `N` numbers, comma-separated.
fn numbers<const N: usize>(text: &str) -> Option<[f32; N]> {
    text.split(',').map(|n| n.parse().ok()).collect::<Option<Vec<f32>>>()?.try_into().ok()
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
        let mut flag = Flag { name: &arg, rest: &mut args };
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
            "--light-pod" => a.light_pod = flag.one_of(&LightPod::ALL, LightPod::name)?,
            "--chart" => a.chart = Some(flag.parsed("camera or up", Facing::parse)?),
            "--light" => a.light = true,
            "--no-roadside" => a.roadside = false,
            "--gauge-mode" => a.gauge_mode = flag.parsed("a mode, 1 on", |v| v.parse().ok().filter(|&n| n >= 1))?,
            "--look-back" => a.look_back = true,
            "--fullscreen" => a.fullscreen = true,
            "--triple" => {
                let needs =
                    "DIAGONAL,BEZEL,DISTANCE[,ANGLE]: inches, mm and cm above 0 (bezel 0 or more) and auto or 0 to \
                             90 degrees";
                triple = Some(flag.parsed(needs, Rig::parse)?);
            }
            "--curved" => {
                let needs = "DIAGONAL,RADIUS,DISTANCE: inches, mm and cm above 0, the diagonal under half the circle";
                curved = Some(flag.parsed(needs, Curved::parse)?);
            }
            "--screen-aspect" => a.screen_aspect = Some(flag.parsed("W:H or a decimal above 0", parse_aspect)?),
            "--triple-monitors" => {
                a.triple_monitors = Some(flag.parsed("three names, LEFT,CENTRE,RIGHT", |value| {
                    let names: Vec<String> = value.split(',').map(|name| name.trim().to_owned()).collect();
                    <[String; 3]>::try_from(names).ok().filter(|names| names.iter().all(|n| !n.is_empty()))
                })?);
            }
            "--hdr" => a.hdr = true,
            "--hdr-paper-white" => a.hdr_paper_white = Some(flag.within("cd/m2 (nits)", 40.0..=1000.0)?),
            "--hdr-peak" => a.hdr_peak = Some(flag.within("cd/m2 (nits)", 100.0..=10000.0)?),
            "--title" => a.title = Some(flag.text("a text")?),
            "--pause-menu" => {
                let nav = |c| match c {
                    'u' => Some(Nav::Up),
                    'd' => Some(Nav::Down),
                    'l' => Some(Nav::Left),
                    'r' => Some(Nav::Right),
                    'e' => Some(Nav::Select),
                    'b' => Some(Nav::Back),
                    _ => None,
                };
                let moves = |value: &str| value.chars().filter(|&c| c != '-').map(nav).collect();
                a.pause_menu = Some(flag.parsed("moves (u, d, l, r, e, b) or -", moves)?);
            }
            "--wipers" => a.wipers = flag.parsed("off, intermittent, continuous or auto", Switch::parse)?,
            "--save-replay" => a.save_replay = Some(flag.path("a file")?),
            "--replay" => a.replay = Some(flag.path("a file")?),
            "--ghost" => a.ghost = Some(flag.path("a ghost file")?),
            "--save-ghost" => a.save_ghost = Some(flag.path("a file")?),
            "--best-ghost" => a.best_ghost = Some(flag.path("a file")?),
            "--ghost-weather" => a.ghost_weather = ghost::parse_weather(&flag.text("eight words")?)?,
            "--video" => a.video = Some(flag.path("a path")?),
            "--video-fps" => {
                let rate = |v: &str| v.parse().ok().filter(|r: &f32| r.is_finite() && *r > 0.0);
                a.video_fps = flag.parsed("a rate per second", rate)?;
            }
            "--video-span" => {
                a.video_span = Some(flag.parsed("FROM,TO seconds with 0 <= FROM < TO", |value| {
                    let (from, to) = value.split_once(',')?;
                    let (from, to) = (from.parse::<f32>().ok()?, to.parse::<f32>().ok()?);
                    (from >= 0.0 && to > from && to.is_finite()).then_some((from, to))
                })?);
            }
            "--screenshot" => a.screenshot = Some(flag.path("a path")?),
            "--camera" => {
                let [ex, ey, ez, fx, fy, fz] = flag.parsed("six numbers, ex,ey,ez,fx,fy,fz", numbers)?;
                a.camera = Some(FreeFly::looking_along(Vec3::new(ex, ey, ez), Vec3::new(fx, fy, fz)));
            }
            "--serve" => a.serve = Some(flag.path("a socket path")?),
            "--headless" => a.headless = true,
            "--watch" => a.watch = true,
            "--edit" => a.edit = Some(flag.path("a file")?),
            "--props-index" => a.props_index = Some(flag.path("a file")?),
            "--map-data" => a.map_data = Some(flag.path("a folder")?),
            "--flyby" => a.flyby = Some(flag.parsed("three numbers, ahead,side,height", numbers)?),
            "--size" => a.size = Some(flag.parsed("WxH", parse_size)?),
            "--resolution" => a.resolution = Some(flag.parsed("WxH", parse_size)?),
            "--fov" => a.fov = flag.within("degrees", coords::FOV_RANGE_DEGREES)?.to_radians(),
            "--chase-fov" => a.chase_fov = flag.within("degrees", coords::FOV_RANGE_DEGREES)?.to_radians(),
            "--cameras" => a.cameras = Some(flag.path("a file")?),
            "--view" => {
                let names = CarView::ALL.map(CarView::name).join(", ");
                a.view = Some(flag.parsed(&format!("a view: {names}"), CarView::parse)?);
            }
            "--car" => a.car = Some(flag.text("a car name")?),
            "--rsf-car" => a.rsf_car = Some(flag.text("a pack or an id")?),
            "--car-year" => a.car_year = Some(flag.number("a year")?),
            "--tyre" => a.tyre = Some(flag.within("a tyre", 0..=6)?),
            "--tyres" => a.tyres_ours = flag.one_of(&[true, false], |ours| if ours { "ours" } else { "model" })?,
            "--car-pack" | "--car-spec" | "--car-model" | "--car-bank" | "--car-volumes" | "--car-key"
            | "--car-skin" => {
                let value = flag.text("a value")?;
                assert!(a.pack_car.take(&arg, &value));
            }
            "--drive" => a.drive = Some(flag.path("a recording file")?),
            "--live" => a.live = Some(args.by_ref().collect()),
            "--bindings" => {
                let path = flag.text("a file")?;
                let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
                a.bindings = Bindings::parse(&text);
                a.ffb = ffb::Options::parse(&text);
                a.bindings_file = Some(PathBuf::from(path));
            }
            "--car-gearbox" => a.car_gearbox = Some(flag.parsed("synchro, dog or sequential", CarBox::parse_arg)?),
            "--car-lock" => a.car_lock = Some(flag.number("degrees")?),
            "--grind-sound" => a.grind_sound = Some(flag.path("a WAV")?),
            "--debug-view" => {
                debug_view = flag.parsed(&format!("a mode: {}", DebugView::MODES.join(", ")), DebugView::parse)?;
            }
            "--tone" => {
                channel_tone = flag.one_of(&[false, true], |channel| if channel { "channel" } else { "hue" })?
            }
            "--damage" => {
                let zones = damage::parse_zones(&flag.text("zone:value pairs")?);
                a.damage = Some(zones.map_err(|e| format!("--damage: {e}"))?);
            }
            "--crack" => {
                let events = damage::parse_events(&flag.text("code:index pairs")?);
                a.cracks = events.map_err(|e| format!("--crack: {e}"))?;
            }
            "--mirrors" => {
                // 1, 2 and 3 are the rate of before `--reflection-rate`: on, at that rate.
                (mirrors, mirrors_rate) = flag.parsed("on or off", |value| match value {
                    "on" => Some((true, None)),
                    "off" => Some((false, None)),
                    _ => named(&Rate::ALL, Rate::name, value).map(|rate| (true, Some(rate))),
                })?;
            }
            "--reflection-rate" => reflection_rate = Some(flag.one_of(&Rate::ALL, Rate::name)?),
            "--reflection-res" => reflection_scale = Some(flag.one_of(&ReflectionScale::ALL, ReflectionScale::name)?),
            "--anti-aliasing" => anti_aliasing = flag.one_of(&AntiAliasing::ALL, AntiAliasing::name)?,
            "--reflections" => reflections = flag.one_of(&Reflections::ALL, Reflections::name)?,
            "--detail" => detail = flag.one_of(&Detail::ALL, Detail::name)?,
            "--cockpit-lighting" => cockpit_lighting = flag.one_of(&CockpitLighting::ALL, CockpitLighting::name)?,
            "--enhance" => {
                enhance = flag.parsed(&format!("a list of all or {}", Enhance::NAMES.join(", ")), Enhance::parse)?;
            }
            "--no-relight" => a.relight = false,
            "--clock" => {
                a.clock = Some(flag.parsed("HH:MM", |value| {
                    let (h, m) = value.split_once(':')?;
                    Some(h.parse::<f32>().ok()? + m.parse::<f32>().ok()? / 60.0)
                })?);
            }
            "--sun" => a.sun = Some(flag.one_of(&Moment::ALL, Moment::word)?),
            "--time" => a.time = flag.number("seconds")?,
            "--render-scale" => a.render_scale = flag.within("a share", 0.25..=1.0)?,
            "--present" => a.present = flag.parsed("mailbox, fifo or immediate", Present::parse)?,
            "--pacing" => a.pacing = flag.on_off()?,
            "--max-fps" => {
                a.max_fps = Some(flag.parsed("a rate, 10 or more", |v| v.parse().ok().filter(|r: &f32| *r >= 10.0))?);
            }
            "--frames" => a.frames = flag.number("a count")?,
            "--profile" => a.profile = true,
            "--perf-log" => a.perf_log = Some(flag.path("a folder")?),
            "--sequence" => a.sequence = flag.number("a count")?,
            "--sequence-step" => a.sequence_step = flag.number("a count")?,
            "--textures" => a.textures = Some(flag.path("a pack folder")?),
            "--upscale-textures" => a.upscale = Some(flag.path("the upscaler's folder")?),
            "--cache" => a.cache = Some(flag.path("a folder")?),
            "--no-sound" => a.sound = false,
            "--volumes" => {
                let volumes = rbr_sound::Volumes::parse(&flag.text("O,C,E,G,R,K,S")?);
                a.volumes = volumes.map_err(|e| format!("--volumes {e}"))?;
            }
            "--spatial" => a.spatial = flag.one_of(&Listening::ALL, Listening::name)?,
            "--intercom" => a.intercom = flag.on_off()?,
            "--no-codriver" => a.codriver = false,
            "--default-bank" => a.default_bank = true,
            name if rbr_sound::custom_codriver::Choice::FLAGS.contains(&name) => {
                choice.set(name, flag.text("a value")?)
            }
            "--no-hud" => a.hud.show = false,
            "--mph" => a.hud.mph = true,
            "--fps" => a.hud.fps = true,
            "--pace-stack" => a.hud.stack = flag.within("notes", 0..=STACK_MAX)?,
            "--pace-card" => a.hud.card.mode = flag.one_of(&CardMode::ALL, CardMode::name)?,
            "--pace-card-scale" => a.hud.card.scale = flag.within("percent", CARD_SCALES)?,
            "--hud-hide" => a.hud.parts = a.hud.parts.with(&flag.text("a list of HUD parts")?, false)?,
            "--hud-show" => a.hud.parts = a.hud.parts.with(&flag.text("a list of HUD parts")?, true)?,
            "--hud-layout" => {
                let scale = a.hud.layout.scale;
                a.hud.layout = Layout { scale, ..Layout::parse(&flag.text("PART:X,Y;...")?)? };
            }
            "--hud-scale" => a.hud.layout.scale = flag.within("percent", SCALES)?,
            "--at-drive" => a.at_drive = Some(flag.path("a recording")?),
            "--at" => a.at = Some(flag.number("a step counter")?),
            "--at-periods" => {
                a.at_periods = flag.parsed("a count, 1 or more", |v| v.parse().ok().filter(|n| *n >= 1))?
            }
            "--sky" => {
                a.selection.sky = Some(flag.parsed("a weather row (54O_E_lightrain_heavycloud)", Sky::parse)?);
            }
            "--ambient" => a.ambient = Some(flag.within("a share of the sky's light", 0.0..=2.0)?),
            "--fog" => a.fog = Some(flag.parsed("off, light or heavy", Fog::parse)?),
            "--precipitation" => a.precipitation = Some(flag.parsed("none, light, moderate or heavy", Rain::parse)?),
            "--clouds" => a.clouds = Some(flag.parsed("clear, partly, light or heavy", Clouds::parse)?),
            "--weather" => a.selection.weather = flag.parsed("dry, damp or wet", Weather::parse)?,
            "--wear" => a.selection.wear = flag.parsed("new, normal or worn", Wear::parse)?,
            "--birdstrike" => a.birdstrike = true,
            "--quit-after" => {
                a.quit_after = Some(flag.parsed("seconds, go+S or end+S", |value| {
                    let (seconds, from) = match value.split_once('+') {
                        Some(("go", s)) => (s, QuitFrom::Go),
                        Some(("end", s)) => (s, QuitFrom::End),
                        _ => (value, QuitFrom::Open),
                    };
                    Some((seconds.parse().ok()?, from))
                })?);
            }
            "--seed" => a.seed = flag.number("a number")?,
            "--rescue-at" => a.rescue_at = Some(flag.number("a step counter")?),
            "--recovery-at" => {
                a.recovery_at = Some(flag.parsed("STEP,left|right|stuck", |value| {
                    let (step, way) = value.split_once(',')?;
                    let side = match way {
                        "left" => Some(1.0),
                        "right" => Some(-1.0),
                        "stuck" => None,
                        _ => return None,
                    };
                    Some((step.parse().ok()?, side))
                })?);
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
    // The force model is the stepping process's (`rbr-standalone --ffb-tyres`, `--ffb-surface`, `--physics`): with
    // the tyres' the wheel maps it as a line, and on the physical car always.
    let live = a.live.as_deref().unwrap_or_default();
    let given = |flag: &str| live.iter().any(|a| a == flag);
    (a.ffb.tyres, a.ffb.surface) = (given("--ffb-tyres"), given("--ffb-surface"));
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
            // A replay brings its drive's stage, car and live command itself.
            if let Some(replay) = &args.replay {
                assert_eq!(Some(replay.as_path()), value("--replay").map(Path::new), "{name}");
                assert_eq!(args.volumes.list(), value("--volumes").unwrap(), "{name}");
                continue;
            }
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
        assert_eq!(volumes, rbr_sound::Volumes::default());
        let volumes = parse("--volumes 1,0.5,1,1,2,0,1").unwrap().volumes;
        assert_eq!(volumes.list(), "1,0.5,1,1,2,0,1");
        for bad in ["--volumes 1,1,1,1", "--volumes 1,x,1,1,1,1,1", "--volumes"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn one_listens_on_speakers_by_default() {
        assert_eq!(parse("track-54_E").unwrap().spatial, Listening::Speakers);
        assert_eq!(parse("track-54_E --spatial headphones").unwrap().spatial, Listening::Headphones);
        for bad in ["--spatial off", "--spatial"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_intercom_is_off_by_default_and_the_last_one_counts() {
        assert!(!parse("track-54_E").unwrap().intercom);
        assert!(parse("--intercom off --intercom on").unwrap().intercom);
        for bad in ["--intercom", "--intercom loud"] {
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
        assert_eq!(parse("track-54_E --sun golden").unwrap().sun, Some(Moment::Golden));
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
