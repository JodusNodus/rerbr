//! The road found in the terrain: a traced route runs a few metres off the road in places (on the bank of a cut or
//! the slope below a fill), and the band the re-mesher grows from it then stops at the first break. Across the line
//! every [`STATION`] the terrain is sampled; the road is the flat bench (cross-slope under [`FLAT`]) nearest the
//! offset tracked so far; its middle and width are smoothed along the road and the line moved onto it.

use crate::route;
use rbr_btb_writer::road::{project, Line};
use std::collections::HashMap;

/// Stations along the line, metres.
pub(crate) const STATION: f64 = 2.;
/// Cross-sections reach this far either side, sampled every [`ACROSS`], metres.
const REACH: f64 = 10.;
const ACROSS: f64 = 0.25;
/// Cross-slope measured over this baseline, metres.
const BASE: f64 = 1.;
/// Road: cross-slope at most this.
const FLAT: f64 = 0.12;
/// A bench is a road between these widths, metres.
const NARROWEST: f64 = 2.5;
const WIDEST: f64 = 9.;
/// The offset moves at most this far between stations when tracked, metres.
const TRACK: f64 = 1.5;
/// The road's middle lies at most this far from the traced line, metres (Chevron's route lies within 4.4 m of OSM's
/// roads). Without it the tracked offset drifts with a junction's flat ground and never comes back (8 m off for 160 m
/// at Chevron's 11.5 km hairpin).
const LEASH: f64 = 4.5;
/// Where no road is found, the tracked offset returns this far towards the line a station, and a gap's stations
/// further than [`HOLD`] from a found one take the fallback.
const RETURN: f64 = 0.5;
pub(crate) const HOLD: usize = 5;
/// Smoothing along the road: a running median over this many stations, then a Gaussian of this sigma, metres.
const MEDIAN: usize = 5;
const SIGMA: f64 = 6.;

/// The road at a station: its middle's offset from the line (to the left of travel) and its width, if found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub s: f64,
    pub offset: Option<f64>,
    pub width: Option<f64>,
}

/// The flat run of a cross-section `z` (heights every [`ACROSS`] from `-REACH`) that holds or lies nearest `prior`:
/// `(middle, width)` offsets in metres.
fn bench(z: &[Option<f64>], prior: f64) -> Option<(f64, f64)> {
    let half = (BASE / ACROSS / 2.).round() as usize;
    let at = |i: usize| -REACH + i as f64 * ACROSS;
    let flat: Vec<bool> = (0..z.len())
        .map(|i| match (i.checked_sub(half).and_then(|a| z[a]), z.get(i + half).copied().flatten()) {
            (Some(a), Some(b)) => ((b - a) / BASE).abs() <= FLAT,
            _ => false,
        })
        .collect();
    let mut best: Option<(f64, f64, f64)> = None;
    let mut i = 0;
    while i < flat.len() {
        if !flat[i] {
            i += 1;
            continue;
        }
        let j = (i..flat.len()).find(|&j| !flat[j]).unwrap_or(flat.len());
        let (lo, hi) = (at(i), at(j - 1));
        let width = hi - lo + ACROSS;
        if width >= NARROWEST {
            let distance = if (lo..=hi).contains(&prior) { 0. } else { (lo - prior).abs().min((hi - prior).abs()) };
            if best.is_none_or(|b| distance < b.0) {
                best = Some((distance, (lo + hi) / 2., width.min(WIDEST)));
            }
        }
        i = j;
    }
    // A run wider than a road (a field, a car park) keeps its part about the prior.
    best.map(
        |(_, middle, width)| {
            if width >= WIDEST && (middle - prior).abs() > WIDEST / 2. {
                (prior, WIDEST)
            } else {
                (middle, width)
            }
        },
    )
}

/// The road along `line` on `ground`: a station every [`STATION`], each tracked from the last one found.
pub fn stations(line: &Line, ground: &dyn Fn(f64, f64) -> Option<f64>) -> Vec<Station> {
    let length = line.length();
    let count = (length / STATION).ceil() as usize;
    let samples = (2. * REACH / ACROSS).round() as usize + 1;
    let mut prior = 0.;
    (0..=count)
        .map(|k| {
            let s = (k as f64 * STATION).min(length);
            let (p, _) = line.sample(s);
            let (a, b) = (line.sample((s - 2.5).max(0.)).0, line.sample((s + 2.5).min(length)).0);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0].hypot(d[1]).max(1e-9);
            let normal = [-d[1] / l, d[0] / l];
            let z: Vec<Option<f64>> = (0..samples)
                .map(|i| {
                    let t = -REACH + i as f64 * ACROSS;
                    ground(p[0] + normal[0] * t, p[1] + normal[1] * t)
                })
                .collect();
            match bench(&z, prior).filter(|(middle, _)| (middle - prior).abs() <= TRACK * 3. && middle.abs() <= LEASH) {
                Some((middle, width)) => {
                    prior = prior + (middle - prior).clamp(-TRACK, TRACK);
                    Station { s, offset: Some(middle), width: Some(width) }
                }
                None => {
                    prior -= prior.clamp(-RETURN, RETURN);
                    Station { s, offset: None, width: None }
                }
            }
        })
        .collect()
}

/// A station value smoothed along the road: missing ones filled from their neighbours (the fallback past [`HOLD`]
/// from both), a running median, then a Gaussian.
pub(crate) fn smoothed(values: &[Option<f64>], fallback: f64, median: usize, sigma: f64) -> Vec<f64> {
    let n = values.len();
    let known: Vec<usize> = (0..n).filter(|&i| values[i].is_some()).collect();
    if known.is_empty() {
        return vec![fallback; n];
    }
    let filled: Vec<f64> = (0..n)
        .map(|i| {
            values[i].unwrap_or_else(|| {
                let k = known.partition_point(|&j| j < i);
                let (before, after) = (k.checked_sub(1).map(|k| known[k]), known.get(k).copied());
                match (before, after) {
                    _ if before.is_none_or(|a| i - a > HOLD) && after.is_none_or(|b| b - i > HOLD) => fallback,
                    (Some(a), Some(b)) if b - a <= 2 * HOLD + 1 => {
                        let f = (i - a) as f64 / (b - a) as f64;
                        values[a].unwrap() * (1. - f) + values[b].unwrap() * f
                    }
                    (Some(a), _) if i - a <= HOLD => values[a].unwrap(),
                    (_, Some(b)) => values[b].unwrap(),
                    _ => fallback,
                }
            })
        })
        .collect();
    let r = median / 2;
    let median: Vec<f64> = (0..n)
        .map(|i| {
            let mut w: Vec<f64> = filled[i.saturating_sub(r)..=(i + r).min(n - 1)].to_vec();
            w.sort_by(f64::total_cmp);
            w[w.len() / 2]
        })
        .collect();
    let span = (3. * sigma / STATION).ceil() as usize;
    (0..n)
        .map(|i| {
            let (mut sw, mut sv) = (0., 0.);
            let lo = i.saturating_sub(span);
            for (m, v) in median.iter().enumerate().take((i + span).min(n - 1) + 1).skip(lo) {
                let x = (m as f64 - i as f64) * STATION;
                let g = (-0.5 * (x / sigma).powi(2)).exp();
                sw += g;
                sv += g * v;
            }
            sv / sw
        })
        .collect()
}

/// The inside of a bend keeps the moved line within this share of the bend's radius (further, the points would pass
/// the bend's centre and the line fold back on itself: a 178° turn at Chevron's 1.7 km).
const INSIDE: f64 = 0.75;
/// No bend of the fitted line is tighter than this radius, metres (a junction's corner or a hairpin's apex traced as a
/// corner of 1-2 m radius is rounded to what a car turns).
pub(crate) const TIGHTEST: f64 = 5.;
/// ...but no point of it moves further than this from the fitted line, metres: the drawn road and the collision band follow
/// the line, and rounding a junction's mouth further cut 4-7 m through the trees.
pub(crate) const KEEP: f64 = 2.;
/// The bend's radius is taken from the heading change over this far either side, metres.
const BEND: f64 = 4.;

/// `line` moved onto the road the stations found, with its measured width (`fallback` where none was found), and the
/// share of stations that found it. The moved line is cleaned of any reversal and lightly smoothed (`route`).
pub fn fit(line: &Line, ground: &dyn Fn(f64, f64) -> Option<f64>, fallback: f64) -> (Line, f64) {
    let found = stations(line, ground);
    let offsets = smoothed(&found.iter().map(|s| s.offset).collect::<Vec<_>>(), 0., MEDIAN, SIGMA);
    let widths = smoothed(&found.iter().map(|s| s.width).collect::<Vec<_>>(), fallback, MEDIAN, SIGMA);
    let share = found.iter().filter(|s| s.offset.is_some()).count() as f64 / found.len().max(1) as f64;
    let length = line.length();
    let heading = |s: f64| {
        let (a, b) = (line.sample((s - 1.).max(0.)).0, line.sample((s + 1.).min(length)).0);
        (b[1] - a[1]).atan2(b[0] - a[0])
    };
    let (mut points, mut width) = (Vec::with_capacity(found.len()), Vec::with_capacity(found.len()));
    for (k, station) in found.iter().enumerate() {
        let (p, _) = line.sample(station.s);
        let (a, b) = (line.sample((station.s - 2.5).max(0.)).0, line.sample((station.s + 2.5).min(length)).0);
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        // Signed curvature, positive turning left (towards the offsets' positive side).
        let (s0, s1) = ((station.s - BEND).max(0.), (station.s + BEND).min(length));
        let turn = (heading(s1) - heading(s0) + std::f64::consts::PI).rem_euclid(2. * std::f64::consts::PI)
            - std::f64::consts::PI;
        let curvature = turn / (s1 - s0).max(1e-9);
        let offset = if curvature > 1e-6 {
            offsets[k].min(INSIDE / curvature)
        } else if curvature < -1e-6 {
            offsets[k].max(-INSIDE / -curvature)
        } else {
            offsets[k]
        };
        points.push([p[0] - d[1] / l * offset, p[1] + d[0] / l * offset]);
        width.push(widths[k]);
    }
    let moved = Line::new(points.iter().map(|p| [p[0], p[1], 0.]).collect(), width);
    let plan = route::limit_curvature(&route::smooth(&route::clean(&points), 1., 1.), TIGHTEST, KEEP);
    let width = plan.iter().map(|p| moved.width_at(project(&moved, [p[0], p[1], 0.]).0)).collect();
    (Line::new(plan.iter().map(|p| [p[0], p[1], 0.]).collect(), width), share)
}

/// The road's cross-section is smoothed along the line with this Gaussian sigma, metres.
const LEVEL_SIGMA: f64 = 8.;
/// Samples along a strip, metres apart.
const LEVEL_STEP: f64 = 1.;
/// The smoothing holds to this far past the road's edge, then fades out over as far again, metres.
const FADE: f64 = 2.;
const BIN: f64 = 8.;
/// The road is straight across: its crossfall is the terrain's over this far either side of the line, metres (the
/// middle of the bench the line was fitted to).
const CORE: f64 = 1.;
/// How far the road may stand off that straight line, a metre from the line, out to the edge of a lane (`LANE` from
/// the line) and no further beyond it: the terrain's own shape (a crown, a dished lane, sagging edges) up to about half
/// of this, never more than it. Theux's narrow stations (to 3.2 m wide, the built width about the real lane's) stand a
/// median 5 cm a metre off the line, a tenth of them over 10; the wide ones (over 6.5 m) a median 27 cm, to 138.
const CROWN: f64 = 0.08;
const LANE: f64 = 1.5;
/// Past the road's edge the ground returns to the terrain's over this far, metres: the bank the road is cut into, or the
/// shoulder of its fill.
const BANK: f64 = 1.5;

/// The terrain's crossfall a lane keeps whole, the share it keeps of what is over that, and the most it is built at. A
/// lane on a hillside is cut into the bank and filled on the valley side, not laid on the slope: the LiDAR terrain
/// over the middle 2 m (the bank's foot and the fill's shoulder in it) read 7 % at Theux route 3955 m and to 14 % near it,
/// and the lane was built at that (the user, 8 Dec 2026: "road shouldn't be this angled, it should be a bit cut into the
/// right bank"). At (0.03, 0.3, 0.06) it stood at 4 to 6 % there and still read as tilted (the user, the same day), and
/// at (0.02, 0.15, 0.035) too (the user, 9 Dec): now a lane's ordinary camber at most.
const FALL: (f64, f64, f64) = (0.015, 0.1, 0.025);

/// The crossfall the road is built at where the terrain's is `fall` ([`FALL`]).
fn eased(fall: f64) -> f64 {
    let over = (fall.abs() - FALL.0).max(0.);
    fall.signum() * (fall.abs() - over + over * FALL.1).min(FALL.2)
}

/// How far from a point `level(line, ground)` reads `ground`, metres: the Gaussian's span along the line, and the
/// faded offset at both the point and the samples. Where two grounds agree within this of a point, their levelled
/// heights there are the same.
pub fn reach(line: &Line) -> f64 {
    let widest = line.width.iter().copied().fold(0., f64::max);
    (3. * LEVEL_SIGMA / LEVEL_STEP).round() * LEVEL_STEP + 2. * (widest / 2. + 2. * FADE)
}

/// `ground` with the road's cross-section smoothed along it. The terrain's cross-slope wobbles by a few millimetres a
/// metre along the road (the survey), and the re-mesher's band, a strip of quads between sections, folds each
/// twisted quad along its diagonal and undoes the fold at the next section: creases of 0.2° each undone by the next
/// (the wheel tracks' lag-1 correlation -0.45, about 40 creases a km over 1°). A point at offset `d` from the line
/// keeps the terrain's height on the line at its station and takes the Gaussian average, along the line, of the
/// terrain at `d` over that on the line: the long profile (crests, dips) is the terrain's, the cross-section its
/// own smoothed. Across its width the road is a straight line at the crossfall of its middle (`CORE`), the terrain's
/// shape kept up to a lane's natural dish (`CROWN` out to `LANE`), and the ground returns to the terrain's over `BANK` past the edge:
/// a lane on a hillside is a shelf cut into the slope (Street View, Theux route 2045 m: bank up one side, fill down the
/// other, the lane flat across), and where the fitted width reached past the shelf the road's edge climbed the bank
/// (Theux route 1852 m: 1.27 m over the straight line at 7 m wide; the user, 4 Dec 2026: "very concave on side of
/// tight hilly points"). Bridges and anything else sharp are the caller's: apply this after them.
pub fn level<'a>(
    line: &'a Line,
    ground: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync),
) -> impl Fn(f64, f64) -> Option<f64> + Sync + 'a {
    let bin = |v: f64| (v / BIN).floor() as i64;
    let mut bins: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, w) in line.points.windows(2).enumerate() {
        for x in bin(w[0][0].min(w[1][0]))..=bin(w[0][0].max(w[1][0])) {
            for y in bin(w[0][1].min(w[1][1]))..=bin(w[0][1].max(w[1][1])) {
                bins.entry((x, y)).or_default().push(i);
            }
        }
    }
    let span = (3. * LEVEL_SIGMA / LEVEL_STEP).round() as i64;
    let gauss = |k: i64| (-0.5 * (k as f64 * LEVEL_STEP / LEVEL_SIGMA).powi(2)).exp();
    // The crossfall of the road's middle every `LEVEL_STEP`, smoothed along the line as the cross-section is.
    let raw: Vec<Option<f64>> = (0..=(line.length() / LEVEL_STEP) as i64)
        .map(|i| {
            let (p, t) = line.sample(i as f64 * LEVEL_STEP);
            let l = t[0].hypot(t[1]).max(1e-9);
            let at = |d: f64| ground(p[0] - t[1] / l * d, p[1] + t[0] / l * d);
            Some(eased((at(CORE)? - at(-CORE)?) / (2. * CORE)))
        })
        .collect();
    let falls: Vec<Option<f64>> = (0..raw.len() as i64)
        .map(|i| {
            let near =
                (i - span..=i + span).filter_map(|j| Some((gauss(j - i), (*raw.get(usize::try_from(j).ok()?)?)?)));
            let (sum, weight) = near.fold((0., 0.), |(s, w), (g, f)| (s + g * f, w + g));
            (weight > 0.).then(|| sum / weight)
        })
        .collect();
    move |x: f64, y: f64| {
        let h = ground(x, y)?;
        // The nearest segment: its distance, the station, the width and the signed offset (left of travel positive).
        let mut best = (f64::MAX, 0., 0., 0.);
        for bx in bin(x) - 1..=bin(x) + 1 {
            for by in bin(y) - 1..=bin(y) + 1 {
                for &i in bins.get(&(bx, by)).into_iter().flatten() {
                    let (a, b) = (line.points[i], line.points[i + 1]);
                    let v = [b[0] - a[0], b[1] - a[1]];
                    let den = v[0] * v[0] + v[1] * v[1];
                    let t = if den > 1e-9 { (((x - a[0]) * v[0] + (y - a[1]) * v[1]) / den).clamp(0., 1.) } else { 0. };
                    let r = [x - a[0] - t * v[0], y - a[1] - t * v[1]];
                    let d = r[0].hypot(r[1]);
                    if d < best.0 {
                        let side = if v[0] * r[1] - v[1] * r[0] >= 0. { d } else { -d };
                        best = (d, line.at[i] + t * (line.at[i + 1] - line.at[i]), line.width[i], side);
                    }
                }
            }
        }
        let (d, s, width, offset) = best;
        let fade = (1. - (d - width / 2. - FADE).max(0.) / FADE).clamp(0., 1.);
        if d == f64::MAX || fade == 0. {
            return Some(h);
        }
        let (centre, _) = line.sample(s);
        let Some(z0) = ground(centre[0], centre[1]) else { return Some(h) };
        let (mut sum, mut weight) = (0., 0.);
        for k in -span..=span {
            let at = s + k as f64 * LEVEL_STEP;
            if !(0. ..=line.length()).contains(&at) {
                continue;
            }
            let (p, t) = line.sample(at);
            let l = t[0].hypot(t[1]).max(1e-9);
            let (Some(z), Some(zc)) = (ground(p[0] - t[1] / l * offset, p[1] + t[0] / l * offset), ground(p[0], p[1]))
            else {
                continue;
            };
            let w = gauss(k);
            sum += w * (z - zc);
            weight += w;
        }
        if weight <= 0. {
            return Some(h);
        }
        let mut shape = sum / weight;
        let i = (s / LEVEL_STEP).floor() as usize;
        if let (Some(Some(a)), Some(Some(b))) = (falls.get(i), falls.get(i + 1)) {
            let straight = (a + (b - a) * (s / LEVEL_STEP - i as f64)) * offset;
            let (over, most) = (shape - straight, CROWN * d.min(LANE));
            let kept = if most > 1e-9 { most * (over / most).tanh() } else { 0. };
            let past = ((d - width / 2.) / BANK).clamp(0., 1.);
            shape = straight + kept + (over - kept) * past * past * (3. - 2. * past);
        }
        Some(h + fade * (z0 + shape - h))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_steep_crossfall_is_eased_and_a_gentle_one_kept() {
        assert_eq!(eased(-0.015), -0.015);
        assert!((eased(0.07) - 0.0205).abs() < 1e-9 && (eased(-0.07) + 0.0205).abs() < 1e-9);
        assert_eq!(eased(0.3), 0.025);
    }

    use super::*;

    /// A road 5 m wide cut into a 30 % slope, its middle 3 m left of a straight line along x.
    fn cut(x: f64, y: f64) -> Option<f64> {
        let _ = x;
        let (lo, hi) = (0.5, 5.5);
        Some(if y < lo {
            100. + 0.3 * (y - lo)
        } else if y > hi {
            100. + 0.3 * (y - hi)
        } else {
            100. + 0.015 * (y - 3.)
        })
    }

    #[test]
    fn the_line_moves_onto_the_bench() {
        let line = Line::new((0..=50).map(|i| [f64::from(i) * 4., 0., 0.]).collect(), vec![4.; 51]);
        let (fitted, share) = fit(&line, &cut, 4.);
        assert!(share > 0.95, "{share}");
        for (p, w) in fitted.points.iter().zip(&fitted.width) {
            assert!((p[1] - 3.).abs() < 0.3, "{p:?}");
            assert!((w - 5.).abs() < 0.6, "{w}");
        }
    }

    #[test]
    fn a_bench_inside_a_hairpin_does_not_fold_the_line() {
        // A hairpin of radius 6 m about (0, 6); the bench lies 9 m to the inside (past the centre).
        let mut points: Vec<[f64; 3]> = (0..=20).map(|i| [-40. + f64::from(i) * 2., 0., 0.]).collect();
        points.extend((1..=18).map(|k| f64::from(k * 10).to_radians()).map(|a| [6. * a.sin(), 6. - 6. * a.cos(), 0.]));
        points.extend((1..=20).map(|i| [-f64::from(i) * 2., 12., 0.]));
        let line = Line::new(points, vec![4.; 59]);
        let inside = |x: f64, y: f64| {
            let d = (x.min(0.).powi(2) + (y - 6.).powi(2)).sqrt();
            Some(if x > 0. {
                0.4 * (6. - (x.powi(2) + (y - 6.).powi(2)).sqrt() - 9.).abs()
            } else {
                0.4 * (d - 0.).abs()
            })
        };
        let (fitted, _) = fit(&line, &inside, 4.);
        for w in fitted.points.windows(3) {
            let (u, v) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [w[2][0] - w[1][0], w[2][1] - w[1][1]]);
            let turn = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs().to_degrees();
            assert!(turn < 100., "a {turn:.0}° turn at {:?}", w[1]);
        }
    }

    #[test]
    fn a_side_road_at_a_junction_does_not_lead_the_line_away() {
        // The road on the line to x = 40; a junction flat from y = -9 to 2.5 to x = 60; then only a side road at
        // y -9..-5 is flat (the road on the line lost in a steep stretch the terrain does not resolve).
        let ground = |x: f64, y: f64| {
            let flat = if x < 40. {
                (-2.5..=2.5).contains(&y)
            } else if x < 60. {
                (-9. ..=2.5).contains(&y)
            } else {
                (-9. ..=-5.).contains(&y)
            };
            Some(if flat { 100. } else { 100. + 0.4 * (y + 7.).abs() })
        };
        let line = Line::new((0..=50).map(|i| [f64::from(i) * 4., 0., 0.]).collect(), vec![4.; 51]);
        let (fitted, _) = fit(&line, &ground, 4.);
        assert!(fitted.points.iter().all(|p| p[1].abs() <= LEASH), "{:?}", fitted.points);
        assert!(fitted.points.iter().filter(|p| p[0] > 100.).all(|p| p[1].abs() < 0.1), "{:?}", fitted.points);
    }

    #[test]
    fn no_bench_keeps_the_line_and_the_fallback_width() {
        let slope = |_x: f64, y: f64| Some(0.4 * y);
        let line = Line::new((0..=10).map(|i| [f64::from(i) * 4., 0., 0.]).collect(), vec![4.; 11]);
        let (fitted, share) = fit(&line, &slope, 4.5);
        assert_eq!(share, 0.);
        assert!(fitted.points.iter().all(|p| p[1].abs() < 1e-9));
        assert!(fitted.width.iter().all(|w| (w - 4.5).abs() < 1e-9));
    }

    #[test]
    fn the_cross_section_is_smoothed_along_the_road_and_the_long_profile_is_not() {
        // A road along x on a 10 % grade with a 4 % cross-slope whose size wobbles over 3 m; a crest at x = 100.
        let wobble = |x: f64, y: f64| {
            Some(100. + 0.1 * x - 0.002 * (x - 100.).powi(2) / 10. + (0.04 + 0.01 * (x * 2.1).sin()) * y)
        };
        let line = Line::new((0..=60).map(|i| [f64::from(i) * 4., 0., 0.]).collect(), vec![4.; 61]);
        let level = level(&line, &wobble);
        let (centre, edge, far) = (level(100., 0.).unwrap(), level(100.7, 1.8).unwrap(), level(100.7, 12.).unwrap());
        assert!((centre - wobble(100., 0.).unwrap()).abs() < 1e-9, "the line's own height stays");
        let straight = |x: f64| 100. + 0.1 * x - 0.002 * (x - 100.).powi(2) / 10. + 0.04 * 1.8;
        assert!((edge - straight(100.7)).abs() < 2e-3, "{edge} against {}", straight(100.7));
        assert!((wobble(100.7, 1.8).unwrap() - straight(100.7)).abs() > 5e-3, "the terrain wobbles");
        assert_eq!(far, wobble(100.7, 12.).unwrap(), "beyond the fade it is the terrain's");
    }

    #[test]
    fn a_road_wider_than_its_shelf_cuts_into_the_bank() {
        // The 5 m shelf of `cut` under a road 7 m wide: its edges stood on the 30 % banks, 30 cm off the straight line.
        let line = Line::new((0..=50).map(|i| [f64::from(i) * 4., 3., 0.]).collect(), vec![7.; 51]);
        let level = level(&line, &cut);
        assert!(
            (level(100., 4.).unwrap() - cut(100., 4.).unwrap()).abs() < 1e-6,
            "on the shelf the terrain's shape stays"
        );
        for y in [-0.5, 0.5, 3., 5.5, 6.5] {
            let (road, straight) = (level(100., y).unwrap(), 100. + 0.015 * (y - 3.));
            assert!((road - straight).abs() <= CROWN * LANE + 1e-6, "{y}: {road} against {straight}");
        }
        assert!((cut(100., -0.5).unwrap() - (100. - 0.015 * 3.5)).abs() > 0.2, "the terrain's edge is on the bank");
        let bank = level(100., 6.5 + BANK).unwrap();
        assert!((bank - cut(100., 6.5 + BANK).unwrap()).abs() < 1e-6, "past the bank it is the terrain's: {bank}");
    }
}
