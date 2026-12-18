//! The tyre kinds' treads (ours): each a pitch that repeats round the tyre, of raised blocks and ribs over a floor.
//!
//! A piece is laid out in the band's own coordinates: `v` across it (1 the outer shoulder's end, -1 the inner's, the
//! tread's edges near 0.9) and `u` along it in pitches, rising towards the front over the top of the tyre. A
//! directional tread sweeps back from its middle (`u` falls as `|v|` grows), so its point leads over the top, as a
//! rain tyre is fitted. The designs are generic rally treads, not a maker's: a cut slick, an intermediate and a rain
//! tyre for tarmac, block treads opening up from the dry to the wet gravel tyre, and a narrow studded snow tyre.

use super::section::Shape;
use super::Kind;

/// One raised piece of the tread: its two edges along `u` at rising places `v`, each `[v, u0, u1]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stations: Vec<[f32; 3]>,
    /// A rib that runs round the tyre: its `u` edges are the pitch's own, and it has walls only along them.
    pub ring: bool,
}

/// A kind's tread.
#[derive(Debug, Clone, PartialEq)]
pub struct Tread {
    /// The pitch's length round the tyre, m (the nearest whole count is fitted).
    pub pitch: f32,
    /// The grooves' depth, m.
    pub depth: f32,
    pub shape: Shape,
    pub blocks: Vec<Block>,
    /// The studs' places on the pitch, `[u, v]`.
    pub studs: Vec<[f32; 2]>,
    /// The sipes' spacing across a block, m; 0 none.
    pub sipes: f32,
}

impl Tread {
    /// Whether `(u, v)` of the pitch is on a piece, and how far inside its nearest edge, m (negative outside, by the
    /// nearest piece), with the pitch `pitch` m long and the band `band_half` m to each side.
    pub fn inside(&self, u: f32, v: f32, pitch: f32, band_half: f32) -> f32 {
        let mut best = f32::MIN;
        for block in &self.blocks {
            let first = block.stations[0][0];
            let last = block.stations[block.stations.len() - 1][0];
            let k = block.stations.partition_point(|s| s[0] < v).clamp(1, block.stations.len() - 1);
            let (a, b) = (block.stations[k - 1], block.stations[k]);
            let t = ((v - a[0]) / (b[0] - a[0]).max(1e-6)).clamp(0.0, 1.0);
            let across = (v - first).min(last - v) * band_half;
            let along = if block.ring {
                f32::MAX
            } else {
                let (u0, u1) = (a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t);
                // The piece's nearest copy round the tyre.
                let middle = (u0 + u1) / 2.0;
                let du = u - middle - (u - middle).round();
                ((u1 - u0) / 2.0 - du.abs()) * pitch
            };
            best = best.max(across.min(along));
        }
        best
    }
}

/// A rib round the tyre from `v0` to `v1`.
fn ring(v0: f32, v1: f32) -> Block {
    Block { stations: vec![[v0, 0.0, 1.0], [v1, 0.0, 1.0]], ring: true }
}

/// A block from `v0` to `v1`, `fill` of the pitch long, its middle at `lead(v)` pitches, in `steps` spans.
fn block(v0: f32, v1: f32, fill: f32, steps: usize, lead: impl Fn(f32) -> f32) -> Block {
    let stations = (0..=steps)
        .map(|k| {
            let v = v0 + (v1 - v0) * k as f32 / steps as f32;
            [v, lead(v) - fill / 2.0, lead(v) + fill / 2.0]
        })
        .collect();
    Block { stations, ring: false }
}

/// `block` and its twin on the tyre's other half, `shift` pitches on.
fn both(block: Block, shift: f32) -> [Block; 2] {
    let stations = block.stations.iter().rev().map(|[v, u0, u1]| [-v, u0 + shift, u1 + shift]).collect();
    let twin = Block { stations, ring: block.ring };
    [block, twin]
}

/// The tread of `kind`.
pub fn tread(kind: Kind) -> Tread {
    match kind {
        // A cut slick: three wide ribs between two grooves, and short slots sweeping back through the shoulders.
        Kind::TarmacDry => {
            let sweep = |v: f32| -0.55 * (v.abs() - 0.6);
            let mut blocks = vec![ring(-0.25, 0.25)];
            blocks.extend(both(ring(0.3, 0.6), 0.0));
            blocks.extend(both(block(0.6, 1.0, 0.9, 2, sweep), 0.5));
            Tread {
                pitch: 0.07,
                depth: 0.0035,
                shape: Shape { tread: 0.86, crown: 0.004, square: 0.5, wrap: 0.012 },
                blocks,
                studs: Vec::new(),
                sipes: 0.0,
            }
        }
        // An intermediate: a middle groove and one each side, the ribs between cut into blocks that sweep back.
        Kind::TarmacDamp => {
            let sweep = |v: f32| -0.9 * v.abs().powf(1.2);
            let mut blocks = Vec::new();
            blocks.extend(both(block(0.035, 0.44, 0.84, 3, sweep), 0.5));
            blocks.extend(both(block(0.5, 1.0, 0.84, 3, sweep), 0.5));
            Tread {
                pitch: 0.052,
                depth: 0.005,
                shape: Shape { tread: 0.86, crown: 0.004, square: 0.5, wrap: 0.012 },
                blocks,
                studs: Vec::new(),
                sipes: 0.0,
            }
        }
        // A rain tyre: deep channels sweeping far back from a middle groove.
        Kind::TarmacWet => {
            let sweep = |v: f32| -1.4 * v.abs().powf(1.3);
            let mut blocks = Vec::new();
            blocks.extend(both(block(0.05, 0.5, 0.66, 4, sweep), 0.5));
            blocks.extend(both(block(0.57, 1.0, 0.66, 4, sweep), 0.5));
            Tread {
                pitch: 0.044,
                depth: 0.0075,
                shape: Shape { tread: 0.86, crown: 0.005, square: 0.45, wrap: 0.014 },
                blocks,
                studs: Vec::new(),
                sipes: 0.008,
            }
        }
        // Gravel: five rows of blocks, the rows a half pitch apart, tighter for the dry tyre.
        Kind::GravelDry | Kind::GravelDamp => {
            let (fill, depth) = if kind == Kind::GravelDry { (0.72, 0.009) } else { (0.64, 0.0105) };
            let slant = |v: f32| 0.22 * (v.abs() - 0.39);
            let mut blocks = vec![block(-0.15, 0.15, fill, 1, |_| 0.0)];
            blocks.extend(both(block(0.23, 0.55, fill, 1, |v| 0.5 + slant(v)), 0.0));
            blocks.extend(both(block(0.63, 1.0, fill - 0.04, 2, |_| 0.0), 0.0));
            Tread {
                pitch: 0.04,
                depth,
                shape: Shape { tread: 0.82, crown: 0.006, square: 0.8, wrap: 0.022 },
                blocks,
                studs: Vec::new(),
                sipes: 0.0,
            }
        }
        // The wet gravel tyre: fewer, larger blocks far apart, sweeping back to clear mud.
        Kind::GravelWet => {
            let sweep = |v: f32| -0.6 * v.abs();
            let mut blocks = Vec::new();
            blocks.extend(both(block(0.04, 0.5, 0.56, 2, sweep), 0.5));
            blocks.extend(both(block(0.58, 1.0, 0.52, 2, |v| 0.5 + sweep(v)), 0.5));
            Tread {
                pitch: 0.05,
                depth: 0.012,
                shape: Shape { tread: 0.82, crown: 0.006, square: 0.8, wrap: 0.024 },
                blocks,
                studs: Vec::new(),
                sipes: 0.0,
            }
        }
        // Snow: six rows of small siped blocks in a zigzag, a stud on every second row's.
        Kind::Snow => {
            let inner = |v: f32| -0.5 * v.abs();
            let middle = |v: f32| 0.32 + 0.6 * (v.abs() - 0.36);
            let mut blocks = Vec::new();
            blocks.extend(both(block(0.03, 0.3, 0.62, 2, inner), 0.5));
            blocks.extend(both(block(0.36, 0.63, 0.62, 2, middle), 0.5));
            blocks.extend(both(block(0.69, 1.0, 0.6, 2, |_| 0.0), 0.5));
            let studs = vec![[middle(0.5), 0.5], [middle(0.5) + 0.5, -0.5], [0.0, 0.8], [0.5, -0.8]];
            Tread {
                pitch: 0.034,
                depth: 0.01,
                shape: Shape { tread: 0.8, crown: 0.008, square: 0.6, wrap: 0.018 },
                blocks,
                studs,
                sipes: 0.006,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tread_is_laid_out_inside_the_band_with_grooves_between_its_pieces() {
        for kind in Kind::ALL {
            let tread = tread(kind);
            assert!(!tread.blocks.is_empty() && tread.depth > 0.002 && tread.pitch > 0.02, "{kind:?}");
            for block in &tread.blocks {
                assert!(block.stations.len() >= 2, "{kind:?}");
                assert!(block.stations.windows(2).all(|w| w[0][0] < w[1][0]), "{kind:?}: v rises");
                assert!(block.stations.iter().all(|s| s[0].abs() <= 1.0 && s[1] < s[2] && s[2] - s[1] <= 1.0));
            }
            // Open floor somewhere on the pitch, and raised rubber somewhere.
            let (mut floor, mut top) = (0, 0);
            for i in 0..40 {
                for j in 0..80 {
                    let inside = tread.inside(i as f32 / 40.0, j as f32 / 40.0 - 1.0, tread.pitch, 0.11);
                    if inside > 0.0 {
                        top += 1;
                    } else {
                        floor += 1;
                    }
                }
            }
            let share = top as f32 / (top + floor) as f32;
            let range = if kind.class() == "tarmac" { 0.55..0.95 } else { 0.3..0.7 };
            assert!(range.contains(&share), "{kind:?}: {share} of the band is raised");
            // The studs sit on blocks.
            for [u, v] in &tread.studs {
                assert!(tread.inside(*u, *v, tread.pitch, 0.11) > 0.002, "{kind:?}: stud at {u} {v}");
            }
        }
    }

    #[test]
    fn the_treads_are_the_same_on_both_halves() {
        for kind in Kind::ALL {
            let tread = tread(kind);
            let rings = tread.blocks.iter().filter(|b| b.ring).count();
            let blocks = tread.blocks.len() - rings;
            let outer = tread.blocks.iter().filter(|b| b.stations[0][0] > 0.0).count();
            let inner = tread.blocks.iter().filter(|b| b.stations[b.stations.len() - 1][0] < 0.0).count();
            assert_eq!(outer, inner, "{kind:?}");
            assert!(blocks + rings >= 3, "{kind:?}");
        }
    }
}
