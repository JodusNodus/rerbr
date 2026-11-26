//! Low vegetation beside the road from the point cloud: bushes, hedges and scrub of 0.5-3 m.
//!
//! SPW's classes keep it apart from the trees (`notes/track-maker.md`): class 4 (high vegetation) starts at about 2 m
//! above ground and trees are placed from 3 m ([`crate::trees::MIN_HEIGHT`]), while the returns of 0.3 to 2.5 m are class
//! 0 (unclassified), sparse (0.1-0.6 per m², leaf-off flights). A shrub is a local maximum of the density of those
//! returns on a 1 m grid:
//! - Evidence: class 0 returns 0.5-3 m above the ground ([`trees`]' class-2 ground), and class 4 returns under 3 m
//!   where no class-4 return reaches [`TREE_HEIGHT`] within a metre (an isolated low crown; under a tree they are its
//!   branches, which the tree is drawn with).
//! - Seeds: cells whose disc of [`DISC`] m holds at least [`MIN_RETURNS`] returns, densest first, at least [`SPACING`] m
//!   apart. Not where a building (class 1) or water (class 9) return lies within [`BUILT_REACH`] m, nor where the
//!   returns lie along a line (fence, wall, cable: [`MAX_ELONGATION`]).
//! - Size: height the highest evidence within 1.5 m, radius from it. No randomness: the same points give the same shrubs.
use crate::lidar::{self, Point};
use crate::trees::{Grid, Ground, Kind, TreePlacement};

/// Evidence reaches this far (m) above the ground; trees begin where it ends.
pub const MAX_HEIGHT: f32 = 3.;
/// Returns under this height (m) above the ground are the ground's.
pub const MIN_HEIGHT: f32 = 0.5;
/// A class-4 return counts only if no class-4 return this high lies within a metre.
const TREE_HEIGHT: f32 = 3.5;
/// The seed's disc radius (m) in which returns are counted.
const DISC: f64 = 2.;
/// Returns in the disc for a shrub (about 0.25 per m²).
pub const MIN_RETURNS: u32 = 3;
/// Least distance (m) between shrubs.
pub const SPACING: f64 = 2.;
/// A building or water return within this many metres cancels a seed.
const BUILT_REACH: f64 = 3.;
/// Ratio of the long to the short axis of the returns within [`LINE_DISC`] m above which they are a line.
const MAX_ELONGATION: f64 = 4.;
const LINE_DISC: f64 = 3.;
const CELL: f64 = 1.;

struct Evidence {
    e: f64,
    n: f64,
    h: f32,
}

/// The shrubs whose seeds lie in `core` (`[e0, n0, e1, n1]`) from `points` (which should reach 15 m beyond it).
pub fn detect(
    points: &[Point],
    core: [f64; 4],
    margin: f64,
    fallback: Option<&dyn Fn(f64, f64) -> Option<f64>>,
) -> Vec<TreePlacement> {
    let area = [core[0] - margin, core[1] - margin, core[2] + margin, core[3] + margin];
    let ground = Ground::new(points, area);
    let ground_at = |e: f64, n: f64| match &ground {
        Some(g) => Some(g.height(e, n)),
        None => fallback.and_then(|f| f(e, n)),
    };
    let grid = Grid::new(area, CELL);
    let (nx, ny) = (grid.nx, grid.ny);
    let mut tall = vec![f32::MIN; nx * ny];
    let mut built = vec![false; nx * ny];
    let mut low: Vec<(usize, Evidence)> = Vec::new();
    let mut class4: Vec<(usize, Evidence)> = Vec::new();
    for p in points {
        let Some(i) = grid.index(p.e, p.n) else { continue };
        if matches!(p.class, lidar::OFF_GROUND | lidar::WATER) {
            built[i] = true;
            continue;
        }
        let Some(g) = ground_at(p.e, p.n) else { continue };
        let h = p.z - g as f32;
        match p.class {
            lidar::UNCLASSIFIED if (MIN_HEIGHT..=MAX_HEIGHT).contains(&h) => {
                low.push((i, Evidence { e: p.e, n: p.n, h }))
            }
            lidar::HIGH_VEGETATION => {
                tall[i] = tall[i].max(h);
                if (MIN_HEIGHT..=MAX_HEIGHT).contains(&h) {
                    class4.push((i, Evidence { e: p.e, n: p.n, h }));
                }
            }
            _ => {}
        }
    }
    let near = |i: usize, r: isize| {
        let (x, y) = ((i % nx) as isize, (i / nx) as isize);
        (-r..=r)
            .flat_map(move |dy| (-r..=r).map(move |dx| (x + dx, y + dy)))
            .filter(move |&(u, v)| u >= 0 && v >= 0 && (u as usize) < nx && (v as usize) < ny)
            .map(move |(u, v)| v as usize * nx + u as usize)
    };
    let mut evidence: Vec<(usize, Evidence)> = low
        .into_iter()
        .chain(class4.into_iter().filter(|(i, _)| !near(*i, 1).any(|j| tall[j] >= TREE_HEIGHT)))
        .collect();
    // Evidence by cell: `start[i]..start[i + 1]` indexes `sorted`.
    evidence.sort_by_key(|(i, _)| *i);
    let mut start = vec![0u32; nx * ny + 1];
    for (i, _) in &evidence {
        start[i + 1] += 1;
    }
    for i in 0..nx * ny {
        start[i + 1] += start[i];
    }
    let sorted: Vec<Evidence> = evidence.into_iter().map(|(_, p)| p).collect();
    let in_cell = |i: usize| &sorted[start[i] as usize..start[i + 1] as usize];
    let within = |e: f64, n: f64, r: f64| {
        let c = grid.index(e, n);
        let reach = r.ceil() as isize;
        c.into_iter()
            .flat_map(move |c| near(c, reach))
            .flat_map(in_cell)
            .filter(move |p| (p.e - e).hypot(p.n - n) <= r)
            .collect::<Vec<_>>()
    };
    let mut seeds: Vec<(u32, usize)> = (0..nx * ny)
        .filter(|&i| !in_cell(i).is_empty() || near(i, 1).any(|j| !in_cell(j).is_empty()))
        .filter_map(|i| {
            let (e, n) = grid.centre(i);
            let count = within(e, n, DISC).len() as u32;
            (count >= MIN_RETURNS).then_some((count, i))
        })
        .collect();
    seeds.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out: Vec<TreePlacement> = Vec::new();
    let mut taken = vec![false; nx * ny];
    let spacing = (SPACING / CELL).ceil() as isize;
    for (_, i) in seeds {
        let (e, n) = grid.centre(i);
        if e < core[0] || e >= core[2] || n < core[1] || n >= core[3] || taken[i] {
            continue;
        }
        let reach = (BUILT_REACH / CELL).ceil() as isize;
        if near(i, reach).any(|j| built[j]) {
            continue;
        }
        let around = within(e, n, LINE_DISC);
        if elongation(&around) > MAX_ELONGATION {
            continue;
        }
        let Some(g) = ground_at(e, n) else { continue };
        for j in near(i, spacing - 1) {
            taken[j] = true;
        }
        let top = within(e, n, 1.5).iter().map(|p| p.h).fold(MIN_HEIGHT, f32::max);
        let height = f64::from(top).clamp(0.6, f64::from(MAX_HEIGHT));
        out.push(TreePlacement {
            e,
            n,
            ground_z: g,
            height,
            crown_radius: (0.6 + 0.45 * height).clamp(0.9, 1.8),
            kind: Kind::Shrub,
        });
    }
    out
}

/// Long axis over short axis of the returns' spread (2 for fewer than four returns: no verdict).
fn elongation(points: &[&Evidence]) -> f64 {
    if points.len() < 4 {
        return 1.;
    }
    let n = points.len() as f64;
    let (me, mn) = (points.iter().map(|p| p.e).sum::<f64>() / n, points.iter().map(|p| p.n).sum::<f64>() / n);
    let (mut see, mut snn, mut sen) = (0., 0., 0.);
    for p in points {
        let (de, dn) = (p.e - me, p.n - mn);
        (see, snn, sen) = (see + de * de, snn + dn * dn, sen + de * dn);
    }
    let half = (see + snn) / 2.;
    let spread = ((see - snn) / 2.).hypot(sen);
    let (long, short) = (half + spread, (half - spread).max(1e-9));
    (long / short).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: [f64; 2] = [250_000., 120_000.];

    /// Flat ground (class 2) with a bush of unclassified returns, and a fence line.
    fn cloud(bush: Option<[f64; 2]>, fence: bool, roof: bool) -> Vec<Point> {
        let mut points = Vec::new();
        for i in 0..100 {
            for j in 0..100 {
                points.push(Point {
                    e: ORIGIN[0] + f64::from(i) + 0.5,
                    n: ORIGIN[1] + f64::from(j) + 0.5,
                    z: 300.,
                    class: lidar::GROUND,
                    intensity: 0,
                });
            }
        }
        if let Some([e, n]) = bush {
            for k in 0..40 {
                let (a, r) = (f64::from(k) * 2.4, 0.2 + 1.2 * f64::from(k % 7) / 7.);
                points.push(Point {
                    e: e + r * a.cos(),
                    n: n + r * a.sin(),
                    z: 300. + 0.6 + 1.4 * f64::from(k % 5) as f32 / 5.,
                    class: lidar::UNCLASSIFIED,
                    intensity: 0,
                });
            }
        }
        if fence {
            for k in 0..60 {
                points.push(Point {
                    e: ORIGIN[0] + 20. + f64::from(k) * 0.3,
                    n: ORIGIN[1] + 70.,
                    z: 301.1,
                    class: lidar::UNCLASSIFIED,
                    intensity: 0,
                });
            }
        }
        if roof {
            for k in 0..30 {
                points.push(Point {
                    e: ORIGIN[0] + 75. + f64::from(k) * 0.1,
                    n: ORIGIN[1] + 25.5,
                    z: 306.,
                    class: lidar::OFF_GROUND,
                    intensity: 0,
                });
            }
        }
        points
    }

    fn core() -> [f64; 4] {
        [ORIGIN[0] + 10., ORIGIN[1] + 10., ORIGIN[0] + 90., ORIGIN[1] + 90.]
    }

    #[test]
    fn a_blob_of_low_returns_is_a_shrub_and_a_fence_line_is_not() {
        let bush = [ORIGIN[0] + 40., ORIGIN[1] + 30.];
        let shrubs = detect(&cloud(Some(bush), true, false), core(), 15., None);
        // A 2.4 m wide bush holds a few seeds 2 m apart, all on it; the fence has none.
        assert!(!shrubs.is_empty() && shrubs.len() <= 4, "{shrubs:?}");
        for s in &shrubs {
            assert!((s.e - bush[0]).hypot(s.n - bush[1]) < 2.5 && s.kind == Kind::Shrub, "{s:?}");
            assert!((s.height - 1.7).abs() < 0.4 && (s.ground_z - 300.).abs() < 0.1, "{s:?}");
        }
        assert!(detect(&cloud(None, true, false), core(), 15., None).is_empty());
    }

    #[test]
    fn a_bush_beside_a_roof_is_dropped() {
        let bush = [ORIGIN[0] + 76., ORIGIN[1] + 26.];
        assert!(detect(&cloud(Some(bush), false, true), core(), 15., None).is_empty());
    }
}
