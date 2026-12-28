//! Renders the impact sounds of a car's damage emits to a stereo WAV, offline, for listening: `crash EMITS.csv OUT.wav
//! [--ranged]`, with the ranged samples that played before the crash's layers instead. The CSV has one
//! `seconds,force,x,y,z,speed` row per emit (where it is on the car, x left, y back, z up; the physical car's crash runs
//! write them, `rbr-standalone`'s `crash_sound` test with `CRASH_CSV`); the emits of each 7 ms period go through
//! [`rbr_sound::impact::Impacts`] and our set's mixer, heard in the car, nothing else playing. Prints how many samples and
//! screams played and the level.
//! `RBR_DATA` (and `RBR_PATCH`).

use rbr_formats::data::Data;
use rbr_recording::particles::CarDamage;
use rbr_sound::data::CarBank;
use rbr_sound::impact::Impacts;
use rbr_sound::mixer::Mixer;
use rbr_sound::voice::{Command, Shot};
use rbr_sound::world;

const RATE: u32 = 44100;
const STEP: f32 = rbr_recording::STEP_SECONDS;
/// The driver's head in the car, on the left.
const SEAT: [f32; 3] = [0.35, 0.3, 0.55];

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (csv, out, ranged) = match &args[..] {
        [csv, out] => (csv, out, false),
        [csv, out, flag] if flag == "--ranged" => (csv, out, true),
        _ => return Err("usage: crash EMITS.csv OUT.wav [--ranged]".into()),
    };
    // Each emit's time and hit, and the car's speed at it.
    let mut emits = Vec::new();
    for line in std::fs::read_to_string(csv).map_err(|e| format!("{csv}: {e}"))?.lines() {
        let row: Result<Vec<f32>, _> = line.split(',').map(str::parse).collect();
        let Ok([t, force, x, y, z, speed]) = row.as_deref() else { return Err(format!("{csv}: {line}")) };
        emits.push((*t, CarDamage { code: 0, kind: 2, index: 0, force: *force, at: [*x, *y, *z] }, *speed));
    }
    let data = Data::from_env().ok_or("RBR_DATA is not set")?;
    let bank = CarBank::load_with(&data, 0, true)?;
    let gains = rbr_sound::car::Gains::default();
    let layers = if ranged { [0; 4] } else { std::array::from_fn(|k| bank.crash[k].len()) };
    let mut impacts =
        Impacts::new(gains.ranged, gains.scream, bank.ranged.len(), bank.screams.len()).with_crash(layers);
    let mut mixer = Mixer::new(&bank, RATE, rbr_sound::Volumes::default());
    let spec =
        hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(out, spec).map_err(|e| e.to_string())?;
    let mut block = vec![[0.0f32; 2]; (RATE as f32 * STEP) as usize];
    let seconds = emits.last().map_or(0.0, |e| e.0) + 2.0;
    let (mut next, mut seed, mut speed) = (0, 1u32, 0.0);
    let (mut played, mut screams, mut peak, mut power) = (0, 0, 0.0f32, 0.0f64);
    mixer.apply(&[Command::Inside(true)]);
    for n in 0..(seconds / STEP) as usize {
        let from = next;
        while next < emits.len() && (emits[next].0 / STEP) as usize <= n {
            next += 1;
        }
        let hits: Vec<CarDamage> = emits[from..next].iter().map(|e| e.1).collect();
        speed = emits[from..next].last().map_or(speed, |e| e.2);
        let side = |at: [f32; 3]| world::pan(SEAT, [-1.0, 0.0, 0.0], at);
        let commands = impacts.step(&hits, speed, true, None, side, || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 8
        });
        for c in &commands {
            match c {
                Command::Shot { shot: Shot::Ranged(_), .. } | Command::Crash { .. } => played += 1,
                Command::Shot { shot: Shot::Scream(_), .. } => screams += 1,
                _ => {}
            }
        }
        mixer.apply(&commands);
        mixer.render(&mut block);
        for &s in block.iter().flatten() {
            peak = peak.max(s.abs());
            power += f64::from(s * s);
            wav.write_sample((s * 32767.0) as i16).map_err(|e| e.to_string())?;
        }
    }
    wav.finalize().map_err(|e| e.to_string())?;
    let rms = (power / ((seconds / STEP) as usize * block.len() * 2) as f64).sqrt().max(1e-9);
    eprintln!(
        "crash: {csv}: {played} samples of hits, {screams} screams, peak {:.1} dBFS, RMS {:.1} dBFS",
        20.0 * peak.max(1e-9).log10(),
        20.0 * rms.log10()
    );
    Ok(())
}
