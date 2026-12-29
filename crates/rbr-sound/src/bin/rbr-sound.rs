//! Renders a recorded drive's sound to a WAV, offline: the recording's control payloads go through
//! `rbr-standalone --live --boot` (as the viewer's live drive does), and each step's SND1 and PCN1 records and the
//! HUD's countdown through the models and the mixer, one physics step (7 ms) of samples per step. At the end it
//! prints each one-shot kind's made and refused requests under the sound limit (`rbr_sound::mixer::SOUND_LIMIT`).
//!
//! Usage: rbr-sound (--recording X | --replay RRP) [--stage NAME] --out WAV [--seconds S] [--camera inside|driver|chase|trackside] [--spatial speakers|headphones] [--retail] [--damage BODY,LF,RF,LB,RB]
//!        [--no-codriver] [--verge CSV] [--volumes O,C,E,G,R,K,S] [--standalone PATH] [--log CSV] [--from S] [--events CSV] [--poses CSV] [--roadside CSV] [--car N]
//!        --ngp-physics FILE [--rsf-car ID|PACK [--no-fmod] | --car-pack DIR|--car-spec FILE --car-model PATH [--car-bank PATH] [--car-volumes ...] [--car-key KEY]] [--solo LAYER] [--default-bank]
//!        [--btb SKY --stage PATH [--surface NAME]]
//!        [--codriver-mod DIR [--codriver-voice V] [--codriver-style S] [--codriver-ranges R] [--pacenotes FILE]]
//!
//! `--replay` renders a saved replay (`.rrp`) instead: its own stepping command runs it back to back, so it needs
//! the build, install and setup that drove it and takes no `--ngp-physics`; the car's bank is the replay's or, to
//! hear one drive with another car's sound, `--car-bank`'s; the weather is taken as dry and the sirens are left out.
//! The car, weather and tyre are the recording's `.auto` (`map car weather tyre`); the weather preset gives the
//! season row's rain, cloud and stage (the default `--stage`) as the standalone picks it (no `--season-row`). The WAV is stereo. `--camera` is where
//! the listener is (ours): `inside` the car (`--inside` is the same), `chase` 6 m behind and 2 m above it (the
//! default), `driver` the driver's eye (left of the car's middle), or `trackside`, standing for the replay's TV cameras: a camera 8 m beside the road 50 m ahead of the
//! car, moved on once the car is 70 m past it, which plays the replay's birds, far wind and the `.dls` siren
//! spheres. `--no-codriver` turns the pace notes off. `--volumes` gives the player's volumes: overall, the
//! co-driver, the engine, the gears, the road, the knocks and the surroundings (`rbr_sound::volumes`; default 1 each).
//! `--damage BODY,LF,RF,LB,RB` is the car's damage through the whole drive (`rbr_sound::context::Damage`: the body 0 to 1, each wheel 0
//! to 4), for the loose panels and the rims.
//! `--spatial` is what the player listens on (`rbr_sound::mixer::Listening`, default speakers).
//! `--retail` plays 1.02's own car sounds, all at the car's side, in place of the recorded rally car's (`rbr_sound::cabin`), to compare them. `--log` writes each step's voice commands as CSV (step, rpm after the slew, load, then the gain and pitch
//! of the gearbox, diff, turbo, wind and siren loops, the summed tyre, rumble and wetness gains, the first wheel's surface id, the one-shots, effects (`shot:gain@pitch`) and speech, an FMOD bank's loops and one-shots, and SND1's throttle and misfire words). `--from` starts the WAV at
//! second S of the drive (the steps before it still run). `--events` plays the scripted events of a CSV
//! (`frame,kind,x,y,z`; kind `heli`, `bird` or `call`, the frame the recording's, the point in the physics frame), as
//! `rbr-render`'s `scripted_events` example writes them. `--poses` writes the car's position and forward each step
//! (CSV), and `--roadside` plays the engine's reflections against a roadside CSV the `roadside_probe` example made
//! from them (`rbr_sound::reflections::Roadside`, ours), for A/B renders. `--standalone` is the stepping program (default: `rbr-standalone` next to this one, for a replay the one it was driven by). `--ngp-physics` (required) drives
//! under NGP's physics (`rbr-standalone --ngp-physics`; the viewer's 7 ms frames, so a step of sound is still 7 ms)
//! and `--car` replaces the `.auto`'s car, for NGP's own cars. `--rsf-car` drives an RSF car under NGP
//! (`rbr-standalone --rsf-car`) in slot 5 with its FMOD bank's sound (`rbr_sound::fmod`; `RBR_RSF`'s
//! `AudioFMOD/`), or without one the generated default bank (`rbr_sound::default_bank`), as the viewer plays it;
//! `--no-fmod` plays slot 5's retail sound instead, the 1.02 reference for A/B renders; `--car-pack`
//! with `--car-model`, `--car-bank` and `--car-key` drives a pack car the launcher resolved; `--car-spec`
//! with `--car-model` (and its bank/key) drives a spec car the same way, in slot 5: without a bank it plays the
//! generated default bank from the spec's core (`EngineParams::for_spec`).
//! `--codriver-mod`
//! calls the notes with a co-driver pack (`rbr_sound::custom_codriver`; without it the built-in pack), its Pacenote
//! plugin folder: the voice (default `PaceNote.ini`'s), the style and range set when the notes name none (default `Rbr.ini`), and the stage's note file
//! (default the stage's `.dls` keys), at the profile's default callout distance. `RBR_DATA` and `RBR_PATCH` are
//! passed on.

use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Stdio};

use rbr_formats::data::Data;
use rbr_gameplay::weather::{self, Draws, Preset, Season};
use rbr_recording::clock::{StepClock, CLK1};
use rbr_recording::damage::Damage;
use rbr_recording::hud::Hud;
use rbr_recording::live::read_records;
use rbr_recording::pose::{car_pose, CarPose};
use rbr_recording::realtime;
use rbr_recording::sound::Inputs;
use rbr_recording::{Frames, CONTROL_BYTES, HEADER_BYTES, WHEELS, WHEEL_BYTES};
use rbr_sound::cabin::Wheel;
use rbr_sound::context::{self, Context};
use rbr_sound::custom_codriver::{Choice, CustomCoDriver};
use rbr_sound::data::CarBank;
use rbr_sound::mixer::{Listening, Mixer};
use rbr_sound::places::Points;
use rbr_sound::reflections::{Roadside, Side};
use rbr_sound::voice::{Command, Loop, WheelLoop};
use rbr_sound::{Events, Models, Scene, Sky, Sphere, Volumes};
use std::collections::HashMap;

/// A recording frame's drive time in live periods: the original steps 7 ms (`rbr_recording::STEP_SECONDS`) a
/// frame, while the live boot steps the image's `MaxTimeStep` (CLK1, 1/720 s under NGP). Cumulative rounding keeps
/// the sent periods tracking whole 7 ms frames within half a substep, so the game time neither drifts nor jumps.
fn frame_periods(driven: u64, ratio: f64) -> u32 {
    ((((driven + 1) as f64) * ratio).round() - (driven as f64 * ratio).round()) as u32
}
const RATE: u32 = 44100;
/// Steps per second of the drive: 1 / `MaxTimeStep`.
const STEPS_PER_SECOND: f64 = 1.0 / rbr_recording::STEP_SECONDS as f64;

fn main() {
    if let Err(e) = run() {
        eprintln!("rbr-sound: {e}");
        process::exit(1);
    }
}

#[derive(Default)]
struct Args {
    recording: PathBuf,
    /// `--replay`: a saved replay (`.rrp`) driven in place of a recording.
    replay: Option<PathBuf>,
    stage: Option<String>,
    out: PathBuf,
    seconds: f32,
    camera: Camera,
    codriver: bool,
    /// `--verge CSV`: the body's contacts with bushes and bendable trees (the viewer's come from its roadside).
    verge: Option<PathBuf>,
    standalone: PathBuf,
    /// `--standalone` was given: a replay steps with it, not with the program it was driven by.
    standalone_given: bool,
    log: Option<PathBuf>,
    from: f32,
    events: Option<PathBuf>,
    car: Option<String>,
    /// `--btb SKY` and `--surface NAME`: a converted stage's sky map and physics surface, forwarded to the
    /// stepping command (and its weather row); a `--recording` on one needs `--stage`.
    btb: Option<u32>,
    surface: Option<String>,
    ngp_physics: PathBuf,
    rsf_car: Option<String>,
    pack_car: rbr_formats::car_pack::Flags,
    fmod: bool,
    /// `--default-bank`: a car with an FMOD bank plays the generated default bank instead (a car without one
    /// always does), for A/B renders.
    default_bank: bool,
    solo: Option<usize>,
    /// `--spatial`: what the player listens on.
    spatial: Listening,
    /// `--damage`: the car's through the whole drive.
    damage: Option<context::Damage>,
    /// `--retail`: the car without the rally car's sound (`rbr_sound::cabin`), all at its side.
    retail: bool,
    /// `--intercom`: the co-driver speaks over the helmets' intercom (`Mixer::set_intercom`).
    intercom: bool,
    volumes: Volumes,
    codriver_mod: Option<Choice>,
    poses: Option<PathBuf>,
    roadside: Option<PathBuf>,
}

fn args() -> Result<Args, String> {
    parse(std::env::args().skip(1))
}

/// `args()` of an argument list.
fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    // The command line so far; the required paths, the standalone and the co-driver mod are computed below.
    let mut args = Args { seconds: 60.0, camera: Camera::Chase, codriver: true, fmod: true, ..Args::default() };
    let (mut recording, mut out, mut ngp_physics, mut standalone) = (None, None, None, None);
    let mut choice = Choice::default();
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--recording" => recording = Some(PathBuf::from(value()?)),
            "--replay" => args.replay = Some(PathBuf::from(value()?)),
            "--stage" => args.stage = Some(value()?),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--seconds" => args.seconds = value()?.parse().map_err(|e| format!("--seconds: {e}"))?,
            "--volumes" => args.volumes = Volumes::parse(&value()?).map_err(|e| format!("--volumes {e}"))?,
            "--standalone" => standalone = Some(PathBuf::from(value()?)),
            "--inside" => args.camera = Camera::Inside,
            "--camera" => {
                args.camera = match value()?.as_str() {
                    "inside" => Camera::Inside,
                    "driver" => Camera::Driver,
                    "chase" => Camera::Chase,
                    "trackside" => Camera::Trackside { at: None, id: 0 },
                    other => return Err(format!("--camera {other}: inside, driver, chase or trackside")),
                }
            }
            "--no-codriver" => args.codriver = false,
            "--damage" => args.damage = Some(damage(&value()?)?),
            "--retail" => args.retail = true,
            "--intercom" => args.intercom = true,
            "--spatial" => {
                let v = value()?;
                args.spatial = Listening::parse(&v).ok_or_else(|| format!("--spatial {v}: speakers or headphones"))?;
            }
            "--verge" => args.verge = Some(PathBuf::from(value()?)),
            "--log" => args.log = Some(PathBuf::from(value()?)),
            "--events" => args.events = Some(PathBuf::from(value()?)),
            "--poses" => args.poses = Some(PathBuf::from(value()?)),
            "--roadside" => args.roadside = Some(PathBuf::from(value()?)),
            "--car" => args.car = Some(value()?),
            "--btb" => args.btb = Some(value()?.parse().map_err(|e| format!("--btb: {e}"))?),
            "--surface" => args.surface = Some(value()?),
            "--ngp-physics" => ngp_physics = Some(PathBuf::from(value()?)),
            "--rsf-car" => args.rsf_car = Some(value()?),
            flag @ ("--car-pack" | "--car-spec" | "--car-model" | "--car-bank" | "--car-volumes" | "--car-key") => {
                let v = value()?;
                assert!(args.pack_car.take(flag, &v));
            }
            "--no-fmod" => args.fmod = false,
            "--default-bank" => args.default_bank = true,
            "--solo" => {
                let name = value()?;
                args.solo = Some(
                    rbr_sound::mixer::LAYERS
                        .iter()
                        .position(|&l| l == name)
                        .ok_or_else(|| format!("--solo {name}: one of {}", rbr_sound::mixer::LAYERS.join(", ")))?,
                )
            }
            "--from" => args.from = value()?.parse().map_err(|e| format!("--from: {e}"))?,
            flag if Choice::FLAGS.contains(&flag) => choice.set(flag, value()?),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    // A replay names its drive and physics itself.
    let or_replay = |path: Option<PathBuf>, missing: &str| match path {
        None if args.replay.is_none() => Err(missing.to_owned()),
        path => Ok(path.unwrap_or_default()),
    };
    args.recording = or_replay(recording, "--recording or --replay is required")?;
    args.out = out.ok_or("--out is required")?;
    args.ngp_physics = or_replay(ngp_physics, "--ngp-physics is required (ReRBR steps NGP physics only)")?;
    args.standalone_given = standalone.is_some();
    args.standalone = match standalone {
        Some(path) => path,
        None => std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name(format!("rbr-standalone{}", std::env::consts::EXE_SUFFIX)),
    };
    if args.rsf_car.is_some() || args.pack_car.pack.is_some() || args.pack_car.spec.is_some() {
        args.car = Some(rbr_formats::car_pack::SLOT.to_string());
    }
    // A replay names its car, so `--car-bank` stands alone beside it.
    if args.replay.is_none() {
        args.pack_car.check(args.rsf_car.is_some())?;
    }
    args.codriver_mod = choice.resolve();
    Ok(args)
}

/// `--damage`'s `BODY,LF,RF,LB,RB`.
fn damage(value: &str) -> Result<context::Damage, String> {
    let read = || {
        let (body, tyres) = value.split_once(',')?;
        let tyres = tyres.split(',').map(|t| t.parse().ok()).collect::<Option<Vec<u8>>>()?;
        Some(context::Damage { body: body.parse().ok()?, tyres: tyres.try_into().ok()? })
    };
    read().ok_or_else(|| format!("--damage {value}: BODY,LF,RF,LB,RB"))
}

/// A pack car's default-bank params: an RSF car's from its install, a spec car's from its core, else the
/// `--car-pack` pack and model.
fn default_params(args: &Args) -> Result<rbr_sound::default_bank::EngineParams, String> {
    use rbr_sound::default_bank::EngineParams;
    if let Some(key) = &args.rsf_car {
        let root = std::env::var_os("RBR_RSF").map(PathBuf::from).ok_or("RBR_RSF is not set")?;
        return EngineParams::for_rsf(&root, key);
    }
    if let Some(spec) = &args.pack_car.spec {
        return EngineParams::for_spec_file(spec);
    }
    let pack = args.pack_car.pack.as_deref().ok_or("no pack car")?;
    let model = args.pack_car.model.as_deref().ok_or("--car-pack needs --car-model")?;
    EngineParams::for_pack_model(pack, model)
}

/// The roadside of a `--roadside` CSV (`rbr-render`'s `roadside_probe` example), by step: the car's left, right and
/// overhead as `distance,size,hardness` each.
fn read_roadside(path: &Path) -> Result<HashMap<usize, Roadside>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = HashMap::new();
    for line in text.lines().skip(1) {
        let v: Vec<f32> =
            line.split(',').map(|f| f.parse().map_err(|e| format!("{line}: {e}"))).collect::<Result<_, _>>()?;
        let [step, rest @ ..] = v.as_slice() else { continue };
        let side = |i: usize| Side { distance: rest[i], size: rest[i + 1], hardness: rest[i + 2] };
        if rest.len() == 9 {
            out.insert(*step as usize, Roadside { sides: [side(0), side(3)], overhead: side(6) });
        }
    }
    Ok(out)
}

/// The car's roadside (its own left and right, facing `forward`) as a listener with right `right` hears it.
fn heard(roadside: Roadside, forward: [f32; 3], right: [f32; 3]) -> Roadside {
    let car = right_of(forward);
    if car[0] * right[0] + car[1] * right[1] < 0.0 {
        Roadside { sides: [roadside.sides[1], roadside.sides[0]], ..roadside }
    } else {
        roadside
    }
}

/// The scripted events of an `--events` CSV, by recording frame.
fn read_events(path: &Path) -> Result<HashMap<usize, Events>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut events: HashMap<usize, Events> = HashMap::new();
    for line in text.lines().skip(1) {
        let cells: Vec<&str> = line.split(',').collect();
        let [frame, kind, x, y, z] = cells[..] else { return Err(format!("{}: bad line {line}", path.display())) };
        let number = |s: &str| s.parse::<f32>().map_err(|e| format!("{line}: {e}"));
        let at = [number(x)?, number(y)?, number(z)?];
        let entry = events.entry(frame.parse().map_err(|e| format!("{line}: {e}"))?).or_default();
        match kind {
            "heli" => entry.helicopter = Some(at),
            "bird" => entry.birdstrikes.push(at),
            "call" => entry.rescue_called = true,
            other => return Err(format!("{}: unknown event {other}", path.display())),
        }
    }
    Ok(events)
}

/// The `.auto`'s map, car, weather and tyre words.
fn auto(recording: &Path) -> Result<[String; 4], String> {
    let path = recording.with_extension("auto");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let words: Vec<&str> = text.split_whitespace().collect();
    match words[..] {
        [map, car, weather, tyre, ..] => Ok([map, car, weather, tyre].map(str::to_owned)),
        _ => Err(format!("{}: needs map car weather tyre", path.display())),
    }
}

/// The rain and cloud of the season row the standalone picks for weather preset `preset` on `map`, and its stage.
/// With `--btb SKY` (a converted stage, which has no weather row of its own) the sky map's rows stand in for the
/// converted map's, its own Good and Bad weathers first, as the standalone's boot does
/// (`rbr_standalone::race::race_weather`).
fn sky(map: u32, preset: u32, btb: Option<u32>, stage: Option<&str>) -> Result<(Sky, String), String> {
    let preset = Preset::from_id(preset).ok_or(format!("weather {preset}: 0 good, 1 random or 2 bad"))?;
    let season = match btb {
        Some(sky_map) => {
            let stage = stage.ok_or("--btb needs --stage")?;
            let [good, bad] = rbr_btb::stage::own_weather(stage);
            Season::of_btb(&Season::load(), map, sky_map).with_own(map, good.as_deref(), bad.as_deref())
        }
        None => Season::load(),
    };
    let draws = Draws { row: None, wear: u32::from(preset == Preset::Random) };
    let weather = weather::quick_race(&season, map, preset, draws)?;
    let sky = weather.row.map(|k| season.rows[k]).map_or(Sky::default(), |r| Sky::from_weather(r.preset, r.cloud));
    Ok((sky, weather.stage()))
}

/// The stage's `.dls` table-6 spheres (none when the file is missing). A converted stage is a path (`--btb`): its
/// own file beside it.
fn spheres(data: &Data, stage: &str) -> Result<Vec<Sphere>, String> {
    let own = PathBuf::from(format!("{stage}.dls"));
    let found =
        if own.is_absolute() { own.is_file().then_some(own) } else { data.resolve(&format!("Maps/{stage}.dls")) };
    let Some(path) = found else { return Ok(Vec::new()) };
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dls = rbr_formats::dls::parse(&bytes).map_err(|e| format!("{stage}.dls: {e}"))?;
    Ok(dls.spheres.iter().map(|s| Sphere { center: s.center, radius: s.radius }).collect())
}

/// Where the listener is (ours; see the module docs).
#[derive(Debug, Clone, Copy, Default)]
enum Camera {
    Inside,
    /// The driver's eye, moving with the car ([`DRIVER`]).
    Driver,
    #[default]
    Chase,
    /// The trackside camera's position and id.
    Trackside {
        at: Option<[f32; 3]>,
        id: u32,
    },
}

const UP: [f32; 3] = [0.0, 0.0, 1.0];
/// The driver's eye in the car's frame, m right, up and forward of its centre of mass (a left-hand drive car's, about
/// where the retail `Cam_internal`s put it).
const DRIVER: [f32; 3] = [-0.35, 0.55, -0.3];
const TRACKSIDE_AHEAD: f32 = 50.0;
const TRACKSIDE_SIDE: f32 = 8.0;
const TRACKSIDE_PAST: f32 = 70.0;

fn add(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

/// `forward x up`, flattened and unit (the physics frame is right-handed, z up).
fn right_of(forward: [f32; 3]) -> [f32; 3] {
    let r = [forward[1] * UP[2] - forward[2] * UP[1], forward[2] * UP[0] - forward[0] * UP[2], 0.0];
    let n = (r[0] * r[0] + r[1] * r[1]).sqrt().max(1e-6);
    [r[0] / n, r[1] / n, 0.0]
}

/// The car's right, up and forward (`rbr_recording::pose`: it drives along its -y, z up).
fn body(pose: &CarPose) -> [[f32; 3]; 3] {
    [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]].map(|axis| pose.rotate(axis))
}

impl Camera {
    /// The scene for the car at `pose`, moving the trackside camera on when the car has passed it.
    fn scene(&mut self, pose: &CarPose) -> Scene {
        let forward = pose.forward();
        let base = Scene { car: pose.position, velocity: pose.velocity, body: body(pose), ..Scene::default() };
        match self {
            Camera::Inside => Scene { listener: pose.position, right: right_of(forward), ..base },
            Camera::Driver => {
                let [right, up, ahead] = base.body;
                let eye = add(add(add(pose.position, right, DRIVER[0]), up, DRIVER[1]), ahead, DRIVER[2]);
                Scene { listener: eye, right, up, ..base }
            }
            Camera::Chase => Scene {
                listener: add(add(pose.position, forward, -6.0), UP, 2.0),
                right: right_of(forward),
                inside: false,
                ..base
            },
            Camera::Trackside { at, id } => {
                let far = |p: [f32; 3]| {
                    let d = add(pose.position, p, -1.0);
                    let behind = d[0] * forward[0] + d[1] * forward[1] + d[2] * forward[2] > 0.0;
                    behind && (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() > TRACKSIDE_PAST
                };
                if at.is_none_or(far) {
                    let ahead = add(pose.position, forward, TRACKSIDE_AHEAD);
                    *at = Some(add(add(ahead, right_of(forward), TRACKSIDE_SIDE), UP, 2.0));
                    *id += 1;
                }
                let listener = at.unwrap_or(pose.position);
                let look = add(pose.position, listener, -1.0);
                Scene {
                    listener,
                    right: right_of(look),
                    inside: false,
                    replay: true,
                    camera: *id,
                    tracking: false,
                    ..base
                }
            }
        }
    }
}

/// One answer's sound inputs, car pose, physics substeps (0 for a frame of the countdown), payload periods and
/// step clock (CLK1: the image's step and the load settle's steps).
type Answer = (Option<Inputs>, Option<CarPose>, u32, u32, Option<StepClock>);

/// Reads one answer of the live process and returns its sound inputs, the car's pose and its substeps, or `None` at
/// the end of the stream.
fn read_answer(reader: &mut impl Read) -> Result<Option<Answer>, String> {
    let mut header = [0u8; HEADER_BYTES];
    // A replay's real-time stream has a step record (STP1) for each step between its answers: skipped.
    loop {
        match reader.read_exact(&mut header[..4]) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e.to_string()),
        }
        if header[..4] != realtime::STP1 {
            break;
        }
        reader.read_exact(&mut [0; realtime::STEP_BYTES]).map_err(|e| e.to_string())?;
    }
    reader.read_exact(&mut header[4..]).map_err(|e| e.to_string())?;
    let substeps = u32::from_le_bytes(header[12..16].try_into().unwrap());
    let car_bytes = u32::from_le_bytes(header[16..20].try_into().unwrap()) as usize;
    let mut frame = vec![0u8; CONTROL_BYTES + car_bytes + WHEELS * WHEEL_BYTES];
    reader.read_exact(&mut frame).map_err(|e| e.to_string())?;
    let car = &frame[CONTROL_BYTES..CONTROL_BYTES + car_bytes];
    let hud = Hud::read(reader).map_err(|e| format!("HUD record: {e}"))?;
    Damage::read(reader).map_err(|e| format!("damage record: {e}"))?;
    let records = read_records(reader).map_err(|e| format!("records: {e}"))?;
    let mut count = [0u8; 4];
    reader.read_exact(&mut count).map_err(|e| e.to_string())?;
    let count = u32::from_le_bytes(count) as usize;
    std::io::copy(&mut reader.by_ref().take(32 * count as u64), &mut std::io::sink()).map_err(|e| e.to_string())?;
    let periods = frame[..CONTROL_BYTES].try_into().ok().and_then(|p| rbr_recording::input::Payload::read(p).ok());
    let clock = records.iter().find(|(tag, _)| *tag == CLK1).and_then(|(_, body)| StepClock::read_body(body).ok());
    Ok(Some((Inputs::from_records(&records, &hud), car_pose(car), substeps, periods.map_or(1, |p| p.periods()), clock)))
}

/// The load and the loops' and one-shots' columns of a `--log` line.
fn log_line(inputs: &Inputs, commands: &[Command], fmod: Option<&rbr_sound::fmod::FmodCar>) -> String {
    let load = rbr_sound::engine::EngineNoise::from_payload(&inputs.sound.engine, inputs.ngp.min_rpm).load;
    let mut cells = vec![load.to_string()];
    for voice in [Loop::Gearbox, Loop::Diff, Loop::Turbo, Loop::Wind, Loop::Siren] {
        let (gain, pitch) = commands
            .iter()
            .find_map(|c| match *c {
                Command::Loop { voice: v, gain, pitch } if v == voice => Some((gain, pitch)),
                _ => None,
            })
            .unwrap_or_default();
        cells.extend([gain.to_string(), pitch.to_string()]);
    }
    let tyres: f32 = commands
        .iter()
        .map(|c| match c {
            Command::Tyre { gain, .. } => *gain,
            _ => 0.0,
        })
        .sum();
    cells.push(tyres.to_string());
    for voice in [WheelLoop::Rumble, WheelLoop::Wetness] {
        let sum: f32 = commands
            .iter()
            .map(|c| match *c {
                Command::WheelLoop { voice: v, gain, .. } if v == voice => gain,
                _ => 0.0,
            })
            .sum();
        cells.push(sum.to_string());
    }
    cells.push(inputs.sound.tyres[0][0x14].to_string());
    let shots: Vec<String> = commands
        .iter()
        .filter_map(|c| match c {
            Command::Shot { shot, gain } | Command::WheelShot { shot, gain, .. } => Some(format!("{shot:?}:{gain}")),
            Command::Effect { shot, gain, pitch, .. }
            | Command::Hit { shot, gain, pitch, .. }
            | Command::HitAt { shot, gain, pitch, .. } => Some(format!("{shot:?}:{gain}@{pitch}")),
            Command::Extra { extra, gain, pitch, .. } => Some(format!("{extra:?}:{gain}@{pitch}")),
            Command::Crash { layer, index, gain, pitch, .. } => Some(format!("{layer:?}({index}):{gain}@{pitch}")),
            Command::Speech(speech) => Some(format!("{speech:?}")),
            Command::StopSpeech => Some("StopSpeech".to_owned()),
            _ => None,
        })
        .collect();
    cells.push(shots.join(" "));
    // The FMOD bank's wheel, transmission and engine loops (summed gains) and gear and backfire one-shots
    // (slot:gain), by slot role.
    let (mut wheel, mut trans, mut engine) = (0.0f32, 0.0f32, 0.0f32);
    let (mut gear, mut backfire) = (Vec::new(), Vec::new());
    if let Some(car) = fmod {
        use rbr_sound::fmod::Role;
        for c in commands {
            match *c {
                Command::FmodLoop { slot, gain, .. } => {
                    let role = car.slots.get(usize::from(slot)).map(|s| s.role);
                    match role {
                        Some(Role::Wheel(_)) => wheel += gain,
                        Some(Role::Transmission) => trans += gain,
                        Some(Role::Engine(_)) => engine += gain,
                        _ => {}
                    }
                }
                Command::FmodShot { slot: Some(slot), gain, .. } => {
                    match car.slots.get(usize::from(slot)).map(|s| s.role) {
                        Some(Role::Gear(_)) => gear.push(format!("{slot}:{gain}")),
                        Some(Role::Backfire(_)) => backfire.push(format!("{slot}:{gain}")),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
    cells.extend([wheel.to_string(), trans.to_string(), engine.to_string(), gear.join(" "), backfire.join(" ")]);
    // SND1's throttle and misfire words, the speed, and the struts' velocities and last bump-stop hits.
    let sound = &inputs.sound;
    cells.extend([sound.engine_f32(1), sound.engine_f32(4), sound.speed].map(|v| v.to_string()));
    cells.extend(sound.strut_velocity.map(|v| v.to_string()));
    cells.extend(sound.dampers.map(|d| f32::from_bits(d[2]).to_string()));
    // The cabin's ground: the wheels' mean share of loose stone and of snow, the fastest slide, and the wheels off it.
    let wheels = commands.iter().find_map(|c| if let Command::Cabin(step) = c { Some(step.wheels) } else { None });
    let wheels = wheels.unwrap_or_default();
    let mean = |of: fn(&Wheel) -> f32| wheels.iter().map(of).sum::<f32>() / 4.0;
    let slide = wheels.iter().fold(0.0, |most: f32, w| most.max(w.slide));
    let air = inputs.sound.tyres.iter().filter(|wheel| wheel[0x17] == 0).count() as f32;
    cells.extend([mean(|w| w.loose), mean(|w| w.snow), slide, air].map(|v| v.to_string()));
    cells.join(",")
}

fn run() -> Result<(), String> {
    let args = args()?;
    let data = Data::from_env().ok_or("RBR_DATA is not set")?;
    let mut args = args;
    if let Some(replay) = args.replay.clone() {
        let drive = replay_drive(&replay, &args.standalone.clone(), args.standalone_given, &mut args.pack_car)?;
        return render(&args, &data, drive);
    }
    let [map, car, weather, tyre] = auto(&args.recording)?;
    let car = args.car.clone().unwrap_or(car);
    let car_index: u32 = car.parse().map_err(|e| format!("car {car}: {e}"))?;
    let map: u32 = map.parse().map_err(|e| format!("map {map}: {e}"))?;
    let preset: u32 = weather.parse().map_err(|e| format!("weather {weather}: {e}"))?;
    let (sky, weather_stage) = sky(map, preset, args.btb, args.stage.as_deref())?;
    let stage = args.stage.clone().unwrap_or(weather_stage);
    eprintln!("rbr-sound: {stage}, rain {}, cloud {}", sky.rain, sky.cloud);
    let bytes = std::fs::read(&args.recording).map_err(|e| format!("{}: {e}", args.recording.display()))?;
    // The load settle the live boot runs itself: the recording's leading `StepForward(40)` frames (four under
    // 1.02, more under NGP) carry no drive.
    let (mut settled, mut payloads) = (0usize, Vec::new());
    for frame in Frames::new(&bytes) {
        let frame = frame.map_err(|e| e.to_string())?;
        if payloads.is_empty() && frame.substeps != 1 {
            settled += 1;
            continue;
        }
        payloads.push(frame.control);
    }
    drop(bytes);

    let mut command = process::Command::new(&args.standalone);
    // An RSF or pack car races slot 5 by construction (`--rsf-car`, `--car-pack`), so the standalone takes no
    // `--car` for it (it rejects the two together); a retail car is named as ever.
    command.args(["--live", "--boot", "--stage", &stage, "--weather", &weather, "--tyre", &tyre]);
    if let Some(btb) = args.btb {
        command.args(["--btb", &btb.to_string()]);
    }
    if let Some(surface) = &args.surface {
        command.args(["--surface", surface]);
    }
    if args.rsf_car.is_none() && args.pack_car.pack.is_none() && args.pack_car.spec.is_none() {
        command.args(["--car", &car]);
    }
    command.args(["--frames", "-"]);
    command.arg("--ngp-physics").arg(&args.ngp_physics);
    if let Some(key) = &args.rsf_car {
        command.args(["--rsf-car", key]);
    }
    command.args(args.pack_car.argv());
    let spheres = spheres(&data, &stage)?;
    render(&args, &data, Drive { car_index, sky, spheres, payloads: Some(payloads), settled, command, stage })
}

/// What [`render`] drives: the car's sound slot, the weather, the stage's siren spheres and name, the stepping
/// command and the payloads fed to it (`None` for a replay, which the command steps by itself).
struct Drive {
    car_index: u32,
    sky: Sky,
    spheres: Vec<Sphere>,
    payloads: Option<Vec<[u8; CONTROL_BYTES]>>,
    /// The recording's leading settle frames, skipped from its payloads (0 for a replay).
    settled: usize,
    command: process::Command,
    stage: String,
}

/// The body's contacts of a `--verge` CSV (`rbr-render`'s `verge_probe` example), by step: `step,id,depth,density,
/// branches,x,y,z` a contact.
fn read_verge(path: &Path) -> Result<HashMap<usize, Vec<rbr_sound::verge::Touch>>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out: HashMap<usize, Vec<rbr_sound::verge::Touch>> = HashMap::new();
    for line in text.lines().skip(1) {
        let v: Vec<f32> =
            line.split(',').map(str::parse).collect::<Result<_, _>>().map_err(|e| format!("{line}: {e}"))?;
        let [step, id, depth, density, branches, x, y, z] = v[..] else { return Err(format!("{line}: 8 fields")) };
        let touch = rbr_sound::verge::Touch { id: id as u32, at: [x, y, z], depth, density, branches: branches != 0.0 };
        out.entry(step as usize).or_default().push(touch);
    }
    Ok(out)
}

/// A replay's drive: its own stepping command (the viewer arguments after `--live`) run back to back, the car
/// its `--car` or the pack car's slot, its pack flags taken into `pack_car` (whose own bank wins). The weather is dry
/// and the sirens are left out.
fn replay_drive(
    replay: &Path,
    standalone: &Path,
    given: bool,
    pack_car: &mut rbr_formats::car_pack::Flags,
) -> Result<Drive, String> {
    let file = std::fs::File::open(replay).map_err(|e| format!("{}: {e}", replay.display()))?;
    let viewer = rbr_recording::replay::read_args(BufReader::new(file))?;
    let drive = rbr_recording::replay::DriveArgs::split(&viewer).command.ok_or("the replay has no --live command")?;
    let [program, live @ ..] = drive else { return Err("the replay's --live command is empty".into()) };
    let mut car_index = rbr_formats::car_pack::SLOT;
    let asked = pack_car.bank.clone();
    for pair in live.windows(2) {
        if pair[0] == "--car" {
            car_index = pair[1].parse().map_err(|e| format!("the replay's car {}: {e}", pair[1]))?;
        }
        pack_car.take(&pair[0], &pair[1]);
    }
    pack_car.bank = asked.or(pack_car.bank.take());
    // The program it was driven by, or `--standalone` when given or when that build is gone (a removed worktree).
    let program = if !given && Path::new(program).exists() {
        PathBuf::from(program)
    } else {
        eprintln!("rbr-sound: stepping with {}, not {program}", standalone.display());
        standalone.to_owned()
    };
    let mut command = process::Command::new(program);
    command.args(live).arg("--replay").arg(replay).args(["--replay-pace", "free"]);
    let stage = live.windows(2).find(|p| p[0] == "--stage").map(|p| p[1].clone()).unwrap_or_default();
    // No recording payloads: `--events` indices keep their previous origin.
    Ok(Drive { car_index, sky: Sky::default(), spheres: Vec::new(), payloads: None, settled: 4, command, stage })
}

/// Steps `drive` and renders its sound.
fn render(args: &Args, data: &Data, drive: Drive) -> Result<(), String> {
    let Drive { car_index, sky, spheres, payloads, settled, mut command, stage } = drive;
    let steps = (f64::from(args.seconds) * STEPS_PER_SECOND) as usize;
    let bank = CarBank::load(data, car_index)?;
    let mut models = Models::new(&bank, sky, spheres);
    models.codriver.muted = !args.codriver;
    models.cabin = !args.retail;
    models.set_context(Context { damage: args.damage, ..Context::default() });
    models.car.synchro = args.pack_car.spec.as_deref().is_some_and(rbr_sound::car::synchro);
    models.engine =
        args.pack_car.spec.as_deref().and_then(|spec| rbr_sound::default_bank::EngineParams::for_spec_file(spec).ok());
    // The model's own `.ini`, beside it.
    if let Some(ini) = args.pack_car.model.as_ref().and_then(|model| std::fs::read(model.with_extension("ini")).ok()) {
        models.set_points(Points::read(&String::from_utf8_lossy(&ini)));
    }
    if let Some(choice) = &args.codriver_mod {
        let callout_time = rbr_gameplay::markers::MarkerSettings::default().callout_distance;
        let mut custom = CustomCoDriver::load(data, &stage, choice, callout_time)?;
        custom.muted = !args.codriver;
        eprintln!("rbr-sound: co-driver {} ({} samples)", choice.voice()?, custom.samples().len());
        models.custom = Some(custom);
    }
    let mut camera = args.camera;
    let mut scene = Scene::default();
    let mut mixer = Mixer::new(&bank, RATE, args.volumes);
    mixer.solo = args.solo;
    mixer.listen((!args.retail).then_some(args.spatial));
    mixer.set_intercom(args.intercom);
    if let Some(custom) = &models.custom {
        mixer.set_voice(custom.samples());
    }
    // The pack car's FMOD bank: `--car-bank`'s, else the RSF install's for `--rsf-car` (`--default-bank`
    // skips it: the generated bank plays instead, for A/B renders).
    let bank = if args.default_bank {
        None
    } else {
        match (&args.pack_car.bank, args.rsf_car.as_deref().filter(|_| args.fmod)) {
            (Some(bank), _) => Some(bank.clone()),
            (None, Some(key)) => {
                let root = std::env::var_os("RBR_RSF").map(PathBuf::from);
                rbr_formats::rsf::select(data.clone(), key, root.as_deref())?.audio_bank
            }
            (None, None) => None,
        }
    };
    if let Some(path) = bank {
        let mut fmod = rbr_sound::fmod::FmodCar::load(&path)?;
        fmod.set_volumes(args.pack_car.volumes.unwrap_or_default());
        if !args.retail {
            fmod.clear_engine();
        }
        eprintln!("rbr-sound: {} ({} slots, {} recordings)", path.display(), fmod.slots.len(), fmod.waves.len());
        mixer.set_fmod(fmod.loop_waves(), fmod.waves.clone(), &fmod.buses);
        models.fmod = Some(fmod);
    }
    // A pack or RSF car without an FMOD bank plays the generated default bank, install or not (`--default-bank`
    // forces it on a bank car too; `--no-fmod` keeps slot 5's retail sound, the 1.02 reference: both A/B renders).
    if args.fmod
        && (models.fmod.is_none() || args.default_bank)
        && (args.rsf_car.is_some() || args.pack_car.pack.is_some() || args.pack_car.spec.is_some())
    {
        match default_params(args) {
            Ok(params) => match rbr_sound::default_bank::car(&params) {
                Ok(mut car) => {
                    car.set_volumes(args.pack_car.volumes.unwrap_or_default());
                    if !args.retail {
                        car.clear_engine();
                    }
                    eprintln!("rbr-sound: default engine bank ({params:?})");
                    mixer.set_fmod(car.loop_waves(), car.waves.clone(), &car.buses);
                    models.fmod = Some(car);
                }
                Err(e) => eprintln!("rbr-sound: no default engine bank: {e}"),
            },
            Err(e) => eprintln!("rbr-sound: no default engine bank: {e}"),
        }
    }

    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", args.standalone.display()))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    if payloads.is_some() {
        stdin.write_all(&realtime::LOG_MAGIC).map_err(|e| e.to_string())?;
    } else {
        // The real-time protocol's start: an input, answered with the first frame, and the clock's go.
        for tag in [realtime::INPUT, realtime::RESUME] {
            let payload = rbr_recording::input::Input::default().to_bytes();
            let message = realtime::Message { tag, seq: 0, payload };
            stdin.write_all(&message.to_bytes()).map_err(|e| e.to_string())?;
        }
        stdin.flush().map_err(|e| e.to_string())?;
    }
    let mut reader = BufReader::new(child.stdout.take().ok_or("no stdout")?);
    let spec =
        hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(&args.out, spec).map_err(|e| e.to_string())?;
    // A step is 308.7 samples: each block ends at its step's end, rounded, so the blocks keep to the drive's time.
    let sample_at = |step: usize| (step as f64 * f64::from(RATE) / STEPS_PER_SECOND).round() as usize;
    let mut block = Vec::new();
    let mut answered = 0;
    let mut peak = 0.0f32;
    let (mut busy, mut rendered) = (std::time::Duration::ZERO, 0usize);
    let mut log = match &args.log {
        Some(path) => {
            let mut file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
            writeln!(
                file,
                "step,rpm,load,gearbox_gain,gearbox_pitch,diff_gain,diff_pitch,turbo_gain,turbo_pitch,wind_gain,wind_pitch,\
                 siren_gain,siren_pitch,tyres,rumble,wetness,surface,shots,fmod_wheel,fmod_trans,fmod_engine,fmod_gear,fmod_backfire,throttle,misfire,\
                 speed,strut_0,strut_1,strut_2,strut_3,bump_0,bump_1,bump_2,bump_3,loose,snow,slide,air"
            )
            .map_err(|e| e.to_string())?;
            Some(std::io::BufWriter::new(file))
        }
        None => None,
    };
    let from = (f64::from(args.from) * STEPS_PER_SECOND) as usize;
    let events = args.events.as_deref().map(read_events).transpose()?.unwrap_or_default();
    let roadside = args.roadside.as_deref().map(read_roadside).transpose()?;
    let verge = args.verge.as_deref().map(read_verge).transpose()?;
    let mut poses = match &args.poses {
        Some(path) => {
            let mut file =
                std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?);
            writeln!(file, "step,x,y,z,fx,fy,fz").map_err(|e| e.to_string())?;
            Some(file)
        }
        None => None,
    };
    // One recording frame per answer (`--frames -`): the live boot's countdown frames run no step
    // (`rbr-standalone`'s `live`), so each recorded frame's control goes to the frame that steps it. A frame is 7 ms
    // of drive, while the boot steps the image's `MaxTimeStep` (CLK1, 1/720 s under NGP), so it stands for several
    // periods (5 or 6); one period a frame would run the drive in slow motion on the start line. The countdown's
    // frames re-send the first frame until the go, as the recording's first control holds through it.
    let mut driven = 0;
    let (mut ratio, mut paced) = (None, None);
    loop {
        if answered == steps {
            break;
        }
        if let Some(payloads) = &payloads {
            let Some(payload) = payloads.get(driven) else { break };
            let send = match paced {
                Some((at, periods)) if at == driven => periods,
                _ => match ratio {
                    Some(ratio) => {
                        let periods = frame_periods(driven as u64, ratio).max(1);
                        paced = Some((driven, periods));
                        periods
                    }
                    // The step clock arrives with the first answer; until then one period still answers.
                    None => 1,
                },
            };
            stdin
                .write_all(&realtime::Logged::unchecked(*payload, send).to_bytes())
                .and_then(|()| stdin.flush())
                .map_err(|e| e.to_string())?;
        }
        let Some((inputs, pose, substeps, periods, clock)) = read_answer(&mut reader)? else { break };
        // A replay paces itself; only a recording's frames need their period count. The clock is the same in
        // every answer, so the first one decides.
        if payloads.is_some() && answered == 0 {
            ratio = clock
                .map(|clock| f64::from(rbr_recording::STEP_SECONDS) / f64::from(clock.step))
                .filter(|ratio| ratio.is_finite());
            if let Some(ratio) = ratio {
                eprintln!("rbr-sound: a {} s frame stands for {ratio:.2} live periods", rbr_recording::STEP_SECONDS);
            } else {
                eprintln!("rbr-sound: no step clock in the answers, stepping one substep a frame");
            }
        }
        // A replay's frame stands for its periods: its records again for each, as the viewer steps the models.
        let periods = if payloads.is_some() { 1 } else { periods };
        let frame = driven + settled;
        if substeps > 0 {
            driven += 1;
        }
        if let Some(pose) = pose {
            scene = camera.scene(&pose);
            let ([x, y, z], [fx, fy, fz]) = (pose.position, pose.forward());
            if let Some(file) = &mut poses {
                writeln!(file, "{answered},{x},{y},{z},{fx},{fy},{fz}").map_err(|e| e.to_string())?;
            }
            if let Some(roadside) = &roadside {
                scene.roadside = roadside.get(&answered).map(|r| heard(*r, pose.forward(), scene.right));
            }
        }
        let again = inputs.as_ref().map(Inputs::again);
        for period in 0..periods {
            if let Some(inputs) = if period == 0 { &inputs } else { &again } {
                if answered == 0 {
                    eprintln!("rbr-sound: NGP's sound words {:?}", inputs.ngp);
                }
                if let Some(verge) = &verge {
                    let mut touches = [None; rbr_sound::verge::TOUCHES];
                    for (slot, touch) in touches.iter_mut().zip(verge.get(&answered).into_iter().flatten()) {
                        *slot = Some(*touch);
                    }
                    models.verges.set(Some(rbr_sound::verge::Verge { touches, ..Default::default() }));
                }
                let commands = models.step(inputs, &scene);
                mixer.apply(&commands);
                if !events.is_empty() {
                    let none = Events::default();
                    mixer.apply(&models.events(events.get(&frame).unwrap_or(&none), &scene));
                }
                if let Some(log) = &mut log {
                    writeln!(log, "{answered},{},{}", mixer.rpm(), log_line(inputs, &commands, models.fmod.as_ref()))
                        .map_err(|e| e.to_string())?;
                }
            }
            block.resize(sample_at(answered + 1) - sample_at(answered), [0.0; 2]);
            let started = std::time::Instant::now();
            mixer.render(&mut block);
            busy += started.elapsed();
            rendered += block.len();
            if answered >= from {
                for &s in block.iter().flatten() {
                    peak = peak.max(s.abs());
                    wav.write_sample((s * 32767.0) as i16).map_err(|e| e.to_string())?;
                }
            }
            answered += 1;
            if answered % 1000 == 0 {
                eprintln!("rbr-sound: step {answered}, rpm {}", mixer.rpm());
            }
        }
    }
    wav.finalize().map_err(|e| e.to_string())?;
    // Both ends of it: a replay goes on writing until nobody reads.
    drop((stdin, reader));
    let status = child.wait().map_err(|e| e.to_string())?;
    eprintln!("rbr-sound: {answered} steps, peak {peak:.3}, {} ({status})", args.out.display());
    for (kind, [made, refused]) in mixer.tally() {
        eprintln!("rbr-sound: {kind} made {made} refused {refused}");
    }
    let seconds = rendered as f64 / f64::from(RATE);
    eprintln!("rbr-sound: mixer {:.2} ms per second of audio", busy.as_secs_f64() * 1000.0 / seconds.max(1e-9));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 7 ms frame at the live step: 5 or 6 periods, tracking whole frames within half a substep.
    #[test]
    fn recording_frames_pace_to_whole_frames() {
        let ratio = f64::from(rbr_recording::STEP_SECONDS) / f64::from(1.0f32 / 720.0);
        let mut sent = 0u64;
        for driven in 0..720u64 {
            let periods = frame_periods(driven, ratio);
            assert!(periods == 5 || periods == 6, "frame {driven}: {periods} periods");
            sent += u64::from(periods);
            let want = ((driven + 1) as f64 * ratio).round() as u64;
            assert_eq!(sent, want, "frame {driven}: {sent} periods sent, want {want}");
        }
        // A 1.02 step needs no pacing.
        assert!((0..100u64).all(|driven| frame_periods(driven, 1.0) == 1));
    }

    /// `parse` of a whitespace-separated command line (no value holds a space).
    fn run(argv: &str) -> Result<Args, String> {
        parse(argv.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn good_command_lines_parse() {
        let args = run("--recording R --out O --ngp-physics N").unwrap();
        assert_eq!(args.recording, PathBuf::from("R"));
        assert_eq!((args.stage, args.log, args.events), (None, None, None));
        assert_eq!(args.out, PathBuf::from("O"));
        assert_eq!((args.seconds, args.from), (60.0, 0.0));
        assert!(matches!(args.camera, Camera::Chase));
        assert!(args.codriver && args.fmod);
        assert_eq!((args.solo, args.car, args.rsf_car), (None, None, None));
        assert_eq!(args.pack_car, rbr_formats::car_pack::Flags::default());
        assert_eq!(args.volumes, Volumes::default());
        let builtin = rbr_sound::custom_codriver::builtin_plugin();
        assert_eq!(args.codriver_mod.map(|c| c.plugin), builtin, "the built-in pack");
        assert_eq!(
            args.standalone.file_name().unwrap(),
            format!("rbr-standalone{}", std::env::consts::EXE_SUFFIX).as_str()
        );
        let args = run("--recording R --stage S --out O --seconds 10 --inside --no-codriver \
                         --volumes 0.5,1,2,0,1,1,1 --standalone BIN --log L --from 5 --events E --car 5 \
                         --ngp-physics N --solo engine --codriver-mod P --codriver-voice V \
                         --codriver-style S --codriver-ranges R --pacenotes PN")
        .unwrap();
        assert_eq!(args.stage.as_deref(), Some("S"));
        assert_eq!((args.seconds, args.from), (10.0, 5.0));
        assert!(matches!(args.camera, Camera::Inside));
        assert!(!args.codriver);
        assert_eq!(args.volumes, Volumes::parse("0.5,1,2,0,1,1,1").unwrap());
        assert_eq!((args.standalone, args.car), (PathBuf::from("BIN"), Some("5".to_owned())));
        assert_eq!((args.log, args.events), (Some(PathBuf::from("L")), Some(PathBuf::from("E"))));
        assert_eq!(args.solo, Some(0));
        let custom = args.codriver_mod.unwrap();
        assert_eq!(
            (custom.plugin, custom.voice, custom.style, custom.ranges, custom.notes),
            (PathBuf::from("P"), Some("V".to_owned()), "S".to_owned(), "R".to_owned(), Some(PathBuf::from("PN")))
        );
        // An RSF car runs in its slot, and `--camera` picks the listener.
        let args = run("--recording R --out O --ngp-physics N --rsf-car PACK --car 2 --camera chase").unwrap();
        assert_eq!((args.car, args.rsf_car), (Some("5".to_owned()), Some("PACK".to_owned())));
        assert!(matches!(args.camera, Camera::Chase));
        // A pack car runs in its slot too, on the launcher's explicit flags.
        let args = run("--recording R --out O --ngp-physics N --car-pack P --car-model /R/Cars/evo/evo.sgc --car-bank B --car-key rsf-24").unwrap();
        assert_eq!((args.car, args.pack_car.pack), (Some("5".to_owned()), Some(PathBuf::from("P"))));
        assert_eq!(
            (args.pack_car.model.as_deref(), args.pack_car.key.as_deref()),
            (Some(Path::new("/R/Cars/evo/evo.sgc")), Some("rsf-24"))
        );
        // A spec car runs in its slot too, on `--car-spec --car-model`.
        let args = run("--recording R --out O --ngp-physics N --car-spec /cars/specs/evo.json --car-model /R/Cars/evo/evo.sgc --car-bank B --car-key spec-evo").unwrap();
        assert_eq!((args.car, args.pack_car.spec), (Some("5".to_owned()), Some(PathBuf::from("/cars/specs/evo.json"))));
        assert_eq!(
            (args.pack_car.model.as_deref(), args.pack_car.key.as_deref()),
            (Some(Path::new("/R/Cars/evo/evo.sgc")), Some("spec-evo"))
        );
        let args = run("--recording R --out O --ngp-physics N --camera trackside --no-fmod").unwrap();
        assert!(matches!(args.camera, Camera::Trackside { .. }) && !args.fmod);
        // Forcing the default engine bank on a bank car is opt-in.
        assert!(!run("--recording R --out O --ngp-physics N").unwrap().default_bank);
        assert!(run("--recording R --out O --ngp-physics N --default-bank").unwrap().default_bank);
    }

    #[test]
    fn bad_command_lines_fail() {
        let bad: Vec<(&str, &str)> = vec![
            ("", "--recording or --replay is required"),
            ("--replay R", "--out is required"),
            ("--recording", "--recording needs a value"),
            ("--recording R", "--out is required"),
            ("--recording R --out O", "--ngp-physics is required (ReRBR steps NGP physics only)"),
            ("--recording R --out O --ngp-physics N --warp x", "unknown argument --warp"),
            (
                "--recording R --out O --ngp-physics N --camera warp",
                "--camera warp: inside, driver, chase or trackside",
            ),
            ("--recording R --spatial loud", "--spatial loud: speakers or headphones"),
            (
                "--recording R --out O --ngp-physics N --volumes 1,1,1",
                "--volumes 1,1,1: overall, co-driver, engine, gears, road, knocks and surroundings, seven numbers",
            ),
            (
                "--recording R --out O --ngp-physics N --solo warp",
                "--solo warp: one of engine, reflections, loops, tyres, wheel, fmod, rain, shots, speech",
            ),
            (
                "--recording R --out O --ngp-physics N --rsf-car X --car-pack P --car-model /M/e.sgc",
                "give one of --rsf-car and --car-pack",
            ),
            ("--recording R --out O --ngp-physics N --car-pack P", "--car-pack needs --car-model"),
            (
                "--recording R --out O --ngp-physics N --car-model /M/e.sgc",
                "--car-model, --car-bank and --car-key need --car-pack",
            ),
        ];
        for (argv, want) in &bad {
            match run(argv) {
                Err(e) => assert_eq!(&e, want, "{argv}"),
                Ok(_) => panic!("{argv}: parsed, want error {want}"),
            }
        }
    }
}
