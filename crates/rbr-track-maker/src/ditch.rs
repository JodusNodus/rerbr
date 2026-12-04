//! The verge cut from the LiDAR. The terrain (0.95 m pixels) blurs the ditch and the drop beside the paved edge; the
//! class 2 returns at their own density (0.25-0.5 m) keep them. Along the road every [`ALONG`] metres and out from each
//! paved edge every [`ACROSS`] metres to [`REACH`], a bin holds the median of its returns' height over the terrain
//! the build uses (less the stretch's own datum offset, the median over the paved strip). The cut is that difference,
//! sampled by bins: nothing over the strip nor for [`START`] metres past its edge (a ground face kept across the edge would stack under the road), a ramp over the next [`RAMP`] metres, a fade out over the last
//! [`REACH`] - [`FADE_FROM`] metres, and nothing where the bins have no returns (under hedges, walls, drive mouths).
use crate::paved::Cloud;
use rbr_btb_writer::road::Line;
use std::collections::HashMap;

/// Bins along the road, metres.
const ALONG: f64 = 1.;
/// Bins out from the paved edge, metres.
const ACROSS: f64 = 0.25;
/// The cut reaches this far past the paved edge, metres, holds to [`FADE_FROM`] and fades out beyond.
pub const REACH: f64 = 7.;
const FADE_FROM: f64 = 5.;
/// The ground within this far of the line may split into 0.5 m cells where the cut bends it, metres (the paved edge plus [`REACH`]).
pub const DETAIL: f64 = 11.;
/// The cut starts this far past the edge and grows over [`RAMP`] more, metres.
const START: f64 = 0.7;
const RAMP: f64 = 0.5;
/// A bin needs this many returns.
const MIN_RETURNS: usize = 2;
/// A return further than this from the terrain is not the verge (the ground under a bridge, a wall's top), metres.
const LIMIT: f64 = 1.;
/// The datum offset is the median over the strip this many stations either side, with at least this many returns.
const DATUM_WINDOW: usize = 4;
const DATUM_MIN: usize = 12;
const BIN: f64 = 16.;
/// A bin more than this far (metres) over the median of the bins [`SPIKE_WINDOW`] stations either side, at the same distance
/// from the edge, is a shrub or hedge the classifier took for ground (a block 2-4 m long, flat topped, 0.5-0.9 m up, edges
/// a metre wide) and takes that median. Banks run along the road and pass.
const SPIKE: f32 = 0.25;
const SPIKE_WINDOW: usize = 4;
/// At least this many valid bins in the window for the test.
const SPIKE_MIN: usize = 5;
/// Returns on the strip start this far inside the edge, metres.
const INSIDE: f64 = 0.3;

/// Segments of the line binned in plan.
pub(crate) struct Frame<'a> {
    line: &'a Line,
    bins: HashMap<(i64, i64), Vec<usize>>,
}

/// Where a point lies by the line: arc length, signed offset (left of travel positive), and the segment with the
/// share along it.
pub(crate) struct Place {
    pub s: f64,
    pub offset: f64,
    pub segment: usize,
    pub t: f64,
}

impl<'a> Frame<'a> {
    pub(crate) fn new(line: &'a Line) -> Self {
        let bin = |v: f64| (v / BIN).floor() as i64;
        let mut bins: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, w) in line.points.windows(2).enumerate() {
            for x in bin(w[0][0].min(w[1][0]))..=bin(w[0][0].max(w[1][0])) {
                for y in bin(w[0][1].min(w[1][1]))..=bin(w[0][1].max(w[1][1])) {
                    bins.entry((x, y)).or_default().push(i);
                }
            }
        }
        Frame { line, bins }
    }

    pub(crate) fn locate(&self, x: f64, y: f64) -> Option<Place> {
        let bin = |v: f64| (v / BIN).floor() as i64;
        let (mut best, mut found) = (f64::MAX, None);
        for bx in bin(x) - 1..=bin(x) + 1 {
            for by in bin(y) - 1..=bin(y) + 1 {
                for &i in self.bins.get(&(bx, by)).into_iter().flatten() {
                    let (a, b) = (self.line.points[i], self.line.points[i + 1]);
                    let v = [b[0] - a[0], b[1] - a[1]];
                    let den = v[0] * v[0] + v[1] * v[1];
                    let t = if den > 1e-9 { (((x - a[0]) * v[0] + (y - a[1]) * v[1]) / den).clamp(0., 1.) } else { 0. };
                    let r = [x - a[0] - t * v[0], y - a[1] - t * v[1]];
                    let d = r[0].hypot(r[1]);
                    if d < best {
                        best = d;
                        let side = if v[0] * r[1] - v[1] * r[0] >= 0. { d } else { -d };
                        found = Some(Place {
                            s: self.line.at[i] + t * (self.line.at[i + 1] - self.line.at[i]),
                            offset: side,
                            segment: i,
                            t,
                        });
                    }
                }
            }
        }
        found
    }
}

/// The verge's cut along a road, in metres to add to the terrain.
pub struct Ditch<'a> {
    frame: Frame<'a>,
    /// The paved edges' offsets from the line at its points (right negative, left positive).
    edges: [Vec<f64>; 2],
    stations: usize,
    across: usize,
    /// Bin values per side (left, right): `stations x across`, NaN where there are too few returns.
    cells: [Vec<f32>; 2],
}

pub(crate) fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

/// Bins of `cells` (`stations x across`) that stand over [`SPIKE`] above their neighbours along the road take the neighbours' median.
fn despike(cells: &mut [f32], stations: usize, across: usize) {
    let before = cells.to_vec();
    for k in 0..stations {
        let (a, b) = (k.saturating_sub(SPIKE_WINDOW), (k + SPIKE_WINDOW + 1).min(stations));
        for j in 0..across {
            let v = before[k * across + j];
            if v.is_nan() {
                continue;
            }
            let mut window: Vec<f32> = (a..b).map(|i| before[i * across + j]).filter(|v| !v.is_nan()).collect();
            if window.len() >= SPIKE_MIN {
                let m = median(&mut window);
                if v - m > SPIKE {
                    cells[k * across + j] = m;
                }
            }
        }
    }
}

impl<'a> Ditch<'a> {
    /// The cut along `line` whose paved strip lies `edges` (right, left offsets at its points), from the returns of
    /// `cloud` over `base`, the terrain the stage is built on.
    pub fn new(
        line: &'a Line,
        edges: [Vec<f64>; 2],
        cloud: &Cloud,
        base: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    ) -> Self {
        let frame = Frame::new(line);
        let stations = (line.length() / ALONG).ceil() as usize + 1;
        let across = (REACH / ACROSS).ceil() as usize;
        let mut ditch = Ditch { frame, edges, stations, across, cells: [Vec::new(), Vec::new()] };
        // (bin, height over the terrain) of the verge's returns, and (station, the same) of the strip's. The terrain
        // under a return is nearly all of the time here: asked only under those that count, on every thread.
        let returns: Vec<&[f64; 4]> = cloud.each().collect();
        let found: Vec<(bool, u32, f32)> = {
            use rayon::prelude::*;
            let ditch = &ditch;
            returns
                .par_iter()
                .filter_map(|q| {
                    let place = ditch.frame.locate(q[0], q[1])?;
                    let u = ditch.past_edge(&place);
                    let k = ((place.s / ALONG).floor() as usize).min(stations - 1);
                    let side = usize::from(place.offset < 0.);
                    let (on_strip, at) = if u <= -INSIDE {
                        (true, k)
                    } else if (0. ..REACH).contains(&u) {
                        (false, (side * stations + k) * across + ((u / ACROSS).floor() as usize).min(across - 1))
                    } else {
                        return None;
                    };
                    let r = q[3] - base(q[0], q[1])?;
                    (r.abs() <= LIMIT).then_some((on_strip, at as u32, r as f32))
                })
                .collect()
        };
        let (mut verge, mut strip) = (Vec::<(u32, f32)>::new(), Vec::<(u32, f32)>::new());
        for (on_strip, at, r) in found {
            if on_strip { &mut strip } else { &mut verge }.push((at, r));
        }
        // The datum offset of the terrain against the returns, per station.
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
                let (a, b) = (k.saturating_sub(DATUM_WINDOW), (k + DATUM_WINDOW + 1).min(stations));
                let mut window: Vec<f32> = strip[first[a]..first[b]].iter().map(|p| p.1).collect();
                if window.len() >= DATUM_MIN {
                    median(&mut window)
                } else {
                    0.
                }
            })
            .collect();
        verge.sort_unstable_by_key(|p| p.0);
        let mut cells = [vec![f32::NAN; stations * across], vec![f32::NAN; stations * across]];
        for group in verge.chunk_by(|a, b| a.0 == b.0) {
            if group.len() < MIN_RETURNS {
                continue;
            }
            let index = group[0].0 as usize;
            let (side, rest) = (index / (stations * across), index % (stations * across));
            let mut values: Vec<f32> = group.iter().map(|p| p.1).collect();
            cells[side][rest] = median(&mut values) - datum[rest / across];
        }
        for side in &mut cells {
            despike(side, stations, across);
        }
        ditch.cells = cells;
        ditch
    }

    /// How far past the paved edge a place lies (negative inside it), on its side.
    fn past_edge(&self, p: &Place) -> f64 {
        let e = &self.edges[usize::from(p.offset >= 0.)];
        p.offset.abs() - (e[p.segment] * (1. - p.t) + e[p.segment + 1] * p.t).abs()
    }

    /// How far under the terrain-matched level of the strip the verge's returns lie 0-0.5 m past the paved edge, on a
    /// side (left true) over the 5 stations about arc length `s`, metres (positive: lower): the terrain's own fall over
    /// that far is not in it. None where fewer than 6 of the 10 bins have returns.
    pub fn edge_lower(&self, left: bool, s: f64) -> Option<f64> {
        let side = usize::from(!left);
        let k = (s / ALONG).round() as i64;
        let (mut sum, mut n) = (0., 0);
        for k in k - 2..=k + 2 {
            for j in 0..2 {
                if (0..self.stations as i64).contains(&k) {
                    let v = self.cells[side][k as usize * self.across + j];
                    if !v.is_nan() {
                        sum -= f64::from(v);
                        n += 1;
                    }
                }
            }
        }
        (n >= 6).then(|| sum / f64::from(n))
    }

    /// The cut at a point, metres (zero on the strip and beyond [`REACH`]).
    pub fn at(&self, x: f64, y: f64) -> f64 {
        let Some(place) = self.frame.locate(x, y) else { return 0. };
        let u = self.past_edge(&place);
        if u <= 0. || u >= REACH {
            return 0.;
        }
        let side = usize::from(place.offset < 0.);
        let (fs, fu) = (place.s / ALONG - 0.5, u / ACROSS - 0.5);
        let (k0, j0) = (fs.floor(), fu.floor());
        let (ws, wu) = (fs - k0, fu - j0);
        let (mut sum, mut weight) = (0., 0.);
        for (dk, dj, w) in
            [(0, 0, (1. - ws) * (1. - wu)), (1, 0, ws * (1. - wu)), (0, 1, (1. - ws) * wu), (1, 1, ws * wu)]
        {
            let k = (k0 as i64 + dk).clamp(0, self.stations as i64 - 1) as usize;
            let j = (j0 as i64 + dj).clamp(0, self.across as i64 - 1) as usize;
            let v = self.cells[side][k * self.across + j];
            if !v.is_nan() {
                sum += w * f64::from(v);
                weight += w;
            }
        }
        if weight <= 0. {
            return 0.;
        }
        let covered = ((weight - 0.25) / 0.5).clamp(0., 1.);
        let ramp = ((u - START) / RAMP).clamp(0., 1.);
        let fade = ((REACH - u) / (REACH - FADE_FROM)).clamp(0., 1.);
        sum / weight * covered * ramp * fade
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns on a 60 m straight along x, every 0.25 m, whose ground sits 20 cm under the terrain from 4 to 4.8 m
    /// left of the line (a ditch), the strip 2.5 m either side.
    fn cloud() -> Cloud {
        Cloud::from_points(
            (0..200)
                .flat_map(|i| (-40..40).map(move |j| [f64::from(i) * 0.25, f64::from(j) * 0.25 + 0.01, 1000., 100.]))
                .map(|mut p| {
                    if (4. ..4.8).contains(&p[1]) {
                        p[3] -= 0.2;
                    }
                    p
                }),
        )
    }

    #[test]
    fn a_ditch_in_the_returns_is_cut_and_the_strip_and_gaps_are_not() {
        let line = Line::new((0..=30).map(|i| [f64::from(i) * 2., 0., 0.]).collect(), vec![5.; 31]);
        let edges = [vec![-2.5; 31], vec![2.5; 31]];
        let flat = |_: f64, _: f64| Some(100.);
        let ditch = Ditch::new(&line, edges, &cloud(), &flat);
        assert!((ditch.at(30., 4.4) + 0.2).abs() < 0.03, "{}", ditch.at(30., 4.4));
        assert_eq!(ditch.at(30., 1.), 0., "the strip keeps the terrain");
        assert_eq!(ditch.at(30., 3.1), 0., "nothing right at the edge");
        assert!(ditch.at(30., 6.8).abs() < 0.03, "level ground beside it is not cut");
        assert_eq!(ditch.at(30., 12.), 0., "past the reach");
        assert_eq!(ditch.at(30., -4.4), 0., "the right side has no ditch");
        // No returns past x = 50: no cut.
        assert_eq!(ditch.at(58., 4.4), 0.);
    }

    #[test]
    fn a_short_lump_in_the_returns_is_not_cut_but_a_long_bank_is() {
        let line = Line::new((0..=30).map(|i| [f64::from(i) * 2., 0., 0.]).collect(), vec![5.; 31]);
        let edges = [vec![-2.5; 31], vec![2.5; 31]];
        let flat = |_: f64, _: f64| Some(100.);
        let raise = |from: f64, to: f64| {
            Cloud::from_points(
                (0..200)
                    .flat_map(|i| {
                        (-40..40).map(move |j| [f64::from(i) * 0.25, f64::from(j) * 0.25 + 0.01, 1000., 100.])
                    })
                    .map(|mut p| {
                        if (4. ..6.).contains(&p[1]) && (from..to).contains(&p[0]) {
                            p[3] += 0.7;
                        }
                        p
                    }),
            )
        };
        let lump = Ditch::new(&line, edges.clone(), &raise(20., 23.), &flat);
        assert!(lump.at(21.5, 5.).abs() < 0.03, "{}", lump.at(21.5, 5.));
        let bank = Ditch::new(&line, edges, &raise(10., 40.), &flat);
        assert!((bank.at(25., 5.) - 0.7).abs() < 0.03, "{}", bank.at(25., 5.));
    }
}
