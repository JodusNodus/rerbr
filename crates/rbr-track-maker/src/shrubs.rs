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
//!   returns lie along a line ([`MAX_ELONGATION`]) too thin to be a hedge (fence, cable, a flight line's stray returns:
//!   under [`HEDGE_RETURNS`] in the disc). A dense line is a hedge: shrubs on the returns' mean [`HEDGE_SPACING`] m
//!   apart, which overlap into a row.
//! - Size: height the highest evidence within 1.5 m, radius from it. No randomness: the same points give the same shrubs.
use crate::lidar::{self, Point};
use crate::trees::{Grid, Ground, Kind, TreePlacement};
use rbr_btb_writer::road::Line;

/// Evidence reaches this far (m) above the ground; trees begin where it ends.
pub const MAX_HEIGHT: f32 = 3.;
/// Returns under this height (m) above the ground are the ground's.
pub const MIN_HEIGHT: f32 = 0.5;
/// A tree's return: class-4 returns this high within [`UNDER_REACH`] cells make a cell "under a crown".
const TREE_HEIGHT: f32 = 3.5;
/// Under a crown the low returns count from this height (m) above the ground.
const UNDER_MIN_HEIGHT: f32 = 0.3;
const UNDER_REACH: isize = 2;
/// A wood: this share of the cells within this many cells (1 m) are under a crown.
const WOOD_SHARE: f32 = 0.5;
const WOOD_REACH: usize = 5;
/// A wood's understorey (`fill`) is kept within this many metres of the line: deeper in it hides behind the trunks and
/// costs triangles all the same.
pub const UNDERSTOREY_REACH: f64 = 28.;
/// Under a crown, class-4 returns count up to this height (m) only: above it they are the crown's lowest branches.
const UNDER_MAX_HEIGHT: f32 = 2.6;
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
/// A line is a hedge, not a fence, wire or a flight line's stray returns, when [`LINE_DISC`] m around holds this many
/// returns (a clipped hedge gives 60-160 there, the strays 5-15: `notes/track-maker.md`).
pub const HEDGE_RETURNS: usize = 30;
/// ... and a hedge's returns average at least this height (m): a wire fence's lie under it (Chevron km 0.45: a roadside
/// fence of 31 returns averaging 0.6 m with a spread of 0.07 m; hedges average 1.0-3 m, 97 % of 572 seeds in the first 0.7 km).
pub const HEDGE_MIN_MEAN: f32 = 0.8;
/// Least distance (m) between the shrubs of a hedge: they overlap into a row.
pub const HEDGE_SPACING: f64 = 0.9;
/// A hedge shrub sits on the mean of the returns within this many metres of its seed.
const HEDGE_SNAP: f64 = 1.5;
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
            lidar::UNCLASSIFIED if (UNDER_MIN_HEIGHT..=MAX_HEIGHT).contains(&h) => {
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
    // In a wood the returns of 0.3-3 m under the crowns are the understorey (brambles, bracken, saplings, holly), class 0
    // or 4. Elsewhere class 4 is kept only where no crown stands within a metre (else they are its branches) and class 0
    // from 0.5 m.
    let wood = wood_cells(&tall, nx, ny);
    let under = |i: usize| near(i, UNDER_REACH).any(|j| tall[j] >= TREE_HEIGHT);
    let mut evidence: Vec<(usize, Evidence)> = low
        .into_iter()
        .filter(|(i, p)| p.h >= MIN_HEIGHT || (wood[*i] && under(*i)))
        .chain(class4.into_iter().filter(|(i, p)| {
            if wood[*i] {
                p.h <= UNDER_MAX_HEIGHT
            } else {
                !near(*i, 1).any(|j| tall[j] >= TREE_HEIGHT)
            }
        }))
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
    let mut placed = SpatialIndex::default();
    let mut hedges: Vec<(u32, usize)> = Vec::new();
    for (count, i) in seeds {
        let (e, n) = grid.centre(i);
        if e < core[0] || e >= core[2] || n < core[1] || n >= core[3] || placed.any_within(e, n, SPACING) {
            continue;
        }
        let reach = (BUILT_REACH / CELL).ceil() as isize;
        if near(i, reach).any(|j| built[j]) {
            continue;
        }
        let around = within(e, n, LINE_DISC);
        if elongation(&around) > MAX_ELONGATION {
            let mean = around.iter().map(|p| p.h).sum::<f32>() / around.len().max(1) as f32;
            if around.len() >= HEDGE_RETURNS && mean >= HEDGE_MIN_MEAN {
                hedges.push((count, i));
            }
            continue;
        }
        let Some(g) = ground_at(e, n) else { continue };
        placed.insert(e, n);
        let top = within(e, n, 1.5).iter().map(|p| p.h).fold(MIN_HEIGHT, f32::max);
        let height = f64::from(top).clamp(0.6, f64::from(MAX_HEIGHT));
        out.push(TreePlacement {
            e,
            n,
            ground_z: g,
            height,
            crown_radius: (0.6 + 0.45 * height).clamp(0.9, 1.8),
            kind: Kind::Shrub,
            // `fill` marks the understorey of a wood (drawn in bracken brown when low, `treeset`).
            fill: wood[i],
        });
    }
    // Hedges: the line seeds on the returns' mean, kept [`HEDGE_SPACING`] m from any shrub placed.
    for (_, i) in hedges {
        let (e, n) = grid.centre(i);
        let near_seed = within(e, n, HEDGE_SNAP);
        let k = near_seed.len() as f64;
        let (e, n) = (near_seed.iter().map(|p| p.e).sum::<f64>() / k, near_seed.iter().map(|p| p.n).sum::<f64>() / k);
        if e < core[0] || e >= core[2] || n < core[1] || n >= core[3] || placed.any_within(e, n, HEDGE_SPACING) {
            continue;
        }
        let Some(g) = ground_at(e, n) else { continue };
        placed.insert(e, n);
        let top = near_seed.iter().map(|p| p.h).fold(MIN_HEIGHT, f32::max);
        let height = f64::from(top).clamp(0.8, f64::from(MAX_HEIGHT));
        // Half the hedge's width (3.46 standard deviations across it) and a margin.
        let width = 3.46 * short_spread(&within(e, n, LINE_DISC));
        out.push(TreePlacement {
            e,
            n,
            ground_z: g,
            height,
            crown_radius: (0.5 * width + 0.4).clamp(0.9, 1.5),
            kind: Kind::Shrub,
            fill: false,
        });
    }
    out
}

/// A shrub standing alone in the open (no shrub within [`LONE_REACH`] m, not under a wood) and lower than this many
/// metres is a tuft of rough grass or a bank's stray returns, not a bush: Chevron's open banks (route 4.5, 4.75, 12.5 km)
/// carry such wedges where the video shows grass (the verge grass draws the tufts).
pub const LONE_HEIGHT: f64 = 1.0;
pub const LONE_REACH: f64 = 3.;
/// A wood's understorey fill within [`BANK_REACH`] m of the line is not seeded on a cut bank steeper than this (rise over
/// run across 3 m): the video's banks under the woods (route 9.75-11.0 km, right side) are bare leaf litter.
pub const BANK_SLOPE: f64 = 0.6;
pub const BANK_REACH: f64 = 10.;

/// `placements` without the lone low shrubs in the open and the understorey fill on steep banks beside the line
/// (`ground` is the terrain's height, `line` the route), and how many of each were dropped.
pub fn tidy(
    placements: Vec<TreePlacement>,
    line: &[[f64; 2]],
    ground: &dyn Fn(f64, f64) -> Option<f64>,
) -> (Vec<TreePlacement>, usize, usize) {
    let cell = |v: f64| (v / LONE_REACH).floor() as i64;
    let mut grid = std::collections::HashMap::<(i64, i64), Vec<[f64; 2]>>::new();
    for t in placements.iter().filter(|t| t.kind == Kind::Shrub) {
        grid.entry((cell(t.e), cell(t.n))).or_default().push([t.e, t.n]);
    }
    let alone = |t: &TreePlacement| {
        let (x, y) = (cell(t.e), cell(t.n));
        !(x - 1..=x + 1).flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j))).filter_map(|c| grid.get(&c)).flatten().any(
            |p| {
                let d = (p[0] - t.e).hypot(p[1] - t.n);
                d > 0. && d < LONE_REACH
            },
        )
    };
    let steep = |t: &TreePlacement| {
        let slope = |dx: f64, dy: f64| match (ground(t.e + dx, t.n + dy), ground(t.e - dx, t.n - dy)) {
            (Some(a), Some(b)) => ((a - b) / 3.).abs(),
            _ => 0.,
        };
        slope(1.5, 0.).max(slope(0., 1.5)) > BANK_SLOPE
    };
    let (mut lone, mut bank) = (0, 0);
    let kept = placements
        .into_iter()
        .filter(|t| {
            if t.kind != Kind::Shrub {
                return true;
            }
            if !t.fill && t.height < LONE_HEIGHT && alone(t) {
                lone += 1;
                return false;
            }
            if t.fill && crate::trees::distance_to(line, t.e, t.n) <= BANK_REACH && steep(t) {
                bank += 1;
                return false;
            }
            true
        })
        .collect();
    (kept, lone, bank)
}

/// A shrub's card reaches no nearer than this many metres to the paved edge: the video's verges are mown strips 1-3 m
/// wide, and a card as wide as its crown (up to 3.6 m) set 3-4 m off the line, as the LiDAR's hedges are, lay over the
/// asphalt and put the camera inside the hedge (Chevron km 10.6, 11.2, 12.7-12.95).
pub const VERGE_GAP: f64 = 1.;
/// Smallest crown radius (m) a shrub shrunk by [`VERGE_GAP`] keeps; narrower, it goes.
pub const MIN_RADIUS: f64 = 0.5;

/// `placements` with each shrub's crown radius cut so that its card stays [`VERGE_GAP`] m off the paved edge (half the
/// `line`'s width either side of it), and the shrubs that would be narrower than [`MIN_RADIUS`] dropped; how many of
/// each. Trees keep their rule ([`crate::trees::off_road`]).
pub fn clear_verge(placements: Vec<TreePlacement>, line: &Line) -> (Vec<TreePlacement>, usize, usize) {
    const CELL_SIZE: f64 = 8.;
    let cell = |v: f64| (v / CELL_SIZE).floor() as i64;
    let mut segments = std::collections::HashMap::<(i64, i64), Vec<usize>>::new();
    for (i, w) in line.points.windows(2).enumerate() {
        let (x0, x1) = (cell(w[0][0].min(w[1][0])), cell(w[0][0].max(w[1][0])));
        let (y0, y1) = (cell(w[0][1].min(w[1][1])), cell(w[0][1].max(w[1][1])));
        for x in x0..=x1 {
            for y in y0..=y1 {
                segments.entry((x, y)).or_default().push(i);
            }
        }
    }
    let (mut shrunk, mut dropped) = (0, 0);
    let kept = placements
        .into_iter()
        .filter_map(|mut t| {
            if t.kind != Kind::Shrub {
                return Some(t);
            }
            let (x, y) = (cell(t.e), cell(t.n));
            // The nearest segment within the cells around (a shrub further than one cell is clear of any road).
            let nearest = (x - 1..=x + 1)
                .flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j)))
                .filter_map(|c| segments.get(&c))
                .flatten()
                .map(|&i| {
                    let (a, b) = (line.points[i], line.points[i + 1]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let len2 = dx * dx + dy * dy;
                    let u = if len2 > 0. { (((t.e - a[0]) * dx + (t.n - a[1]) * dy) / len2).clamp(0., 1.) } else { 0. };
                    let d = (t.e - a[0] - u * dx).hypot(t.n - a[1] - u * dy);
                    (d, line.width[i] + u * (line.width[i + 1] - line.width[i]))
                })
                .min_by(|p, q| p.0.total_cmp(&q.0));
            let Some((d, width)) = nearest else { return Some(t) };
            let room = d - width / 2. - VERGE_GAP;
            if room >= t.crown_radius {
                return Some(t);
            }
            if room < MIN_RADIUS {
                dropped += 1;
                return None;
            }
            t.crown_radius = room;
            shrunk += 1;
            Some(t)
        })
        .collect();
    (kept, shrunk, dropped)
}

/// Cells of a wood: at least [`WOOD_SHARE`] of the cells within [`WOOD_REACH`] of them lie under a crown ([`TREE_HEIGHT`]).
fn wood_cells(tall: &[f32], nx: usize, ny: usize) -> Vec<bool> {
    // Summed-area table of the crown cells.
    let w = nx + 1;
    let mut sum = vec![0u32; w * (ny + 1)];
    for y in 0..ny {
        for x in 0..nx {
            sum[(y + 1) * w + x + 1] =
                u32::from(tall[y * nx + x] >= TREE_HEIGHT) + sum[y * w + x + 1] + sum[(y + 1) * w + x] - sum[y * w + x];
        }
    }
    (0..nx * ny)
        .map(|i| {
            let (x, y) = (i % nx, i / nx);
            let (x0, y0, x1, y1) = (
                x.saturating_sub(WOOD_REACH),
                y.saturating_sub(WOOD_REACH),
                (x + WOOD_REACH + 1).min(nx),
                (y + WOOD_REACH + 1).min(ny),
            );
            let crowns = sum[y1 * w + x1] + sum[y0 * w + x0] - sum[y0 * w + x1] - sum[y1 * w + x0];
            crowns as f32 >= WOOD_SHARE * ((x1 - x0) * (y1 - y0)) as f32
        })
        .collect()
}

/// Points on a 2 m hash grid, for the nearest-neighbour test.
#[derive(Default)]
struct SpatialIndex(std::collections::HashMap<(i64, i64), Vec<[f64; 2]>>);

impl SpatialIndex {
    const CELL: f64 = 2.;
    fn key(e: f64, n: f64) -> (i64, i64) {
        ((e / Self::CELL).floor() as i64, (n / Self::CELL).floor() as i64)
    }
    fn insert(&mut self, e: f64, n: f64) {
        self.0.entry(Self::key(e, n)).or_default().push([e, n]);
    }
    fn any_within(&self, e: f64, n: f64, r: f64) -> bool {
        let ((x0, y0), (x1, y1)) = (Self::key(e - r, n - r), Self::key(e + r, n + r));
        (x0..=x1)
            .flat_map(|x| (y0..=y1).map(move |y| (x, y)))
            .any(|k| self.0.get(&k).is_some_and(|v| v.iter().any(|p| (p[0] - e).hypot(p[1] - n) < r)))
    }
}

/// The standard deviation (m) of the returns across their long axis, 0 for fewer than four.
fn short_spread(points: &[&Evidence]) -> f64 {
    axes(points).map_or(0., |(_, short)| short)
}

/// Long axis over short axis of the returns' spread (1 for fewer than four returns: no verdict).
fn elongation(points: &[&Evidence]) -> f64 {
    axes(points).map_or(1., |(long, short)| long / short.max(1e-3))
}

/// The standard deviations (m) of the returns along their long and short axes.
fn axes(points: &[&Evidence]) -> Option<(f64, f64)> {
    if points.len() < 4 {
        return None;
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
    let (long, short) = (half + spread, (half - spread).max(0.));
    Some(((long / n).sqrt(), (short / n).sqrt()))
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

    /// A clipped hedge (0.6 m wide, 1.5 m tall, 10 returns a metre) and a thin run of strays (one a metre).
    fn lines(hedge: bool, strays: bool) -> Vec<Point> {
        let mut points = cloud(None, false, false);
        let at = |e: f64, n: f64, z: f32| Point { e, n, z: 300. + z, class: lidar::UNCLASSIFIED, intensity: 0 };
        if hedge {
            for k in 0..300 {
                let (t, w) = (f64::from(k) * 0.1, f64::from(k * 7 % 11) / 11. - 0.5);
                points.push(at(ORIGIN[0] + 20. + t, ORIGIN[1] + 40. + 0.6 * w, 0.8 + 0.7 * (k % 4) as f32 / 3.));
            }
        }
        if strays {
            points.extend((0..40).map(|k| at(ORIGIN[0] + 20. + f64::from(k), ORIGIN[1] + 70., 0.9)));
        }
        points
    }

    #[test]
    fn a_dense_line_is_a_hedge_of_overlapping_shrubs_and_a_thin_one_is_dropped() {
        let hedge = detect(&lines(true, true), core(), 15., None);
        // About 30 m of hedge, a shrub about every metre; none on the strays, nothing off the line.
        assert!((22..=34).contains(&hedge.len()), "{}", hedge.len());
        assert!(hedge.iter().all(|s| (s.n - (ORIGIN[1] + 40.)).abs() < 2.5), "{hedge:?}");
        // The core of the line is a row of shrubs about a metre apart.
        let row = hedge
            .iter()
            .filter(|s| (s.n - (ORIGIN[1] + 40.)).abs() < 0.5 && (25.0..45.0).contains(&(s.e - ORIGIN[0])))
            .count();
        assert!(row >= 15, "{row}");
        assert!(detect(&lines(false, true), core(), 15., None).is_empty());
    }

    #[test]
    fn a_bush_beside_a_roof_is_dropped() {
        let bush = [ORIGIN[0] + 76., ORIGIN[1] + 26.];
        assert!(detect(&cloud(Some(bush), false, true), core(), 15., None).is_empty());
    }

    /// A 14 m square of canopy (class 4 at 12 m) over bramble returns of 0.4 m and sapling returns (class 4, 1.8 m).
    fn wood(canopy: bool) -> Vec<Point> {
        let mut points = cloud(None, false, false);
        let at = |e: f64, n: f64, z: f32, class: u8| Point { e, n, z: 300. + z, class, intensity: 0 };
        for i in 0..28 {
            for j in 0..28 {
                let (e, n) = (ORIGIN[0] + 30. + f64::from(i) * 0.5, ORIGIN[1] + 30. + f64::from(j) * 0.5);
                if canopy {
                    points.push(at(e, n, 12., lidar::HIGH_VEGETATION));
                }
                if i % 3 == 0 && j % 3 == 0 {
                    points.push(at(e + 0.1, n + 0.1, 0.4, lidar::UNCLASSIFIED));
                    points.push(at(e + 0.2, n, 1.8, lidar::HIGH_VEGETATION));
                }
            }
        }
        points
    }

    #[test]
    fn under_a_canopy_the_low_returns_are_understorey_and_in_the_open_they_are_not() {
        let under = detect(&wood(true), core(), 15., None);
        assert!(under.iter().filter(|s| s.fill).count() >= 10 && under.iter().all(|s| s.height > 1.5), "{under:?}");
        // The same low returns without crowns over them: no wood, so no understorey (class 0 under 0.5 m is the ground's).
        let open = detect(&wood(false), core(), 15., None);
        assert!(open.iter().all(|s| !s.fill), "{open:?}");
    }

    #[test]
    fn tidy_drops_lone_low_shrubs_in_the_open_and_fill_on_steep_banks_beside_the_line() {
        let shrub = |e: f64, n: f64, height: f64, fill: bool| TreePlacement {
            e,
            n,
            ground_z: 0.,
            height,
            crown_radius: 1.,
            kind: Kind::Shrub,
            fill,
        };
        let line = [[0., 0.], [100., 0.]];
        // Flat, except a bank rising 1 m a metre from 6 m north of the line.
        let ground = |_e: f64, n: f64| Some((n - 6.).max(0.));
        let input = vec![
            shrub(10., 20., 0.7, false),
            shrub(40., 20., 0.7, false),
            shrub(41., 20., 1.4, false),
            shrub(60., 20., 1.4, false),
            shrub(70., 7., 1.0, true),
            shrub(70., 3., 1.0, true),
            shrub(70., 30., 1.0, true),
        ];
        let (kept, lone, bank) = tidy(input, &line, &ground);
        assert_eq!((lone, bank), (1, 1), "{kept:?}");
        assert_eq!(kept.len(), 5);
        assert!(kept.iter().all(|t| !(t.e == 10. && t.n == 20.) && !(t.e == 70. && t.n == 7.)));
    }

    #[test]
    fn clear_verge_shrinks_a_shrub_near_the_asphalt_and_drops_one_on_it() {
        let shrub = |n: f64, radius: f64| TreePlacement {
            e: 50.,
            n,
            ground_z: 0.,
            height: 2.,
            crown_radius: radius,
            kind: Kind::Shrub,
            fill: false,
        };
        // A 5 m road: the paved edge at 2.5 m, the card's near edge at 3.5 m or beyond.
        let line = Line::new((0..=10).map(|i| [f64::from(i) * 10., 0., 0.]).collect(), vec![5.; 11]);
        let input = vec![shrub(3., 1.5), shrub(5., 1.5), shrub(8., 1.5), shrub(-4.5, 1.5)];
        let (kept, shrunk, dropped) = clear_verge(input, &line);
        assert_eq!((shrunk, dropped, kept.len()), (1, 1, 3), "{kept:?}");
        assert!(kept.iter().all(|t| t.n.abs() - 3.5 >= t.crown_radius - 1e-9));
        assert!((kept[2].crown_radius - 1.).abs() < 1e-9);
    }
}
