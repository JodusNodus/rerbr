//! Hand edits (`--edits FILE`, `rbr_stage_edits`): props placed and generated objects dropped, both in map metres, the frame of
//! the trees, the route and `props::Spec`.
//!
//! A placed prop stands exactly at its `(e, n)`, settled on the ground, with no move off the paved strip (the editor's user
//! decides; [`warnings`] lists the ones within [`NEAR`] m of it). Its `yaw` is the compass heading in degrees clockwise from
//! north that its front faces, so `Spec::face` (the direction the front looks along, east and north) is `[sin yaw, cos yaw]`:
//!
//! - signs, chevron boards, marker posts, furniture: the plate or front looks along it (the driver sees it from that side);
//! - a lamp post: the arm and lamp head reach along it (towards the road);
//! - a log stack: its cut ends face that way, the stack runs across it;
//! - bales: a row lies across it, a pyramid's bales point along it.
use crate::buildings::min_rect;
use crate::osm::{Barrier, Footprint, Furniture, Way};
use crate::propmodel;
use crate::props::{self, Bales, Kind, Sign, Spec};
use crate::trees::{Kind as TreeKind, TreePlacement};
use rbr_btb_writer::assembly::Corners;
use rbr_btb_writer::geometry::Triangle;
use rbr_stage_edits as ed;
use std::collections::HashMap;

/// A placed prop's footprint within this many metres of the paved strip (or on it) is reported.
pub const NEAR: f64 = 0.5;

/// The edits and what the build did with them, for the provenance.
pub struct Applied<'a> {
    pub edits: &'a ed::Edits,
    pub file: String,
    /// Trees and shrubs dropped by the discs (before the build).
    pub trees: usize,
    pub shrubs: usize,
    /// What version 2 entries did to the trees and shrubs, and to the buildings.
    pub v2: Counts,
}

/// What the version 2 entries did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub buildings_removed: usize,
    pub buildings_edited: usize,
    pub buildings_added: usize,
    pub trees_removed: usize,
    pub trees_edited: usize,
    pub trees_added: usize,
    /// Generated shrubs dropped under hedges, and shrubs the hedges stand.
    pub hedge_dropped: usize,
    pub hedge_shrubs: usize,
    /// Entries that matched nothing, one warning line each (printed by the build).
    pub warnings: Vec<String>,
}

impl Counts {
    pub fn is_empty(&self) -> bool {
        *self == Counts::default()
    }
}

/// The unit direction a front at compass `yaw` (degrees clockwise from north) looks along, as (east, north).
pub fn face(yaw: f64) -> [f64; 2] {
    let a = yaw.to_radians();
    [a.sin(), a.cos()]
}

/// The procedural prop an edit's kind draws as; `None` for a library model (`propmodel` draws those) other than a
/// `rally/` one.
pub fn kind(k: &ed::Kind) -> Option<Kind> {
    use props::{Shape, Symbol, Tint, Wrap};
    Some(match *k {
        ed::Kind::Sign { shape, plate, symbol } => Kind::Sign(Sign {
            shape: match shape {
                ed::Shape::Warning => Shape::Triangle,
                ed::Shape::Diamond => Shape::Diamond,
                ed::Shape::Round => Shape::Round,
                ed::Shape::Rect => Shape::Rect,
            },
            tint: match plate {
                ed::Plate::White => Tint::White,
                ed::Plate::Blue => Tint::Blue,
                ed::Plate::Yellow => Tint::Yellow,
            },
            symbol: match symbol {
                ed::Symbol::Bar => Symbol::Bar,
                ed::Symbol::Bend => Symbol::Slash,
                ed::Symbol::None => Symbol::None,
                ed::Symbol::NoParking => Symbol::NoParking,
            },
            code: None,
        }),
        ed::Kind::Chevron { right } => Kind::Chevron(right),
        ed::Kind::Marker => Kind::Marker,
        ed::Kind::Lamp => Kind::LampPost,
        ed::Kind::Logs { len } => Kind::Logs(len.clamp(1, 12)),
        ed::Kind::Bales { count, pyramid, wrap } => Kind::Bales(Bales {
            count: count.clamp(1, 40),
            pyramid,
            wrap: match wrap {
                ed::Wrap::White => Wrap::White,
                ed::Wrap::Green => Wrap::Green,
                ed::Wrap::Black => Wrap::Black,
                ed::Wrap::Straw => Wrap::Straw,
            },
        }),
        ed::Kind::Bench => Kind::Furniture(Furniture::Bench),
        ed::Kind::Bollard => Kind::Furniture(Furniture::Bollard),
        ed::Kind::PostBox => Kind::Furniture(Furniture::PostBox),
        ed::Kind::WasteBasket => Kind::Furniture(Furniture::WasteBasket),
        // Ids under `rally/` are drawn in code (`rally`), not read from the props index.
        ed::Kind::Model { ref id, .. } => Kind::Rally(crate::rally::Item::parse(id)?),
    })
}

/// The placed procedural props as specs that stand exactly where they are put (library models are not among them).
pub fn specs(edits: &ed::Edits) -> Vec<Spec> {
    edits
        .props
        .iter()
        .filter_map(|p| Some(Spec { kind: kind(&p.kind)?, e: p.e, n: p.n, face: Some(face(p.yaw)), exact: true }))
        .collect()
}

/// The placed library models (`propmodel` draws them, exactly where they are put).
pub fn models(edits: &ed::Edits) -> Vec<propmodel::Placed> {
    edits
        .props
        .iter()
        .filter_map(|p| match &p.kind {
            ed::Kind::Model { id, scale } if crate::rally::Item::parse(id).is_none() => {
                Some(propmodel::Placed { id: id.clone(), e: p.e, n: p.n, yaw: p.yaw, scale: *scale })
            }
            _ => None,
        })
        .collect()
}

/// The pieces of `line` outside the discs that drop `class` (a vertex every [`CLIP_STEP`] m or less is tested; pieces of one point go).
pub fn clip_line(line: &[[f64; 2]], edits: &ed::Edits, class: ed::Class) -> Vec<Vec<[f64; 2]>> {
    if !edits.remove.iter().any(|r| r.what.contains(&class)) {
        return vec![line.to_vec()];
    }
    let mut pieces: Vec<Vec<[f64; 2]>> = vec![Vec::new()];
    let mut push = |p: [f64; 2]| {
        if edits.drops(class, p[0], p[1]) {
            if !pieces.last().is_some_and(Vec::is_empty) {
                pieces.push(Vec::new());
            }
        } else {
            pieces.last_mut().unwrap().push(p);
        }
    };
    for (i, s) in line.iter().enumerate() {
        if let Some(a) = i.checked_sub(1).map(|j| line[j]) {
            let k = ((s[0] - a[0]).hypot(s[1] - a[1]) / CLIP_STEP).ceil().max(1.) as usize;
            for j in 1..k {
                let t = j as f64 / k as f64;
                push([a[0] + (s[0] - a[0]) * t, a[1] + (s[1] - a[1]) * t]);
            }
        }
        push(*s);
    }
    pieces.retain(|p| p.len() >= 2);
    pieces
}

/// [`clip_line`]'s test spacing, metres.
const CLIP_STEP: f64 = 0.25;

/// The ways with their lines cut by the discs of their kind's class (fence, wall, guard rail); hedges stay whole.
pub fn clip_ways(ways: Vec<Way>, edits: &ed::Edits) -> Vec<Way> {
    ways.into_iter()
        .flat_map(|w| {
            let class = match w.kind {
                Barrier::Fence => ed::Class::Fences,
                Barrier::Wall | Barrier::RetainingWall | Barrier::CityWall => ed::Class::Walls,
                Barrier::GuardRail => ed::Class::Guardrails,
                Barrier::Hedge => return vec![w],
            };
            clip_line(&w.line, edits, class).into_iter().map(|line| Way { line, ..w.clone() }).collect()
        })
        .collect()
}

/// Drops the trees and the shrubs the discs cover; returns how many of each. A hand `tree_adds` entry a disc takes is
/// logged in `warnings`: a disc centred on a hand oak took it with the survey's crowns round it (Theux 4.49 km).
pub fn drop_trees(
    placements: &mut Vec<TreePlacement>,
    edits: &ed::Edits,
    warnings: &mut Vec<String>,
) -> (usize, usize) {
    let (mut trees, mut shrubs) = (0, 0);
    placements.retain(|t| {
        let shrub = t.kind == TreeKind::Shrub;
        let gone = edits.drops(if shrub { ed::Class::Shrubs } else { ed::Class::Trees }, t.e, t.n);
        if gone {
            *if shrub { &mut shrubs } else { &mut trees } += 1;
            if t.source == crate::trees::Source::Added {
                warnings.push(format!(
                    "edits: a remove disc takes the hand-added {} at {:.1}, {:.1} (tree_adds)",
                    t.kind.name(),
                    t.e,
                    t.n
                ));
            }
        }
        !gone
    });
    (trees, shrubs)
}

/// The trees of `before` that stand nowhere in `after` (by place): the ones the edits took away, for the ground they
/// leave (`build::Input::felled`). Shrubs are not trees here.
pub fn felled(before: Vec<TreePlacement>, after: &[TreePlacement]) -> Vec<TreePlacement> {
    let place = |t: &TreePlacement| (t.e.to_bits(), t.n.to_bits());
    let standing: std::collections::HashSet<_> = after.iter().map(place).collect();
    before.into_iter().filter(|t| t.kind != TreeKind::Shrub && !standing.contains(&place(t))).collect()
}

fn tree_kind(k: ed::TreeKind) -> TreeKind {
    match k {
        ed::TreeKind::Conifer => TreeKind::Conifer,
        ed::TreeKind::Broadleaf => TreeKind::Broadleaf,
        ed::TreeKind::Shrub => TreeKind::Shrub,
    }
}

/// The nearest placement of `class` within `radius` of `(e, n)`.
fn nearest_tree(placements: &[TreePlacement], class: ed::TreeClass, e: f64, n: f64, radius: f64) -> Option<usize> {
    placements
        .iter()
        .enumerate()
        .filter(|(_, t)| (t.kind == TreeKind::Shrub) == (class == ed::TreeClass::Shrub))
        .map(|(i, t)| (i, (t.e - e).hypot(t.n - n)))
        .filter(|&(_, d)| d <= radius)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The height trims a hand hedge implies: a rectangle a segment, the hedge's width either side and past each end, at the
/// hedge's height (a clipped one level, one let grow down to 0.85 of it). A hand hedge's `trimmed` and height are meant:
/// without a trim over it a clipped hedge away from houses drew as a flailed field row under twig crowns, one taller
/// than [`crate::treeset::HEDGE_MAX`] at that cap (it is for the LiDAR's tall 'shrubs'), and one let grow at 1.3-2.2 m
/// by the lane at about twice its height under crowns (Theux 7.3 km). Laid before the edits' own trims, so those win.
pub fn hedge_trims(edits: &ed::Edits) -> Vec<ed::Trim> {
    let trims = edits.hedges.iter().flat_map(|h| {
        let w = h.width.max(1.);
        h.line.windows(2).filter_map(move |s| {
            let (dx, dy) = (s[1][0] - s[0][0], s[1][1] - s[0][1]);
            let len = dx.hypot(dy);
            (len > 0.).then(|| {
                let (ux, uy) = (dx / len * w, dy / len * w);
                let (a, b) = ([s[0][0] - ux, s[0][1] - uy], [s[1][0] + ux, s[1][1] + uy]);
                ed::Trim {
                    polygon: vec![
                        [a[0] + uy, a[1] - ux],
                        [b[0] + uy, b[1] - ux],
                        [b[0] - uy, b[1] + ux],
                        [a[0] - uy, a[1] + ux],
                    ],
                    max_height: h.height,
                    min_height: Some(if h.trimmed { h.height } else { h.height * 0.85 }),
                    trimmed: h.trimmed,
                    kind: h.kind.clone(),
                }
            })
        })
    });
    trims.collect()
}

/// Applies the version 2 tree entries to the placements: additions first (trees, then hedges' shrubs), so that removals
/// (discs apart, the caller runs those after this) and entries match every placed tree and shrub whatever its source;
/// then the shrubs under hedges (not the ones just stood), then overrides. `ground` gives an added tree's ground height.
pub fn apply_trees(
    placements: &mut Vec<TreePlacement>,
    edits: &ed::Edits,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    counts: &mut Counts,
) {
    for t in &edits.tree_adds {
        let (height, crown_radius) = t.size();
        let Some(ground_z) = ground(t.e, t.n) else {
            counts.warnings.push(format!("edits: tree at {:.1}, {:.1} has no ground under it", t.e, t.n));
            continue;
        };
        placements.push(TreePlacement {
            e: t.e,
            n: t.n,
            ground_z,
            height,
            crown_radius,
            kind: tree_kind(t.kind),
            fill: false,
            cover: Default::default(),
            species: t.species.as_deref().map_or_else(Default::default, crate::trees::Species::parse),
            source: crate::trees::Source::Added,
            hand_kind: true,
        });
        counts.trees_added += 1;
    }
    let stood = placements.len();
    for h in &edits.hedges {
        if h.line.len() < 2 {
            counts.warnings.push("edits: a hedge needs a line of two points or more".into());
            continue;
        }
        let step = if h.trimmed { 0.9 } else { 1.2 };
        for p in crate::barriers::stations(&h.line, step) {
            let Some(ground_z) = ground(p[0], p[1]) else { continue };
            placements.push(TreePlacement {
                e: p[0],
                n: p[1],
                ground_z,
                height: h.height,
                crown_radius: (h.width / 2.).max(0.4),
                kind: TreeKind::Shrub,
                fill: false,
                cover: Default::default(),
                species: Default::default(),
                source: crate::trees::Source::Hedge,
                hand_kind: false,
            });
            counts.hedge_shrubs += 1;
        }
    }
    let name = |c: ed::TreeClass| if c == ed::TreeClass::Shrub { "shrub" } else { "tree" };
    let mut gone = vec![false; placements.len()];
    let mut matched = Vec::new();
    for t in &edits.tree_edits {
        let r = t.radius.unwrap_or(ed::TREE_RADIUS);
        match nearest_tree(placements, t.class, t.e, t.n, r) {
            Some(i) if t.remove => {
                if !std::mem::replace(&mut gone[i], true) {
                    counts.trees_removed += 1;
                }
            }
            Some(i) => matched.push((i, t)),
            None => counts.warnings.push(format!(
                "edits: {} {} at {:.1}, {:.1} matched nothing within {r} m",
                name(t.class),
                if t.remove { "removal" } else { "override" },
                t.e,
                t.n
            )),
        }
    }
    for h in &edits.hedges {
        for (i, t) in placements.iter().enumerate() {
            // The shrubs this hedge stands are on its line too; only the ones already standing go.
            if i >= stood || t.kind != TreeKind::Shrub || gone[i] || !h.covers(t.e, t.n) {
                continue;
            }
            gone[i] = true;
            counts.hedge_dropped += 1;
        }
    }
    for (i, t) in matched.into_iter().filter(|(i, _)| !gone[*i]) {
        let p = &mut placements[i];
        if let Some(k) = t.kind {
            p.kind = tree_kind(k);
            p.hand_kind = true;
        }
        if let Some(species) = &t.species {
            p.species = crate::trees::Species::parse(species);
        }
        p.height = t.height.unwrap_or(p.height);
        p.crown_radius = t.crown.unwrap_or(p.crown_radius);
        if let Some([e, n]) = t.to {
            (p.e, p.n) = (e, n);
            p.ground_z = ground(e, n).unwrap_or(p.ground_z);
        }
        counts.trees_edited += 1;
    }
    let mut at = 0;
    placements.retain(|_| {
        at += 1;
        !gone[at - 1]
    });
}

/// The compass heading (degrees clockwise from north) of a unit vector `(e, n)`.
fn heading(u: [f64; 2]) -> f64 {
    u[0].atan2(u[1]).to_degrees()
}

/// The ring a building edit leaves: moved to `to`, turned to `yaw` (the heading of its long side, or of the `w` side of a
/// new `size` rectangle `[w, d]`). A footprint given a `size` becomes a rectangle.
pub fn reshape(ring: &[[f64; 2]], to: Option<[f64; 2]>, yaw: Option<f64>, size: Option<[f64; 2]>) -> Vec<[f64; 2]> {
    let (c, u, _) = min_rect(ring).unwrap_or_else(|| ([ring[0][0], ring[0][1]], [1., 0.], [1., 1.]));
    let to = to.unwrap_or(c);
    let turn = yaw.map_or(0., |y| (y - heading(u)).to_radians());
    if let Some([w, d]) = size {
        let a = yaw.map_or(heading(u), |y| y).to_radians();
        let (u, v) = ([a.sin(), a.cos()], [-a.cos(), a.sin()]);
        let h = [w / 2., d / 2.];
        return [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .iter()
            .map(|&(x, y)| [to[0] + u[0] * x * h[0] + v[0] * y * h[1], to[1] + u[1] * x * h[0] + v[1] * y * h[1]])
            .collect();
    }
    ring.iter()
        .map(|p| {
            let (x, y) = (p[0] - c[0], p[1] - c[1]);
            [to[0] + x * turn.cos() + y * turn.sin(), to[1] - x * turn.sin() + y * turn.cos()]
        })
        .collect()
}

/// The distance from `(e, n)` to a footprint: 0 inside it, else to its nearest edge.
pub(crate) fn footprint_distance(ring: &[[f64; 2]], e: f64, n: f64) -> f64 {
    if crate::yards::inside(ring, [e, n]) {
        return 0.;
    }
    (0..ring.len()).map(|i| ed::segment_distance(ring[i], ring[(i + 1) % ring.len()], [e, n])).fold(f64::MAX, f64::min)
}

/// The id of footprint `i` of the list a building entry names: its OSM way id when given, else the nearest within `radius`.
fn building_for(footprints: &[Footprint], b: &ed::BuildingEdit) -> Option<usize> {
    if let Some(id) = b.osm {
        return footprints.iter().position(|f| f.id == id);
    }
    let radius = b.radius.unwrap_or(ed::BUILDING_RADIUS);
    footprints
        .iter()
        .enumerate()
        .map(|(i, f)| (i, footprint_distance(&f.ring, b.e, b.n)))
        .filter(|&(_, d)| d <= radius)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The id of the first added building (below any OSM or LiDAR-only id).
pub const ADDED_ID: i64 = -1_000_000;

/// Applies the building entries to the footprints (removals, overrides, additions) and returns the looks by footprint id.
pub fn apply_buildings(
    footprints: &mut Vec<Footprint>,
    edits: &ed::Edits,
    counts: &mut Counts,
) -> HashMap<i64, ed::Style> {
    let mut styles = HashMap::new();
    let mut gone = vec![false; footprints.len()];
    let mut overrides = Vec::new();
    for b in &edits.building_edits {
        match building_for(footprints, b) {
            Some(i) if b.remove => {
                if !std::mem::replace(&mut gone[i], true) {
                    counts.buildings_removed += 1;
                }
            }
            Some(i) => overrides.push((i, b)),
            None => counts.warnings.push(format!(
                "edits: building {} at {:.1}, {:.1} matched nothing{}",
                if b.remove { "removal" } else { "override" },
                b.e,
                b.n,
                b.osm.map_or(format!(" within {} m", b.radius.unwrap_or(ed::BUILDING_RADIUS)), |id| format!(
                    " (OSM way {id})"
                ))
            )),
        }
    }
    for (i, b) in overrides.into_iter().filter(|(i, _)| !gone[*i]) {
        let f = &mut footprints[i];
        if b.to.is_some() || b.yaw.is_some() || b.size.is_some() {
            f.ring = reshape(&f.ring, b.to, b.yaw, b.size);
        }
        if !b.style.is_empty() {
            styles.insert(f.id, b.style.clone());
        }
        counts.buildings_edited += 1;
    }
    let mut at = 0;
    footprints.retain(|_| {
        at += 1;
        !gone[at - 1]
    });
    for (k, b) in edits.building_adds.iter().enumerate() {
        let id = ADDED_ID - k as i64;
        let [w, d] = b.size.unwrap_or([10., 8.]);
        let style = ed::Style {
            eave: b.style.eave.or_else(|| b.style.storeys.is_none().then_some(2. * 2.8)),
            roof: Some(b.style.roof.unwrap_or(ed::Roof::Slate)),
            pitch: Some(b.style.pitch.unwrap_or(35.)),
            walls: Some(b.style.walls.unwrap_or(ed::Walls::Stone)),
            ..b.style.clone()
        };
        styles.insert(id, style);
        footprints.push(Footprint {
            id,
            ring: reshape(&[[0., 0.], [1., 0.], [1., 1.], [0., 1.]], Some([b.e, b.n]), Some(b.yaw), Some([w, d])),
            levels: None,
            height: None,
            roof_shape: None,
            class: Some("house".into()),
            from_lidar: false,
        });
        counts.buildings_added += 1;
    }
    styles
}

/// The edits' hand-drawn fences and walls: wood and concrete posts, wires (steel), pickets and boards (wood), electric fences
/// (tape), bar fences (bars), wall faces by material, and the collision of the posts and walls within
/// [`crate::barriers::COLLIDE_REACH`] of the driveline (wires, pickets, boards, tapes and tubes never).
#[derive(Default)]
pub struct Hand {
    pub wood: Vec<Triangle>,
    pub concrete_posts: Vec<Triangle>,
    pub wire: Vec<Triangle>,
    /// White plastic posts and tapes.
    pub tape: Vec<Triangle>,
    /// Galvanised bar fences' posts and tubes.
    pub bars: Vec<Triangle>,
    /// A rally's barrier tapes and safety nets (their stakes are in `wood`), UVs in metres along and down.
    pub rally_tape: Vec<Triangle>,
    pub net: Vec<Triangle>,
    /// Stone photo faces and their photo coordinates (`drystone`, `mortared_stone`).
    pub stone: Vec<Triangle>,
    pub stone_layers: Vec<Corners>,
    /// Flat faces: concrete walls and rendered walls.
    pub concrete: Vec<Triangle>,
    pub render: Vec<Triangle>,
    pub collision: Vec<Triangle>,
    pub fences: usize,
    pub walls: usize,
}

impl Hand {
    pub fn is_empty(&self) -> bool {
        self.fences == 0 && self.walls == 0
    }
}

/// Draws the edits' fences and walls on `ground`. `clear(e, n)` is the distance outside the paved strip (walls keep
/// [`crate::barriers::CLEARANCE`] from it, a fence post inside it is left out), `reach` the distance to the driveline, `skip` where a
/// fence has no post (side road stubs); collision faces carry surface `wall`.
pub fn hand_barriers(
    edits: &ed::Edits,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    clear: &dyn Fn(f64, f64) -> f64,
    reach: &dyn Fn(f64, f64) -> f64,
    skip: &dyn Fn([f64; 2]) -> bool,
    wall: u32,
) -> Hand {
    use crate::barriers::{self, Infill};
    let mut out = Hand::default();
    let skip = |p: [f64; 2]| skip(p) || clear(p[0], p[1]) < barriers::CLEARANCE;
    for f in edits.fences.iter().filter(|f| f.line.len() >= 2) {
        let (concrete, infill) = match f.kind {
            ed::FenceType::WoodPostWire => (false, Infill::Wires),
            ed::FenceType::ConcretePostWire => (true, Infill::Wires),
            ed::FenceType::Mesh => (false, Infill::Mesh),
            ed::FenceType::Picket => (false, Infill::Pickets),
            ed::FenceType::PostRail => (false, Infill::Rails),
            ed::FenceType::Tape => (false, Infill::Tape),
            ed::FenceType::Bars => (false, Infill::Bars),
            ed::FenceType::RallyTape => (false, Infill::RallyTape),
            ed::FenceType::Net => (false, Infill::Net),
        };
        let d = barriers::pasture_with(
            std::slice::from_ref(&f.line),
            (concrete, f.height.clamp(0.3, 4.), infill),
            ground,
            reach,
            &skip,
            wall,
        );
        if concrete {
            out.concrete_posts.extend(d.post);
        } else {
            out.wood.extend(d.post);
        }
        out.wire.extend(d.steel);
        out.tape.extend(d.tape);
        out.bars.extend(d.bars);
        out.rally_tape.extend(d.rally_tape);
        out.net.extend(d.net);
        out.collision.extend(d.collision);
        out.fences += 1;
    }
    for w in edits.walls.iter().filter(|w| w.line.len() >= 2) {
        let way = Way {
            id: 0,
            kind: Barrier::Wall,
            line: w.line.clone(),
            height: Some(w.height.clamp(0.2, 6.)),
            half: Some((w.thickness / 2.).clamp(0.05, 1.5)),
        };
        let d = barriers::build(&[way], ground, clear, reach, wall, false);
        match w.kind {
            ed::WallType::Drystone | ed::WallType::MortaredStone => {
                out.stone.extend(d.stone);
                out.stone_layers.extend(d.stone_layers);
            }
            ed::WallType::Concrete => out.concrete.extend(d.stone),
            ed::WallType::Rendered => out.render.extend(d.stone),
        }
        out.collision.extend(d.collision);
        out.wood.extend(d.post);
        out.walls += 1;
    }
    out
}

/// The look of a ground patch's drawn cover (linear RGB), by ground kind.
pub fn patch_colour(g: ed::Ground) -> [f32; 4] {
    match g {
        ed::Ground::Gravel => [0.30, 0.27, 0.23, 1.],
        ed::Ground::Dirt => [0.12, 0.08, 0.05, 1.],
        ed::Ground::Lawn => [0.07, 0.11, 0.035, 1.],
        ed::Ground::Pasture => [0.10, 0.13, 0.045, 1.],
    }
}

/// The drawn cover of the patches: 0.5 m cells (1 m and coarser beyond 10 000 cells for a very large polygon) whose centre is inside, [`COVER_LIFT`] over
/// `ground`, none on the paved strip: a cell's corners on it (`clear` under [`COVER_EDGE`]) move out to its edge, so the
/// cover ends along the asphalt and not in half-metre steps. One list per ground kind, in the order gravel, dirt,
/// lawn, pasture.
pub fn patch_cover(
    edits: &ed::Edits,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    clear: &dyn Fn(f64, f64) -> f64,
) -> [Vec<Triangle>; 4] {
    let mut out: [Vec<Triangle>; 4] = Default::default();
    for p in edits.patches.iter().filter(|p| p.polygon.len() >= 3) {
        let (lo, hi) = p.polygon.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), q| {
            (std::array::from_fn(|k| lo[k].min(q[k])), std::array::from_fn(|k| hi[k].max(q[k])))
        });
        let step = 0.5_f64.max(((hi[0] - lo[0]) * (hi[1] - lo[1]) / 10_000.).sqrt());
        let list = &mut out[match p.ground {
            ed::Ground::Gravel => 0,
            ed::Ground::Dirt => 1,
            ed::Ground::Lawn => 2,
            ed::Ground::Pasture => 3,
        }];
        let (nx, ny) = (((hi[0] - lo[0]) / step).ceil() as usize, ((hi[1] - lo[1]) / step).ceil() as usize);
        for i in 0..nx {
            for j in 0..ny {
                let (x0, y0) = (lo[0] + i as f64 * step, lo[1] + j as f64 * step);
                let c = [x0 + step / 2., y0 + step / 2.];
                let corners = [[x0, y0 + step], [x0 + step, y0 + step], [x0 + step, y0], [x0, y0]];
                let inside = corners.iter().any(|q| p.contains(q[0], q[1]));
                if !(inside || p.contains(c[0], c[1])) || corners.iter().all(|q| clear(q[0], q[1]) < COVER_EDGE) {
                    continue;
                }
                let corner = |x: f64, y: f64| {
                    let [x, y] = off_the_strip(clear, on_the_outline(&p.polygon, [x, y], p.contains(x, y)));
                    ground(x, y).map(|z| [x, y, z + COVER_LIFT])
                };
                let (Some(a), Some(b), Some(c2), Some(d)) =
                    (corner(x0, y0 + step), corner(x0 + step, y0 + step), corner(x0 + step, y0), corner(x0, y0))
                else {
                    continue;
                };
                list.extend(crate::deck::quad([a, b, c2, d], [[0.5, 0.5]; 4], [0., 0., 1.], None));
            }
        }
    }
    out
}

/// `q`, a cell's corner, where the cover's edge lies: inside the polygon it stays; outside, it moves to the outline's
/// nearest point and from there [`RAGGED`] out or in, by the corner. Whole 0.5 m cells drew the edge as a saw-tooth
/// (Chevron s3547-3567 left: a gravel patch's edge against the verge).
fn on_the_outline(polygon: &[[f64; 2]], q: [f64; 2], inside: bool) -> [f64; 2] {
    if inside {
        return q;
    }
    let ring = polygon.iter().chain(polygon.first()).copied().collect::<Vec<_>>();
    let nearest = ring.windows(2).fold((f64::MAX, q), |best, w| {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        let t = (((q[0] - w[0][0]) * d[0] + (q[1] - w[0][1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12))
            .clamp(0., 1.);
        let b = [w[0][0] + d[0] * t, w[0][1] + d[1] * t];
        let far = (q[0] - b[0]).hypot(q[1] - b[1]);
        if far < best.0 {
            (far, b)
        } else {
            best
        }
    });
    let (far, b) = nearest;
    let k = RAGGED[0] + (RAGGED[1] - RAGGED[0]) * crate::wear::hash(97, crate::wear::place_seed(q[0], q[1]));
    [b[0] + (q[0] - b[0]) / far.max(1e-9) * k, b[1] + (q[1] - b[1]) / far.max(1e-9) * k]
}

/// A cover's edge lies this far outside its polygon (negative: inside), metres, by the corner: an irregular edge.
const RAGGED: [f64; 2] = [-0.1, 0.25];

/// A patch cover lies this far over the ground (the ground's triangles between a cell's corners rose through it at 3 cm
/// on a sloping apron) and ends this far outside the paved strip.
const COVER_LIFT: f64 = 0.06;
const COVER_EDGE: f64 = 0.05;

/// `p`, moved out to [`COVER_EDGE`] of the paved strip's edge when it lies nearer or on the strip (`clear`: metres outside it).
fn off_the_strip(clear: &dyn Fn(f64, f64) -> f64, p: [f64; 2]) -> [f64; 2] {
    let c = clear(p[0], p[1]);
    if c >= COVER_EDGE {
        return p;
    }
    let slope = [clear(p[0] + 0.1, p[1]) - clear(p[0] - 0.1, p[1]), clear(p[0], p[1] + 0.1) - clear(p[0], p[1] - 0.1)];
    let length = slope[0].hypot(slope[1]);
    if length < 1e-9 {
        return p;
    }
    [p[0] + slope[0] / length * (COVER_EDGE - c), p[1] + slope[1] / length * (COVER_EDGE - c)]
}

/// The loose surface id the patches give the ground at `p` (the last patch wins), `None` where none does.
pub fn patch_surface(edits: &ed::Edits, p: [f64; 2]) -> Option<u8> {
    edits
        .patches
        .iter()
        .rev()
        .filter(|q| q.ground.loose() && q.contains(p[0], p[1]))
        .map(|q| match q.ground {
            ed::Ground::Dirt => crate::yards::DIRT,
            _ => crate::yards::GRAVEL,
        })
        .next()
}

/// A line per placed prop whose footprint lies within [`NEAR`] m of the paved strip or on it, by `clear` (the distance
/// outside the strip).
pub fn warnings(specs: &[Spec], clear: &dyn Fn(f64, f64) -> f64) -> Vec<String> {
    specs
        .iter()
        .filter(|s| s.exact)
        .filter_map(|s| {
            let c = props::footprint(s).into_iter().map(|p| clear(p[0], p[1])).fold(f64::MAX, f64::min);
            (c < NEAR).then(|| {
                let name = props::name(s.kind);
                let at = format!("{:.1}, {:.1}", s.e, s.n);
                if c <= 0. {
                    format!("edits: {name} at {at} stands on the paved strip")
                } else {
                    format!("edits: {name} at {at} is {c:.2} m from the paved strip")
                }
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hand_hedge_implies_its_height() {
        let hedge = |height, trimmed| ed::Hedge {
            line: vec![[0., 0.], [10., 0.], [10., 5.]],
            kind: String::new(),
            height,
            width: 1.2,
            trimmed,
        };
        let edits = ed::Edits { hedges: vec![hedge(1.5, false), hedge(1.2, true)], ..Default::default() };
        let trims = hedge_trims(&edits);
        // A trim a segment: a hedge let grow down to 0.85 of its height, a clipped one level.
        assert_eq!(trims.len(), 4);
        let [lo, hi] = trims[0].range();
        assert!((lo - 1.275).abs() < 1e-9 && hi == 1.5 && !trims[0].trimmed, "{:?}", trims[0]);
        assert_eq!((trims[2].range(), trims[2].trimmed), ([1.2, 1.2], true));
        assert!(trims[0].contains(5., 1.) && !trims[0].contains(5., 2.));
    }

    #[test]
    fn yaw_is_a_compass_heading() {
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12;
        assert!(near(face(0.), [0., 1.]));
        assert!(near(face(90.), [1., 0.]));
        assert!(near(face(180.), [0., -1.]));
        assert!(near(face(-90.), [-1., 0.]));
    }

    #[test]
    fn kinds_map_to_the_props_of_the_hand_list() {
        let sign = ed::Kind::Sign { shape: ed::Shape::Warning, plate: ed::Plate::Yellow, symbol: ed::Symbol::Bend };
        assert_eq!(
            kind(&sign),
            Some(Kind::Sign(Sign {
                shape: props::Shape::Triangle,
                tint: props::Tint::Yellow,
                symbol: props::Symbol::Slash,
                code: None,
            }))
        );
        assert_eq!(kind(&ed::Kind::Chevron { right: true }), Some(Kind::Chevron(true)));
        assert_eq!(kind(&ed::Kind::Lamp), Some(Kind::LampPost));
        assert_eq!(kind(&ed::Kind::Logs { len: 5 }), Some(Kind::Logs(5)));
        assert_eq!(kind(&ed::Kind::PostBox), Some(Kind::Furniture(Furniture::PostBox)));
        assert_eq!(kind(&ed::Kind::Model { id: "x".into(), scale: 1. }), None);
        let bales = ed::Kind::Bales { count: 6, pyramid: true, wrap: ed::Wrap::Straw };
        assert_eq!(kind(&bales), Some(Kind::Bales(Bales { count: 6, pyramid: true, wrap: props::Wrap::Straw })));
    }

    #[test]
    fn discs_drop_trees_and_shrubs_by_class() {
        let at = |e, n, kind| TreePlacement {
            e,
            n,
            ground_z: 0.,
            height: 5.,
            crown_radius: 1.,
            kind,
            fill: false,
            cover: Default::default(),
            species: Default::default(),
            source: crate::trees::Source::Lidar,
            hand_kind: false,
        };
        let mut placements = vec![
            at(0., 0., TreeKind::Conifer),
            at(1., 0., TreeKind::Shrub),
            at(1., 1., TreeKind::Broadleaf),
            at(30., 0., TreeKind::Shrub),
        ];
        let mut edits = ed::Edits::new("TM_test");
        edits.remove.push(ed::Remove { e: 0., n: 0., r: 3., what: vec![ed::Class::Trees, ed::Class::Shrubs] });
        edits.remove.push(ed::Remove { e: 30., n: 0., r: 3., what: vec![ed::Class::Trees] });
        assert_eq!(drop_trees(&mut placements, &edits, &mut Vec::new()), (2, 1));
        assert_eq!(placements.len(), 1);
    }

    #[test]
    fn placed_props_are_exact_and_the_ones_near_the_strip_are_reported() {
        let mut edits = ed::Edits::new("TM_test");
        let mk = |e, n| ed::Prop { e, n, yaw: 90., kind: ed::Kind::Bollard };
        edits.props = vec![mk(0., 0.), mk(0., 0.3), mk(0., 5.)];
        let specs = specs(&edits);
        assert!(specs.iter().all(|s| s.exact && s.face == Some(face(90.))));
        // The strip's edge is at n = 0: the distance outside it is n.
        let w = warnings(&specs, &|_, n| n);
        assert_eq!(w.len(), 2);
        assert!(w[0].contains("on the paved strip") && w[1].contains("m from"));
    }

    fn placement(e: f64, n: f64, kind: TreeKind) -> TreePlacement {
        TreePlacement {
            e,
            n,
            ground_z: 0.,
            height: 5.,
            crown_radius: 1.,
            kind,
            fill: false,
            cover: Default::default(),
            species: Default::default(),
            source: crate::trees::Source::Lidar,
            hand_kind: false,
        }
    }

    #[test]
    fn the_felled_are_the_trees_that_stand_no_more_and_no_shrubs() {
        let before = vec![
            placement(0., 0., TreeKind::Broadleaf),
            placement(10., 0., TreeKind::Conifer),
            placement(20., 0., TreeKind::Shrub),
        ];
        let after = vec![placement(0., 0., TreeKind::Broadleaf), placement(30., 0., TreeKind::Broadleaf)];
        let felled = felled(before, &after);
        assert_eq!(felled.iter().map(|t| t.e).collect::<Vec<_>>(), vec![10.]);
    }

    #[test]
    fn removals_match_added_trees_and_hedge_shrubs_and_discs_drop_adds() {
        // A generated broadleaf, an added 9 m broadleaf ( Bug 1's tree) and a hedge: removals match the additions.
        let mut placements = vec![placement(0., 0., TreeKind::Broadleaf)];
        let edits = ed::Edits::from_json(
            r#"{"version": 2,
            "tree_edits": [
              {"e": 100, "n": 100, "remove": true},
              {"e": 200, "n": 0, "class": "shrub", "remove": true},
              {"e": 300, "n": 300, "kind": "conifer"}],
            "tree_adds": [
              {"e": 100, "n": 100, "kind": "broadleaf", "height": 9, "crown": 3.5},
              {"e": 300, "n": 300, "kind": "broadleaf"}],
            "hedges": [{"line": [[198, 0], [208, 0]], "height": 2.0, "width": 1.0}]}"#,
        )
        .unwrap();
        let mut counts = Counts::default();
        apply_trees(&mut placements, &edits, &|_, _| Some(7.), &mut counts);
        // The add at 100, 100 is removed by its entry (no "matched nothing" warning); the one at 300, 300 is now a
        // conifer; a stood hedge shrub near 200, 0 is removed too.
        assert_eq!((counts.trees_removed, counts.trees_edited, counts.trees_added), (2, 1, 2));
        assert!(counts.warnings.is_empty(), "{:?}", counts.warnings);
        assert!(placements.iter().all(|t| (t.e, t.n) != (100., 100.)));
        assert_eq!(placements.iter().find(|t| t.e == 300.).map(|t| t.kind), Some(TreeKind::Conifer));
        assert!(counts.hedge_shrubs > 5);
        // A removal disc over the remaining add drops it (discs run after the entries).
        let mut discs = ed::Edits::new("t");
        discs.remove.push(ed::Remove { e: 300., n: 300., r: 6., what: vec![ed::Class::Trees] });
        let mut warnings = Vec::new();
        assert_eq!(drop_trees(&mut placements, &discs, &mut warnings), (1, 0));
        assert_eq!(warnings, ["edits: a remove disc takes the hand-added conifer at 300.0, 300.0 (tree_adds)"]);
        assert!(placements.iter().all(|t| t.e != 300.));
        // The generated tree and the hedge row otherwise stand.
        assert!(placements.iter().any(|t| t.e == 0.));
        assert!(counts.hedge_shrubs > placements.iter().filter(|t| t.kind == TreeKind::Shrub).count());
    }

    #[test]
    fn tree_entries_match_by_class_and_position_and_apply_in_order() {
        let mut placements = vec![
            placement(0., 0., TreeKind::Conifer),
            placement(0.5, 0., TreeKind::Shrub),
            placement(10., 0., TreeKind::Broadleaf),
            placement(20., 0., TreeKind::Broadleaf),
            placement(30., 0., TreeKind::Shrub),
        ];
        let edits = ed::Edits::from_json(
            r#"{"version": 2,
            "tree_edits": [
              {"e": 0.2, "n": 0, "kind": "broadleaf", "species": "oak", "height": 20, "crown": 5},
              {"e": 10, "n": 1, "remove": true},
              {"e": 20, "n": 3, "kind": "conifer"},
              {"e": 0, "n": 0, "class": "shrub", "to": [1, 1]}],
            "tree_adds": [{"e": 5, "n": 5, "kind": "conifer"}],
            "hedges": [{"line": [[28, 0], [36, 0]], "height": 2.0, "width": 1.0}]}"#,
        )
        .unwrap();
        let mut counts = Counts::default();
        apply_trees(&mut placements, &edits, &|_, _| Some(7.), &mut counts);
        // The conifer became a 20 m broadleaf; the shrub beside it moved; the broadleaf at 10 is gone; the one at 20 is 3 m
        // from its entry (outside 1.5 m): a warning. The shrub at 30 went under the hedge.
        assert_eq!((counts.trees_removed, counts.trees_edited, counts.trees_added), (1, 2, 1));
        assert_eq!(counts.hedge_dropped, 1);
        assert_eq!(counts.warnings.len(), 1);
        assert!(counts.warnings[0].contains("matched nothing"));
        let first = &placements[0];
        assert_eq!((first.kind, first.height, first.crown_radius), (TreeKind::Broadleaf, 20., 5.));
        assert_eq!((placements[1].e, placements[1].n, placements[1].ground_z), (1., 1., 7.));
        assert!(placements.iter().all(|t| t.e != 10.));
        let hedge: Vec<_> = placements.iter().filter(|t| t.height == 2. && t.kind == TreeKind::Shrub).collect();
        assert_eq!(counts.hedge_shrubs, hedge.len());
        assert!(
            hedge.len() >= 7 && hedge.iter().all(|t| t.crown_radius == 0.5 && t.n == 0. && (28. ..=36.).contains(&t.e))
        );
        let added = placements.iter().find(|t| t.e == 5.).unwrap();
        assert_eq!((added.kind, added.height, added.ground_z), (TreeKind::Conifer, 18., 7.));
        // A kind from a hand entry is marked as such (the draw's re-kinding leaves it); a move alone or a hedge is not.
        assert!(first.hand_kind && added.hand_kind);
        assert!(!placements[1].hand_kind && hedge.iter().all(|t| !t.hand_kind));
    }

    fn footprint(id: i64, x: f64, y: f64, w: f64, d: f64) -> Footprint {
        Footprint {
            id,
            ring: vec![[x, y], [x + w, y], [x + w, y + d], [x, y + d]],
            levels: None,
            height: None,
            roof_shape: None,
            class: None,
            from_lidar: false,
        }
    }

    #[test]
    fn a_building_is_reshaped_moved_turned_and_sized() {
        let ring = footprint(1, 0., 0., 10., 6.).ring;
        let moved = reshape(&ring, Some([100., 200.]), None, None);
        let c = moved.iter().fold([0.; 2], |c, p| [c[0] + p[0] / 4., c[1] + p[1] / 4.]);
        assert!((c[0] - 100.).abs() < 1e-9 && (c[1] - 200.).abs() < 1e-9);
        assert!((moved[1][0] - moved[0][0] - 10.).abs() < 1e-9);
        // The long side runs east (heading 90); turned to heading 0 it runs north.
        let turned = reshape(&ring, None, Some(0.), None);
        assert!((turned[1][0] - turned[0][0]).abs() < 1e-9 && (turned[1][1] - turned[0][1]).hypot(0.) > 9.9);
        // A size makes a rectangle whose `w` side runs along the yaw.
        let sized = reshape(&ring, Some([0., 0.]), Some(90.), Some([12., 4.]));
        assert!((sized[1][0] - sized[0][0] - 12.).abs() < 1e-9 && (sized[1][1] - sized[0][1]).abs() < 1e-9);
        assert!((ring_area(&sized) - 48.).abs() < 1e-9);
    }

    fn ring_area(r: &[[f64; 2]]) -> f64 {
        crate::osm::area(r)
    }

    #[test]
    fn building_entries_match_by_position_or_osm_id_and_add_in_order() {
        let mut fps =
            vec![footprint(11, 0., 0., 10., 6.), footprint(12, 50., 0., 8., 8.), footprint(-1, 90., 0., 5., 5.)];
        let edits = ed::Edits::from_json(
            r##"{"version": 2,
            "building_edits": [
              {"e": 5, "n": 3, "to": [5, 40], "roof": "terracotta", "pitch": 30},
              {"e": 62, "n": 4, "remove": true},
              {"e": 200, "n": 0, "remove": true},
              {"e": 0, "n": 0, "osm": 12, "walls": "render", "colour": "#aabbcc"},
              {"e": 0, "n": 0, "osm": 999, "remove": true}],
            "building_adds": [{"e": 30, "n": 30, "yaw": 90, "size": [12, 6], "walls": "brick"}]}"##,
        )
        .unwrap();
        let mut counts = Counts::default();
        let styles = apply_buildings(&mut fps, &edits, &mut counts);
        // 62, 4 is 4 m from the second footprint's edge (x = 58): inside the radius, so it is removed, and the OSM-id entry
        // for it finds nothing left to style (its override matched before the removal, then skipped).
        assert_eq!((counts.buildings_removed, counts.buildings_edited, counts.buildings_added), (1, 1, 1));
        assert_eq!(counts.warnings.len(), 2);
        assert_eq!(fps.len(), 3);
        assert_eq!(fps[0].ring[0][1], 37.);
        assert_eq!(styles[&11].roof, Some(ed::Roof::Terracotta));
        assert!(!styles.contains_key(&12));
        let added = fps.last().unwrap();
        assert_eq!(added.id, ADDED_ID);
        assert!((ring_area(&added.ring) - 72.).abs() < 1e-9);
        let look = &styles[&ADDED_ID];
        assert_eq!(
            (look.walls, look.roof, look.pitch, look.eave),
            (Some(ed::Walls::Brick), Some(ed::Roof::Slate), Some(35.), Some(5.6))
        );
    }

    #[test]
    fn discs_cut_fence_wall_and_rail_lines_by_class() {
        let mut edits = ed::Edits::new("t");
        edits.remove.push(ed::Remove { e: 10., n: 0., r: 2., what: vec![ed::Class::Walls] });
        edits.remove.push(ed::Remove { e: 0., n: 0., r: 5., what: vec![ed::Class::Trees] });
        let line = [[0., 0.], [20., 0.]];
        let walls = clip_line(&line, &edits, ed::Class::Walls);
        assert_eq!(walls.len(), 2);
        assert!((walls[0].last().unwrap()[0] - 8.).abs() < 0.3 && (walls[1][0][0] - 12.).abs() < 0.3);
        assert_eq!(clip_line(&line, &edits, ed::Class::Fences), vec![line.to_vec()]);
        let way = |kind| Way { id: 1, kind, line: line.to_vec(), height: None, half: None };
        let out = clip_ways(vec![way(Barrier::Wall), way(Barrier::Fence), way(Barrier::Hedge)], &edits);
        assert_eq!(
            out.iter().map(|w| w.kind).collect::<Vec<_>>(),
            [Barrier::Wall, Barrier::Wall, Barrier::Fence, Barrier::Hedge]
        );
        edits.remove[0].r = 30.;
        assert!(clip_line(&line, &edits, ed::Class::Walls).is_empty());
    }

    #[test]
    fn hand_fences_and_walls_draw_and_collide_by_the_road_rule() {
        let edits = ed::Edits::from_json(
            r#"{"version": 2,
            "fences": [{"line": [[0, 5], [20, 5]]}, {"line": [[0, 40], [20, 40]], "type": "picket", "height": 1.0},
                       {"line": [[0, 6], [10, 6]], "type": "mesh", "height": 1.8}],
            "walls": [{"line": [[0, 8], [15, 8]], "type": "concrete", "height": 1.8, "thickness": 0.6},
                      {"line": [[0, 60], [15, 60]], "type": "drystone"}]}"#,
        )
        .unwrap();
        let ground = |_: f64, _: f64| Some(10.);
        // The road runs along n = 0: the driveline is `n` away, the strip's edge 2 m closer.
        let hand = hand_barriers(&edits, &ground, &|_, n| n - 2., &|_, n| n, &|_| false, 7);
        assert_eq!((hand.fences, hand.walls), (3, 2));
        assert!(!hand.wood.is_empty() && !hand.wire.is_empty() && !hand.concrete.is_empty() && !hand.stone.is_empty());
        assert!(hand.concrete_posts.is_empty() && hand.render.is_empty());
        assert_eq!(hand.stone.len(), hand.stone_layers.len());
        // Collision: the posts and the concrete wall within 15 m of the road, not the far fence or the far wall.
        assert!(hand.collision.iter().all(|t| t.material == Some(7) && t.pos.iter().all(|p| p[1] < 16.)));
        let near = hand.collision.iter().filter(|t| t.pos.iter().all(|p| (p[1] - 8.).abs() < 0.4)).count();
        assert!(near >= 10, "{near}");
        // The wall is 0.6 m thick: its faces stand 0.3 m either side of the line.
        assert!(hand.concrete.iter().any(|t| t.pos.iter().all(|p| (p[1] - 8.3).abs() < 1e-9 || p[2] > 11.7)));
        // A post inside the strip's clearance is left out.
        let inside = hand_barriers(&edits, &ground, &|_, n| n - 6., &|_, n| n, &|_| false, 7);
        assert!(inside.wood.len() < hand.wood.len());
    }

    #[test]
    fn post_rail_and_tape_fences_draw_their_posts_boards_and_tapes() {
        let edits = ed::Edits::from_json(
            r#"{"version": 2, "fences": [{"line": [[0, 5], [20, 5]], "type": "post_rail"},
                {"line": [[0, 9], [20, 9]], "type": "tape", "height": 1.5}]}"#,
        )
        .unwrap();
        let ground = |_: f64, _: f64| Some(10.);
        let hand = hand_barriers(&edits, &ground, &|_, n| n - 2., &|_, n| n, &|_| false, 7);
        assert!(hand.wire.is_empty() && !hand.wood.is_empty() && !hand.tape.is_empty());
        // The top board's top is the fence's height; the tape posts stand 1.05 m whatever `height` says.
        let top = |ts: &[Triangle]| ts.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MIN, f64::max);
        assert!((top(&hand.wood) - 11.2).abs() < 0.05, "{}", top(&hand.wood));
        assert!(top(&hand.tape) <= 11.06, "{}", top(&hand.tape));
        // Posts collide (within 15 m of the road), boards and tapes never: every collision face is a post's.
        let posts = |n: f64| hand.collision.iter().filter(|t| t.pos.iter().all(|p| (p[1] - n).abs() < 0.1)).count();
        assert!(posts(5.) > 0 && posts(9.) > 0 && posts(5.) + posts(9.) == hand.collision.len());
    }

    #[test]
    fn rally_tapes_and_nets_draw_on_stakes_that_never_collide() {
        let edits = ed::Edits::from_json(
            r#"{"version": 2, "fences": [{"line": [[0, 5], [20, 5]], "type": "rally_tape", "height": 2},
                {"line": [[0, 9], [10, 9]], "type": "net"}]}"#,
        )
        .unwrap();
        let ground = |_: f64, _: f64| Some(10.);
        let hand = hand_barriers(&edits, &ground, &|_, n| n - 2., &|_, n| n, &|_| false, 7);
        assert!(hand.collision.is_empty() && !hand.wood.is_empty() && hand.wire.is_empty());
        // Stakes stand at most 1.2 m; the tape hangs from 0.15 m under their tops, sagging a few centimetres.
        let top = |ts: &[Triangle]| ts.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MIN, f64::max);
        assert!(top(&hand.wood) <= 11.2 + 1e-9, "{}", top(&hand.wood));
        assert!((top(&hand.rally_tape) - (11.05 + 0.075)).abs() < 1e-9, "{}", top(&hand.rally_tape));
        // Five stakes 5 m apart: four spans of two halves, both faces; the stripes' `u` runs on in metres to 20.
        assert_eq!(hand.rally_tape.len(), 4 * 2 * 2 * 2);
        let u = hand.rally_tape.iter().flat_map(|t| t.uv).map(|uv| uv[0]).fold(f32::MIN, f32::max);
        assert!((u - 20.).abs() < 0.01, "{u}");
        // The net: stakes every 2.5 m, the mesh from 0.05 m to 1.05 m, `v` in metres down from its top.
        assert_eq!(hand.net.len(), 4 * 2 * 2 * 2);
        let lo = hand.net.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MAX, f64::min);
        assert!((lo - 10.05).abs() < 1e-9 && (top(&hand.net) - 11.05).abs() < 1e-9);
        assert!(hand.net.iter().flat_map(|t| t.uv).all(|uv| (0. ..=1.01).contains(&uv[1])));
    }

    #[test]
    fn rally_ids_draw_in_code_and_other_models_from_the_index() {
        let rally = ed::Kind::Model { id: "rally/crowd_20".into(), scale: 1. };
        assert_eq!(kind(&rally), Some(Kind::Rally(crate::rally::Item::Crowd(20))));
        assert_eq!(kind(&ed::Kind::Model { id: "rally/nothing".into(), scale: 1. }), None);
        let mut edits = ed::Edits::new("t");
        for id in ["rally/arrow_left", "polyhaven/barrel_01"] {
            edits.props.push(ed::Prop { e: 0., n: 0., yaw: 0., kind: ed::Kind::Model { id: id.into(), scale: 1. } });
        }
        assert_eq!(specs(&edits).len(), 1);
        assert_eq!(models(&edits).iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["polyhaven/barrel_01"]);
    }

    #[test]
    fn bar_fences_draw_round_posts_and_five_tubes_to_their_height() {
        let edits =
            ed::Edits::from_json(r#"{"version": 2, "fences": [{"line": [[0, 5], [9, 5]], "type": "bars"}]}"#).unwrap();
        let ground = |_: f64, _: f64| Some(10.);
        let hand = hand_barriers(&edits, &ground, &|_, n| n - 2., &|_, n| n, &|_| false, 7);
        assert!(hand.wire.is_empty() && hand.wood.is_empty() && !hand.bars.is_empty());
        let zs = |ts: &[Triangle]| ts.iter().flat_map(|t| t.pos).map(|p| p[2]).collect::<Vec<_>>();
        // The top tube's top is the default 1.2 m; the lowest tube's foot about 0.25 m (centre less its radius).
        let top = zs(&hand.bars).into_iter().fold(f64::MIN, f64::max);
        assert!((top - 11.2).abs() < 0.01, "{top}");
        // Four capped 8-sided posts (0, 3, 6, 9 m) and three spans of five open 6-sided tubes.
        assert_eq!(hand.bars.len(), 4 * 8 * 4 + 3 * 5 * 6 * 2, "{}", hand.bars.len());
        // The posts collide as a wire fence's do, the tubes never: every collision face stands at a post.
        let at_post = |x: f64| [0., 3., 6., 9.].iter().any(|q| (x - q).abs() <= 0.08);
        assert!(!hand.collision.is_empty() && hand.collision.iter().all(|t| t.pos.iter().all(|p| at_post(p[0]))));
    }

    #[test]
    fn patches_cover_their_polygon_off_the_strip_and_loose_ones_name_a_surface() {
        let edits = ed::Edits::from_json(
            r#"{"version": 2, "patches": [
                {"polygon": [[0, 2], [10, 2], [10, 12], [0, 12]], "ground": "gravel"},
                {"polygon": [[20, 2], [30, 2], [30, 12], [20, 12]], "ground": "lawn"},
                {"polygon": [[5, 5], [7, 5], [7, 7], [5, 7]], "ground": "dirt"}]}"#,
        )
        .unwrap();
        let cover = patch_cover(&edits, &|_, _| Some(3.), &|_, n| n - 4.);
        // A slanted edge: the cells it crosses end on the outline, within RAGGED of it, irregularly (whole cells: a
        // saw-tooth, corners up to 0.35 m out).
        let slanted = ed::Edits::from_json(
            r#"{"version": 2, "patches": [{"polygon": [[0, 10], [10, 0], [20, 10], [10, 20]], "ground": "gravel"}]}"#,
        )
        .unwrap();
        let ragged = patch_cover(&slanted, &|_, _| Some(0.), &|_, _| 10.);
        let poly = &slanted.patches[0];
        let out: Vec<f64> = ragged[0]
            .iter()
            .flat_map(|t| t.pos)
            .filter(|p| !poly.contains(p[0], p[1]))
            .map(|p| crate::trees::distance_to(&[[0., 10.], [10., 0.], [20., 10.], [10., 20.], [0., 10.]], p[0], p[1]))
            .collect();
        assert!(out.iter().all(|d| *d <= RAGGED[1] + 1e-9), "{:?}", out.iter().fold(0f64, |a, b| a.max(*b)));
        assert!(out.iter().any(|d| *d > 0.15) && out.iter().any(|d| *d < 0.05));
        // Gravel: cells (0.5 m) of the 10 x 10 polygon with a corner off the strip (n over 4): 20 x 16 cells, two
        // triangles each, and the row at the strip's edge begins 5 cm off it.
        assert_eq!((cover[0].len(), cover[2].len(), cover[3].len()), (20 * 16 * 2, 20 * 16 * 2, 0));
        assert!(cover[0].iter().all(|t| t.pos.iter().all(|p| (p[2] - 3.06).abs() < 1e-9 && p[1] >= 4.05 - 1e-9)));
        assert!(cover[0].iter().any(|t| t.pos.iter().any(|p| (p[1] - 4.05).abs() < 1e-9)));
        assert_eq!(patch_surface(&edits, [1., 3.]), Some(crate::yards::GRAVEL));
        assert_eq!(patch_surface(&edits, [6., 6.]), Some(crate::yards::DIRT));
        assert_eq!(patch_surface(&edits, [25., 5.]), None);
        assert_eq!(patch_surface(&edits, [50., 5.]), None);
    }

    #[test]
    fn library_models_go_to_propmodel_not_the_procedural_props() {
        let mut edits = ed::Edits::new("TM_test");
        edits.props.push(ed::Prop {
            e: 1.,
            n: 2.,
            yaw: 30.,
            kind: ed::Kind::Model { id: "polyhaven/x".into(), scale: 1.5 },
        });
        edits.props.push(ed::Prop { e: 0., n: 0., yaw: 0., kind: ed::Kind::Marker });
        assert_eq!(specs(&edits).len(), 1);
        assert_eq!(
            models(&edits),
            [propmodel::Placed { id: "polyhaven/x".into(), e: 1., n: 2., yaw: 30., scale: 1.5 }]
        );
    }
}
