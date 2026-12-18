//! The collision mesh queries: resetting a ray object, the separating-axis box tests, the walk over the face
//! tree, the segment and ray casts, and the face query, generic over the store.

use super::layout::solver_hosts::{CellQueryHost, RayHost, SampleHost};
use super::layout::{store_point_triangle, store_ray_triangle_result};
use super::mesh_hit::{
    self, channel_sum, face_samples, face_vertex, face_word, nibble_sum, CHANNEL_SCALE, FACE_BYTES, NIBBLE_SCALE,
};
use super::overlap::{self};
use super::store::{CollisionStore, RayHit, SurfaceRecord};
use super::triangle::{self, RayTriangleResult};
use crate::math::vec::Vec3;

/// Resets a ray-casting object for a new query: clears its seed bytes and words, then its two cached vectors
/// (host calls). Returns `object`.
pub fn ray_seeds<S: CollisionStore>(host: &mut impl RayHost, store: &mut S, object: u32) -> u32 {
    store.clear_ray_seeds(object);
    let (first, second) = store.ray_vectors(object);
    host.vec4_clear(first);
    host.vec4_clear(second);
    object
}

/// Clears the ray object's per-test fields.
pub fn ray_clear<S: CollisionStore>(store: &mut S, object: u32) {
    store.clear_ray(object);
}

/// True (1) when no world axis separates the two boxes: the stored box at `this`, and the box with centre
/// `other_center` and half extents `other_extent`.
pub fn world_axes_overlap<S: CollisionStore>(store: &S, this: u32, other_center: u32, other_extent: u32) -> u32 {
    u32::from(overlap::world_axes_overlap(store.sat_box(this), store.vec3(other_center), store.vec3(other_extent)))
}

/// True (1) when no world or cross axis separates the stored box at `this` from the other box.
pub fn box_sat_overlap<S: CollisionStore>(store: &S, this: u32, other_center: u32, other_extent: u32) -> u32 {
    u32::from(overlap::box_sat_overlap(store.sat_box(this), store.vec3(other_center), store.vec3(other_extent)))
}

/// A tree walk's pending nodes, the last pushed popped first: the first [`Pending::INLINE`] in place, the rest on the
/// heap.
struct Pending {
    inline: [u32; Pending::INLINE],
    len: usize,
    more: Vec<u32>,
}

impl Pending {
    const INLINE: usize = 64;

    fn new() -> Self {
        Pending { inline: [0; Pending::INLINE], len: 0, more: Vec::new() }
    }

    fn push(&mut self, node: u32) {
        match self.inline.get_mut(self.len) {
            Some(slot) => {
                *slot = node;
                self.len += 1;
            }
            None => self.more.push(node),
        }
    }

    fn pop(&mut self) -> Option<u32> {
        self.more.pop().or_else(|| {
            self.len = self.len.checked_sub(1)?;
            Some(self.inline[self.len])
        })
    }
}

/// The leaves under `root` whose boxes overlap the query box (`center`, then half `extent`), in the order the walk
/// finds them (the original writes them to a list after its count). A leaf is a node that holds faces; a branch node
/// pushes the children whose flag word is clear and whose boxes overlap the query; the last pushed is walked first.
pub fn node_walk<S: CollisionStore>(store: &S, center: Vec3, extent: Vec3, root: u32) -> Vec<u32> {
    let mut pending = Pending::new();
    if root != 0 {
        pending.push(root);
    }
    let mut leaves = Vec::new();
    while let Some(node) = pending.pop() {
        let tree = store.tree_node(node);
        if tree.faces() != 0 {
            leaves.push(node);
            continue;
        }
        if tree.link == 0 {
            continue;
        }
        for (child, word) in store.child_pair(tree.link) {
            if word & 0x20_0000 == 0 && overlap::world_axes_overlap(store.sat_box(child), center, extent) {
                pending.push(child);
            }
        }
    }
    leaves
}

/// The bounds of every subtree of a collision tree: for a branch, the union of its children's (a leaf's own box is
/// exact), the stored box of a branch is not. The stage trees carry branch boxes that do not hold their children
/// (RSF 345's probe tree: 4.5 % of the child links, a child's box past its parent's by up to 59 m, 3 % by over a
/// metre), so [`node_walk`] over a box a few centimetres wide drops leaves under a branch whose box ends short of them:
/// a ray that finds no face where one lies. The original's wheel probe walks a box of 0.4 m around the hub, which
/// hides most of it. Built once per tree ([`TreeBounds::of`]); the trees are static.
#[derive(Default)]
pub struct TreeBounds(std::collections::HashMap<u32, overlap::SatBox, std::hash::BuildHasherDefault<NodeHash>>);

/// The hash of a node address: a multiplicative mix (the keys are the tree's own addresses, no one else's, so the
/// default hasher's flooding guard buys nothing and costs a walk's worth of time).
#[derive(Default)]
pub struct NodeHash(u64);

impl std::hash::Hasher for NodeHash {
    fn finish(&self) -> u64 {
        // The product's low bits stay zero for addresses on a 32-byte grid; the table indexes by them.
        self.0 ^ (self.0 >> 32)
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
    }
    fn write_u32(&mut self, word: u32) {
        self.0 = (u64::from(word) | 1 << 32).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

impl TreeBounds {
    /// The bounds of the branches under `root` (leaves keep their stored boxes, which are exact). A child the walk
    /// skips (flag `0x20_0000`) or a branch with no link adds nothing.
    pub fn of<S: CollisionStore>(store: &S, root: u32) -> TreeBounds {
        let mut bounds = TreeBounds::default();
        if root == 0 {
            return bounds;
        }
        // Post-order: a branch is revisited (`true`) once its children have their bounds.
        let mut stack = vec![(root, false)];
        while let Some((node, done)) = stack.pop() {
            let tree = store.tree_node(node);
            if tree.faces() != 0 || tree.link == 0 {
                continue;
            }
            let children = store.child_pair(tree.link).into_iter().filter(|(_, word)| word & 0x20_0000 == 0);
            if !done {
                stack.push((node, true));
                stack.extend(children.map(|(child, _)| (child, false)));
                continue;
            }
            let mut union: Option<([f32; 3], [f32; 3])> = None;
            for (child, _) in children {
                let Some(b) = bounds.of_node(store, child) else { continue };
                let (lo, hi) = (b.center - b.half_extent, b.center + b.half_extent);
                union = Some(match union {
                    None => ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]),
                    Some((l, h)) => (
                        [l[0].min(lo.x), l[1].min(lo.y), l[2].min(lo.z)],
                        [h[0].max(hi.x), h[1].max(hi.y), h[2].max(hi.z)],
                    ),
                });
            }
            if let Some((l, h)) = union {
                let (lo, hi) = (Vec3 { x: l[0], y: l[1], z: l[2] }, Vec3 { x: h[0], y: h[1], z: h[2] });
                bounds
                    .0
                    .insert(node, overlap::SatBox { center: (lo + hi).scale(0.5), half_extent: (hi - lo).scale(0.5) });
            }
        }
        bounds
    }

    /// The bounds of the subtree at `node`: a leaf's box, a branch's union, none for an empty node.
    fn of_node<S: CollisionStore>(&self, store: &S, node: u32) -> Option<overlap::SatBox> {
        match self.0.get(&node) {
            Some(b) => Some(*b),
            None => (store.tree_node(node).faces() != 0).then(|| store.sat_box(node)),
        }
    }
}

/// [`node_walk`] over the true subtree bounds: the leaves under `root` whose boxes overlap the query box, in the
/// walk's order, with no leaf lost to a branch box that ends short of its children.
pub fn node_walk_bounded<S: CollisionStore>(
    store: &S,
    bounds: &TreeBounds,
    center: Vec3,
    extent: Vec3,
    root: u32,
) -> Vec<u32> {
    let mut pending = Pending::new();
    if root != 0 {
        pending.push(root);
    }
    let mut leaves = Vec::new();
    while let Some(node) = pending.pop() {
        let tree = store.tree_node(node);
        if tree.faces() != 0 {
            leaves.push(node);
            continue;
        }
        if tree.link == 0 {
            continue;
        }
        for (child, word) in store.child_pair(tree.link) {
            let reaches = bounds.of_node(store, child).is_some_and(|b| overlap::world_axes_overlap(b, center, extent));
            if word & 0x20_0000 == 0 && reaches {
                pending.push(child);
            }
        }
    }
    leaves
}

/// The half-width of the segment sweep's query box around the segment start.
const SWEEP_MARGIN: f32 = 0.1;

/// Tests the ray (`origin`, `direction`) against the object's mesh: [`triangle::mesh_ray_test`] over its stored
/// vertices and tags. On a hit the distance goes to `distance` and the four tags to `out`. Returns 1 on a hit.
pub fn mesh_test<S: CollisionStore>(
    store: &mut S,
    object: u32,
    origin: Vec3,
    direction: Vec3,
) -> Option<(f32, [u32; 4])> {
    let block = store.mesh_block(object);
    let hit = {
        let view = &*store;
        triangle::mesh_ray_test(
            origin,
            direction,
            |i| view.mesh_point(block, i as u32),
            |i| view.mesh_tag(object, i as u32),
        )
    };
    hit.map(|hit| (hit.distance, hit.tags))
}

/// Queries the grid cells overlapping the start's box (widened by `SWEEP_MARGIN`), giving four list heads as
/// values. Tests each flagged mesh object in those lists with [`mesh_test`] until one hits.
pub fn segment_sweep<S: CollisionStore>(
    host: &mut impl CellQueryHost<S>,
    store: &mut S,
    start: Vec3,
    end: Vec3,
) -> Option<(f32, [u32; 4])> {
    let direction = end - start;
    let widen = |sign: f32| Vec3 {
        x: start.x + sign * SWEEP_MARGIN,
        y: start.y + sign * SWEEP_MARGIN,
        z: start.z + sign * SWEEP_MARGIN,
    };
    let cells = host.query_cells(store, widen(-1.0), widen(1.0));

    let mut hit = 0;
    let mut found = None;
    for &head in &cells {
        if head == 0 {
            continue;
        }
        let mut node = store.cell_first(head);
        while node != 0 && hit == 0 {
            let object = store.node_owner(node);
            if object != 0 && store.mesh_flags(object) & 0x200 != 0 {
                found = mesh_test(store, object, start, direction);
                hit = u32::from(found.is_some());
            }
            node = store.node_next(node);
        }
        if hit != 0 {
            break;
        }
    }
    found
}

/// The ray/triangle intersection of `origin` and `direction` with the triangle `v0`, `v1`, `v2`, stored at
/// `output`. Every input is read before the output is written. Returns 1 on a hit.
pub fn ray_triangle<S: CollisionStore>(
    store: &mut S,
    origin: u32,
    direction: u32,
    v0: u32,
    v1: u32,
    v2: u32,
    output: u32,
) -> u32 {
    let result = triangle::ray_triangle(
        store.vec3(origin),
        store.vec3(direction),
        store.vec3(v0),
        store.vec3(v1),
        store.vec3(v2),
    );
    store_ray_triangle_result(store, output, &result);
    u32::from(result.hit)
}

/// The ray parameter the grid ray query starts its search from (2.0); `ONE` and `ZERO` are the hit bounds it
/// compares against.
const SAMPLE_START: f32 = 2.0;
const ONE: f32 = 1.0;
const ZERO: f32 = 0.0;

/// The nearest face found so far: its ray parameter, barycentric `u` and `v`, the unnormalised normal, and the
/// face and grid block it came from.
#[derive(Clone, Copy)]
struct NearestFace {
    t: f32,
    u: f32,
    v: f32,
    normal: Vec3,
    face: u32,
    base: u32,
}

/// The low and high nibble sums (scaled by 1/15) of the three face bytes.
fn sample_sums(bytes: [u8; 3], w: f32, u: f32, v: f32) -> (f32, f32) {
    let low = nibble_sum(bytes, 0, w, u, v) * NIBBLE_SCALE;
    (low, nibble_sum(bytes, 4, w, u, v) * NIBBLE_SCALE)
}

/// The nearest face of the `leaves` (a [`seg_test`] walk's, the original's list) that the ray from `start` to `end`
/// hits, with distance at most 1, as the hit record. The query box is the ray's centre box: the start with half the
/// direction as its extent. `None` on a miss.
pub fn mesh_ray_query<S: CollisionStore>(
    host: &mut impl SampleHost,
    store: &S,
    grid: u32,
    start: Vec3,
    end: Vec3,
    leaves: &[u32],
) -> Option<SurfaceRecord> {
    let direction = end - start;
    let half = direction.scale(0.5);
    let mut nearest =
        NearestFace { t: SAMPLE_START, u: 0.0, v: 0.0, normal: Vec3 { x: 0.0, y: 0.0, z: 0.0 }, face: 0, base: 0 };
    for &record in leaves {
        let node = store.tree_node(record);
        let base = store.mesh_table(grid, node.table());
        if base == 0 || !overlap::box_sat_overlap(store.sat_box(record), start, half) {
            continue;
        }
        for face_index in 0..node.faces() {
            let face = store.tree_face(node.link, face_index);
            let bytes = store.face_bytes(face);
            let vertex = |slot: usize| store.mesh_vertex(base, face_vertex(&bytes, slot));
            let hit = triangle::ray_triangle(start, direction, vertex(0), vertex(1), vertex(2));
            if let RayTriangleResult { hit: true, distance: Some(t), u: Some(u), v: Some(v), normal: Some(normal) } =
                hit
            {
                if t >= ZERO && t < nearest.t {
                    nearest = NearestFace { t, u, v, normal, face, base };
                }
            }
        }
    }
    if nearest.t > ONE {
        return None;
    }

    let NearestFace { t, u, v, face, base, .. } = nearest;
    let bytes = store.face_bytes(face);
    let normal = nearest.normal.normalize_sse();
    let w = ONE - (v + u);
    let corner = store.mesh_vertex(base, face_vertex(&bytes, 0));
    let (w6, w8) = (face_word(&bytes, 6), face_word(&bytes, 8));
    let (low, high) = sample_sums(face_samples(&bytes, 12), w, u, v);
    let first = host.sample(u32::from(bytes[10]), low, high) & 0xff;
    let (low, high) = sample_sums(face_samples(&bytes, 15), w, u, v);
    let second = host.sample(u32::from(bytes[11]), low, high) & 0xff;
    Some(SurfaceRecord {
        point: direction.scale(t) + start,
        normal,
        plane_offset: -corner.dot(normal),
        channels: [channel_sum(w8, v, u, w) * CHANNEL_SCALE, channel_sum(w6, v, u, w) * CHANNEL_SCALE],
        surfaces: [first, second],
        t,
        flags: [u32::from(w6 >> 15), u32::from(w8 >> 15)],
    })
}

/// The ray parameter the segment query pre-seeds its hit record with.
const SEGMENT_START: f32 = 1.1;

/// Casts the mesh ray from `origin` along `direction` over the tree at `root`: the nearest face hit nearer than
/// `start`, or `None`. The worklist is LIFO with the root first: a branch node pushes the children the ray's box (the
/// origin, half the direction) overlaps; a node with faces tests them against the system's mesh table. A hit replaces
/// the nearest only when `t > 0` and `t` is nearer (strictly). (The original keeps the nearest in a record in its
/// caller's frame; nothing else reads it.)
pub fn mesh_ray_worklist<S: CollisionStore>(
    store: &S,
    system: u32,
    origin: Vec3,
    direction: Vec3,
    root: u32,
    start: f32,
) -> Option<RayHit> {
    let half = direction.scale(0.5);
    let (mut best, mut nearest) = (start, None);
    let mut pending = Pending::new();
    pending.push(root);
    while let Some(node) = pending.pop() {
        let tree = store.tree_node(node);
        let faces = tree.faces();
        if faces == 0 {
            if tree.link == 0 {
                continue;
            }
            for (child, word) in store.child_pair(tree.link) {
                if word & 0x20_0000 == 0 && overlap::box_sat_overlap(store.sat_box(child), origin, half) {
                    pending.push(child);
                }
            }
            continue;
        }
        let table = store.mesh_table(system, tree.table());
        if table == 0 {
            continue;
        }
        for face in 0..faces {
            let at = store.tree_face(tree.link, face);
            let bytes = store.face_bytes(at);
            let vertex = |slot: usize| store.mesh_vertex(table, face_vertex(&bytes, slot));
            let hit = triangle::ray_triangle(origin, direction, vertex(0), vertex(1), vertex(2));
            if let RayTriangleResult { hit: true, distance: Some(t), u: Some(u), v: Some(v), normal: Some(normal) } =
                hit
            {
                if t > ZERO && best > t {
                    best = t;
                    nearest = Some(RayHit { normal, face: at, table, t, u, v });
                }
            }
        }
    }
    nearest
}

/// The collision system's segment query from the point at `origin_at` to the point at `end_at` ([`segment_hit`]):
/// on a hit writes the surface record to `out`. Returns 1 on a hit, else 0; a miss writes nothing.
pub fn segment_query<S: CollisionStore>(
    host: &mut impl SampleHost,
    store: &mut S,
    system: u32,
    origin_at: u32,
    end_at: u32,
    out: u32,
) -> u32 {
    let (origin, end) = (store.vec3(origin_at), store.vec3(end_at));
    let Some(record) = segment_hit(host, store, system, origin, end) else {
        return 0;
    };
    store.store_surface_record(out, &record);
    1
}

/// The collision system's segment query from `origin` to `end`: casts the mesh ray on the root
/// ([`mesh_ray_worklist`]), then on a hit (`t` at most 1) the surface record (see [`mesh_hit::segment_record`]).
pub fn segment_hit<S: CollisionStore>(
    host: &mut impl SampleHost,
    store: &S,
    system: u32,
    origin: Vec3,
    end: Vec3,
) -> Option<SurfaceRecord> {
    let root = store.tree_root(system);
    if root == 0 {
        return None;
    }
    let direction = end - origin;
    let nearest = mesh_ray_worklist(store, system, origin, direction, root, SEGMENT_START)?;
    let t = nearest.t;
    if !(t <= ONE) {
        return None;
    }
    let normal = nearest.normal.normalize_sse();
    let face: [u8; FACE_BYTES] = store.face_bytes(nearest.face);
    let len = store.mesh_vertex(nearest.table, face_vertex(&face, 0)).dot(normal);
    let hit = mesh_hit::SurfaceHit { t, normal, u: nearest.u, v: nearest.v, vertex_dot_normal: len, face };
    let record = mesh_hit::segment_record(origin, direction, hit);
    let mut surfaces = [0; 2];
    for (surface, lookup) in surfaces.iter_mut().zip(record.lookups) {
        *surface = host.sample(lookup.byte, lookup.low, lookup.high) & 0xff;
    }
    Some(SurfaceRecord {
        point: record.point,
        normal: record.normal,
        plane_offset: record.plane_offset,
        channels: record.channels,
        surfaces,
        t: record.t,
        flags: record.flags,
    })
}

/// The leaves of the object's tree over the query box (the centre `centre`, then the half extents `half`)
/// ([`node_walk`]); empty when the walk found none (the original's 0).
pub fn seg_test<S: CollisionStore>(store: &S, this: u32, centre: Vec3, half: Vec3) -> Vec<u32> {
    node_walk(store, centre, half, store.tree_root(this))
}

/// As [`seg_test`], with the query box of the segment from `a` to `b` ([`overlap::segment_box`]).
pub fn segment_test<S: CollisionStore>(store: &S, this: u32, a: Vec3, b: Vec3) -> Vec<u32> {
    let segment = overlap::segment_box(a, b);
    node_walk(store, segment.center, segment.half_extent, store.tree_root(this))
}

/// `triangle::point_triangle` of the point and the face's vertices, stored to `out`. Returns 1 on a hit.
pub fn point_triangle<S: CollisionStore>(store: &mut S, point: u32, v0: u32, v1: u32, v2: u32, out: u32) -> u32 {
    let [point, v0, v1, v2] = [point, v0, v1, v2].map(|at| store.vec3(at));
    let result = triangle::point_triangle(point, v0, v1, v2);
    store_point_triangle(store, out, &result);
    u32::from(result.foot.is_some())
}

/// The low (or high, with `shift` 4) nibble sum of the face bytes, weighted by `t`, `u` and `w` (in order) and scaled
/// by 1/15.
fn face_nibble_sum(bytes: [u8; 3], shift: u32, t: f32, u: f32, w: f32) -> f32 {
    let nibble = |byte: u8| f32::from((byte >> shift) & 0xf);
    ((nibble(bytes[1]) * t + nibble(bytes[2]) * u) + nibble(bytes[0]) * w) * NIBBLE_SCALE
}

/// The two nibble sums of the face bytes for the material table.
fn face_sample_sums(bytes: [u8; 3], t: f32, u: f32, w: f32) -> (f32, f32) {
    (face_nibble_sum(bytes, 0, t, u, w), face_nibble_sum(bytes, 4, t, u, w))
}

/// The first face of the `leaves` (a [`seg_test`] walk's) that `point_triangle` hits, stopping at
/// the first hit: its record, the foot, the normal and its plane distance, the 5-bit channel sums of the face words,
/// the two material table samples and the two flag bits; `None` on a miss.
pub fn face_hit<S: CollisionStore>(
    host: &mut impl SampleHost,
    store: &S,
    this: u32,
    point: Vec3,
    leaves: &[u32],
) -> Option<SurfaceRecord> {
    let mut found = None;
    'records: for &record in leaves {
        let node = store.tree_node(record);
        let base = store.mesh_table(this, node.table());
        if base == 0 {
            continue;
        }
        for face_index in 0..node.faces() {
            let face = store.tree_face(node.link, face_index);
            let bytes = store.face_bytes(face);
            let vertex = |slot: usize| store.mesh_vertex(base, face_vertex(&bytes, slot));
            let result = triangle::point_triangle(point, vertex(0), vertex(1), vertex(2));
            if let (Some(foot), Some(t), Some(u)) = (result.foot, result.t, result.u) {
                found = Some((foot, result.normal, t, u, face, base));
                break 'records;
            }
        }
    }
    let (foot, normal, t, u, face, base) = found?;
    let bytes = store.face_bytes(face);
    let corner = store.mesh_vertex(base, face_vertex(&bytes, 0));
    let (w6, w8) = (face_word(&bytes, 6), face_word(&bytes, 8));
    let w = ONE - (u + t);
    let (low, high) = face_sample_sums(face_samples(&bytes, 12), t, u, w);
    let first = host.sample(u32::from(bytes[10]), low, high) & 0xff;
    let (low, high) = face_sample_sums(face_samples(&bytes, 15), t, u, w);
    let second = host.sample(u32::from(bytes[11]), low, high) & 0xff;
    Some(SurfaceRecord {
        point: foot,
        normal,
        plane_offset: -corner.dot(normal),
        channels: [channel_sum(w8, u, t, w) * CHANNEL_SCALE, channel_sum(w6, u, t, w) * CHANNEL_SCALE],
        surfaces: [first, second],
        t: ZERO,
        flags: [u32::from(w6 >> 15), u32::from(w8 >> 15)],
    })
}
