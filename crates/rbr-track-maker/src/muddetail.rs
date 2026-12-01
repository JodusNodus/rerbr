//! Mud on tarmac from photos (`--mud-detail DIR`, CC0 Poly Haven `brown_mud`, `brown_mud_dry`, `dirt_aerial_02`): the
//! farm lanes' coat as the video shows it (s 100-250, 11850-12450) and the reference photo of a muddy lane: the whole
//! lane under a grey-brown film, thick on the crown strip and along the edges, thin, darker and wetter in the two wheel
//! tracks, smeared along the road by the tyres, with crumbly soil spilt at the edges. No scattered lumps: the video has
//! none, and a hard-edged lump turns into a square in the DXT5 blocks.
//!
//! Every texel is a function of where it lies (metres across the lane, route metres along it), so the aprons that
//! overlap by [`OVERLAP`] metres draw the same mud there, and their alphas fade so that the two composite to one apron's
//! coverage: a section reads as one strip, with no band every [`crate::look::DIRT_STEP`] metres. The aprons keep their
//! meshes (drawn only). Without the flag the build calls the procedural aprons, unchanged byte for byte.
use crate::look::{DIRT_STEP, MOUTH_LENGTH};
use crate::road::{noise, smooth};
use std::f64::consts::TAU;

/// The photos' working grid (box average of the 2k diffuse).
const GRID: usize = 512;

const WET: &str = "brown_mud_diff_2k.jpg";
const DRY: &str = "brown_mud_dry_diff_2k.jpg";
const SMEAR: &str = "dirt_aerial_02_diff_2k.jpg";
/// Metres each photo spans on the road: the wet mud's grain, the dry soil's crumbs; the aerial's smears are stretched
/// along the road by the tyres ([`SMEAR_SPAN`] across, along).
const WET_SPAN: f64 = 2.0;
const DRY_SPAN: f64 = 1.2;
const SMEAR_SPAN: (f64, f64) = (4., 8.);

/// The apron's texels (across, along [`MOUTH_LENGTH`]): about 2 cm each, so the crumbs survive.
const W: u32 = 176;
const H: u32 = 528;
/// Metres across an apron the profile assumes (the farm lanes' paved strip).
const LANE: f64 = 3.4;
/// The wheel tracks' middles, metres either side of the lane's middle, and their half width.
const TRACK: f64 = 0.8;
const TRACK_HALF: f64 = 0.28;
/// Metres two neighbouring aprons of a section share.
const OVERLAP: f64 = MOUTH_LENGTH - DIRT_STEP;

/// The film where it is thick and dry (crown strip, edges): pale grey-brown, about 1.05x the lane's luma, as in the
/// video and the reference photo; in the wheel tracks: wet and darker (about 0.8x).
const DRY_COAT: [f64; 3] = [0.45, 0.40, 0.33];
const WET_COAT: [f64; 3] = [0.27, 0.25, 0.22];
/// The spilt soil's luma, and how much of the dry photo's own (orange) colour it keeps: the lane's light lifts a
/// saturated brown to orange-tan.
const SOIL_LUMA: f64 = 0.36;
const SOIL_CHROMA: f64 = 0.5;
/// How much of the photos' own light and dark the coat keeps.
const GRAIN: f64 = 0.9;
/// The film's opacity at full thickness (the tarmac's texture shows through a little).
const OPACITY: f64 = 0.92;

/// One photo on the working grid: RGB 0..1.
struct Photo {
    rgb: Vec<[f32; 3]>,
    /// The mean luma.
    mean: f64,
}

impl Photo {
    fn load(dir: &std::path::Path, name: &str) -> Result<Self, String> {
        let path = dir.join(name);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (w, h, rgba) =
            rbr_btb::scene::decode_image(&bytes).ok_or_else(|| format!("{}: not an image", path.display()))?;
        Ok(Self::new(shrink(&rgba, w as usize, h as usize)))
    }

    fn new(rgb: Vec<[f32; 3]>) -> Self {
        let mean = rgb.iter().map(|c| luma(c.map(f64::from))).sum::<f64>() / rgb.len() as f64;
        Self { rgb, mean }
    }

    /// Bilinear sample with wrap at photo coordinates (1 = the photo's side).
    fn at(&self, u: f64, v: f64) -> [f64; 3] {
        let (x, y) = (u.rem_euclid(1.) * GRID as f64 - 0.5, v.rem_euclid(1.) * GRID as f64 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let mut c = [0.; 3];
        for (dx, wx) in [(0, 1. - fx), (1, fx)] {
            for (dy, wy) in [(0, 1. - fy), (1, fy)] {
                let i = (x0 as i64 + dx).rem_euclid(GRID as i64) as usize;
                let j = (y0 as i64 + dy).rem_euclid(GRID as i64) as usize;
                let t = self.rgb[j * GRID + i];
                for k in 0..3 {
                    c[k] += f64::from(t[k]) * wx * wy;
                }
            }
        }
        c
    }

    /// The mean of a 3 x 3 footprint `step` apart: a texel's area, so the fine grain does not alias.
    fn area(&self, u: f64, v: f64, step: (f64, f64)) -> [f64; 3] {
        let mut c = [0.; 3];
        for i in -1..=1 {
            for j in -1..=1 {
                let t = self.at(u + f64::from(i) * step.0, v + f64::from(j) * step.1);
                (0..3).for_each(|k| c[k] += t[k] / 9.);
            }
        }
        c
    }
}

fn luma(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The mud photos, loaded once per build from `--mud-detail DIR`.
pub struct MudDetail {
    wet: Photo,
    dry: Photo,
    smear: Photo,
}

/// Where an apron is: a section's hand-set mud (one of a run of aprons) or a mouth's (alone, fanning from `side`).
#[derive(Clone, Copy)]
enum Kind {
    Hand,
    Mouth,
}

impl MudDetail {
    /// Reads the three diffuses; a missing file is an error.
    pub fn load(dir: &std::path::Path) -> Result<Self, String> {
        Ok(Self { wet: Photo::load(dir, WET)?, dry: Photo::load(dir, DRY)?, smear: Photo::load(dir, SMEAR)? })
    }

    /// A hand-set mud apron centred at route arc `arc` (`side` and `strength` as `roaddirt::texture`'s). A DXT5 `.dds`.
    pub fn hand(&self, side: f64, strength: f64, arc: f64) -> Vec<u8> {
        rbr_btb_writer::textures::encode_fine(true, W, H, self.rgba(Kind::Hand, side, strength, arc))
    }

    /// A side road's or track's mouth apron at `arc`: the coat fans from the mouth's edge (`side` +1 left, -1 right)
    /// and runs on in the wheel tracks. A DXT5 `.dds`.
    pub fn mouth(&self, side: f64, strength: f64, arc: f64) -> Vec<u8> {
        rbr_btb_writer::textures::encode_fine(true, W, H, self.rgba(Kind::Mouth, side, strength, arc))
    }

    fn rgba(&self, kind: Kind, side: f64, strength: f64, arc: f64) -> Vec<u8> {
        let mut rgba = vec![0u8; (W * H * 4) as usize];
        for j in 0..H {
            let v = (f64::from(j) + 0.5) / f64::from(H);
            let local = v * MOUTH_LENGTH;
            let y = arc - MOUTH_LENGTH / 2. + local;
            // Neighbouring aprons' weights add to 1 over their overlap; 1 - (1 - a)^w composites to a.
            let weight = match kind {
                Kind::Hand => (local / OVERLAP).min((MOUTH_LENGTH - local) / OVERLAP).clamp(0., 1.),
                Kind::Mouth => smooth(0., 0.25, local / MOUTH_LENGTH) * smooth(0., 0.25, 1. - local / MOUTH_LENGTH),
            };
            for i in 0..W {
                let u = (f64::from(i) + 0.5) / f64::from(W);
                let x = (u - 0.5) * LANE;
                let (colour, thickness) = self.texel(x, y);
                let shape = match kind {
                    Kind::Hand => hand_shape(x, side),
                    Kind::Mouth => mouth_shape(x, (local / MOUTH_LENGTH - 0.5) * 2., side),
                };
                let a = (OPACITY * thickness * shape * strength).clamp(0., 0.97);
                let a = 1. - (1. - a).powf(weight);
                // A floor under the film: fully clear texels would tip the material into an alpha-tested cutout.
                let alpha = 0.04 + 0.96 * a;
                let o = ((j * W + i) * 4) as usize;
                for k in 0..3 {
                    rgba[o + k] = (colour[k].clamp(0., 1.) * 255.).round() as u8;
                }
                rgba[o + 3] = (alpha * 255.).round() as u8;
            }
        }
        rgba
    }

    /// The mud at `x` metres across the lane (0 its middle) and route metre `y`: its colour and thickness 0..~1.1.
    fn texel(&self, x: f64, y: f64) -> ([f64; 3], f64) {
        // The tracks wander a little along the road, as the lane's tyres do.
        let drift = 0.07 * (TAU * y / 23.).sin() + 0.04 * (TAU * y / 9.7 + 1.3).sin();
        let tracks =
            [-TRACK, TRACK].map(|c| (-((x - c - drift) / TRACK_HALF).powi(2)).exp()).into_iter().fold(0., f64::max);
        let crown = (-((x - drift) / 0.35).powi(2)).exp();
        let rim = 1. - smooth(0.15, 0.6, LANE / 2. - x.abs());
        // The tyres' smears: the aerial's light and dark stretched along the road, -1..1.
        let smear_c = self.smear.area(x / SMEAR_SPAN.0, y / SMEAR_SPAN.1, (0.02 / SMEAR_SPAN.0, 0.02 / SMEAR_SPAN.1));
        let smear = ((luma(smear_c) / self.smear.mean - 1.) * 2.5).clamp(-1., 1.);
        // Slow change along the lane: thicker and thinner stretches tens of metres long.
        let stretch = noise(0x6d75, y / 21., 0.5, 1 << 20, 1);
        // Blotches a metre or two across, a little longer than wide: where the mud lies thick, or is thin and wet.
        let blot = noise(0x626c, x / 0.9, y / 1.6, 1 << 20, 1 << 20) * 0.65
            + noise(0x626d, x / 0.4, y / 0.7, 1 << 20, 1 << 20) * 0.35;
        let blot = smooth(0.25, 0.75, blot);
        let thickness = (0.7 + 0.3 * crown.max(rim))
            * (1. - 0.3 * tracks)
            * (0.85 + 0.2 * smear)
            * (0.55 + 0.6 * blot)
            * (0.8 + 0.35 * stretch);
        // Wet in the tracks and where the smear is dark or the mud thin, dry and pale on the crown.
        let wet = (0.9 * tracks + 0.3 * (-smear).max(0.) + 0.4 * (1. - blot)).clamp(0., 1.);
        let base: [f64; 3] = std::array::from_fn(|k| DRY_COAT[k] + (WET_COAT[k] - DRY_COAT[k]) * wet);
        // The grain: the dry soil's crumbs and pebbles on the crown and edges (the video's lane is crumbly), the wet
        // mud's smoother grain, a little stretched along, in the compacted wheel tracks; tread lines in the tracks.
        let px = 0.02;
        let crumbs = luma(self.dry.area(x / DRY_SPAN, y / DRY_SPAN, (px / DRY_SPAN, px / DRY_SPAN))) / self.dry.mean;
        let smooth_grain =
            luma(self.wet.area(x / WET_SPAN, y / (WET_SPAN * 1.6), (px / WET_SPAN, px / (WET_SPAN * 1.6))))
                / self.wet.mean;
        let grain = crumbs + (smooth_grain - crumbs) * tracks;
        let tread =
            1. + 0.035 * tracks * (TAU * x / 0.11 + 3. * noise(0x7472, y / 2.5, x * 4., 1 << 20, 1 << 20)).sin();
        let tone = (1. + GRAIN * (grain - 1.)) * tread;
        let mut colour = base.map(|c| c * tone);
        // Soil spilt off the verge: the dry photo's crumbs in a ragged band along each edge.
        let ragged = 0.12 * (noise(0x736f, y / 0.9, x.signum(), 1 << 20, 4) - 0.5);
        let soil = (1. - smooth(0.05, 0.4, LANE / 2. - x.abs() + ragged)) * 0.85;
        if soil > 0. {
            let d = self.dry.area(x / DRY_SPAN + 0.37, y / DRY_SPAN, (px / DRY_SPAN, px / DRY_SPAN));
            let (scale, l) = (SOIL_LUMA / self.dry.mean, luma(d));
            (0..3).for_each(|k| colour[k] += ((l + (d[k] - l) * SOIL_CHROMA) * scale - colour[k]) * soil);
        }
        (colour, thickness.max(soil))
    }
}

/// A section's mud across the lane: both edges (`side` 0), one edge thicker (+1 left, -1 right), or the crown (2).
fn hand_shape(x: f64, side: f64) -> f64 {
    match side {
        s if s > 1.5 => 0.6 + 0.4 * (-(x / 0.6).powi(2)).exp(),
        s if s > 0.5 => 0.65 + 0.35 * smooth(-LANE / 2., LANE / 2., -x),
        s if s < -0.5 => 0.65 + 0.35 * smooth(-LANE / 2., LANE / 2., x),
        _ => 1.,
    }
}

/// A mouth's mud: a fan from the mouth's edge (`side` +1 left, -1 right) over the lane, the wheel tracks carrying it on
/// along the road; `t` -1..1 along the apron.
fn mouth_shape(x: f64, t: f64, side: f64) -> f64 {
    let from_edge = if side > 0. { x + LANE / 2. } else { LANE / 2. - x };
    let fan = (-from_edge / 1.4).exp() * (-t * t / 0.5).exp();
    let tracks = [-TRACK, TRACK].map(|c| (-((x - c) / TRACK_HALF).powi(2)).exp()).into_iter().fold(0., f64::max);
    (fan + 0.55 * tracks * (-t * t / 1.2).exp() + 0.2 * (-t * t / 0.4).exp()).clamp(0., 1.)
}

/// Box-average an RGBA image onto the working grid.
fn shrink(rgba: &[u8], w: usize, h: usize) -> Vec<[f32; 3]> {
    let (fx, fy) = ((w / GRID).max(1), (h / GRID).max(1));
    let mut out = vec![[0.; 3]; GRID * GRID];
    for (o, c) in out.iter_mut().enumerate() {
        let (x, y) = (o % GRID, o / GRID);
        let mut sum = [0f64; 3];
        for dy in 0..fy {
            for dx in 0..fx {
                let (sx, sy) = ((x * fx + dx).min(w - 1), (y * fy + dy).min(h - 1));
                let t = &rgba[(sy * w + sx) * 4..][..3];
                (0..3).for_each(|k| sum[k] += f64::from(t[k]) / 255.);
            }
        }
        *c = sum.map(|s| (s / (fx * fy) as f64) as f32);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detail() -> MudDetail {
        let photo = |f: fn(usize, usize) -> f32| {
            Photo::new(
                (0..GRID * GRID)
                    .map(|o| [f(o % GRID, o / GRID) * 1.1, f(o % GRID, o / GRID), f(o % GRID, o / GRID) * 0.8])
                    .collect(),
            )
        };
        MudDetail {
            wet: photo(|x, y| 0.35 + 0.05 * ((x * 7 + y * 3) % 11) as f32 / 11.),
            dry: photo(|x, y| 0.4 + 0.1 * ((x * 5 + y * 9) % 13) as f32 / 13.),
            smear: photo(|x, _| 0.5 + 0.2 * (x as f32 / 40.).sin()),
        }
    }

    fn alpha_at(rgba: &[u8], i: u32, j: u32) -> f64 {
        f64::from(rgba[((j * W + i) * 4 + 3) as usize]) / 255.
    }

    #[test]
    fn neighbouring_aprons_draw_the_same_mud_and_composite_to_one() {
        let d = detail();
        let (a, b) = (d.rgba(Kind::Hand, 0., 0.8, 100.), d.rgba(Kind::Hand, 0., 0.8, 100. + DIRT_STEP));
        let middle = d.rgba(Kind::Hand, 0., 0.8, 100. + DIRT_STEP / 2.);
        // Route metre 100 + 4.5 + 5.5 - 1 = in both aprons' overlap; the colours agree there.
        let row = |local: f64| ((local / MOUTH_LENGTH) * f64::from(H) - 0.5).round() as u32;
        let (ja, jb) = (row(MOUTH_LENGTH - OVERLAP / 2.), row(OVERLAP / 2.));
        let (jm, i) = (row(MOUTH_LENGTH / 2.), W / 2);
        for k in 0..3 {
            let (ca, cb) = (a[((ja * W + i) * 4 + k) as usize], b[((jb * W + i) * 4 + k) as usize]);
            assert!(ca.abs_diff(cb) <= 2, "channel {k}: {ca} against {cb}");
        }
        let one = |x: f64| (x - 0.04) / 0.96;
        let both = 1. - (1. - one(alpha_at(&a, i, ja))) * (1. - one(alpha_at(&b, i, jb)));
        let alone = one(alpha_at(&middle, i, jm));
        assert!((both - alone).abs() < 0.03, "overlap {both:.3} against one apron {alone:.3}");
    }

    #[test]
    fn the_wheel_tracks_are_thinner_and_darker_than_the_crown() {
        let d = detail();
        let rgba = d.rgba(Kind::Hand, 0., 0.8, 50.);
        let (track, crown) = (((0.5 + TRACK / LANE) * f64::from(W)) as u32, W / 2);
        let j = H / 2;
        let lum = |i: u32| {
            let o = ((j * W + i) * 4) as usize;
            luma([0, 1, 2].map(|k| f64::from(rgba[o + k])))
        };
        assert!(alpha_at(&rgba, track, j) < alpha_at(&rgba, crown, j));
        assert!(lum(track) < lum(crown));
    }

    #[test]
    fn a_mouth_fans_from_its_edge_and_every_texel_keeps_the_floor() {
        let d = detail();
        let rgba = d.rgba(Kind::Mouth, 1., 0.8, 20.);
        let j = H / 2;
        assert!(alpha_at(&rgba, 2, j) > alpha_at(&rgba, W - 3, j), "the left edge is the mouth's");
        assert!(rgba.chunks_exact(4).all(|t| t[3] >= 10));
    }

    #[test]
    fn missing_dir_is_an_error() {
        assert!(MudDetail::load(std::path::Path::new("/nonexistent-mud")).is_err());
    }

    /// `MUD_DIR=... cargo test -p rbr-track-maker --release dump_mud -- --ignored`: four aprons of a section and a mouth over
    /// a flat tarmac grey, to /tmp/mud-dump.png (the look without a build).
    #[test]
    #[ignore]
    fn dump_mud() {
        let d = MudDetail::load(std::path::Path::new(&std::env::var("MUD_DIR").unwrap())).unwrap();
        let rows = (MOUTH_LENGTH + 3. * DIRT_STEP) / MOUTH_LENGTH * f64::from(H);
        let (w, h) = (W as usize * 2 + 16, rows as usize);
        let mut img = vec![0.42f64; w * h * 3];
        let mut lay = |rgba: &[u8], x0: usize, y0: usize| {
            for j in 0..H as usize {
                for i in 0..W as usize {
                    let y = y0 + j;
                    if y >= h {
                        continue;
                    }
                    let o = (j * W as usize + i) * 4;
                    let a = f64::from(rgba[o + 3]) / 255.;
                    for k in 0..3 {
                        let p = &mut img[(y * w + x0 + i) * 3 + k];
                        *p = *p * (1. - a) + f64::from(rgba[o + k]) / 255. * a;
                    }
                }
            }
        };
        let step = (DIRT_STEP / MOUTH_LENGTH * f64::from(H)) as usize;
        for n in 0..4 {
            lay(&d.rgba(Kind::Hand, 0., 0.8, 200. + n as f64 * DIRT_STEP), 0, n * step);
        }
        lay(&d.rgba(Kind::Mouth, 1., 0.8, 200.), W as usize + 16, 0);
        let file = std::fs::File::create("/tmp/mud-dump.png").unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = img.iter().map(|v| (v.clamp(0., 1.) * 255.).round() as u8).collect();
        enc.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}
