//! The engine off the roadside (ours; the tuning constants below are game feel, `notes/sound.md` "Engine"). A
//! [`Roadside`] is the presentation's probe of the stage beside the car (`rbr_render::roadside`). Each side's delay is
//! the round trip to its nearest reflecting surface, its gain falls with distance and rises with the surface's size and
//! hardness ([`side_gain`]), its low-pass closes with distance and softness ([`side_cutoff`]), and a hard ceiling (a
//! bridge) adds a short tap to both sides. Open ground on both sides fades them to nothing. Delay, gain and cutoff glide
//! ([`DELAY_GLIDE`], [`GAIN_GLIDE`]) so a change does not zipper while trees and posts going by still flutter; the delay
//! glides no faster than a passing reflector's (a Doppler bend, [`DELAY_SLEW`]), and a jump to a new surface crossfades
//! ([`JUMP_METRES`]).
//!
//! 1.02 plays two fixed ones in place of the roadside, 1.6 and 1.4 m to the sides (rbr-recomp `notes/sound.md` 5.4), whose
//! ring, path and outside cutoff these keep.

use crate::mixer::voices::OnePole;

/// The ring's length (`+0x205bc`, 0x8000 words).
const RING: usize = 0x8000;
/// Seconds a metre at 340 m/s (0x7319d8), and the longest delay, samples (0x60c0).
const PER_METRE: f32 = 0.002_941_176_5;
const MAX_DELAY: usize = 0x60c0;
/// The cutoff's floor and cap, and the cap's fall with the camera's distance (0x72bf14 320 times 0x7304a0 50).
const FLOOR: f32 = 100.0;
const CAP: f32 = 2000.0;
const PER_DISTANCE: f32 = 16000.0;

/// Ours (tuning): the gain of a full-size surface of hardness 1 at [`NEAR`] m or nearer, and the most a side takes. Set
/// so a forest stage's average is about 1, 1.02's fixed one.
pub const ECHO_GAIN: f32 = 4.5;
pub const GAIN_CAP: f32 = 2.0;
/// Ours (tuning): the distance, m, inside which a side's echo is full; beyond it the gain falls as `NEAR / d`.
pub const NEAR: f32 = 5.0;
/// Ours (tuning): the cutoff, Hz, of a soft surface (a bank, a hedge of trunks) and a hard one (rock, a wall, metal),
/// near; it halves by [`ROLL_OFF`] m.
pub const SOFT_CUTOFF: f32 = 1200.0;
pub const HARD_CUTOFF: f32 = 6000.0;
pub const ROLL_OFF: f32 = 40.0;
/// Ours (tuning): the overhead tap's share of a side's gain law.
pub const OVERHEAD_SHARE: f32 = 0.7;
/// Ours (tuning): the time constants, s, the delay and the gain and cutoff glide toward the probe's with.
pub const DELAY_GLIDE: f32 = 0.03;
pub const GAIN_GLIDE: f32 = 0.025;
/// Ours: the fastest the delay glides, samples a sample: a passing reflector's own rate at 100 km/h
/// (`2 v / 340`), so the glide bends the pitch no more than a real one does.
pub const DELAY_SLEW: f32 = 0.16;
/// Ours (tuning): a delay change longer than this, m of path, is a new surface (the nearest tree changing): the tap
/// crossfades to it over [`JUMP_FADE`] s in place of gliding.
pub const JUMP_METRES: f32 = 1.5;
pub const JUMP_FADE: f32 = 0.02;

/// One side's nearest reflecting surface, as the probe sees it: its distance, m, from the car, how much of the side
/// it fills (0 none, 1 a wall), and how hard it is (0 soft, 1 rock or metal).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Side {
    pub distance: f32,
    pub size: f32,
    pub hardness: f32,
}

/// The roadside about the car: its left and right as the listener hears them (the presentation swaps them for a
/// camera facing the car), and a ceiling over it (`distance` its height).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Roadside {
    pub sides: [Side; 2],
    pub overhead: Side,
}

/// A side's gain (ours): [`ECHO_GAIN`] times size and hardness, falling as `NEAR / distance` beyond [`NEAR`], at
/// most [`GAIN_CAP`].
pub fn side_gain(side: &Side) -> f32 {
    let gain = ECHO_GAIN * side.size.clamp(0.0, 1.0) * side.hardness.clamp(0.0, 1.0) * (NEAR / side.distance.max(NEAR));
    gain.min(GAIN_CAP)
}

/// A side's cutoff, Hz (ours): from [`SOFT_CUTOFF`] to [`HARD_CUTOFF`] with hardness, halved by [`ROLL_OFF`] m, under
/// 1.02's cap for a camera `distance` m from the car.
pub fn side_cutoff(side: &Side, distance: f32) -> f32 {
    let surface = (SOFT_CUTOFF + (HARD_CUTOFF - SOFT_CUTOFF) * side.hardness.clamp(0.0, 1.0))
        / (1.0 + side.distance.max(0.0) / ROLL_OFF);
    let cap = (PER_DISTANCE / distance).min(CAP);
    surface.min(cap).max(FLOOR.min(cap))
}

/// A side's delay, samples at `rate`: the round trip to its surface.
pub fn side_delay(side: &Side, rate: u32) -> f32 {
    (2.0 * side.distance.max(0.0) * PER_METRE * rate as f32).min(MAX_DELAY as f32)
}

/// The echoes' state.
#[derive(Debug, Clone)]
pub struct Reflections {
    ring: Vec<f32>,
    at: usize,
    /// The left, right and overhead taps' filters.
    low_pass: [OnePole; 3],
    /// The taps' current delay (samples), scale and cutoff; `None` until the first block.
    taps: Option<[Tap; 3]>,
}

/// One tap of the ring: its delay, samples, the scale on the ring's sample, and its cutoff, Hz; while it crossfades
/// to a new delay, the delay it leaves and the fade's progress (1 done).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tap {
    delay: f32,
    scale: f32,
    cutoff: f32,
    from: f32,
    fade: f32,
}

impl Tap {
    fn new(delay: f32, scale: f32, cutoff: f32) -> Tap {
        Tap { delay, scale, cutoff, from: delay, fade: 1.0 }
    }
}

impl Default for Reflections {
    fn default() -> Self {
        Reflections { ring: vec![0.0; RING], at: 0, low_pass: Default::default(), taps: None }
    }
}

impl Reflections {
    /// The taps the roadside asks for; a side with nothing keeps its delay and fades.
    fn target(&self, roadside: &Roadside, rate: u32, distance: f32) -> [Tap; 3] {
        let surfaces = [roadside.sides[0], roadside.sides[1], roadside.overhead];
        std::array::from_fn(|i| {
            let side = &surfaces[i];
            let share = if i == 2 { OVERHEAD_SHARE } else { 1.0 };
            let gain = side_gain(side) * share;
            let delay = match self.taps {
                Some(taps) if gain <= 0.0 => taps[i].delay,
                _ => side_delay(side, rate),
            };
            // 1.02 takes a gain of 1 as half the block's level (`Blend90` 0x4b8e90).
            Tap::new(delay, gain * 0.5, side_cutoff(side, distance))
        })
    }

    /// Adds what `roadside` sends back of the engine's block `raw` into `out` at `gain`, heard `distance` m from the car.
    pub fn add(&mut self, raw: &[f32], rate: u32, distance: f32, roadside: &Roadside, gain: f32, out: &mut [[f32; 2]]) {
        let target = self.target(roadside, rate, distance);
        let mut taps = self.taps.unwrap_or(target);
        let per = |tau: f32| 1.0 - (-1.0 / (tau * rate as f32)).exp();
        let (kd, kg) = (per(DELAY_GLIDE), per(GAIN_GLIDE));
        let (jump, step) = (JUMP_METRES * PER_METRE * rate as f32, 1.0 / (JUMP_FADE * rate as f32));
        // The cutoff glides once a block, by the block's share of the gain's time constant.
        let kc = 1.0 - (1.0 - kg).powi(raw.len().min(out.len()) as i32);
        for (tap, (filter, want)) in taps.iter_mut().zip(self.low_pass.iter_mut().zip(&target)) {
            tap.cutoff += (want.cutoff - tap.cutoff) * kc;
            filter.retune(rate, tap.cutoff);
        }
        for (frame, &x) in out.iter_mut().zip(raw) {
            self.ring[self.at] = x;
            for (tap, want) in taps.iter_mut().zip(&target) {
                let to = want.delay - tap.delay;
                if tap.fade < 1.0 {
                    tap.fade = (tap.fade + step).min(1.0);
                } else if to.abs() > jump {
                    (tap.from, tap.delay, tap.fade) = (tap.delay, want.delay, 0.0);
                } else {
                    tap.delay += (to * kd).clamp(-DELAY_SLEW, DELAY_SLEW);
                }
                tap.scale += (want.scale - tap.scale) * kg;
            }
            let ring = &self.ring;
            let at = self.at;
            let read = |delay: f32| {
                let whole = delay as usize;
                let a = ring[(at + RING - whole) % RING];
                let frac = delay - whole as f32;
                if frac == 0.0 {
                    a
                } else {
                    a + (ring[(at + 2 * RING - whole - 1) % RING] - a) * frac
                }
            };
            let filters = &mut self.low_pass;
            let delayed: [f32; 3] = std::array::from_fn(|i| {
                // A silent tap skips its filter (the overhead one without a ceiling).
                if taps[i].scale == 0.0 {
                    0.0
                } else {
                    let tap = &taps[i];
                    let y = if tap.fade < 1.0 {
                        read(tap.from) + (read(tap.delay) - read(tap.from)) * tap.fade
                    } else {
                        read(tap.delay)
                    };
                    filters[i].run(y) * tap.scale
                }
            });
            for side in 0..2 {
                frame[side] += (delayed[side] + delayed[2]) * gain;
            }
            self.at = (self.at + 1) % RING;
        }
        self.taps = Some(taps);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(distance: f32, hardness: f32) -> Side {
        Side { distance, size: 1.0, hardness }
    }

    #[test]
    fn the_delay_is_the_round_trip_to_the_surface() {
        // 10 m out and back at 340 m/s: 58.8 ms.
        assert!((side_delay(&wall(10.0, 1.0), 44100) - 20.0 / 340.0 * 44100.0).abs() < 0.01);
        assert_eq!(side_delay(&wall(0.0, 1.0), 48000), 0.0);
        assert_eq!(side_delay(&wall(1000.0, 1.0), 48000), MAX_DELAY as f32);
    }

    #[test]
    fn the_gain_falls_with_distance_and_softness_and_is_zero_with_nothing() {
        // Under the cap: a soft surface.
        let soft = |d: f32| side_gain(&wall(d, 0.25));
        assert_eq!(soft(1.0), ECHO_GAIN / 4.0);
        assert_eq!(soft(NEAR), ECHO_GAIN / 4.0);
        assert!((soft(4.0 * NEAR) - ECHO_GAIN / 16.0).abs() < 1e-6);
        assert!((side_gain(&Side { size: 0.5, ..wall(NEAR, 0.25) }) - ECHO_GAIN / 8.0).abs() < 1e-6);
        // A hard wall at arm's length is held at the cap.
        assert_eq!(side_gain(&wall(1.0, 1.0)), GAIN_CAP);
        assert_eq!(side_gain(&Side::default()), 0.0);
    }

    #[test]
    fn the_cutoff_closes_with_distance_and_softness_under_the_far_cap() {
        let near = |s: &Side| side_cutoff(s, 1.0);
        assert_eq!(near(&wall(0.0, 1.0)), CAP);
        assert_eq!(near(&wall(0.0, 0.0)), SOFT_CUTOFF);
        assert_eq!(near(&wall(ROLL_OFF, 0.0)), SOFT_CUTOFF / 2.0);
        assert!(near(&wall(5.0, 0.2)) > near(&wall(30.0, 0.2)));
        assert_eq!(side_cutoff(&wall(0.0, 1.0), 160.0), 100.0);
    }

    /// The first sample each side of `out` that is not silent.
    fn onsets(out: &[[f32; 2]]) -> [usize; 2] {
        std::array::from_fn(|side| out.iter().position(|f| f[side].abs() > 1e-3).unwrap())
    }

    #[test]
    fn a_probed_side_comes_back_after_its_round_trip_and_open_ground_is_silent() {
        let roadside = Roadside { sides: [wall(3.4, 1.0), wall(6.8, 1.0)], overhead: Side::default() };
        let mut r = Reflections::default();
        let mut raw = vec![0.0; 2000];
        raw[0] = 10000.0;
        let mut out = vec![[0.0; 2]; 2000];
        r.add(&raw, 44100, 1.0, &roadside, 1.0, &mut out);
        // 6.8 m and 13.6 m of path: 882 and 1764 samples (the fractional read may lead by one).
        let [left, right] = onsets(&out);
        assert!((881..=882).contains(&left) && (1763..=1764).contains(&right), "{left} {right}");
        let mut r = Reflections::default();
        let raw = vec![1000.0; 2000];
        let mut out = vec![[0.0; 2]; 2000];
        r.add(&raw, 44100, 1.0, &Roadside::default(), 1.0, &mut out);
        assert!(out.iter().all(|f| *f == [0.0; 2]));
    }

    #[test]
    fn a_change_of_roadside_glides_without_a_step() {
        let mut r = Reflections::default();
        let raw: Vec<f32> = (0..4410).map(|i| (i as f32 * 0.05).sin() * 8000.0).collect();
        let near = Roadside { sides: [wall(2.0, 1.0); 2], overhead: Side::default() };
        let far = Roadside { sides: [wall(20.0, 0.3); 2], overhead: Side::default() };
        let mut out = vec![[0.0; 2]; 4410];
        r.add(&raw, 44100, 3.0, &near, 1.0, &mut out);
        let mut next = vec![[0.0; 2]; 4410];
        r.add(&raw, 44100, 3.0, &far, 1.0, &mut next);
        // No sample-to-sample jump over the change much above the signal's own slope.
        let slope = |o: &[[f32; 2]]| o.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0f32, f32::max);
        let joined: Vec<[f32; 2]> = out[4000..].iter().chain(&next[..400]).copied().collect();
        assert!(slope(&joined) <= slope(&out[2000..]) * 1.5, "{} {}", slope(&joined), slope(&out[2000..]));
        // And it has moved most of the way by the end of the second block (0.1 s, past 2.5 gain glides).
        let tail = next[4000..].iter().map(|f| f[0].abs()).fold(0.0f32, f32::max);
        let head = out[4000..].iter().map(|f| f[0].abs()).fold(0.0f32, f32::max);
        assert!(tail < head * 0.2, "{tail} {head}");
    }
}
