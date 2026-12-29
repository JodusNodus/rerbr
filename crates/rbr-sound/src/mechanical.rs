//! The gearbox grind and service tools, built once from our metal hits and air releases.
//! The strike rates, variation and mix levels are guesses.

use crate::data::Wave;
use crate::engine::Rng;
use crate::mixer::voices::at_rms;
use crate::mixer::FULL_SCALE;

/// Lay a strike over any tails still ringing. All the source takes in a set share a sample rate.
pub(crate) fn overlay(track: &mut Wave, at: usize, hit: &Wave, gain: f32) {
    debug_assert_eq!(track.rate, hit.rate);
    track.samples.resize(track.samples.len().max(at + hit.samples.len()), 0.0);
    for (out, sample) in track.samples[at..].iter_mut().zip(&hit.samples) {
        *out += sample * gain;
    }
}

/// A series of impacts, with a little play in the timing and a different contact on each strike.
pub(crate) fn strikes(hits: &[Wave], hz: f32, count: usize, seed: u32) -> Wave {
    let Some(first) = hits.first() else { return Wave::default() };
    let mut track = Wave { rate: first.rate, samples: Vec::new() };
    let mut rng = Rng::new(seed);
    let mut at = 0.0;
    for _ in 0..count {
        let hit = &hits[rng.rand() as usize % hits.len()];
        let gain = 0.6 + 0.4 * rng.rand() as f32 / 32768.0;
        overlay(&mut track, at as usize, hit, gain);
        at += track.rate as f32 / hz * (0.95 + 0.1 * rng.rand() as f32 / 32768.0);
    }
    track
}

/// Keep the teeth meeting right through the loop seam. The shifter scales the pitch with shaft speed error.
pub(crate) fn grind(dogs: &[Wave]) -> Wave {
    let mut wave = strikes(dogs, 65.0, 68, 0x7ea1);
    wave.samples.truncate(wave.rate as usize);
    at_rms(&wave, 0.16 * FULL_SCALE)
}
