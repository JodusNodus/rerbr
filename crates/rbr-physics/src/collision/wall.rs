//! The brake walls: the quadtree queries and the wall probes, generic over the store. The geometry is
//! `brake_wall`; the hosts are in `layout/wall_tree.rs`.

use super::brake_wall::{self, segment_hit, SegmentHit};
use super::grid_copy::ContactEnd;
use super::layout::wall_tree::{RaycastCalls, WallEndsHost, WallQueryHost};
use super::layout::ContactRecord;
use super::store::CollisionStore;

/// The query shape: a point, or a box (its centre and half extents).
#[derive(Clone, Copy)]
enum Shape {
    Point([f32; 2]),
    Box([f32; 4]),
}

/// The leaf nodes the shape meets, in the walk's order.
fn query<S: CollisionStore>(store: &S, wall: u32, shape: Shape) -> Vec<u32> {
    let mut stack = [0u32; 257];
    stack[1] = store.wall_root(wall);
    let mut leaves = Vec::new();
    let mut top = 1usize;

    loop {
        let node = stack[top];
        let mut next = top - 1;
        let (items, link) = store.wall_node(node);
        if items == 0 {
            if link != 0 {
                let [first, second] = store.wall_children(link);
                if child_hit(store, shape, first) {
                    stack[top] = first;
                    next = top;
                }
                if child_hit(store, shape, second) {
                    stack[next + 1] = second;
                    next += 1;
                }
            }
        } else {
            leaves.push(node);
        }

        if next == 0 {
            break;
        }
        top = next;
    }
    leaves
}

fn child_hit<S: CollisionStore>(store: &S, shape: Shape, child: u32) -> bool {
    let [cx, cy, hx, hy] = store.wall_box(child);
    match shape {
        Shape::Point([x, y]) => (x - cx).abs() < hx && (y - cy).abs() < hy,
        Shape::Box([x, y, sx, sy]) => (x - cx).abs() < hx + sx && (y - cy).abs() < hy + sy,
    }
}

/// The leaf nodes containing a point (the original collects them in its caller's frame; nothing else reads them).
pub fn query_point<S: CollisionStore>(store: &S, wall: u32, point: [f32; 2]) -> Vec<u32> {
    query(store, wall, Shape::Point(point))
}

/// Collects the leaf nodes overlapping a box in `collector`: 1 when there are any.
pub fn query_box<S: CollisionStore>(store: &mut S, wall: u32, bounds: [f32; 4], collector: u32) -> u32 {
    let leaves = query(store, wall, Shape::Box(bounds));
    store.clear_collector(collector);
    for &node in &leaves {
        store.collector_push(collector, node);
    }
    u32::from(!leaves.is_empty())
}

/// Queries the wall with the corners' x/y box: each corner is fetched through the host frame, and the box of
/// their `x` and `y` is queried against the wall's leaves unless it is too wide. Returns 1 when the query found
/// any.
pub fn query_wall_box<S: CollisionStore>(
    host: &mut impl WallQueryHost,
    store: &mut S,
    this: u32,
    a: ContactEnd,
    b: ContactEnd,
) -> u32 {
    let mut corners = [[0.0; 2]; 2];
    for (corner, matrix) in corners.iter_mut().zip([a, b]) {
        let frame = host.frame(this);
        let fetched = host.fetch_x(matrix, frame);
        *corner = [fetched.x, fetched.y];
    }
    let bounds = brake_wall::corners_box(corners[0], corners[1]);
    if brake_wall::box_too_wide(bounds[2], bounds[3]) {
        return 0;
    }
    let collector = store.wall_leaves(this);
    u32::from(host.query_box(this, bounds, collector) != 0)
}

/// The first leaf segment (in the query's order) whose record the point is inside of: the index word and the hit.
fn first_hit<S: CollisionStore>(store: &S, wall: u32, p: [f32; 2], hits: &[u32]) -> Option<(u32, SegmentHit)> {
    let mesh = store.wall_mesh(wall);
    hits.iter().find_map(|&seg| {
        (0..store.leaf_count(seg)).find_map(|j| {
            let word = store.leaf_word(seg, j);
            let s = word & 0x3fff;
            segment_hit(store.wall_segment(mesh, s), p).map(|hit| (word, hit))
        })
    })
}

/// What the wall holds at a point: the first segment's hit and the flags its index word and the latch give.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallRead {
    pub hit: SegmentHit,
    /// The index word's bit 15 (the record's flag bit 0): the contact counts toward the wall contact time.
    pub counts: bool,
    /// The index word's bit 14 (the record's flag bit 2): the wall emits the penetration signal and gives no hit.
    pub emits: bool,
    /// The latch was set by a crossing of an edge since the last raycast (the record's flag bit 1).
    pub latched: bool,
}

/// The first wall segment the point is inside of, read without writing (the latch stays as it is): what
/// [`wall_raycast`] finds before it answers.
pub fn wall_read<S: CollisionStore>(store: &S, wall: u32, point: [f32; 2]) -> Option<WallRead> {
    let hits = query_point(store, wall, point);
    if hits.is_empty() {
        return None;
    }
    let (word, hit) = first_hit(store, wall, point, &hits)?;
    Some(WallRead { hit, counts: word >> 15 != 0, emits: word & 0x4000 != 0, latched: store.wall_latch(wall) != 0 })
}

/// The first wall segment the point is inside of answers: `out` gets its normal, perpendicular distance and
/// penetration, and the flags word (the index's bit 15, bit 1 for the latch, bit 2 when the index's bit 14 emits).
/// Bit 14 emits the penetration signal and answers 0; otherwise the answer is 1.
pub fn wall_raycast<S: CollisionStore>(
    calls: &mut impl RaycastCalls,
    store: &mut S,
    wall: u32,
    point: [f32; 2],
    out: &mut [u32; 7],
) -> u32 {
    let Some(read) = wall_read(store, wall, point) else {
        store.set_wall_latch(wall, 0);
        return 0;
    };
    let hit = read.hit;
    let flags = if read.latched { 2 } else { 0 } | u32::from(read.counts);
    // The record's words: the normal, 0.0, the penetration, the signed distance and the flags; word 3 is left as it was.
    out[..3].copy_from_slice(&[hit.normal[0].to_bits(), hit.normal[1].to_bits(), 0.0f32.to_bits()]);
    out[4..].copy_from_slice(&[hit.penetration.to_bits(), hit.signed_distance.to_bits(), flags]);
    store.set_wall_latch(wall, 0);
    if !read.emits {
        return 1;
    }
    out[6] = flags | 4;
    calls.emit_penetration(store.penetration_emitter(), out[6]);
    0
}

/// With `flag` set (the record, the caller's frame, is never null), [`wall_crossing`]: on a hit the record gets the
/// point, the normal (`z` = 0), the offset, `t` and the wall. Returns 1 on a hit, else 0.
pub fn wall_segment_hit<S: CollisionStore, E: Copy>(
    host: &mut impl WallEndsHost<E>,
    store: &mut S,
    this: u32,
    ends: [E; 2],
    out: &mut ContactRecord,
    flag: u32,
) -> u32 {
    if flag == 0 {
        return 0;
    }
    let Some(hit) = wall_crossing(host, store, this, ends) else {
        return 0;
    };
    out.set_wall_crossing(&hit, this);
    1
}

/// Fetches the two end matrices `a` and `b` and tests the segment between them against each edge of the wall's leaf
/// segments, in order, until one hits. A crossing within an edge sets the latch; unless the index word's bit 14 is
/// set it is the hit.
pub fn wall_crossing<S: CollisionStore, E: Copy>(
    host: &mut impl WallEndsHost<E>,
    store: &mut S,
    this: u32,
    [a, b]: [E; 2],
) -> Option<brake_wall::EdgeCross> {
    let [p0, p1] = [a, b].map(|end| {
        let fetched = host.fetch_x(end, store.frame_root());
        [fetched.x, fetched.y, fetched.z]
    });
    let d = brake_wall::sweep(p0, p1)?;
    let leaves = store.wall_leaves(this);
    for i in 0..store.collector_count(leaves) {
        let seg = store.collector_leaf(leaves, i);
        for j in 0..store.leaf_count(seg) {
            let word = store.leaf_word(seg, j);
            let [_, from, _, to] = store.wall_segment(store.wall_mesh(this), word & 0x3fff);
            let Some(hit) = brake_wall::edge_cross(p0, p1, d, from, to) else {
                continue;
            };
            store.set_wall_latch(this, 1);
            if word & 0x4000 != 0 {
                continue;
            }
            return Some(hit);
        }
    }
    None
}

/// Whether any segment from `from` to one of `ends` crosses the crossing edge of a wall segment (the edge `wall_crossing`
/// tests, with [`brake_wall::sweep`] and [`brake_wall::edge_cross`]), the crossing that sets the wall's latch: read
/// without writing, for a body that is not NGP's (the segments are the body's centre to each vertex of its hull, in
/// world). The leaves are those of the segments' box.
pub fn spokes_cross<S: CollisionStore>(store: &S, wall: u32, from: [f32; 3], ends: &[[f32; 3]]) -> bool {
    let (mut low, mut high) = ([from[0], from[1]], [from[0], from[1]]);
    for end in ends {
        for axis in 0..2 {
            low[axis] = low[axis].min(end[axis]);
            high[axis] = high[axis].max(end[axis]);
        }
    }
    let bounds = brake_wall::corners_box(low, high);
    let mesh = store.wall_mesh(wall);
    query(store, wall, Shape::Box(bounds)).into_iter().any(|seg| {
        (0..store.leaf_count(seg)).any(|j| {
            let [_, a, _, b] = store.wall_segment(mesh, store.leaf_word(seg, j) & 0x3fff);
            ends.iter().any(|&end| {
                brake_wall::sweep(from, end).is_some_and(|d| brake_wall::edge_cross(from, end, d, a, b).is_some())
            })
        })
    })
}

/// Raycasts the manager's wall through the point's x and y (`xy`, the words at the point); 0 without a wall. The
/// original copies the point to a buffer in its frame and collects the leaves below it; nothing else reads either.
pub fn wall_probe<S: CollisionStore>(
    calls: &mut impl RaycastCalls,
    store: &mut S,
    manager: u32,
    xy: [u32; 2],
    out: &mut [u32; 7],
) -> u32 {
    let wall = store.manager_wall(manager);
    if wall == 0 {
        return 0;
    }
    wall_raycast(calls, store, wall, xy.map(f32::from_bits), out)
}
