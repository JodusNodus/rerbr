//! The road's line through the middle of its paved strip. The bench fit ([`crate::profile::fit`]) takes the flat run
//! nearest the tracked offset, which on open ground is often the verge, a drive or a yard as well as the road, and its
//! smoothing keeps swings of 20-160 m: S-bends of 1-2 m over 40-60 m on straights (Chevron: 37 sections over 0.4 m
//! rms against PICC's road centre, the driveline 0.67 m rms, OSM 0.19 m). The paved strip found along that line
//! (PICC's edge pairs above all) has its middle within centimetres of the surveyed centre, so the line moves onto it,
//! smoothed with a third-difference penalty: straights and arcs of any radius cost nothing, only changes of curve do,
//! so bends keep their radius where a Gaussian pulls them in. Stations without a surveyed pair near a surveyed one
//! weigh next to nothing, so the line bridges junction mouths and the survey's short gaps on its neighbours (a mouth's
//! strip pulled the old line 2.6 m aside at Chevron's 1640 m); deep in a long gap the strip found from the LiDAR, the
//! photo or OSM leads.

use crate::paved::Strip;
use crate::profile::{KEEP, TIGHTEST};
use crate::roadfit::PiccCoverage;
use crate::route;
use rbr_btb_writer::road::{project, Line};

/// The penalty's weight against a surveyed station's (stations 2 m apart): wavelengths under ~20 m (the strip's bin
/// steps) go, over ~40 m stay.
const LAMBDA: f64 = 200.;
/// A station's weight: with a PICC edge pair; with a strip from the LiDAR, the photo or OSM over [`BRIDGE`] twice from
/// a surveyed station (ramping up from [`BRIDGE`]); the least, which keeps the system solvable.
const SURVEYED: f64 = 1.;
const FOUND: f64 = 0.1;
const LEAST: f64 = 1e-4;
/// Unsurveyed stations this near a surveyed one are bridged, metres.
const BRIDGE: f64 = 40.;

/// `line` moved onto the middle of `strips` (one a station along it) and smoothed, every metre, with the widths of
/// `line` where its points now lie. `cover` says which stations had a surveyed edge pair.
pub fn line(line: &Line, strips: &[Strip], cover: &[PiccCoverage]) -> Line {
    let surveyed: Vec<bool> = (0..strips.len()).map(|k| cover.get(k).is_some_and(|c| c.pairs > 0)).collect();
    let from_survey = distances(&strips.iter().map(|s| s.s).collect::<Vec<_>>(), &surveyed);
    let (mut xs, mut ys, mut ws) = (Vec::new(), Vec::new(), Vec::new());
    for (k, strip) in strips.iter().enumerate() {
        let (p, t) = line.sample(strip.s);
        let l = t[0].hypot(t[1]).max(1e-9);
        let middle = strip.edges.map_or(0., |(lo, hi)| (lo + hi) / 2.);
        let weight = if surveyed[k] {
            SURVEYED
        } else if strip.edges.is_some() {
            (FOUND * ((from_survey[k] - BRIDGE) / BRIDGE).clamp(0., 1.)).max(LEAST)
        } else {
            LEAST
        };
        xs.push(p[0] - t[1] / l * middle);
        ys.push(p[1] + t[0] / l * middle);
        ws.push(weight);
    }
    let points: Vec<[f64; 2]> =
        penalised(&xs, &ws, LAMBDA).into_iter().zip(penalised(&ys, &ws, LAMBDA)).map(|(x, y)| [x, y]).collect();
    let plan = route::limit_curvature(&route::smooth(&route::clean(&points), 1., 1.), TIGHTEST, KEEP);
    let width = plan.iter().map(|p| line.width_at(project(line, [p[0], p[1], 0.]).0)).collect();
    Line::new(plan.iter().map(|p| [p[0], p[1], 0.]).collect(), width)
}

/// Each station's distance along the line (`at`, metres) to the nearest `marked` one; infinite with none.
fn distances(at: &[f64], marked: &[bool]) -> Vec<f64> {
    let mut out = vec![f64::INFINITY; at.len()];
    let mut last = None;
    for k in 0..at.len() {
        if marked[k] {
            last = Some(at[k]);
        }
        if let Some(a) = last {
            out[k] = at[k] - a;
        }
    }
    last = None;
    for k in (0..at.len()).rev() {
        if marked[k] {
            last = Some(at[k]);
        }
        if let Some(a) = last {
            out[k] = out[k].min(a - at[k]);
        }
    }
    out
}

/// The series `x` minimising `sum w (x - v)^2 + lambda sum (third difference of x)^2` (a Whittaker smoother of order
/// three), by Cholesky on its seven-band normal matrix.
fn penalised(v: &[f64], w: &[f64], lambda: f64) -> Vec<f64> {
    let n = v.len();
    if n < 4 {
        return v.to_vec();
    }
    // About the first value: map metres lose digits in the squares.
    let base = v[0];
    const D: [f64; 4] = [-1., 3., -3., 1.];
    // band[i][k] holds row i, column i - k, of the lower triangle.
    let mut band: Vec<[f64; 4]> = w.iter().map(|&w| [w, 0., 0., 0.]).collect();
    for r in 0..n - 3 {
        for a in 0..4 {
            for b in 0..=a {
                band[r + a][a - b] += lambda * D[a] * D[b];
            }
        }
    }
    for i in 0..n {
        for k in (0..=i.min(3)).rev() {
            let j = i - k;
            let mut sum = band[i][k];
            for m in i.saturating_sub(3)..j {
                sum -= band[i][i - m] * band[j][j - m];
            }
            band[i][k] = if k == 0 { sum.max(1e-12).sqrt() } else { sum / band[j][0] };
        }
    }
    let mut y = vec![0.; n];
    for i in 0..n {
        let mut sum = w[i] * (v[i] - base);
        for m in i.saturating_sub(3)..i {
            sum -= band[i][i - m] * y[m];
        }
        y[i] = sum / band[i][0];
    }
    let mut x = vec![0.; n];
    for i in (0..n).rev() {
        let mut sum = y[i];
        for m in i + 1..(i + 4).min(n) {
            sum -= band[m][m - i] * x[m];
        }
        x[i] = sum / band[i][0];
    }
    x.into_iter().map(|x| x + base).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strips_at(line: &Line, middle: impl Fn(f64) -> f64) -> (Vec<Strip>, Vec<PiccCoverage>) {
        let count = (line.length() / 2.).ceil() as usize;
        let stations: Vec<f64> = (0..=count).map(|k| (k as f64 * 2.).min(line.length())).collect();
        let strips = stations.iter().map(|&s| Strip { s, edges: Some((middle(s) - 2.5, middle(s) + 2.5)) }).collect();
        let cover = stations.iter().map(|&s| PiccCoverage { s, crossings: 2, pairs: 1 }).collect();
        (strips, cover)
    }

    #[test]
    fn a_third_difference_penalty_keeps_quadratics_and_smooths_noise() {
        let v: Vec<f64> = (0..50).map(|i| 0.01 * f64::from(i * i) + 3. * f64::from(i)).collect();
        let w = vec![1.; v.len()];
        for (a, b) in penalised(&v, &w, 1e4).iter().zip(&v) {
            assert!((a - b).abs() < 1e-6, "{a} {b}");
        }
        let noisy: Vec<f64> = (0..200).map(|i| if i % 2 == 0 { 0.25 } else { -0.25 }).collect();
        let out = penalised(&noisy, &vec![1.; 200], LAMBDA);
        assert!(out[20..180].iter().all(|x| x.abs() < 0.01), "{:?}", &out[90..94]);
    }

    #[test]
    fn a_line_snaking_on_a_straight_road_comes_straight() {
        // The line swings 2 m either way over 50 m about a road along y = 0; the strip sits on the road.
        let swing = |x: f64| 2. * (x * std::f64::consts::TAU / 50.).sin();
        let snake = Line::new((0..=400).map(|i| [f64::from(i), swing(f64::from(i)), 0.]).collect(), vec![4.5; 401]);
        let (strips, cover) = strips_at(&snake, |s| -swing(snake.sample(s).0[0]));
        let out = line(&snake, &strips, &cover);
        let worst = out.points[20..out.points.len() - 20].iter().map(|p| p[1].abs()).fold(0., f64::max);
        assert!(worst < 0.15, "still {worst} m off the road");
    }

    #[test]
    fn a_bend_keeps_its_radius() {
        // A 20 m radius quarter circle between straights; the strip on the line.
        let mut points = Vec::new();
        points.extend((0..100).map(|i| [f64::from(i) - 100., 0., 0.]));
        points.extend((0..=31).map(|k| {
            let a = f64::from(k) / 31. * std::f64::consts::FRAC_PI_2;
            [20. * a.sin(), 20. - 20. * a.cos(), 0.]
        }));
        points.extend((1..100).map(|i| [20., 20. + f64::from(i), 0.]));
        let bend = Line::new(points.clone(), vec![4.5; points.len()]);
        let (strips, cover) = strips_at(&bend, |_| 0.);
        let out = line(&bend, &strips, &cover);
        let apex = [20. * std::f64::consts::FRAC_1_SQRT_2, 20. - 20. * std::f64::consts::FRAC_1_SQRT_2];
        let near = out.points.iter().map(|p| (p[0] - apex[0]).hypot(p[1] - apex[1])).fold(f64::MAX, f64::min);
        assert!(near < 0.5, "the apex moved {near} m");
    }

    #[test]
    fn unsurveyed_stations_follow_their_surveyed_neighbours() {
        // A straight road; the strips of a 40 m gap claim a 3 m jog (a junction's mouth), with no edge pair.
        let road = Line::new((0..=300).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.5; 301]);
        let (mut strips, mut cover) = strips_at(&road, |_| 0.);
        for (strip, c) in strips.iter_mut().zip(cover.iter_mut()) {
            if (130. ..170.).contains(&strip.s) {
                strip.edges = Some((0.5, 5.5));
                c.pairs = 0;
            }
        }
        let out = line(&road, &strips, &cover);
        let worst = out.points.iter().map(|p| p[1].abs()).fold(0., f64::max);
        assert!(worst < 1., "the mouth pulled the line {worst} m");
    }
}
