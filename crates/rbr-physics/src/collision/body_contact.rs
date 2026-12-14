//! The body-against-entity contacts: the point, edge and pair walks over the grids, generic over the store.

use super::grid_contact::{self as collide_big, ContactKind};
use super::grid_edge::EdgeEdgeHit;
use super::layout::body_contacts::{grid_walk_frame, pair_walk_frame, GridWalkFrame, PairWalkFrame};
use super::layout::collide_hosts::{GridContactHost, PairContactHost};
use super::store::CollisionStore;
use crate::math::vec::{Vec3, Vec4};

const WORLD_POINT_CONTACTS: u32 = 4;
const WORLD_EDGE_CONTACTS: u32 = 8;
/// The flag (0x40) that sends the point walk through the other entity's query slot; a negative flags byte takes
/// the init path instead.
const ENTITY_SLOT_QUERY: u8 = 0x40;

/// A frame vector slot some of whose lanes the walk writes and whose others it leaves as the stack has them: the
/// value once written (lane w kept through the writes of the other three), else read from the image at its first
/// partial write.
#[derive(Default)]
struct Held(Option<Vec4>);

impl Held {
    /// The slot at `at` with `xyz` written to its first three lanes.
    fn set_xyz<S: CollisionStore>(&mut self, store: &S, at: u32, xyz: Vec3) -> Vec4 {
        let w = self.0.map_or_else(|| store.f32(at + 12), |held| held.w);
        let value = xyz.extend(w);
        self.0 = Some(value);
        value
    }
}

/// The grid walk's vectors that live across contacts: this grid's centre and the other grid's centre (`from` and
/// `back`), and the slots the probes write in part.
struct Walk {
    from: Vec4,
    back: Vec4,
    dir: Held,
    point_mid: Held,
    edge_mid: Held,
}

/// Contacts of the body `this` against the entity `other`: this body's grid goes into the other entity's frame.
/// With point contacts on and the other queryable through its slot (or gridless), each grid point is tested through
/// that slot; else the other's grid is copied and, with point contacts on, each grid point is paired with the grid's
/// centre, then each grid edge when no point hit and edge contacts are on. Appends the events to `list`; returns 1
/// when it appended an event.
pub fn grid_contacts<S: CollisionStore>(
    host: &mut impl GridContactHost,
    store: &mut S,
    this: u32,
    matrix: u32,
    other: u32,
    list: u32,
    sp: u32,
) -> u32 {
    let f = grid_walk_frame(sp);
    let grid = f.at(GridWalkFrame::GRID);
    host.ray_seeds(grid);
    if (store.entity_flags(other) as i8) < 0 {
        let result = host.collide_init(other, this, list);
        host.ray_clear(grid);
        return result;
    }
    if host.grid_active(other) == 0 {
        host.ray_clear(grid);
        return 0;
    }
    let transform = host.transform(other);
    host.fetch_y(f.call_sp(3), matrix, grid, transform);
    let from = store.vec4(store.grid_centre(grid));
    if store.world_flags() & WORLD_POINT_CONTACTS != 0
        && (store.entity_flags(other) & ENTITY_SLOT_QUERY != 0 || host.grid(other) == 0)
    {
        // The slot's descriptors point at the centre: it is in the frame.
        store.store_vec4(f.at(GridWalkFrame::FROM), from);
        let result = slot_contacts(host, store, &f, this, other, list);
        host.ray_clear(grid);
        return result;
    }
    // The pushes interleave with the calls: the first transform is the grid copy's last argument.
    let other_grid = f.at(GridWalkFrame::OTHER_GRID);
    let last = host.transform(other);
    let middle = host.transform(other);
    let src = host.grid(other);
    host.grid_copy(f.call_sp(4), other_grid, src, middle, last);
    let back = store.vec4(store.grid_centre(other_grid));
    let mut walk = Walk { from, back, dir: Held::default(), point_mid: Held::default(), edge_mid: Held::default() };
    let away = host.active(other) != 0 || host.active(this) == 0;
    let mut result = 0;
    if store.world_flags() & WORLD_POINT_CONTACTS != 0 {
        let n = u32::from(store.grid_edge_count(grid));
        for i in 0..n {
            result |= point_contact(host, store, &f, &mut walk, this, other, list, i, away);
        }
        if result != 0 {
            host.ray_clear(other_grid);
            host.ray_clear(grid);
            return result;
        }
    }
    if store.world_flags() & WORLD_EDGE_CONTACTS != 0 {
        if store.grid_status_flag(other_grid) & 2 != 0
            || store.grid_edge_count(other_grid) == 0
            || store.grid_edge_count(grid) == 0
        {
            host.ray_clear(other_grid);
            host.ray_clear(grid);
            return 0;
        }
        let m = u32::from(store.grid_pair_count(grid));
        for i in 0..m {
            result |= edge_contact(host, store, &f, &mut walk, this, other, list, i, away);
        }
    }
    host.ray_clear(other_grid);
    host.ray_clear(grid);
    result
}

/// The walk through the other entity's query slot: each grid point against the grid's centre. A hit's point goes
/// into this body's frame and becomes a point event.
fn slot_contacts<S: CollisionStore>(
    host: &mut impl GridContactHost,
    store: &mut S,
    f: &GridWalkFrame,
    this: u32,
    other: u32,
    list: u32,
) -> u32 {
    let grid = f.at(GridWalkFrame::GRID);
    let (desc_a, desc_b) = (f.at(GridWalkFrame::DESC_A), f.at(GridWalkFrame::DESC_B));
    let transform = host.transform(other);
    host.combine(f.call_sp(3), desc_a, f.at(GridWalkFrame::FROM), transform);
    let n = u32::from(store.grid_edge_count(grid));
    let mut result = 0;
    for i in 0..n {
        let transform = host.transform(other);
        host.combine_twin(f.call_sp(3), desc_b, store.grid_edge(grid, i), transform);
        let Some([hit, normal]) = host.contact_query(f.call_sp(9), other, [desc_a, desc_b]) else {
            continue;
        };
        let transform = host.transform(this);
        let at = host.fetch_x(f.call_sp(3), desc_b, f.at(GridWalkFrame::AT), transform);
        let event = host.make_event(f.call_sp(10), ContactKind::Point, hit, this, other, at, normal);
        let (first, second) = store.event_sample_slots(event);
        host.vertex_sample(f.at(GridWalkFrame::GRID), i, first, second);
        host.append(list, event);
        result = 1;
    }
    result
}

/// The point contact for grid point `i`: the edge test from the grid's centre to the point. When the reverse test
/// hits too, the contact moves to the midpoint of the two hits and is probed again along the flat direction; else
/// it stays at the point. Returns 1 for an event.
#[allow(clippy::too_many_arguments)]
fn point_contact<S: CollisionStore>(
    host: &mut impl GridContactHost,
    store: &mut S,
    f: &GridWalkFrame,
    walk: &mut Walk,
    this: u32,
    other: u32,
    list: u32,
    i: u32,
    away: bool,
) -> u32 {
    let point = store.vec4(store.grid_edge(f.at(GridWalkFrame::GRID), i));
    let Some(first) = edge_test(host, f, walk.from, point) else {
        return 0;
    };
    let (mut hit, mut normal) = (first.point, first.normal);
    let at = if let Some(reverse) = edge_test(host, f, point, walk.from) {
        let mid_at = f.at(GridWalkFrame::DESC_B);
        let Some(probed) =
            probe(host, store, f, walk, Mid::Point(mid_at), first.point, reverse.point, away, ContactKind::Point)
        else {
            return 0;
        };
        (hit, normal) = (probed.hit, probed.normal);
        probed.mid
    } else {
        point
    };
    let this_transform = host.transform(this);
    let transform = host.transform(other);
    let at = host.compose(transform, at, this_transform, f.at(GridWalkFrame::AT));
    (hit, normal) = to_world(host, store, f, other, hit, normal);
    let event = host.make_event(f.call_sp(10), ContactKind::Point, hit, this, other, at, normal);
    let (first, second) = store.event_sample_slots(event);
    host.vertex_sample(f.at(GridWalkFrame::GRID), i, first, second);
    host.append(list, event);
    1
}

/// The edge contact for grid edge record `i`: edge tests along the edge both ways, then the probe from the midpoint
/// of the hits. The event is at the midpoint, sampled at the hit's edge ratio. Returns 1 for an event.
#[allow(clippy::too_many_arguments)]
fn edge_contact<S: CollisionStore>(
    host: &mut impl GridContactHost,
    store: &mut S,
    f: &GridWalkFrame,
    walk: &mut Walk,
    this: u32,
    other: u32,
    list: u32,
    i: u32,
    away: bool,
) -> u32 {
    let grid = f.at(GridWalkFrame::GRID);
    let [first, second, ..] = store.grid_pair(grid, i);
    let (start, end) = (store.grid_edge(grid, u32::from(first)), store.grid_edge(grid, u32::from(second)));
    let (start, end) = (store.vec4(start), store.vec4(end));
    let Some(forward) = edge_test(host, f, start, end) else {
        return 0;
    };
    let Some(reverse) = edge_test(host, f, end, start) else {
        return 0;
    };
    let mid_at = f.at(GridWalkFrame::EDGE_MID);
    let Some(probed) =
        probe(host, store, f, walk, Mid::Edge(mid_at), forward.point, reverse.point, away, ContactKind::Edge)
    else {
        return 0;
    };
    let span = host.sub(end, start);
    let edge_length = span.xyz().length3();
    let span = host.sub(probed.hit, start);
    let hit_length = span.xyz().length3();
    let ratio = collide_big::edge_ratio(edge_length, hit_length);
    let transform = host.transform(other);
    let hit = host.compose(transform, probed.hit, store.frame_root(), f.at(GridWalkFrame::HIT));
    let this_transform = host.transform(this);
    let transform = host.transform(other);
    let mid = host.compose(transform, probed.mid, this_transform, mid_at);
    walk.edge_mid.0 = Some(mid);
    let transform = host.transform(other);
    let normal = host.compose_normal(transform, probed.normal, store.frame_root(), f.at(GridWalkFrame::NORMAL));
    let event = host.make_event(f.call_sp(10), ContactKind::Edge, hit, this, other, mid, normal);
    let (first, second) = store.event_sample_slots(event);
    host.edge_sample(f.at(GridWalkFrame::GRID), i, ratio, first, second);
    host.append(list, event);
    1
}

/// One edge test on the other entity's grid: the hit, with its normal and material.
fn edge_test(host: &mut impl GridContactHost, f: &GridWalkFrame, from: Vec4, to: Vec4) -> Option<EdgeEdgeHit> {
    host.edge_edge(f.at(GridWalkFrame::OTHER_GRID), from, to.xyz())
}

/// The probe's midpoint slot: the point walk's (the second descriptor's) or the edge walk's, with its address.
#[derive(Clone, Copy)]
enum Mid {
    Point(u32),
    Edge(u32),
}

/// A probe's hit, its normal (the probe direction with its plane offset through the hit) and the midpoint.
struct Probed {
    hit: Vec4,
    normal: Vec4,
    mid: Vec4,
}

/// The midpoint of the two hits to `mid`, the normalised probe direction, and the probe edge test from
/// `mid + dir` back to `mid`. On a hit, the normal is the direction with its plane offset through the new hit. `None`
/// when the probe misses.
#[allow(clippy::too_many_arguments)]
fn probe<S: CollisionStore>(
    host: &mut impl GridContactHost,
    store: &mut S,
    f: &GridWalkFrame,
    walk: &mut Walk,
    mid: Mid,
    hit: Vec4,
    reverse: Vec4,
    away: bool,
    kind: ContactKind,
) -> Option<Probed> {
    let centre = collide_big::midpoint(hit.xyz(), reverse.xyz());
    let mid = match mid {
        Mid::Point(at) => walk.point_mid.set_xyz(store, at, centre),
        Mid::Edge(at) => walk.edge_mid.set_xyz(store, at, centre),
    };
    let direction = collide_big::probe_direction(centre, walk.back.xyz(), walk.from.xyz(), away, kind);
    let dir = walk.dir.set_xyz(store, f.at(GridWalkFrame::DIR), direction);
    let dir = host.normalize(dir);
    walk.dir.0 = Some(dir);
    let probe = host.add(mid, dir);
    let hit = edge_test(host, f, probe, mid)?.point;
    let normal = dir.xyz().extend(collide_big::plane_offset(dir.xyz(), hit.xyz()));
    Some(Probed { hit, normal, mid })
}

/// A point contact's hit and normal through the other entity's transform into the world.
fn to_world<S: CollisionStore>(
    host: &mut impl GridContactHost,
    store: &mut S,
    f: &GridWalkFrame,
    other: u32,
    hit: Vec4,
    normal: Vec4,
) -> (Vec4, Vec4) {
    let transform = host.transform(other);
    let hit = host.compose(transform, hit, store.frame_root(), f.at(GridWalkFrame::HIT));
    let transform = host.transform(other);
    let normal = host.compose_normal(transform, normal, store.frame_root(), f.at(GridWalkFrame::NORMAL));
    (hit, normal)
}

/// Contacts of the body `this` against the entity `other`: this body's grid is fetched twice (through `a` and
/// through `b`) and the other's grid is copied. Each of this body's edge pairs whose edge meets the box where the
/// grids overlap is pair-tested. Appends the events to `list`; returns 1 when it appended an event.
#[allow(clippy::too_many_arguments)]
pub fn pair_contacts<S: CollisionStore>(
    host: &mut impl PairContactHost,
    store: &mut S,
    this: u32,
    a: u32,
    b: u32,
    other: u32,
    list: u32,
    sp: u32,
) -> u32 {
    let f = pair_walk_frame(sp);
    let (grid_a, grid_b) = (f.at(PairWalkFrame::GRID_A), f.at(PairWalkFrame::GRID_B));
    host.ray_seeds(grid_a);
    host.ray_seeds(grid_b);
    let src = host.grid(other);
    let transform = host.second_transform(other);
    host.fetch_y(f.call_sp(3), a, grid_a, transform);
    let transform = host.transform(other);
    host.fetch_y(f.call_sp(3), b, grid_b, transform);
    if store.body_grid(this) == 0 || src == 0 || store.grid_edge_count(src) == 0 || store.grid_edge_count(grid_a) == 0 {
        host.ray_clear(grid_b);
        host.ray_clear(grid_a);
        return 0;
    }
    // The pushes interleave with the calls: the first transform is the grid copy's last argument.
    let other_grid = f.at(PairWalkFrame::OTHER_GRID);
    let last = host.transform(other);
    let middle = host.transform(other);
    host.grid_copy(f.call_sp(4), other_grid, src, middle, last);
    let overlap = overlap_box(store, &f);
    let grid = store.body_grid(this);
    let pairs = store.grid_pair_count(grid);
    let mut result = 0;
    for i in 0..u32::from(pairs) {
        result |= pair_contact(host, store, &f, &overlap, this, other, list, i);
    }
    host.ray_clear(other_grid);
    host.ray_clear(grid_b);
    host.ray_clear(grid_a);
    result
}

/// The overlap box's centre and half extent.
struct Overlap {
    centre: Vec4,
    half: Vec4,
}

/// The overlap box: the join of the two fetched grids' boxes, met with the other grid's box, as its centre and half
/// extent. The lanes w of both are the frame's words, which nothing writes.
fn overlap_box<S: CollisionStore>(store: &S, f: &PairWalkFrame) -> Overlap {
    let (a_lo, a_hi) = store.grid_corners(f.at(PairWalkFrame::GRID_A));
    let (b_lo, b_hi) = store.grid_corners(f.at(PairWalkFrame::GRID_B));
    let (other_lo, other_hi) = store.grid_corners(f.at(PairWalkFrame::OTHER_GRID));
    let union_lo = store.vec4(a_lo).min_lanes(store.vec4(b_lo));
    let union_hi = store.vec4(a_hi).max_lanes(store.vec4(b_hi));
    let lo = store.vec4(other_lo).max_lanes(union_lo);
    let hi = store.vec4(other_hi).min_lanes(union_hi);
    let (centre, half) = collide_big::overlap_centre_half(
        lo,
        hi,
        store.f32(f.at(PairWalkFrame::CENTRE_W)),
        store.f32(f.at(PairWalkFrame::HALF_W)),
    );
    Overlap { centre, half }
}

/// Edge pair `i`: its edge against the overlap box, then the pair test on the other grid with the edge through `a`
/// and through `b`. A hit and its normal go into the world through the other's transform; the contact point into this
/// body's frame. The event takes the grid's two flag bytes, which are cleared. Returns 1 for an event.
#[allow(clippy::too_many_arguments)]
fn pair_contact<S: CollisionStore>(
    host: &mut impl PairContactHost,
    store: &mut S,
    f: &PairWalkFrame,
    overlap: &Overlap,
    this: u32,
    other: u32,
    list: u32,
    i: u32,
) -> u32 {
    let (grid_a, grid_b) = (f.at(PairWalkFrame::GRID_A), f.at(PairWalkFrame::GRID_B));
    let [b0, b1, ..] = store.grid_pair(grid_b, i);
    let (from, to) = (store.grid_edge(grid_b, u32::from(b0)), store.grid_edge(grid_b, u32::from(b1)));
    let (from, to) = (store.vec4(from), store.vec4(to));
    if !crate::collision::overlap::segment_overlaps_box(from, to, overlap.centre, overlap.half) {
        return 0;
    }
    let [a0, a1, ..] = store.grid_pair(grid_a, i);
    let ends =
        [store.grid_edge(grid_a, u32::from(a0)), store.grid_edge(grid_a, u32::from(a1))].map(|at| store.vec4(at));
    let (t, found) = host.edge_pair(f.at(PairWalkFrame::OTHER_GRID), [ends[0], ends[1], from, to]);
    let Some([hit, normal]) = found else {
        return 0;
    };
    let identity = store.frame_root();
    let transform = host.transform(other);
    let hit = host.compose(transform, hit, identity, f.at(PairWalkFrame::HIT));
    let identity = store.frame_root();
    let transform = host.transform(other);
    let normal = host.compose_normal(transform, normal, identity, f.at(PairWalkFrame::NORMAL));
    let this_transform = host.transform(this);
    let at = host.compose(store.frame_root(), hit, this_transform, f.at(PairWalkFrame::AT));
    let event = host.pair_event(f.call_sp(10), hit, t.to_bits(), this, other, at, normal);
    let (flag_low, flag_high) = store.take_body_grid_flags(this);
    store.store_event_samples(event, flag_high, flag_low);
    host.append(list, event);
    1
}
