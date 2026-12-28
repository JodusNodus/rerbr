//! An engine whose control unit drops single firings, on its rev limiter or its launch control (`crate::cabin`'s switch,
//! ours): the loops play every firing, so the missing ones are taken out of them here.

use super::struck::Noise;
use crate::cabin::Firing;

/// What a dropped firing leaves of the engine's sound: the air it pumps, the valves and the gears.
const DROPPED: f32 = 0.22;
/// The most of the firings taken out, so a hard limiter still sounds.
const MOST: f32 = 0.75;
/// How unevenly they are picked: evenly, half of them would only sound an octave lower.
const UNEVEN: f32 = 0.35;
/// Seconds a firing takes to come and go, and the level takes to make up for what is missing (half of it, in dB).
const EDGE: f32 = 0.0007;
const MAKE_UP: f32 = 0.05;

#[derive(Debug, Clone)]
pub(super) struct Cuts {
    rate: f32,
    firing: Firing,
    phase: f32,
    error: f32,
    /// The firing's gain and what it goes to; the made-up level.
    now: f32,
    to: f32,
    level: f32,
    noise: Noise,
}

impl Cuts {
    pub(super) fn new(rate: u32) -> Cuts {
        let noise = Noise(0x71c3_5a2d);
        Cuts {
            rate: rate as f32,
            firing: Firing::default(),
            phase: 0.0,
            error: 0.0,
            now: 1.0,
            to: 1.0,
            level: 1.0,
            noise,
        }
    }

    pub(super) fn aim(&mut self, firing: Firing) {
        self.firing = Firing { cut: firing.cut.min(MOST), ..firing };
    }

    /// Takes the dropped firings out of the engine's `layer`.
    pub(super) fn run(&mut self, layer: &mut [[f32; 2]]) {
        let Firing { hz, cut } = self.firing;
        if cut <= 0.0 && self.now > 0.999 && self.level < 1.001 {
            return;
        }
        let k = |seconds: f32| 1.0 - (-1.0 / (seconds * self.rate)).exp();
        let (edge, slow) = (k(EDGE), k(MAKE_UP));
        let makes_up = (1.0 - cut + cut * DROPPED * DROPPED).powf(-0.25);
        for frame in layer {
            self.phase += hz / self.rate;
            if self.phase >= 1.0 {
                self.phase = self.phase.fract();
                self.error += cut;
                let drop = cut > 0.0 && self.error + UNEVEN * self.noise.next() >= 0.5;
                self.error -= f32::from(u8::from(drop));
                self.to = if drop { DROPPED } else { 1.0 };
            }
            self.now += (self.to - self.now) * edge;
            self.level += (makes_up - self.level) * slow;
            *frame = frame.map(|s| s * self.now * self.level);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// A second of a steady engine firing 250 times a second with this share of them cut.
    fn second(cut: f32) -> Vec<f32> {
        let mut cuts = Cuts::new(RATE);
        cuts.aim(Firing { hz: 250.0, cut });
        let mut layer = vec![[1.0; 2]; RATE as usize];
        cuts.run(&mut layer);
        layer.iter().map(|f| f[0]).collect()
    }

    #[test]
    fn an_engine_that_fires_every_time_is_left_alone() {
        assert!(second(0.0).iter().all(|s| *s == 1.0));
    }

    #[test]
    fn the_share_of_firings_asked_for_goes_missing() {
        for cut in [0.25, 0.5, 0.7] {
            let out = second(cut);
            // The middle of each firing: its own level, over or under the mean of the two.
            let level = out[out.len() / 2..].iter().fold(0.0f32, |m, s| m.max(*s));
            let missing = (125..250).filter(|k| out[(*k as f32 / 250.0 * RATE as f32) as usize + 130] < 0.6 * level);
            let share = missing.count() as f32 / 125.0;
            assert!((share - cut).abs() < 0.08, "{cut}: {share}");
        }
    }

    #[test]
    fn a_full_cut_still_sounds() {
        let power = second(1.0).iter().map(|s| s * s).sum::<f32>() / RATE as f32;
        assert!(power > 0.25, "{power}");
    }
}
