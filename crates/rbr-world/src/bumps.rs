//! The ground's roughness under the stage mesh (ours), as our car's tyres meet it: a sum of [`WAVES`] plane waves over the
//! stage, 2 m to 0.12 m long. NGP gives each material one sine of the stage's x and one of its y, so a road hums at one
//! pitch; a real road of that roughness has its height spread over every length. How rough each material is against the
//! others is NGP's (`BumpAmplitude`), the spread is measured roads' (`notes/physical-car.md` "The ground's bumps").
//! The same place always gives the same height (no clock, no randomness), so replays agree and a rear wheel meets what the
//! front one did.

use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;

use rbr_formats::world::material;
use rerbr_car_contract::{Bump, Patch};

/// How many waves: two and a half of them an octave.
const WAVES: usize = 14;
/// The longest and the shortest wave, cycles/m: the stage meshes' median edge is 2.5 m, so they carry what is longer
/// than 2 m; a patch some 0.14 m long averages away what is shorter than 0.12 m (inferred).
const BAND: [f64; 2] = [0.5, 8.0];
/// The fall of the height's power with the wave's number, by surface: loose ground's under 2 m on twelve gravel sections
/// (World Bank TP45, Fig I.2) and ISO 8608's for the rest.
const LOOSE_FALL: f64 = 1.46;
const HARD_FALL: f64 = 2.0;
/// Loose ground's height over NGP's, set to match the roads of World Bank TP45. NGP's gravels are as rough under 2 m as
/// roads of IRI 6 to 21 m/km by TP45's law (a graded gravel road has 4 to 6, a used one 8, a rough one 12 to 16); at
/// 0.6 they are 4 to 13.
const LOOSE_LEVEL: f64 = 0.6;
/// The turns between one wave's phase and the next's, and between their directions: irrational against each other, so
/// no two waves line up (settings).
const PHASE_TURN: f64 = 0.618_033_988_749_894_9;
const DIRECTION_TURN: f64 = 0.414_213_562_373_095_1;

/// One wave: its number (cycles/m) along x and y, its phase in turns, and its amplitude on loose and on hard ground for
/// a height of 1 m rms.
struct Wave {
    along: [f64; 2],
    phase: f64,
    loose: f64,
    hard: f64,
}

static FIELD: LazyLock<[Wave; WAVES]> = LazyLock::new(|| {
    let edge = |k: usize| BAND[0] * libm::pow(BAND[1] / BAND[0], k as f64 / WAVES as f64);
    // A band's share of the height's variance under n^-fall, as a sine's amplitude.
    let amplitude = |k: usize, fall: f64| {
        let power = |lo: f64, hi: f64| libm::pow(lo, 1.0 - fall) - libm::pow(hi, 1.0 - fall);
        (2.0 * power(edge(k), edge(k + 1)) / power(BAND[0], BAND[1])).sqrt()
    };
    std::array::from_fn(|k| {
        let number = (edge(k) * edge(k + 1)).sqrt();
        let (sin, cos) = libm::sincos(TAU * (DIRECTION_TURN * (k + 1) as f64).fract());
        Wave {
            along: [number * cos, number * sin],
            phase: (PHASE_TURN * (k + 1) as f64).fract(),
            loose: amplitude(k, LOOSE_FALL),
            hard: amplitude(k, HARD_FALL),
        }
    })
});

/// Material `tag`'s height, m rms, on loose and on hard ground (one of them 0). NGP's sine of x and sine of y, each of the
/// material's amplitude, make a height of that amplitude rms.
fn height(tag: u32) -> [f64; 2] {
    let material = material(tag);
    let (amplitude, length) = material.bumps();
    let rms = if length == 0.0 { 0.0 } else { f64::from(amplitude) };
    match material.class {
        // Tarmac and packed snow.
        2 | 3 => [0.0, rms],
        _ => [LOOSE_LEVEL * rms, 0.0],
    }
}

/// The bumps under a tyre's `patch` at `point` of the stage on the materials `tags`, the second's share `blend`: the mean
/// of the height and of its slope over the patch.
pub fn under(tags: [u32; 2], blend: f32, point: [f32; 3], patch: &Patch) -> Bump {
    let share = f64::from(blend);
    let [a, b] = tags.map(height);
    let [loose, hard]: [f64; 2] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * share);
    if loose == 0.0 && hard == 0.0 {
        return Bump::default();
    }
    let [x, y] = [point[0], point[1]].map(f64::from);
    let [fx, fy] = patch.forward.map(f64::from);
    let (length, width) = (f64::from(patch.length), f64::from(patch.width));
    let (mut z, mut slope) = (0.0, [0.0; 2]);
    for wave in FIELD.iter() {
        let [nx, ny] = wave.along;
        // A wave's mean over a box is the wave at its middle times the sinc of the lengths across it.
        let mean = sinc(PI * length * (nx * fx + ny * fy)) * sinc(PI * width * (ny * fx - nx * fy));
        let amplitude = mean * (loose * wave.loose + hard * wave.hard);
        let (sin, cos) = libm::sincos(TAU * (nx * x + ny * y + wave.phase).fract());
        z += amplitude * sin;
        slope[0] += TAU * nx * amplitude * cos;
        slope[1] += TAU * ny * amplitude * cos;
    }
    Bump { height: z as f32, slope: slope.map(|s| s as f32) }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-4 {
        1.0
    } else {
        libm::sin(x) / x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINT: Patch = Patch { forward: [1.0, 0.0], length: 0.0, width: 0.0 };
    /// NGP's fine deeper dry gravel (4.2 mm) and dry tarmac.
    const GRAVEL: u32 = 1;
    const TARMAC: u32 = 37;

    fn at(tag: u32, x: f64, y: f64, patch: &Patch) -> Bump {
        under([tag; 2], 0.0, [x as f32, y as f32, 0.0], patch)
    }

    /// Places on lines over the stage in eight directions, 5 mm apart.
    fn line(k: usize, i: usize) -> [f64; 2] {
        let (sin, cos) = (0.3 + 0.785 * k as f64).sin_cos();
        [40.0 * k as f64 + 0.005 * i as f64 * cos, -25.0 * k as f64 + 0.005 * i as f64 * sin]
    }

    #[test]
    fn a_material_is_as_rough_as_ngp_s_or_the_loose_share_of_it() {
        for (tag, share) in [(GRAVEL, LOOSE_LEVEL), (TARMAC, 1.0)] {
            let mut sum = 0.0;
            for k in 0..8 {
                for i in 0..16_000 {
                    let [x, y] = line(k, i);
                    sum += f64::from(at(tag, x, y, &POINT).height).powi(2);
                }
            }
            let (rms, want) = ((sum / 128_000.0).sqrt(), share * f64::from(material(tag).bumps().0));
            assert!((rms / want - 1.0).abs() < 0.05, "{tag}: {rms} against {want}");
        }
    }

    #[test]
    fn the_slope_is_the_height_s() {
        let step = 1.0 / 256.0;
        for i in 0..400 {
            let (x, y) = (f64::from(i) * 0.75 - 130.0, 77.0 - f64::from(i) * 0.5);
            let bump = at(GRAVEL, x, y, &POINT);
            let rise = |dx: f64, dy: f64| {
                let ends = [1.0, -1.0].map(|s| f64::from(at(GRAVEL, x + s * dx, y + s * dy, &POINT).height));
                (ends[0] - ends[1]) / (2.0 * step)
            };
            for (slope, want) in bump.slope.into_iter().zip([rise(step, 0.0), rise(0.0, step)]) {
                assert!((f64::from(slope) - want).abs() < 1e-3, "{slope} against {want} at {x}, {y}");
            }
        }
    }

    #[test]
    fn a_patch_takes_the_mean_of_what_it_stands_on() {
        let (sin, cos) = 0.6f64.sin_cos();
        let patch = Patch { forward: [cos as f32, sin as f32], length: 0.14, width: 0.2 };
        const N: i32 = 24;
        for i in 0..40 {
            let (x, y) = (f64::from(i) * 0.37, f64::from(i) * -0.21);
            let mut mean = 0.0;
            for a in 0..N {
                for b in 0..N {
                    let at_share = |k: i32| (f64::from(k) + 0.5) / f64::from(N) - 0.5;
                    let (along, across) = (0.14 * at_share(a), 0.2 * at_share(b));
                    let place = [x + along * cos - across * sin, y + along * sin + across * cos];
                    mean += f64::from(at(GRAVEL, place[0], place[1], &POINT).height) / f64::from(N * N);
                }
            }
            let ours = f64::from(at(GRAVEL, x, y, &patch).height);
            assert!((ours - mean).abs() < 2e-5, "{ours} against {mean} at {x}, {y}");
        }
    }
}
