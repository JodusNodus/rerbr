//! `--ffb-surface W` (ours, a trial; `notes/ngp.md` "Force feedback"): the road's texture added to the force from the
//! tyres on NGP's car. NGP's own front-wheel torque parts about the steering axis (their braking, drive and vertical
//! forces, `steer_parts`) carry the ground's roughness as far as the physics mesh resolves it; they come through a band
//! of [`LOW_HZ`]-[`HIGH_HZ`] (above it NGP's torque carries contact buzz, not road) and a soft limit. NGP's adds are
//! folded in by `rbr-standalone`'s `ngp_ffb`; this module reads no memory.

use std::cell::Cell;

/// The band's edges, Hz. Settings of ours: below the lower lies the pull, above the higher the buzz of the car's own
/// torque.
const LOW_HZ: f32 = 5.0;
const HIGH_HZ: f32 = 30.0;

/// The soft limit, times the car's sensitivity `S`. A setting of ours: under the p90 of the car's own torque, about
/// 0.36 `S` on the recorded drives, so a hard hit does not drown the steering.
const LIMIT: f32 = 0.3;

/// One band-pass: a one-pole low-pass, then a one-pole high-pass.
#[derive(Clone, Copy, Default)]
struct Band {
    low: f32,
    high: f32,
}

impl Band {
    /// Steps the band by `x` with the low-pass and high-pass coefficients `low` and `high`; returns its output.
    fn step(&mut self, x: f32, low: f32, high: f32) -> f32 {
        let last = self.low;
        self.low += (x - self.low) * low;
        self.high = high * (self.high + self.low - last);
        self.high
    }
}

/// The one-pole coefficients of the band `lo_hz`-`hi_hz` at steps of `dt` s: (low-pass, high-pass).
fn coefficients(lo_hz: f32, hi_hz: f32, dt: f32) -> (f32, f32) {
    let pole = |hz: f32| 1.0 / (2.0 * std::f32::consts::PI * hz);
    (dt / (pole(hi_hz) + dt), pole(lo_hz) / (pole(lo_hz) + dt))
}

/// The texture's filter and its value, in the units of NGP's torque.
#[derive(Clone, Copy, Default)]
struct State {
    band: Band,
    value: f32,
}

/// The texture at a weight, folded a step at a time.
pub struct Texture {
    weight: f32,
    state: Cell<State>,
}

impl Texture {
    pub fn new(weight: f32) -> Self {
        Texture { weight, state: Cell::new(State::default()) }
    }

    /// Folds one step of `dt` s: `input`, the front wheels' braking, drive and vertical forces about their steering
    /// axes in the units of NGP's torque (`rbr-standalone`'s `ngp_ffb::fold_texture`), at the soft limit of a car of
    /// sensitivity `max_torque`.
    pub fn step(&self, input: f32, max_torque: f32, dt: f32) {
        let limit = LIMIT * max_torque;
        let (low, high) = coefficients(LOW_HZ, HIGH_HZ, dt);
        let mut s = self.state.get();
        s.value = limit * libm::tanhf(s.band.step(input, low, high) / limit);
        self.state.set(s);
    }

    /// Back to the stage start: the filter at rest.
    pub fn reset(&self) {
        self.state.set(State::default());
    }

    /// The texture's torque, in the units of NGP's.
    pub fn torque(&self) -> f32 {
        self.weight * self.state.get().value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The peak output of the texture's band over the second half of 10 s of `input`, at the game's step.
    fn band_gain(input: &dyn Fn(f32) -> f32) -> f32 {
        let dt = 1.0 / 720.0;
        let (low, high) = coefficients(LOW_HZ, HIGH_HZ, dt);
        let (mut band, mut peak) = (Band::default(), 0.0f32);
        for k in 0..7200 {
            let y = band.step(input(k as f32 * dt), low, high);
            if k > 3600 {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    fn wave(hz: f32) -> impl Fn(f32) -> f32 {
        move |t: f32| (2.0 * std::f32::consts::PI * hz * t).sin()
    }

    /// A 15 Hz wave through [`Texture::step`] comes out at the weight, within the soft limit; a steady pull (a cornering
    /// load) does not.
    #[test]
    fn a_steps_parts_give_the_texture_at_the_weight_and_hold_the_pull_out() {
        let (dt, max_torque) = (1.0 / 720.0, 100.0);
        let run = |weight: f32, input: &dyn Fn(f32) -> f32| {
            let texture = Texture::new(weight);
            let mut peak = 0.0f32;
            for k in 0..7200 {
                texture.step(input(k as f32 * dt), max_torque, dt);
                if k > 3600 {
                    peak = peak.max(texture.torque().abs());
                }
            }
            peak
        };
        let (one, two) = (run(1.0, &wave(15.0)), run(2.0, &wave(15.0)));
        assert!(one > 0.5 && one < LIMIT * max_torque, "{one}");
        assert!((two / one - 2.0).abs() < 1e-4, "{one} {two}");
        assert!(run(1.0, &|_| 5.0) < 0.1);
    }

    /// The band passes a 15 Hz wave about whole, and holds a steady input (the pull) and a 120 Hz one down.
    #[test]
    fn the_band_keeps_the_texture_and_drops_the_pull_and_the_buzz() {
        assert!(band_gain(&wave(15.0)) > 0.7, "{}", band_gain(&wave(15.0)));
        assert!(band_gain(&|_| 1.0) < 0.01, "{}", band_gain(&|_| 1.0));
        assert!(band_gain(&wave(120.0)) < 0.3, "{}", band_gain(&wave(120.0)));
    }
}
