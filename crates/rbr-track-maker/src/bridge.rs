//! Bridges the terrain lacks: a ground-only model (bare earth) drops the deck, so the road falls into the stream and
//! climbs out (4 m over 24 m at Chevron's 9.4 km, OSM's bridge way 342138355). Along the line the ground is the
//! road's height every [`STEP`]; a dip deeper than [`DEPTH`] under a straight chord no longer than [`SPAN`] is a
//! bridge, and the ground across it is raised to the chord, the road's width wide, with 1:1 sides down to the ground.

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

/// A deck: its middle line with the deck's height as `z`, and its half width.
#[derive(Clone, Debug, PartialEq)]
pub struct Bridge {
    pub deck: Line,
    pub half: f64,
    /// The deck's greatest height over the ground, metres.
    pub depth: f64,
}

impl Bridge {
    /// Where the deck starts and ends along `line`, metres.
    pub fn along(&self, line: &Line) -> (f64, f64) {
        let first = self.deck.points[0];
        let last = self.deck.points[self.deck.points.len() - 1];
        (project(line, first).0, project(line, last).0)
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
    fn a_gentle_dip_is_left_alone() {
        let sag = |x: f64, _y: f64| Some(100. - (1. - ((x - 50.) / 20.).powi(2)).max(0.));
        assert!(find(&straight(), &sag).is_empty());
    }
}
