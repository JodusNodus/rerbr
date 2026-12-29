//! The H-shifter's missed shift. Teeth striking and slipping past each other excite the same gearbox
//! at any shaft speed. The two strongest bands follow the Civic's recorded crunch (`notes/sound.md`).
//! The tooth rate, pressure, damping and absolute level are guesses.

use super::struck::{Biquad, Noise};
use super::voices::Gain;
use super::FULL_SCALE;

/// Tooth contacts per second at the shifter's reference pitch.
const HZ: f32 = 92.0;
/// Centre frequency, Q and relative level through the case.
const CASE: [(f32, f32, f32); 5] =
    [(149.0, 3.5, 0.39), (251.0, 13.0, 1.0), (316.0, 16.0, 0.85), (455.0, 8.0, 0.17), (1390.0, 4.0, 0.14)];

#[derive(Debug, Clone)]
pub(super) struct Grind {
    noise: Noise,
    bands: [Biquad; 5],
    top: Biquad,
    /// Tooth spacings per sample at the reference speed, and spacings left to the next hit.
    step: f32,
    left: f32,
    rub: f32,
    pressure: f32,
    fade: f32,
    impulse: f32,
    gain: Gain,
    pitch: f32,
}

impl Grind {
    pub(super) fn new(rate: u32) -> Self {
        let rate = rate as f32;
        Self {
            noise: Noise(0x7ea1),
            bands: CASE.map(|(hz, q, _)| Biquad::noise_band(rate, hz, q)),
            top: Biquad::low_pass(rate, 690.0, 0.75),
            step: HZ / rate,
            left: 0.0,
            rub: 0.0,
            pressure: 0.0,
            fade: (-1.0 / (0.0030 * rate)).exp(),
            // The bands take unit noise (power 1/3). Scale the single-sample strikes to keep
            // their power against the scrape when the output device changes rate.
            impulse: 0.28 * (rate / (3.0 * HZ)).sqrt(),
            gain: Gain::default(),
            pitch: 1.0,
        }
    }

    pub(super) fn set(&mut self, gain: f32, pitch: Option<f32>) {
        self.gain.target = gain;
        if let Some(pitch) = pitch {
            self.pitch = pitch;
        }
    }

    /// The first tooth grazes as the driver pushes the lever in. Pressure builds over the next
    /// few teeth and varies more slowly than the kick of each individual contact.
    fn strike(&mut self) -> f32 {
        self.pressure = if self.pressure == 0.0 {
            0.38
        } else {
            (self.pressure * 0.72 + 0.28 + 0.28 * self.noise.next()).clamp(0.35, 1.4)
        };
        self.left += 1.0 + 0.075 * self.noise.next();
        self.rub = self.pressure * (1.0 + 0.35 * self.noise.next());
        let direction = if self.noise.next() < -0.5 { -1.0 } else { 1.0 };
        self.rub * self.impulse * direction
    }

    pub(super) fn add(&mut self, out: &mut [[f32; 2]], k: f32) {
        let step = self.step * self.pitch;
        // Let the first contact through and let the case ring out on release, without a new hit.
        if self.gain.target == 0.0 {
            self.pressure = 0.0;
            self.left = 0.0;
        } else if self.pressure == 0.0 {
            self.gain.now = self.gain.target;
        }
        for frame in out {
            let mut x = 0.0;
            if self.gain.target > 0.0 {
                if self.left <= 0.0 {
                    x = self.strike();
                }
                self.left -= step;
            } else if self.gain.now < 1e-5 {
                self.gain.now = 0.0;
                break;
            }
            x += self.rub * self.noise.next();
            self.rub *= self.fade;
            let mut y = 0.0;
            for (band, (_, _, gain)) in self.bands.iter_mut().zip(CASE) {
                y += gain * band.run(x);
            }
            let sample = self.top.run((y * 0.21).tanh()) * (1.45 * FULL_SCALE) * self.gain.next(k);
            frame[0] += sample;
            frame[1] += sample;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Count quiet milliseconds between hits and use the RMS slope as a measure of brightness.
    /// Both are relative to the signal level so turning up the volume cannot close the gaps.
    #[test]
    fn more_speed_closes_the_gaps_without_pitching_up_the_case() {
        let hear = |pitch| {
            let mut grind = Grind::new(48000);
            grind.set(1.0, Some(pitch));
            let mut out = vec![[0.0; 2]; 48000];
            grind.add(&mut out, 1.0);
            let power = out.iter().map(|s| s[0].powi(2)).sum::<f32>();
            let slope = out.windows(2).map(|w| (w[1][0] - w[0][0]).powi(2)).sum::<f32>();
            let rms = (power / out.len() as f32).sqrt();
            let quiet = out.chunks_exact(48).filter(|ms| ms.iter().all(|s| s[0].abs() < 0.25 * rms)).count();
            (quiet, (slope / power).sqrt())
        };
        let (slow, low) = hear(0.65);
        let (fast, high) = hear(1.85);
        assert!(slow > 2 * fast, "{slow} quiet ms at low speed, {fast} at high speed");
        assert!((0.7..1.4).contains(&(high / low)), "brightness changed from {low} to {high}");
    }
}
