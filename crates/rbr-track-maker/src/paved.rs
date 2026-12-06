//! The paved strip found in the point cloud: asphalt returns are darker than grass in the laser's intensity.
use crate::lidar;
use rbr_btb_writer::road::Line;
use std::collections::HashMap;

const CELL: f64 = 4.;
/// Cross-sections reach this far either side, binned every [`ACROSS`], metres.
pub const REACH: f64 = 8.;
pub const ACROSS: f64 = 0.25;

/// Returns are kept this far from a stage's line, metres: what its steps look at lies nearer (the sections reach
/// [`REACH`] from it, the road's line is fitted within that, a paved edge lies 5 m from the road's line at most and the
/// verge cut and the rock faces look 8 m past it).
pub const KEPT: f64 = 40.;

/// Ground returns (class 2) near a line: easting, northing, intensity, height, in 4 m cells.
pub struct Cloud {
    cells: HashMap<(i64, i64), Vec<[f64; 4]>>,
    area: [f64; 4],
}

/// The box `margin` about a line, `[e0, n0, e1, n1]`.
pub(crate) fn area(line: &Line, margin: f64) -> [f64; 4] {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &line.points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k] - margin);
            hi[k] = hi[k].max(p[k] + margin);
        }
    }
    [lo[0], lo[1], hi[0], hi[1]]
}

/// The corridor [`KEPT`] about a line.
pub(crate) fn kept(line: &Line) -> lidar::Near {
    lidar::Near::new(&[line.points.iter().map(|p| [p[0], p[1]]).collect()], KEPT)
}

impl Cloud {
    /// The returns in the box `margin` about `line`, [`KEPT`] from it.
    pub fn load(tiles: &[std::path::PathBuf], line: &Line, margin: f64) -> Result<Cloud, String> {
        Cloud::within(tiles, area(line, margin), &kept(line))
    }

    /// The returns of `near` in the box `area`.
    pub fn within(tiles: &[std::path::PathBuf], area: [f64; 4], near: &lidar::Near) -> Result<Cloud, String> {
        let mut cloud = Cloud::over(area);
        for p in lidar::read_near(tiles, area, near, |p| p.class == lidar::GROUND)?.iter().flatten() {
            cloud.add([p.e, p.n, f64::from(p.intensity), f64::from(p.z)]);
        }
        Ok(cloud)
    }

    /// The box its returns were read in.
    pub fn area(&self) -> [f64; 4] {
        self.area
    }

    pub(crate) fn empty() -> Cloud {
        Cloud::over([0.; 4])
    }

    pub(crate) fn over(area: [f64; 4]) -> Cloud {
        Cloud { cells: HashMap::new(), area }
    }

    pub(crate) fn add(&mut self, p: [f64; 4]) {
        self.cells.entry(((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64)).or_default().push(p);
    }

    #[cfg(test)]
    pub(crate) fn from_points(points: impl IntoIterator<Item = [f64; 4]>) -> Cloud {
        let mut cloud = Cloud::empty();
        for p in points {
            cloud.add(p);
        }
        cloud
    }

    /// Every return, as `[easting, northing, intensity, height]`.
    pub fn each(&self) -> impl Iterator<Item = &[f64; 4]> {
        self.cells.values().flatten()
    }

    /// The returns within `along` of `s` on `line` and `REACH` across it, as (offset left of travel, intensity).
    pub fn section(&self, line: &Line, s: f64, along: f64) -> Vec<(f64, f64)> {
        self.section_with(line, s, along, |x, q| (x, q[2]))
    }

    /// [`Cloud::section`] with each return's height: (offset left of travel, intensity, height).
    pub fn section_z(&self, line: &Line, s: f64, along: f64) -> Vec<(f64, f64, f64)> {
        self.section_with(line, s, along, |x, q| (x, q[2], q[3]))
    }

    fn section_with<T>(&self, line: &Line, s: f64, along: f64, mut map: impl FnMut(f64, &[f64; 4]) -> T) -> Vec<T> {
        let (p, t) = line.sample(s);
        let l = t[0].hypot(t[1]).max(1e-9);
        let (d, n) = ([t[0] / l, t[1] / l], [-t[1] / l, t[0] / l]);
        let r = along.hypot(REACH);
        let mut out = Vec::new();
        for i in ((p[0] - r) / CELL).floor() as i64..=((p[0] + r) / CELL).floor() as i64 {
            for j in ((p[1] - r) / CELL).floor() as i64..=((p[1] + r) / CELL).floor() as i64 {
                for q in self.cells.get(&(i, j)).into_iter().flatten() {
                    let v = [q[0] - p[0], q[1] - p[1]];
                    let (a, x) = (v[0] * d[0] + v[1] * d[1], v[0] * n[0] + v[1] * n[1]);
                    if a.abs() <= along && x.abs() <= REACH {
                        out.push(map(x, q));
                    }
                }
            }
        }
        out
    }
}

use crate::profile::{smoothed, STATION};
/// A section pools the returns this far along either side of its station, metres.
const ALONG: f64 = 3.;
/// Each bin takes the returns within this far either side of its centre, metres.
const BIN: f64 = 0.375;
const MIN_RETURNS: usize = 3;
/// The strip needs this much intensity contrast against the verge, in the laser's units (asphalt about 800-950, grass
/// 1100-1250 at Chevron; both move a few hundred between flights).
const CONTRAST: f64 = 180.;
/// The asphalt level is this quantile of the bins within [`CORE`] of the line; the verge's the [`VERGE`] quantile of all.
const CORE: f64 = 2.5;
const ASPHALT: f64 = 0.25;
const VERGE: f64 = 0.85;
/// The strip is narrower than this at least and may skip this many missing or bright bins.
const NARROWEST: f64 = 1.5;
const GAP: usize = 2;
/// The strip is no wider than this, metres.
const WIDEST: f64 = 9.;

/// The paved strip at a station: its edges' offsets from the line (left of travel positive), if found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub s: f64,
    pub edges: Option<(f64, f64)>,
}

fn quantile(values: &mut [f64], q: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    values[((values.len() - 1) as f64 * q).round() as usize]
}

/// The paved strip of one cross-section of `(offset, intensity)` returns: the run of bins darker than half way between
/// the asphalt's level (near the line) and the verge's, nearest the line.
pub fn strip(section: &[(f64, f64)]) -> Option<(f64, f64)> {
    let count = (2. * REACH / ACROSS).round() as usize + 1;
    let at = |i: usize| -REACH + i as f64 * ACROSS;
    let level: Vec<Option<f64>> = (0..count)
        .map(|i| {
            let mut v: Vec<f64> = section.iter().filter(|p| (p.0 - at(i)).abs() <= BIN).map(|p| p.1).collect();
            (v.len() >= MIN_RETURNS).then(|| quantile(&mut v, 0.5))
        })
        .collect();
    let mut core: Vec<f64> = (0..count).filter(|&i| at(i).abs() <= CORE).filter_map(|i| level[i]).collect();
    let mut all: Vec<f64> = level.iter().flatten().copied().collect();
    if core.len() < 4 || all.len() < count / 2 {
        return None;
    }
    let (asphalt, verge) = (quantile(&mut core, ASPHALT), quantile(&mut all, VERGE));
    if verge - asphalt < CONTRAST {
        return None;
    }
    let threshold = (asphalt + verge) / 2.;
    // Runs of dark bins, bridging up to GAP bins that are bright; a run must hold a bin with returns.
    let mut best: Option<(f64, f64, f64)> = None;
    let mut i = 0;
    while i < count {
        if level[i].is_none_or(|v| v >= threshold) {
            i += 1;
            continue;
        }
        let (mut j, mut gap) = (i, 0);
        let mut last = i;
        while j + 1 < count && gap <= GAP {
            j += 1;
            if level[j].is_some_and(|v| v < threshold) {
                last = j;
                gap = 0;
            } else {
                gap += 1;
            }
        }
        let (lo, hi) = (at(i) - ACROSS / 2., at(last) + ACROSS / 2.);
        let width = hi - lo;
        if width >= NARROWEST {
            let distance = if (lo..=hi).contains(&0.) { 0. } else { lo.abs().min(hi.abs()) };
            if best.is_none_or(|b| distance < b.0) {
                best = Some((distance, lo, hi));
            }
        }
        i = last + 1;
    }
    best.filter(|b| b.2 - b.1 <= WIDEST).map(|b| (b.1, b.2))
}

/// The paved strip along `line` at every [`STATION`], from the ground returns of `cloud`.
pub fn along(cloud: &Cloud, line: &Line) -> Vec<Strip> {
    let length = line.length();
    let count = (length / STATION).ceil() as usize;
    (0..=count)
        .map(|k| {
            let s = (k as f64 * STATION).min(length);
            Strip { s, edges: strip(&cloud.section(line, s, ALONG)) }
        })
        .collect()
}

/// The road's width and its middle's offset from the line are smoothed apart, each by a running median over this many
/// stations and then a Gaussian of this sigma, metres: the width over tens of metres (the lane's edges run as smooth
/// curves, not station to station), the middle (the line off the road's middle) a little shorter. Real changes (a mouth,
/// a step of a lane) pass as the same ramps over the sigma.
const MEDIAN_WIDTH: usize = 31;
const SIGMA_WIDTH: f64 = 15.;
const MEDIAN_MIDDLE: usize = 21;
const SIGMA_MIDDLE: f64 = 8.;
/// The driveline's wheel tracks (0.75 m either side) stay on the road: it reaches this far each side of the line, and
/// is at least [`NARROWEST_ROAD`] wide, so a car (1.8 m) always fits. At 2.8 the floor raised a third of Theux's
/// stations; Street View looking down puts Theux's farm lanes at 2.0-2.1 m (s1300, s1875, s8475) and the photo 2.0 m at s9300-9350 (/tmp/spa26/width, 5 Dec).
const WHEELS: f64 = 1.;
pub const NARROWEST_ROAD: f64 = 2.4;

/// The road's two edges at each station (offsets right and left of the line, negative then positive), smoothed along
/// the road; where none were found the edges' medians over the whole stretch.
pub fn extents(strips: &[Strip]) -> [Vec<f64>; 2] {
    extents_with_line_clearance(strips, true)
}

/// The smoothed measured edges without widening them to include the route line.
pub fn extents_fitted(strips: &[Strip]) -> [Vec<f64>; 2] {
    extents_with_line_clearance(strips, false)
}

fn extents_with_line_clearance(strips: &[Strip], include_line: bool) -> [Vec<f64>; 2] {
    let trimmed = trim_bulges(strips);
    let series = |f: &dyn Fn(f64, f64) -> f64, median: usize, sigma: f64, default: f64| {
        let found: Vec<Option<f64>> = trimmed.iter().map(|e| e[0].zip(e[1]).map(|(r, l)| f(r, l))).collect();
        let mut known: Vec<f64> = found.iter().flatten().copied().collect();
        let fallback = if known.is_empty() { default } else { quantile(&mut known, 0.5) };
        smoothed(&found, fallback, median, sigma)
    };
    let width = series(&|r, l| l - r, MEDIAN_WIDTH, SIGMA_WIDTH, 4.5);
    let middle = series(&|r, l| (l + r) / 2., MEDIAN_MIDDLE, SIGMA_MIDDLE, 0.);
    let (mut right, mut left): (Vec<f64>, Vec<f64>) =
        width.iter().zip(&middle).map(|(w, m)| (m - w / 2., m + w / 2.)).unzip();
    for (lo, hi) in right.iter_mut().zip(&mut left) {
        if include_line {
            (*lo, *hi) = (lo.min(-WHEELS), hi.max(WHEELS));
        }
        let grow = ((NARROWEST_ROAD - (*hi - *lo)) / 2.).max(0.);
        (*lo, *hi) = (*lo - grow, *hi + grow);
    }
    [right, left]
}

/// On a lane PICC's edge pair is an outer bound of the asphalt: it takes in gutter strips, gravel and concrete
/// shoulders. The paved strip there is the pair less this much, metres (half off each edge). Road check of 6 Dec at its
/// lane stations (/tmp/spa26/lanes/tables.md): PICC is 0.48 m wider than Street View looking down (61 Chevron, 10 Theux)
/// and 0.06-0.16 m wider than the photo (103); margins 0-0.5 m by 0.05, 0.10-0.15 put the most stations within 0.2 m of
/// the footage (48 -> 67 of 141) and none 0.3 m further off, from 0.3 m on 7-34 stations went that much further off.
/// The LiDAR's intensity edge in place of the margin where it is found (the inner of it and the pair) did worse
/// (50 of 141, 9 further off).
pub const LANE_MARGIN: f64 = 0.15;
/// A station is on a lane where the road look has no centre line there and its pair is narrower than this, metres:
/// the village lanes with gutters (Chevron s2425-3375, PICC 4.7-5.8 m) are lanes; at 4.5 m the rule took 4 fewer
/// stations within 0.2 m of the footage.
pub const LANE_WIDEST: f64 = 6.;

/// `strips` (the survey's pairs, as arcs of the line) with each lane station's edges moved in by half of
/// [`LANE_MARGIN`]: stations off the `centred` arcs (where the road has a centre line) narrower than [`LANE_WIDEST`].
/// With no centre line at all (a look not yet read for paint: Wanne, Spa) no road is known to be a lane: unchanged.
pub fn lanes_inside(strips: &[Strip], centred: &[(f64, f64)]) -> Vec<Strip> {
    if centred.is_empty() {
        return strips.to_vec();
    }
    let half = LANE_MARGIN / 2.;
    strips
        .iter()
        .map(|st| {
            let lane = !centred.iter().any(|c| (c.0..c.1).contains(&st.s));
            let edges =
                st.edges.map(|(lo, hi)| if lane && hi - lo < LANE_WIDEST { (lo + half, hi - half) } else { (lo, hi) });
            Strip { s: st.s, edges }
        })
        .collect()
}

/// A hand width eases in from the fit's over this many metres beyond each end of its stretch.
pub const EASE: f64 = 10.;

/// `extents` with the hand `widths` (`(from, to, width)` as arcs of the line, a later entry over an earlier one) taken
/// about each station's middle: the width in full over the stretch, eased in over [`EASE`] beyond its ends. No floor or
/// cap applies (the look's entries are clamped to 1.8-12 m as read); the middle stays the fit's. A hand width is the
/// asphalt's: `gutters(s)` (the strips' widths at arc `s`, both sides) is added, since the gutters lie inside the paved
/// edge. Street View looking down measures the asphalt between the pale strips (Chevron s2800, s3300), so an entry of
/// 4.6 drew 4.0 m of asphalt there.
pub fn hand_widths(extents: [Vec<f64>; 2], widths: &[(f64, f64, f64)], gutters: &dyn Fn(f64) -> f64) -> [Vec<f64>; 2] {
    let [mut right, mut left] = extents;
    for (k, (lo, hi)) in right.iter_mut().zip(left.iter_mut()).enumerate() {
        let s = k as f64 * STATION;
        let inset = gutters(s);
        for &(a, b, w) in widths {
            let w = w + inset;
            let off = (a - s).max(s - b).max(0.);
            let t = (1. - off / EASE).clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            let (middle, width) = ((*lo + *hi) / 2., *hi - *lo);
            let width = width + (w - width) * t;
            (*lo, *hi) = (middle - width / 2., middle + width / 2.);
        }
    }
    [right, left]
}

/// A station's strip may be this much wider (m) than the running median of the widths about it ([`BULGE_REACH`]
/// stations each side) before the edge that strayed takes its own running median: the strip then took a shoulder, a
/// drive or a landing for asphalt over a few tens of metres (Chevron km 3.0: 7.5 m for 70 m on a 4.2 m lane), which
/// the short median of [`extents`] keeps.
const BULGE: f64 = 1.;
const BULGE_REACH: usize = 50;

/// The strips' edges `[right, left]`; where a station's width bulges past the running median by more than [`BULGE`],
/// the edge farther from its own running median takes that median. A running median keeps real changes of width (a
/// step stays a step), and the two edges moving together (the line off the road's middle) are no bulge.
fn trim_bulges(strips: &[Strip]) -> Vec<[Option<f64>; 2]> {
    let median_about = |values: &[Option<f64>], i: usize| {
        let mut w: Vec<f64> = values[i.saturating_sub(BULGE_REACH)..=(i + BULGE_REACH).min(values.len() - 1)]
            .iter()
            .flatten()
            .copied()
            .collect();
        (!w.is_empty()).then(|| quantile(&mut w, 0.5))
    };
    let edge = |k: usize| strips.iter().map(|s| s.edges.map(|e| [e.0, e.1][k])).collect::<Vec<_>>();
    let (right, left) = (edge(0), edge(1));
    let width: Vec<Option<f64>> = strips.iter().map(|s| s.edges.map(|(lo, hi)| hi - lo)).collect();
    (0..strips.len())
        .map(|i| {
            let mut e = [right[i], left[i]];
            if let (Some(w), Some(usual)) = (width[i], median_about(&width, i)) {
                if w - usual > BULGE {
                    let about = [median_about(&right, i), median_about(&left, i)];
                    let off = |k: usize| e[k].zip(about[k]).map_or(0., |(v, m)| (v - m).abs());
                    let stray = usize::from(off(1) > off(0));
                    e[stray] = about[stray];
                }
            }
            e
        })
        .collect()
}

/// The root mean square of both edges' second differences over the stations (m): how much the edge lines wobble.
pub fn wobble(extents: &[Vec<f64>; 2]) -> f64 {
    let d: Vec<f64> = extents.iter().flat_map(|e| e.windows(3).map(|w| w[0] - 2. * w[1] + w[2])).collect();
    (d.iter().map(|v| v * v).sum::<f64>() / d.len().max(1) as f64).sqrt()
}

/// `extents` (one per station) at each of the line's points, by arc length.
pub fn at_points(line: &Line, extents: &[Vec<f64>; 2]) -> [Vec<f64>; 2] {
    let at = |s: f64, k: usize| {
        let x = (s / STATION).clamp(0., (extents[k].len() - 1) as f64);
        let (i, f) = (x.floor() as usize, x.fract());
        extents[k][i] * (1. - f) + extents[k][(i + 1).min(extents[k].len() - 1)] * f
    };
    [0, 1].map(|k| line.at.iter().map(|&s| at(s, k)).collect())
}

/// A CSV of the strips, `s,x,y,tx,ty,right,left` (offsets blank where none), for overlays on the imagery.
pub fn dump(line: &Line, strips: &[Strip], out: &std::path::Path) -> Result<(), String> {
    let mut text = String::new();
    for st in strips {
        let (p, t) = line.sample(st.s);
        let (l, r) = st.edges.unzip();
        let cell = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:.3}"));
        text.push_str(&format!(
            "{:.0},{:.2},{:.2},{:.4},{:.4},{},{}\n",
            st.s,
            p[0],
            p[1],
            t[0],
            t[1],
            cell(l),
            cell(r)
        ));
    }
    std::fs::write(out, text).map_err(|e| format!("{}: {e}", out.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns every 0.2 m across and 0.5 m along a 100 m straight line along x: asphalt (intensity 850) from `lo` to
    /// `hi`, grass (1150) elsewhere.
    fn cloud(lo: f64, hi: f64) -> Cloud {
        let mut cells: HashMap<(i64, i64), Vec<[f64; 4]>> = HashMap::new();
        for i in 0..200 {
            for j in -50..=50 {
                let (e, n) = (f64::from(i) * 0.5, f64::from(j) * 0.2 + 0.01);
                let intensity = if (lo..=hi).contains(&n) { 850. } else { 1150. };
                cells
                    .entry(((e / CELL).floor() as i64, (n / CELL).floor() as i64))
                    .or_default()
                    .push([e, n, intensity, 0.]);
            }
        }
        Cloud { cells, area: [0.; 4] }
    }

    fn straight() -> Line {
        Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.; 101])
    }

    #[test]
    fn the_strip_is_the_dark_run_about_the_line_with_its_offset() {
        let strips = along(&cloud(-1., 3.), &straight());
        for s in strips.iter().filter(|s| (10. ..=90.).contains(&s.s)) {
            let (lo, hi) = s.edges.expect("found");
            assert!((lo + 1.).abs() < 0.4 && (hi - 3.).abs() < 0.4, "{lo} {hi} at {}", s.s);
        }
    }

    #[test]
    fn no_contrast_finds_no_strip_and_extents_hold_a_car() {
        let strips = along(&cloud(100., 101.), &straight());
        assert!(strips.iter().all(|s| s.edges.is_none()));
        let [lo, hi] = extents(&strips);
        assert!(lo.iter().zip(&hi).all(|(l, h)| h - l >= NARROWEST_ROAD && *l <= -WHEELS && *h >= WHEELS));
    }

    #[test]
    fn a_2_4_m_lane_keeps_its_width_and_a_2_m_one_is_raised_to_it() {
        let lane =
            |half: f64| (0..50).map(|k| Strip { s: f64::from(k) * 2., edges: Some((-half, half)) }).collect::<Vec<_>>();
        let [lo, hi] = extents_fitted(&lane(1.2));
        assert!(lo.iter().zip(&hi).all(|(l, h)| (h - l - 2.4).abs() < 1e-9));
        let [lo, hi] = extents_fitted(&lane(1.));
        assert!(lo.iter().zip(&hi).all(|(l, h)| (h - l - 2.4).abs() < 1e-9 && (l + h).abs() < 1e-9));
    }

    #[test]
    fn a_hand_width_is_taken_about_the_middle_and_eased_at_its_ends() {
        // 5 m about a middle 0.5 m left of the line; 3 m by hand over 100-200 m, then 2 m (under the floor) over 300-310 m.
        let strips: Vec<Strip> = (0..250).map(|k| Strip { s: f64::from(k) * 2., edges: Some((-2., 3.)) }).collect();
        let [lo, hi] = hand_widths(extents_fitted(&strips), &[(100., 200., 3.), (300., 310., 2.)], &|_| 0.);
        let at = |s: f64| (lo[(s / 2.) as usize], hi[(s / 2.) as usize]);
        let width = |s: f64| at(s).1 - at(s).0;
        for s in [100., 150., 200.] {
            assert!((width(s) - 3.).abs() < 1e-9 && (at(s).0 + at(s).1 - 1.).abs() < 1e-9, "{s}: {:?}", at(s));
        }
        assert!((width(305.) - 2.).abs() < 1e-9);
        assert!((width(50.) - 5.).abs() < 1e-9 && (width(250.) - 5.).abs() < 1e-9);
        // Eased over the 10 m before it: none at 10 m out, 0.648 of the change at 4 m (a smoothstep), narrowing all along.
        assert!((width(90.) - 5.).abs() < 1e-9 && (width(96.) - (5. - 2. * 0.648)).abs() < 1e-9);
        assert!((90..100).step_by(2).all(|s| width(f64::from(s + 2)) < width(f64::from(s))));
    }

    #[test]
    fn a_narrow_strip_is_widened_to_fit_a_car_and_the_wheel_tracks() {
        let strips: Vec<Strip> = (0..50).map(|k| Strip { s: f64::from(k) * 2., edges: Some((0.2, 1.5)) }).collect();
        let [lo, hi] = extents(&strips);
        assert!(lo.iter().zip(&hi).all(|(l, h)| *l <= -WHEELS + 1e-9 && *h >= 1.5 - 1e-9 && h - l >= NARROWEST_ROAD));
    }

    #[test]
    fn a_bulge_of_some_tens_of_metres_is_trimmed_and_a_step_or_a_drift_kept() {
        // 4 m about the line; a 70 m bulge to 7.5 m on the left at 200-270 m; from 400 m 6 m wide; from 600 m both
        // edges 2 m to the left (the line off the road's middle).
        let strips: Vec<Strip> = (0..400)
            .map(|k| {
                let s = f64::from(k) * 2.;
                let edges = match s {
                    s if (200.0..270.0).contains(&s) => (-2., 5.5),
                    s if s < 400. => (-2., 2.),
                    s if s < 600. => (-3., 3.),
                    _ => (-1., 5.),
                };
                Strip { s, edges: Some(edges) }
            })
            .collect();
        let [lo, hi] = extents(&strips);
        let at = |s: f64| ((s / 2.) as usize, lo[(s / 2.) as usize], hi[(s / 2.) as usize]);
        let (_, l, h) = at(236.);
        assert!((l + 2.).abs() < 1e-6 && (h - 2.).abs() < 1e-6, "{l} {h}");
        let (_, l, h) = at(500.);
        assert!((l + 3.).abs() < 1e-6 && (h - 3.).abs() < 1e-6, "{l} {h}");
        let (_, l, h) = at(700.);
        assert!((l + 1.).abs() < 1e-6 && (h - 5.).abs() < 1e-6, "{l} {h}");
    }
    #[test]
    fn a_hand_width_over_gutters_is_the_asphalt_between_them() {
        // 0.3 m strips each side over 100-200 m: the paved width is the entry and the strips.
        let strips: Vec<Strip> = (0..150).map(|k| Strip { s: f64::from(k) * 2., edges: Some((-2.5, 2.5)) }).collect();
        let gutters = |s: f64| if (100. ..=200.).contains(&s) { 0.6 } else { 0. };
        let [lo, hi] = hand_widths(extents_fitted(&strips), &[(100., 200., 4.)], &gutters);
        assert!((hi[75] - lo[75] - 4.6).abs() < 1e-9 && (hi[25] - lo[25] - 5.).abs() < 1e-9);
    }

    #[test]
    fn a_lane_without_a_centre_line_is_its_pair_less_the_margin_and_a_centred_or_wide_road_is_not() {
        let strip = |s: f64, half: f64| Strip { s, edges: Some((-half, half)) };
        let strips = vec![strip(0., 2.), strip(2., 2.), strip(4., 3.5), Strip { s: 6., edges: None }];
        let out = lanes_inside(&strips, &[(1., 3.)]);
        assert_eq!(out[0].edges, Some((-2. + LANE_MARGIN / 2., 2. - LANE_MARGIN / 2.)));
        assert_eq!(out[1], strips[1], "a centre line");
        assert_eq!(out[2], strips[2], "7 m: no lane");
        assert_eq!(out[3], strips[3]);
        assert_eq!(lanes_inside(&strips, &[]), strips, "a look without centre lines");
    }
}
