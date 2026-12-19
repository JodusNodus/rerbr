//! The road's roughness (ours): a synthetic elevation under the stage mesh's resolution, by surface class, for the force
//! feedback's road texture and for the physical car's ground (`notes/physical-car.md` "Force feedback detail"). The mesh
//! already holds the long waves (its median triangle edge is 2.5 m on track-11_O, 41_M and 54_E, measured in-repo), so
//! the profile holds only wavelengths under 2 m. Its spectrum follows ISO 8608: displacement PSD
//! `G_d(n) = G_d(n0) (n/n0)^-2`, `n0 = 0.1` cycles/m, a sum of [`COMPONENTS`] sines at deterministic phases (no clock, no
//! randomness: the same place gives the same height, so replays agree), along a line ([`elevation`]) or over the
//! ground ([`field`]).

/// ISO 8608's reference spatial frequency, cycles/m (fact: ISO 8608:2016 §6, the displacement PSD's `n0`).
pub const N0: f32 = 0.1;

/// The profile's longest wave, cycles/m: 2 m (inferred: the stage collision meshes' median triangle edge is 2.5 m, so
/// the mesh already carries waves of a few metres; cutting above 2 m keeps the synthetic below what the mesh resolves).
pub const N_LO: f32 = 0.5;

/// The shortest wave, cycles/m: 0.1 m (guess: about the contact patch's length, which averages shorter waves out).
pub const N_HI: f32 = 10.0;

/// The profile's sine components (guess: enough that each octave holds about seven components; more is smoother at
/// linear cost).
pub const COMPONENTS: usize = 32;

/// The golden angle's turn, for the components' deterministic phases.
const PHASE_TURN: f64 = 0.6180339887498949;
/// The second wheel's phase offset, turns: decorrelates the wheels of a line profile (guess).
const WHEEL_PHASE: f64 = 0.7548776662466927;
/// The components' directions over the ground, turns (the square root of two less one: irrational against
/// [`PHASE_TURN`], so the directions and the phases do not repeat together).
const DIRECTION_TURN: f64 = 0.41421356237309515;

/// `G_d(n0)` by surface class, m^3 (fact: ISO 8608's class geometric means are A 16, B 64, C 256, D 1024 ×10^-6 m^3;
/// the class per surface is tagged below).
pub fn class_roughness(class: u32) -> f32 {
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
pub fn roughness(classes: [u32; 2], blend: f32, soil: f32) -> f32 {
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

/// The `k`th component's phase for `wheel` (the seed is the wheel's index), radians.
fn phase(k: usize, wheel: usize) -> f64 {
    let turns = PHASE_TURN * (k + 1) as f64 + WHEEL_PHASE * wheel as f64;
    std::f64::consts::TAU * turns.fract()
}

/// The `k`th component's sine amplitude per root of `G_d(n0)`, and its spatial frequency: the band's variance under
/// `G_d(n) = g0 (n/N0)^-2` is `g0 N0^2 (1/lo - 1/hi)`; the sine's amplitude is its root times root two.
fn component(k: usize) -> (f64, f64) {
    let (lo, hi) = band(k);
    let n = f64::from(lo * hi).sqrt();
    let amplitude = (2.0 * f64::from(N0 * N0) * (1.0 / f64::from(lo) - 1.0 / f64::from(hi))).sqrt();
    (n, amplitude)
}

/// The synthetic road elevation at travelled distance `s` (m) for `wheel`, with displacement PSD level `g0`
/// (`G_d(n0)`, m^3): the components' sines at the amplitude the band's share of an `n^-2` spectrum gives. A wheel off
/// the ground adds none (the caller skips it); the wheels differ by their phase seed.
pub fn elevation(g0: f32, s: f64, wheel: usize) -> f32 {
    let mut z = 0.0f64;
    for k in 0..COMPONENTS {
        let (n, unit) = component(k);
        z += unit * f64::from(g0).sqrt() * (std::f64::consts::TAU * n * s + phase(k, wheel)).sin();
    }
    z as f32
}

/// The road's height and slope at a place ([`field`]): `z` m, and `dz/dx`, `dz/dy` (per m) of the world's ground plane.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rough {
    pub z: f32,
    pub slope: [f32; 2],
}

/// The roughness over the ground at the world place `(x, y)` (m): the [`elevation`]'s components as plane waves in
/// [`DIRECTION_TURN`]'s directions, so a transect along any line has the ISO 8608 spectrum (an isotropic field whose
/// two-dimensional spectrum falls as `k^-3` gives `n^-2` along a line), and two wheels' profiles are the same road
/// seen at two places: alike in the long waves, apart in the short. A tyre's patch of `patch` m along `heading` (a unit
/// vector in the ground plane) averages the waves shorter than itself: each component is weighted by the sinc of its
/// wavelength along the heading over the patch (a box average). Deterministic in the place.
pub fn field(g0: f32, x: f64, y: f64, heading: [f64; 2], patch: f64) -> Rough {
    let root = f64::from(g0).sqrt();
    let (mut z, mut gx, mut gy) = (0.0f64, 0.0f64, 0.0f64);
    for k in 0..COMPONENTS {
        let (n, unit) = component(k);
        let direction = std::f64::consts::TAU * (DIRECTION_TURN * (k + 1) as f64).fract();
        let (sin_d, cos_d) = direction.sin_cos();
        let turns = n * (cos_d * x + sin_d * y) + phase(k, 0) / std::f64::consts::TAU;
        let (s, c) = (std::f64::consts::TAU * turns.fract()).sin_cos();
        let along = std::f64::consts::PI * n * (cos_d * heading[0] + sin_d * heading[1]).abs() * patch;
        let box_average = if along < 1e-6 { 1.0 } else { along.sin() / along };
        let a = unit * root * box_average;
        z += a * s;
        let slope = a * std::f64::consts::TAU * n * c;
        gx += slope * cos_d;
        gy += slope * sin_d;
    }
    Rough { z: z as f32, slope: [gx as f32, gy as f32] }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// The field along a line is a profile with the ISO 8608 spectrum: its level over all directions is the class's
    /// (within the sampling of 32 plane waves), its slope is the height's derivative, and a wider patch averages
    /// short waves out.
    #[test]
    fn the_field_along_a_line_has_the_classs_level_and_its_slope_is_the_heights_derivative() {
        let g0 = class_roughness(1);
        let theory = (f64::from(g0) * f64::from(N0 * N0) * (1.0 / f64::from(N_LO) - 1.0 / f64::from(N_HI))).sqrt();
        for heading in [[1.0, 0.0], [0.0, 1.0], [0.6, 0.8]] {
            let at = |s: f64| field(g0, 1000.0 + 0.6 * s, -2000.0 + 0.8 * s, heading, 0.0);
            let series: Vec<f64> = (0..20000).map(|k| f64::from(at(k as f64 * 0.05).z)).collect();
            let rms = (series.iter().map(|z| z * z).sum::<f64>() / series.len() as f64).sqrt();
            assert!((rms / theory - 1.0).abs() < 0.3, "{heading:?}: rms {rms}, want {theory}");
        }
        let (a, b) = (field(g0, 10.0, 20.0, [1.0, 0.0], 0.0), field(g0, 10.001, 20.0, [1.0, 0.0], 0.0));
        let numeric = (f64::from(b.z) - f64::from(a.z)) / 0.001;
        assert!(
            (numeric - f64::from(a.slope[0])).abs() < 0.02 * f64::from(a.slope[0]).abs() + 1e-4,
            "{numeric} {:?}",
            a
        );
        let rms = |patch: f64| {
            let s: Vec<f64> =
                (0..4000).map(|k| f64::from(field(g0, k as f64 * 0.05, 3.0, [1.0, 0.0], patch).z)).collect();
            (s.iter().map(|z| z * z).sum::<f64>() / s.len() as f64).sqrt()
        };
        assert!(rms(0.2) < rms(0.0));
    }
}
