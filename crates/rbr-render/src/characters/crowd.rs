//! Our crowd (ours): spectators, photographers and marshals placed from the stage itself and moved by their own clips
//! ([`super::figures`]), on every stage, install or not, retail or converted, in place of the retail scripts' people;
//! and the five car-flip helpers. Reads no retail file.
//!
//! Placement ([`place`], physics axes, z up), seeded and deterministic:
//! - where: hot spots along the driveline: the start and the finish (marshals at the line, spectators about it), the
//!   hairpins and tight corners (the driveline turning more than [`TIGHT`] over [`TURN_SPAN`] either side, on the
//!   inside), the crests and jumps of the `.dls` pace notes (both sides), and a small group every few hundred metres;
//! - how far: the road's edge found across the ground ([`road_edge`]), then [`SAFE`] and a little more back, and at
//!   least [`CLEAR`] from every part of the driveline (a hairpin's other leg);
//! - on what: the collision ground under the spot, walkable ([`WALKABLE`]), within a few metres of the road's height,
//!   reached from the road without a drop or a wall, seeing the road at eye height, with no scenery post (tree, rock,
//!   pole: `.trk` kind 0x16) on it, and apart from the others.
//!
//! Motion ([`Mind`]): idle by default (each figure at its own phase), waving while the car is near, a few steps back
//! (turned away, walking) when it comes close, then waving again from there. Marshals stay and wave.

use super::figures::{Cast, Kind};
use super::load::{Assets, Loaded, Role, Spawn};
use crate::roadside::Post;
use crate::stage::Stage;
use crate::stage_probe::StageProbe;
use glam::{Vec2, Vec3};
use rbr_formats::data::Data;
use std::collections::HashMap;

/// The clips of a crowd figure, in [`super::figures::Cast::figure`] order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Clip {
    Idle = 0,
    /// Its reaction: a cheer, a wave, clapping, or a photographer's picture.
    Cheer = 1,
    Walk = 2,
    Push = 3,
}

/// The driveline resampled every this many metres.
const STEP: f32 = 2.0;
/// A corner: the driveline's heading turns at least this much (degrees) between [`TURN_SPAN`] before and after.
const TIGHT: f32 = 60.0;
/// A hairpin: at least this much.
const HAIRPIN: f32 = 110.0;
const TURN_SPAN: f32 = 20.0;
/// Behind the road's edge, metres, at the least.
const SAFE: f32 = 2.5;
/// A marshal's distance behind the road's edge, metres.
const MARSHAL_SAFE: f32 = 1.2;
/// From any part of the driveline, metres, at the least.
const CLEAR: f32 = 6.0;
/// The road's half width found across the ground is kept within these, metres.
const HALF_WIDTH: [f32; 2] = [2.5, 7.0];
/// The ground's normal at least this far up (about 37 degrees of slope: people stand on banks).
const WALKABLE: f32 = 0.8;
/// The spot's height over the road's there, metres.
const RISE: [f32; 2] = [-2.5, 6.0];
/// Between neighbouring ground samples a metre apart on the way from the road, metres: more is a wall or a drop.
const STEP_UP: f32 = 1.2;
/// Eye height, metres.
const EYE: f32 = 1.6;
/// People stand at least this far apart, metres.
const APART: f32 = 0.9;
/// A group every this many metres of open stage, give or take half.
const GROUP_EVERY: f32 = 320.0;
/// At most this many people (cost: each is about ten meshes skinned on the CPU while in view).
const MOST: usize = 160;

/// One placed figure (stage axes, y up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Spot {
    pub kind: Kind,
    pub position: Vec3,
    /// Turn about y facing the road, radians (a figure faces -z).
    pub yaw: f32,
    /// Away from the road, unit, horizontal.
    pub back: Vec3,
    /// How far it can step back on level open ground, metres (at most [`STEP_BACK`]).
    pub room: f32,
    /// What it is there for (reports).
    pub why: Why,
}

/// How far a figure at `spot` (height `h`) can step back along `side` on near level ground clear of foliage and
/// scenery, metres, at most [`STEP_BACK`].
fn room(g: &Ground<'_>, spot: Vec2, h: f32, side: Vec2) -> f32 {
    let mut x = 0.0;
    while x < STEP_BACK {
        let p = spot + side * (x + 0.4);
        let clear = ground(g.probe, p, h).is_some_and(|(hx, n)| (hx - h).abs() < 0.35 && n.z >= WALKABLE)
            && !g.cover.at(p, h + 0.2, h + 1.8)
            && !g.posts.iter().any(|q| q.at.distance(p) < q.radius + 0.5 && q.bottom < h + 2.0 && q.top > h);
        if !clear {
            break;
        }
        x += 0.4;
    }
    x.min(STEP_BACK)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Why {
    Start,
    Finish,
    Hairpin,
    Corner,
    Crest,
    Open,
}

/// What the stage gives the placement (physics axes, z up).
pub(super) struct Ground<'a> {
    /// The driveline's points and their stage distances (`.trk` kind 0x14).
    pub points: &'a [Vec3],
    pub distances: &'a [f32],
    pub probe: &'a StageProbe,
    pub posts: &'a [Post],
    pub start: Option<f32>,
    pub finish: Option<f32>,
    /// The crest and jump pace notes' distances.
    pub crests: &'a [f32],
    /// Foliage drawn without collision ([`Cover`]).
    pub cover: &'a Cover,
}

/// Where the stage draws foliage (alpha-tested faces: bushes, tree crowns, hedges) by 1 m square, physics axes: the
/// lowest and highest point of the faces over each square. A converted stage's bushes have no collision.
#[derive(Debug, Default)]
pub(super) struct Cover(HashMap<(i32, i32), (f32, f32)>);

impl Cover {
    /// Faces larger than this across, metres, are not foliage (a fence's sheet, a decal strip).
    const LARGEST: f32 = 8.0;

    pub(super) fn of(meshes: &[crate::stage::Mesh]) -> Cover {
        let mut cover = HashMap::new();
        for mesh in meshes.iter().filter(|m| m.layer != crate::stage::Layer::Sky) {
            for draw in mesh.draws.iter().filter(|d| d.state.alpha_ref.is_some() && d.state.depth_write) {
                let Some(indices) = mesh.indices.get(draw.indices.clone()) else { continue };
                for tri in indices.chunks_exact(3) {
                    let at = |k: usize| mesh.vertices.get(tri[k] as usize).map(|v| Vec3::from(v.position));
                    let (Some(a), Some(b), Some(c)) = (at(0), at(1), at(2)) else { continue };
                    let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
                    if (hi - lo).max_element() > Self::LARGEST {
                        continue;
                    }
                    // Stage axes, y up: the square is x and z, the height y.
                    for x in lo.x.floor() as i32..=hi.x.floor() as i32 {
                        for z in lo.z.floor() as i32..=hi.z.floor() as i32 {
                            let e = cover.entry((x, z)).or_insert((lo.y, hi.y));
                            *e = (e.0.min(lo.y), e.1.max(hi.y));
                        }
                    }
                }
            }
        }
        Cover(cover)
    }

    /// Whether foliage stands within a metre of `p` (physics axes, horizontal) between `low` and `high`.
    fn at(&self, p: Vec2, low: f32, high: f32) -> bool {
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        (x - 1..=x + 1)
            .any(|x| (y - 1..=y + 1).any(|y| self.0.get(&(x, y)).is_some_and(|&(lo, hi)| lo < high && hi > low)))
    }
}

/// A hot spot: around stage distance `at`, `count` people within `spread` metres along, on `side` (+1 left, -1
/// right, 0 either), each standing `extra` metres or less further back than the least.
struct Hot {
    why: Why,
    at: f32,
    spread: f32,
    count: usize,
    side: f32,
    extra: f32,
    marshals: usize,
}

/// SplitMix64 (ours): the placement's draws.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `[a, b)`.
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * ((self.next() >> 40) as f32 / (1u64 << 24) as f32)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// The driveline resampled every [`STEP`] metres: points, unit horizontal tangents.
struct Line {
    first: f32,
    points: Vec<Vec3>,
    tangents: Vec<Vec2>,
    /// The points by 16 m square, for the clearance test.
    cells: HashMap<(i32, i32), Vec<u32>>,
}

const LINE_CELL: f32 = 16.0;

fn cell(p: Vec2) -> (i32, i32) {
    ((p.x / LINE_CELL).floor() as i32, (p.y / LINE_CELL).floor() as i32)
}

impl Line {
    fn new(points: &[Vec3], distances: &[f32]) -> Option<Line> {
        let (&first, &last) = (distances.first()?, distances.last()?);
        let n = ((last - first) / STEP) as usize + 1;
        let points: Vec<Vec3> = (0..n).filter_map(|i| point_at(points, distances, first + i as f32 * STEP)).collect();
        if points.len() < 4 {
            return None;
        }
        let tangents = (0..points.len())
            .map(|i| {
                let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(points.len() - 1)]);
                (b - a).truncate().normalize_or_zero()
            })
            .collect();
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, p) in points.iter().enumerate() {
            cells.entry(cell(p.truncate())).or_default().push(i as u32);
        }
        Some(Line { first, points, tangents, cells })
    }

    fn index(&self, distance: f32) -> usize {
        (((distance - self.first) / STEP).round().max(0.0) as usize).min(self.points.len() - 1)
    }

    /// The signed turn of the heading (degrees, left positive) from `span` metres before `i` to as far after.
    fn turn(&self, i: usize, span: f32) -> f32 {
        let k = (span / STEP) as usize;
        let (a, b) = (self.tangents[i.saturating_sub(k)], self.tangents[(i + k).min(self.points.len() - 1)]);
        a.perp_dot(b).atan2(a.dot(b)).to_degrees()
    }

    /// The horizontal distance from `p` to the nearest resampled point (within a square's reach, else infinity).
    fn clearance(&self, p: Vec2) -> f32 {
        let (cx, cy) = cell(p);
        let mut best = f32::INFINITY;
        for x in cx - 1..=cx + 1 {
            for y in cy - 1..=cy + 1 {
                for &i in self.cells.get(&(x, y)).into_iter().flatten() {
                    best = best.min(self.points[i as usize].truncate().distance(p));
                }
            }
        }
        best
    }
}

/// The driveline's point at stage distance `distance`, held at either end.
fn point_at(points: &[Vec3], distances: &[f32], distance: f32) -> Option<Vec3> {
    let next = distances.iter().position(|&v| v > distance);
    match next {
        Some(0) => points.first().copied(),
        None => points.last().copied(),
        Some(k) => {
            let (a, b) = (distances[k - 1], distances[k]);
            let f = if b > a { (distance - a) / (b - a) } else { 0.0 };
            Some(points.get(k - 1)?.lerp(*points.get(k)?, f))
        }
    }
}

/// The ground under `p` (its height and normal), probed down from well above.
fn ground(probe: &StageProbe, p: Vec2, around: f32) -> Option<(f32, Vec3)> {
    let hit = probe.segment(p.extend(around + 40.0), p.extend(around - 40.0))?;
    Some((hit.point.z, hit.normal))
}

/// How far the road reaches from the driveline at `centre` toward `side` (unit, horizontal), metres: where the
/// ground stops following the road's own cross slope (more than 0.2 m off it) or tilts away, within [`HALF_WIDTH`].
fn road_edge(probe: &StageProbe, centre: Vec3, side: Vec2) -> f32 {
    let at = |x: f32| ground(probe, centre.truncate() + side * x, centre.z);
    let Some((h0, _)) = at(0.0) else { return HALF_WIDTH[0] };
    let slope = at(1.5).map_or(0.0, |(h, _)| (h - h0) / 1.5);
    let mut x = 2.0;
    while x < HALF_WIDTH[1] {
        match at(x) {
            Some((h, n)) if (h - (h0 + slope * x)).abs() < 0.2 && n.z > 0.95 => x += 0.5,
            _ => break,
        }
    }
    x.clamp(HALF_WIDTH[0], HALF_WIDTH[1])
}

/// Why a spot was refused (the placement's tally, `RERBR_CROWD_DUMP`).
type Refused = &'static str;

/// The least distance of a figure from the driveline's centre where the road reaches `edge` from it: a marshal
/// stands by the road ([`MARSHAL_SAFE`]), the spectators further back.
fn least(edge: f32, kind: Kind) -> f32 {
    match kind {
        Kind::Marshal => edge + MARSHAL_SAFE,
        _ => (edge + SAFE).max(CLEAR),
    }
}

/// Whether a figure may stand at `spot` (horizontal) beside the road point `road` toward `side`: its height, else
/// why not. `waist`: plants up to the waist are fine (a marshal at the line).
#[allow(clippy::too_many_arguments)]
fn stand(
    g: &Ground<'_>,
    line: &Line,
    road: Vec3,
    side: Vec2,
    edge: f32,
    margin: f32,
    spot: Vec2,
    waist: bool,
) -> Result<f32, Refused> {
    let (h, n) = ground(g.probe, spot, road.z).ok_or("no ground")?;
    if n.z < WALKABLE {
        return Err("steep");
    }
    if !(RISE[0]..=RISE[1]).contains(&(h - road.z)) {
        return Err("height");
    }
    // Every part of the driveline (a hairpin's other leg), give or take the resampling.
    if line.clearance(spot) < margin - 0.5 {
        return Err("near the road");
    }
    // From the road's edge to the spot a metre at a time: ground all the way, no wall or drop.
    let reach = (spot - road.truncate()).length();
    let mut last = ground(g.probe, road.truncate() + side * edge, road.z).ok_or("no ground")?.0;
    let mut x = edge + 1.0;
    while x < reach {
        let (hx, _) = ground(g.probe, road.truncate() + side * x, road.z).ok_or("gap")?;
        if (hx - last).abs() > STEP_UP {
            return Err("wall or drop");
        }
        (last, x) = (hx, x + 1.0);
    }
    if (h - last).abs() > STEP_UP {
        return Err("wall or drop");
    }
    // No tree, rock or pole on it.
    if g.posts.iter().any(|p| p.at.distance(spot) < p.radius + 0.6 && p.bottom < h + 2.0 && p.top > h) {
        return Err("scenery");
    }
    if g.cover.at(spot, h + if waist { 1.0 } else { 0.2 }, h + 1.8) {
        return Err("foliage");
    }
    // Seeing the road.
    if g.probe.segment(spot.extend(h + EYE), road + Vec3::Z * 1.0).is_some() {
        return Err("no sight");
    }
    Ok(h)
}

/// The hot spots of the stage, by its driveline and markers.
fn hot_spots(g: &Ground<'_>, line: &Line, rng: &mut Rng) -> Vec<Hot> {
    let first = line.first;
    let last = first + (line.points.len() - 1) as f32 * STEP;
    let start = g.start.unwrap_or(first + 10.0).clamp(first, last);
    let finish = g.finish.unwrap_or(last - 50.0).clamp(first, last);
    let mut hot = vec![
        Hot { why: Why::Start, at: start + 8.0, spread: 8.0, count: 2, side: 0.0, extra: 0.0, marshals: 2 },
        Hot { why: Why::Start, at: start + 8.0, spread: 35.0, count: 12, side: 0.0, extra: 6.0, marshals: 0 },
        Hot { why: Why::Finish, at: finish + 8.0, spread: 8.0, count: 2, side: 0.0, extra: 0.0, marshals: 2 },
        Hot { why: Why::Finish, at: finish - 30.0, spread: 40.0, count: 12, side: 0.0, extra: 6.0, marshals: 0 },
    ];
    // The corners: per stretch turning more than TIGHT, its sharpest point, on the inside.
    let mut i = 0;
    while i < line.points.len() {
        let turn = line.turn(i, TURN_SPAN);
        if turn.abs() < TIGHT {
            i += 1;
            continue;
        }
        let mut best = (i, turn);
        while i < line.points.len() && line.turn(i, TURN_SPAN).abs() >= TIGHT {
            let t = line.turn(i, TURN_SPAN);
            if t.abs() > best.1.abs() {
                best = (i, t);
            }
            i += 1;
        }
        let at = first + best.0 as f32 * STEP;
        if (at - start).abs() > 60.0 && (at - finish).abs() > 60.0 {
            let (why, count) = if best.1.abs() >= HAIRPIN { (Why::Hairpin, 10) } else { (Why::Corner, 5) };
            let side = best.1.signum();
            hot.push(Hot { why, at, spread: 22.0, count, side, extra: 5.0, marshals: 0 });
        }
    }
    for &at in g.crests.iter().filter(|&&d| d > start + 60.0 && d < finish - 60.0) {
        hot.push(Hot { why: Why::Crest, at: at + 8.0, spread: 14.0, count: 6, side: 0.0, extra: 4.0, marshals: 0 });
    }
    // A small group now and then between them.
    let mut at = start + rng.range(0.5, 1.5) * GROUP_EVERY;
    while at < finish - 60.0 {
        if hot.iter().all(|h| (h.at - at).abs() > 80.0) {
            let count = 1 + rng.below(3);
            let side = if rng.below(2) == 0 { 1.0 } else { -1.0 };
            hot.push(Hot { why: Why::Open, at, spread: 4.0, count, side, extra: 3.0, marshals: 0 });
        }
        at += rng.range(0.5, 1.5) * GROUP_EVERY;
    }
    // Within the budget: the start and finish, then the open groups (small, spread over the stage), the crests, the
    // hairpins and the corners while it lasts (the order stays the stage's within each).
    let rank = |w: Why| match w {
        Why::Start | Why::Finish => 0,
        Why::Open => 1,
        Why::Crest => 2,
        Why::Hairpin => 3,
        Why::Corner => 4,
    };
    hot.sort_by_key(|h| rank(h.why));
    let mut left = MOST;
    hot.retain(|h| {
        let keep = h.count <= left;
        left = left.saturating_sub(if keep { h.count } else { 0 });
        keep
    });
    hot
}

/// The stage's crowd, seeded by `seed`: the same seed gives the same crowd.
pub(super) fn place(g: &Ground<'_>, seed: u32) -> Vec<Spot> {
    let Some(line) = Line::new(g.points, g.distances) else { return Vec::new() };
    let mut rng = Rng(u64::from(seed) ^ 0x6372_6f77_6400_0000);
    let mut spots: Vec<Spot> = Vec::new();
    let mut taken: Vec<Vec2> = Vec::new();
    let mut refused: std::collections::BTreeMap<Refused, usize> = Default::default();
    let dump = std::env::var_os("RERBR_CROWD_DUMP").is_some();
    if dump {
        let end = line.first + (line.points.len() - 1) as f32 * STEP;
        eprintln!(
            "crowd: driveline {:.0}..{end:.0} m, start {:?}, finish {:?}, crests {}",
            line.first,
            g.start,
            g.finish,
            g.crests.len()
        );
    }
    for hot in hot_spots(g, &line, &mut rng) {
        let before = refused.clone();
        let photographer = rng.below(2) == 0;
        // Marshals stand at the line on either side.
        for k in 0..hot.count {
            if spots.len() >= MOST {
                break;
            }
            // At a hairpin, a corner or a crest, one group in two has a photographer at the front.
            let kind = match hot.why {
                _ if k < hot.marshals => Kind::Marshal,
                Why::Hairpin | Why::Corner | Why::Crest if k == 0 && photographer => Kind::Media,
                _ => Kind::Spectator,
            };
            let tries = if kind == Kind::Marshal { 24 } else { 8 };
            for _ in 0..tries {
                let at = hot.at + rng.range(-hot.spread, hot.spread);
                let i = line.index(at);
                let road = line.points[i];
                let t = line.tangents[i];
                let sign = match (hot.side, kind) {
                    (_, Kind::Marshal) => {
                        if k % 2 == 0 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    (s, _) if s != 0.0 => s,
                    _ => {
                        if rng.below(2) == 0 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                };
                let side = t.perp() * sign;
                let edge = road_edge(g.probe, road, side);
                // At the start the cars go slowly: the crowd stands by the road there, as the marshals.
                let margin = least(edge, if hot.why == Why::Start { Kind::Marshal } else { kind });
                let back = margin + rng.range(0.0, hot.extra.max(0.5));
                let spot = road.truncate() + side * back + t * rng.range(-1.0, 1.0);
                if taken.iter().any(|p| p.distance(spot) < APART) {
                    *refused.entry("crowded").or_default() += 1;
                    continue;
                }
                let h = match stand(g, &line, road, side, edge, margin, spot, kind == Kind::Marshal) {
                    Ok(h) => h,
                    Err(why) => {
                        *refused.entry(why).or_default() += 1;
                        continue;
                    }
                };
                // Facing the road a little ahead or behind, give or take.
                let look = (road.truncate() + t * rng.range(-6.0, 6.0) - spot).normalize_or_zero();
                let face = Vec3::new(look.x, 0.0, look.y);
                taken.push(spot);
                spots.push(Spot {
                    kind,
                    position: Vec3::new(spot.x, h, spot.y),
                    yaw: yaw(face),
                    back: Vec3::new(side.x, 0.0, side.y),
                    room: room(g, spot, h, side),
                    why: hot.why,
                });
                break;
            }
        }
        if dump && matches!(hot.why, Why::Start | Why::Finish) {
            let now: Vec<_> =
                refused.iter().map(|(k, v)| (*k, v - before.get(k).unwrap_or(&0))).filter(|e| e.1 > 0).collect();
            eprintln!("crowd: {:?} at {:.0}: refused {now:?}", hot.why, hot.at);
        }
    }
    if dump {
        eprintln!("crowd: refused {refused:?}");
    }
    spots
}

/// Our crowd's object ids start here (clear of the `.lbs` items' and the triggers').
const FIRST_ID: u32 = 0x4352_0000;
/// Figures further than this from every eye are not drawn, metres.
pub(super) const FAR: f32 = 250.0;

/// Figures nearer than this to an eye are re-skinned every frame, metres; the farther ones one frame in
/// [`FAR_EVERY`] (CPU skinning costs about half a millisecond a figure).
pub(super) const NEAR_SKIN: f32 = 50.0;
/// Figures nearer than this to an eye draw their full meshes, the farther ones their decimated ones, metres.
pub(super) const LOD_NEAR: f32 = 30.0;
pub(super) const FAR_EVERY: usize = 4;

/// Whether a pace note's tag is a crest or a jump.
pub(super) fn crest(tag: u32) -> bool {
    tag == rbr_formats::markers::TAG_CREST || tag == rbr_formats::markers::TAG_JUMP
}

/// The car-flip helpers (`E03CarFlipInit`'s five spectators, ours): who each is.
const FLIP_HELPERS: [Kind; 5] = [Kind::Marshal, Kind::Spectator, Kind::Marshal, Kind::Spectator, Kind::Marshal];

/// Places our crowd on the stage ([`place`]) and adds its figures to `loaded` (models and clips, textures to
/// `stage`): each figure's mind by its spawn id. With `flip`, the five car-flip helpers too ([`Role::Flip`], placed
/// by the event, [`super::Characters`]). `winter`: a snow stage.
pub(super) fn spawn(
    loaded: &mut Loaded,
    data: &Data,
    stage: &mut Stage,
    g: Option<&Ground<'_>>,
    seed: u32,
    (winter, flip): (bool, bool),
) -> HashMap<u32, Mind> {
    let mut minds = HashMap::new();
    let mut cast = Cast::new(winter);
    let started = std::time::Instant::now();
    let spots = g.map(|g| place(g, seed)).unwrap_or_default();
    let mut assets = Assets::new(data, stage);
    let mut rng = Rng(u64::from(seed) ^ 0x6669_6775_7265_7300);
    for (n, kind) in FLIP_HELPERS.iter().enumerate().filter(|_| flip) {
        let Some((model, clips)) = cast.figure(*kind, 3 * n + 1, &mut loaded.models, &mut loaded.clips, &mut assets)
        else {
            continue;
        };
        loaded.spawns.push(Spawn {
            id: n as u32 + 1,
            key: format!("flip_{n}"),
            load: "ours:flip".into(),
            run: None,
            position: Vec3::ZERO,
            degrees: Vec3::ZERO,
            scale: 1.0,
            model,
            clips,
            role: Role::Flip(n),
        });
    }
    for (n, spot) in spots.iter().enumerate() {
        let pick = rng.below(64);
        let Some((model, clips)) = cast.figure(spot.kind, pick, &mut loaded.models, &mut loaded.clips, &mut assets)
        else {
            continue;
        };
        let id = FIRST_ID + n as u32;
        loaded.spawns.push(Spawn {
            id,
            key: format!("crowd_{n}"),
            load: format!("ours:crowd:{:?}", spot.why),
            run: None,
            position: spot.position,
            degrees: Vec3::new(0.0, spot.yaw / 0.01745, 0.0),
            scale: 1.0,
            model,
            clips,
            role: Role::Stage,
        });
        minds.insert(id, Mind::new(spot, rng.range(0.0, 4.0)));
    }
    stage.textures.extend(assets.textures);
    if std::env::var_os("RERBR_CROWD_DUMP").is_some() {
        for s in &spots {
            let p = s.position;
            eprintln!(
                "crowd: {:?} {:?} at {:.1},{:.1},{:.1} back {:.2},{:.2}",
                s.why, s.kind, p.x, p.y, p.z, s.back.x, s.back.z
            );
        }
    }
    let mut by: std::collections::BTreeMap<Why, usize> = Default::default();
    for spot in &spots {
        *by.entry(spot.why).or_default() += 1;
    }
    eprintln!(
        "crowd (ours): {} figures ({} marshals) placed in {} ms: {by:?}",
        minds.len(),
        spots.iter().filter(|s| s.kind == Kind::Marshal).count(),
        started.elapsed().as_millis()
    );
    minds
}

/// Where flip helper `k` (0..3 of its group) stands to push the car at `car` (stage axes, y up) back onto its wheels
/// and its turn about y: on the side of the car toward the driveline point `road` (where they came from; with the car
/// on the line, the side `turn` picks), 1.6 m from the car's middle, the three 0.85 m apart along the driveline
/// direction `along`, facing the car, on the `ground` under them (its height, else 0.7 m under the car's middle).
pub(super) fn flip_spot(
    car: Vec3,
    road: Vec3,
    along: Vec3,
    turn: bool,
    k: usize,
    ground: impl Fn(Vec3) -> Option<f32>,
) -> (Vec3, f32) {
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let along = flat(along).normalize_or(Vec3::Z);
    let across = Vec3::new(-along.z, 0.0, along.x) * if turn { -1.0 } else { 1.0 };
    let away = flat(car - road);
    let into = if away.length() > 0.5 { away.normalize() } else { across };
    let at = car - into * 1.6 + along * (k as f32 - 1.0) * 0.85;
    let y = ground(at).unwrap_or(car.y - 0.7);
    (Vec3::new(at.x, y, at.z), yaw(into))
}

/// The turn about y that faces a figure (facing -z once mirrored) along `f` (stage axes, horizontal).
pub(super) fn yaw(f: Vec3) -> f32 {
    (-f.x).atan2(-f.z)
}

/// How far a spectator steps back, metres, and how fast, m/s.
const STEP_BACK: f32 = 1.8;
const WALK_SPEED: f32 = 1.1;
/// The car within this many metres: waving; beyond [`CALM`]: idle again.
const NEAR: f32 = 70.0;
const CALM: f32 = 90.0;
/// The car within this many metres: stepping back.
const CLOSE: f32 = 18.0;

/// What a crowd figure is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mood {
    Idle,
    Cheer,
    Back,
}

/// A crowd figure's behaviour (ours).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Mind {
    pub kind: Kind,
    pub home: Vec3,
    pub yaw: f32,
    pub back: Vec3,
    pub mood: Mood,
    /// How far it can step back, metres ([`Spot::room`]).
    pub room: f32,
    /// How far it has stepped back, metres.
    pub stepped: f32,
    /// Its clips' phase, seconds, so the crowd does not move in step.
    pub phase: f32,
}

impl Mind {
    pub(super) fn new(spot: &Spot, phase: f32) -> Mind {
        Mind {
            kind: spot.kind,
            home: spot.position,
            yaw: spot.yaw,
            back: spot.back,
            room: spot.room,
            mood: Mood::Idle,
            stepped: 0.0,
            phase,
        }
    }

    pub(super) fn reset(&mut self) {
        (self.mood, self.stepped) = (Mood::Idle, 0.0);
    }

    /// One step of `dt` seconds with the car at `car` (stage axes; `None`: no car): the mood after it.
    pub(super) fn step(&mut self, dt: f32, car: Option<Vec3>) -> Mood {
        let near = car.map_or(f32::INFINITY, |c| c.distance(self.home + self.back * self.stepped));
        self.mood = match (self.kind, self.mood) {
            (Kind::Spectator, _) if near < CLOSE && self.stepped < self.room => Mood::Back,
            (_, Mood::Idle) if near < NEAR => Mood::Cheer,
            (_, Mood::Cheer | Mood::Back) if near > CALM => Mood::Idle,
            (_, Mood::Back) => Mood::Cheer,
            (_, mood) => mood,
        };
        if self.mood == Mood::Back {
            self.stepped = (self.stepped + WALK_SPEED * dt).min(self.room);
        }
        self.mood
    }

    /// Where it stands now and its turn about y: walking back it faces away from the road.
    pub(super) fn pose(&self) -> (Vec3, f32) {
        let turn = if self.mood == Mood::Back { yaw(self.back) } else { self.yaw };
        (self.home + self.back * self.stepped, turn)
    }

    pub(super) fn clip(&self) -> Clip {
        match self.mood {
            Mood::Idle => Clip::Idle,
            Mood::Cheer => Clip::Cheer,
            Mood::Back => Clip::Walk,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat square of ground, `half` metres about the origin, at height 0 (physics axes).
    fn flat(half: f32) -> StageProbe {
        let (a, b, c, d) = (
            Vec3::new(-half, -half, 0.0),
            Vec3::new(half, -half, 0.0),
            Vec3::new(half, half, 0.0),
            Vec3::new(-half, half, 0.0),
        );
        // Front faces look up: the probe's normal is (v2 - v0) x (v1 - v0).
        StageProbe::from_triangles(&[[a, c, b], [a, d, c]])
    }

    fn straight() -> (Vec<Vec3>, Vec<f32>) {
        let points: Vec<Vec3> = (0..=50).map(|i| Vec3::new(0.0, -400.0 + i as f32 * 16.0, 0.0)).collect();
        let distances = (0..=50).map(|i| i as f32 * 16.0).collect();
        (points, distances)
    }

    #[test]
    fn same_seed_same_crowd_off_the_road() {
        let probe = flat(500.0);
        let (points, distances) = straight();
        let g = Ground {
            points: &points,
            distances: &distances,
            probe: &probe,
            posts: &[],
            start: Some(20.0),
            finish: Some(780.0),
            crests: &[],
            cover: &Cover::default(),
        };
        let a = place(&g, 7);
        assert!(a.len() > 20, "{} placed", a.len());
        assert_eq!(a, place(&g, 7));
        assert_ne!(a, place(&g, 8));
        for s in &a {
            // The driveline runs along x = 0 (stage x): everyone stands clear of it, on the ground.
            assert!(s.position.x.abs() >= CLEAR - 1e-3, "{s:?}");
            assert!(s.position.y.abs() < 1e-3);
        }
        assert_eq!(a.iter().filter(|s| s.kind == Kind::Marshal).count(), 4);
    }

    #[test]
    fn a_post_keeps_people_off() {
        let probe = flat(500.0);
        let (points, distances) = straight();
        let posts: Vec<Post> = (-500..500)
            .flat_map(|y| {
                (-20..=20).map(move |x| Post {
                    at: Vec2::new(x as f32, y as f32),
                    radius: 0.5,
                    bottom: -1.0,
                    top: 10.0,
                    hardness: 1.0,
                    growth: None,
                })
            })
            .collect();
        let g = Ground {
            points: &points,
            distances: &distances,
            probe: &probe,
            posts: &posts,
            start: None,
            finish: None,
            crests: &[],
            cover: &Cover::default(),
        };
        let placed = place(&g, 1);
        assert!(placed.is_empty(), "{placed:?}");
    }

    #[test]
    fn spectators_step_back_and_cheer() {
        let spot = Spot {
            kind: Kind::Spectator,
            position: Vec3::ZERO,
            yaw: 0.0,
            back: Vec3::X,
            room: STEP_BACK,
            why: Why::Open,
        };
        let mut mind = Mind::new(&spot, 0.0);
        assert_eq!(mind.step(0.1, None), Mood::Idle);
        assert_eq!(mind.step(0.1, Some(Vec3::new(-50.0, 0.0, 0.0))), Mood::Cheer);
        assert_eq!(mind.step(0.1, Some(Vec3::new(-10.0, 0.0, 0.0))), Mood::Back);
        for _ in 0..40 {
            mind.step(0.1, Some(Vec3::new(-10.0, 0.0, 0.0)));
        }
        assert_eq!(mind.stepped, STEP_BACK);
        assert_eq!(mind.mood, Mood::Cheer);
        assert_eq!(mind.step(0.1, Some(Vec3::new(-200.0, 0.0, 0.0))), Mood::Idle);
    }
}
