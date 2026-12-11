//! Rock faces in road cuttings, found in the LiDAR's ground returns. The Ardennes cuttings show slate and schist
//! (dark grey-brown, mossy, steep, 4 to 10 m high at the road); the terrain's near ground draws them as smooth banks.
//! Along the road every [`ALONG`] metres and out from each paved edge every [`ACROSS`] metres to [`REACH`], a bin
//! holds the median height of its returns over the paved strip's. A station has a face where a chord across its bins
//! (at least 1 m across) is at least [`SLOPE`] degrees steep and rises at least [`RISE`] metres (soil banks stand at
//! 35-50 degrees, slate and schist at 55 and over); the face is kept where at least half of the stations within
//! [`WINDOW`] either side have one, over at least [`LENGTH`] metres of road. The weight (0 to 1) of a point is its
//! bin's, ramped over [`FEATHER`] metres at a face's ends; the bins are the chord's, from a bin under its foot to a metre
//! above its top. Colour and detail only: nothing here changes the ground's heights.
use crate::ditch::{median, Frame, Place};
use crate::paved::Cloud;
use rbr_btb_writer::road::Line;

/// Bins along the road, metres.
const ALONG: f64 = 1.;
/// Bins out from the paved edge, metres.
const ACROSS: f64 = 0.5;
/// How far past the paved edge a face is looked for, metres.
pub const REACH: f64 = 8.;
/// A bin needs this many returns.
const MIN_RETURNS: usize = 2;
/// The strip's height is the median of the returns this far inside the edge (metres) over this many stations either side.
const STRIP_INSIDE: f64 = 1.5;
const STRIP_WINDOW: usize = 3;
const STRIP_MIN: usize = 8;
/// A face's chord is at least this many degrees steep...
pub const SLOPE: f64 = 55.;
/// ... and rises at least this many metres.
pub const RISE: f32 = 3.;
/// A face runs at least this many stations along the road, and is judged over this many stations either side.
pub const LENGTH: usize = 8;
const WINDOW: usize = 2;
/// The weight ramps in over this many metres at a face's ends.
const FEATHER: f64 = 3.;

/// The faces along a road.
pub struct Rock<'a> {
    frame: Frame<'a>,
    edges: [Vec<f64>; 2],
    stations: usize,
    across: usize,
    /// Per side (left, right): the heights of the bins over the strip, `stations x across` (NaN without returns).
    heights: [Vec<f32>; 2],
    /// The face weight of each bin, same layout.
    face: [Vec<f32>; 2],
}

/// The chord over the bins of one cross-section (heights over the strip) of the largest rise among those at least 1 m
/// across and `slope` degrees steep: its bins and its rise.
pub fn chord(rise: &[f32], slope: f64) -> Option<(usize, usize, f32)> {
    let tan = slope.to_radians().tan() as f32;
    let mut best: Option<(usize, usize, f32)> = None;
    // From the top bin down, so a chord that gains no more starts at the foot, not further out on the flat.
    for a in (0..rise.len()).rev() {
        for b in a + 2..rise.len() {
            let dz = rise[b] - rise[a];
            if !dz.is_nan() && dz / ((b - a) as f32 * ACROSS as f32) >= tan && best.is_none_or(|c| dz > c.2 + 0.1) {
                best = Some((a, b, dz));
            }
        }
    }
    best
}

impl<'a> Rock<'a> {
    /// The faces along `line` whose paved strip lies `edges` (right, left offsets at its points), from `cloud`.
    pub fn new(line: &'a Line, edges: [Vec<f64>; 2], cloud: &Cloud) -> Self {
        let frame = Frame::new(line);
        let stations = (line.length() / ALONG).ceil() as usize + 1;
        let across = (REACH / ACROSS).ceil() as usize;
        let mut rock =
            Rock { frame, edges, stations, across, heights: [Vec::new(), Vec::new()], face: [Vec::new(), Vec::new()] };
        let (mut verge, mut strip) = (Vec::<(u32, f32)>::new(), Vec::<(u32, f32)>::new());
        for q in cloud.each() {
            let Some(place) = rock.frame.locate(q[0], q[1]) else { continue };
            let u = rock.past_edge(&place);
            let k = ((place.s / ALONG).floor() as usize).min(stations - 1);
            let side = usize::from(place.offset < 0.);
            if (-STRIP_INSIDE..=0.).contains(&u) {
                strip.push((k as u32, q[3] as f32));
            } else if (0. ..REACH).contains(&u) {
                let j = ((u / ACROSS).floor() as usize).min(across - 1);
                verge.push((((side * stations + k) * across + j) as u32, q[3] as f32));
            }
        }
        strip.sort_unstable_by_key(|p| p.0);
        let mut first = vec![0usize; stations + 1];
        for p in &strip {
            first[p.0 as usize + 1] += 1;
        }
        for k in 0..stations {
            first[k + 1] += first[k];
        }
        let datum: Vec<f32> = (0..stations)
            .map(|k| {
                let (a, b) = (k.saturating_sub(STRIP_WINDOW), (k + STRIP_WINDOW + 1).min(stations));
                let mut window: Vec<f32> = strip[first[a]..first[b]].iter().map(|p| p.1).collect();
                if window.len() >= STRIP_MIN {
                    median(&mut window)
                } else {
                    f32::NAN
                }
            })
            .collect();
        verge.sort_unstable_by_key(|p| p.0);
        let mut heights = [vec![f32::NAN; stations * across], vec![f32::NAN; stations * across]];
        for group in verge.chunk_by(|a, b| a.0 == b.0) {
            if group.len() < MIN_RETURNS {
                continue;
            }
            let index = group[0].0 as usize;
            let (side, rest) = (index / (stations * across), index % (stations * across));
            let mut values: Vec<f32> = group.iter().map(|p| p.1).collect();
            heights[side][rest] = median(&mut values) - datum[rest / across];
        }
        rock.face = [0, 1].map(|side| faces(&heights[side], stations, across));
        rock.heights = heights;
        rock
    }

    fn past_edge(&self, p: &Place) -> f64 {
        let e = &self.edges[usize::from(p.offset >= 0.)];
        p.offset.abs() - (e[p.segment] * (1. - p.t) + e[p.segment + 1] * p.t).abs()
    }

    /// The arc length and face weight at a point (`None` where there is no face within [`REACH`] of a paved edge).
    pub fn at(&self, x: f64, y: f64) -> Option<(f64, f32)> {
        let place = self.frame.locate(x, y)?;
        let u = self.past_edge(&place);
        if !(0. ..REACH).contains(&u) {
            return None;
        }
        let side = usize::from(place.offset < 0.);
        let (fs, fu) = (place.s / ALONG - 0.5, u / ACROSS - 0.5);
        let (k0, j0) = (fs.floor(), fu.floor());
        let (ws, wu) = ((fs - k0) as f32, (fu - j0) as f32);
        let mut sum = 0.;
        for (dk, dj, w) in
            [(0, 0, (1. - ws) * (1. - wu)), (1, 0, ws * (1. - wu)), (0, 1, (1. - ws) * wu), (1, 1, ws * wu)]
        {
            let k = (k0 as i64 + dk).clamp(0, self.stations as i64 - 1) as usize;
            let j = (j0 as i64 + dj).clamp(0, self.across as i64 - 1) as usize;
            sum += w * self.face[side][k * self.across + j];
        }
        (sum > 0.).then_some((place.s, sum))
    }

    pub fn stations(&self) -> usize {
        self.stations
    }

    /// A station's side (0 left, 1 right): the highest bin over the strip, the steep chord's rise, the steepest chord
    /// rising [`RISE`] or more (degrees) and whether the station lies in a face, for a dump.
    pub fn section(&self, side: usize, k: usize) -> (f32, f32, f32, bool) {
        let rise = &self.heights[side][k * self.across..(k + 1) * self.across];
        let top = rise.iter().copied().filter(|v| !v.is_nan()).fold(0., f32::max);
        let steep = chord(rise, SLOPE).map_or(0., |c| c.2);
        let angle = (0..rise.len())
            .flat_map(|a| (a + 2..rise.len()).map(move |b| (b - a, rise[b] - rise[a])))
            .filter(|&(_, dz)| dz >= RISE)
            .map(|(n, dz)| dz.atan2(n as f32 * ACROSS as f32).to_degrees())
            .fold(0., f32::max);
        (top, steep, angle, self.face[side][k * self.across..(k + 1) * self.across].iter().any(|&w| w > 0.))
    }
}

/// One side's bin weights from its bin heights.
fn faces(heights: &[f32], stations: usize, across: usize) -> Vec<f32> {
    let chords: Vec<Option<(usize, usize)>> = (0..stations)
        .map(|k| chord(&heights[k * across..(k + 1) * across], SLOPE).filter(|c| c.2 >= RISE).map(|c| (c.0, c.1)))
        .collect();
    let hit: Vec<bool> = (0..stations)
        .map(|k| {
            let range = k.saturating_sub(WINDOW)..(k + WINDOW + 1).min(stations);
            2 * range.clone().filter(|&i| chords[i].is_some()).count() >= range.len()
        })
        .collect();
    let mut out = vec![0f32; stations * across];
    let mut k = 0;
    while k < stations {
        if !hit[k] {
            k += 1;
            continue;
        }
        let end = (k..stations).find(|&i| !hit[i]).unwrap_or(stations);
        if end - k >= LENGTH {
            let feather = FEATHER / ALONG;
            for i in k..end {
                // A station without a chord of its own takes the nearest one's bins.
                let own = chords[i].or_else(|| {
                    (1..=WINDOW).find_map(|d| chords[i.saturating_sub(d)].or(chords.get(i + d).copied().flatten()))
                });
                let Some(own) = own else { continue };
                let ramp = (((i - k) as f64 + 1.) / feather).min((end - i) as f64 / feather).min(1.);
                for j in own.0.saturating_sub(1)..(own.1 + 3).min(across) {
                    out[i * across + j] = ramp as f32;
                }
            }
        }
        k = end;
    }
    out
}

/// A value noise (0 to 1) at a point, smooth over `period` metres.
pub(crate) fn noise(x: f64, y: f64, period: f64, seed: u32) -> f32 {
    let hash = |i: i64, j: i64| {
        let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        h ^= u64::from(seed).wrapping_mul(0x1656_67B1_9E37_79F9);
        h ^= h >> 29;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 32;
        (h & 0xFFFF) as f32 / 65535.
    };
    let (u, v) = (x / period, y / period);
    let (i, j) = (u.floor(), v.floor());
    let (fu, fv) = ((u - i) as f32, (v - j) as f32);
    let (fu, fv) = (fu * fu * (3. - 2. * fu), fv * fv * (3. - 2. * fv));
    let (i, j) = (i as i64, j as i64);
    let top = hash(i, j) * (1. - fu) + hash(i + 1, j) * fu;
    let bottom = hash(i, j + 1) * (1. - fu) + hash(i + 1, j + 1) * fu;
    top * (1. - fv) + bottom * fv
}

/// Slate and moss as hues over luminance: one hue per pixel, blended by a smooth low-frequency mask, never a hue per band
/// (DXT keeps two endpoints per 4 x 4 block and its 5-6-5 grid turns dark steps of mixed hue into purple and green).
const SLATE: [f32; 3] = [1.05, 0.98, 0.72];
const MOSS: [f32; 3] = [0.92, 1.0, 0.68];
/// The luminance (of 255) over the noise, gentle steps: the video's 11100 face reads 25-75, dark grey-olive; the render's
/// floor over a dark paint is about 60 (`notes/track-maker.md`, the banks in the woods).
const LUMA: (f32, f32) = (12., 24.);
/// The strata: bands of this many metres in height, dipping this many metres of height per metre along the road.
const BAND: f64 = 0.55;
const DIP: f64 = 0.9;
const STRATA: f32 = 0.12;
const STRENGTH: f32 = 0.95;

/// The colour of the DXT's 5-6-5 grid nearest to `luma x hue` in luminance and, weighted more, in hue: a dark pixel
/// rounded channel by channel lands on a different hue (steps of 8 in red and blue, 4 in green), and the encoder's
/// endpoints turn that into purple and green speckle.
fn snap(luma: f32, hue: [f32; 3]) -> [f32; 3] {
    let steps = [31., 63., 31.];
    let level = |i: usize, k: f32| (k * 255. / steps[i]).round();
    let target: [f32; 3] = [0, 1, 2].map(|i| hue[i] * luma);
    let near: [f32; 3] = [0, 1, 2].map(|i| (target[i] * steps[i] / 255.).round());
    let mut best = (f32::MAX, target);
    for dr in -1..=1 {
        for dg in -1..=1 {
            for db in -1..=1 {
                let c = [level(0, near[0] + dr as f32), level(1, near[1] + dg as f32), level(2, near[2] + db as f32)];
                let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                if l < 1. {
                    continue;
                }
                let chroma: f32 = [0, 1, 2].map(|i| (c[i] / l - hue[i]).abs()).iter().sum();
                let cost = (l - luma).abs() + 60. * chroma;
                if cost < best.0 {
                    best = (cost, c);
                }
            }
        }
    }
    best.1
}

/// The rock's colour at a point of the face (height `z`, `s` along the road).
fn colour(x: f64, y: f64, z: f64, s: f64) -> [f32; 3] {
    let moss = {
        let m = noise(x, y, 4., 1) * 0.65 + noise(x, y, 1.6, 2) * 0.35;
        let t = ((m - 0.35) / 0.3).clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let grain = noise(x, y, 1.6, 3) * 0.6 + noise(x, y, 0.6, 4) * 0.4;
    let band = (std::f64::consts::TAU * (z + DIP * s) / BAND + 3. * f64::from(noise(x, y, 3., 5))).sin() as f32;
    let luma = (LUMA.0 + (LUMA.1 - LUMA.0) * grain) * (1. + STRATA * band) * (1. - 0.2 * moss);
    snap(luma, [0, 1, 2].map(|i| SLATE[i] + (MOSS[i] - SLATE[i]) * moss))
}

/// Paints the faces into the `w` pixel wide picture of the square `side` metres from `corner` (rows from the north):
/// slate and moss mottled in noise, in bands of strata dipping along the road, over `ground`'s heights.
pub fn paint(
    rgba: &mut [u8],
    w: u32,
    corner: [f64; 2],
    side: f64,
    rock: &Rock,
    ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
) {
    let per_pixel = side / f64::from(w);
    let top = corner[1] + side;
    for (idx, p) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = (
            corner[0] + ((idx as u32 % w) as f64 + 0.5) * per_pixel,
            top - ((idx as u32 / w) as f64 + 0.5) * per_pixel,
        );
        let Some((s, weight)) = rock.at(x, y) else { continue };
        let Some(z) = ground(x, y) else { continue };
        let weight = weight.min(1.) * STRENGTH;
        let c = colour(x, y, z, s);
        for i in 0..3 {
            let q = f32::from(p[i]);
            p[i] = (q + (c[i] - q) * weight).round().clamp(0., 255.) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steep_tall_wall_is_a_chord_and_a_soil_bank_or_a_kerb_is_not() {
        // Bins every 0.5 m: a 4 m wall (80 degrees) after 2 m of flat; a 40 degree bank of 6 m; a 0.4 m kerb.
        let wall: Vec<f32> = (0..16).map(|j| if j < 4 { 0. } else { 4. * ((j - 3) as f32 / 2.).min(1.) }).collect();
        let c = chord(&wall, SLOPE).unwrap();
        assert!(c.2 >= 3.9, "{c:?}");
        let bank: Vec<f32> = (0..16).map(|j| j as f32 * 0.5 * 40f32.to_radians().tan()).collect();
        assert!(chord(&bank, SLOPE).is_none());
        let kerb: Vec<f32> = (0..16).map(|j| if j < 4 { 0. } else { 0.4 }).collect();
        assert!(chord(&kerb, SLOPE).is_none_or(|c| c.2 < RISE));
        // A gap in the middle of the wall does not hide it.
        let mut gap = wall.clone();
        gap[4] = f32::NAN;
        gap[5] = f32::NAN;
        assert!(chord(&gap, SLOPE).is_some());
    }

    /// Bins of `stations` stations: a 4 m wall on `walled` of them from bin 4, flat elsewhere.
    fn heights(stations: usize, walled: std::ops::Range<usize>) -> Vec<f32> {
        (0..stations * 16)
            .map(|i| {
                let (k, j) = (i / 16, i % 16);
                if walled.contains(&k) && j >= 6 {
                    4.
                } else if walled.contains(&k) && j >= 4 {
                    (j - 4) as f32 * 2.
                } else {
                    0.
                }
            })
            .collect()
    }

    #[test]
    fn a_face_must_run_along_the_road_and_ramps_in() {
        let long = faces(&heights(60, 20..40), 60, 16);
        assert!(long[30 * 16 + 5] > 0.99, "{}", long[30 * 16 + 5]);
        assert_eq!(long[30 * 16 + 1], 0., "the strip's side of the foot stays");
        assert_eq!(long[10 * 16 + 5], 0.);
        assert!(long[20 * 16 + 5] < long[24 * 16 + 5], "ramped in");
        let short = faces(&heights(60, 20..25), 60, 16);
        assert!(short.iter().all(|&w| w == 0.), "5 m of wall is no face");
    }

    #[test]
    fn the_noise_stays_in_range_and_is_not_constant() {
        let v: Vec<f32> = (0..200).map(|i| noise(f64::from(i) * 0.37, f64::from(i) * 0.11, 1.4, 3)).collect();
        assert!(v.iter().all(|x| (0. ..=1.).contains(x)));
        assert!(v.iter().any(|&x| x > 0.7) && v.iter().any(|&x| x < 0.3));
    }

    #[test]
    fn the_paint_keeps_one_hue_through_the_dxt_encoding() {
        // 64 x 64 pixels of 0.25 m over a 3 m high face dipping along x: the colour straight, then through DXT.
        let w = 64u32;
        let mut rgba = Vec::new();
        for i in 0..w * w {
            let (x, y) = (50. + f64::from(i % w) * 0.25, 20. + f64::from(i / w) * 0.25);
            let c = colour(x, y, (y - 20.) * 0.2, x - 50.);
            rgba.extend([c[0], c[1], c[2]].map(|v| v.round() as u8));
            rgba.push(255);
        }
        let dds = rbr_image::encode(false, w, w, rgba.clone());
        let (_, _, back) = rbr_image::decode(&dds).unwrap();
        // Hue spread: the standard deviation of R/G and B/G over pixels brighter than 8.
        let spread = |px: &[u8]| {
            let r: Vec<(f32, f32)> = px
                .chunks_exact(4)
                .filter(|t| t[1] > 8)
                .map(|t| (f32::from(t[0]) / f32::from(t[1]), f32::from(t[2]) / f32::from(t[1])))
                .collect();
            let n = r.len() as f32;
            let m = (r.iter().map(|v| v.0).sum::<f32>() / n, r.iter().map(|v| v.1).sum::<f32>() / n);
            (
                (r.iter().map(|v| (v.0 - m.0).powi(2)).sum::<f32>() / n).sqrt(),
                (r.iter().map(|v| (v.1 - m.1).powi(2)).sum::<f32>() / n).sqrt(),
            )
        };
        let (before, after) = (spread(&rgba), spread(&back));
        eprintln!("hue spread before {before:?} after {after:?}");
        assert!(after.0 < 0.1 && after.1 < 0.12, "{after:?}");
    }
}
