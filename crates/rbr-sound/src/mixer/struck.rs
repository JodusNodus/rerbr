//! What a hit rings, for the sounds the mixer makes itself (`super::cabin`, `super::open`): a click and noise that dies away
//! in bands, with the noise and the filters they are made of.

use std::f32::consts::TAU;

use super::{FULL_SCALE, HEADROOM};
use crate::cabin::RAISED;

/// A level in the mix, dB under full scale, as a voice's RMS or peak.
pub(super) fn level(db: f32) -> f32 {
    10f32.powf((db + RAISED) / 20.0) * FULL_SCALE / HEADROOM
}

/// Added to what rings, far under hearing, so it never decays into denormal numbers, which are slow.
pub(super) const ALIVE: f32 = 1e-6;

/// Uniform noise, -1 to 1 (xorshift).
#[derive(Debug, Clone)]
pub(super) struct Noise(pub u32);

impl Noise {
    pub(super) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2_147_483_648.0
    }

    /// 0 to 1, 0 left out.
    pub(super) fn share(&mut self) -> f32 {
        (self.next() * 0.5 + 0.5).max(1e-6)
    }
}

/// A second-order filter (RBJ's band-pass and low-pass).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    /// A band-pass at `hz` that brings [`Noise`] to an RMS of 1.
    pub(super) fn noise_band(rate: f32, hz: f32, q: f32) -> Biquad {
        let (sin, cos) = (TAU * hz / rate).sin_cos();
        let alpha = sin / (2.0 * q);
        let norm = 1.0 / (1.0 + alpha);
        // Uniform noise has an RMS of 1/sqrt(3); the band passes pi/2 f/q of its rate/2.
        let gain = (3.0 * (rate / 2.0) / (std::f32::consts::FRAC_PI_2 * hz / q)).max(3.0).sqrt();
        let b = alpha * norm * gain;
        Biquad { b: [b, 0.0, -b], a: [-2.0 * cos * norm, (1.0 - alpha) * norm], z: [0.0; 2] }
    }

    /// A band-pass at `hz` that turns one sample of 1 into a click of about that peak.
    pub(super) fn click(rate: f32, hz: f32) -> Biquad {
        let mut band = Biquad::noise_band(rate, hz, 0.6);
        let peak = band.b[0];
        band.b.iter_mut().for_each(|b| *b /= peak);
        band
    }

    /// An all-pass, which turns the phase round once over about `hz / q` round `hz`.
    pub(super) fn all_pass(rate: f32, hz: f32, q: f32) -> Biquad {
        let (sin, cos) = (TAU * hz / rate).sin_cos();
        let alpha = sin / (2.0 * q);
        let [near, turn] = [1.0 - alpha, -2.0 * cos].map(|x| x / (1.0 + alpha));
        Biquad { b: [near, turn, 1.0], a: [turn, near], z: [0.0; 2] }
    }

    pub(super) fn low_pass(rate: f32, hz: f32, q: f32) -> Biquad {
        let (sin, cos) = (TAU * hz / rate).sin_cos();
        let alpha = sin / (2.0 * q);
        let norm = 1.0 / (1.0 + alpha);
        let b = (1.0 - cos) * 0.5 * norm;
        Biquad { b: [b, 2.0 * b, b], a: [-2.0 * cos * norm, (1.0 - alpha) * norm], z: [0.0; 2] }
    }

    pub(super) fn high_pass(rate: f32, hz: f32, q: f32) -> Biquad {
        let mut band = Biquad::low_pass(rate, hz, q);
        let b = band.b[0] * (1.0 + (TAU * hz / rate).cos()) / (1.0 - (TAU * hz / rate).cos());
        band.b = [b, -2.0 * b, b];
        band
    }

    pub(super) fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Something that rings when it is hit: too many modes to tell apart, so a hit is a click and noise that dies away in
/// bands.
#[derive(Debug)]
pub(super) struct Metal {
    /// Each band's middle, Hz, the seconds it takes to a tenth of its power, and how loud it rings.
    pub rings: [(f32, f32, f32); 5],
    /// How narrow the bands are.
    pub q: f32,
    /// The click's own band, Hz, and its peak against the ringing's.
    pub click: (f32, f32),
    /// Where the top falls off on the way in, Hz.
    pub top: f32,
    /// How much a band differs from hit to hit: its level, as an exponent (0.5 is 4 dB, the standard deviation, 1 is 7),
    /// and its place, octaves either way.
    pub varied: (f32, f32),
}

/// A [`Metal`] and what still rings in it.
#[derive(Debug, Clone)]
pub(super) struct Struck {
    metal: &'static Metal,
    pub noise: Noise,
    place: Noise,
    bands: [Biquad; 5],
    /// How loud each band rings now, and what is left of it a sample later.
    ringing: [f32; 5],
    fade: [f32; 5],
    click: Biquad,
    push: f32,
    top: Biquad,
    /// The seconds until it is silent ([`SILENT`]), and a sample's.
    left: f32,
    dt: f32,
}

/// How much one stone differs from the next ([`Metal::varied`]): in 13 gravel cabins (`~/rerbr-dev/references/onboards`,
/// `tint.py`) neighbouring octaves step by 5 to 8 dB more or less from one hit to another.
pub(super) const VARIED: (f32, f32) = (1.5, 0.75);
/// One part of the car, hit where it always is.
pub(super) const STEADY: (f32, f32) = (0.5, 0.0);
/// The loudest a thing rings, dB (RMS), and clicks (peak), whatever its bands add up to: past it a hit is another colour, not
/// louder. Without it one stone in some hundreds stands 14 dB over the ceiling, and the limiter takes all the rest down with it.
const LOUDEST: [f32; 2] = [-17.0, -10.0];
/// A hit's peak that cannot be heard, dB, and the seconds in which any has rung out.
const SILENT: f32 = -65.0;
const RINGS: f32 = 0.25;

impl Struck {
    pub(super) fn new(rate: f32, metal: &'static Metal, seed: u32) -> Struck {
        Struck {
            metal,
            noise: Noise(seed),
            place: Noise(!seed),
            bands: metal.rings.map(|(hz, ..)| Biquad::noise_band(rate, hz, metal.q)),
            ringing: [0.0; 5],
            // A tenth of the power is a time constant of ln(10) / 2.
            fade: metal.rings.map(|(_, ring, _)| (-std::f32::consts::LN_10 / 2.0 / (ring * rate)).exp()),
            click: Biquad::click(rate, metal.click.0),
            top: Biquad::low_pass(rate, metal.top, 0.7),
            push: 0.0,
            left: 0.0,
            dt: 1.0 / rate,
        }
    }

    /// Something hits it: `peak` as heard, `touch` seconds on it.
    pub(super) fn hit(&mut self, peak: f32, touch: f32) {
        if peak < level(SILENT) {
            return;
        }
        self.left = RINGS;
        // The spectrum of a push this long.
        let push = |hz: f32| 1.0 / (1.0 + (2.5 * hz * touch).powi(2));
        let ((varied, shift), noise, place) = (self.metal.varied, &mut self.noise, &mut self.place);
        // Whatever the spread, the mean power over the hits is the same.
        let mean = 0.64 * 2.0 * varied / (2.0 * varied).sinh();
        let mut spot = || mean * (varied * (noise.next() + noise.next())).exp();
        for ((ringing, band), (hz, _, share)) in self.ringing.iter_mut().zip(&mut self.bands).zip(self.metal.rings) {
            let spot = spot();
            let there = Biquad::noise_band(1.0 / self.dt, hz * (shift * place.next()).exp2(), self.metal.q);
            *band = Biquad { z: band.z, ..there };
            *ringing = (*ringing * *ringing + (peak * push(hz) * share * spot).powi(2)).sqrt();
        }
        let (hz, share) = self.metal.click;
        let click = spot() / 0.64;
        let [rings, clicks] = LOUDEST.map(level);
        let over = (self.ringing.iter().map(|r| r * r).sum::<f32>().sqrt() / rings).max(1.0);
        self.ringing.iter_mut().for_each(|r| *r /= over);
        self.push += (peak * push(hz) * share * click).min(clicks) * self.noise.next().signum();
    }

    pub(super) fn next(&mut self) -> f32 {
        if self.left <= 0.0 {
            return 0.0;
        }
        self.left -= self.dt;
        let x = self.noise.next();
        let mut sum = self.click.run(std::mem::take(&mut self.push) + ALIVE);
        for ((band, ringing), fade) in self.bands.iter_mut().zip(&mut self.ringing).zip(self.fade) {
            sum += band.run(x) * *ringing;
            *ringing = *ringing * fade + ALIVE;
        }
        self.top.run(sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The biggest hits of the most varied metal stay under the mix's ceiling, and still differ in colour.
    #[test]
    fn no_hit_is_louder_than_the_loudest() {
        static PLATE: Metal = Metal {
            rings: [
                (300.0, 0.02, 0.4),
                (600.0, 0.02, 1.0),
                (1200.0, 0.01, 1.0),
                (2400.0, 0.01, 0.9),
                (4800.0, 0.01, 0.4),
            ],
            q: 2.5,
            click: (2300.0, 1.6),
            top: 4200.0,
            varied: VARIED,
        };
        let mut struck = Struck::new(44100.0, &PLATE, 7);
        let peak = |_| {
            struck.hit(level(-3.0), 0.0001);
            (0..4410).map(|_| struck.next().abs()).fold(0.0f32, f32::max)
        };
        let most = (0..600).map(peak).fold(0.0f32, f32::max);
        assert!(most < level(0.0), "{} dB", 20.0 * (most / level(0.0)).log10());
    }

    /// However much its bands differ from hit to hit, a metal is as loud over many of them (under [`LOUDEST`]).
    #[test]
    fn variety_is_not_loudness() {
        const RINGS: [(f32, f32, f32); 5] =
            [(300.0, 0.02, 0.4), (600.0, 0.02, 1.0), (1200.0, 0.01, 1.0), (2400.0, 0.01, 0.9), (4800.0, 0.01, 0.4)];
        static SAME: Metal = Metal { rings: RINGS, q: 2.5, click: (2300.0, 1.6), top: 4200.0, varied: (0.1, 0.0) };
        static VARIES: Metal = Metal { rings: RINGS, q: 2.5, click: (2300.0, 1.6), top: 4200.0, varied: VARIED };
        let power = |metal| {
            let mut struck = Struck::new(44100.0, metal, 7);
            let hit = |_| {
                struck.hit(level(-30.0), 0.0001);
                (0..4410).map(|_| struck.next().powi(2)).sum::<f32>()
            };
            10.0 * (0..600).map(hit).sum::<f32>().log10()
        };
        assert!((power(&SAME) - power(&VARIES)).abs() < 1.5, "{} {}", power(&SAME), power(&VARIES));
    }
}
