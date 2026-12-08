//! The diagnostic road's paved strip fitted jointly from every layer: the LiDAR's ground returns (asphalt is
//! darker in the laser's intensity, and flat across), the SPW orthophoto (asphalt is grey, the verge green; trusted only
//! where the LiDAR sees no canopy over it) and OSM's centre line (a soft pull on the strip's middle). Every [`STATION`]
//! each pair of edges across the line is scored by the layers, and one path of edges over the whole road is chosen
//! (dynamic programming) that best agrees with them while its edges move little from station to station: a yard, a
//! drive or a shoulder that reads as asphalt for a few tens of metres costs more to reach than it gains, where
//! [`crate::paved::strip`]'s station-by-station dark run takes it (Chevron 3.8 km: the right edge 2-5 m into a yard).
//! The result is the same [`Strip`]s [`crate::paved::extents`] smooths.
use crate::lidar;
use crate::maths::quantile;
use crate::ortho;
use crate::osmroads::Sample;
use crate::paved::{Cloud, Strip};
use crate::profile::STATION;
use rbr_btb_writer::road::Line;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Cross-sections reach this far either side of the line, in bins of [`ACROSS`], metres.
const REACH: f64 = 8.;
const ACROSS: f64 = 0.25;
const BINS: usize = (2. * REACH / ACROSS) as usize + 1;
/// A section pools the LiDAR returns this far along either side of its station, and each bin those within [`BIN`] of
/// its centre; a bin's level needs [`MIN_RETURNS`].
const ALONG: f64 = 3.;
const BIN: f64 = 0.375;
const MIN_RETURNS: usize = 3;
/// The intensity levels' spread (the [`HIGH`] quantile less the [`LOW`]) must reach this for the LiDAR to count at a
/// station (asphalt about 800-950, grass 1100-1250 at Chevron).
const CONTRAST: f64 = 180.;
const LOW: f64 = 0.15;
const HIGH: f64 = 0.85;
/// The orthophoto is sampled every [`ORTHO_STEP`] along [`ORTHO_ALONG`] either side of the station; its asphalt
/// scores must spread this far to count.
const ORTHO_ALONG: f64 = 2.;
const ORTHO_STEP: f64 = 0.5;
const ORTHO_CONTRAST: f64 = 0.4;
/// High-vegetation returns in a bin's metre square (and the next ones along) over which the photo shows canopy there.
const CANOPY: u32 = 3;
/// Weights of the layers' bin scores, each in -1..1 (asphalt-like positive): LiDAR intensity, photo, flatness.
const W_LIDAR: f64 = 1.;
const W_ORTHO: f64 = 0.8;
const W_FLAT: f64 = 0.3;
/// Cross-slope (over 1 m) up to which a bin is flat, and from which it is a bank (-1 x [`W_FLAT`]).
const FLAT: f64 = 0.08;
const BANK: f64 = 0.25;
/// The strip is between these widths, metres. At 2.5 the narrowest lanes were drawn wider than they are: Street View looking down puts Theux's farm lanes at 2.0-2.1 m (s1300, s1875, s8475) and the photo 2.0 m at s9300-9350
/// (/tmp/spa26/width, 5 Dec).
const NARROWEST: f64 = 2.2;
const WIDEST: f64 = 9.;
/// OSM's pull on the strip's middle: `OSM_WEIGHT` x (miss / `OSM_SIGMA`)^2, at most `CAP`; the width's towards
/// [`USUAL_WIDTH`] and the middle's towards the line likewise.
const OSM_WEIGHT: f64 = 2.;
const OSM_SIGMA: f64 = 1.5;
const USUAL_WIDTH: f64 = 5.2;
const WIDTH_WEIGHT: f64 = 1.;
const WIDTH_SIGMA: f64 = 1.5;
const LINE_WEIGHT: f64 = 0.3;
const LINE_SIGMA: f64 = 3.;
const CAP: f64 = 6.;
/// An unpaved lane's width and how firmly the strip keeps to it (no cap): the cloud's intensity and the photo tell
/// asphalt from grass, not crushed stone under trees from its verge, so the strip fell to [`USUAL_WIDTH`] (Theux
/// route 346-1268: 5.0 m found, the onboard's lane about 3 m). At 3.2 the forest lane at Theux s1125 drew 3.25 m
/// where the photo reads 2.5 m (/tmp/spa26/width, 5 Dec).
const LANE_WIDTH: f64 = 2.6;
const LANE_SIGMA: f64 = 0.4;
/// An edge moves at most [`STEP`] bins between stations, at a cost of [`MOVE`] x bins^2.
const STEP: i64 = 3;
const MOVE: f64 = 8.;
/// How far across [`RoadEdges::onto_survey`] looks for the surveyed road, the offset from which it moves the line (the
/// fit handles less) and its station spacing, metres.
const FAR_REACH: f64 = 30.;
const FAR_FROM: f64 = 5.;
const FAR_STEP: f64 = 2.;
/// The offset from which the line moves onto an unpaved lane's own way: nothing in the cloud or the survey finds the
/// lane for the fit, so less is left to it.
const LANE_FROM: f64 = 1.5;
const PICC_CELL: f64 = 20.;
const PICC_REACH: f64 = 9.;
const PICC_COS: f64 = 0.8660254037844386;
const PICC_WEIGHT: f64 = 3.;
const PICC_SIGMA: f64 = 0.5;
const PICC_PRIMARY_WEIGHT: f64 = 100.;

/// The cached orthophoto tiles (`<cache>/ortho/0.25/<E0>_<N0>_<side>.png`, the ground's), decoded when first sampled;
/// where none covers a point, a 128 m tile is fetched on that grid.
pub struct Ortho {
    cache: PathBuf,
    tiles: Vec<([f64; 3], PathBuf)>,
    decoded: RefCell<HashMap<PathBuf, Option<ortho::Image>>>,
}

const PIXEL: f64 = 0.25;
const OWN_SIDE: f64 = 128.;

impl Ortho {
    pub fn new(cache: &Path) -> Ortho {
        let dir = cache.join("ortho").join(format!("{PIXEL}"));
        let mut tiles = Vec::new();
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(stem) = path.file_name().and_then(|s| s.to_str()).and_then(|s| s.strip_suffix(".png")) else {
                continue;
            };
            let v: Vec<f64> = stem.split('_').filter_map(|v| v.parse().ok()).collect();
            if v.len() == 3 {
                tiles.push(([v[0], v[1], v[2]], path));
            }
        }
        Ortho { cache: cache.to_path_buf(), tiles, decoded: RefCell::new(HashMap::new()) }
    }

    /// The photo's colour at a point, if any tile has it.
    pub fn at(&self, e: f64, n: f64) -> Option<[f64; 3]> {
        let found = self
            .tiles
            .iter()
            .find(|(t, _)| e >= t[0] && e < t[0] + t[2] && n >= t[1] && n < t[1] + t[2])
            .map(|(t, p)| (*t, p.clone()));
        let (tile, path) = found.unwrap_or_else(|| {
            let t = [(e / OWN_SIDE).floor() * OWN_SIDE, (n / OWN_SIDE).floor() * OWN_SIDE, OWN_SIDE];
            (t, ortho::cache_path(&self.cache, t[0], t[1], t[2], (OWN_SIDE / PIXEL) as u32))
        });
        let mut decoded = self.decoded.borrow_mut();
        let image = decoded.entry(path.clone()).or_insert_with(|| {
            let pixels = (tile[2] / PIXEL).round() as u32;
            ortho::load(&self.cache, tile[0], tile[1], tile[2], pixels).ok()
        });
        let (w, h, rgba) = image.as_ref()?;
        let x = ((e - tile[0]) / PIXEL).floor() as i64;
        let y = ((tile[1] + tile[2] - n) / PIXEL).floor() as i64;
        if x < 0 || y < 0 || x >= i64::from(*w) || y >= i64::from(*h) {
            return None;
        }
        let i = ((y as usize) * (*w as usize) + x as usize) * 4;
        (rgba[i + 3] > 0).then(|| [f64::from(rgba[i]), f64::from(rgba[i + 1]), f64::from(rgba[i + 2])])
    }
}

/// How asphalt-like a photo colour is, -1..1: grey scores high, green and saturated low.
pub fn asphalt(c: [f64; 3]) -> f64 {
    let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let saturation = if max > 1. { (max - min) / max } else { 0. };
    let green = ((c[1] - (c[0] + c[2]) / 2.) / 255.).max(0.);
    (1. - 3. * saturation - 6. * green).clamp(-1., 1.)
}

/// High-vegetation returns per metre square.
pub struct Canopy {
    cells: HashMap<(i64, i64), u32>,
}

impl Canopy {
    fn at(&self, e: f64, n: f64) -> u32 {
        self.cells.get(&(e.floor() as i64, n.floor() as i64)).copied().unwrap_or(0)
    }
}

#[derive(Clone, Copy)]
struct EdgeSegment {
    a: [f64; 2],
    b: [f64; 2],
}

/// Spatial index of PICC's surveyed paved-road edges.
pub struct RoadEdges {
    segments: Vec<EdgeSegment>,
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl RoadEdges {
    pub fn new(lines: &[Vec<[f64; 2]>]) -> RoadEdges {
        let mut segments = Vec::new();
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for line in lines {
            for pair in line.windows(2) {
                let index = segments.len();
                let (a, b) = (pair[0], pair[1]);
                segments.push(EdgeSegment { a, b });
                let gx0 = (a[0].min(b[0]) / PICC_CELL).floor() as i64;
                let gx1 = (a[0].max(b[0]) / PICC_CELL).floor() as i64;
                let gy0 = (a[1].min(b[1]) / PICC_CELL).floor() as i64;
                let gy1 = (a[1].max(b[1]) / PICC_CELL).floor() as i64;
                for gx in gx0..=gx1 {
                    for gy in gy0..=gy1 {
                        cells.entry((gx, gy)).or_default().push(index);
                    }
                }
            }
        }
        RoadEdges { segments, cells }
    }

    fn crossings(&self, line: &Line, s: f64) -> Vec<f64> {
        self.crossings_within(line, s, PICC_REACH)
    }

    /// The offsets (left positive, sorted) at which the cross line at arc `s` of `line` meets edges running along it,
    /// within `reach`.
    fn crossings_within(&self, line: &Line, s: f64, reach: f64) -> Vec<f64> {
        let (p, tangent) = line.sample(s);
        let len = tangent[0].hypot(tangent[1]).max(1e-9);
        let (dx, dy) = (tangent[0] / len, tangent[1] / len);
        let (nx, ny) = (-dy, dx);
        let gx0 = ((p[0] - reach) / PICC_CELL).floor() as i64;
        let gx1 = ((p[0] + reach) / PICC_CELL).floor() as i64;
        let gy0 = ((p[1] - reach) / PICC_CELL).floor() as i64;
        let gy1 = ((p[1] + reach) / PICC_CELL).floor() as i64;
        let mut candidates = HashSet::new();
        for gx in gx0..=gx1 {
            for gy in gy0..=gy1 {
                if let Some(indices) = self.cells.get(&(gx, gy)) {
                    candidates.extend(indices.iter().copied());
                }
            }
        }
        let mut offsets = Vec::new();
        for index in candidates {
            let EdgeSegment { a, b } = self.segments[index];
            let (sx, sy) = (b[0] - a[0], b[1] - a[1]);
            let segment_len = sx.hypot(sy);
            if segment_len < 1e-9 || ((sx * dx + sy * dy) / segment_len).abs() < PICC_COS {
                continue;
            }
            let den = nx * sy - ny * sx;
            if den.abs() < 1e-9 {
                continue;
            }
            let (ax, ay) = (a[0] - p[0], a[1] - p[1]);
            let offset = (ax * sy - ay * sx) / den;
            let along = (ax * ny - ay * nx) / den;
            if (0. ..=1.).contains(&along) && offset.abs() <= reach {
                offsets.push(offset);
            }
        }
        offsets.sort_by(f64::total_cmp);
        offsets.dedup_by(|a, b| (*a - *b).abs() < 0.15);
        offsets
    }
    /// `line` (a route: every point kept) moved onto the surveyed road's middle where it lies over [`FAR_FROM`] off it,
    /// ramping in over the 40 m before, and the moved stretches `(from, to, largest move)` in the line's arcs, left
    /// positive. Every [`FAR_STEP`]: the middle of the neighbouring edge pair nearest the station before's, so a side
    /// road's pair does not take the line, and a jump of 6 m or more to a middle 3 m or more off is not followed; the
    /// offsets are median filtered over 30 m and smoothed (sigma 15 m). A published line can lie further off the road
    /// than the fit reaches ([`REACH`]): Chevron's ran up to 11 m beside the main road at 9.4-10.4 km and the fit drew
    /// a narrow strip under the bank there.
    ///
    /// Along `loose` (the line's arcs where the stage road is unpaved) a station without a surveyed pair takes the
    /// crossing of `lanes` (the unpaved ways' own lines, OSM's) as the middle, and the line moves from [`LANE_FROM`]
    /// off it: the survey holds no forest lane, and Theux's published line ran up to 11.5 m beside its lane at
    /// 0.35-1.27 km, through the trees (the LiDAR's ground shows the lane on OSM's way).
    pub fn onto_survey(&self, line: &Line, lanes: &RoadEdges, loose: &[(f64, f64)]) -> (Line, Vec<(f64, f64, f64)>) {
        let count = (line.length() / FAR_STEP) as usize + 1;
        let mut last = 0.;
        let (found, on_lane): (Vec<Option<f64>>, Vec<bool>) = (0..count)
            .map(|k| {
                let (s, near) = (k as f64 * FAR_STEP, last);
                let nearest = |a: &f64, b: &f64| (a - near).abs().total_cmp(&(b - near).abs());
                let hits = self.crossings_within(line, s, FAR_REACH);
                let pair = hits
                    .windows(2)
                    .filter(|w| (NARROWEST..=WIDEST).contains(&(w[1] - w[0])))
                    .map(|w| (w[0] + w[1]) / 2.)
                    .min_by(nearest);
                let lane = pair.is_none() && loose.iter().any(|l| (l.0..l.1).contains(&s));
                let middle =
                    if lane { lanes.crossings_within(line, s, FAR_REACH).into_iter().min_by(nearest) } else { pair };
                match middle {
                    Some(m) if (m - last).abs() < 6. || m.abs() < 3. => {
                        last = m;
                        (Some(m), lane)
                    }
                    Some(_) => {
                        last *= 0.9;
                        (None, false)
                    }
                    None => {
                        last *= 0.97;
                        (None, false)
                    }
                }
            })
            .unzip();
        let known: Vec<usize> = (0..count).filter(|&k| found[k].is_some()).collect();
        if known.is_empty() {
            return (line.clone(), Vec::new());
        }
        // Stations without a pair take the line between their neighbours' offsets.
        let filled: Vec<f64> = (0..count)
            .map(|k| {
                let after = known.partition_point(|&j| j < k);
                let (a, b) = (known[after.saturating_sub(1)], known[after.min(known.len() - 1)]);
                let (fa, fb) = (found[a].unwrap_or(0.), found[b].unwrap_or(0.));
                if b > a && (a..=b).contains(&k) {
                    fa + (fb - fa) * (k - a) as f64 / (b - a) as f64
                } else if k < a {
                    fa
                } else {
                    fb
                }
            })
            .collect();
        let around = |k: usize, half: usize| k.saturating_sub(half)..(k + half + 1).min(count);
        let median: Vec<f64> = (0..count)
            .map(|k| {
                let mut window = filled[around(k, 7)].to_vec();
                window.sort_by(f64::total_cmp);
                window[window.len() / 2]
            })
            .collect();
        let sigma = 15. / FAR_STEP;
        let smooth: Vec<f64> = (0..count)
            .map(|k| {
                let (sum, weight) = around(k, 30).fold((0., 0.), |(sum, weight), j| {
                    let w = (-0.5 * ((j as f64 - k as f64) / sigma).powi(2)).exp();
                    (sum + w * median[j], weight + w)
                });
                sum / weight
            })
            .collect();
        // 1 from 20 m before a stretch over `FAR_FROM` off, 0 from 60 m before it.
        let mean =
            |v: &[f64], k: usize, half: usize| around(k, half).map(|j| v[j]).sum::<f64>() / (2 * half + 1) as f64;
        let from = |k: usize| if on_lane[k] { LANE_FROM } else { FAR_FROM };
        let far: Vec<f64> = (0..count).map(|k| if smooth[k].abs() > from(k) { 1. } else { 0. }).collect();
        let gate: Vec<f64> = (0..count).map(|k| (3. * mean(&far, k, 30)).min(1.)).collect();
        let moved: Vec<f64> = (0..count).map(|k| smooth[k] * mean(&gate, k, 10)).collect();
        let at = |s: f64| {
            let k = ((s / FAR_STEP) as usize).min(count - 1);
            let next = (k + 1).min(count - 1);
            moved[k] + (moved[next] - moved[k]) * (s / FAR_STEP - k as f64).clamp(0., 1.)
        };
        let points = line
            .points
            .iter()
            .zip(&line.at)
            .map(|(p, &s)| {
                let (a, b) = (line.sample((s - 4.).max(0.)).0, line.sample((s + 4.).min(line.length())).0);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let length = dx.hypot(dy).max(1e-9);
                [p[0] - dy / length * at(s), p[1] + dx / length * at(s), p[2]]
            })
            .collect();
        let mut stretches: Vec<(f64, f64, f64)> = Vec::new();
        let mut open = false;
        for (k, m) in moved.iter().enumerate() {
            let s = k as f64 * FAR_STEP;
            match (m.abs() > 0.5, open) {
                (true, true) => {
                    let run = stretches.last_mut().expect("an open stretch");
                    run.1 = s;
                    if m.abs() > run.2.abs() {
                        run.2 = *m;
                    }
                }
                (true, false) => stretches.push((s, s, *m)),
                _ => {}
            }
            open = m.abs() > 0.5;
        }
        (Line::new(points, line.width.clone()), stretches)
    }
}

fn edge_pairs(hits: &[f64]) -> Vec<(f64, f64)> {
    let mut pairs = Vec::new();
    for (i, &lo) in hits.iter().enumerate() {
        for &hi in &hits[i + 1..] {
            let width = hi - lo;
            if (NARROWEST..=WIDEST).contains(&width) {
                pairs.push((lo, hi));
            }
        }
    }
    pairs
}

/// The ground returns (as [`Cloud`]) and the canopy over them near `line`, in one pass over the tiles.
pub fn load(tiles: &[PathBuf], line: &Line, margin: f64) -> Result<(Cloud, Canopy), String> {
    let area = crate::paved::area(line, margin);
    let (mut ground, mut cells) = (Cloud::over(area), HashMap::new());
    let wanted = |p: &lidar::Point| p.class == lidar::GROUND || p.class == lidar::HIGH_VEGETATION;
    for p in lidar::read_near(tiles, area, &crate::paved::kept(line), wanted)?.iter().flatten() {
        if p.class == lidar::GROUND {
            ground.add([p.e, p.n, f64::from(p.intensity), f64::from(p.z)]);
        } else {
            *cells.entry((p.e.floor() as i64, p.n.floor() as i64)).or_insert(0) += 1;
        }
    }
    Ok((ground, Canopy { cells }))
}

/// A bin's offset from the line (left of travel positive), and an edge's (edges lie between bins: edge `k` is the
/// right side of bin `k`'s left neighbour).
fn bin_at(i: usize) -> f64 {
    -REACH + i as f64 * ACROSS
}
fn edge_at(k: usize) -> f64 {
    -REACH + (k as f64 - 0.5) * ACROSS
}

/// The layers' combined score of each bin of the section at `s`, each in about -1..1 (asphalt-like positive), and
/// which layers counted there (LiDAR, photo).
pub fn scores(
    line: &Line,
    s: f64,
    cloud: &Cloud,
    canopy: Option<&Canopy>,
    photo: Option<&Ortho>,
) -> (Vec<f64>, [bool; 2]) {
    let (p, t) = line.sample(s);
    let l = t[0].hypot(t[1]).max(1e-9);
    let (d, n) = ([t[0] / l, t[1] / l], [-t[1] / l, t[0] / l]);
    let at = |x: f64, a: f64| [p[0] + n[0] * x + d[0] * a, p[1] + n[1] * x + d[1] * a];
    let section = cloud.section_z(line, s, ALONG);
    let mut bins: [Vec<(f64, f64)>; BINS] = std::array::from_fn(|_| Vec::new());
    for (offset, intensity, height) in section {
        let center = (offset + REACH) / ACROSS;
        let first = (center - BIN / ACROSS).ceil().max(0.) as usize;
        let last = (center + BIN / ACROSS).floor().min((BINS - 1) as f64) as usize;
        if first <= last {
            for (i, values) in bins.iter_mut().enumerate().take(last + 1).skip(first) {
                if (offset - bin_at(i)).abs() <= BIN {
                    values.push((intensity, height));
                }
            }
        }
    }
    let mut levels: Vec<Option<f64>> = Vec::with_capacity(BINS);
    let mut heights: Vec<Option<f64>> = Vec::with_capacity(BINS);
    for values in bins {
        if values.len() < MIN_RETURNS {
            levels.push(None);
            heights.push(None);
            continue;
        }
        let (mut v, mut z): (Vec<f64>, Vec<f64>) = values.into_iter().unzip();
        levels.push(Some(quantile(&mut v, 0.5)));
        heights.push(Some(quantile(&mut z, 0.5)));
    }
    let mut score = vec![0.; BINS];
    let mut counted = [false; 2];
    let mut all: Vec<f64> = levels.iter().flatten().copied().collect();
    if all.len() >= BINS / 2 {
        let (low, high) = (quantile(&mut all, LOW), quantile(&mut all, HIGH));
        if high - low >= CONTRAST {
            counted[0] = true;
            let (mid, half) = ((low + high) / 2., (high - low) / 2.);
            for (v, level) in score.iter_mut().zip(&levels) {
                if let Some(level) = level {
                    *v += W_LIDAR * ((mid - level) / half).clamp(-1., 1.);
                }
            }
        }
    }
    // Flatness over a metre either side.
    let half = (0.5 / ACROSS).round() as usize;
    for i in half..BINS - half {
        if let (Some(a), Some(b)) = (heights[i - half], heights[i + half]) {
            let slope = (b - a).abs() / (2. * half as f64 * ACROSS);
            score[i] -= W_FLAT * ((slope - FLAT) / (BANK - FLAT)).clamp(0., 1.);
        }
    }
    if let Some(photo) = photo {
        let steps = (ORTHO_ALONG / ORTHO_STEP).round() as i64;
        let raw: Vec<Option<f64>> = (0..BINS)
            .map(|i| {
                let x = bin_at(i);
                let shaded = canopy.is_some_and(|c| {
                    (-1..=1).any(|k| {
                        let q = at(x, f64::from(k));
                        c.at(q[0], q[1]) >= CANOPY
                    })
                });
                if shaded {
                    return None;
                }
                let colours: Vec<f64> = (-steps..=steps)
                    .filter_map(|k| {
                        let q = at(x, k as f64 * ORTHO_STEP);
                        photo.at(q[0], q[1]).map(asphalt)
                    })
                    .collect();
                (!colours.is_empty()).then(|| colours.iter().sum::<f64>() / colours.len() as f64)
            })
            .collect();
        let mut seen: Vec<f64> = raw.iter().flatten().copied().collect();
        if seen.len() >= BINS / 4 {
            let (low, high) = (quantile(&mut seen, LOW), quantile(&mut seen, HIGH));
            if high - low >= ORTHO_CONTRAST {
                counted[1] = true;
                let (mid, half) = ((low + high) / 2., (high - low) / 2.);
                for (v, r) in score.iter_mut().zip(&raw) {
                    if let Some(r) = r {
                        *v += W_ORTHO * ((r - mid) / half).clamp(-1., 1.);
                    }
                }
            }
        }
    }
    (score, counted)
}

/// What the fit used along the road: stations where the LiDAR, the photo and OSM counted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Used {
    pub stations: usize,
    pub lidar: usize,
    pub photo: usize,
    pub osm: usize,
    pub picc: usize,
    pub picc_pairs: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PiccCoverage {
    pub s: f64,
    pub crossings: usize,
    pub pairs: usize,
}

pub fn picc_coverage(line: &Line, picc: &RoadEdges) -> Vec<PiccCoverage> {
    let count = (line.length() / STATION).ceil() as usize;
    (0..=count)
        .map(|k| {
            let s = (k as f64 * STATION).min(line.length());
            let crossings = picc.crossings(line, s);
            PiccCoverage { s, crossings: crossings.len(), pairs: edge_pairs(&crossings).len() }
        })
        .collect()
}

/// The paved strip along `line` at every [`STATION`]: the path of edge pairs that best fits each station's
/// [`scores`] and `osm`'s centre line (samples at the same stations, if any).
#[cfg(test)]
pub fn strips(
    line: &Line,
    cloud: &Cloud,
    canopy: Option<&Canopy>,
    photo: Option<&Ortho>,
    osm: Option<&[Sample]>,
) -> (Vec<Strip>, Used) {
    strips_with_edges(line, cloud, canopy, photo, osm, None)
}

/// As [`strips`], with PICC road edges as a high-confidence boundary observation where the survey covers the road.
pub fn strips_with_edges(
    line: &Line,
    cloud: &Cloud,
    canopy: Option<&Canopy>,
    photo: Option<&Ortho>,
    osm: Option<&[Sample]>,
    picc: Option<&RoadEdges>,
) -> (Vec<Strip>, Used) {
    strips_with_mode(line, cloud, canopy, photo, osm, picc, false, &[])
}

/// As [`strips_with_edges`], the survey's edge pairs kept over the cloud; `lanes` the line's arcs along which the
/// road is an unpaved lane ([`LANE_WIDTH`]).
pub fn strips_picc_primary(
    line: &Line,
    cloud: &Cloud,
    canopy: Option<&Canopy>,
    photo: Option<&Ortho>,
    osm: Option<&[Sample]>,
    picc: &RoadEdges,
    lanes: &[(f64, f64)],
) -> (Vec<Strip>, Used) {
    strips_with_mode(line, cloud, canopy, photo, osm, Some(picc), true, lanes)
}

#[allow(clippy::too_many_arguments)]
fn strips_with_mode(
    line: &Line,
    cloud: &Cloud,
    canopy: Option<&Canopy>,
    photo: Option<&Ortho>,
    osm: Option<&[Sample]>,
    picc: Option<&RoadEdges>,
    picc_primary: bool,
    lanes: &[(f64, f64)],
) -> (Vec<Strip>, Used) {
    let length = line.length();
    let count = (length / STATION).ceil() as usize;
    let stations: Vec<f64> = (0..=count).map(|k| (k as f64 * STATION).min(length)).collect();
    let mut used = Used { stations: stations.len(), ..Used::default() };
    let sections: Vec<(Vec<f64>, [bool; 2])> =
        stations.iter().map(|&s| scores(line, s, cloud, canopy, photo)).collect();
    let pulls: Vec<Option<f64>> = stations
        .iter()
        .map(|&s| {
            osm.and_then(|o| {
                let i = o.partition_point(|q| q.s < s - 1e-6).min(o.len().saturating_sub(1));
                o.get(i).filter(|q| (q.s - s).abs() < STATION).and_then(|q| q.offset)
            })
        })
        .collect();
    let hits: Vec<Vec<f64>> = stations.iter().map(|&s| picc.map_or_else(Vec::new, |p| p.crossings(line, s))).collect();
    let pairs: Vec<Vec<(f64, f64)>> = hits.iter().map(|h| edge_pairs(h)).collect();
    for (((sec, pull), station_hits), edges) in sections.iter().zip(&pulls).zip(&hits).zip(&pairs) {
        used.lidar += usize::from(sec.1[0]);
        used.photo += usize::from(sec.1[1]);
        used.osm += usize::from(pull.is_some());
        used.picc += usize::from(!station_hits.is_empty());
        used.picc_pairs += usize::from(!edges.is_empty());
    }
    let lane: Vec<bool> = stations.iter().map(|s| lanes.iter().any(|l| (l.0..l.1).contains(s))).collect();
    let scores: Vec<Vec<f64>> = sections.iter().map(|s| s.0.clone()).collect();
    let path = best_path(&scores, &pulls, &hits, &pairs, picc_primary, &lane);
    let strips =
        stations.iter().zip(path).map(|(&s, (lo, hi))| Strip { s, edges: Some((edge_at(lo), edge_at(hi))) }).collect();
    (strips, used)
}

/// The survey's edges are looked for this far either side of the line on a main road, metres, and a main road is at most
/// [`MAIN_WIDEST`] wide.
const MAIN_REACH: f64 = 14.;
const MAIN_WIDEST: f64 = 14.;
/// A side with no edge for at most this many stations (a mouth, a drive) takes its neighbours'.
const MAIN_GAP: usize = 25;

/// `strips` with the stations on the `centred` arcs (where the road has a centre line: a main road) widened to the
/// survey's edges: the first one outside each fitted edge. The fit looks [`REACH`] m either side of the line and takes
/// no pair over [`WIDEST`], so a two-lane road with hard strips (11 m between the survey's edges, Theux 3515-3707) came
/// out one lane wide beside the line, its centre dashes down that lane's middle. Returns the stations widened.
pub fn mains_out(strips: &mut [crate::paved::Strip], centred: &[(f64, f64)], edges: &RoadEdges, line: &Line) -> usize {
    let on = |s: f64| centred.iter().any(|c| (c.0..c.1).contains(&s));
    let mut found: Vec<[Option<f64>; 2]> = strips
        .iter()
        .map(|st| match st.edges.filter(|_| on(st.s)) {
            Some((lo, hi)) => {
                let c = edges.crossings_within(line, st.s, MAIN_REACH);
                [c.iter().copied().rfind(|o| *o <= lo + 0.3), c.iter().copied().find(|o| *o >= hi - 0.3)]
            }
            None => [None, None],
        })
        .collect();
    for k in 0..2 {
        let known: Vec<usize> = (0..found.len()).filter(|&i| found[i][k].is_some()).collect();
        for w in known.windows(2).filter(|w| w[1] - w[0] > 1 && w[1] - w[0] <= MAIN_GAP) {
            let (a, b) = (found[w[0]][k].unwrap(), found[w[1]][k].unwrap());
            for i in w[0] + 1..w[1] {
                if on(strips[i].s) {
                    found[i][k] = Some(a + (b - a) * (i - w[0]) as f64 / (w[1] - w[0]) as f64);
                }
            }
        }
    }
    let mut widened = 0;
    for (st, f) in strips.iter_mut().zip(&found) {
        let Some((lo, hi)) = st.edges else { continue };
        let out = (f[0].unwrap_or(lo).min(lo), f[1].unwrap_or(hi).max(hi));
        if out != (lo, hi) && out.1 - out.0 <= MAIN_WIDEST {
            st.edges = Some(out);
            widened += 1;
        }
    }
    widened
}

/// The edge pairs `(lo, hi)` (edge indices, the strip covering bins `lo..hi`) over the stations that maximise the
/// stations' scores less the priors and the edges' moves.
fn best_path(
    scores: &[Vec<f64>],
    pulls: &[Option<f64>],
    hits: &[Vec<f64>],
    pairs: &[Vec<(f64, f64)>],
    picc_primary: bool,
    lane: &[bool],
) -> Vec<(usize, usize)> {
    let (narrow, wide) = ((NARROWEST / ACROSS).round() as usize, (WIDEST / ACROSS).round() as usize);
    let edges = BINS + 1;
    // States: (lo, width) flattened; invalid ones never reached.
    let widths = wide - narrow + 1;
    let index = |lo: usize, w: usize| lo * widths + (w - narrow);
    let states = edges * widths;
    let valid = |lo: usize, w: usize| lo + w < edges;
    let unary = |k: usize, lo: usize, w: usize| {
        let sum = &scores[k];
        let gain: f64 = sum[lo..lo + w].iter().sum();
        let (a, b) = (edge_at(lo), edge_at(lo + w));
        let (middle, width) = ((a + b) / 2., b - a);
        let wide = if lane[k] {
            ((width - LANE_WIDTH) / LANE_SIGMA).powi(2)
        } else {
            (WIDTH_WEIGHT * ((width - USUAL_WIDTH) / WIDTH_SIGMA).powi(2)).min(CAP)
        };
        let mut cost = wide + (LINE_WEIGHT * (middle / LINE_SIGMA).powi(2)).min(CAP);
        if let Some(o) = pulls[k] {
            cost += (OSM_WEIGHT * ((middle - o) / OSM_SIGMA).powi(2)).min(CAP);
        }
        let survey = if pairs[k].is_empty() {
            hits[k]
                .iter()
                .map(|&edge| {
                    let miss = (a - edge).abs().min((b - edge).abs());
                    (PICC_WEIGHT * (miss / PICC_SIGMA).powi(2)).min(CAP)
                })
                .min_by(f64::total_cmp)
                .unwrap_or(0.)
        } else {
            let weight = if picc_primary { PICC_PRIMARY_WEIGHT } else { PICC_WEIGHT };
            pairs[k]
                .iter()
                .map(|&(edge_lo, edge_hi)| {
                    let miss = (a - edge_lo).powi(2) + (b - edge_hi).powi(2);
                    let cost = weight * miss / PICC_SIGMA.powi(2);
                    if picc_primary {
                        cost
                    } else {
                        cost.min(CAP)
                    }
                })
                .min_by(f64::total_cmp)
                .unwrap_or(0.)
        };
        gain - cost - survey
    };
    let n = scores.len();
    let mut value = vec![f64::NEG_INFINITY; states];
    for lo in 0..edges {
        for w in narrow..=wide {
            if valid(lo, w) {
                value[index(lo, w)] = unary(0, lo, w);
            }
        }
    }
    let mut back: Vec<Vec<u32>> = Vec::with_capacity(n);
    back.push(vec![u32::MAX; states]);
    for k in 1..n {
        let mut next = vec![f64::NEG_INFINITY; states];
        let mut from = vec![u32::MAX; states];
        for lo in 0..edges {
            for w in narrow..=wide {
                if !valid(lo, w) {
                    continue;
                }
                let hi = lo + w;
                let mut best = (f64::NEG_INFINITY, u32::MAX);
                for dlo in -STEP..=STEP {
                    let plo = lo as i64 + dlo;
                    if plo < 0 {
                        continue;
                    }
                    for dhi in -STEP..=STEP {
                        let phi = hi as i64 + dhi;
                        let pw = phi - plo;
                        if pw < narrow as i64 || pw > wide as i64 || phi >= edges as i64 {
                            continue;
                        }
                        let i = index(plo as usize, pw as usize);
                        let v = value[i] - MOVE * (dlo * dlo + dhi * dhi) as f64;
                        if v > best.0 {
                            best = (v, i as u32);
                        }
                    }
                }
                if best.1 != u32::MAX {
                    let i = index(lo, w);
                    next[i] = best.0 + unary(k, lo, w);
                    from[i] = best.1;
                }
            }
        }
        value = next;
        back.push(from);
    }
    let mut at = (0..states).max_by(|&a, &b| value[a].total_cmp(&value[b])).unwrap_or(0);
    let mut path = vec![(0, 0); n];
    for k in (0..n).rev() {
        let (lo, w) = (at / widths, at % widths + narrow);
        path[k] = (lo, lo + w);
        if k > 0 {
            at = back[k][at] as usize;
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surveyed_lane_of_2_2_m_is_a_pair_and_2_1_m_is_not() {
        assert_eq!(edge_pairs(&[-1.1, 1.1]), vec![(-1.1, 1.1)]);
        assert!(edge_pairs(&[-1.05, 1.05]).is_empty());
        assert_eq!((NARROWEST, LANE_WIDTH), (2.2, 2.6));
    }

    #[test]
    fn a_line_far_off_the_surveyed_road_moves_onto_it_and_a_near_one_stays() {
        let route = Line::new((0..=700).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.; 701]);
        // The road's middle: on the line, 11 m to its left from 300 to 400 m (ramping over 100 m either side), 3 m to its
        // right about 600 m; edges 3.4 m either side, and a side road's pair 12 m to the right at 100-140 m.
        let middle = |x: f64| {
            11. * ((x - 200.) / 100.).clamp(0., 1.) * ((500. - x) / 100.).clamp(0., 1.)
                - 3. * (1. - (x - 600.).abs() / 40.).max(0.)
        };
        let edge = |side: f64| (0..=700).map(|i| [f64::from(i), middle(f64::from(i)) + side * 3.4]).collect::<Vec<_>>();
        let side_road = |y: f64| vec![[100., y], [140., y]];
        let edges = RoadEdges::new(&[edge(1.), edge(-1.), side_road(-10.), side_road(-14.)]);
        let none = RoadEdges::new(&[]);
        let (moved, stretches) = edges.onto_survey(&route, &none, &[]);
        assert_eq!(moved.points.len(), route.points.len());
        for (p, q) in route.points.iter().zip(&moved.points) {
            let off = q[1] - middle(p[0]);
            match p[0] {
                x if !(130. ..560.).contains(&x) => assert_eq!(p, q, "a stretch the fit reaches is the published line"),
                x if (320. ..=380.).contains(&x) => assert!(off.abs() < 0.6, "{x}: {off} m off the road's middle"),
                x => assert!(off.abs() < 5.5 && (q[0] - x).abs() < 0.5, "{x}: {off}"),
            }
        }
        assert_eq!(stretches.len(), 1);
        assert!(stretches[0].0 > 130. && stretches[0].1 < 560. && (stretches[0].2 - 11.).abs() < 0.5, "{stretches:?}");
        // No surveyed edges: the line as it is.
        assert_eq!(none.onto_survey(&route, &none, &[]).0.points, route.points);
    }

    #[test]
    fn a_line_beside_an_unpaved_lane_moves_onto_its_way_where_the_road_is_unpaved() {
        let route = Line::new((0..=700).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.; 701]);
        // The survey holds the road to 200 m, on the line; from there a lane's way runs 3 m to the right, and a path's
        // 4 m to the left from 500 m on, where the road is no longer unpaved.
        let edge = |y: f64| vec![[0., y], [200., y]];
        let survey = RoadEdges::new(&[edge(2.5), edge(-2.5)]);
        let lanes = RoadEdges::new(&[vec![[200., 0.], [240., -3.], [700., -3.]], vec![[500., 4.], [700., 4.]]]);
        let (moved, stretches) = survey.onto_survey(&route, &lanes, &[(200., 480.)]);
        for (p, q) in route.points.iter().zip(&moved.points) {
            match p[0] {
                x if !(120. ..570.).contains(&x) => assert_eq!(p, q, "{x}"),
                x if (280. ..=420.).contains(&x) => assert!((q[1] + 3.).abs() < 0.4, "{x}: {} m", q[1]),
                x => assert!((-3.3..0.1).contains(&q[1]), "{x}: {} m", q[1]),
            }
        }
        assert_eq!(stretches.len(), 1, "{stretches:?}");
        // Without the unpaved stretch the way is not followed.
        assert_eq!(survey.onto_survey(&route, &lanes, &[]).0.points, route.points);
    }

    fn straight() -> Line {
        Line::new((0..=240).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.; 241])
    }

    /// Returns every 0.2 m across and 0.5 m along a 240 m straight line along x: asphalt (850) where `paved(x, y)`,
    /// grass (1150) elsewhere, all flat.
    fn cloud(paved: impl Fn(f64, f64) -> bool) -> Cloud {
        let mut points = Vec::new();
        for i in 0..480 {
            for j in -50..=50 {
                let (e, n) = (f64::from(i) * 0.5, f64::from(j) * 0.2 + 0.01);
                points.push([e, n, if paved(e, n) { 850. } else { 1150. }, 100.]);
            }
        }
        Cloud::from_points(points)
    }

    fn edges(strips: &[Strip], s: f64) -> (f64, f64) {
        strips.iter().find(|t| (t.s - s).abs() < 1e-9).and_then(|t| t.edges).unwrap()
    }

    #[test]
    fn picc_coverage_counts_paired_survey_edges_at_each_station() {
        let surveyed = RoadEdges::new(&[vec![[0., -2.5], [240., -2.5]], vec![[0., 2.5], [240., 2.5]]]);
        let coverage = picc_coverage(&straight(), &surveyed);
        assert_eq!(coverage.len(), 121);
        assert!(coverage.iter().all(|sample| sample.crossings == 2 && sample.pairs == 1));
    }

    #[test]
    fn picc_primary_keeps_the_surveyed_edges_over_conflicting_lidar() {
        let surveyed = RoadEdges::new(&[vec![[0., -1.], [240., -1.]], vec![[0., 4.], [240., 4.]]]);
        let (strips, used) = strips_picc_primary(
            &straight(),
            &cloud(|_, n| (-2.5..=2.5).contains(&n)),
            None,
            None,
            None,
            &surveyed,
            &[],
        );
        assert!(used.picc_pairs > used.stations * 9 / 10);
        let (lo, hi) = edges(&strips, 120.);
        assert!((lo + 1.).abs() < 0.2 && (hi - 4.).abs() < 0.2, "{lo} {hi}");
    }

    #[test]
    fn an_unpaved_lane_keeps_its_width_where_the_cloud_reads_wider() {
        // No survey and no asphalt in the cloud (flat ground all over); the lane runs from 100 to 200 m.
        let none = RoadEdges::new(&[]);
        let (strips, _) =
            strips_picc_primary(&straight(), &cloud(|_, _| false), None, None, None, &none, &[(100., 200.)]);
        let (lo, hi) = edges(&strips, 40.);
        assert!(hi - lo > LANE_WIDTH + 1., "the road: {lo} {hi}");
        let (lo, hi) = edges(&strips, 150.);
        assert!((hi - lo - LANE_WIDTH).abs() < 0.3 && (lo + hi).abs() < 0.6, "the lane: {lo} {hi}");
    }

    #[test]
    fn the_strip_is_found_off_the_line() {
        let (strips, used) = strips(&straight(), &cloud(|_, n| (-0.5..=4.5).contains(&n)), None, None, None);
        assert!(used.lidar > used.stations * 9 / 10);
        for s in [10., 60., 110.] {
            let (lo, hi) = edges(&strips, s);
            assert!((lo + 0.5).abs() < 0.3 && (hi - 4.5).abs() < 0.3, "{lo} {hi} at {s}");
        }
    }

    #[test]
    fn a_short_yard_beside_the_road_is_not_taken_and_a_long_widening_is() {
        // A 5 m road about the line; a yard 4 m deeper on the right over 50-70 m; from 120 m on the road is 7 m wide.
        let paved = |e: f64, n: f64| {
            let right = if (50. ..70.).contains(&e) {
                -6.5
            } else if e >= 120. {
                -4.5
            } else {
                -2.5
            };
            (right..=2.5).contains(&n)
        };
        let (strips, _) = strips(&straight(), &cloud(paved), None, None, None);
        let (lo, _) = edges(&strips, 60.);
        assert!((lo + 2.5).abs() < 0.4, "the yard was taken: {lo}");
        let (lo, _) = edges(&strips, 180.);
        assert!((lo + 4.5).abs() < 0.4, "the widening was not: {lo}");
    }

    #[test]
    fn without_evidence_osm_places_the_strip() {
        let osm: Vec<Sample> = (0..=120)
            .map(|k| Sample { s: f64::from(k) * 2., at: [0., 0.], tangent: [1., 0.], way: Some(0), offset: Some(1.5) })
            .collect();
        let (strips, used) = strips(&straight(), &cloud(|_, _| false), None, None, Some(&osm));
        assert_eq!(used.lidar, 0);
        let (lo, hi) = edges(&strips, 60.);
        assert!(((lo + hi) / 2. - 1.5).abs() < 0.3 && ((hi - lo) - USUAL_WIDTH).abs() < 0.5, "{lo} {hi}");
    }

    #[test]
    fn grey_scores_over_green() {
        assert!(asphalt([120., 120., 118.]) > 0.8);
        assert!(asphalt([90., 130., 60.]) < -0.5);
        assert!(asphalt([40., 60., 30.]) < 0.);
    }
}
