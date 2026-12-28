//! The car's places by ear (`rbr_sound::places`, ours): the driver of a car standing upright hears a gravel roll at
//! each wheel in turn, then stones there, then the body hit on the roof, the floor, the left door, the right one, the
//! nose and the tail; written as the plain mix, for speakers and for headphones. Usage: `places DIR` (`RBR_DATA` set).

use std::error::Error;
use std::path::PathBuf;

use rbr_formats::data::Data;
use rbr_recording::particles::CarDamage;
use rbr_sound::data::CarBank;
use rbr_sound::mixer::{Listening, Mixer};
use rbr_sound::places::Placer;
use rbr_sound::voice::{Command, Material, Shot};
use rbr_sound::Scene;

const RATE: u32 = 48_000;
/// A block of 10 ms, and each place's share of the file, blocks.
const BLOCK: usize = 480;
const TURN: usize = 120;
/// Where the body is hit, m right, forward and up of the car's centre (the physics' frame).
const HITS: [[f32; 3]; 6] =
    [[0.0, 0.0, 0.95], [0.0, 0.0, -0.4], [-0.9, 0.0, 0.2], [0.9, 0.0, 0.2], [0.0, 2.0, 0.0], [0.0, -2.0, 0.0]];

fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(std::env::args().nth(1).ok_or("usage: places DIR")?);
    let bank = CarBank::load(&Data::from_env().ok_or("RBR_DATA is not set")?, 0)?;
    // The driver's eye: left of the middle, over the centre of mass and a little behind it.
    let scene = Scene { listener: [-0.35, -0.3, 0.55], ..Scene::default() };
    let modes = [("plain", None), ("speakers", Some(Listening::Speakers)), ("headphones", Some(Listening::Headphones))];
    for (name, listening) in modes {
        let mut mixer = Mixer::new(&bank, RATE, rbr_sound::Volumes::default());
        mixer.listen(listening);
        let mut placer = Placer::default();
        let path = dir.join(format!("places-{name}.wav"));
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(&path, spec)?;
        let mut block = vec![[0.0; 2]; BLOCK];
        for n in 0..TURN * (8 + HITS.len()) {
            let (turn, at) = (n / TURN, n % TURN);
            let hit = turn.checked_sub(8).filter(|_| at % 40 == 0).map(|k| CarDamage {
                code: 0,
                kind: 2,
                index: 0,
                force: 1000.0,
                at: HITS[k],
            });
            let mut commands = vec![Command::Inside(true), Command::Places(placer.step(&scene, hit.as_slice()))];
            for wheel in 0..4u8 {
                let gain = if turn == usize::from(wheel) && at < TURN - 20 { 1.0 } else { 0.0 };
                let material = Material::Gravel;
                commands.push(Command::Tyre { wheel, slot: 0, material, skid: false, gain, pitch: 1.0 });
            }
            if (4..8).contains(&turn) && at < TURN - 20 && at % 6 == 0 {
                let (shot, wheel) = (Shot::Grus(at / 6), (turn - 4) as u8);
                commands.push(Command::Hit { shot, gain: 1.0, pitch: 1.0, distance: 1.0, wheel });
            }
            if hit.is_some() {
                commands.push(Command::Shot { shot: Shot::Ranged(6), gain: 1.0 });
            }
            commands.push(Command::Frame);
            mixer.apply(&commands);
            mixer.render(&mut block);
            for s in block.iter().flatten() {
                wav.write_sample((s * 32767.0) as i16)?;
            }
        }
        wav.finalize()?;
        println!("{}", path.display());
    }
    Ok(())
}
