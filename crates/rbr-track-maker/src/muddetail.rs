//! Mud on tarmac from photo layers (`--mud-detail DIR`, CC0 Poly Haven): a pale dried-mud film over the
//! lane with dark clods scattered on it, soil spilling at the paved edge and faint tyre streaks along the road.
//! The aprons keep their meshes (drawn only); only their texture is layered. Without the flag the build calls the
//! procedural aprons instead, unchanged byte for byte.
use crate::road::{noise, rnd, smooth};

/// The photos' working grid (box average of the 2k diffuse).
const GRID: usize = 256;
/// Local-median box radius on the grid, for the clod mask.
const MEDIAN_BOX: i64 = 12;

const CONCRETE: &str = "dirty_concrete_diff_2k.jpg";
const MUD: &str = "brown_mud_diff_2k.jpg";
const DRY: &str = "brown_mud_dry_diff_2k.jpg";
const AERIAL: &str = "dirt_aerial_02_diff_2k.jpg";

/// The film's bytes: renders about 1.05x the road's luma (the dirt layer takes the section's full gain while the
/// road texture is stored 2x with its light divided back, so bytes sit well under the road's), slightly warm.
const FILM: [f64; 3] = [0.322, 0.298, 0.268];
/// The clods' bytes: renders about 0.45x the road's luma, brown_mud's hue warmed to the target (R/G 1.2, B/G 0.75).
const CLOD: [f64; 3] = [0.151, 0.126, 0.094];

/// One photo on the working grid: RGB 0..1 and luma.
struct Photo {
    rgb: Vec<[f32; 3]>,
    luma: Vec<f32>,
}

impl Photo {
    fn blank() -> Self {
        Self { rgb: vec![[0.; 3]; GRID * GRID], luma: vec![0.; GRID * GRID] }
    }

    fn at(rgb: &[[f32; 3]], x: usize, y: usize) -> [f32; 3] {
        rgb[y.rem_euclid(GRID) * GRID + x.rem_euclid(GRID)]
    }
}

/// The mud photo layers, loaded once per build from `--mud-detail DIR`.
pub struct MudDetail {
    concrete: Photo,
    /// The concrete's luma box-blurred: darkness against this local median marks the clods.
    concrete_median: Vec<f32>,
    dry: Photo,
    aerial: Photo,
    /// The aerial's mean luma: streaks are its deviation from this.
    aerial_mean: f32,
}

impl MudDetail {
    /// Reads the four diffuses (any image `decode_image` takes); missing files are an error.
    pub fn load(dir: &std::path::Path) -> Result<Self, String> {
        let read = |name: &str| {
            let path = dir.join(name);
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let (w, h, rgba) = rbr_btb::scene::decode_image(&bytes)
                .ok_or_else(|| format!("{}: not an image", path.display()))?;
            Ok::<_, String>(shrink(&rgba, w as usize, h as usize))
        };
        let (concrete, dry, aerial) = (read(CONCRETE)?, read(DRY)?, read(AERIAL)?);
        // Brown_mud only lends its hue (scaled to CLOD above); the pixels are not needed.
        let _ = read(MUD)?;
        let concrete_median = blur(&concrete.luma, MEDIAN_BOX);
        let aerial_mean = aerial.luma.iter().sum::<f32>() / aerial.luma.len() as f32;
        Ok(Self { concrete, concrete_median, dry, aerial, aerial_mean })
    }

    /// Test layers from in-memory grids (no assets).
    #[cfg(test)]
    fn from_photos(concrete: Photo, dry: Photo, aerial: Photo) -> Self {
        let concrete_median = blur(&concrete.luma, MEDIAN_BOX);
        let aerial_mean = aerial.luma.iter().sum::<f32>() / aerial.luma.len() as f32;
        Self { concrete, concrete_median, dry, aerial, aerial_mean }
    }

    /// Bilinear sample with wrap, plus the seed's offset.
    fn sample(photo: &Photo, u: f64, v: f64) -> [f32; 3] {
        let (x, y) = (u * GRID as f64 - 0.5, v * GRID as f64 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (i, j) = (x0 as i64, y0 as i64);
        let mut c = [0f32; 3];
        for (dx, w) in [(0, 1. - fx as f32), (1, fx as f32)] {
            for (dy, h) in [(0, 1. - fy as f32), (1, fy as f32)] {
                let t = Photo::at(&photo.rgb, (i + dx) as usize, (j + dy) as usize);
                for k in 0..3 {
                    c[k] += t[k] * w * h;
                }
            }
        }
        c
    }

    /// Box-averaged sample over `r` grid cells each way: proper minification where the photo is finer than
    /// the texture (point sampling aliases into square chunks). Returns RGB and luma.
    fn sample_area(photo: &Photo, u: f64, v: f64, r: i64) -> ([f32; 3], f32) {
        let mut c = [0f64; 3];
        let mut n = 0;
        for dy in -r..=r {
            for dx in -r..=r {
                let t = Self::sample(photo, u + dx as f64 / GRID as f64, v + dy as f64 / GRID as f64);
                for k in 0..3 {
                    c[k] += f64::from(t[k]);
                }
                n += 1;
            }
        }
        let c = [c[0] as f32 / n as f32, c[1] as f32 / n as f32, c[2] as f32 / n as f32];
        let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        (c, luma)
    }

    fn luma_at(photo: &Photo, median: Option<&[f32]>, u: f64, v: f64) -> f32 {
        match median {
            Some(m) => {
                let (x, y) =
                    ((u * GRID as f64) as usize % GRID, (v * GRID as f64) as usize % GRID);
                m[y * GRID + x]
            }
            None => {
                let c = Self::sample(photo, u, v);
                0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
            }
        }
    }

    /// A hand-set mud apron (see `roaddirt::texture` for `side`, `strength`, `seed`): film, clods, edge spill.
    /// A DXT5 `.dds`.
    pub fn hand(&self, side: f64, strength: f64, seed: u64) -> Vec<u8> {
        self.layer(96, 256, side, strength, seed, 1)
    }

    /// A side-road or track mouth's mud apron (see `road::dirt_texture`): the same layers, more clods and spill
    /// near the mouth, fading along the road over the apron length.
    /// A DXT5 `.dds`.
    pub fn mouth(&self, side: f64, strength: f64, seed: u64) -> Vec<u8> {
        self.layer(96, 256, side, strength, seed, 2)
    }

    /// Which layer set: 1 hand dirt, 2 a mouth apron (denser near the mouth).
    fn layer(&self, w: u32, h: u32, side: f64, strength: f64, seed: u64, mouth: u8) -> Vec<u8> {
        let (ox, oy) = (rnd(seed, 7, 1), rnd(seed, 7, 2));
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let (u, v) = ((f64::from(x) + 0.5) / f64::from(w), (f64::from(y) + 0.5) / f64::from(h));
                let t = (v - 0.5) * 2.;
                let along = (-t.powi(4) / 0.3).exp();
                let (mut r, mut g, mut b, mut a) = (0., 0., 0., 0.);
                // The film, broken by a large soft mask so the tarmac shows through in places.
                let fmask = noise(seed, u * 3., v * 5., 3, 5) * 0.6 + noise(seed + 1, u * 7., v * 9., 7, 9) * 0.4;
                let streak_luma = Self::sample_area(&self.aerial, (u * 2. + ox) % 1., (v * 0.66 + oy) % 1., 2).1;
                let streak = ((f64::from(streak_luma) - f64::from(self.aerial_mean)) / 0.16).clamp(-1., 1.);
                let film_a = (0.30 + 0.25 * smooth(0.25, 0.7, fmask)) * (1. + 0.20 * streak);
                let tone = 1. + 0.10 * streak;
                (r, g, b, a) = over(r, g, b, a, FILM[0] * tone, FILM[1] * tone, FILM[2] * tone, film_a as f64);
                // The clods: the concrete's dark lumps against their local median, densest in the middle strip
                // and along both edges, sparse in the wheel tracks; more near a mouth.
                let cu = (u * 2. + ox) % 1.;
                let cv = (v * 2. + oy) % 1.;
                let (_, cluma) = Self::sample_area(&self.concrete, cu, cv, 2);
                let dark = (Self::luma_at(&self.concrete, Some(&self.concrete_median), cu, cv) - cluma)
                    .clamp(0., 1.)
                    * 8.;
                let e = u.min(1. - u);
                let tracks = [0.30, 0.70]
                    .map(|c| (-((u - c) / 0.09).powi(2)).exp())
                    .iter()
                    .fold(0f64, |x, &y| x.max(y));
                let middle = (-((u - 0.5) / 0.20).powi(2)).exp();
                let edge = 1. - smooth(0.02, 0.12, e);
                let mut density = (0.15 + 0.85 * middle.max(edge) * (1. - 0.8 * tracks)).clamp(0., 1.);
                let mut spill_band = 1. - smooth(0.05, 0.10, e + 0.05 * (noise(seed + 2, u * 9., v * 18., 9, 18) - 0.5));
                if mouth == 2 {
                    let d = if side > 0. { u } else { 1. - u };
                    let fan = ((-d / 0.35).exp() * (-t * t / 0.6).exp()) as f64;
                    density = (density * (0.6 + 0.8 * fan)).clamp(0., 1.);
                    spill_band = (spill_band * (0.5 + 1.5 * fan)).clamp(0., 1.);
                } else if side > 1.5 {
                    density = (density * 1.2).clamp(0., 1.);
                }
                let threshold = 0.56 - 0.36 * density;
                let clod_a = smooth(threshold - 0.08, threshold + 0.08, f64::from(dark));
                (r, g, b, a) = over(r, g, b, a, CLOD[0], CLOD[1], CLOD[2], clod_a * 0.95);
                // Soil spilling off the verge: the dry photo's own crumb and stones in a ragged edge band.
                let spill_a = spill_band
                    * (0.30 + 0.40 * noise(seed + 3, u * 12., v * 24., 12, 24))
                    * smooth(0.25, 0.55, noise(seed + 5, u * 4., v * 10., 4, 10))
                    * smooth(0.30, 0.60, noise(seed + 6, u * 3., v * 7., 3, 7))
                    * if mouth == 2 { 1. } else { 0.7 };
                if spill_a > 0.01 {
                    let (s, _) = Self::sample_area(&self.dry, (u * 8. + ox) % 1., (v * 24. + oy) % 1., 1);
                    let s = [s[0] * 0.75, s[1] * 0.75, s[2] * 0.75];
                    (r, g, b, a) =
                        over(r, g, b, a, f64::from(s[0]), f64::from(s[1]), f64::from(s[2]), spill_a.min(0.7));
                }
                let cover = (a as f64 * strength * along).clamp(0., 1.);
                // A floor under the wash: fully-clear texels would tip the material into an alpha-tested cutout.
                let alpha = (0.04 + 0.96 * (cover * 1.3).clamp(0., 1.)).clamp(0., 1.);
                // Keep the composited hue, rescaled to the covered alpha (over() kept premultiplied ratios).
                let o = ((y * w + x) * 4) as usize;
                let k = if a > 1e-6 { alpha / a.clamp(0., 1.) } else { 0. };
                rgba[o] = ((r * k).clamp(0., 1.) * 255.).round() as u8;
                rgba[o + 1] = ((g * k).clamp(0., 1.) * 255.).round() as u8;
                rgba[o + 2] = ((b * k).clamp(0., 1.) * 255.).round() as u8;
                rgba[o + 3] = (alpha * 255.).round() as u8;
            }
        }
        rbr_btb_writer::textures::encode_fine(true, w, h, rgba)
    }
}

/// `top` over `base` (all straight 0..1): the composited colour and alpha.
fn over(br: f64, bg: f64, bb: f64, ba: f64, tr: f64, tg: f64, tb: f64, ta: f64) -> (f64, f64, f64, f64) {
    let a = (ta + ba * (1. - ta)).clamp(0., 1.);
    if a <= 0. {
        return (0., 0., 0., 0.);
    }
    ((tr * ta + br * ba * (1. - ta)) / a, (tg * ta + bg * ba * (1. - ta)) / a, (tb * ta + bb * ba * (1. - ta)) / a, a)
}

/// Box-average an RGBA image onto the working grid.
fn shrink(rgba: &[u8], w: usize, h: usize) -> Photo {
    let mut photo = Photo::blank();
    let (fx, fy) = ((w / GRID).max(1), (h / GRID).max(1));
    for y in 0..GRID {
        for x in 0..GRID {
            let mut c = [0f64; 4];
            let mut n = 0;
            for dy in 0..fy {
                for dx in 0..fx {
                    let (sx, sy) = ((x * fx + dx).min(w - 1), (y * fy + dy).min(h - 1));
                    let t = &rgba[(sy * w + sx) * 4..][..4];
                    for k in 0..4 {
                        c[k] += f64::from(t[k]) / 255.;
                    }
                    n += 1;
                }
            }
            let o = y * GRID + x;
            photo.rgb[o] = [c[0] as f32 / n as f32, c[1] as f32 / n as f32, c[2] as f32 / n as f32];
            photo.luma[o] = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) as f32 / n as f32;
        }
    }
    photo
}

/// Separable box blur of a grid (wrap), radius `r`.
fn blur(luma: &[f32], r: i64) -> Vec<f32> {
    let at = |x: i64, y: i64| luma[y.rem_euclid(GRID as i64) as usize * GRID + x.rem_euclid(GRID as i64) as usize];
    let mut tmp = vec![0f32; GRID * GRID];
    for y in 0..GRID as i64 {
        for x in 0..GRID as i64 {
            let mut s = 0.;
            for d in -r..=r {
                s += at(x + d, y);
            }
            tmp[y as usize * GRID + x as usize] = s / (2 * r + 1) as f32;
        }
    }
    let mut out = vec![0f32; GRID * GRID];
    for y in 0..GRID as i64 {
        for x in 0..GRID as i64 {
            let mut s = 0.;
            for d in -r..=r {
                s += tmp[(y + d).rem_euclid(GRID as i64) as usize * GRID + x as usize];
            }
            out[y as usize * GRID + x as usize] = s / (2 * r + 1) as f32;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_detail() -> MudDetail {
        // A concrete with one dark lump, mid-grey dry, streaked aerial.
        let mut concrete = Photo::blank();
        let mut dry = Photo::blank();
        let mut aerial = Photo::blank();
        for y in 0..GRID {
            for x in 0..GRID {
                let o = y * GRID + x;
                let lump = (-(((x as f64 - 64.) / 9.).powi(2) + ((y as f64 - 64.) / 9.).powi(2))).exp();
                concrete.rgb[o] = [(0.55 - 0.4 * lump) as f32; 3];
                concrete.luma[o] = 0.55 - 0.4 * lump as f32;
                dry.rgb[o] = [0.45, 0.36, 0.24];
                dry.luma[o] = 0.37;
                aerial.rgb[o] = [0.5; 3];
                aerial.luma[o] = 0.5 + 0.2 * ((x as f64 / 30.).sin() as f32);
            }
        }
        MudDetail::from_photos(concrete, dry, aerial)
    }

    #[test]
    fn layers_composite_without_clear_or_opaque_flats() {
        let detail = test_detail();
        for (side, mouth) in [(0., false), (1., false), (2., false), (1., true)] {
            let bytes = if mouth {
                detail.mouth(side, 0.8, 3)
            } else {
                detail.hand(side, 0.8, 3)
            };
            let (w, h, rgba) = rbr_btb_writer::textures::decode(&bytes).unwrap();
            assert_eq!((w, h), (96, 256));
            // The film covers most of the apron (partial alpha), the clod lump reads darker.
            let (mut part, mut clear, mut full) = (0, 0, 0);
            for t in rgba.chunks_exact(4) {
                match t[3] {
                    0..=5 => clear += 1,
                    250..=255 => full += 1,
                    _ => part += 1,
                }
            }
            assert!(part > clear + full, "side {side} mouth {mouth}: {part} partial, {clear} clear, {full} full");
            assert!(clear == 0, "alpha floor keeps every texel");
        }
    }

    #[test]
    fn missing_dir_is_an_error() {
        assert!(MudDetail::load(std::path::Path::new("/nonexistent-mud")).is_err());
    }
}
