//! Utility poles and high-voltage pylons from the point cloud.
//!
//! SPW's class 15 (power line) holds only the high-voltage lines, their wires and towers (Chevron: one double-circuit
//! pylon beside the road at about 0.9 km, 3 300 returns); the low-voltage poles and their wires are class 0 and 1
//! (`notes/track-maker.md`).
//! - Pole: a column of class 0 or 1 returns, at least [`MIN_RETURNS`] within [`COLUMN`] m of each other, whose highest
//!   is at least [`MIN_TOP`] m over the ground and which span [`MIN_SPAN`] m of height, standing alone: no more than
//!   [`CROWD`] other non-ground returns above 2.5 m within [`ISOLATION`] m (a tree or a bush has hundreds) and few
//!   building returns within [`ROOF_REACH`] m. A pole is 2-10 returns; its drawn height is the top return plus 0.3 m,
//!   at least [`LEAST_HEIGHT`] m.
//! - Lines: [`link`] joins poles into chains whose spans are at most [`MAX_SPAN`] m (greedy shortest first, two
//!   neighbours at most, no cycle, no sharp turn); the wire between two poles is the build's catenary.
//! - Pylon: a dense column of class 15 returns ([`PYLON_RETURNS`] within 8 m, spanning 20 m of height); its width at
//!   each height and its cross-arms are read from the returns around it; the wires are chains of class 15 clusters
//!   along the line's axis from the pylon on (clusters of returns per 10 m, a chain of at least four is a wire).
use crate::lidar::{self, Point};
use crate::trees::{distance_to, each_block, Ground, MARGIN};
use std::collections::HashMap;
use std::path::PathBuf;

pub const MIN_RETURNS: usize = 2;
/// Radius (m) in which the returns of one pole lie.
pub const COLUMN: f64 = 0.75;
pub const MIN_TOP: f32 = 5.5;
pub const MIN_SPAN: f32 = 1.5;
const LOW: f32 = 2.5;
const HIGH: f32 = 16.5;
pub const ISOLATION: f64 = 3.;
pub const CROWD: usize = 3;
pub const ROOF_REACH: f64 = 5.;
const ROOF_RETURNS: usize = 2;
pub const LEAST_HEIGHT: f64 = 7.5;
/// Longest span of a line (m) unless both poles allow more (`Pole::span`).
pub const MAX_SPAN: f64 = 90.;
/// Cosine of the sharpest turn a line takes at a pole (100 degrees between the two spans).
const TURN: f64 = -0.17;
pub const PYLON_RETURNS: usize = 120;
/// Length (m) of the stretches of a high-voltage line whose returns are clustered into wires.
const BIN: f64 = 10.;
/// A surveyed pole within this distance (m) of a detected one is that pole.
pub const ANCHOR_NEAR: f64 = 3.;
const ANCHOR_REACH: f64 = 1.5;
const ANCHOR_TOP: f32 = 4.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pole {
    pub e: f64,
    pub n: f64,
    /// Height of the top over the ground (m).
    pub height: f64,
    /// The stage's say on the material: concrete (`true`) or wood (`false`), `None` to leave it to the generator.
    pub concrete: Option<bool>,
    /// The longest span (m) this pole's line may take where the stage has seen one over [`MAX_SPAN`]; a span over
    /// `MAX_SPAN` needs it on both poles.
    pub span: Option<f64>,
    /// The stage's say on the line: one twisted low-voltage cable under the top (`true`) or three wires on a cross-arm
    /// and the head (`false`, also `None`).
    pub bundle: Option<bool>,
}

impl Pole {
    pub fn new(e: f64, n: f64, height: f64) -> Self {
        Self { e, n, height, concrete: None, span: None, bundle: None }
    }
}

/// A lattice tower: its centre and axis (the line's unit direction), the half width of its legs at the ground, a
/// quarter and half way up, and its cross-arms as `(height, half length)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Pylon {
    pub e: f64,
    pub n: f64,
    pub height: f64,
    pub axis: [f64; 2],
    pub base: f64,
    pub arms: Vec<(f64, f64)>,
}

/// Surveyed pole positions to add where the returns found none, and the height for those with no return over them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Survey<'a> {
    pub at: &'a [[f64; 2]],
    pub bare: Option<f64>,
    /// A per-point bare height, overriding `bare` where present (medium-voltage poles stand taller); parallels `at`.
    pub bare_at: Option<&'a [f64]>,
}

/// A high-voltage wire: points `[e, n, height over the ground]`.
pub type Wire = Vec<[f64; 3]>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set {
    pub poles: Vec<Pole>,
    pub pylons: Vec<Pylon>,
    pub wires: Vec<Wire>,
    /// The credit of the survey data some poles come from (`picc::CREDIT`), `None` for LiDAR alone.
    pub credit: Option<String>,
    /// The spans the build draws, as indices into `poles`; `None` links them with [`link`] instead. The build drops
    /// spans to poles it removes (on the road or without ground under them).
    pub spans: Option<Vec<[usize; 2]>>,
}

type Cells = HashMap<(i64, i64), Vec<usize>>;

fn cells(points: &[(f64, f64)]) -> Cells {
    let mut map: Cells = HashMap::new();
    for (i, p) in points.iter().enumerate() {
        map.entry((p.0.floor() as i64, p.1.floor() as i64)).or_default().push(i);
    }
    map
}

/// The indices of `points` within `r` of `(e, n)`.
fn within<'a>(map: &'a Cells, points: &'a [(f64, f64)], e: f64, n: f64, r: f64) -> impl Iterator<Item = usize> + 'a {
    let k = r.ceil() as i64;
    let (ce, cn) = (e.floor() as i64, n.floor() as i64);
    (-k..=k)
        .flat_map(move |dx| (-k..=k).map(move |dy| (ce + dx, cn + dy)))
        .filter_map(|c| map.get(&c))
        .flatten()
        .copied()
        .filter(move |&i| (points[i].0 - e).hypot(points[i].1 - n) <= r)
}

/// The poles whose columns lie in `core` among `points` (which should reach [`MARGIN`] m beyond it) and the class 15
/// returns in `core` as `(e, n, height over the ground)`.
///
/// `survey` are surveyed pole positions (PICC): one in `core` that no column found stands within [`ANCHOR_NEAR`] m
/// of takes a pole of the tallest non-vegetation return within [`ANCHOR_REACH`] m of it, if that is at least
/// [`ANCHOR_TOP`] m high (no isolation test: a surveyed pole may stand in a hedge); without such a return it is skipped,
/// or, if the survey names a bare height (`bare`, or `bare_at` for that point), drawn that high (a thin pole the returns
/// missed; a lamp or a post is drawn the same).
pub fn detect(
    points: &[Point],
    core: [f64; 4],
    survey: Survey,
    fallback: Option<&dyn Fn(f64, f64) -> Option<f64>>,
) -> (Vec<Pole>, Vec<[f64; 3]>) {
    let area = [core[0] - MARGIN, core[1] - MARGIN, core[2] + MARGIN, core[3] + MARGIN];
    let ground = Ground::new(points, area);
    let ground_at = |e: f64, n: f64| match &ground {
        Some(g) => Some(g.height(e, n)),
        None => fallback.and_then(|f| f(e, n)),
    };
    let in_core = |p: &Point| p.e >= core[0] && p.e < core[2] && p.n >= core[1] && p.n < core[3];
    // The non-ground returns above 2.5 m: (position, height, class).
    let (mut xy, mut hc, mut hv) = (Vec::new(), Vec::new(), Vec::new());
    for p in points {
        let Some(g) = ground_at(p.e, p.n) else { continue };
        let h = p.z - g as f32;
        if p.class == lidar::POWER_LINE {
            if in_core(p) {
                hv.push([p.e, p.n, f64::from(h)]);
            }
        } else if matches!(p.class, lidar::UNCLASSIFIED | lidar::OFF_GROUND | lidar::HIGH_VEGETATION)
            && (LOW..=HIGH).contains(&h)
        {
            xy.push((p.e, p.n));
            hc.push((h, p.class));
        }
    }
    let map = cells(&xy);
    let mut used = vec![false; xy.len()];
    let mut order: Vec<usize> = (0..xy.len()).filter(|&i| hc[i].1 != lidar::HIGH_VEGETATION).collect();
    order.sort_by(|&a, &b| xy[a].0.total_cmp(&xy[b].0).then(xy[a].1.total_cmp(&xy[b].1)));
    let mut poles = Vec::new();
    for i in order {
        if used[i] {
            continue;
        }
        let column: Vec<usize> = within(&map, &xy, xy[i].0, xy[i].1, COLUMN)
            .filter(|&j| hc[j].1 != lidar::HIGH_VEGETATION && !used[j])
            .collect();
        let count = column.len() as f64;
        let e = column.iter().map(|&j| xy[j].0).sum::<f64>() / count;
        let n = column.iter().map(|&j| xy[j].1).sum::<f64>() / count;
        if e < core[0] || e >= core[2] || n < core[1] || n >= core[3] || column.len() < MIN_RETURNS {
            continue;
        }
        let top = column.iter().map(|&j| hc[j].0).fold(f32::MIN, f32::max);
        let low = column.iter().map(|&j| hc[j].0).fold(f32::MAX, f32::min);
        if top < MIN_TOP || top - low < MIN_SPAN {
            continue;
        }
        let others = |r: f64| within(&map, &xy, e, n, r).filter(|j| !column.contains(j));
        if others(ISOLATION).count() > CROWD
            || others(ROOF_REACH).filter(|&j| hc[j].1 == lidar::OFF_GROUND).count() > ROOF_RETURNS
        {
            continue;
        }
        for &j in &column {
            used[j] = true;
        }
        if ground_at(e, n).is_none() {
            continue;
        }
        poles.push(Pole::new(e, n, (f64::from(top) + 0.3).max(LEAST_HEIGHT)));
    }
    let found = poles.len();
    for (n, a) in survey
        .at
        .iter()
        .enumerate()
        .filter(|(_, a)| a[0] >= core[0] && a[0] < core[2] && a[1] >= core[1] && a[1] < core[3])
    {
        if poles[..found].iter().any(|p| (p.e - a[0]).hypot(p.n - a[1]) <= ANCHOR_NEAR) {
            continue;
        }
        let top = within(&map, &xy, a[0], a[1], ANCHOR_REACH)
            .filter(|&j| hc[j].1 != lidar::HIGH_VEGETATION)
            .map(|j| hc[j].0)
            .fold(f32::MIN, f32::max);
        let bare = survey.bare_at.and_then(|b| b.get(n).copied()).or(survey.bare);
        let height = if top >= ANCHOR_TOP { Some((f64::from(top) + 0.3).max(LEAST_HEIGHT)) } else { bare };
        if let Some(height) = height.filter(|_| ground_at(a[0], a[1]).is_some()) {
            poles.push(Pole::new(a[0], a[1], height));
        }
    }
    (poles, hv)
}

/// The spans of the lines the `poles` form, as index pairs: shortest first, at most two to a pole, none closing a
/// ring or turning sharply.
pub fn link(poles: &[Pole]) -> Vec<[usize; 2]> {
    let mut edges = Vec::new();
    for i in 0..poles.len() {
        for j in i + 1..poles.len() {
            if allowed(poles, i, j) {
                let d = (poles[i].e - poles[j].e).hypot(poles[i].n - poles[j].n);
                edges.push((d, [i, j]));
            }
        }
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    greedy(poles, &edges.iter().map(|e| e.1).collect::<Vec<_>>())
}

/// Whether the poles may span from `i` to `j`: within [`MAX_SPAN`], or within both poles' `span` allowance.
fn allowed(poles: &[Pole], i: usize, j: usize) -> bool {
    let d = (poles[i].e - poles[j].e).hypot(poles[i].n - poles[j].n);
    d <= MAX_SPAN || d <= poles[i].span.unwrap_or(0.).min(poles[j].span.unwrap_or(0.))
}

/// The `edges` (shortest first) the lines take: at most two to a pole, none closing a ring or turning sharply.
fn greedy(poles: &[Pole], edges: &[[usize; 2]]) -> Vec<[usize; 2]> {
    let mut root: Vec<usize> = (0..poles.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); poles.len()];
    let dir = |a: usize, b: usize| {
        let (x, y) = (poles[b].e - poles[a].e, poles[b].n - poles[a].n);
        let l = x.hypot(y).max(1e-9);
        [x / l, y / l]
    };
    let mut out = Vec::new();
    for [i, j] in edges.iter().copied() {
        if next[i].len() >= 2 || next[j].len() >= 2 || find(&mut root, i) == find(&mut root, j) {
            continue;
        }
        let straight = |a: usize, b: usize| {
            next[a].iter().all(|&k| {
                let (u, v) = (dir(a, b), dir(a, k));
                u[0] * v[0] + u[1] * v[1] <= TURN
            })
        };
        if !straight(i, j) || !straight(j, i) {
            continue;
        }
        next[i].push(j);
        next[j].push(i);
        let (a, b) = (find(&mut root, i), find(&mut root, j));
        root[a] = b;
        out.push([i, j]);
    }
    out
}

/// The signed side of `(e, n)` of the polyline `line` (left of its direction positive): the side of the nearest segment.
/// Points on the line read 0.
pub fn side_of(line: &[[f64; 2]], e: f64, n: f64) -> f64 {
    let (mut best, mut side) = (f64::MAX, 0.);
    for w in line.windows(2) {
        let ([ax, ay], [bx, by]) = (w[0], w[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let t = if dx == 0. && dy == 0. {
            0.
        } else {
            (((e - ax) * dx + (n - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.)
        };
        let d = (e - (ax + t * dx)).hypot(n - (ay + t * dy));
        if d < best {
            best = d;
            side = (dx * (n - ay) - dy * (e - ax)).signum();
        }
    }
    side
}

/// The spans of low-voltage lines along the road: neighbours on the same side of `line` first (shortest first), so a
/// line never zigzags across the road where a same-side neighbour continues it; a span crosses the road only where no
/// same-side neighbour within the span limit does. Otherwise like [`link`]. `side` parallels `poles` ([`side_of`]).
pub fn link_sided(poles: &[Pole], side: &[f64]) -> Vec<[usize; 2]> {
    let (mut same, mut cross) = (Vec::new(), Vec::new());
    for i in 0..poles.len() {
        for j in i + 1..poles.len() {
            if !allowed(poles, i, j) {
                continue;
            }
            let d = (poles[i].e - poles[j].e).hypot(poles[i].n - poles[j].n);
            let edge = (d, [i, j]);
            if side.get(i).copied().unwrap_or(0.) == side.get(j).copied().unwrap_or(0.) {
                same.push(edge);
            } else {
                cross.push(edge);
            }
        }
    }
    same.sort_by(|a, b| a.0.total_cmp(&b.0));
    cross.sort_by(|a, b| a.0.total_cmp(&b.0));
    same.extend(cross);
    greedy(poles, &same.iter().map(|e| e.1).collect::<Vec<_>>())
}

/// A pole within this distance (m) of a mapped medium-voltage or high-voltage way runs that line.
pub const MV_WAY_REACH: f64 = 6.;
/// An OSM pole node within this distance (m) of a mapped way stands on it.
pub const ON_WAY_REACH: f64 = 10.;
/// A surveyed pole within this distance (m) of an OSM pole node is that pole.
pub const OSM_NEAR: f64 = 5.;
/// The bare height (m) of a medium-voltage pole the returns missed.
pub const MV_BARE: f64 = 11.;
/// The bare height (m) of a low-voltage pole the returns missed.
pub const LV_BARE: f64 = 9.;

/// The distance (m) from `(e, n)` to the polyline `way`.
pub fn dist_to_way(e: f64, n: f64, way: &[[f64; 2]]) -> f64 {
    project_way(e, n, way).1
}

/// The arc length (m) along `way` of the projection of `(e, n)` and its distance (m) from it.
pub fn project_way(e: f64, n: f64, way: &[[f64; 2]]) -> (f64, f64) {
    let (mut arc, mut best, mut at) = (0., f64::MAX, 0.);
    for w in way.windows(2) {
        let ([ax, ay], [bx, by]) = (w[0], w[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let len = dx.hypot(dy);
        let t = if len == 0. { 0. } else { (((e - ax) * dx + (n - ay) * dy) / (len * len)).clamp(0., 1.) };
        let d = (e - (ax + t * dx)).hypot(n - (ay + t * dy));
        if d < best {
            best = d;
            at = arc + t * len;
        }
        arc += len;
    }
    (at, best)
}

/// The spans of the medium-voltage lines the `ways` map (OSM `power=line|minor_line`): the `mv` poles near a way join
/// in the way's order (consecutive poles along it, crossing the road where the way does). Otherwise like [`link`].
pub fn spans_along(poles: &[Pole], ways: &[Vec<[f64; 2]>], mv: &[bool]) -> Vec<[usize; 2]> {
    let mut pairs: Vec<(f64, [usize; 2])> = Vec::new();
    for way in ways {
        let mut along: Vec<(f64, usize)> = poles
            .iter()
            .enumerate()
            .filter(|(i, _)| mv.get(*i).copied().unwrap_or(false))
            .map(|(i, p)| (project_way(p.e, p.n, way), i))
            .filter(|((_, dist), _)| *dist <= MV_WAY_REACH)
            .map(|((arc, _), i)| (arc, i))
            .collect();
        along.sort_by(|a, b| a.0.total_cmp(&b.0));
        for w in along.windows(2) {
            let (a, b) = (w[0].1, w[1].1);
            if allowed(poles, a, b) {
                let d = (poles[a].e - poles[b].e).hypot(poles[a].n - poles[b].n);
                pairs.push((d, [a.min(b), a.max(b)]));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    pairs.dedup();
    greedy(poles, &pairs.iter().map(|p| p.1).collect::<Vec<_>>())
}

/// The spans of `spans` (indices into a longer poles list) kept where both ends survive in `kept` (old index to new
/// index), renumbered to the kept poles.
pub fn remap(spans: &[[usize; 2]], kept: &[Option<usize>]) -> Vec<[usize; 2]> {
    spans
        .iter()
        .filter_map(|[i, j]| match (kept.get(*i).copied().flatten(), kept.get(*j).copied().flatten()) {
            (Some(a), Some(b)) => Some([a, b]),
            _ => None,
        })
        .collect()
}

/// What [`with_hand`] did: hand poles added, surveyed ones replaced and removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HandCounts {
    pub added: usize,
    pub replaced: usize,
    pub removed: usize,
}

/// `set` with the edits' hand poles: a `none` entry removes the surveyed poles within [`ANCHOR_NEAR`] of its points; a
/// hand pole within `ANCHOR_NEAR` of a surveyed one replaces the nearest (which keeps its spans) and one at an earlier hand
/// pole's place is that pole (an entry that sets a lamp on one pole of a line), any other is added after the surveyed
/// ones; a line with wires spans its consecutive poles. Without stored spans the surveyed poles' [`link`]
/// is stored with the hand spans.
pub fn with_hand(set: Set, hand: &[rbr_stage_edits::Poles]) -> (Set, HandCounts) {
    use rbr_stage_edits::PoleType;
    let mut counts = HandCounts::default();
    let near = |p: &Pole, q: [f64; 2]| (p.e - q[0]).hypot(p.n - q[1]);
    let gone: Vec<bool> = set
        .poles
        .iter()
        .map(|p| {
            hand.iter().filter(|h| h.kind == PoleType::Remove).flat_map(|h| &h.line).any(|&q| near(p, q) <= ANCHOR_NEAR)
        })
        .collect();
    let spans = set.spans.clone().unwrap_or_else(|| link(&set.poles));
    let mut kept = vec![None; set.poles.len()];
    let mut poles = Vec::new();
    for (k, p) in set.poles.iter().enumerate().filter(|(k, _)| !gone[*k]) {
        kept[k] = Some(poles.len());
        poles.push(*p);
    }
    counts.removed = set.poles.len() - poles.len();
    let surveyed = poles.len();
    let mut spans = remap(&spans, &kept);
    for h in hand.iter().filter(|h| h.kind != PoleType::Remove) {
        let mut line = Vec::new();
        for &q in &h.line {
            let pole = Pole { concrete: Some(h.kind == PoleType::Concrete), ..Pole::new(q[0], q[1], h.height) };
            let nearest = (0..poles.len())
                .map(|i| (near(&poles[i], q), i))
                .filter(|(d, i)| *d <= if *i < surveyed { ANCHOR_NEAR } else { 0.5 })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let i = match nearest {
                Some((_, i)) => {
                    counts.replaced += usize::from(i < surveyed);
                    poles[i] = pole;
                    i
                }
                None => {
                    poles.push(pole);
                    counts.added += 1;
                    poles.len() - 1
                }
            };
            line.push(i);
        }
        if h.wires {
            for s in line.windows(2).filter(|s| s[0] != s[1]) {
                if !spans.iter().any(|t| (t[0] == s[0] && t[1] == s[1]) || (t[0] == s[1] && t[1] == s[0])) {
                    spans.push([s[0], s[1]]);
                }
            }
        }
    }
    (Set { poles, spans: Some(spans), ..set }, counts)
}

/// Pylons and their wires from the class 15 returns `hv` (`[e, n, height]`).
pub fn pylons(hv: &[[f64; 3]]) -> (Vec<Pylon>, Vec<Wire>) {
    let xy: Vec<(f64, f64)> = hv.iter().map(|p| (p[0], p[1])).collect();
    let map = cells(&xy);
    let mut seeds: Vec<(usize, usize)> = (0..hv.len())
        .filter_map(|i| {
            let near: Vec<usize> = within(&map, &xy, xy[i].0, xy[i].1, 8.).collect();
            let (lo, hi) = near.iter().fold((f64::MAX, f64::MIN), |a, &j| (a.0.min(hv[j][2]), a.1.max(hv[j][2])));
            (near.len() >= PYLON_RETURNS && hi - lo >= 20.).then_some((near.len(), i))
        })
        .collect();
    seeds.sort_by(|a, b| b.cmp(a));
    let mut centres: Vec<[f64; 2]> = Vec::new();
    for (_, i) in seeds {
        if centres.iter().all(|c| (c[0] - xy[i].0).hypot(c[1] - xy[i].1) > 30.) {
            let mut near: Vec<usize> = within(&map, &xy, xy[i].0, xy[i].1, 8.).collect();
            let median = |k: usize, near: &mut Vec<usize>| {
                near.sort_by(|&a, &b| xy_k(&xy, a, k).total_cmp(&xy_k(&xy, b, k)));
                xy_k(&xy, near[near.len() / 2], k)
            };
            centres.push([median(0, &mut near), median(1, &mut near)]);
        }
    }
    let (mut towers, mut wires) = (Vec::new(), Vec::new());
    for c in &centres {
        let around: Vec<usize> = within(&map, &xy, c[0], c[1], 160.).collect();
        let dist = |i: usize| (xy[i].0 - c[0]).hypot(xy[i].1 - c[1]);
        let mine = |i: usize| centres.iter().all(|o| (xy[i].0 - o[0]).hypot(xy[i].1 - o[1]) >= dist(i) - 1e-9);
        let far: Vec<usize> = around.iter().copied().filter(|&i| dist(i) > 20. && mine(i)).collect();
        // The line's axis: the long axis of the wires' returns.
        let (mx, my) = far.iter().fold((0., 0.), |a, &i| (a.0 + xy[i].0, a.1 + xy[i].1));
        let count = far.len().max(1) as f64;
        let (mx, my) = (mx / count, my / count);
        let (mut sxx, mut sxy, mut syy) = (0., 0., 0.);
        for &i in &far {
            let (x, y) = (xy[i].0 - mx, xy[i].1 - my);
            (sxx, sxy, syy) = (sxx + x * x, sxy + x * y, syy + y * y);
        }
        let angle = if far.len() >= 10 { 0.5 * (2. * sxy).atan2(sxx - syy) } else { 0. };
        let axis = [angle.cos(), angle.sin()];
        let side = [-axis[1], axis[0]];
        let local = |i: usize| {
            (
                (xy[i].0 - c[0]) * axis[0] + (xy[i].1 - c[1]) * axis[1],
                (xy[i].0 - c[0]) * side[0] + (xy[i].1 - c[1]) * side[1],
            )
        };
        // The tower: its returns within 15 m, per 5 m of height, the 90th percentile of their offsets.
        let body: Vec<usize> = around.iter().copied().filter(|&i| dist(i) <= 15.).collect();
        let height = body.iter().map(|&i| hv[i][2]).fold(0., f64::max);
        let mut half: Vec<(f64, f64)> = Vec::new();
        for b in 0..(height / 5.).ceil() as usize {
            let mut w: Vec<f64> = body
                .iter()
                .filter(|&&i| (hv[i][2] / 5.).floor() as usize == b)
                .map(|&i| {
                    let (u, v) = local(i);
                    u.abs().max(v.abs())
                })
                .collect();
            if w.len() >= 5 {
                w.sort_by(f64::total_cmp);
                half.push((b as f64 * 5. + 2.5, w[w.len() * 9 / 10]));
            }
        }
        if half.is_empty() {
            continue;
        }
        let base = half.iter().filter(|h| h.0 < 10.).map(|h| h.1).fold(0., f64::max).clamp(2., 9.);
        let shaft = |h: f64| {
            (base * (1. - 0.6 * (h / (0.5 * height)).min(1.)) - (h - 0.5 * height).max(0.) * base * 0.5 / height)
                .max(1.)
        };
        let arms: Vec<(f64, f64)> =
            half.iter().filter(|h| h.1 > 6. && h.1 > 1.6 * shaft(h.0) && h.0 > 0.4 * height).copied().collect();
        towers.push(Pylon { e: c[0], n: c[1], height, axis, base, arms });
        // Wires: along the axis each way, bins of 6 m, clusters by offset then height, chained.
        for sign in [1., -1.] {
            let mut chains: Vec<(Vec<[f64; 3]>, bool)> = Vec::new();
            for bin in 0..17 {
                let u0 = 15. + BIN * f64::from(bin);
                let mut sel: Vec<(f64, f64, f64)> = far
                    .iter()
                    .filter_map(|&i| {
                        let (u, v) = local(i);
                        let u = u * sign;
                        (u >= u0 && u < u0 + BIN && v.abs() < 40.).then_some((v, hv[i][2], u))
                    })
                    .collect();
                sel.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut samples: Vec<[f64; 3]> = Vec::new();
                let mut groups: Vec<Vec<(f64, f64, f64)>> = Vec::new();
                for p in sel {
                    match groups.last_mut() {
                        Some(g) if p.0 - g.last().expect("group").0 <= 1.0 => g.push(p),
                        _ => groups.push(vec![p]),
                    }
                }
                for mut g in groups {
                    g.sort_by(|a, b| a.1.total_cmp(&b.1));
                    let mut parts: Vec<Vec<(f64, f64, f64)>> = Vec::new();
                    for p in g {
                        match parts.last_mut() {
                            Some(q) if p.1 - q.last().expect("part").1 <= 1.5 => q.push(p),
                            _ => parts.push(vec![p]),
                        }
                    }
                    for q in parts {
                        let m = q.len() as f64;
                        samples.push([
                            q.iter().map(|p| p.0).sum::<f64>() / m,
                            q.iter().map(|p| p.1).sum::<f64>() / m,
                            q.iter().map(|p| p.2).sum::<f64>() / m,
                        ]);
                    }
                }
                let mut taken = vec![false; samples.len()];
                for (chain, active) in chains.iter_mut().filter(|c| c.1) {
                    let tail = *chain.last().expect("chain");
                    let best = samples
                        .iter()
                        .enumerate()
                        .filter(|(j, s)| !taken[*j] && (s[0] - tail[0]).abs() < 2. && (s[1] - tail[1]).abs() < 3.5)
                        .min_by(|a, b| {
                            let d = |s: &[f64; 3]| (s[0] - tail[0]).abs() + (s[1] - tail[1]).abs();
                            d(a.1).total_cmp(&d(b.1))
                        });
                    match best {
                        Some((j, s)) => {
                            taken[j] = true;
                            chain.push(*s);
                        }
                        None => *active = false,
                    }
                }
                for (_, s) in samples.iter().enumerate().filter(|(j, _)| !taken[*j]) {
                    chains.push((vec![*s], true));
                }
            }
            for (chain, _) in chains.into_iter().filter(|c| c.0.len() >= 4) {
                let first = chain[0];
                let mut points = vec![[0., first[0], first[1] + 0.5, 0.]];
                points.extend(chain.iter().map(|s| [s[2], s[0], s[1], 0.]));
                wires.push(
                    points
                        .iter()
                        .map(|p| {
                            [
                                c[0] + axis[0] * p[0] * sign + side[0] * p[1],
                                c[1] + axis[1] * p[0] * sign + side[1] * p[1],
                                p[2],
                            ]
                        })
                        .collect(),
                );
            }
        }
    }
    (towers, wires)
}

fn xy_k(xy: &[(f64, f64)], i: usize, k: usize) -> f64 {
    if k == 0 {
        xy[i].0
    } else {
        xy[i].1
    }
}

/// The poles, pylons and wires within `half_width` of `line` (EPSG:3812) from the LAZ `tiles`.
pub fn place(
    tiles: &[PathBuf],
    line: &[[f64; 2]],
    half_width: f64,
    survey: Survey,
    fallback: Option<&dyn Fn(f64, f64) -> Option<f64>>,
    log: &dyn Fn(&str),
) -> Result<Set, String> {
    let (mut poles, mut hv) = (Vec::new(), Vec::new());
    each_block(tiles, line, half_width, log, |points, block| {
        let (p, h) = detect(points, block, survey, fallback);
        poles.extend(p);
        hv.extend(h);
    })?;
    poles.retain(|p| distance_to(line, p.e, p.n) <= half_width);
    let (pylons, wires) = pylons(&hv);
    Ok(Set { poles, pylons, wires, credit: None, spans: None })
}

/// The set as the JSON `poles` writes.
pub fn to_json(set: &Set) -> serde_json::Value {
    let r = |v: f64| (v * 100.).round() / 100.;
    let spans = set.spans.clone().unwrap_or_else(|| link(&set.poles));
    let mut json = serde_json::json!({
        "crs": "EPSG:3812",
        "spans": spans,
        "poles": set.poles.iter().map(|p| {
            let mut json = serde_json::json!({ "e": r(p.e), "n": r(p.n), "height": r(p.height) });
            if let Some(concrete) = p.concrete {
                json["concrete"] = concrete.into();
            }
            if let Some(span) = p.span {
                json["span"] = span.into();
            }
            if let Some(bundle) = p.bundle {
                json["bundle"] = bundle.into();
            }
            json
        }).collect::<Vec<_>>(),
        "pylons": set.pylons.iter().map(|p| serde_json::json!({
            "e": r(p.e), "n": r(p.n), "height": r(p.height), "axis": p.axis, "base": r(p.base),
            "arms": p.arms.iter().map(|a| [r(a.0), r(a.1)]).collect::<Vec<_>>() })).collect::<Vec<_>>(),
        "wires": set.wires.iter().map(|w| w.iter().map(|p| [r(p[0]), r(p[1]), r(p[2])]).collect::<Vec<_>>()).collect::<Vec<_>>(),
    });
    if let Some(credit) = &set.credit {
        json["credit"] = credit.as_str().into();
    }
    json
}

/// The set from the JSON `poles` writes: the stored `spans`, or `None` where the file names none (then the build
/// links the poles with [`link`]).
pub fn from_json(text: &str) -> Result<Set, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let num = |v: &serde_json::Value, k: &str| v[k].as_f64().ok_or_else(|| format!("no {k} in {v}"));
    let list = |k: &str| json[k].as_array().ok_or_else(|| format!("no {k} array"));
    let pair = |v: &serde_json::Value| -> Result<(f64, f64), String> {
        Ok((v[0].as_f64().ok_or("bad pair")?, v[1].as_f64().ok_or("bad pair")?))
    };
    let poles: Vec<Pole> = list("poles")?
        .iter()
        .map(|p| {
            Ok(Pole {
                concrete: p["concrete"].as_bool(),
                span: p["span"].as_f64(),
                bundle: p["bundle"].as_bool(),
                ..Pole::new(num(p, "e")?, num(p, "n")?, num(p, "height")?)
            })
        })
        .collect::<Result<_, String>>()?;
    let spans = match json.get("spans") {
        None => None,
        Some(v) => Some(
            v.as_array()
                .ok_or("no spans array")?
                .iter()
                .map(|s| {
                    let (i, j) = (s[0].as_u64().ok_or("bad span")? as usize, s[1].as_u64().ok_or("bad span")? as usize);
                    if i < poles.len() && j < poles.len() && i != j {
                        Ok([i, j])
                    } else {
                        Err(format!("span [{i}, {j}] is not two poles"))
                    }
                })
                .collect::<Result<_, String>>()?,
        ),
    };
    let pylons = list("pylons")?
        .iter()
        .map(|p| {
            let axis = pair(&p["axis"])?;
            let arms = p["arms"].as_array().ok_or("no arms")?.iter().map(pair).collect::<Result<_, _>>()?;
            Ok(Pylon {
                e: num(p, "e")?,
                n: num(p, "n")?,
                height: num(p, "height")?,
                axis: [axis.0, axis.1],
                base: num(p, "base")?,
                arms,
            })
        })
        .collect::<Result<_, String>>()?;
    let wires = list("wires")?
        .iter()
        .map(|w| {
            w.as_array()
                .ok_or("bad wire")?
                .iter()
                .map(|p| {
                    Ok([
                        p[0].as_f64().ok_or("bad point")?,
                        p[1].as_f64().ok_or("bad point")?,
                        p[2].as_f64().ok_or("bad point")?,
                    ])
                })
                .collect::<Result<Wire, String>>()
        })
        .collect::<Result<_, String>>()?;
    Ok(Set { poles, pylons, wires, credit: json["credit"].as_str().map(str::to_string), spans })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: [f64; 2] = [250_000., 120_000.];

    fn point(e: f64, n: f64, h: f32, class: u8) -> Point {
        Point { e: ORIGIN[0] + e, n: ORIGIN[1] + n, z: 300. + h, class, intensity: 0 }
    }

    fn ground() -> Vec<Point> {
        (0..100)
            .flat_map(|i| (0..100).map(move |j| point(f64::from(i) + 0.5, f64::from(j) + 0.5, 0., lidar::GROUND)))
            .collect()
    }

    fn core() -> [f64; 4] {
        [ORIGIN[0] + 10., ORIGIN[1] + 10., ORIGIN[0] + 90., ORIGIN[1] + 90.]
    }

    #[test]
    fn a_thin_column_is_a_pole_and_a_crown_or_a_roof_edge_is_not() {
        let mut points = ground();
        // A pole: four returns up a 0.3 m column, top at 8.1 m. A tree: 300 returns of a crown. A pole at a roof.
        for (k, h) in [3.1, 5.0, 7.2, 8.1].into_iter().enumerate() {
            points.push(point(30. + 0.1 * k as f64, 30., h, lidar::UNCLASSIFIED));
        }
        for k in 0..300 {
            let (a, r) = (f64::from(k) * 2.4, 0.3 + 2. * f64::from(k % 9) / 9.);
            points.push(point(60. + r * a.cos(), 60. + r * a.sin(), 4. + (k % 7) as f32, lidar::HIGH_VEGETATION));
        }
        for (k, h) in [3.1, 5.0, 7.2, 8.1].into_iter().enumerate() {
            points.push(point(70. + 0.1 * k as f64, 30., h, lidar::UNCLASSIFIED));
        }
        points.extend((0..20).map(|k| point(72. + f64::from(k) * 0.2, 31., 7., lidar::OFF_GROUND)));
        // A low column (a post) is no pole.
        points.extend([1.0, 1.6].map(|h| point(40., 70., h, lidar::UNCLASSIFIED)));
        let (poles, hv) = detect(&points, core(), Survey::default(), None);
        assert!(hv.is_empty());
        assert_eq!(poles.len(), 1, "{poles:?}");
        assert!((poles[0].e - ORIGIN[0] - 30.15).abs() < 0.2 && (poles[0].height - 8.4).abs() < 0.1, "{poles:?}");
    }

    #[test]
    fn a_surveyed_pole_takes_the_return_over_it_and_not_a_crown() {
        let mut points = ground();
        // In a hedge: a column of 4 returns among 30 bushy ones (the isolation test fails), and a crown over another.
        for (k, h) in [3.1, 5.0, 7.2, 8.1].into_iter().enumerate() {
            points.push(point(30. + 0.1 * k as f64, 30., h, lidar::UNCLASSIFIED));
        }
        for k in 0..30 {
            points.push(point(
                30. + 1.5 * (f64::from(k) * 2.4).cos(),
                30. + 1.5 * (f64::from(k) * 2.4).sin(),
                3.0,
                lidar::OFF_GROUND,
            ));
        }
        for k in 0..30 {
            points.push(point(60. + 0.2 * f64::from(k % 5), 60., 9. + f32::from(k as u8 % 3), lidar::HIGH_VEGETATION));
        }
        let anchors = [
            [ORIGIN[0] + 30.1, ORIGIN[1] + 30.2],
            [ORIGIN[0] + 60.2, ORIGIN[1] + 60.],
            [ORIGIN[0] + 80., ORIGIN[1] + 80.],
        ];
        assert!(detect(&points, core(), Survey::default(), None).0.is_empty());
        let survey = Survey { at: &anchors, bare: None, bare_at: None };
        let poles = detect(&points, core(), survey, None).0;
        assert_eq!(poles.len(), 1, "{poles:?}");
        assert!((poles[0].e - anchors[0][0]).abs() < 1e-9 && (poles[0].height - 8.4).abs() < 0.1, "{poles:?}");
        // With a bare height the one under the crown (high vegetation) and the one over nothing are drawn that high.
        let survey = Survey { at: &anchors, bare: Some(8.5), bare_at: None };
        let bare = detect(&points, core(), survey, None).0;
        assert_eq!(bare.len(), 3, "{bare:?}");
        assert!(bare[1..].iter().all(|p| p.height == 8.5));
    }

    fn pole(e: f64, n: f64) -> Pole {
        Pole::new(e, n, 8.)
    }

    #[test]
    fn poles_join_into_lines_by_their_spans() {
        let poles = [pole(0., 0.), pole(36., 2.), pole(73., 0.), pole(110., 3.), pole(400., 0.), pole(36., 40.)];
        let spans = link(&poles);
        // The four in a row are three spans; the pole of 400 m is alone; the one 38 m beside the second would turn
        // the line sharply there (or give it three neighbours), so it joins no line through it.
        assert_eq!(spans.iter().filter(|s| s.iter().all(|&i| i < 4)).count(), 3, "{spans:?}");
        assert!(spans.iter().all(|s| !s.contains(&4)));
        assert!(spans.iter().filter(|s| s.contains(&5)).count() <= 1);
    }

    #[test]
    fn a_span_over_the_limit_needs_both_poles_to_allow_it_and_the_json_keeps_the_kind() {
        let mut poles = [pole(0., 0.), pole(130., 0.)];
        assert!(link(&poles).is_empty());
        poles[0].span = Some(150.);
        assert!(link(&poles).is_empty());
        poles[1].span = Some(150.);
        poles[1].concrete = Some(true);
        assert_eq!(link(&poles), vec![[0, 1]]);
        let set = Set { poles: poles.to_vec(), pylons: vec![], wires: vec![], credit: None, spans: None };
        let back = from_json(&to_json(&set).to_string()).unwrap();
        assert_eq!(back.poles, poles);
    }

    #[test]
    fn a_dense_class_15_column_with_wires_is_a_pylon_with_wires() {
        let mut hv = Vec::new();
        // A tower 40 m high, 6 m wide at the foot, with returns every metre up it, and two wires along x at 30 and 28 m.
        for h in 0..40 {
            for k in 0..5 {
                let w = 6. - 0.1 * f64::from(h);
                hv.push([f64::from(k) - 2., w * if k % 2 == 0 { 1. } else { -1. }, f64::from(h)]);
            }
        }
        for x in (-150_i32..150).filter(|x| x.abs() > 20) {
            hv.push([f64::from(x), 0., 30. - 0.0005 * f64::from(x * x) / 10.]);
            hv.push([f64::from(x), 4., 28.]);
        }
        let (pylons, wires) = pylons(&hv);
        assert_eq!(pylons.len(), 1);
        assert!((pylons[0].height - 39.).abs() < 1.5 && pylons[0].axis[0].abs() > 0.99, "{pylons:?}");
        assert!(wires.len() >= 2, "{}", wires.len());
    }

    #[test]
    fn the_json_round_trips() {
        let set = Set {
            poles: vec![pole(1.5, 2.5)],
            pylons: vec![Pylon { e: 1., n: 2., height: 50., axis: [0.6, 0.8], base: 7., arms: vec![(35., 19.)] }],
            wires: vec![vec![[1., 2., 3.], [4., 5., 6.]]],
            credit: Some("PICC".into()),
            spans: Some(vec![[0, 0]]),
        };
        // A span of a pole to itself is dropped: spans name two poles.
        assert!(from_json(&to_json(&set).to_string()).is_err());
        let set = Set { spans: Some(vec![]), ..set };
        assert_eq!(from_json(&to_json(&set).to_string()).unwrap(), set);
        assert!(to_json(&Set { credit: None, spans: None, ..set }).get("credit").is_none());
    }

    #[test]
    fn the_json_keeps_stored_spans_and_links_without_them() {
        let set = Set { poles: vec![pole(0., 0.), pole(200., 0.)], spans: Some(vec![[0, 1]]), ..Set::default() };
        // The stored span stands, though over the limit without allowances: the file's spans win.
        let back = from_json(&to_json(&set).to_string()).unwrap();
        assert_eq!(back.spans, Some(vec![[0, 1]]));
        // Without them the two poles stay unlinked.
        let back =
            from_json(r#"{"poles":[{"e":0,"n":0,"height":8},{"e":200,"n":0,"height":8}],"pylons":[],"wires":[]}"#)
                .unwrap();
        assert_eq!(back.spans, None);
    }

    #[test]
    fn hand_poles_add_replace_remove_and_span() {
        use rbr_stage_edits::{PoleType, Poles};
        let hand = |line: Vec<[f64; 2]>, kind, wires| Poles { line, kind, height: 9., wires, lamp: false };
        // Three surveyed poles in a line, no stored spans: they link into two.
        let set = Set { poles: vec![pole(0., 0.), pole(40., 0.), pole(80., 0.)], ..Set::default() };
        let (out, counts) = with_hand(
            set.clone(),
            &[
                // Replaces the middle one (2 m off) and adds one beside the line, spanning to it.
                hand(vec![[41., 2.], [41., 30.]], PoleType::Concrete, true),
                hand(vec![[79., 1.]], PoleType::Remove, true),
                hand(vec![[200., 0.]], PoleType::Wood, false),
                // The same place again (a lamp set on one pole of a line): no second pole.
                hand(vec![[41., 30.]], PoleType::Concrete, false),
            ],
        );
        assert_eq!(counts, HandCounts { added: 2, replaced: 1, removed: 1 });
        assert_eq!(out.poles.len(), 4);
        assert_eq!((out.poles[1].e, out.poles[1].height, out.poles[1].concrete), (41., 9., Some(true)));
        assert_eq!((out.poles[2].n, out.poles[3].e), (30., 200.));
        // The surveyed span to the replaced pole stays, the one to the removed pole goes, the hand line's span is added;
        // the single pole without wires has none.
        assert_eq!(out.spans, Some(vec![[0, 1], [1, 2]]));
        // Without hand poles the set and its spans are unchanged (stored spans) or linked as the build would.
        assert_eq!(with_hand(set.clone(), &[]).0.spans, Some(link(&set.poles)));
        let stored = Set { spans: Some(vec![[0, 2]]), ..set };
        assert_eq!(with_hand(stored.clone(), &[]).0, stored);
    }

    #[test]
    fn sided_linking_keeps_a_line_off_the_road() {
        // Staggered poles across the road: plain linking takes the short cross spans, sided linking the lines.
        let poles = [pole(0., 0.), pole(30., 30.), pole(0., 60.), pole(30., 90.)];
        let road = [[15., 0.], [15., 100.]];
        let side: Vec<f64> = poles.iter().map(|p| side_of(&road, p.e, p.n)).collect();
        assert_eq!(side, vec![1., -1., 1., -1.]);
        assert_eq!(link(&poles), vec![[0, 1], [2, 3]]);
        assert_eq!(link_sided(&poles, &side), vec![[0, 2], [1, 3]]);
        // Where a line ends, a span crosses the road to carry on.
        let poles = [pole(0., 10.), pole(0., 50.), pole(40., 90.)];
        let road = [[20., 0.], [20., 100.]];
        let side: Vec<f64> = poles.iter().map(|p| side_of(&road, p.e, p.n)).collect();
        assert_eq!(side, vec![1., 1., -1.]);
        assert_eq!(link_sided(&poles, &side), vec![[0, 1], [1, 2]]);
    }

    #[test]
    fn way_spans_follow_the_way_order() {
        // Three poles along a bent way and one nearer across the field: the line takes the way's order.
        let poles = [pole(0., 6.), pole(40., 6.), pole(80., 20.), pole(40., 40.)];
        let way = vec![vec![[-10., 0.], [40., 0.], [90., 30.]]];
        let spans = spans_along(&poles, &way, &[true, true, true, true]);
        assert!(spans.contains(&[0, 1]) && spans.contains(&[1, 2]), "{spans:?}");
        assert!(!spans.iter().any(|s| s.contains(&3)));
        // Only the poles near the way join it.
        let spans = spans_along(&poles, &way, &[true, true, true, false]);
        assert!(spans.contains(&[0, 1]) && spans.contains(&[1, 2]), "{spans:?}");
    }

    #[test]
    fn remap_keeps_only_spans_between_kept_poles() {
        assert_eq!(remap(&[[0, 1], [1, 2], [0, 2]], &[Some(0), None, Some(1)]), vec![[0, 1]]);
        assert!(remap(&[[0, 1]], &[Some(0), None]).is_empty());
    }
}
