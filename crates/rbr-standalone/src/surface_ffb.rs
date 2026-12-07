//! `--ffb-surface W` (ours, a trial; `notes/ngp.md` "Force feedback"): the road's texture added to the force from the
//! tyres. Two parts share one band and one soft limit: NGP's own front-wheel torque parts about the steering axis
//! (their braking, drive and vertical forces, `steer_parts`), which carry the ground's roughness down to what the
//! physics mesh resolves, and a synthetic road profile below the mesh's resolution, which the mesh cannot carry. The
//! mesh already holds the long waves (its median triangle edge is 2.5 m on track-11_O, 41_M and 54_E, measured
//! in-repo), so the synthetic profile holds only wavelengths under 2 m and the mesh's own bumps are not doubled.
//! Its spectrum follows ISO 8608: displacement PSD `G_d(n) = G_d(n0) (n/n0)^-2`, `n0 = 0.1` cycles/m. Reads the memory,
//! never writes it.

use std::cell::Cell;

use rbr_physics::car_body::store::CarStore;
use rbr_physics::mem::Mem;
use rbr_physics::tyre::layout::frame_of;
use rbr_physics::wheel::layout::{surface_classes, SteerTorque, TYRE_SCRATCH};
use rbr_step::runner::CAR_PTR;

use crate::steer_parts::{parts, steps, vertical_lever};
use crate::tyre_ffb::WHEELS;

/// The band's edges, Hz: below the lower the pull, above the higher the buzz.
const LOW_HZ: f32 = 5.0;
const HIGH_HZ: f32 = 30.0;

/// The soft limit, times the car's sensitivity `S` (NGP's torque's p90 is about 0.36 `S` on the recorded drives).
const LIMIT: f32 = 0.3;

/// ISO 8608's reference spatial frequency, cycles/m (fact: ISO 8608:2016 §6, the displacement PSD's `n0`).
const N0: f32 = 0.1;

/// The synthetic profile's longest wave, cycles/m: 2 m (inferred: the stage collision meshes' median triangle edge is
/// 2.5 m, so the mesh already carries waves of a few metres; cutting above 2 m keeps the synthetic below what the
/// mesh resolves).
const N_LO: f32 = 0.5;

/// The shortest wave, cycles/m: 0.1 m (guess: under the contact patch's averaging length, and past what the 5-30 Hz
/// band reaches at rally speeds).
const N_HI: f32 = 10.0;

/// The profile's sine components (guess: enough that each octave holds about seven components; more is smoother at
/// linear cost in `Texture::fold`).
const COMPONENTS: usize = 32;

/// The golden angle's turn, for the components' deterministic phases.
const PHASE_TURN: f64 = 0.6180339887498949;
/// The second wheel's phase offset, turns: decorrelates the two front wheels (guess).
const WHEEL_PHASE: f64 = 0.7548776662466927;

/// `G_d(n0)` by surface class, m^3 (fact: ISO 8608's class geometric means are A 16, B 64, C 256, D 1024 ×10^-6 m^3;
/// the class per surface is tagged below).
fn class_roughness(class: u32) -> f32 {
    match class {
        // Tarmac (class 2): about A to B (inferred: paved roads in good condition survey at A-B; the A/B
        // boundary 32 ×10^-6 splits the difference).
        2 => 32e-6,
        // Snow (class 3): B (guess: packed snow has no ISO class of its own; between tarmac and gravel, at B's mean).
        3 => 64e-6,
        // Gravel (class 1): C to D (inferred: unpaved roads survey rougher than paved; the C/D boundary 512 ×10^-6
        // splits the difference).
        1 => 512e-6,
        // Grass (class 5): D (guess: rough uncut verges at D's mean).
        5 => 1024e-6,
        // Rock (class 4): C to D (guess: as rough as gravel).
        4 => 512e-6,
        // Anything else: C's mean (guess).
        _ => 256e-6,
    }
}

/// The displacement PSD's `G_d(n0)` for the wheel's surface blend, m^3: the two classes' values by the second's
/// weight, moved towards D's 1024 ×10^-6 for loose soil in depth (guess: deeper loose soil rides rougher; grass is
/// already D, tarmac and snow keep their class whatever dust lies on them).
fn roughness(classes: [u32; 2], blend: f32, soil: f32) -> f32 {
    let base = class_roughness(classes[0]) * (1.0 - blend) + class_roughness(classes[1]) * blend;
    let dominant = classes[usize::from(blend > 0.5)];
    match dominant {
        1 | 4 | 5 => {
            let grown = (soil / 0.03).clamp(0.0, 1.0);
            base + (1024e-6 - base) * grown
        }
        _ => base,
    }
}

/// The `k`th component's spatial band, cycles/m: the `COMPONENTS` bands tile [`N_LO`]-[`N_HI`] in log space.
fn band(k: usize) -> (f32, f32) {
    let edge = |e: usize| N_LO * (N_HI / N_LO).powf(e as f32 / COMPONENTS as f32);
    (edge(k), edge(k + 1))
}

/// The `k`th component's phase for `wheel` (the seed is the wheel's index), radians: deterministic in the distance,
/// no clock and no randomness, so the same drive gives the same force.
fn phase(k: usize, wheel: usize) -> f64 {
    let turns = PHASE_TURN * (k + 1) as f64 + WHEEL_PHASE * wheel as f64;
    std::f64::consts::TAU * turns.fract()
}

/// The synthetic road elevation at travelled distance `s` (m) for `wheel`, with displacement PSD level `g0`
/// (`G_d(n0)`, m^3): the components' sines, each at the amplitude the band's share of an `n^-2` spectrum gives. A
/// wheel off the ground adds none (the caller skips it); the two front wheels differ by their phase seed, so the net
/// torque comes from their difference.
pub fn elevation(g0: f32, s: f64, wheel: usize) -> f32 {
    let mut z = 0.0f64;
    for k in 0..COMPONENTS {
        let (lo, hi) = band(k);
        let n = (lo * hi).sqrt();
        // The band's variance under G_d(n) = g0 (n/N0)^-2: g0 N0^2 (1/lo - 1/hi); the sine's amplitude is its root
        // times root two.
        let amplitude = (2.0 * f64::from(g0) * f64::from(N0 * N0) * (1.0 / f64::from(lo) - 1.0 / f64::from(hi))).sqrt();
        z += amplitude * (std::f64::consts::TAU * f64::from(n) * s + phase(k, wheel)).sin();
    }
    z as f32
}

/// The vertical force change (N) a road elevation `z` (m) works on the tyre of vertical stiffness `stiffness` (N/m)
/// carrying `load` (N): the stiffness times the elevation, bounded so the wheel cannot pull below zero load.
pub fn force_change(stiffness: f32, z: f32, load: f32) -> f32 {
    (stiffness * z).max(-load)
}

/// The texture's filter: its low-pass and high-pass stages' states and its value, in the units of NGP's torque.
#[derive(Clone, Copy, Default)]
struct State {
    low: f32,
    high: f32,
    value: f32,
    /// The car's travelled distance (m) the synthetic profile has reached: advanced by the forward speed each step,
    /// so the profile is a function of the distance and the temporal frequency follows speed by itself (`f = v n`).
    distance: f64,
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

    /// Folds the adds `torques` kept since the last call, each step of `dt` s, on the car in `mem`.
    pub fn fold(&self, mem: &Mem, torques: &[SteerTorque], dt: f32) {
        let car = mem.u32(CAR_PTR);
        let rack = mem.steering_rack_ratio(car);
        let limit = LIMIT * mem.max_ff_torque(car);
        let forward = mem.forward_speed(car);
        let pole = |hz: f32| 1.0 / (2.0 * std::f32::consts::PI * hz);
        let low = dt / (pole(HIGH_HZ) + dt);
        let high = pole(LOW_HZ) / (pole(LOW_HZ) + dt);
        let mut s = self.state.get();
        for step in steps(torques) {
            let sum: f64 = step.iter().filter_map(parts).map(|p| p.longitudinal + p.vertical).sum();
            s.distance += f64::from(forward) * f64::from(dt);
            let mut synthetic = 0.0;
            for torque in step.iter() {
                if let Some(add) = synthetic_wheel(mem, car, torque, s.distance) {
                    synthetic += add;
                }
            }
            let last = s.low;
            s.low += (rack * (sum + synthetic) as f32 - s.low) * low;
            s.high = high * (s.high + s.low - last);
            s.value = limit * (s.high / limit).tanh();
        }
        self.state.set(s);
    }

    /// Back to the stage start: no travelled distance, the filter at rest.
    pub fn reset(&self) {
        self.state.set(State::default());
    }

    /// The texture's torque, in the units of NGP's.
    pub fn torque(&self) -> f32 {
        self.weight * self.state.get().value
    }
}

/// The synthetic profile's torque add for one steered wheel's `torque` at travelled distance `s`: the elevation at
/// the wheel's roughness through the tyre's vertical stiffness (bounded by its load), through the same lever the
/// physics vertical part uses (the steering axis's inclination) -- the two front wheels' difference is the net torque.
/// None for a wheel off the ground, or without a stiffness or a load to work on. Reads the memory, never writes it.
fn synthetic_wheel(mem: &Mem, car: u32, torque: &SteerTorque, s: f64) -> Option<f64> {
    if !torque.on_ground {
        return None;
    }
    let lever = vertical_lever(torque)?;
    let wheel = mem.u32(car + WHEELS + 4 * torque.wheel);
    let frame = frame_of(mem, wheel + TYRE_SCRATCH);
    let stiffness = frame.state.vertical_stiffness;
    let load = frame.scratch.normal_force;
    if stiffness.is_nan() || load.is_nan() || stiffness <= 0.0 || load <= 0.0 {
        return None;
    }
    let (classes, blend) = surface_classes(mem, wheel + TYRE_SCRATCH);
    let g0 = roughness(classes, blend, frame.scratch.soil_thickness);
    let change = force_change(stiffness, elevation(g0, s, torque.wheel as usize), load);
    Some(lever * f64::from(change))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The band's two poles pass a 15 Hz wave about whole, and hold a steady input (the pull) and a 120 Hz one down.
    #[test]
    fn the_band_keeps_the_texture_and_drops_the_pull_and_the_buzz() {
        let dt = 1.0 / 720.0;
        let pole = |hz: f32| 1.0 / (2.0 * std::f32::consts::PI * hz);
        let (low, high) = (dt / (pole(super::HIGH_HZ) + dt), pole(super::LOW_HZ) / (pole(super::LOW_HZ) + dt));
        let gain = |input: &dyn Fn(f32) -> f32| {
            let (mut l, mut h, mut peak) = (0.0f32, 0.0f32, 0.0f32);
            for k in 0..7200 {
                let last = l;
                l += (input(k as f32 * dt) - l) * low;
                h = high * (h + l - last);
                if k > 3600 {
                    peak = peak.max(h.abs());
                }
            }
            peak
        };
        let wave = |hz: f32| move |t: f32| (2.0 * std::f32::consts::PI * hz * t).sin();
        assert!(gain(&wave(15.0)) > 0.7, "{}", gain(&wave(15.0)));
        assert!(gain(&|_| 1.0) < 0.01, "{}", gain(&|_| 1.0));
        assert!(gain(&wave(120.0)) < 0.3, "{}", gain(&wave(120.0)));
    }

    /// The profile's PSD slope is about -2 over its bands, and its level matches each class within 15 % of an `n^-2`
    /// spectrum at the class's `G_d(n0)`.
    #[test]
    fn the_profile_s_psd_slope_is_minus_two_and_its_level_matches_its_class() {
        const N: usize = 16384;
        const DS: f64 = 0.02;
        for &(class, name) in &[(2u32, "tarmac"), (3, "snow"), (1, "gravel"), (5, "grass")] {
            let g0 = class_roughness(class);
            let series: Vec<f64> = (0..N).map(|k| f64::from(elevation(g0, k as f64 * DS, 0))).collect();
            let rms = (series.iter().map(|z| z * z).sum::<f64>() / N as f64).sqrt();
            let theory = (f64::from(g0) * f64::from(N0 * N0) * (1.0 / f64::from(N_LO) - 1.0 / f64::from(N_HI))).sqrt();
            assert!((rms - theory).abs() / theory < 0.15, "{name}: rms {rms}, want {theory}");
            let slope = psd_slope(&series, DS);
            assert!((slope + 2.0).abs() < 0.25, "{name}: slope {slope}");
        }
    }

    /// The log-binned periodogram's slope over [`N_LO`]-[`N_HI`]: Welch with a Hann window over eight segments.
    fn psd_slope(series: &[f64], ds: f64) -> f64 {
        const SEGMENTS: usize = 8;
        let seg = series.len() / SEGMENTS;
        assert!(seg.is_power_of_two());
        let mut sums = vec![0.0; seg / 2];
        for part in series.chunks_exact(seg) {
            let windowed: Vec<f64> = part
                .iter()
                .enumerate()
                .map(|(k, &z)| z * (0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / seg as f64).cos()))
                .collect();
            let spectrum = dft(&windowed);
            for (k, power) in spectrum.iter().take(seg / 2).enumerate() {
                sums[k] += power;
            }
        }
        // Twelve log bands over N_LO-N_HI: each band's mean power against its centre.
        const BANDS: usize = 12;
        let (mut xs, mut ys) = (vec![], vec![]);
        for b in 0..BANDS {
            let (lo, hi) = (
                N_LO * (N_HI / N_LO).powf(b as f32 / BANDS as f32),
                N_LO * (N_HI / N_LO).powf((b + 1) as f32 / BANDS as f32),
            );
            let (mut sum, mut n) = (0.0, 0);
            for (k, &power) in sums.iter().enumerate() {
                let n_k = k as f64 / (seg as f64 * ds);
                if n_k >= f64::from(lo) && n_k < f64::from(hi) {
                    sum += power;
                    n += 1;
                }
            }
            if n > 0 {
                xs.push((f64::from(lo) * f64::from(hi)).sqrt().log10());
                ys.push((sum / n as f64).log10());
            }
        }
        let (mx, my) = (xs.iter().sum::<f64>() / xs.len() as f64, ys.iter().sum::<f64>() / ys.len() as f64);
        xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum::<f64>()
            / xs.iter().map(|x| (x - mx) * (x - mx)).sum::<f64>()
    }

    /// A naive DFT's power spectrum (tests only; the segments are short).
    fn dft(x: &[f64]) -> Vec<f64> {
        let n = x.len();
        (0..n)
            .map(|k| {
                let (mut re, mut im) = (0.0, 0.0);
                for (j, &v) in x.iter().enumerate() {
                    let a = 2.0 * std::f64::consts::PI * k as f64 * j as f64 / n as f64;
                    re += v * a.cos();
                    im -= v * a.sin();
                }
                re * re + im * im
            })
            .collect()
    }

    /// The profile is deterministic (the same distance gives the same elevation: replays and recordings agree) and
    /// differs per wheel (the net torque comes from their difference).
    #[test]
    fn the_profile_is_deterministic_and_differs_per_wheel() {
        let (g0, s) = (512e-6, 123.456);
        assert_eq!(elevation(g0, s, 0), elevation(g0, s, 0));
        assert_ne!(elevation(g0, s, 0), elevation(g0, s, 1));
        assert_ne!(elevation(g0, s, 0), elevation(g0, s + 0.01, 0));
    }

    /// Doubling the speed doubles the profile's temporal frequencies: the fast series is the same profile traversed
    /// twice as fast, so over the same time it crosses its mean about twice as often.
    #[test]
    fn doubling_speed_doubles_its_frequencies() {
        let dt = 1.0 / 720.0;
        let series = |v: f64| (0..2880).map(|k| elevation(512e-6, v * k as f64 * dt, 0)).collect::<Vec<_>>();
        let (slow, fast) = (series(10.0), series(20.0));
        let ratio = crossings(&fast) as f32 / crossings(&slow) as f32;
        assert!((ratio - 2.0).abs() < 0.2, "{ratio}");
    }

    /// The mean-removed sign changes over the series (tests only).
    fn crossings(series: &[f32]) -> usize {
        let mean = series.iter().sum::<f32>() / series.len() as f32;
        series.windows(2).filter(|w| (w[0] - mean).signum() != (w[1] - mean).signum()).count()
    }

    /// The vertical force change is the stiffness times the elevation, bounded so the wheel cannot pull below zero
    /// load.
    #[test]
    fn the_force_change_is_bounded_by_the_load() {
        let close = |got: f32, want: f32| assert!((got - want).abs() < 1e-3, "{got} against {want}");
        close(force_change(250000.0, 0.004, 4000.0), 1000.0);
        close(force_change(250000.0, -0.004, 4000.0), -1000.0);
        close(force_change(250000.0, -0.04, 4000.0), -4000.0);
        close(force_change(250000.0, -0.04, 0.0), 0.0);
    }
}
