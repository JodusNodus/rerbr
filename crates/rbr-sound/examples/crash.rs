//! Renders the impact sounds of a car's damage emits to a stereo WAV, offline, for listening: `crash EMITS.csv OUT.wav`.
//! The CSV has one `seconds,force` row per emit (the physical car's crash runs write them, `rbr-standalone`'s
//! `crash_sound` test with `CRASH_CSV`); the emits of each 7 ms period go through [`rbr_sound::impact::Impacts`] and our
//! set's mixer, heard in the car, nothing else playing. Prints the ranged impacts and screams played and the level.
//! `RBR_DATA` (and `RBR_PATCH`).

use rbr_formats::data::Data;
use rbr_recording::particles::CarDamage;
use rbr_sound::data::CarBank;
use rbr_sound::impact::Impacts;
use rbr_sound::mixer::Mixer;
use rbr_sound::voice::{Command, Shot};

const RATE: u32 = 44100;
const STEP: f32 = rbr_recording::STEP_SECONDS;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [csv, out] = &args[..] else { return Err("usage: crash EMITS.csv OUT.wav".into()) };
    let emits: Vec<(f32, f32)> = std::fs::read_to_string(csv)
        .map_err(|e| format!("{csv}: {e}"))?
        .lines()
        .filter_map(|l| l.split_once(',').and_then(|(t, f)| Some((t.parse().ok()?, f.parse().ok()?))))
        .collect();
    let data = Data::from_env().ok_or("RBR_DATA is not set")?;
    let bank = CarBank::load_with(&data, 0, true)?;
    let gains = rbr_sound::car::Gains::default();
    let mut impacts = Impacts::new(gains.ranged, gains.scream, bank.ranged.len(), bank.screams.len());
    let mut mixer = Mixer::new(&bank, RATE, 1.0);
    let spec =
        hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(out, spec).map_err(|e| e.to_string())?;
    let mut block = vec![[0.0f32; 2]; (RATE as f32 * STEP) as usize];
    let seconds = emits.last().map_or(0.0, |e| e.0) + 2.0;
    let (mut next, mut seed) = (0, 1u32);
    let (mut ranged, mut screams, mut peak, mut power) = (0, 0, 0.0f32, 0.0f64);
    mixer.apply(&[Command::Inside(true)]);
    for n in 0..(seconds / STEP) as usize {
        let from = next;
        while next < emits.len() && (emits[next].0 / STEP) as usize <= n {
            next += 1;
        }
        let hits: Vec<CarDamage> = emits[from..next]
            .iter()
            .map(|&(_, force)| CarDamage { code: 0, kind: 2, index: 0, force, at: [0.0; 3] })
            .collect();
        let commands = impacts.step(&hits, 10.0, true, None, || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 8
        });
        for c in &commands {
            match c {
                Command::Shot { shot: Shot::Ranged(_), .. } => ranged += 1,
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
        "crash: {csv}: {ranged} ranged impacts, {screams} screams, peak {:.1} dBFS, RMS {:.1} dBFS",
        20.0 * peak.max(1e-9).log10(),
        20.0 * rms.log10()
    );
    Ok(())
}
