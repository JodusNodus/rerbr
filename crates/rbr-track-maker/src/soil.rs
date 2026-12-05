//! The near ground's own variation (`--ground-class`): with the orthophoto's fine detail gone ([`crate::landclass::broad`])
//! each class gets a natural look of its own over the picture's broad colour, from noise of the world position (the same in
//! any build): meadow's tone and hue drift, damp hollows, worn tracks along field borders and molehills; plough's furrows
//! and wet bands; crop's drill bands and patchy regrowth; lawn's mottling; yard's gravel. A pixel of the picture is 0.5 m, so
//! furrows and rows are drawn at the coarser pitch the picture can hold (1.5 m and more); the class photos carry the finer.
use crate::landclass::{Class, Map};

/// A hash of a lattice point and a seed, 32 bits.
pub fn hash(ix: i64, iy: i64, seed: u32) -> u32 {
    let mut h = (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (iy as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= u64::from(seed).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 32;
    h = h.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h ^= h >> 32;
    h as u32
}

fn unit(h: u32) -> f32 {
    h as f32 / u32::MAX as f32
}

/// Smooth value noise in 0..1, one lattice cell per `wavelength` metres.
fn noise(x: f64, y: f64, wavelength: f64, seed: u32) -> f32 {
    let (u, v) = (x / wavelength, y / wavelength);
    let (iu, iv) = (u.floor(), v.floor());
    let (fu, fv) = ((u - iu) as f32, (v - iv) as f32);
    let (fu, fv) = (fu * fu * (3. - 2. * fu), fv * fv * (3. - 2. * fv));
    let at = |dx: i64, dy: i64| unit(hash(iu as i64 + dx, iv as i64 + dy, seed));
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * fu;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * fu;
    top + (bottom - top) * fv
}

/// Three octaves of [`noise`] from `wavelength` down, in 0..1 about 0.5.
fn fbm(x: f64, y: f64, wavelength: f64, seed: u32) -> f32 {
    (noise(x, y, wavelength, seed) * 4.
        + noise(x, y, wavelength / 2.1, seed ^ 0x55) * 2.
        + noise(x, y, wavelength / 4.3, seed ^ 0xAA))
        / 7.
}

fn smooth(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Metres of the grid the hollows and the borders are judged on.
const GRID: f64 = 1.;
/// How far a hollow is judged against the ground around it, metres.
const AROUND: f64 = 7.;

/// The tile's picture's factor per pixel (`w` x `h` rows from the north over `side` metres at `corner`): each class's
/// variation, `[1, 1, 1]` where unclassed. `ground` is the terrain's height.
pub fn factors(
    w: usize,
    h: usize,
    corner: [f64; 2],
    side: f64,
    map: &Map,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
) -> Vec<[f32; 3]> {
    let per_pixel = side / w as f64;
    let n = (side / GRID).ceil() as usize + 1;
    // Per grid point: how damp (a hollow against the ring of ground around it) and the metres to a field's border.
    let mut damp = vec![0f32; n * n];
    let mut border = vec![f32::MAX; n * n];
    for gy in 0..n {
        for gx in 0..n {
            let (e, no) = (corner[0] + gx as f64 * GRID, corner[1] + gy as f64 * GRID);
            let Some(class) = map.class(e, no) else { continue };
            if let Some(h) = ground(e, no) {
                let ring: Vec<f64> = (0..8)
                    .filter_map(|k| {
                        let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
                        ground(e + AROUND * a.cos(), no + AROUND * a.sin())
                    })
                    .collect();
                if ring.len() >= 6 {
                    let low = ring.iter().sum::<f64>() / ring.len() as f64 - h;
                    damp[gy * n + gx] = smooth(0.05, 0.5, low as f32);
                }
            }
            if class == Class::Meadow {
                if let Some(d) = map.border(e, no, 3) {
                    border[gy * n + gx] = d as f32;
                }
            }
        }
    }
    let mut out = vec![[1f32; 3]; w * h];
    for (i, f) in out.iter_mut().enumerate() {
        let e = corner[0] + ((i % w) as f64 + 0.5) * per_pixel;
        let no = corner[1] + side - ((i / w) as f64 + 0.5) * per_pixel;
        let Some(class) = map.class(e, no) else { continue };
        let g = (((no - corner[1]) / GRID).round() as usize).min(n - 1) * n
            + (((e - corner[0]) / GRID).round() as usize).min(n - 1);
        let wet = damp[g];
        *f = match class {
            Class::Meadow => meadow(e, no, wet, border[g]),
            Class::Plough => plough(e, no, wet, map),
            Class::Crop => crop(e, no, wet, map),
            Class::Lawn => lawn(e, no),
            Class::Yard => yard(e, no),
        };
    }
    out
}

/// Multiplies the tile's picture (`w` x `h` RGBA rows from the north over `side` metres at `corner`, already tinted) by each
/// class's variation. `ground` is the terrain's height.
pub fn paint(
    rgba: &mut [u8],
    w: usize,
    corner: [f64; 2],
    side: f64,
    map: &Map,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
) {
    let h = rgba.len() / 4 / w;
    for (p, f) in rgba.chunks_exact_mut(4).zip(factors(w, h, corner, side, map, ground)) {
        for k in 0..3 {
            // Never darker than half the picture's own colour.
            p[k] = (f32::from(p[k]) * f[k].max(0.5)).round().clamp(0., 255.) as u8;
        }
    }
}

/// Tone `lum` with hue `warm` (+ yellower and browner, - greener and bluer), as RGB factors.
fn shade(lum: f32, warm: f32) -> [f32; 3] {
    [lum * (1. + 0.7 * warm), lum * (1. + 0.1 * warm), lum * (1. - 0.9 * warm)]
}

fn times(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

fn meadow(e: f64, n: f64, wet: f32, border: f32) -> [f32; 3] {
    let tone = fbm(e, n, 26., 11) - 0.5;
    let hue = fbm(e, n, 15., 12) - 0.5;
    let mut f = shade(1. + 0.5 * tone, 0.3 * hue);
    // Damp hollows: darker and a little greener.
    f = times(f, [1. - 0.2 * wet, 1. - 0.12 * wet, 1. - 0.22 * wet]);
    // Worn tracks along a field's border, in stretches.
    let track = smooth(0.8, 1.4, border) * (1. - smooth(2.4, 3.2, border)) * smooth(0.42, 0.58, fbm(e, n, 20., 13));
    f = times(f, [1. + 0.06 * track, 1. - 0.04 * track, 1. - 0.16 * track]);
    // Rare molehill clusters: a cell of 30 m that has one, and its mounds.
    let (cx, cy) = ((e / 30.).floor() as i64, (n / 30.).floor() as i64);
    if unit(hash(cx, cy, 14)) < 0.07 {
        let (ox, oy) = (
            (cx as f64 + 0.15 + 0.7 * f64::from(unit(hash(cx, cy, 15)))) * 30.,
            (cy as f64 + 0.15 + 0.7 * f64::from(unit(hash(cx, cy, 16)))) * 30.,
        );
        for m in 0..5 {
            let (mx, my) = (
                ox + 3. * (f64::from(unit(hash(cx, cy, 20 + m))) - 0.5),
                oy + 3. * (f64::from(unit(hash(cx, cy, 30 + m))) - 0.5),
            );
            let d = ((e - mx).hypot(n - my) / 0.6) as f32;
            let mound = 1. - smooth(0.5, 1., d);
            f = times(f, [1. - 0.3 * mound, 1. - 0.4 * mound, 1. - 0.45 * mound]);
        }
    }
    f
}

/// The across-field coordinate of a field at a point, its stripes' phase and pitch.
fn stripes(e: f64, n: f64, angle: f32, seed: u32, pitch: (f64, f64)) -> f32 {
    let (s, c) = f64::from(angle).sin_cos();
    let across = -e * s + n * c + 0.6 * f64::from(fbm(e, n, 18., seed) - 0.5);
    let pitch = pitch.0 + (pitch.1 - pitch.0) * f64::from(unit(seed));
    (std::f64::consts::TAU * across / pitch + f64::from(unit(seed >> 3)) * std::f64::consts::TAU).sin() as f32
}

fn plough(e: f64, n: f64, wet: f32, map: &Map) -> [f32; 3] {
    let tone = fbm(e, n, 18., 21) - 0.5;
    let mut f = shade(1. + 0.4 * tone, 0.25 * (fbm(e, n, 30., 22) - 0.5));
    if let Some(field) = map.field(e, n) {
        let furrow = stripes(e, n, field.angle, field.seed, (1.5, 2.2));
        f = times(f, shade(1. + 0.08 * furrow, 0.));
    }
    times(f, [1. - 0.3 * wet, 1. - 0.3 * wet, 1. - 0.28 * wet])
}

fn crop(e: f64, n: f64, wet: f32, map: &Map) -> [f32; 3] {
    let mut f = shade(1. + 0.3 * (fbm(e, n, 22., 31) - 0.5), 0.3 * (fbm(e, n, 17., 32) - 0.5));
    if let Some(field) = map.field(e, n) {
        let band = stripes(e, n, field.angle, field.seed, (1.8, 2.6));
        f = times(f, shade(1. + 0.05 * band, 0.));
    }
    // Patchy regrowth: green through the stubble.
    let green = smooth(0.52, 0.66, fbm(e, n, 9., 33));
    f = times(f, [1. - 0.1 * green, 1. + 0.05 * green, 1. - 0.12 * green]);
    times(f, [1. - 0.12 * wet, 1. - 0.12 * wet, 1. - 0.12 * wet])
}

fn lawn(e: f64, n: f64) -> [f32; 3] {
    shade(1. + 0.3 * (fbm(e, n, 6., 41) - 0.5), 0.2 * (fbm(e, n, 9., 42) - 0.5))
}

fn yard(e: f64, n: f64) -> [f32; 3] {
    let gravel = fbm(e, n, 3.2, 51) - 0.5;
    let patch = fbm(e, n, 10., 52) - 0.5;
    shade(1. + 0.35 * gravel + 0.3 * patch, 0.25 * patch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_deterministic_and_bounded() {
        for k in 0..200 {
            let (x, y) = (f64::from(k) * 3.7, f64::from(k) * -1.3);
            let v = fbm(x, y, 12., 5);
            assert_eq!(v, fbm(x, y, 12., 5));
            assert!((0. ..=1.).contains(&v));
        }
    }
}
