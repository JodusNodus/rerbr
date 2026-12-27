//! One of our engine loops as it sounds in a real cabin (`super`): the loop is split into what repeats every engine cycle,
//! the tone, and the rest, the noise; each band of the two is then brought to its level in real cabins ([`ON`],
//! [`OFF`]). Our loops were fitted to onboard recordings whole, so they hold the road and the wind of those too, and
//! their upper harmonics drown in it.

use std::sync::Arc;

use crate::data::Wave;
use crate::engine::Rng;
use crate::mixer::voices::interpolate;

/// The bands' upper edges, Hz: octaves, the first 44 to 88 Hz with all below it, the last all above 5657; half octaves
/// from 1414, as the harmonics of a whole one would gather at its foot.
const EDGES: [f32; 9] = [88.0, 177.0, 354.0, 707.0, 1414.0, 2000.0, 2828.0, 4000.0, 5657.0];
const BANDS: usize = EDGES.len() + 1;

/// Where a band of the tone and of the noise belong, dB under the whole loop. The tone below 354 Hz is the car's own;
/// above 2.8 kHz the recordings' harmonics are lost in the noise.
#[derive(Debug, Clone, Copy)]
struct Levels {
    tone: [f32; BANDS],
    noise: [f32; BANDS],
}

/// The median of 15 cabins on and off load (`notes/sound.md` "Rally cabin"), the noise 3 dB lower: the road and the air
/// that make the rest play on their own.
const ON: Levels = Levels {
    tone: [f32::NAN, f32::NAN, f32::NAN, -13.0, -18.0, -25.0, -28.0, -35.0, -42.0, -55.0],
    noise: [-24.0, -21.0, -20.0, -21.0, -21.0, -28.0, -30.5, -34.0, -37.0, -45.0],
};
const OFF: Levels = Levels {
    tone: [f32::NAN, f32::NAN, f32::NAN, -14.0, -20.0, -27.0, -31.0, -38.0, -45.0, -55.0],
    noise: [-21.0, -18.0, -17.0, -18.0, -20.0, -27.0, -29.5, -34.0, -37.0, -46.0],
};
/// How much louder than the loops have it the engine is off the throttle, dB, and the rpm from which it is, which leaves
/// the idle alone: a cabin hardly goes quiet when the driver lifts.
const OVERRUN: f32 = 3.0;
const OVERRUN_FROM: [f32; 2] = [2000.0, 3500.0];
/// The most a band of the tone is raised, and lowered, as a gain; what is missing after that comes from [`pulses`].
const TONE_RANGE: [f32; 2] = [0.6, 2.8];
/// How sharp [`pulses`] are, how much each firing's differ, and the most firings a cycle has.
const SHARP: f32 = 4.0;
const UNEVEN: f32 = 0.15;
const MOST_FIRES: usize = 12;

/// `wave`, a loop of `cycles` whole engine cycles at a throttle `on` or off, as the cabin has it, [`super::RAISED`] over its own level.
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
    let pulses = pulses(&cycle, cycles, x.len());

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
    let raised = super::RAISED + if on { 0.0 } else { overrun(period, wave.rate) };
    let level = whole / rms(&out).max(1e-3) * 10f32.powf(raised / 20.0);
    Arc::new(Wave { rate: wave.rate, samples: out.iter().map(|s| s * level).collect() })
}

/// The tone's firing sharpened to pulses, which have harmonics as high as the band goes: every firing the same but for a
/// little ([`UNEVEN`]), so they stand on the firing's multiples as a real engine's do, and not on every half order.
fn pulses(cycle: &[f32], cycles: usize, len: usize) -> Vec<f32> {
    let fires = firing(cycle);
    let step = cycle.len() as f64 / fires as f64;
    let mean = |p: usize| {
        (0..fires).map(|k| interpolate(cycle, true, p as f64 + k as f64 * step, 1.0)).sum::<f32>() / fires as f32
    };
    let even: Vec<f32> = (0..cycle.len()).map(mean).collect();
    let peak = even.iter().fold(1e-3f32, |m, s| m.max(s.abs()));
    let sharp: Vec<f32> = even.iter().map(|s| (SHARP * s / peak).exp()).collect();
    let mut rng = Rng::new(0x2f1b);
    let all = cycles * fires;
    let strength: Vec<f32> = (0..all).map(|_| 1.0 + UNEVEN * (rng.rand() as f32 / 16384.0 - 1.0)).collect();
    let at = |i: usize| {
        let turn = i as f64 / len as f64 * cycles as f64;
        let fire = turn * fires as f64;
        let (k, t) = (fire as usize, fire.fract() as f32);
        let strength = strength[k % all] * (1.0 - t) + strength[(k + 1) % all] * t;
        interpolate(&sharp, true, turn.fract() * cycle.len() as f64, 1.0) * strength
    };
    (0..len).map(at).collect()
}

/// How often the engine fires in a cycle: the strongest of the cycle's first [`MOST_FIRES`] harmonics.
fn firing(cycle: &[f32]) -> usize {
    let power = |k: usize| {
        let turn = |i: usize| (k * i) as f32 / cycle.len() as f32 * std::f32::consts::TAU;
        let [re, im] = [f32::cos, f32::sin].map(|f| cycle.iter().enumerate().map(|(i, s)| s * f(turn(i))).sum::<f32>());
        re * re + im * im
    };
    (1..=MOST_FIRES).max_by(|a, b| power(*a).total_cmp(&power(*b))).unwrap_or(1)
}

/// [`OVERRUN`] at the speed of a cycle `period` samples long, dB.
fn overrun(period: f64, rate: u32) -> f32 {
    let rpm = 120.0 * rate as f32 / period as f32;
    let [from, full] = OVERRUN_FROM;
    OVERRUN * ((rpm - from) / (full - from)).clamp(0.0, 1.0)
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

/// The loop `x` in its bands, the lowest first, which add up to it again: each is what the next low-pass takes off.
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

    /// The added harmonics stand on the firing's multiples: four a cycle here.
    #[test]
    fn pulses_stand_on_the_firing() {
        let cycle: Vec<f32> = (0..2205)
            .map(|i| {
                let turn = i as f32 / 2205.0 * std::f32::consts::TAU;
                (4.0 * turn).sin() + 0.5 * (3.0 * turn).sin()
            })
            .collect();
        assert_eq!(firing(&cycle), 4);
        let made = pulses(&cycle, 20, 44_100);
        let line = |order: usize| {
            let turn = |i: usize| (order * i) as f32 / 2205.0 * std::f32::consts::TAU;
            let sums = [f32::cos, f32::sin].map(|f| made.iter().enumerate().map(|(i, s)| s * f(turn(i))).sum::<f32>());
            sums[0].hypot(sums[1])
        };
        assert!(line(16) > 10.0 * line(15) && line(16) > 10.0 * line(14));
    }

    /// Off the throttle the loops are louder than they were, but not at idle.
    #[test]
    fn a_lift_leaves_the_idle_alone() {
        let turning = |rpm: f64| overrun(120.0 * 44_100.0 / rpm, 44_100);
        assert_eq!([900.0, 1900.0, 3600.0, 8000.0].map(turning), [0.0, 0.0, OVERRUN, OVERRUN]);
        // 20 cycles a second are 2400 rpm.
        let wave = loop_of(1.0);
        let [on, off] = [true, false].map(|on| rms(&clear(&wave, 20, on).samples));
        assert!((20.0 * (off / on).log10() - turning(2400.0)).abs() < 0.01);
    }

    #[test]
    fn the_noise_goes_down_and_the_harmonics_come_up() {
        let wave = loop_of(1.0);
        let out = clear(&wave, 20, true);
        assert_eq!(out.samples.len(), wave.samples.len());
        assert!((20.0 * (rms(&out.samples) / rms(&wave.samples)).log10() - super::super::RAISED).abs() < 0.01);
        // What repeats from cycle to cycle and what does not, from 1.4 to 2.8 kHz.
        let shares = |w: &Wave| {
            let band = &bands(&w.samples, w.rate)[5];
            let mean: Vec<f32> = (0..2205).map(|p| (0..20).map(|c| band[c * 2205 + p]).sum::<f32>() / 20.0).collect();
            let rest: Vec<f32> = band.iter().enumerate().map(|(i, s)| s - mean[i % 2205]).collect();
            [rms(&mean), rms(&rest)].map(|v| 20.0 * (v / rms(&w.samples)).log10())
        };
        let [was, now] = [&wave, &out].map(shares);
        assert!(now[1] < was[1] - 1.5 && now[0] > was[0] + 10.0, "{was:?} {now:?}");
    }
}
