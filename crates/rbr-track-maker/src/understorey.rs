//! Understorey seeded under the woods' crowns where the point cloud has none. [`crate::shrubs`] places a shrub from the
//! LiDAR's low returns, which are sparse under a leaf-off canopy (Chevron km 7.5-12.5: one shrub in about 20 m² against the
//! video's brambles, bracken, saplings and holly standing between every pair of trunks). The fill is a jittered grid
//! over the crowns of [`litter::wood_trees`] (the same test as the leaf litter's), near the road where the eye sees it,
//! thinning out to [`REACH`]: a mix of low brambles and bracken, saplings and holly, and a few tall scrub. They are
//! shrubs with `fill: true`, which the tree set draws in bracken brown when low. No randomness but a hash of the grid cell.
use crate::litter;
use crate::trees::{Kind, TreePlacement};
use std::collections::{HashMap, HashSet};

/// Grid spacing (m) and the most a seed is jittered, either way.
const STEP: f64 = 2.2;
const JITTER: f64 = 0.6;
/// Nearest (m) to the line, and the reach (m) where the fill has thinned out to nothing; full up to [`FULL`].
pub const CLEARANCE: f64 = 4.;
pub const REACH: f64 = 28.;
const FULL: f64 = 14.;
/// Share of the grid's seeds kept where the fill is full.
const KEEP: f64 = 0.55;
/// No fill within this distance (m) of a shrub that stands.
const SPARE: f64 = 1.6;
/// A seed lies under a crown when it is within this share of a wood tree's radius, and within [`EDGE`] more metres of it
/// where it is within [`EDGE_REACH`] of the line (scrub at the wood's edge along the road, where the eye is).
const UNDER: f64 = 1.0;
const EDGE: f64 = 3.;
const EDGE_REACH: f64 = 14.;
/// A size class: cumulative share, height range (m) before the draw's growth, radius range (m).
type Size = (f64, (f64, f64), (f64, f64));
const SIZES: [Size; 3] =
    [(0.5, (0.5, 0.85), (0.9, 1.2)), (0.85, (0.95, 1.5), (1.0, 1.4)), (1., (1.6, 2.3), (1.1, 1.5))];

/// A splitmix64 step on a grid cell.
pub(crate) fn hash(i: i64, j: i64) -> u64 {
    let mut z = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Segments of a line in 16 m buckets, for the distance to it.
struct LineIndex<'a> {
    line: &'a [[f64; 2]],
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl<'a> LineIndex<'a> {
    const CELL: f64 = 16.;
    fn new(line: &'a [[f64; 2]]) -> Self {
        let key = |p: [f64; 2]| ((p[0] / Self::CELL).floor() as i64, (p[1] / Self::CELL).floor() as i64);
        let mut cells = HashMap::<(i64, i64), Vec<usize>>::new();
        for (k, w) in line.windows(2).enumerate() {
            let steps = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / (Self::CELL / 2.)).ceil().max(1.) as usize;
            let keys: HashSet<_> = (0..=steps)
                .map(|s| {
                    let f = s as f64 / steps as f64;
                    key([w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f])
                })
                .collect();
            for c in keys {
                cells.entry(c).or_default().push(k);
            }
        }
        Self { line, cells }
    }

    /// The distance to the line if it is within a cell of the point (else infinity).
    fn distance(&self, e: f64, n: f64) -> f64 {
        let (cx, cy) = ((e / Self::CELL).floor() as i64, (n / Self::CELL).floor() as i64);
        let mut best = f64::INFINITY;
        for c in (cx - 1..=cx + 1).flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y))) {
            for &k in self.cells.get(&c).into_iter().flatten() {
                best = best.min(crate::trees::distance_to(&self.line[k..k + 2], e, n));
            }
        }
        best
    }
}

/// The understorey shrubs for the woods of `trees` within [`REACH`] of `line`, clear of the shrubs already in `trees`.
pub fn fill(trees: &[TreePlacement], line: &[[f64; 2]]) -> Vec<TreePlacement> {
    let wood = litter::wood_trees(trees);
    let index = LineIndex::new(line);
    let cell = |v: f64| (v / STEP).floor() as i64;
    // Grid cells a crown touches, and the crowns by 16 m bucket.
    let mut cells = HashSet::<(i64, i64)>::new();
    let mut crowns = HashMap::<(i64, i64), Vec<&TreePlacement>>::new();
    for &t in &wood {
        let r = t.crown_radius * UNDER + EDGE;
        for i in cell(t.e - r)..=cell(t.e + r) {
            for j in cell(t.n - r)..=cell(t.n + r) {
                cells.insert((i, j));
            }
        }
        crowns.entry(((t.e / 16.).floor() as i64, (t.n / 16.).floor() as i64)).or_default().push(t);
    }
    let mut shrubs = HashMap::<(i64, i64), Vec<[f64; 2]>>::new();
    for t in trees.iter().filter(|t| t.kind == Kind::Shrub) {
        shrubs.entry((cell(t.e), cell(t.n))).or_default().push([t.e, t.n]);
    }
    let crowded = |e: f64, n: f64| {
        let (x, y) = (cell(e), cell(n));
        (x - 1..=x + 1)
            .flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j)))
            .filter_map(|c| shrubs.get(&c))
            .flatten()
            .any(|p| (p[0] - e).hypot(p[1] - n) < SPARE)
    };
    let mut seeds: Vec<_> = cells.into_iter().collect();
    seeds.sort_unstable();
    let mut out: Vec<TreePlacement> = Vec::new();
    for (i, j) in seeds {
        let h = hash(i, j);
        let unit = |shift: u32| ((h >> shift) & 0xFFFF) as f64 / 65_536.;
        let (e, n) = (
            (i as f64 + 0.5) * STEP + JITTER * (2. * unit(0) - 1.),
            (j as f64 + 0.5) * STEP + JITTER * (2. * unit(16) - 1.),
        );
        let d = index.distance(e, n);
        if !(CLEARANCE..REACH).contains(&d) {
            continue;
        }
        let keep = KEEP * if d <= FULL { 1. } else { (REACH - d) / (REACH - FULL) };
        if unit(32) >= keep || crowded(e, n) {
            continue;
        }
        let (kx, ky) = ((e / 16.).floor() as i64, (n / 16.).floor() as i64);
        let Some(tree) = (kx - 1..=kx + 1)
            .flat_map(|x| (ky - 1..=ky + 1).map(move |y| (x, y)))
            .filter_map(|c| crowns.get(&c))
            .flatten()
            .find(|t| (t.e - e).hypot(t.n - n) <= t.crown_radius * UNDER + if d <= EDGE_REACH { EDGE } else { 0. })
        else {
            continue;
        };
        // Taller towards the road.
        let pick = if d <= EDGE_REACH { 1. - (1. - unit(48)).powf(1.6) } else { unit(48) };
        let &(_, (h0, h1), (r0, r1)) = SIZES.iter().find(|s| pick < s.0).unwrap_or(&SIZES[2]);
        let k = ((h >> 20) & 0xFFFF) as f64 / 65_536.;
        out.push(TreePlacement {
            e,
            n,
            ground_z: tree.ground_z,
            height: h0 + (h1 - h0) * k,
            crown_radius: r0 + (r1 - r0) * (1. - k),
            kind: Kind::Shrub,
            fill: true,
            cover: Default::default(),
            species: Default::default(),
            source: crate::trees::Source::Understorey,
            hand_kind: false,
            leaves: None,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(e: f64, n: f64) -> TreePlacement {
        TreePlacement {
            e,
            n,
            ground_z: 5.,
            height: 15.,
            crown_radius: 4.,
            kind: Kind::Broadleaf,
            fill: false,
            cover: Default::default(),
            species: Default::default(),
            source: crate::trees::Source::Lidar,
            hand_kind: false,
            leaves: None,
        }
    }

    #[test]
    fn a_wood_gets_understorey_near_the_road_and_a_lone_tree_and_the_road_edge_none() {
        let line = [[0., 0.], [200., 0.]];
        let mut trees: Vec<_> =
            (0..8).flat_map(|i| (0..3).map(move |j| tree(40. + 4. * f64::from(i), 10. + 4. * f64::from(j)))).collect();
        // A lone tree and a wood 100 m off the road.
        trees.push(tree(150., 15.));
        trees.extend((0..8).flat_map(|i| (0..3).map(move |j| tree(40. + 4. * f64::from(i), 100. + 4. * f64::from(j)))));
        let under = fill(&trees, &line);
        assert!(under.len() > 20, "{}", under.len());
        for s in &under {
            assert!(s.kind == Kind::Shrub && s.fill && (4. ..32.).contains(&s.n.abs()), "{s:?}");
            // Under the crowns, or within the edge's 3 m of them.
            assert!((33. ..79.).contains(&s.e) && s.ground_z == 5., "{s:?}");
            assert!((0.5..2.4).contains(&s.height), "{s:?}");
        }
        assert_eq!(fill(&trees, &line).len(), under.len());
        // A shrub that stands keeps its place clear.
        let mut with = trees.clone();
        with.push(TreePlacement { kind: Kind::Shrub, ..tree(52., 14.) });
        assert!(fill(&with, &line).iter().all(|s| (s.e - 52.).hypot(s.n - 14.) >= SPARE));
    }
}
