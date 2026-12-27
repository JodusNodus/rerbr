//! One of our engine loops as it sounds in a real cabin (`super`): the loop is split into what repeats every engine cycle,
//! the tone, and the rest, the noise; each octave of the two is then brought to its level in real cabins ([`ON`],
//! [`OFF`]). Our loops were fitted to onboard recordings whole, so they hold the road and the wind of those too, and
//! their upper harmonics drown in it.

use std::sync::Arc;

use crate::data::Wave;
use crate::engine::Rng;
use crate::mixer::voices::interpolate;

/// The octaves' upper edges, Hz: the first band is 44 to 88 Hz with all below it, the last all above 5657.
const EDGES: [f32; 7] = [88.0, 177.0, 354.0, 707.0, 1414.0, 2828.0, 5657.0];
const BANDS: usize = EDGES.len() + 1;

/// Where an octave of the tone and of the noise belong, dB under the whole loop. The tone below 354 Hz is the car's own;
/// above 2.8 kHz the recordings' harmonics are lost in the noise.
#[derive(Debug, Clone, Copy)]
struct Levels {
    tone: [f32; BANDS],
    noise: [f32; BANDS],
}

/// The median of 15 cabins on and off load (`notes/sound.md` "Rally cabin"), the noise 3 dB lower: the road and the air
/// that make the rest play on their own.
const ON: Levels = Levels {
    tone: [f32::NAN, f32::NAN, f32::NAN, -13.0, -18.0, -23.0, -36.0, -55.0],
    noise: [-24.0, -21.0, -20.0, -21.0, -21.0, -26.0, -32.0, -45.0],
};
const OFF: Levels = Levels {
    tone: [f32::NAN, f32::NAN, f32::NAN, -14.0, -20.0, -26.0, -38.0, -55.0],
    noise: [-21.0, -18.0, -17.0, -18.0, -20.0, -25.0, -32.0, -46.0],
};
/// The most a band of the tone is raised, and lowered, as a gain; what is missing after that comes from [`pulses`].
const TONE_RANGE: [f32; 2] = [0.6, 2.8];
/// How sharp [`pulses`] are, and how much each engine cycle's differ.
const SHARP: f32 = 4.0;
const UNEVEN: f32 = 0.25;

/// `wave`, a loop of `cycles` whole engine cycles at a throttle `on` or off, as the cabin has it, at its own level.
pub(crate) fn clear(wave: &Wave, cycles: usize, on: bool) -> Arc<Wave> {
    let x = &wave.samples;
    let period = x.len() as f64 / cycles as f64;
    let points = period.ceil() as usize;
    let mean = |p: usize| {
        let at = |c: usize| interpolate(x, true, (c as f64 + p as f64 / points as f64) * period, 1.0);
        (0..cycles).map(at).sum::<f32>() / cycles as f32
    };
    let cycle: Vec<f32> = (0..points).map(mean).collect();
    let turn = |i: usize| (i as f64 / period).fract() * points as f64;
    let tone: Vec<f32> = (0..x.len()).map(|i| interpolate(&cycle, true, turn(i), 1.0)).collect();
    let noise: Vec<f32> = x.iter().zip(&tone).map(|(x, t)| x - t).collect();
    let pulses = pulses(&tone, cycles);

    let whole = rms(x);
    let levels = if on { ON } else { OFF };
    let target = |db: f32| whole * 10f32.powf(db / 20.0);
    let mut out = vec![0.0; x.len()];
    let mut add = |band: &[f32], gain: f32| out.iter_mut().zip(band).for_each(|(o, s)| *o += s * gain);
    let split = |x: &[f32]| bands(x, wave.rate);
    for (band, (tone, (pulses, noise))) in
        split(&tone).iter().zip(split(&pulses).iter().zip(&split(&noise))).enumerate()
    {
        let quiet = |level: f32| level.max(1e-3);
        add(noise, (target(levels.noise[band]) / quiet(rms(noise))).min(1.0));
        if levels.tone[band].is_nan() {
            add(tone, 1.0);
            continue;
        }
        let (want, has) = (target(levels.tone[band]), rms(tone));
        let gain = (want / quiet(has)).clamp(TONE_RANGE[0], TONE_RANGE[1]);
        add(tone, gain);
        let missing = (want.powi(2) - (has * gain).powi(2)).max(0.0).sqrt();
        add(pulses, missing / quiet(rms(pulses)));
    }
    let level = whole / rms(&out).max(1e-3);
    Arc::new(Wave { rate: wave.rate, samples: out.iter().map(|s| s * level).collect() })
}

/// The tone's peaks sharpened to pulses, which have harmonics as high as the band goes at the firing's own angles, each
/// cycle's a little stronger or weaker.
fn pulses(tone: &[f32], cycles: usize) -> Vec<f32> {
    let peak = tone.iter().fold(1e-3f32, |m, s| m.max(s.abs()));
    let mut rng = Rng::new(0x2f1b);
    let strength: Vec<f32> = (0..cycles).map(|_| 1.0 + UNEVEN * (rng.rand() as f32 / 16384.0 - 1.0)).collect();
    let at = |i: usize| {
        let turn = i as f32 / tone.len() as f32 * cycles as f32;
        let (k, t) = (turn as usize, turn.fract());
        strength[k % cycles] * (1.0 - t) + strength[(k + 1) % cycles] * t
    };
    tone.iter().enumerate().map(|(i, s)| (SHARP * s / peak).exp() * at(i)).collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

/// The loop `x` in its octaves, the lowest first, which add up to it again: each is what the next low-pass takes off.
fn bands(x: &[f32], rate: u32) -> Vec<Vec<f32>> {
    let mut rest = x.to_vec();
    let mut out = Vec::with_capacity(BANDS);
    for &edge in EDGES.iter().rev() {
        let low = low_pass(&rest, edge, rate);
        out.push(rest.iter().zip(&low).map(|(r, l)| r - l).collect());
        rest = low;
    }
    out.push(rest);
    out.reverse();
    out
}

/// The loop `x` through a second-order Butterworth low-pass forward and back, which leaves its phase alone, round its
/// seam.
fn low_pass(x: &[f32], cutoff: f32, rate: u32) -> Vec<f32> {
    let k = (std::f64::consts::PI * f64::from(cutoff) / f64::from(rate)).tan();
    let norm = 1.0 / (1.0 + std::f64::consts::SQRT_2 * k + k * k);
    let (b, a1, a2) = (k * k * norm, 2.0 * (k * k - 1.0) * norm, (1.0 - std::f64::consts::SQRT_2 * k + k * k) * norm);
    let mut y = x.to_vec();
    for _ in 0..2 {
        let (mut z1, mut z2) = (0.0, 0.0);
        let mut run = |x: f32| {
            let x = f64::from(x);
            let out = b * x + z1;
            z1 = 2.0 * b * x - a1 * out + z2;
            z2 = b * x - a2 * out;
            out as f32
        };
        // The end of the loop first, so the filter stands where the seam leaves it.
        let lead = y.len().saturating_sub(rate as usize / 10);
        for &s in &y[lead..] {
            run(s);
        }
        y.iter_mut().for_each(|s| *s = run(*s));
        y.reverse();
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loop of 20 cycles: a tone at the second order with an eighth of it in noise.
    fn loop_of(noise: f32) -> Wave {
        let mut rng = Rng::new(7);
        let samples = (0..44_100)
            .map(|i| {
                let turn = i as f32 / 2205.0;
                let s = (turn * 4.0 * std::f32::consts::TAU).sin() + noise * (rng.rand() as f32 / 16384.0 - 1.0);
                s * 8000.0
            })
            .collect();
        Wave { rate: 44_100, samples }
    }

    #[test]
    fn octaves_add_up_to_the_loop() {
        let wave = loop_of(1.0);
        let split = bands(&wave.samples, wave.rate);
        for i in (0..wave.samples.len()).step_by(997) {
            let sum: f32 = split.iter().map(|b| b[i]).sum();
            assert!((sum - wave.samples[i]).abs() < 0.1, "{i}: {sum} {}", wave.samples[i]);
        }
    }

    #[test]
    fn the_noise_goes_down_and_the_harmonics_come_up() {
        let wave = loop_of(1.0);
        let out = clear(&wave, 20, true);
        assert_eq!(out.samples.len(), wave.samples.len());
        assert!((rms(&out.samples) / rms(&wave.samples) - 1.0).abs() < 1e-3);
        // What repeats from cycle to cycle and what does not, from 1.4 to 2.8 kHz.
        let shares = |w: &Wave| {
            let band = &bands(&w.samples, w.rate)[5];
            let mean: Vec<f32> = (0..2205).map(|p| (0..20).map(|c| band[c * 2205 + p]).sum::<f32>() / 20.0).collect();
            let rest: Vec<f32> = band.iter().enumerate().map(|(i, s)| s - mean[i % 2205]).collect();
            [rms(&mean), rms(&rest)].map(|v| 20.0 * (v / rms(&w.samples)).log10())
        };
        let [was, now] = [&wave, &out].map(shares);
        assert!(now[1] < was[1] - 4.0 && now[0] > was[0] + 10.0, "{was:?} {now:?}");
    }
}
