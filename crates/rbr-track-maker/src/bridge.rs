//! Bridges the terrain lacks: a ground-only model (bare earth) drops the deck, so the road falls into the stream and
//! climbs out (4 m over 24 m at Chevron's 9.4 km, OSM's bridge way 342138355). Along the line the ground is the
//! road's height every [`STEP`]; a dip deeper than [`DEPTH`] under a straight chord no longer than [`SPAN`] is a
//! bridge, and the ground across it is raised to the chord, the road's width wide, with 1:1 sides down to the ground.
//! That causeway is what collides. With the point cloud (`refine`) the deck takes its real extent, height and width,
//! and `deck` draws it open underneath, with parapets that collide too.

use rbr_btb_writer::road::{project, Line};

/// The road's height sampled along the line this often, metres.
const STEP: f64 = 1.;
/// A bridge is at most this long, metres,
const SPAN: f64 = 30.;
/// and its deck at least this high over the ground somewhere, metres. Chevron's 1.7 km valley (3 m deep, 10 % down
/// and 8 % up over about 60 m) is road on the ground: at most 1.9 m under a 40 m chord, 1.5 m under a 30 m one.
const DEPTH: f64 = 2.;
/// A bridge runs on while its deck is at least this over the ground, metres.
const SEAT: f64 = 0.05;
/// The deck reaches this far past the road's edge before its sides fall, metres.
const SHOULDER: f64 = 0.5;

/// Return counts per metre of the line that make a station of the deck in the point cloud (6.8 points/m² over a deck
/// 5 m wide or more is 30 and more; a verge or a side wall edge gives a few).
const DENSE: usize = 12;
/// The point cloud's deck is searched this far past the detected one, metres, and its width may exceed the road's
/// (a side road joins at Chevron's 2.7 km, the deck there is wider than the road) by at most this, metres.
const REACH: f64 = 25.;
const WIDEST: f64 = 2.5;
/// The deck rises from the ground at its ends this fast to the measured height, metres per metre.
const RAMP: f64 = 0.03;
/// No deck is narrower than this, half width in metres.
const MIN_HALF: f64 = 2.5;

/// A deck: its middle line with the deck's height as `z`, and its half width.
#[derive(Clone, Debug, PartialEq)]
pub struct Bridge {
    pub deck: Line,
    pub half: f64,
    /// The deck's greatest height over the ground, metres.
    pub depth: f64,
}

/// The measured bridge: its deck line and half width as `find` has them, from the class 10 returns `points` (easting,
/// northing, height) near `bridge` on `line`: the run of stations with a deck's density around the detected one, its
/// median height flat (decks are, to 3 cm at Chevron's two), reached from the ground at either end on a gentle
/// ramp, and its width the returns' 5th to 95th percentile either side of the line (the deck's middle line is shifted to their middle). `None` when the returns show no
/// deck there.
pub fn refine(
    bridge: &Bridge,
    line: &Line,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    points: &[[f64; 3]],
) -> Option<Bridge> {
    let (a, b) = bridge.along(line);
    let (lo, hi) = ((a.min(b) - REACH).max(0.), (a.max(b) + REACH).min(line.length()));
    let reach = bridge.half + WIDEST + 4.;
    let count = (hi - lo).ceil() as usize + 1;
    let mut stations: Vec<Vec<(f64, f64)>> = vec![Vec::new(); count];
    for p in points {
        let (s, d) = project(line, [p[0], p[1], 0.]);
        if s < lo || s > hi || d > reach {
            continue;
        }
        let (c, t) = line.sample(s);
        let side = if t[0] * (p[1] - c[1]) - t[1] * (p[0] - c[0]) >= 0. { d } else { -d };
        stations[((s - lo) as usize).min(count - 1)].push((side, p[2]));
    }
    let dense = |k: usize| stations[k].len() >= DENSE;
    let middle = (((a + b) / 2. - lo) as usize).min(count - 1);
    let seed = (0..count).filter(|&k| dense(k)).min_by_key(|&k| k.abs_diff(middle))?;
    let (mut first, mut last) = (seed, seed);
    // A run of dense stations, one thin station bridged.
    while first > 0 && (dense(first - 1) || (first > 1 && dense(first - 2))) {
        first -= 1;
    }
    while last + 1 < count && (dense(last + 1) || (last + 2 < count && dense(last + 2))) {
        last += 1;
    }
    let (first, last) = ((first..=last).find(|&k| dense(k))?, (first..=last).rev().find(|&k| dense(k))?);
    let (s0, s1) = (lo + first as f64, lo + last as f64 + 1.);
    let mut side: Vec<f64> = stations[first..=last].iter().flatten().map(|p| p.0).collect();
    let mut z: Vec<f64> = stations[first..=last].iter().flatten().map(|p| p.1).collect();
    side.sort_by(f64::total_cmp);
    z.sort_by(f64::total_cmp);
    let pick = |v: &[f64], q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
    let (left, right) = (pick(&side, 0.95), pick(&side, 0.05));
    let (shift, half) = ((left + right) / 2., ((left - right) / 2.).clamp(MIN_HALF, bridge.half + WIDEST));
    let flat = pick(&z, 0.5);
    let count = ((s1 - s0) / STEP).ceil() as usize;
    let at = |i: usize| s0 + (s1 - s0) * i as f64 / count as f64;
    let ends = [at(0), at(count)].map(|s| line.sample(s).0).map(|p| ground(p[0], p[1]));
    let mut deck = Vec::with_capacity(count + 1);
    for i in 0..=count {
        let (p, t) = line.sample(at(i));
        let p = [p[0] - t[1] * shift, p[1] + t[0] * shift];
        let rise = |end: Option<f64>, from: f64| end.map_or(flat, |g| g + RAMP * from);
        let z = flat.min(rise(ends[0], at(i) - s0)).min(rise(ends[1], s1 - at(i)));
        deck.push([p[0], p[1], z]);
    }
    let depth = deck.iter().map(|p| p[2] - ground(p[0], p[1]).unwrap_or(p[2])).fold(0., f64::max);
    Some(Bridge { deck: Line::new(deck, vec![2. * half; count + 1]), half, depth: depth.max(bridge.depth) })
}

impl Bridge {
    /// Where the deck starts and ends along `line`, metres.
    pub fn along(&self, line: &Line) -> (f64, f64) {
        let first = self.deck.points[0];
        let last = self.deck.points[self.deck.points.len() - 1];
        (project(line, first).0, project(line, last).0)
    }

    /// The box `[east, north, east, north]` (least, then greatest) outside which `height` leaves the ground as it
    /// is, grown by `margin` metres.
    pub fn bounds(&self, margin: f64) -> [f64; 4] {
        let grow = self.half + self.depth + STEP + margin;
        self.deck.points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [b[0].min(p[0] - grow), b[1].min(p[1] - grow), b[2].max(p[0] + grow), b[3].max(p[1] + grow)]
        })
    }
}

/// The bridges along `line` on `ground`.
pub fn find(line: &Line, ground: &dyn Fn(f64, f64) -> Option<f64>) -> Vec<Bridge> {
    let count = (line.length() / STEP).floor() as usize;
    let at: Vec<[f64; 3]> = (0..=count).map(|k| line.sample(k as f64 * STEP).0).collect();
    let z: Vec<Option<f64>> = at.iter().map(|p| ground(p[0], p[1])).collect();
    // The highest straight chord over each sample from the spans that hold it.
    let reach = (SPAN / STEP) as usize;
    let mut filled: Vec<Option<f64>> = z.clone();
    for i in 0..z.len() {
        let Some(a) = z[i] else { continue };
        for (j, b) in z.iter().enumerate().take(i + reach + 1).skip(i + 2) {
            let Some(b) = *b else { continue };
            for (k, f) in filled.iter_mut().enumerate().take(j).skip(i + 1) {
                let chord = a + (b - a) * (k - i) as f64 / (j - i) as f64;
                if f.is_some_and(|f| chord > f) {
                    *f = Some(chord);
                }
            }
        }
    }
    let over: Vec<f64> = z.iter().zip(&filled).map(|(z, f)| f.zip(*z).map_or(0., |(f, z)| f - z)).collect();
    let mut bridges = Vec::new();
    let mut k = 0;
    while k < over.len() {
        if over[k] <= DEPTH {
            k += 1;
            continue;
        }
        let (mut lo, mut hi) = (k, k);
        while lo > 0 && over[lo - 1] > SEAT {
            lo -= 1;
        }
        while hi + 1 < over.len() && over[hi + 1] > SEAT {
            hi += 1;
        }
        // The deck rests on the ground at the samples either side.
        let (lo, hi) = (lo.saturating_sub(1), (hi + 1).min(over.len() - 1));
        let points: Vec<[f64; 3]> = (lo..=hi).filter_map(|i| filled[i].map(|h| [at[i][0], at[i][1], h])).collect();
        let half = (lo..=hi).map(|i| line.width_at(i as f64 * STEP)).fold(0., f64::max) / 2. + SHOULDER;
        let depth = over[lo..=hi].iter().copied().fold(0., f64::max);
        if points.len() >= 2 {
            bridges.push(Bridge { deck: Line::new(points.clone(), vec![2. * half; points.len()]), half, depth });
        }
        k = hi + 1;
    }
    bridges
}

/// The ground at `(x, y)` (`ground` there) under any bridge's deck and sides.
pub fn height(bridges: &[Bridge], x: f64, y: f64, ground: f64) -> f64 {
    bridges.iter().fold(ground, |h, b| {
        let reach = b.half + b.depth;
        let inside = b.deck.points.iter().any(|p| (p[0] - x).abs() <= reach + STEP && (p[1] - y).abs() <= reach + STEP);
        if !inside {
            return h;
        }
        let (s, d) = project(&b.deck, [x, y, 0.]);
        h.max(b.deck.sample(s).0[2] - (d - b.half).max(0.))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A road along x at 100 m, a stream 20 m wide and 4 m deep across it at x = 50.
    fn stream(x: f64, _y: f64) -> Option<f64> {
        Some(100. - (4. - (x - 50.).abs() * 0.4).max(0.))
    }

    fn straight() -> Line {
        Line::new((0..=25).map(|i| [f64::from(i) * 4., 0., 0.]).collect(), vec![5.; 26])
    }

    #[test]
    fn a_stream_under_the_road_is_bridged() {
        let bridges = find(&straight(), &stream);
        assert_eq!(bridges.len(), 1, "{bridges:?}");
        let b = &bridges[0];
        assert!((b.depth - 4.).abs() < 0.1, "{}", b.depth);
        let (from, to) = b.along(&straight());
        assert!((39. ..=41.).contains(&from) && (59. ..=61.).contains(&to), "{from}..{to}");
        // On the deck, beside it, and down its side.
        assert!((height(&bridges, 50., 2., stream(50., 2.).unwrap()) - 100.).abs() < 1e-6);
        assert!((height(&bridges, 50., 5., stream(50., 5.).unwrap()) - 98.).abs() < 1e-6);
        assert_eq!(height(&bridges, 50., 20., 96.), 96.);
    }

    #[test]
    fn the_point_cloud_gives_the_deck_its_extent_height_and_width() {
        let line = straight();
        let found = find(&line, &stream);
        // Returns every 0.25 m over x 35..65 and y -3..5 at 100.2: a deck 30 m long, 8 m wide, 3 m off the line.
        let mut points = Vec::new();
        for i in 0..120 {
            for j in 0..32 {
                points.push([35. + f64::from(i) * 0.25, -3. + f64::from(j) * 0.25, 100.2]);
            }
        }
        let b = refine(&found[0], &line, &stream, &points).expect("a deck");
        let (from, to) = b.along(&line);
        assert!((from - 35.).abs() <= 1.5 && (to - 65.).abs() <= 1.5, "{from}..{to}");
        assert!((b.half - 3.6).abs() < 0.3, "{}", b.half);
        // Flat at the measured height in the middle, on the ground at both ends, rising 3 % a metre from it.
        let z = |s: f64| b.deck.sample(b.deck.length() * s).0[2];
        assert!((z(0.5) - 100.2).abs() < 1e-3 && (z(0.) - 100.).abs() < 0.2 && (z(1.) - 100.).abs() < 0.2);
        assert!(z(0.02) < z(0.1) && z(0.1) < 100.2 + 1e-9);
        // The deck's middle line is shifted to the returns' middle, 1 m left of the line (y = +1).
        assert!((b.deck.points[b.deck.points.len() / 2][1] - 1.).abs() < 0.3);
        // No returns, no deck.
        assert!(refine(&found[0], &line, &stream, &[]).is_none());
    }

    #[test]
    fn a_gentle_dip_is_left_alone() {
        let sag = |x: f64, _y: f64| Some(100. - (1. - ((x - 50.) / 20.).powi(2)).max(0.));
        assert!(find(&straight(), &sag).is_empty());
    }
}
