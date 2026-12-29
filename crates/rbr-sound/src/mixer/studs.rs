//! A studded tyre on tarmac and ice (ours): every stud that meets the ground taps it. At a walk the taps stand apart; at speed
//! they run together into a rush. One train of taps through one band costs the same at any speed
//! (`notes/sound.md` "Rally cabin").

use super::cabin::ROAD_SPEED;
use super::struck::{level, Biquad, Noise};
use super::voices::Gain;
use crate::cabin::Wheel;

/// A snow rally tyre's studs, about 380, over its two metres round.
const PER_METRE: f32 = 190.0;
/// A tap's band, Hz, and its width: as loud in every octave from 500 Hz to 8 kHz, as single taps in a recording beside the road.
const BAND: (f32, f32) = (900.0, 0.35);

#[derive(Debug, Clone)]
pub(super) struct Studs {
    noise: Noise,
    band: Biquad,
    top: Biquad,
    /// The share of the samples that have a tap in them, and how loud the taps are.
    taps: f32,
    gain: Gain,
    rate: f32,
}

impl Studs {
    /// Heard with nothing over `top`, Hz.
    pub(super) fn new(rate: f32, top: f32, seed: u32) -> Studs {
        let (band, top) = (Biquad::noise_band(rate, BAND.0, BAND.1), Biquad::low_pass(rate, top, 0.7));
        Studs { noise: Noise(seed), band, top, taps: 0.0, gain: Gain::default(), rate }
    }

    /// The `wheel`'s studs, `loudest` dB in the mix at [`ROAD_SPEED`]. A slide drags them over the ground, which taps too.
    pub(super) fn aim(&mut self, wheel: &Wheel, loudest: f32) {
        let speed = wheel.speed + wheel.slide;
        self.taps = (speed * PER_METRE / self.rate).min(1.0);
        // So many taps a second already make it rise by the root of the speed; that each is as much louder is a guess.
        let full = ROAD_SPEED * PER_METRE / self.rate;
        self.gain.target = wheel.studs * level(loudest) * (speed / ROAD_SPEED).min(1.8).sqrt() / full.sqrt();
    }

    pub(super) fn next(&mut self, k: f32) -> f32 {
        if self.gain.target == 0.0 && self.gain.now < 1e-5 {
            self.gain.now = 0.0;
            return 0.0;
        }
        let tap = if self.noise.share() < self.taps { self.noise.next() } else { 0.0 };
        self.top.run(self.band.run(tap)) * self.gain.next(k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 44_100.0;

    /// A second of it at `speed` m/s: its level, and how far its peaks stand over that, dB.
    fn heard(speed: f32, studs: f32) -> (f32, f32) {
        let mut tyre = Studs::new(RATE, 10_000.0, 7);
        tyre.aim(&Wheel { speed, studs, ..Wheel::default() }, -30.0);
        let sound: Vec<f32> = (0..RATE as usize).map(|_| tyre.next(0.01) / level(0.0)).collect();
        let power = sound.iter().map(|s| s * s).sum::<f32>() / RATE;
        let peak = sound.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        (10.0 * (power + 1e-12).log10(), 20.0 * (peak + 1e-6).log10() - 10.0 * (power + 1e-12).log10())
    }

    /// Single taps at a walk and a rush at speed, as loud as asked; nothing from a tyre without studs.
    #[test]
    fn taps_run_together_at_speed() {
        let (walk, rush) = (heard(0.5, 1.0), heard(ROAD_SPEED, 1.0));
        // The top's low-pass takes a dB.
        assert!((rush.0 + 30.0).abs() < 1.5 && walk.0 < rush.0 - 15.0, "{walk:?} {rush:?}");
        assert!(walk.1 > rush.1 + 6.0, "{walk:?} {rush:?}");
        assert!(heard(ROAD_SPEED, 0.0).0 < -100.0);
    }
}
