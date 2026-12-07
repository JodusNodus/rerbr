//! Hedge sections (`scripts/track-maker/species-trees.py --hedges`): hawthorn, blackthorn, hazel and beech hedges, trimmed
//! and overgrown, 3 and 5 m long, 1.5-2.8 m high, in November states (full, half, bare). Each is real twig and leaf-card
//! geometry as a near model plus one stretched card (a single view of the section from the side: `card_count` 1) for the
//! distance, so a row of sections reads as varied twigs and gaps instead of domes of one view.
//!
//! This module only loads and places the sections: [`HedgeSet::place_line`] lays them along any polyline, stretched to fit.
//! Where hedges go (detection, OSM ways, heights) is the placement's business; a caller takes the prototypes from
//! `Models::hedges` and draws the `Placed` it returns.
use crate::hedgebox::{self, Ends, LEVELS};
use crate::treemodel;
use crate::treeset::{self, hash};
use rbr_btb_writer::gltf::Gltf;
use rbr_btb_writer::trees::{self as shared, Placed, Prototype, Sampler};
use rbr_image::Image;
use std::collections::HashMap;
use std::path::Path;

/// The gain on the cards and parts (the generator's colours are natural; the stage is November under cloud).
pub const GRADE: [f32; 3] = [0.52, 0.54, 0.44];
/// The privet's gain: its atlas is a muted dark green, the stage's light wants a mid green.
/// How much of the leaf light-and-dark a trimmed section (and the privet) keeps ([`treeset::flattened`]): the clipped wall reads evenly green, not camouflaged.
const TRIMMED_CONTRAST: f32 = 0.8;
const PRIVET_GRADE: [f32; 3] = [0.4, 0.5, 0.3];
/// Side of the section's card picture, texels.
const CARD: u32 = 512;
const SUPERSAMPLE: u32 = 2;
/// The near model: the detailed voxel method (900 overlapping quads of the section's own rendered tiles, bark-textured stems). The
/// section's own mesh (`Method::MESH`) drew flat opaque brown leaf squares and floating leaf layers beside the road (Chevron s 5300).
const MESH: treemodel::Method = treemodel::Method::DETAILED;

fn tone(g: [f32; 3], by: [f32; 3]) -> [f32; 3] {
    [g[0] * by[0], g[1] * by[1], g[2] * by[2]]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Hawthorn,
    Blackthorn,
    Hazel,
    Beech,
    /// A village's clipped evergreen hedge: small dark leaves, kept all winter (`species-trees.py`).
    Privet,
    /// A clipped box hedge ([`crate::hedgebox`]): one tileable leaf picture on a real mesh, a species of the village's hedges.
    ClipBeech,
    ClipPrivet,
    ClipConifer,
    ClipHornbeam,
    /// A lane or field hedge flailed once a year ([`crate::hedgeleaf::LANE`]) on the same mesh, rougher: dense and dark.
    ClipLane,
    /// A hedge let grow: the lane hedge's picture with bare twig crowns over the top ([`Upkeep::Overgrown`]'s body).
    ClipWild,
    /// A low field hedge flailed to a metre or so ([`crate::hedgeleaf::TWIG`]): stems and cut twigs, see-through at the foot.
    ClipTwig,
}

/// How a hedge row is kept, which decides its look and height: by where it stands (a house's garden, the lane, a field), how
/// high the leaf-off LiDAR has it, and its hash (neighbouring rows differ, as their owners do).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upkeep {
    /// A garden's clipped hedge (beech, hornbeam, privet, conifer): by a house.
    Clipped,
    /// Flailed once a year: a dense dark hedge with a flat, ragged top ([`Species::ClipLane`]).
    Flailed,
    /// Flailed low: a field hedge of a metre or so, twiggy and see-through ([`Species::ClipTwig`]).
    Low,
    /// Let grow: a body under bare crowns and small trees (`treeset::hedge_rows`).
    Overgrown,
}

/// Shares (of 100) of the lane's rows that are let grow, flailed and (the rest) flailed low; a lane row this high (m, its
/// mean) or more is let grow whatever its hash, one under [`LOW_UNDER`] is never let grow.
const LANE_SHARES: (u64, u64) = (50, 85);
pub const LANE_TALL: f64 = 2.4;
const LOW_UNDER: f64 = 1.0;
/// Shares of a field's rows from [`WILD_FROM`]: let grow (the rest flailed); under it: flailed low (the rest flailed).
const FIELD_TALL_WILD: u64 = 60;
const FIELD_LOW: u64 = 65;

/// How the row is kept: `neat` by a house, `by_lane` within the lane's reach, `mean` its LiDAR height, `forced` inside a
/// stage `overgrown` entry, `bits` its hash.
pub fn upkeep(neat: bool, by_lane: bool, mean: f64, forced: bool, bits: u64) -> Upkeep {
    let roll = (bits >> 12) % 100;
    let pick = |share, a, b| if roll < share { a } else { b };
    match () {
        _ if neat => Upkeep::Clipped,
        _ if forced => Upkeep::Overgrown,
        _ if by_lane && mean >= LANE_TALL => Upkeep::Overgrown,
        _ if by_lane && mean < LOW_UNDER => pick(50, Upkeep::Low, Upkeep::Flailed),
        _ if by_lane => match roll {
            r if r < LANE_SHARES.0 => Upkeep::Overgrown,
            r if r < LANE_SHARES.1 => Upkeep::Flailed,
            _ => Upkeep::Low,
        },
        _ if mean >= WILD_FROM => pick(FIELD_TALL_WILD, Upkeep::Overgrown, Upkeep::Flailed),
        _ => pick(FIELD_LOW, Upkeep::Low, Upkeep::Flailed),
    }
}

/// The drawn height of a flailed or low row at a point the LiDAR has at `h` m (its leaf-off returns undershoot): a flailed
/// lane hedge 1.5-2.4 m, a flailed field one 1.3-2.2 m, a low one 0.9-1.5 m.
pub fn kept_height(upkeep: Upkeep, by_lane: bool, h: f64) -> f64 {
    match upkeep {
        Upkeep::Low => (h * 1.1).clamp(0.9, 1.5),
        Upkeep::Flailed if by_lane => (h * 1.4).clamp(1.5, 2.4),
        Upkeep::Flailed => (h * 1.2).clamp(1.3, 2.2),
        _ => h,
    }
}

impl Species {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "hawthorn" => Self::Hawthorn,
            "blackthorn" => Self::Blackthorn,
            "hazel" => Self::Hazel,
            "beech" => Self::Beech,
            "privet" => Self::Privet,
            _ => return None,
        })
    }

    /// The clipped species a hand hedge's free text names (`conifer (leyland), clipped`, `beech`), if any. A field
    /// species (hawthorn, blackthorn, hazel) cut level is the flailed lane hedge, not a village one by the row's hash:
    /// a clipped hawthorn row drew privet green (46, 67, 38) where the video's measure 51, 56, 49 and 59, 62, 52 (Theux
    /// 5.8 km).
    pub fn clipped(text: &str) -> Option<Self> {
        let text = text.to_lowercase();
        let named = |names: &[&str]| names.iter().any(|n| text.contains(n));
        if named(&["conifer", "thuja", "leyland", "cypress", "spruce", "yew"]) {
            Some(Self::ClipConifer)
        } else if named(&["hornbeam"]) {
            Some(Self::ClipHornbeam)
        } else if named(&["beech"]) {
            Some(Self::ClipBeech)
        } else if named(&["privet", "laurel", "box"]) {
            Some(Self::ClipPrivet)
        } else if named(&["hawthorn", "blackthorn", "hazel"]) {
            Some(Self::ClipLane)
        } else {
            None
        }
    }

    /// The gain on the species' atlas and parts: the broadleaf grade, the privet's dark green evergreen leaf lifted to a clipped hedge's.
    fn grade(self) -> [f32; 3] {
        match self {
            Self::Privet => PRIVET_GRADE,
            Self::ClipBeech
            | Self::ClipPrivet
            | Self::ClipConifer
            | Self::ClipHornbeam
            | Self::ClipLane
            | Self::ClipWild
            | Self::ClipTwig => [1.; 3],
            // The generated leaf is yellow (hazel, beech) or tan: pulled toward the olive green of the video's hedges.
            Self::Hazel => tone(GRADE, [0.8, 1., 0.9]),
            Self::Beech => tone(GRADE, [0.62, 0.92, 0.8]),
            Self::Blackthorn => tone(GRADE, [0.95, 1.05, 0.9]),
            Self::Hawthorn => tone(GRADE, [0.85, 1.0, 0.8]),
        }
    }

    /// Shares (full, half, bare) of a November hedge's sections: the video's hedgerows are nearly all in leaf. The two
    /// species laid keep to full: the half and bare near models were not checked (the section's own mesh drew brown planks).
    fn states(self) -> [u32; 3] {
        match self {
            Self::Hawthorn => [1, 0, 0],
            Self::Blackthorn => [2, 5, 3],
            Self::Hazel => [5, 3, 2],
            Self::Beech => [8, 2, 0],
            Self::Privet
            | Self::ClipBeech
            | Self::ClipPrivet
            | Self::ClipConifer
            | Self::ClipHornbeam
            | Self::ClipLane
            | Self::ClipWild
            | Self::ClipTwig => [1, 0, 0],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Full,
    Half,
    Bare,
}

#[derive(Clone, Debug)]
pub struct Section {
    key: String,
    cards: String,
    /// A clipped section's twins closed at its ends, by key.
    capped: Option<Capped>,
    /// The levels its top ends at ([`hedgebox::LEVELS`]): at -x, at +x.
    levels: [usize; 2],
    /// Its hull's top at the middle level and a level's rise, shares of its height ([`hedgebox::top_line`]).
    top: [f64; 2],
    species: Species,
    trimmed: bool,
    state: State,
    /// A tall row's section ([`TALL`]): one volume to 5 m.
    tall: bool,
    /// Metres long, high and deep at a size of 1.
    pub length: f64,
    pub height: f64,
    /// Metres deep at a size of 1.
    pub depth: f64,
}

/// A clipped species' sections closed at a row's end ([`hedgebox::Ends`]), by key: closed at +x from each level at -x, closed
/// at both ends, and rounded off whole (a shrub).
#[derive(Clone, Debug)]
pub struct Capped {
    ends: [String; LEVELS],
    both: String,
    round: String,
}

/// What to lay: a species (`None`: by the row's hash) and trimmed or overgrown (`None`: by hash).
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub species: Option<Species>,
    pub trimmed: Option<bool>,
    /// A hand hedge's or a trim's row: no hashed gap is left in it. Theux s6647-6651 left, a trimmed hawthorn entry drew a
    /// 4 m section left out (a lane hedge's 5 %) between closed ends, its shrubs listed every 0.9 m.
    pub whole: bool,
}

/// A hedge shrub the LiDAR or an OSM way left: where it stands, how high it is drawn and whether its hedge is trimmed.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub e: f64,
    pub n: f64,
    pub height: f64,
    pub neat: bool,
    /// The hand hedge or trim it stands in (0: none): points of different ones do not chain, so a hand hedge is a row of
    /// its own beside a generated one (joined, the two took one upkeep and species between them: Theux 5.7 km).
    pub own: u32,
}

/// A hedge as a line: its vertices, the hedge's height at each and whether it is trimmed; `used` are the indices of the
/// points it replaces.
#[derive(Clone, Debug)]
pub struct Row {
    pub line: Vec<[f64; 2]>,
    pub heights: Vec<f64>,
    pub neat: bool,
    pub used: Vec<usize>,
}

/// The share of sections left out as gaps.
const GAP_SHARE: f64 = 0.025;
/// A field hedge has more gaps (gateways, dead stretches) and may fall to [`FIELD_MIN_SIZE`] of a section.
const FIELD_GAP_SHARE: f64 = 0.1;
const FIELD_MIN_SIZE: f64 = 0.5;
/// A rough row's top takes its level at each joint ([`hedgebox::LEVELS`]) from smooth noise of this many metres a step: it
/// wanders over the whole row. Each section stood at its own height (a step of up to 35 % at every joint), drawn in at both
/// ends: a chain of sacks (Theux 8.58 km). The noise reaches [`LEVEL_REACH`] levels either way: at 6 m and 1.2 the top
/// mostly held the middle level (a range of 0.12-0.2 of the height over 60 m, a ruler-straight top at Theux 8.26 km).
const LEVEL_SPAN: f64 = 4.;
const LEVEL_REACH: f64 = 1.8;
/// A section's height is the row's over this many metres either side of its middle: neighbours differ by a few centimetres.
const SIZE_SPAN: f64 = 6.;
/// A row shorter than this many times its height is a shrub, not a column of hedge ([`Ends::Round`]; Theux 8.56 km).
const SHRUB_ROW: f64 = 1.5;
/// A clipped species' sections are also made sheared ([`HedgeSet::prototype`], made when first asked for): its vertices
/// raised by this grade (metres a metre along, at a placement width of 1) times their distance along from its middle, up to
/// [`SHEARS`] steps either way. A run's sections are chained, each from where the last one ends to the ground at its own
/// end, so the bases and tops meet at every joint; level sections, each on the ground at its middle, stepped by the grade
/// times their length (0.3-0.5 m at Theux 8.58 km).
const SHEAR: f64 = 0.05;
const SHEARS: i32 = 4;
/// Where a run's chain ends this far (m) off the ground at a joint (a grade over [`SHEARS`] steps), the next section starts
/// on the ground again.
const RESTART: f64 = 0.25;

/// What an overgrown (field) row is laid as when the field hedge has photographed leaves.
const OVERGROWN: Species = Species::ClipLane;
/// A field row this high (m, its mean) or more is a hedge let grow ([`Species::ClipWild`]), with this many bare
/// crowns a metre.
pub const WILD_FROM: f64 = 1.7;
const WILD_CROWNS: f32 = 0.9;

/// Points this close (m) belong to one hedge: a row's shrubs stand a metre to the 2 m grid apart.
const LINK: f64 = 2.3;
/// A row is at least this long (m), and at most [`SIDE`] m off its line for the points it replaces.
const MIN_ROW: f64 = 6.;
/// A trimmed hedge's row is at least this long (a garden's short run stays a row, not cards).
const MIN_ROW_NEAT: f64 = 3.;
const SIDE: f64 = 2.1;
/// A leftover trimmed point this near a row's line belongs to the row; a stub is at least this long (m).
const STUB_BESIDE: f64 = 2.6;
const STUB_MIN: f64 = 2.;
/// A stub takes the species of a row this near (m).
const STUB_KIN: f64 = 8.;
/// A component is a row when this share of its points lies within [`SIDE`] m + 0.8 of its line (a blob of scrub does not).
const LINE_SHARE: f64 = 0.8;
/// The most a row's section is scaled up (its depth grows with it: 1.9 m high sections are 1.4 m deep).
const MAX_SIZE: f64 = 1.5;
/// A clipped species' tall section (m long, high and deep at size 1, the depth of a 5 m row's 2.2 m at size 1.5): a row
/// of [`TALL_ROW`] m (its mean) or more is laid in it, one volume from foot to top. Courses of the 1.6 m section stacked
/// over one another drew a wall of slabs, a seam and a dark foot band between courses and a stepped top (Chevron 4.45 km,
/// /tmp/spa26/shots-chevron-extra48/s04450.png).
const TALL: (f32, f32, f32) = (4., 3.4, 1.5);
const TALL_ROW: f64 = 2.6;
/// The least a row's section is scaled (a 2 m section drawn at 1.5 m): the LiDAR under-reads thin hedges (1.1 m at Chevron s 5300, a trimmed 1.6 m hedge in the video), and a smaller one shows the fence and verge under it.
const MIN_SIZE: f64 = 0.75;

/// Hedges found in `points`: the chains of points a [`LINK`] m apart, longest path of each (a bend follows), smoothed, kept
/// when long and thin enough. Blobs (scrub, a wood's edge) are not rows and stay points.
pub fn rows(points: &[Point]) -> Vec<Row> {
    let cell = |v: f64| (v / LINK).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in points.iter().enumerate() {
        grid.entry((cell(p.e), cell(p.n))).or_default().push(i);
    }
    let near: Vec<Vec<usize>> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut v = Vec::new();
            for x in cell(p.e) - 1..=cell(p.e) + 1 {
                for y in cell(p.n) - 1..=cell(p.n) + 1 {
                    v.extend(grid.get(&(x, y)).into_iter().flatten().copied().filter(|&j| {
                        j != i && points[j].own == p.own && (points[j].e - p.e).hypot(points[j].n - p.n) <= LINK
                    }));
                }
            }
            v
        })
        .collect();
    // Breadth-first from `from`: visit order, hops and parent.
    let removed = std::cell::RefCell::new(vec![false; points.len()]);
    let bfs = |from: usize| {
        let (mut parent, mut order) = (HashMap::from([(from, usize::MAX)]), vec![from]);
        let mut k = 0;
        while k < order.len() {
            let i = order[k];
            k += 1;
            for &j in near[i].iter().filter(|&&j| !removed.borrow()[j]) {
                if let std::collections::hash_map::Entry::Vacant(v) = parent.entry(j) {
                    v.insert(i);
                    order.push(j);
                }
            }
        }
        (order, parent)
    };
    let mut seen = vec![false; points.len()];
    let mut out = Vec::new();
    let mut pending: Vec<usize> = (0..points.len()).rev().collect();
    while let Some(start) = pending.pop() {
        if seen[start] || removed.borrow()[start] {
            continue;
        }
        let (members, _) = bfs(start);
        members.iter().for_each(|&i| seen[i] = true);
        if members.len() < 3 {
            continue;
        }
        // A trimmed village's hedges run into one another and the gardens' shrubs: a mostly trimmed component is cut
        // into rows one at a time (the row's points leave, the rest is tried again).
        let blob = members.iter().filter(|&&i| points[i].neat).count() * 2 > members.len();
        if members.len() < 5 && !blob {
            continue;
        }
        // The diameter of the chain: farthest from the start, then farthest from that (by hops).
        let far = |parent: &HashMap<usize, usize>, order: &[usize]| {
            let hops = |mut i: usize| {
                let mut n = 0;
                while parent[&i] != usize::MAX {
                    i = parent[&i];
                    n += 1;
                }
                n
            };
            *order.iter().max_by_key(|&&i| hops(i)).unwrap()
        };
        let (order, parent) = bfs(start);
        let a = far(&parent, &order);
        let (order, parent) = bfs(a);
        let b = far(&parent, &order);
        let mut path = vec![b];
        while parent[path.last().unwrap()] != usize::MAX {
            path.push(parent[path.last().unwrap()]);
        }
        let raw: Vec<[f64; 2]> = path.iter().map(|&i| [points[i].e, points[i].n]).collect();
        // Smoothed by a moving average of five, the ends kept.
        let line: Vec<[f64; 2]> = (0..raw.len())
            .map(|i| {
                let w = 2.min(i).min(raw.len() - 1 - i);
                let (lo, hi) = (i - w, i + w);
                let n = (hi - lo + 1) as f64;
                let sum = raw[lo..=hi].iter().fold([0., 0.], |s, p| [s[0] + p[0], s[1] + p[1]]);
                [sum[0] / n, sum[1] / n]
            })
            .collect();
        let length: f64 = line.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        if length < if blob { MIN_ROW_NEAT } else { MIN_ROW } {
            continue;
        }
        let off =
            |p: &Point| line.windows(2).map(|w| distance_to_segment([p.e, p.n], w[0], w[1])).fold(f64::MAX, f64::min);
        let close: Vec<usize> = members.iter().copied().filter(|&i| off(&points[i]) <= SIDE + 0.8).collect();
        if !blob && (close.len() as f64) < LINE_SHARE * members.len() as f64 {
            continue;
        }
        let used: Vec<usize> = members.iter().copied().filter(|&i| off(&points[i]) <= SIDE).collect();
        // The height at a vertex: the mean of the points within 3 m, the neighbours' along the row's smoothed again.
        let own: Vec<f64> = line
            .iter()
            .map(|v| {
                let (sum, n) = members
                    .iter()
                    .map(|&i| &points[i])
                    .filter(|p| (p.e - v[0]).hypot(p.n - v[1]) <= 3.)
                    .fold((0., 0.), |(s, n), p| (s + p.height, n + 1.));
                if n > 0. {
                    sum / n
                } else {
                    1.5
                }
            })
            .collect();
        let heights: Vec<f64> = (0..own.len())
            .map(|i| {
                let (lo, hi) = (i.saturating_sub(4), (i + 4).min(own.len() - 1));
                own[lo..=hi].iter().sum::<f64>() / (hi - lo + 1) as f64
            })
            .collect();
        let neat = members.iter().filter(|&&i| points[i].neat).count() * 2 > members.len();
        if blob && used.len() < members.len() {
            let mut gone = removed.borrow_mut();
            used.iter().for_each(|&i| gone[i] = true);
            let rest: Vec<usize> = members.iter().copied().filter(|&i| !gone[i]).collect();
            rest.iter().for_each(|&i| seen[i] = false);
            pending.extend(rest);
        }
        out.push(Row { line, heights, neat, used });
    }
    out
}

/// What [`rows`] left of the trimmed points (a row's chain under 3 points, a run under [`MIN_ROW_NEAT`], the points of a
/// garden blob off the row's line): each group of them (links up to [`LINK`]) as a short clipped stub, a line through the group's
/// long axis one metre longer than it, so no trimmed shrub is left to draw as a flat card box. Points within [`STUB_BESIDE`]
/// of a row's line are the row's own thickness and are left out.
pub fn stubs(points: &[Point], rows: &[Row]) -> Vec<Row> {
    let mut taken = vec![false; points.len()];
    rows.iter().flat_map(|r| &r.used).for_each(|&i| taken[i] = true);
    let beside = |p: &Point| {
        rows.iter().any(|r| r.line.windows(2).any(|w| distance_to_segment([p.e, p.n], w[0], w[1]) <= STUB_BESIDE))
    };
    let free: Vec<usize> = (0..points.len()).filter(|&i| points[i].neat && !taken[i] && !beside(&points[i])).collect();
    let mut seen = vec![false; points.len()];
    let mut out = Vec::new();
    for &start in &free {
        if seen[start] {
            continue;
        }
        let mut group = vec![start];
        seen[start] = true;
        let mut k = 0;
        while k < group.len() {
            let i = group[k];
            k += 1;
            for &j in &free {
                if !seen[j] && (points[j].e - points[i].e).hypot(points[j].n - points[i].n) <= LINK {
                    seen[j] = true;
                    group.push(j);
                }
            }
        }
        let n = group.len() as f64;
        let (me, mn) = group.iter().fold((0., 0.), |a, &i| (a.0 + points[i].e / n, a.1 + points[i].n / n));
        // Long axis of the group (a single point: a heading by its hash).
        let (sxx, syy, sxy) = group.iter().fold((0., 0., 0.), |a, &i| {
            let (dx, dy) = (points[i].e - me, points[i].n - mn);
            (a.0 + dx * dx, a.1 + dy * dy, a.2 + dx * dy)
        });
        let angle = if group.len() > 1 {
            0.5 * (2. * sxy).atan2(sxx - syy)
        } else {
            (hash(points[start].e, points[start].n) % 3142) as f64 / 1000.
        };
        let (dx, dy) = (angle.cos(), angle.sin());
        let reach = group.iter().map(|&i| ((points[i].e - me) * dx + (points[i].n - mn) * dy).abs()).fold(0., f64::max);
        let half = (reach + 0.5).max(STUB_MIN / 2.);
        let height = group.iter().map(|&i| points[i].height).sum::<f64>() / n;
        out.push(Row {
            line: vec![[me - dx * half, mn - dy * half], [me + dx * half, mn + dy * half]],
            heights: vec![height; 2],
            neat: true,
            used: group,
        });
    }
    out
}

/// The species a stub is laid in: its nearest row's within [`STUB_KIN`] m (the row's own, as `place_line` picks it), else an
/// untyped clipped row's by the stub's hash.
/// `field_photo` as [`HedgeSet::field_photo`].
pub fn stub_species(stub: &Row, rows: &[Row], field_photo: bool) -> Species {
    let mid = stub.line[0];
    let near = rows
        .iter()
        .filter_map(|r| {
            let d = r.line.windows(2).map(|w| distance_to_segment(mid, w[0], w[1])).fold(f64::MAX, f64::min);
            (d <= STUB_KIN).then_some((d, r))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, r)) = near {
        let spec = Spec { species: None, trimmed: Some(r.neat), whole: false };
        return HedgeSet::kind(&spec, hash(r.line[0][0], r.line[0][1]), field_photo).0;
    }
    HedgeSet::kind(&Spec { species: None, trimmed: Some(true), whole: false }, hash(mid[0], mid[1]), field_photo).0
}

/// Whether an untyped clipped row whose hash is `bits` keeps the kind it drew before [`HedgeSet::kind`] left copper beech,
/// privet and conifer to typed rows (its hornbeam share).
pub fn kept_kind(bits: u64) -> bool {
    UNTYPED_HORNBEAM.contains(&(bits % 20))
}

/// The hash shares (of 20) of an untyped clipped row that are hornbeam; the rest are the lane's thorn or hazel, cut.
const UNTYPED_HORNBEAM: std::ops::RangeInclusive<u64> = 10..=15;

fn distance_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0. { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0., 1.) } else { 0. };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

pub struct HedgeSet {
    sections: Vec<Section>,
    prototypes: HashMap<String, Prototype>,
    /// The field hedge has photographed leaves ([`LEAVES`]): overgrown rows are laid as it, not as hawthorn sections.
    field_photo: bool,
    /// The sheared twins of the clipped sections that run on ([`SHEAR`]), by key: the section's key and the steps, made when
    /// first asked for (only those laid are made).
    sheared: HashMap<String, (String, i32, std::sync::OnceLock<Prototype>)>,
    /// The clipped species' pictures ([`hedgebox::picture`], 2048 x 2560 RGBA: 21 MB), one for each species and look. A
    /// clipped section and its sheared twins hold only the picture's size on their part; [`HedgeSet::drawn`] puts it on.
    /// Each held its own copy: 135 sections and every sheared twin laid (118 on Chevron 4.5-5.0 km); the full Chevron
    /// build passed 20 GB.
    pictures: Vec<Image>,
    /// The picture (an index into `pictures`) of each clipped section, by key.
    picture_of: HashMap<String, usize>,
}

/// The key of `key`'s twin sheared by `steps` of [`SHEAR`].
fn sheared_key(key: &str, steps: i32) -> String {
    format!("{key}^{steps:+}")
}

/// `p` sheared by `steps` of [`SHEAR`]: each vertex raised by the grade times its metres along (the writer scales the unit
/// mesh by `width` along and `height` up), its normal turned with the surface.
fn shear(p: &Prototype, steps: i32) -> Prototype {
    let k = (SHEAR * f64::from(steps) * p.width / p.height) as f32;
    let mut q = p.clone();
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for part in &mut q.parts {
        for (v, n) in part.positions.iter_mut().zip(&mut part.normals) {
            v[1] += k * v[0];
            (low, high) = (low.min(v[1]), high.max(v[1]));
            let m = [n[0] - k * n[1], n[1], n[2]];
            let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt().max(1e-6);
            *n = m.map(|c| c / l);
        }
    }
    if high > low {
        (q.low, q.high) = (low, high);
    }
    q
}

/// One view of `parts` from the side (azimuth 0) over the prototype's box, `CARD` square, the empty texels the mean colour.
fn side_card(parts: &[shared::SourcePart], p: &Prototype) -> (u32, u32, Vec<u8>) {
    let samplers: Vec<_> = parts.iter().map(Sampler::new).collect();
    let pairs: Vec<_> = parts.iter().zip(&samplers).collect();
    let size = CARD * SUPERSAMPLE;
    let (mut big, depth) = shared::render_depth(&pairs, 0., (p.radius, p.low, p.high), 1., size);
    shared::relief(&mut big, &depth, size, p.radius);
    let mut rgba = vec![0u8; (CARD * CARD * 4) as usize];
    let (mut sum, mut covered) = ([0u64; 3], 0u64);
    for y in 0..CARD {
        for x in 0..CARD {
            let (mut rgb, mut count) = ([0u32; 3], 0u32);
            for (dy, dx) in (0..SUPERSAMPLE).flat_map(|dy| (0..SUPERSAMPLE).map(move |dx| (dy, dx))) {
                let t = big[((y * SUPERSAMPLE + dy) * size + x * SUPERSAMPLE + dx) as usize];
                if t[3] != 0 {
                    count += 1;
                    (0..3).for_each(|k| rgb[k] += u32::from(t[k]));
                }
            }
            if count > 0 {
                let at = ((y * CARD + x) * 4) as usize;
                (0..3).for_each(|k| {
                    rgba[at + k] = (rgb[k] / count) as u8;
                    sum[k] += u64::from(rgba[at + k]);
                });
                rgba[at + 3] = (count * 255 / (SUPERSAMPLE * SUPERSAMPLE)) as u8;
                covered += 1;
            }
        }
    }
    let mean = sum.map(|s| (s / covered.max(1)) as u8);
    for t in rgba.chunks_exact_mut(4).filter(|t| t[3] == 0) {
        t[..3].copy_from_slice(&mean);
    }
    (CARD, CARD, rgba)
}

impl HedgeSet {
    fn empty(field_photo: bool) -> Self {
        Self {
            sections: Vec::new(),
            prototypes: HashMap::new(),
            field_photo,
            sheared: HashMap::new(),
            pictures: Vec::new(),
            picture_of: HashMap::new(),
        }
    }

    /// Loads every section in `dir/hedges.json`.
    pub fn load(dir: &Path, log: &dyn Fn(&str)) -> Result<Self, String> {
        let path = dir.join("hedges.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut set = Self::empty(false);
        // One model's prototypes and section; the models are independent, so they are made in parallel (in list order).
        type Model = Option<(String, Prototype, String, Prototype, Section)>;
        let one = |m: &serde_json::Value| -> Result<Model, String> {
            let text = |k: &str| m[k].as_str().ok_or_else(|| format!("hedges.json: model without {k}"));
            let num = |k: &str| m[k].as_f64().ok_or_else(|| format!("hedges.json: model without {k}"));
            let name = text("model")?;
            let Some(species) = Species::parse(text("species")?) else { return Ok(None) };
            // The two prototypes are a function of the model's files and its entry: kept on disk by those.
            let inputs = format!("{m} {}", crate::memo::dir_key(&dir.join(name)));
            let bytes = crate::memo::bytes(
                "hedge",
                &[inputs.as_bytes()],
                &[
                    include_str!("hedgeset.rs"),
                    include_str!("treeset.rs"),
                    include_str!("treemodel.rs"),
                    include_str!("../../rbr-btb-writer/src/gltf.rs"),
                    include_str!("crown.rs"),
                    include_str!("../../rbr-btb-writer/src/trees.rs"),
                    include_str!("../../rbr-btb-writer/src/textures.rs"),
                ],
                || {
                    let gltf = Gltf::open(&dir.join(name).join(format!("{name}_1k.gltf")))?;
                    let (parts, width, height) = treeset::source_parts(&gltf, &format!("{name}_LOD0"), false)?;
                    let mut p = shared::prototype_styled(&parts, width, height, 1., false, treeset::CARD_STYLE)
                        .ok_or_else(|| format!("{name}: no extent"))?;
                    p.atlas = side_card(&parts, &p);
                    let grade = species.grade();
                    let trimmed = text("maintenance")? == "trimmed";
                    let level = |p| {
                        if trimmed || species == Species::Privet {
                            treeset::flattened(p, TRIMMED_CONTRAST)
                        } else {
                            p
                        }
                    };
                    let cards = level(treeset::graded(p.clone(), grade));
                    p.parts = treemodel::reduce_with(&parts, width, height, MESH);
                    let p = level(treeset::graded(p, grade));
                    let (cards, p) = (treemodel::prototype_to_bytes(&cards), treemodel::prototype_to_bytes(&p));
                    let mut out = (cards.len() as u64).to_le_bytes().to_vec();
                    out.extend(cards);
                    out.extend(p);
                    Ok(out)
                },
            )?;
            let split = || -> Option<(Prototype, Prototype)> {
                let n = u64::from_le_bytes(bytes.get(..8)?.try_into().ok()?) as usize;
                let cards = treemodel::prototype_from_bytes(bytes.get(8..8 + n)?)?;
                Some((cards, treemodel::prototype_from_bytes(bytes.get(8 + n..)?)?))
            };
            let (cards, p) = split().ok_or_else(|| format!("{name}: damaged memo"))?;
            let trimmed = text("maintenance")? == "trimmed";
            let state = match text("state")? {
                "full" => State::Full,
                "half" => State::Half,
                _ => State::Bare,
            };
            let key = format!("{name}/{name}_LOD0");
            let twin = format!("{key}~cards");
            let section = Section {
                capped: None,
                levels: [1, 1],
                top: [1., 0.],
                key: key.clone(),
                cards: twin.clone(),
                species,
                trimmed,
                state,
                tall: false,
                length: num("length_m")?,
                height: num("height_m")?,
                depth: num("depth_m").unwrap_or(1.4),
            };
            Ok(Some((twin, cards, key, p, section)))
        };
        let models = json.as_array().ok_or("hedges.json: not a list")?;
        let made: Vec<_> = {
            use rayon::prelude::*;
            models.par_iter().map(one).collect()
        };
        log(&format!("hedges: {} models made or read", models.len()));
        for made in made {
            if let Some((twin, cards, key, p, section)) = made? {
                set.prototypes.insert(twin, cards);
                set.prototypes.insert(key, p);
                set.sections.push(section);
            }
        }
        let leaves = load_leaves(&dir.join(LEAVES))?;
        if !leaves.is_empty() {
            log(&format!("hedges: photographed leaves for {} species", leaves.len()));
        }
        set.field_photo = leaves.contains_key("field");
        set.add_clipped(&leaves);
        set.add_shears();
        log(&format!("hedges: {} sections from {}", set.sections.len(), dir.display()));
        Ok(set)
    }

    /// The clipped box sections of every village species ([`crate::hedgebox`]), 4 m long, 1.6 m high, 0.8 m deep at size 1,
    /// and each species' [`TALL`] one. The lane hedge's are rough (flailed) and cut too: a hand hedge of hawthorn,
    /// blackthorn or hazel said `trimmed` is the lane's picture on a clipped section, flat-sided and flat-topped.
    fn add_clipped(&mut self, leaves: &HashMap<String, (crate::hedgeleaf::Leaves, String)>) {
        use crate::hedgeleaf::{self, Hedge};
        let (length, height, depth) = (4f32, 1.6f32, 0.8f32);
        // (species, name, look, the picture's leaves and seed (the wild field hedge wears the field's picture), crowns a metre)
        type Entry<'a> = (Species, &'a str, Hedge, (&'a str, usize), f32);
        let species: [Entry; 7] = [
            (Species::ClipBeech, "beech", hedgeleaf::BEECH, ("beech", 0), 0.),
            (Species::ClipPrivet, "privet", hedgeleaf::PRIVET, ("privet", 1), 0.),
            (Species::ClipConifer, "conifer", hedgeleaf::CONIFER, ("conifer", 2), 0.),
            (Species::ClipHornbeam, "hornbeam", hedgeleaf::HORNBEAM, ("hornbeam", 3), 0.),
            (Species::ClipLane, "field", hedgeleaf::LANE, ("field", 4), 0.),
            (Species::ClipWild, "fieldwild", hedgeleaf::LANE, ("field", 4), WILD_CROWNS),
            (Species::ClipTwig, "twig", hedgeleaf::TWIG, ("field", 5), 0.),
        ];
        // Each species' picture and each variant's sections are independent: made in parallel, inserted in order.
        use rayon::prelude::*;
        // A rough species' picture keeps more of its leaves' light and dark than its cut twin's ([`hedgebox::ROUGH_LIGHT_KEEP`]).
        let mut pictures: Vec<[std::sync::OnceLock<Vec<[u8; 4]>>; 2]> =
            species.iter().map(|_| [std::sync::OnceLock::new(), std::sync::OnceLock::new()]).collect();
        // (species, tall, cut): every species' sections and its tall ones; the lane hedge's cut twins too. The low twiggy
        // hedge (at most 1.5 m) has no tall ones.
        let rough = |n: usize| matches!(species[n].0, Species::ClipLane | Species::ClipWild | Species::ClipTwig);
        let jobs: Vec<(usize, bool, bool)> = (0..species.len())
            .flat_map(|n| {
                let cuts: &[bool] = if species[n].0 == Species::ClipLane { &[false, true] } else { &[false] };
                let talls: &[bool] = if species[n].0 == Species::ClipTwig { &[false] } else { &[false, true] };
                cuts.iter().flat_map(move |&cut| talls.iter().map(move |&tall| (n, tall, cut)))
            })
            .collect();
        type Made = (Vec<(String, Prototype)>, Vec<Section>);
        let made: Vec<Made> = jobs
            .par_iter()
            .map(|&(n, tall, cut)| -> Made {
                let (kind, name, look, (photo_of, seed), crowns) = &species[n];
                let dims = if tall { TALL } else { (length, height, depth) };
                let form = if cut { (0., 0.) } else { (look.shag, *crowns) };
                let name = format!("{name}{}{}", if tall { "tall" } else { "" }, if cut { "cut" } else { "" });
                let light = if rough(n) && !cut { hedgebox::ROUGH_LIGHT_KEEP } else { hedgebox::LIGHT_KEEP };
                // A species' picture and sections are a function of the code below and of the hedge modules: kept on disk by them.
                let sources = [
                    include_str!("hedgeset.rs"),
                    include_str!("hedgebox.rs"),
                    include_str!("hedgeleaf.rs"),
                    include_str!("../../rbr-btb-writer/src/trees.rs"),
                    include_str!("../../rbr-btb-writer/src/textures.rs"),
                ];
                let photo = leaves.get(*photo_of).map_or("", |(_, key)| key.as_str());
                let pic = pictures[n][usize::from(cut)].get_or_init(|| {
                    let make = || crate::hedgebox::picture(look, *seed, leaves.get(*photo_of).map(|(l, _)| l), light);
                    let inputs = format!("{n} {cut} {photo} {light}");
                    crate::memo::bytes("hedge-picture", &[inputs.as_bytes()], &sources, || {
                        Ok(make().into_iter().flatten().collect())
                    })
                    .ok()
                    .filter(|bytes| bytes.len() == hedgebox::PICTURE.0 * hedgebox::PICTURE.1 * 4)
                    .map(|bytes| bytes.chunks_exact(4).map(|t| [t[0], t[1], t[2], t[3]]).collect())
                    .unwrap_or_else(make)
                });
                let make = || make_clip(pic, n, &name, dims, form);
                let inputs = format!("{n} {name} {dims:?} {form:?} {photo} {light}");
                let clip =
                    crate::memo::bytes("hedge-clip", &[inputs.as_bytes()], &sources, || Ok(clip_to_bytes(&make())))
                        .ok()
                        .and_then(|bytes| clip_from_bytes(&bytes))
                        .unwrap_or_else(make);
                let (protos, keys) = clip;
                (protos, clip_sections(keys, &name, (*kind, cut || !rough(n), tall), dims, form.0))
            })
            .collect();
        // One picture for each species and look, shared by its sections (the tall ones too).
        let mut index = HashMap::new();
        for (&(n, _, cut), (protos, sections)) in jobs.iter().zip(made) {
            let i = *index.entry((n, cut)).or_insert_with(|| {
                let pic = pictures[n][usize::from(cut)].take().expect("made with its sections");
                let (w, h) = (hedgebox::PICTURE.0 as u32, hedgebox::PICTURE.1 as u32);
                self.pictures.push((w, h, pic.into_iter().flatten().collect()));
                self.pictures.len() - 1
            });
            for (key, _) in protos.iter().filter(|(_, p)| !p.parts.is_empty()) {
                self.picture_of.insert(key.clone(), i);
            }
            self.prototypes.extend(protos);
            self.sections.extend(sections);
        }
    }

    /// The sheared twins' keys of every clipped section that runs on (plain or closed at one end; a row of one is not
    /// chained).
    fn add_shears(&mut self) {
        let keys = self
            .sections
            .iter()
            .filter_map(|s| Some((s, s.capped.as_ref()?)))
            .flat_map(|(s, c)| std::iter::once(s.key.clone()).chain(c.ends.iter().cloned()));
        let keys: Vec<String> = keys.collect();
        for key in keys {
            for steps in (-SHEARS..=SHEARS).filter(|&k| k != 0) {
                self.sheared.insert(sheared_key(&key, steps), (key.clone(), steps, std::sync::OnceLock::new()));
            }
        }
    }

    /// A prototype by key, a sheared twin made when first asked for. A clipped section's part holds its picture's size
    /// only ([`HedgeSet::drawn`] puts the picture on).
    pub fn prototype(&self, key: &str) -> Option<&Prototype> {
        self.prototypes.get(key).or_else(|| {
            let (base, steps, made) = self.sheared.get(key)?;
            let base = self.prototypes.get(base)?;
            Some(made.get_or_init(|| shear(base, *steps)))
        })
    }

    /// A prototype by key as it is drawn: [`HedgeSet::prototype`] with its species' picture on a clipped section's (or its
    /// sheared twin's) part, a copy the writer encodes and drops.
    pub fn drawn(&self, key: &str) -> Option<Prototype> {
        let mut p = self.prototype(key)?.clone();
        let base = self.sheared.get(key).map_or(key, |(base, ..)| base.as_str());
        if let Some(&i) = self.picture_of.get(base) {
            p.parts.iter_mut().for_each(|part| part.texture = self.pictures[i].clone());
        }
        Some(p)
    }

    /// The sheared twins made (laid) and the possible ones, and the shared pictures.
    pub fn shared(&self) -> (usize, usize, usize) {
        let made = self.sheared.values().filter(|(.., made)| made.get().is_some()).count();
        (made, self.sheared.len(), self.pictures.len())
    }

    pub fn len(&self) -> usize {
        self.sections.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    /// Whether the field hedge has photographed leaves ([`LEAVES`]), so overgrown rows are laid as it.
    pub fn field_photo(&self) -> bool {
        self.field_photo
    }

    /// The row's species and upkeep for `spec`, by the hash of its first point: trimmed rows hornbeam or the lane's cut
    /// hedge, overgrown ones the field hedge when it has photographed leaves, else hawthorn sections (a row is one
    /// species, its sections differ in state).
    fn kind(spec: &Spec, bits: u64, field_photo: bool) -> (Species, bool) {
        let trimmed = spec.trimmed.unwrap_or((bits >> 8).is_multiple_of(3));
        // Hazel, beech and blackthorn sections are loaded but not chosen: their generated leaf (0.3-0.4 m cards, yellow or
        // copper) was never seen to hold up beside the road; only the hawthorn and privet leaf was checked.
        let species = spec.species.unwrap_or(match (trimmed, bits % 20) {
            // An untyped clipped row is one of the lane's common kinds: hornbeam, or thorn or hazel cut (the lane
            // picture). Copper beech, privet and conifer only where an entry names them: by the hash an untyped 5 m row
            // drew as a copper beech wall where the video has hazel (Chevron 4.4 km).
            (true, b) if UNTYPED_HORNBEAM.contains(&b) => Species::ClipHornbeam,
            (true, _) => Species::ClipLane,
            // The field hedges: the clipped mesh with photographed leaf, rougher (the generated hawthorn sections' leaves
            // drew three times too big beside the road).
            (false, _) if field_photo => OVERGROWN,
            (false, _) => Species::Hawthorn,
        });
        (species, trimmed)
    }

    /// A section of `species` and `trimmed`, `tall` where the species has one, at a place whose hash is `bits`: a state by
    /// the species' shares (a run shares one state by its `cell_bits`, mostly), then a length, then one from `levels.0` to
    /// `levels.1` (laid turned round when it is the true: a fall is a rise turned round), not `last` (the one laid before)
    /// where another fits.
    #[allow(clippy::too_many_arguments)]
    fn pick(
        &self,
        (species, trimmed): (Species, bool),
        tall: bool,
        bits: u64,
        cell_bits: u64,
        length: f64,
        levels: [usize; 2],
        last: Option<(&str, bool)>,
    ) -> Option<(&Section, bool)> {
        let of = |species, trimmed: Option<bool>| -> Vec<&Section> {
            self.sections.iter().filter(|s| s.species == species && trimmed.is_none_or(|t| s.trimmed == t)).collect()
        };
        let mut pool = of(species, Some(trimmed));
        if pool.is_empty() {
            pool = of(species, None);
        }
        if pool.iter().any(|s| s.tall == tall) {
            pool.retain(|s| s.tall == tall);
        }
        if pool.is_empty() {
            return None;
        }
        let shares = species.states();
        let total: u32 = shares.iter().sum();
        let own = if (bits >> 20) & 0xFF < 160 { cell_bits } else { bits };
        let mut pick = ((own >> 28) % u64::from(total)) as u32;
        let state = [State::Full, State::Half, State::Bare]
            .into_iter()
            .zip(shares)
            .find(|(_, w)| {
                let hit = pick < *w;
                pick = pick.saturating_sub(*w);
                hit
            })
            .map_or(State::Full, |x| x.0);
        let states = |s: State| -> Vec<&&Section> { pool.iter().filter(|x| x.state == s).collect() };
        let chosen = [state, State::Full, State::Half, State::Bare].into_iter().map(states).find(|v| !v.is_empty())?;
        // The length nearest the wanted one.
        let best = chosen.iter().map(|s| (s.length - length).abs()).fold(f64::MAX, f64::min);
        let near: Vec<&Section> =
            chosen.iter().filter(|s| (s.length - length).abs() <= best + 1e-9).map(|s| **s).collect();
        // Those that run between the levels, either way round; any where none does (the generated sections).
        let mut fits: Vec<(&Section, bool)> = near
            .iter()
            .flat_map(|&s| [(s, false), (s, true)])
            .filter(|&(s, turned)| !turned || s.capped.is_some())
            .filter(|&(s, turned)| if turned { s.levels == [levels[1], levels[0]] } else { s.levels == levels })
            .collect();
        if fits.is_empty() {
            fits = near.iter().map(|&s| (s, false)).collect();
        }
        if fits.len() > 1 {
            fits.retain(|&(s, turned)| last != Some((s.key.as_str(), turned)));
        }
        Some(fits[((bits >> 36) % fits.len() as u64) as usize])
    }

    /// Sections laid end to end along `line` (stage-frame `e, n` metres), each stretched to its stretch of the line and
    /// scaled to the hedge's height there (`heights` at the vertices, a section no deeper than [`MAX_SIZE`] times its own),
    /// on `ground`; `near(position)` says near model or card. The sections at a row's ends and beside a gap are closed;
    /// a row shorter than [`SHRUB_ROW`] times its height is one rounded section. A line shorter than a metre gives none.
    pub fn place_line<'a>(
        &'a self,
        line: &[[f64; 2]],
        heights: &[f64],
        spec: &Spec,
        ground: &dyn Fn(f64, f64) -> Option<f64>,
        near: &dyn Fn([f64; 3]) -> bool,
    ) -> Vec<Placed<'a>> {
        let mut out = Vec::new();
        let Some(first) = line.first() else { return out };
        let cell_bits = hash((first[0] / 60.).floor() * 60., (first[1] / 60.).floor() * 60.);
        let bits = hash(first[0], first[1]);
        let at = |s: f64| -> ([f64; 2], f64) {
            let mut left = s;
            for w in line.windows(2) {
                let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
                if left <= len || std::ptr::eq(w, &line[line.len() - 2..]) {
                    let f = if len > 0. { left / len } else { 0. };
                    return (
                        [w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f],
                        (w[1][1] - w[0][1]).atan2(w[1][0] - w[0][0]),
                    );
                }
                left -= len;
            }
            (*first, 0.)
        };
        let kind = Self::kind(spec, bits, self.field_photo);
        // A field row as high as a hedge let grow wears the bare crowns.
        let mean = heights.iter().sum::<f64>() / heights.len().max(1) as f64;
        let kind = if spec.species.is_none() && kind.0 == Species::ClipLane && mean >= WILD_FROM {
            (Species::ClipWild, kind.1)
        } else {
            kind
        };
        // A tall row is laid in the species' tall section, one volume from foot to top.
        let tall = mean >= TALL_ROW;
        let total: f64 = line.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        let height_at = |s: f64| -> f64 {
            let mut left = s.clamp(0., total);
            for (k, w) in line.windows(2).enumerate() {
                let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
                if left <= len {
                    let f = if len > 0. { left / len } else { 0. };
                    return heights[k] + (heights[k + 1] - heights[k]) * f;
                }
                left -= len;
            }
            heights[heights.len() - 1]
        };
        // The row's height about `s`, so neighbours meet at nearly one height.
        let smooth = |s: f64| (-2..=2).map(|k| height_at(s + SIZE_SPAN * f64::from(k) / 2.)).sum::<f64>() / 5.;
        // Where each section lies, how big and on what ground (`None`: a gap).
        struct Slot<'s> {
            s: f64,
            step: f64,
            section: &'s Section,
            centre: [f64; 2],
            heading: f64,
            /// Its base at its start and its end (m): a chained section's runs straight between them.
            ends: [f64; 2],
            /// Its shear's steps ([`SHEAR`]), rising along the heading.
            shear: i32,
            size: f64,
        }
        let pick_bits = |index: u64| bits.rotate_left((index % 61) as u32) ^ index;
        let mut slots: Vec<Option<Slot>> = Vec::new();
        // The row in equal steps of about a section's length: a placement's width stretches its depth too, so a longer
        // last step drew the row's end half as deep again (a drum, Chevron 4.95 km).
        let Some((first_section, _)) = self.pick(kind, tall, pick_bits(0), cell_bits, 5., [1, 1], None) else {
            return out;
        };
        let count = (total / first_section.length).round().max(1.);
        let step = total / count;
        let mut s = 0.;
        // Where the last section's base ends, while the run goes on.
        let mut chain: Option<f64> = None;
        while total >= 1. && slots.len() < count as usize {
            let index = slots.len() as u64;
            let remaining = total - s;
            let Some((section, _)) = self.pick(kind, tall, pick_bits(index), cell_bits, step, [1, 1], None) else {
                break;
            };
            let (centre, heading) = at(s + step / 2.);
            // An occasional gap (a gateway, a dead stretch): a section left out, never at either end of the row.
            let field = matches!(section.species, Species::ClipLane | Species::ClipWild | Species::ClipTwig);
            // A flailed hedge is kept: fewer gaps than one let grow or cut low by a field.
            let kept = section.species == Species::ClipLane;
            let gap_share = match (field, kept) {
                (true, true) => GAP_SHARE * 2.,
                (true, false) => FIELD_GAP_SHARE,
                _ => GAP_SHARE,
            };
            let gap =
                !spec.whole && s > 0. && remaining > step * 1.5 && crate::wear::hash(bits, 7000 + index) < gap_share;
            let slot = ground(centre[0], centre[1]).filter(|_| !gap).map(|z| {
                // The row's height here: a clipped row is cut to its said height, a rough one wanders by its levels.
                let size = (smooth(s + step / 2.) / section.height)
                    .clamp(if field { FIELD_MIN_SIZE } else { MIN_SIZE }, MAX_SIZE);
                // On a bank the box stands on the lower of its two faces' feet: on the centre's ground its downhill face
                // floated over the slope (a grey slab on the cutting at s 9637).
                let half = section.depth * size / 2.;
                let foot = |along: f64| {
                    let (c, h) = at(along.clamp(0., total));
                    let z = ground(c[0], c[1])?;
                    Some(
                        [-half, half]
                            .into_iter()
                            .filter_map(|k| ground(c[0] - h.sin() * k, c[1] + h.cos() * k))
                            .fold(z, f64::min),
                    )
                };
                let middle = foot(s + step / 2.).unwrap_or(z);
                if section.capped.is_none() {
                    return Slot { s, step, section, centre, heading, ends: [middle; 2], shear: 0, size };
                }
                // A clipped section runs on from where the last one ends (on the ground again past [`RESTART`]), sheared
                // toward the ground at its own end.
                let start = match (chain, foot(s)) {
                    (Some(e), Some(g)) if (e - g).abs() <= RESTART => e,
                    (_, Some(g)) => g,
                    (Some(e), None) => e,
                    (None, None) => middle,
                };
                let width = step / ((1. - 2. * f64::from(hedgebox::TIP)) * section.length * size);
                let want = (foot(s + step).unwrap_or(start) - start) / step;
                let shear = (want * width / SHEAR).round().clamp(-f64::from(SHEARS), f64::from(SHEARS)) as i32;
                let end = start + SHEAR * f64::from(shear) / width * step;
                Slot { s, step, section, centre, heading, ends: [start, end], shear, size }
            });
            chain = slot.as_ref().filter(|x| x.section.capped.is_some()).map(|x| x.ends[1]);
            slots.push(slot);
            s += step;
        }
        // Each section's top level at its two ends ([`hedgebox::LEVELS`]): at a joint the neighbours' tops meet (the pair of
        // levels whose tops meet best, nearest the row's top there among those: their own tops' mean and the wander, smooth
        // noise of up to a level either way). A clipped row's sections have one level; a closed end takes the other end's.
        // Metres a unit of a section's mesh at a size of 1, as drawn (its tufts and crowns are inside its height).
        let drawn = |section: &Section| self.prototypes.get(&section.key).map_or(section.height, |p| p.height);
        let mut levels: Vec<[Option<usize>; 2]> = vec![[None; 2]; slots.len()];
        for i in 1..slots.len() {
            let (Some(a), Some(b)) = (&slots[i - 1], &slots[i]) else { continue };
            // A section's top at level `l` over its base at its end `e` (0 the start).
            let top = |x: &Slot, e: usize, l: usize| {
                x.ends[e] + x.size * drawn(x.section) * (x.section.top[0] + (l as f64 - 1.) * x.section.top[1])
            };
            let rise =
                0.5 * (a.size * drawn(a.section) * a.section.top[1] + b.size * drawn(b.section) * b.section.top[1]);
            let wander = (crate::wear::noise(bits ^ 0x1e7e1, b.s / LEVEL_SPAN) * 2. - 1.) * LEVEL_REACH * rise;
            let target = 0.5 * (top(a, 1, 1) + top(b, 0, 1)) + wander;
            let cost = |&(p, q): &(usize, usize)| {
                let (ta, tb) = (top(a, 1, p), top(b, 0, q));
                (ta - tb).abs() + 0.25 * (0.5 * (ta + tb) - target).abs()
            };
            let (first, second) = if a.section.top[1] <= 0. || b.section.top[1] <= 0. {
                (1, 1)
            } else {
                (0..LEVELS)
                    .flat_map(|p| (0..LEVELS).map(move |q| (p, q)))
                    .min_by(|x, y| cost(x).total_cmp(&cost(y)))
                    .unwrap_or((1, 1))
            };
            levels[i - 1][1] = Some(first);
            levels[i][0] = Some(second);
        }
        // Each laid section, its heading's angle, its levels, whether a gap (or the row's start) lies before it, its shear's
        // steps and its base's ends.
        struct Laid<'a> {
            placed: Placed<'a>,
            section: &'a Section,
            angle: f64,
            levels: [usize; 2],
            broken: bool,
            shear: i32,
            ends: [f64; 2],
        }
        let mut laid: Vec<Laid<'a>> = Vec::new();
        for (i, slot) in slots.iter().enumerate() {
            let Some(&Slot { step, section, centre, heading, ends, shear, size, .. }) = slot.as_ref() else { continue };
            let [a, b] = levels[i];
            let levels = [a.or(b).unwrap_or(1), b.or(a).unwrap_or(1)];
            let broken = i == 0 || slots[i - 1].is_none();
            let last = laid.last().filter(|_| !broken).map(|l| (l.placed.model, l.placed.angle != l.angle));
            let Some((section, turned)) =
                self.pick(kind, tall, pick_bits(i as u64), cell_bits, section.length, levels, last)
            else {
                continue;
            };
            let position = [centre[0], centre[1], 0.5 * (ends[0] + ends[1])];
            let model = if near(position) { &section.key } else { &section.cards };
            // The section's core spans the step; its open ends' tips reach into the neighbours.
            let width = step / ((1. - 2. * f64::from(hedgebox::TIP)) * section.length * size);
            let angle = -heading + if turned { std::f64::consts::PI } else { 0. };
            let placed = Placed { model, position, size, width, angle };
            laid.push(Laid { placed, section, angle: -heading, levels, broken, shear, ends });
        }
        // Each run's ends closed: the first turned round (its closed end back), the last as laid; a run of one closed at
        // both ends (standing level on the lower of its ends), or rounded off whole when the row is shorter than a shrub is
        // high.
        let starts: Vec<usize> =
            (0..laid.len()).filter(|&i| laid[i].broken).chain(std::iter::once(laid.len())).collect();
        for w in starts.windows(2) {
            let (a, b) = (w[0], w[1] - 1);
            let close = |l: &mut Laid<'a>, model: fn(&'a Capped, usize) -> &'a str, level, turn: bool| {
                if let Some(c) = l.section.capped.as_ref().filter(|_| l.placed.model == l.section.key) {
                    l.placed.model = model(c, level);
                    l.placed.angle = l.angle + if turn { std::f64::consts::PI } else { 0. };
                }
            };
            if a == b {
                let short = total < SHRUB_ROW * mean;
                close(&mut laid[a], if short { |c, _| c.round.as_str() } else { |c, _| c.both.as_str() }, 0, false);
                laid[a].shear = 0;
                laid[a].placed.position[2] = laid[a].ends[0].min(laid[a].ends[1]);
            } else {
                let (after, before) = (laid[a].levels[1], laid[b].levels[0]);
                close(&mut laid[a], |c, l| c.ends[l].as_str(), after, true);
                close(&mut laid[b], |c, l| c.ends[l].as_str(), before, false);
            }
        }
        // A sheared section is its sheared twin, the other way round when it is laid turned round.
        for l in &mut laid {
            let turned = l.placed.angle != l.angle;
            let steps = if turned { -l.shear } else { l.shear };
            if let Some((key, _)) =
                self.sheared.get_key_value(&sheared_key(l.placed.model, steps)).filter(|_| steps != 0)
            {
                l.placed.model = key;
            }
        }
        out.extend(laid.into_iter().map(|l| l.placed));
        out
    }
}

/// The clipped species' photographed leaves, a file beside `hedges.json`: `{"beech": {"own": 0.8, "sets": ["DIR", ...]}, ...}`,
/// each `DIR` an ambientCG `LeafSetNNN` folder (relative to the file, or `~/`). Species it leaves out keep the drawn leaf.
pub const LEAVES: &str = "leaves.json";

/// The species' leaves of the [`LEAVES`] file `path` with the memo key of each (its entry and the scans' bytes); none when
/// the file is missing.
pub fn load_leaves(path: &Path) -> Result<HashMap<String, (crate::hedgeleaf::Leaves, String)>, String> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(HashMap::new()) };
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new("."));
    let mut out = HashMap::new();
    for (species, entry) in json.as_object().ok_or_else(|| format!("{}: not an object", path.display()))? {
        let own = entry["own"].as_f64().unwrap_or(0.) as f32;
        let sets: Vec<std::path::PathBuf> = entry["sets"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).map(|s| expand(base, s)).collect())
            .unwrap_or_default();
        let mut key = format!("{entry}");
        for dir in &sets {
            let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            for suffix in ["Color", "Opacity"] {
                key.push(' ');
                key.push_str(&crate::memo::file_key(&dir.join(format!("{name}_2K-PNG_{suffix}.png"))));
            }
        }
        let leaves =
            crate::hedgeleaf::Leaves::load(&sets, own).map_err(|e| format!("{}: {species}: {e}", path.display()))?;
        out.insert(species.clone(), (leaves, key));
    }
    Ok(out)
}

fn expand(base: &Path, s: &str) -> std::path::PathBuf {
    match s.strip_prefix("~/") {
        Some(rest) => std::env::var_os("HOME").map_or_else(|| base.join(s), |h| Path::new(&h).join(rest)),
        None => base.join(s),
    }
}

/// The prototypes (key and prototype, the far twin included) and the section keys of one clipped hedge species: its plain
/// sections ([`plain_levels`]), then those closed at +x from each level, at both ends, and rounded off whole.
type Clip = (Vec<(String, Prototype)>, Vec<String>);

/// The sections of a clipped species' `keys` ([`make_clip`]'s, in its order) of the `species`, trimmed and tall as said,
/// `dims` at size 1, as rough as `shag`.
fn clip_sections(
    mut keys: Vec<String>,
    name: &str,
    (species, trimmed, tall): (Species, bool, bool),
    dims: (f32, f32, f32),
    shag: f32,
) -> Vec<Section> {
    let plain = plain_levels(shag > 0.);
    let closed = keys.split_off(plain.len().min(keys.len()));
    let capped = (closed.len() == LEVELS + 2).then(|| Capped {
        ends: std::array::from_fn(|l| closed[l].clone()),
        both: closed[LEVELS].clone(),
        round: closed[LEVELS + 1].clone(),
    });
    keys.into_iter()
        .zip(plain)
        .map(|(key, levels)| Section {
            key,
            cards: format!("clip_{name}/clip_{name}_LOD0~cards"),
            capped: capped.clone(),
            levels,
            top: hedgebox::top_line(shag, dims.1).map(f64::from),
            species,
            trimmed,
            state: State::Full,
            tall,
            length: f64::from(dims.0),
            height: f64::from(dims.1),
            depth: f64::from(dims.2),
        })
        .collect()
}

/// A set of clipped species' real sections on a plain picture: each (species, as rough as `shag`, the tall ones or not).
#[cfg(test)]
pub(crate) fn plain_set(kinds: &[(Species, f32, bool)]) -> HedgeSet {
    let pic = vec![[40u8, 50, 30, 255]; hedgebox::PICTURE.0 * hedgebox::PICTURE.1];
    let mut set = HedgeSet::empty(true);
    for (i, &(species, shag, tall)) in kinds.iter().enumerate() {
        let dims = if tall { TALL } else { (4., 1.6, 0.8) };
        let name = format!("t{i}");
        let (protos, keys) = make_clip(&pic, 4, &name, dims, (shag, 0.));
        set.sections.extend(clip_sections(keys, &name, (species, shag <= 0., tall), dims, shag));
        for (key, _) in protos.iter().filter(|(_, p)| !p.parts.is_empty()) {
            set.picture_of.insert(key.clone(), 0);
        }
        set.prototypes.extend(protos);
    }
    let size = (hedgebox::PICTURE.0 as u32, hedgebox::PICTURE.1 as u32);
    set.pictures.push((size.0, size.1, pic.into_iter().flatten().collect()));
    set.add_shears();
    set
}

/// The levels of a species' plain sections, in order: a rough species' held at each level (three at the middle one, which
/// the noise gives most) and one of each rise (laid turned round for the fall), so no run repeats one section; a clipped
/// one's three at its one level.
fn plain_levels(rough: bool) -> Vec<[usize; 2]> {
    if rough {
        vec![[0, 0], [0, 0], [1, 1], [1, 1], [1, 1], [2, 2], [2, 2], [0, 1], [1, 2], [0, 2]]
    } else {
        vec![[1, 1]; 3]
    }
}

fn make_clip(
    pic: &[[u8; 4]],
    n: usize,
    name: &str,
    (length, height, depth): (f32, f32, f32),
    (shag, crowns): (f32, f32),
) -> Clip {
    let rough = shag > 0.;
    let mut protos = Vec::new();
    let mut keys = Vec::new();
    // (suffix, ends, levels): the plain ones, then the closed ones (a clipped species' closed ends are one, at its level).
    let mut forms: Vec<(String, Ends, [usize; 2])> =
        plain_levels(rough).into_iter().enumerate().map(|(i, l)| (format!("v{i}"), Ends::Open, l)).collect();
    forms.extend((0..LEVELS).map(|l| {
        let l = if rough { l } else { 1 };
        (format!("_end{l}"), Ends::Last, [l, l])
    }));
    forms.push(("_both".into(), Ends::Both, [1, 1]));
    forms.push(("_round".into(), Ends::Round, [1, 1]));
    // The first plain section's top (unit mesh) sets the scale up of all: each its own (its tufts' and crowns' reach) drew
    // neighbours at heights a level apart.
    let mut unit_top: Option<f32> = None;
    for (i, (suffix, ends, levels)) in forms.into_iter().enumerate() {
        let key = format!("clip_{name}{suffix}/clip_{name}{suffix}_LOD0");
        if protos.iter().any(|(k, _)| *k == key) {
            keys.push(key);
            continue;
        }
        let part = hedgebox::part(pic, n * 32 + i, length, height, depth, ends, levels, shag, crowns);
        // The writer scales the unit mesh to `width` over its widest span and `height` over its whole height: a unit along
        // is half the length, a unit up the height over the first section's top (as it was before the skirt below the
        // base, [`hedgebox::SKIRT`]).
        let span = |k: usize| {
            let (lo, hi) = part.positions.iter().fold((f32::MAX, f32::MIN), |(l, h), q| (l.min(q[k]), h.max(q[k])));
            (lo, hi - lo)
        };
        let ((_, along), (_, deep), (low, tall)) = (span(0), span(2), span(1));
        let Some(mut p) = shared::prototype_styled(
            std::slice::from_ref(&part),
            f64::from(length / 2. * along.max(deep)),
            f64::from(height * tall / *unit_top.get_or_insert(tall + low.min(0.))),
            1.,
            false,
            treeset::CARD_STYLE,
        ) else {
            continue;
        };
        // The far twin (crossed cards) is the first plain section's alone; its picture is the section seen from the
        // front. A near model's cards are drawn too (the writer adds them to every placement): left clear, or
        // they show through as flat plates and hanging tufts beside the mesh.
        if i == 0 {
            let mut far = p.clone();
            far.atlas = side_card(std::slice::from_ref(&part), &p);
            protos.push((format!("clip_{name}/clip_{name}_LOD0~cards"), far));
        }
        p.atlas = (CARD, CARD, vec![0; (CARD * CARD * 4) as usize]);
        // The picture is the species' one, held once by the set ([`HedgeSet::drawn`]): the part keeps only its size.
        let (w, h, _) = part.albedo.unwrap_or_default();
        p.parts = vec![shared::ModelPart {
            texture: (w, h, Vec::new()),
            positions: part.positions,
            normals: part.normals,
            uvs: part.uvs,
            indices: part.indices,
        }];
        protos.push((key.clone(), p));
        keys.push(key);
    }
    (protos, keys)
}

fn clip_to_bytes((protos, keys): &Clip) -> Vec<u8> {
    let mut out = Vec::new();
    let string = |out: &mut Vec<u8>, s: &str| {
        out.extend((s.len() as u64).to_le_bytes());
        out.extend(s.as_bytes());
    };
    out.extend((keys.len() as u64).to_le_bytes());
    keys.iter().for_each(|k| string(&mut out, k));
    out.extend((protos.len() as u64).to_le_bytes());
    for (key, p) in protos {
        string(&mut out, key);
        let bytes = treemodel::prototype_to_bytes(p);
        out.extend((bytes.len() as u64).to_le_bytes());
        out.extend(bytes);
    }
    out
}

fn clip_from_bytes(bytes: &[u8]) -> Option<Clip> {
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            let (head, tail) = self.0.split_at_checked(n)?;
            self.0 = tail;
            Some(head)
        }
        fn number(&mut self) -> Option<usize> {
            Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?) as usize)
        }
        fn string(&mut self) -> Option<String> {
            let n = self.number()?;
            String::from_utf8(self.take(n)?.to_vec()).ok()
        }
    }
    let mut r = Reader(bytes);
    let mut keys = Vec::new();
    for _ in 0..r.number()? {
        keys.push(r.string()?);
    }
    let mut protos = Vec::new();
    for _ in 0..r.number()? {
        let key = r.string()?;
        let n = r.number()?;
        protos.push((key, treemodel::prototype_from_bytes(r.take(n)?)?));
    }
    Some((protos, keys))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_untyped_clipped_row_is_a_lane_kind_and_copper_beech_only_where_named() {
        let untyped = Spec { species: None, trimmed: Some(true), whole: false };
        let kinds: Vec<Species> = (0..400u64).map(|b| HedgeSet::kind(&untyped, b, true).0).collect();
        assert!(kinds.iter().all(|k| matches!(k, Species::ClipLane | Species::ClipHornbeam)));
        assert!(kinds.contains(&Species::ClipLane) && kinds.contains(&Species::ClipHornbeam));
        assert!((0..400u64).all(|b| kept_kind(b) == (HedgeSet::kind(&untyped, b, true).0 == Species::ClipHornbeam)));
        let named = Spec { species: Some(Species::ClipBeech), ..untyped };
        assert_eq!(HedgeSet::kind(&named, 1, true), (Species::ClipBeech, true));
    }

    #[test]
    fn a_hand_hedge_names_its_clipped_species() {
        assert_eq!(Species::clipped("conifer (leyland/spruce), clipped"), Some(Species::ClipConifer));
        assert_eq!(Species::clipped("Beech"), Some(Species::ClipBeech));
        assert_eq!(Species::clipped("laurel"), Some(Species::ClipPrivet));
        assert_eq!((Species::clipped(""), Species::clipped("hawthorn")), (None, Some(Species::ClipLane)));
    }

    #[test]
    fn rows_are_kept_in_every_way_and_their_heights_follow() {
        let kinds = |by_lane, mean| {
            let mut seen = [0usize; 4];
            for bits in 0..400u64 {
                seen[upkeep(false, by_lane, mean, false, bits << 12) as usize] += 1;
            }
            seen
        };
        // The lane's rows of a middling height: every way but the garden's, mostly let grow.
        let lane = kinds(true, 1.8);
        assert!(lane[0] == 0 && lane[1] > 0 && lane[2] > 0 && lane[3] > lane[1], "{lane:?}");
        // Tall lane rows always grow; short ones never do; a field's short rows are mostly low.
        assert_eq!(kinds(true, 3.)[3], 400);
        assert_eq!(kinds(true, 0.8)[3], 0);
        let field = kinds(false, 0.8);
        assert!(field[2] > field[1] && field[3] == 0, "{field:?}");
        assert_eq!(upkeep(true, true, 3., true, 0), Upkeep::Clipped);
        assert_eq!(upkeep(false, false, 0.5, true, 0), Upkeep::Overgrown);
        // Low under flailed, a lane's flailed hedge taller than a field's, the rest at the LiDAR's height.
        assert_eq!(kept_height(Upkeep::Low, true, 3.), 1.5);
        assert_eq!(kept_height(Upkeep::Flailed, true, 0.5), 1.5);
        assert_eq!(kept_height(Upkeep::Flailed, false, 0.5), 1.3);
        assert!(kept_height(Upkeep::Flailed, true, 1.6) > kept_height(Upkeep::Flailed, false, 1.6));
        assert_eq!(kept_height(Upkeep::Overgrown, true, 2.7), 2.7);
    }

    /// `HEDGE_PICS=dir cargo test --release dump_section -- --ignored`: a clipped section drawn from the front and from
    /// 30, 60 and 90 degrees round, over sky grey, as `dir/section-AZ.png`.
    #[test]
    #[ignore]
    fn dump_section() {
        let Some(dir) = std::env::var_os("HEDGE_PICS") else { return };
        // `HEDGE_WILD=1`: the wild lane hedge (`HEDGE_WILD=twig` the gappy twig one; with `HEDGE_LEAVES=leaves.json` its
        // photographed leaves) instead of privet.
        let wild_kind = std::env::var("HEDGE_WILD").ok();
        let wild = wild_kind.is_some();
        let leaves = std::env::var_os("HEDGE_LEAVES").map(|f| load_leaves(Path::new(&f)).unwrap()).unwrap_or_default();
        let (look, shag, crowns) = if let Some(k) = &wild_kind {
            (if k == "twig" { crate::hedgeleaf::TWIG } else { crate::hedgeleaf::LANE }, 1., WILD_CROWNS)
        } else {
            (crate::hedgeleaf::PRIVET, 0., 0.)
        };
        let photo = leaves.get(if wild { "field" } else { "privet" }).map(|(l, _)| l);
        let pic = crate::hedgebox::picture(
            &look,
            1,
            photo,
            if wild { hedgebox::ROUGH_LIGHT_KEEP } else { hedgebox::LIGHT_KEEP },
        );
        // `HEDGE_TALL=1`: the tall section ([`TALL`]).
        let (length, height, depth) = if std::env::var_os("HEDGE_TALL").is_some() { TALL } else { (4., 1.6, 0.8) };
        let part = hedgebox::part(&pic, 9, length, height, depth, Ends::Open, [1, 1], shag, crowns);
        eprintln!("section: {} triangles", part.indices.len() / 3);
        let p = shared::prototype_styled(
            std::slice::from_ref(&part),
            f64::from(length),
            f64::from(height),
            1.,
            false,
            treeset::CARD_STYLE,
        )
        .unwrap();
        let sampler = Sampler::new(&part);
        for (name, az) in [("0", 0f32), ("30", 0.52), ("60", 1.05), ("90", 1.57)] {
            let (w, h) = (1600u32, 400u32);
            let (rgba, _) = shared::render_depth_rect(&[(&part, &sampler)], az, (p.radius, p.low, p.high), 1., (w, h));
            let mut out = Vec::new();
            for t in &rgba {
                let a = f32::from(t[3]) / 255.;
                out.extend(
                    (0..3).map(|i| (f32::from(t[i]) * 4. * a + [190., 195., 205.][i] * (1. - a)).min(255.) as u8),
                );
                out.push(255);
            }
            let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("section-{name}.png"))).unwrap();
            let mut enc = png::Encoder::new(file, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&out).unwrap();
        }
    }

    fn set() -> HedgeSet {
        let mut sections = Vec::new();
        let mut prototypes = HashMap::new();
        for (species, state, length) in [
            (Species::Hawthorn, State::Full, 3.),
            (Species::Hawthorn, State::Full, 5.),
            (Species::Hawthorn, State::Bare, 5.),
        ] {
            let key = format!("{species:?}{state:?}{length}");
            let cards = format!("{key}~cards");
            let q = crate::treeset::synthetic().prototype("synthetic/conifer").cloned().unwrap();
            prototypes.insert(key.clone(), q.clone());
            prototypes.insert(cards.clone(), q);
            sections.push(Section {
                key,
                cards,
                capped: None,
                levels: [1, 1],
                top: [1., 0.],
                species,
                trimmed: true,
                state,
                tall: false,
                length,
                height: 2.,
                depth: 1.4,
            });
        }
        HedgeSet { sections, prototypes, ..HedgeSet::empty(false) }
    }

    #[test]
    fn a_hand_row_has_no_hashed_gap() {
        let set = set();
        let line = [[0., 0.], [0., 600.]];
        let covered = |whole: bool| -> f64 {
            let spec = Spec { species: Some(Species::Hawthorn), trimmed: Some(true), whole };
            let placed = set.place_line(&line, &[2., 2.], &spec, &|_, _| Some(1.), &|_| true);
            placed
                .iter()
                .map(|p| {
                    p.width
                        * p.size
                        * set.sections.iter().find(|s| s.key == p.model).unwrap().length
                        * (1. - 2. * f64::from(hedgebox::TIP))
                })
                .sum()
        };
        assert!(covered(false) < 599., "{}", covered(false));
        assert!((covered(true) - 600.).abs() < 1e-6, "{}", covered(true));
    }

    #[test]
    fn sections_run_end_to_end_along_a_line_and_fit_its_length() {
        let set = set();
        let spec = Spec { species: Some(Species::Hawthorn), trimmed: Some(true), whole: false };
        let line = [[0., 0.], [0., 12.3]];
        let placed = set.place_line(&line, &[2., 2.], &spec, &|_, _| Some(1.), &|_| true);
        assert!(placed.len() >= 2);
        // Each card's length is its step (overlapped), the steps cover the line, the heading runs north (x east, y north).
        let covered: f64 = placed
            .iter()
            .map(|p| {
                p.width
                    * p.size
                    * set.sections.iter().find(|s| s.key == p.model).unwrap().length
                    * (1. - 2. * f64::from(hedgebox::TIP))
            })
            .sum();
        assert!((covered - 12.3).abs() < 1e-6, "{covered}");
        assert!(placed
            .iter()
            .all(|p| (p.angle + std::f64::consts::FRAC_PI_2).abs() < 1e-9 && p.position[0].abs() <= 1e-9));
        assert!(placed.windows(2).all(|w| w[1].position[1] > w[0].position[1]));
        let again = set.place_line(&line, &[2., 2.], &spec, &|_, _| Some(1.), &|_| false);
        assert_eq!(
            again.iter().map(|p| p.position).collect::<Vec<_>>(),
            placed.iter().map(|p| p.position).collect::<Vec<_>>()
        );
        assert!(again.iter().all(|p| p.model.ends_with("~cards")));
        // Across a bank falling east at 1 in 2, each box stands on its downhill face's foot.
        let bank = |e: f64, _: f64| Some(-0.5 * e);
        let on_bank = set.place_line(&line, &[2., 2.], &spec, &bank, &|_| true);
        for p in &on_bank {
            let depth = set.sections.iter().find(|s| s.key == p.model).unwrap().depth * p.size;
            assert!((p.position[2] + 0.5 * (p.position[0] + depth / 2.)).abs() < 1e-9, "{p:?}");
        }
    }

    #[test]
    fn a_tall_row_is_one_volume_and_a_clipped_top_is_level() {
        let mut set = set();
        let key = "HawthornTall".to_string();
        let q = crate::treeset::synthetic().prototype("synthetic/conifer").cloned().unwrap();
        set.prototypes.insert(key.clone(), q);
        set.sections.push(Section {
            key: key.clone(),
            cards: key.clone(),
            capped: None,
            levels: [1, 1],
            top: [1., 0.],
            species: Species::Hawthorn,
            trimmed: true,
            state: State::Full,
            tall: true,
            length: 4.,
            height: 3.4,
            depth: 1.5,
        });
        let spec = Spec { species: Some(Species::Hawthorn), trimmed: Some(true), whole: false };
        let line = [[0., 0.], [0., 30.]];
        // A 5 m row: tall sections standing on the ground, none stacked over another (courses drew seams).
        let tall = set.place_line(&line, &[5., 5.], &spec, &|_, _| Some(1.), &|_| true);
        assert!(!tall.is_empty() && tall.iter().all(|p| p.model == key && (p.position[2] - 1.).abs() < 1e-9));
        assert!(tall.iter().all(|p| (p.size * 3.4 - 5.).abs() < 0.11), "{tall:?}");
        // A clipped row's sections are all cut to its height: no step between them on level ground.
        let low = set.place_line(&line, &[1.6, 1.6], &spec, &|_, _| Some(1.), &|_| true);
        assert!(low.iter().all(|p| p.model != key && (p.size - 0.8).abs() < 1e-9), "{low:?}");
    }

    #[test]
    fn leftover_trimmed_points_become_stubs_and_a_rows_own_points_do_not() {
        let neat = |e: f64, n: f64| Point { e, n, height: 1.5, neat: true, own: 0 };
        // A pair of points 2 m apart with a lone one 20 m away, and a row's line along n = 40.
        let points = [neat(0., 0.), neat(2., 0.), neat(20., 0.), neat(10., 41.)];
        let row = Row { line: vec![[0., 40.], [30., 40.]], heights: vec![1.5; 2], neat: true, used: vec![] };
        let stubs = stubs(&points, &[row]);
        assert_eq!(stubs.len(), 2, "{stubs:?}");
        let pair = stubs.iter().find(|r| r.used.len() == 2).unwrap();
        let len = (pair.line[1][0] - pair.line[0][0]).hypot(pair.line[1][1] - pair.line[0][1]);
        assert!((len - 3.).abs() < 1e-6 && pair.line[0][1].abs() < 1e-6, "{pair:?}");
        assert!(stubs.iter().any(|r| r.used == [2]));
    }

    #[test]
    fn a_section_and_its_sheared_twins_share_one_picture() {
        let set = plain_set(&[(Species::ClipLane, 0.8, false), (Species::ClipLane, 0.8, true)]);
        let pic = (
            hedgebox::PICTURE.0 as u32,
            hedgebox::PICTURE.1 as u32,
            [40u8, 50, 30, 255].repeat(set.pictures[0].2.len() / 4),
        );
        assert_eq!((set.pictures.len(), &set.pictures[0]), (1, &pic));
        let capped = set.sections[0].capped.as_ref().unwrap();
        for key in [&set.sections[0].key, &capped.ends[0], &capped.round, &set.sections.last().unwrap().key] {
            for key in
                [key.clone(), sheared_key(key, 3), sheared_key(key, -4)].iter().filter(|k| set.prototype(k).is_some())
            {
                // The kept one holds no texels; the drawn one is the picture on the same geometry.
                let (kept, drawn) = (set.prototype(key).unwrap(), set.drawn(key).unwrap());
                assert!(kept.parts[0].texture.2.is_empty(), "{key}");
                assert_eq!(drawn.parts[0].texture, pic, "{key}");
                assert_eq!(
                    (&drawn.parts[0].positions, &drawn.parts[0].indices),
                    (&kept.parts[0].positions, &kept.parts[0].indices)
                );
            }
        }
        assert!(set.shared().0 > 0);
    }

    /// A set of one clipped species' real sections on a plain picture, `shag` as rough, `tall` the tall ones.
    fn clip_set(species: Species, shag: f32, tall: bool) -> HedgeSet {
        plain_set(&[(species, shag, tall)])
    }

    /// The top (m) of `placed` (rows laid east) at each 0.1 m along x: per placement its stations' highest hull vertices
    /// joined by straight lines (as the mesh is), the highest of the placements there; and per placement its top where its
    /// core begins and ends (west, east).
    fn tops(set: &HedgeSet, placed: &[Placed]) -> (Vec<f64>, Vec<[f64; 2]>) {
        let mut top = vec![f64::NAN; 700];
        let mut ends = Vec::new();
        for p in placed {
            let proto = set.prototype(p.model).unwrap();
            let part = &proto.parts[0];
            let reach = proto.width * p.size * p.width * p.angle.cos();
            let height = proto.height;
            let mut stations: Vec<(f64, f64)> = Vec::new();
            for q in part.positions.iter().zip(&part.uvs).filter(|(_, uv)| uv[1] <= hedgebox::FACE_V).map(|(q, _)| q) {
                let (x, y) =
                    (p.position[0] + f64::from(q[0]) * reach, p.position[2] + f64::from(q[1]) * height * p.size);
                match stations.iter_mut().find(|s| (s.0 - x).abs() < 1e-4) {
                    Some(s) => s.1 = s.1.max(y),
                    None => stations.push((x, y)),
                }
            }
            stations.sort_by(|a, b| a.0.total_cmp(&b.0));
            for w in stations.windows(2) {
                for bin in (w[0].0 / 0.1).ceil() as usize..=(w[1].0 / 0.1).floor() as usize {
                    let x = bin as f64 * 0.1;
                    let y = w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0).max(1e-9);
                    if bin < top.len() && (top[bin].is_nan() || top[bin] < y) {
                        top[bin] = y;
                    }
                }
            }
            // A core ends 1 - 2 TIP of the half length from the middle.
            let core = reach.abs() * (1. - 2. * f64::from(hedgebox::TIP));
            let end = |e: f64| stations.iter().find(|s| (s.0 - e).abs() < 1e-3).map_or(f64::NAN, |s| s.1);
            ends.push([end(p.position[0] - core), end(p.position[0] + core)]);
        }
        (top, ends)
    }

    #[test]
    fn a_rough_rows_top_wanders_with_no_period_and_no_step() {
        let set = clip_set(Species::ClipLane, 0.8, false);
        let spec = Spec { species: Some(Species::ClipLane), trimmed: Some(false), whole: false };
        // On level ground and up a 1 in 25 slope, the neighbours' tops meet at a joint (a section's core ends where the
        // next one's begins).
        for (slope, most) in [(0., 0.01), (0.04, 0.03)] {
            // The top's autocorrelation over six 60 m rows, at lags of 0.1 m.
            let (mut num, mut den) = (vec![0f64; 70], 0f64);
            for row in 0..6 {
                let n = 100. * f64::from(row) + 3.;
                let ground = |e: f64, _: f64| Some(slope * e);
                let placed = set.place_line(&[[0., n], [60., n]], &[1.6, 1.6], &spec, &ground, &|_| true);
                assert!(placed.len() >= 13, "{}", placed.len());
                let (top, ends) = tops(&set, &placed);
                for (w, e) in placed.windows(2).zip(ends.windows(2)) {
                    let joined = (w[0].position[0] - w[1].position[0]).abs() < 4.01;
                    assert!(!joined || (e[0][1] - e[1][0]).abs() < most, "{slope}: {e:?}");
                }
                let series: Vec<f64> = (20..580).map(|i| top[i] - slope * i as f64 * 0.1).collect();
                let known: Vec<f64> = series.iter().copied().filter(|v| v.is_finite()).collect();
                let mean = known.iter().sum::<f64>() / known.len() as f64;
                let x: Vec<f64> = series.iter().map(|v| if v.is_finite() { v - mean } else { 0. }).collect();
                den += x.iter().map(|v| v * v).sum::<f64>();
                for (lag, r) in num.iter_mut().enumerate() {
                    *r += x.iter().zip(&x[lag..]).map(|(a, b)| a * b).sum::<f64>();
                }
            }
            let r: Vec<f64> = num.iter().map(|v| v / den).collect();
            // No peak at the section's length (4 m: lag 40) against 1.5 m either side.
            let peak = r[40] - (r[25] + r[55]) / 2.;
            assert!(peak <= 0.05, "{slope}: {:.2} {:.2} {:.2}", r[25], r[40], r[55]);
        }
    }

    /// The top of a 60 m row against the ground's line under it, smoothed over a metre: how far it wanders (m, its
    /// range), and the most a joint steps.
    fn wander_and_step(set: &HedgeSet, placed: &[Placed], ground: &dyn Fn(f64) -> f64) -> (f64, f64) {
        let (top, ends) = tops(set, placed);
        let step = placed
            .windows(2)
            .zip(ends.windows(2))
            .filter(|(w, _)| (w[0].position[0] - w[1].position[0]).abs() < 4.01)
            .map(|(_, e)| (e[0][1] - e[1][0]).abs())
            .fold(0., f64::max);
        let rel: Vec<f64> = (30..570).map(|i| top[i] - ground(i as f64 * 0.1)).collect();
        let smooth: Vec<f64> = (5..rel.len() - 5).map(|i| rel[i - 5..=i + 5].iter().sum::<f64>() / 11.).collect();
        let (lo, hi) = smooth.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        (hi - lo, step)
    }

    #[test]
    fn a_row_follows_the_slope_with_no_step_at_its_joints() {
        for (species, shag, tall, height) in [
            (Species::ClipLane, 0.8, false, 1.6),
            (Species::ClipHornbeam, 0., false, 1.6),
            (Species::ClipWild, 0.8, true, 3.8),
        ] {
            let set = clip_set(species, shag, tall);
            let spec = Spec { species: Some(species), trimmed: Some(shag <= 0.), whole: false };
            // Grades up to 15 % either way, and a valley's (its grade turning from -12 % to 12 % over the row).
            let grounds: [(&str, &dyn Fn(f64) -> f64); 6] = [
                ("level", &|_| 0.),
                ("5 %", &|e| 0.05 * e),
                ("-10 %", &|e| -0.1 * e),
                ("15 %", &|e| 0.15 * e),
                ("valley", &|e| 0.12 * (e - 30.).powi(2) / 60.),
                ("rolling", &|e| 0.8 * (e / 9.).sin()),
            ];
            for (name, g) in grounds {
                let ground = |e: f64, _: f64| Some(g(e));
                let placed = set.place_line(&[[0., 3.], [60., 3.]], &[height, height], &spec, &ground, &|_| true);
                let (wander, step) = wander_and_step(&set, &placed, g);
                eprintln!("{species:?} {name}: wander {wander:.3} step {step:.3}");
                assert!(step < 0.08, "{species:?} {name}: a joint steps {step:.3}");
                // A clipped top follows the ground within a few centimetres; a rough one wanders by its levels.
                assert!(shag > 0. || wander < 0.25, "{species:?} {name}: {wander:.3}");
            }
        }
    }

    #[test]
    fn a_rough_rows_top_wanders_by_a_tenth_of_its_height() {
        let set = clip_set(Species::ClipLane, 0.8, false);
        let spec = Spec { species: Some(Species::ClipLane), trimmed: Some(false), whole: false };
        let mut ranges = Vec::new();
        for row in 0..6 {
            let n = 100. * f64::from(row) + 3.;
            let placed = set.place_line(&[[0., n], [60., n]], &[1.6, 1.6], &spec, &|_, _| Some(0.), &|_| true);
            ranges.push(wander_and_step(&set, &placed, &|_| 0.).0 / 1.6);
        }
        let mean = ranges.iter().sum::<f64>() / ranges.len() as f64;
        eprintln!("WANDER {ranges:.3?}");
        // +-10-15 % of the height: a range of 0.2-0.3 of it (at 0.06 and a level of 0.1 the top ran near level).
        assert!((0.2..=0.32).contains(&mean), "{ranges:?}");
    }

    #[test]
    fn a_short_tall_row_is_a_shrub_and_a_rows_ends_are_closed() {
        let set = clip_set(Species::ClipWild, 0.8, true);
        let spec = Spec { species: Some(Species::ClipWild), trimmed: Some(false), whole: false };
        let round = &set.sections[0].capped.as_ref().unwrap().round;
        let short = set.place_line(&[[0., 0.], [4.5, 0.]], &[3.8, 3.8], &spec, &|_, _| Some(0.), &|_| true);
        assert!(short.len() == 1 && short[0].model == round, "{short:?}");
        let long = set.place_line(&[[0., 0.], [24., 0.]], &[3.8, 3.8], &spec, &|_, _| Some(0.), &|_| true);
        let capped = set.sections[0].capped.as_ref().unwrap();
        let (a, b) = (long.first().unwrap(), long.last().unwrap());
        assert!(capped.ends.iter().any(|k| k == a.model) && capped.ends.iter().any(|k| k == b.model), "{long:?}");
        // The first is turned round, its closed end back to the row's start.
        assert!((a.angle - std::f64::consts::PI).abs() < 1e-9 && b.angle.abs() < 1e-9);
    }

    #[test]
    fn a_line_under_a_metre_and_a_missing_species_give_nothing() {
        let set = set();
        let spec = Spec { species: Some(Species::Hawthorn), trimmed: None, whole: false };
        assert!(set.place_line(&[[0., 0.], [0.5, 0.]], &[2., 2.], &spec, &|_, _| Some(0.), &|_| true).is_empty());
        let hazel = Spec { species: Some(Species::Hazel), ..spec };
        assert!(set.place_line(&[[0., 0.], [9., 0.]], &[2., 2.], &hazel, &|_, _| Some(0.), &|_| true).is_empty());
    }

    #[test]
    fn a_chain_of_shrubs_is_a_row_and_a_blob_is_not() {
        let line: Vec<Point> = (0..30)
            .map(|i| Point { e: i as f64, n: 0.3 * (i as f64 / 5.).sin(), height: 1.5, neat: i < 20, own: 0 })
            .collect();
        let found = rows(&line);
        assert_eq!(found.len(), 1);
        assert!(found[0].neat && found[0].used.len() >= 28 && found[0].line.len() == found[0].heights.len());
        let blob: Vec<Point> =
            (0..49).map(|i| Point { e: (i % 7) as f64, n: (i / 7) as f64, height: 1.5, neat: false, own: 0 }).collect();
        assert!(rows(&blob).is_empty());
        let short: Vec<Point> = (0..4).map(|i| Point { e: i as f64, n: 0., height: 1., neat: false, own: 0 }).collect();
        assert!(rows(&short).is_empty());
    }
}
