//! Renders the extras alone (`rbr_sound::extras`, `rbr_sound::cues`) to stereo WAVs, offline, for listening:
//! `extras OUT_DIR`. Each file is a scripted scene run through the real cues and our set's mixer with nothing else
//! playing, heard in the car and (where it differs) from a camera outside. `RBR_DATA` (and `RBR_PATCH`).
//!
//! - `car-inside`, `car-outside`: two handbrake pulls, a stop from 45 km/h on the brakes, then the standstill the
//!   fan comes on in;
//! - `damage-inside`, `damage-outside`: the windscreen cracks, a side window is hit, the bodywork (severe) rattles at
//!   90 km/h on a rough road, a tyre bursts and its rim grinds on tarmac;
//! - `mud-inside`, `mud-outside`: all four wheels in mud, from standstill to 70 km/h and back;
//! - `weather-inside`, `weather-outside`: the cabin's air from standstill to 180 km/h, then heavy rain at
//!   standstill with its thunder;
//! - `woods-outside`: the woods at standstill;
//! - `crowd-inside`, `crowd-outside`: a pass at 72 km/h along eight groups of spectators, two marshals and two
//!   photographers, 150 m apart.

use std::path::Path;

use rbr_formats::data::Data;
use rbr_recording::particles::CarDamage;
use rbr_recording::sound::Sound;
use rbr_sound::context::{Context, Controls, Damage, Group, Role};
use rbr_sound::cues::{Cues, Step};
use rbr_sound::data::CarBank;
use rbr_sound::mixer::Mixer;
use rbr_sound::voice::Command;
use rbr_sound::{Scene, Sky};

const RATE: u32 = 44100;
const DT: f32 = 0.01;

/// One step of a scene: the car's speed (m/s) and place along x, what the cues read, and the step's impacts.
#[derive(Default)]
struct Moment {
    speed: f32,
    x: f32,
    context: Context,
    sky: Sky,
    rough: f32,
    tarmac: bool,
    impacts: Vec<CarDamage>,
}

/// Renders `seconds` of `scene` (a moment per step, by its time) to `out`, heard `inside` the car or from a camera
/// 6 m behind and 2 m over it.
fn render(bank: &CarBank, out: &Path, seconds: f32, inside: bool, scene: impl Fn(f32) -> Moment) -> Result<(), String> {
    let mut mixer = Mixer::new(bank, RATE, 1.0);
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
        let mut sound = Sound { speed: m.speed, strut_velocity: [m.rough; 4], ..Sound::default() };
        for block in &mut sound.tyres {
            (block[0x14], block[0x17], block[9]) = (surface(m.tarmac), 1, m.speed.to_bits());
        }
        let car = [m.x, 0.0, 0.0];
        let listener = if inside { [m.x, 0.0, 1.0] } else { [m.x - 6.0, 0.0, 2.0] };
        let view = Scene { listener, car, inside, velocity: [m.speed, 0.0, 0.0], ..Scene::default() };
        let at = Step { sound: &sound, impacts: &m.impacts, scene: &view, context: &m.context, sky: m.sky, dt: DT };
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
    Moment {
        speed,
        context: Context { controls: Controls { brake, handbrake }, ..Context::default() },
        ..Moment::default()
    }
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
    let body = if (4.0..9.0).contains(&t) { 0.75 } else { 0.0 };
    let tyres = [0, if t >= 10.0 { 4 } else { 0 }, 0, 0];
    let speed = if t < 15.0 { 25.0 } else { (25.0 - (t - 15.0) * 6.0).max(0.0) };
    let context = Context { damage: Some(Damage { body, tyres }), ..Context::default() };
    Moment { speed, context, rough: 0.2, tarmac: true, impacts, ..Moment::default() }
}

fn mud(t: f32) -> Moment {
    let speed = (20.0 - (t - 6.0).abs() * 20.0 / 6.0).max(0.0);
    Moment { speed, context: Context { mud: [1.0; 4], ..Context::default() }, ..Moment::default() }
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

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out] = &args[..] else { return Err("usage: extras OUT_DIR".into()) };
    let out = Path::new(out);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let data = Data::from_env().ok_or("RBR_DATA is not set")?;
    let bank = CarBank::load_with(&data, 0, true)?;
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
        render(&bank, &file("mud"), 12.0, inside, mud)?;
        render(&bank, &file("weather"), 75.0, inside, weather)?;
        render(&bank, &file("crowd"), 95.0, inside, |t| crowd(&people, t))?;
    }
    render(&bank, &out.join("woods-outside.wav"), 12.0, false, woods)
}
