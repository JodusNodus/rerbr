//! Renders the extras alone (`rbr_sound::extras`, `rbr_sound::cues`) to stereo WAVs, offline, for listening:
//! `extras OUT_DIR [grind]`, with `grind` the last scene below alone. Each file is a scripted scene run through the real cues and our set's mixer with nothing else
//! playing, heard in the car and (where it differs) from a camera outside.
//!
//! - `car-inside`, `car-outside`: two handbrake pulls, a stop from 45 km/h on the brakes, then the standstill the
//!   fan comes on in;
//! - `damage-inside`, `damage-outside`: the windscreen cracks, a side window is hit, the bodywork (severe) rattles at
//!   90 km/h on a rough road, a tyre bursts and its rim grinds on tarmac;
//! - `weather-inside`, `weather-outside`: the cabin's air from standstill to 180 km/h, then heavy rain at
//!   standstill with its thunder;
//! - `woods-outside`: the woods at standstill;
//! - `crowd-inside`, `crowd-outside`: a pass at 72 km/h along eight groups of spectators, two marshals and two
//!   photographers, 150 m apart;
//! - `grind-dog`, `grind-synchro`: the H-shifter held against a gear in the car: a tap, a second and a half as the
//!   revs go from near the gear's to far off, and a short push.

use std::path::Path;

use rbr_recording::car::{CarState, Contact, Wheel};
use rbr_recording::particles::CarDamage;
use rbr_sound::context::{Context, Group, Role};
use rbr_sound::cues::{Cues, Step};
use rbr_sound::data::CarBank;
use rbr_sound::mixer::Mixer;
use rbr_sound::voice::Command;
use rbr_sound::{default_bank, Grind, Player, Scene, Sky, Volumes};

const RATE: u32 = 44100;
const DT: f32 = 0.01;

/// One step of a scene: the car's speed (m/s) and place along x, what the cues read, the step's impacts, and the front right
/// tyre's share of air lost and its rim's load.
#[derive(Default)]
struct Moment {
    speed: f32,
    x: f32,
    brake: f32,
    handbrake: f32,
    bodywork: f32,
    context: Context,
    sky: Sky,
    rough: f32,
    tarmac: bool,
    impacts: Vec<CarDamage>,
    flat: [f32; 2],
}

/// Renders `seconds` of `scene` (a moment per step, by its time) to `out`, heard `inside` the car or from a camera
/// 6 m behind and 2 m over it.
fn render(bank: &CarBank, out: &Path, seconds: f32, inside: bool, scene: impl Fn(f32) -> Moment) -> Result<(), String> {
    let mut mixer = Mixer::new(bank, RATE, rbr_sound::Volumes::default());
    let mut cues = Cues::default();
    let spec =
        hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(out, spec).map_err(|e| e.to_string())?;
    let mut block = vec![[0.0f32; 2]; (RATE as f32 * DT) as usize];
    let (mut peak, mut power) = (0.0f32, 0.0f64);
    // A tarmac-first surface id of the exe's table (101) and a gravel one.
    let surface = |tarmac: bool| if tarmac { 101 } else { 0 };
    let steps = (seconds / DT) as usize;
    for k in 0..steps {
        let m = scene(k as f32 * DT);
        let contact = Some(Contact { surfaces: [surface(m.tarmac), 0], speed: m.speed, ..Contact::default() });
        let mut wheels = [Wheel { contact, strut_velocity: m.rough, ..Wheel::default() }; 4];
        [wheels[1].air_lost, wheels[1].rim_load] = m.flat;
        let Moment { speed, brake, handbrake, bodywork, .. } = m;
        let car = CarState { speed, wheels, brake, handbrake, bodywork, ..CarState::default() };
        let listener = if inside { [m.x, 0.0, 1.0] } else { [m.x - 6.0, 0.0, 2.0] };
        let view = Scene { listener, car: [m.x, 0.0, 0.0], inside, velocity: [m.speed, 0.0, 0.0], ..Scene::default() };
        let (impacts, context) = (&m.impacts[..], &m.context);
        let at = Step { car: &car, impacts, scene: &view, context, sky: m.sky, dt: DT };
        let distance = if inside { 1.0 } else { 6.3 };
        mixer.apply(&[
            Command::Inside(inside),
            Command::Listener { car_distance: distance, car_pan: 0.0, car_doppler: 1.0 },
        ]);
        mixer.apply(&cues.step(&at));
        mixer.render(&mut block);
        for &s in block.iter().flatten() {
            peak = peak.max(s.abs());
            power += f64::from(s * s);
            wav.write_sample((s * 32767.0) as i16).map_err(|e| e.to_string())?;
        }
    }
    wav.finalize().map_err(|e| e.to_string())?;
    let rms = (power / (steps * block.len() * 2) as f64).sqrt().max(1e-9);
    let name = out.file_name().unwrap_or_default().to_string_lossy();
    eprintln!(
        "extras: {name}: {seconds} s, peak {:.1} dBFS, RMS {:.1} dBFS",
        20.0 * peak.max(1e-9).log10(),
        20.0 * rms.log10()
    );
    Ok(())
}

fn car(t: f32) -> Moment {
    // Driving at 30 m/s, two pulls, braking from 12.5 m/s over 5 s from second 6, standing from 11.
    let speed = if t < 5.0 {
        30.0
    } else if t < 6.0 {
        12.5
    } else {
        (12.5 - (t - 6.0) * 2.5).max(0.0)
    };
    let handbrake = if (1.0..1.6).contains(&t) || (3.0..3.6).contains(&t) { 1.0 } else { 0.0 };
    let brake = if (6.0..11.5).contains(&t) { 0.35 } else { 0.0 };
    Moment { speed, brake, handbrake, ..Moment::default() }
}

fn damage(t: f32) -> Moment {
    let hit = |code| vec![CarDamage { code, kind: 2, index: 0, force: 4000.0, at: [0.0; 3] }];
    let step = |at: f32| (at..at + DT).contains(&t);
    let impacts = if step(1.0) {
        hit(3)
    } else if step(2.5) {
        hit(4)
    } else {
        Vec::new()
    };
    let bodywork = if (4.0..9.0).contains(&t) { 0.75 } else { 0.0 };
    let flat = if t >= 10.0 { [1.0, 2000.0] } else { [0.0; 2] };
    let speed = if t < 15.0 { 25.0 } else { (25.0 - (t - 15.0) * 6.0).max(0.0) };
    Moment { speed, bodywork, rough: 0.2, tarmac: true, impacts, flat, ..Moment::default() }
}

fn weather(t: f32) -> Moment {
    if t < 12.0 {
        Moment { speed: t / 10.0 * 50.0, ..Moment::default() }
    } else {
        Moment { sky: Sky { cloud: 3, rain: 100.0, precipitation: 100.0 }, ..Moment::default() }
    }
}

fn woods(_: f32) -> Moment {
    Moment { context: Context { woods: 1.0, ..Context::default() }, ..Moment::default() }
}

fn crowd(people: &[Group], t: f32) -> Moment {
    let context = Context { people: people.into(), ..Context::default() };
    Moment { speed: 20.0, x: -100.0 + 20.0 * t, context, ..Moment::default() }
}

/// The rate of the teeth `t` seconds in, while the lever is held.
fn held(t: f32) -> Option<f32> {
    match t {
        0.3..0.5 | 3.2..3.7 => Some(1.0),
        1.1..2.6 => Some(0.65 + 0.8 * (t - 1.1)),
        _ => None,
    }
}

fn grind(out: &Path, contact: fn(f32) -> Grind) -> Result<(), String> {
    let engine = default_bank::for_car(&Default::default(), 0)?;
    let mut player = Player::offline(engine, RATE, Sky::default(), true, Volumes::default())?;
    player.set_scene(Scene { inside: true, ..Scene::default() });
    let spec =
        hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(out, spec).map_err(|e| e.to_string())?;
    let mut block = vec![[0.0; 2]; (RATE as f32 * DT) as usize];
    for step in 0..440 {
        player.grind(held(step as f32 * DT).map(contact));
        player.render(&mut block);
        for &s in block.iter().flatten() {
            wav.write_sample((s * 32767.0) as i16).map_err(|e| e.to_string())?;
        }
    }
    wav.finalize().map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, only_grind) = match &args[..] {
        [out] => (out, false),
        [out, scene] if scene == "grind" => (out, true),
        _ => return Err("usage: extras OUT_DIR [grind]".into()),
    };
    let out = Path::new(out);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    grind(&out.join("grind-dog.wav"), Grind::Dog)?;
    grind(&out.join("grind-synchro.wav"), Grind::Synchro)?;
    if only_grind {
        return Ok(());
    }
    let bank = CarBank::embedded()?;
    let people: Vec<Group> = (0..12)
        .map(|k| {
            let (role, count) = match k % 6 {
                2 => (Role::Marshal, 1),
                4 => (Role::Photographer, 1),
                _ => (Role::Spectator, 4 + 5 * (k % 4)),
            };
            Group { role, at: [k as f32 * 150.0, if k % 2 == 0 { 6.0 } else { -6.0 }, 0.0], count }
        })
        .collect();
    for (inside, view) in [(true, "inside"), (false, "outside")] {
        let file = |name: &str| out.join(format!("{name}-{view}.wav"));
        render(&bank, &file("car"), 20.0, inside, car)?;
        render(&bank, &file("damage"), 20.0, inside, damage)?;
        render(&bank, &file("weather"), 75.0, inside, weather)?;
        render(&bank, &file("crowd"), 95.0, inside, |t| crowd(&people, t))?;
    }
    render(&bank, &out.join("woods-outside.wav"), 12.0, false, woods)
}
