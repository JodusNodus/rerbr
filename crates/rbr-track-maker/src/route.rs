//! A drawn route made drivable: a line traced on a web map repeats points and doubles back for a metre or two where
//! the tracer's clicks overshot (Chevron 2024: five reversals of 150-174° in one kilometre); the road band's sections
//! fold there. Clean drops repeats and reversals, then the plan is smoothed and resampled evenly.

/// Points closer than this to the last kept one are repeats, metres.
const REPEAT: f64 = 0.05;
/// A point where the line turns more than this is a reversal, degrees.
const REVERSAL: f64 = 100.;

/// The line without repeats and reversals: a point is dropped while the turn at it exceeds [`REVERSAL`].
pub fn clean(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last().is_some_and(|q: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < REPEAT) {
            continue;
        }
        out.push(p);
        // Unwind reversals the new point exposes: the turn at the one before it.
        while out.len() >= 3 {
            let [a, b, c] = [out[out.len() - 3], out[out.len() - 2], out[out.len() - 1]];
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let turn = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs().to_degrees();
            if turn <= REVERSAL {
                break;
            }
            out.remove(out.len() - 2);
        }
    }
    out
}

/// The line resampled every `step` metres along its length, then each point's plan averaged over a Gaussian of `sigma`
/// metres along it (the ends held).
pub fn smooth(points: &[[f64; 2]], step: f64, sigma: f64) -> Vec<[f64; 2]> {
    let mut at = vec![0.];
    for w in points.windows(2) {
        at.push(at.last().unwrap() + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]));
    }
    let length = *at.last().unwrap_or(&0.);
    if points.len() < 2 || length <= 0. {
        return points.to_vec();
    }
    let count = (length / step).ceil() as usize;
    let even: Vec<[f64; 2]> = (0..=count)
        .map(|k| {
            let s = (k as f64 * length / count as f64).min(length);
            let i = at.partition_point(|&a| a <= s).clamp(1, points.len() - 1);
            let t = ((s - at[i - 1]) / (at[i] - at[i - 1]).max(1e-12)).clamp(0., 1.);
            [0, 1].map(|k| points[i - 1][k] + (points[i][k] - points[i - 1][k]) * t)
        })
        .collect();
    if sigma <= 0. {
        return even;
    }
    let spacing = length / count as f64;
    let span = (3. * sigma / spacing).ceil() as usize;
    let n = even.len();
    (0..n)
        .map(|i| {
            // Near an end the window shrinks symmetrically, so the ends stay where they are.
            let reach = span.min(i).min(n - 1 - i);
            let (mut w, mut sum) = (0., [0.; 2]);
            for (m, p) in even.iter().enumerate().take(i + reach + 1).skip(i - reach) {
                let x = (m as f64 - i as f64) * spacing;
                let g = (-0.5 * (x / sigma).powi(2)).exp();
                w += g;
                sum = [sum[0] + g * p[0], sum[1] + g * p[1]];
            }
            [sum[0] / w, sum[1] / w]
        })
        .collect()
}

/// Points this many steps either side give the bend's radius ([`limit_curvature`]).
const ARM: usize = 2;
const RELAX_PASSES: usize = 2000;

/// `points` (an even spacing of about a metre) with no bend tighter than `radius` metres: a traced road turns a junction
/// or a hairpin's apex as a corner of a metre or two (Chevron: 38-67° in 2.5 m at 2.64, 8.82 and 12.7 km), which no car
/// drives and the road band folds at. Points on a tighter bend, and `ARM` either side, move halfway to the middle of
/// their neighbours until none is left, none ending more than `cap` metres from where it began (the line stays on the road: a corner that cannot be rounded within the cap stays tighter); the ends and the straights stay.
pub fn limit_curvature(points: &[[f64; 2]], radius: f64, cap: f64) -> Vec<[f64; 2]> {
    let mut p = points.to_vec();
    let n = p.len();
    if n < 2 * ARM + 1 {
        return p;
    }
    let tight = |p: &[[f64; 2]], i: usize| {
        let (a, b, c) = (p[i - ARM], p[i], p[i + ARM]);
        let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let sides =
            (b[0] - a[0]).hypot(b[1] - a[1]) * (c[0] - b[0]).hypot(c[1] - b[1]) * (c[0] - a[0]).hypot(c[1] - a[1]);
        // Circumradius = abc / (4 area) = abc / (2 |cross|).
        2. * cross.abs() * radius > sides
    };
    for _ in 0..RELAX_PASSES {
        let mut mark = vec![false; n];
        for i in ARM..n - ARM {
            if tight(&p, i) {
                mark[i.saturating_sub(ARM).max(1)..=(i + ARM).min(n - 2)].fill(true);
            }
        }
        if !mark.contains(&true) {
            break;
        }
        let old = p.clone();
        for i in (1..n - 1).filter(|&i| mark[i]) {
            for k in 0..2 {
                p[i][k] = 0.5 * old[i][k] + 0.25 * (old[i - 1][k] + old[i + 1][k]);
            }
            let d = [p[i][0] - points[i][0], p[i][1] - points[i][1]];
            let l = d[0].hypot(d[1]);
            if l > cap {
                p[i] = [points[i][0] + d[0] * cap / l, points[i][1] + d[1] * cap / l];
            }
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_is_rounded_and_a_gentle_bend_stays() {
        // A right angle at (20, 0) on a metre spacing, then a bend of radius 20 m.
        let mut line: Vec<[f64; 2]> = (0..=20).map(|i| [f64::from(i), 0.]).collect();
        line.extend((1..=20).map(|i| [20., f64::from(i)]));
        let out = limit_curvature(&line, 5., 50.);
        let r = |p: &[[f64; 2]], i: usize| {
            let (a, b, c) = (p[i - 2], p[i], p[i + 2]);
            let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            (b[0] - a[0]).hypot(b[1] - a[1]) * (c[0] - b[0]).hypot(c[1] - b[1]) * (c[0] - a[0]).hypot(c[1] - a[1])
                / (2. * cross.abs()).max(1e-12)
        };
        assert!((2..out.len() - 2).all(|i| r(&out, i) > 4.9), "tighter than 5 m");
        assert_eq!((out[0], *out.last().unwrap()), (line[0], *line.last().unwrap()));
        let arc: Vec<[f64; 2]> =
            (0..=40).map(|i| f64::from(i) / 20.).map(|a| [20. * a.sin(), 20. - 20. * a.cos()]).collect();
        assert_eq!(limit_curvature(&arc, 5., 50.), arc);
    }

    #[test]
    fn repeats_and_reversals_go() {
        // Forward, a repeat, an overshoot back to 0.5 m, forward again: what stays runs forward only, end to end.
        let line = [[0., 0.], [1., 0.], [1., 0.], [2., 0.], [0.5, 0.01], [3., 0.], [4., 0.]];
        let out = clean(&line);
        assert_eq!((out[0], *out.last().unwrap()), ([0., 0.], [4., 0.]));
        assert!(out.windows(2).all(|w| w[1][0] > w[0][0]), "{out:?}");
    }

    #[test]
    fn a_real_hairpin_stays() {
        // A 180° hairpin of radius 10 m in 10° steps: no single turn is a reversal.
        let line: Vec<[f64; 2]> =
            (0..=18).map(|k| f64::from(k * 10).to_radians()).map(|a| [10. * a.sin(), 10. - 10. * a.cos()]).collect();
        assert_eq!(clean(&line).len(), line.len());
    }

    #[test]
    fn smoothing_keeps_ends_and_straight_lines() {
        let line = [[0., 0.], [10., 0.], [10.5, 0.4], [11., 0.], [30., 0.]];
        let out = smooth(&line, 1., 3.);
        assert_eq!(out[0], [0., 0.]);
        assert_eq!(*out.last().unwrap(), [30., 0.]);
        // The 0.4 m bump is spread out and much lower.
        assert!(out.iter().all(|p| p[1] < 0.15), "{out:?}");
        let even = smooth(&[[0., 0.], [10., 0.]], 2.5, 0.);
        assert_eq!(even.len(), 5);
    }
}
