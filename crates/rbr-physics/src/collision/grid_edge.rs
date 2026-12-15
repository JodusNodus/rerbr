//! The collision grid's edge tests: the segment sweep over the triangle faces, the edge-pair walks, the grid copy
//! and the edge move, generic over the store. The sweeps are `face_sweep` and `edge_pair`; the grid reads are
//! `CollisionStore`.

use super::cells;
use super::edge_pair::{self as pair, PairGrid};
use super::face_sweep::{self, Bounds, Face, FaceGrid};
use super::grid_copy::{CopyReads, GridCopy};
use super::layout::grid_hosts::GridOpsHost;
use super::store::CollisionStore;
use crate::math::vec::{Vec3, Vec4};

/// The reads a sweep makes of a grid, each asked at the sweep's branch point.
struct GridReads<'a, S: CollisionStore> {
    store: &'a S,
    grid: u32,
}

impl<S: CollisionStore> FaceGrid for GridReads<'_, S> {
    fn bounds(&mut self) -> Bounds {
        self.store.grid_bounds(self.grid)
    }

    fn face_count(&mut self) -> u32 {
        self.store.grid_face_count(self.grid)
    }

    fn face_is_valid(&mut self, index: u32) -> bool {
        self.store.grid_face_is_valid(self.grid, index)
    }

    fn face(&mut self, index: u32) -> Face {
        self.store.grid_face(self.grid, index)
    }

    fn sample_indices(&mut self, index: u32) -> [u8; 3] {
        self.store.grid_face_samples(self.grid, index)
    }

    fn vertices(&mut self, indices: [u8; 3]) -> [Vec3; 3] {
        self.store.grid_face_vertices(self.grid, indices)
    }

    fn material(&mut self) -> u32 {
        self.store.grid_material(self.grid)
    }

    fn sample_dimensions(&mut self) -> Option<(u16, u16)> {
        self.store.grid_sample_dimensions(self.grid)
    }

    fn vertex_samples(&mut self, indices: [u8; 3]) -> [[u8; 2]; 3] {
        self.store.grid_vertex_samples(self.grid, indices)
    }

    fn sample_bytes(&mut self, first: i32, second: i32) -> [u8; 2] {
        self.store.grid_sample_bytes(self.grid, first, second)
    }
}

impl<S: CollisionStore> PairGrid for GridReads<'_, S> {
    fn row_count(&self) -> u32 {
        u32::from(self.store.grid_pair_count(self.grid))
    }

    fn row(&self, index: u32) -> [u8; 2] {
        self.store.grid_pair_row(self.grid, index)
    }

    fn vertex(&self, slot: u8) -> Vec3 {
        self.store.grid_vertex(self.grid, slot)
    }

    fn sample_slot(&self, slot: u8) -> u8 {
        self.store.grid_sample_slot(self.grid, slot)
    }

    fn sample_pair(&self, sample: u8) -> [u8; 2] {
        self.store.grid_sample_pair(self.grid, sample)
    }

    fn sample_dimensions(&self) -> Option<(u16, u16)> {
        self.store.grid_sample_dimensions(self.grid)
    }

    fn sample_bytes(&self, first: i32, second: i32) -> [u8; 2] {
        self.store.grid_sample_bytes(self.grid, first, second)
    }
}

/// The first hit of a segment sweep through a grid's faces, as values: the hit point (the start plus the segment
/// scaled by the distance, in four lanes), the distance, the normal and the material word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeEdgeHit {
    pub point: Vec4,
    pub distance: f32,
    pub normal: Vec4,
    pub material: u32,
}

/// Sweeps the segment `start`..`end` through the grid's triangle faces: the first hit as values, its sample bytes
/// stored into the grid as the sweep leaves them. `None` on a miss (nothing stored).
pub fn edge_edge<S: CollisionStore>(store: &mut S, grid: u32, start: Vec4, end: Vec3) -> Option<EdgeEdgeHit> {
    let hit = face_sweep::sweep_faces(&mut GridReads { store: &*store, grid }, start, end)?;
    if let Some(samples) = hit.samples {
        store.store_grid_sample_bytes(grid, samples);
    }
    Some(edge_hit(start, end, hit))
}

/// [`edge_edge`] on a copied grid: its hit bytes are the value's.
pub fn edge_edge_copy<S: CollisionStore + ?Sized>(
    store: &S,
    grid: &mut GridCopy,
    start: Vec4,
    end: Vec3,
) -> Option<EdgeEdgeHit> {
    let hit = face_sweep::sweep_faces(&mut CopyReads { store, grid }, start, end)?;
    if let Some(samples) = hit.samples {
        grid.hits = samples;
    }
    Some(edge_hit(start, end, hit))
}

/// The sweep's hit as the walks take it: the point is the start plus the segment scaled by the distance.
fn edge_hit(start: Vec4, end: Vec3, hit: face_sweep::FaceHit) -> EdgeEdgeHit {
    let delta = [end.x - start.x, end.y - start.y, end.z - start.z, 0.0];
    let t = hit.distance;
    let point = Vec4 {
        x: start.x + delta[0] * t,
        y: start.y + delta[1] * t,
        z: start.z + delta[2] * t,
        w: start.w + delta[3] * t,
    };
    EdgeEdgeHit { point, distance: hit.distance, normal: hit.normal, material: hit.material }
}

/// Copies the source grid into `this` and moves its points through the transform `a` against `b`, rebinding them.
/// With no source the grid's rays are seeded. Returns `this`. `None` (nothing changed) for no grid with a source,
/// or a single point.
pub fn copy_grid<S: CollisionStore>(
    host: &mut impl GridOpsHost,
    store: &mut S,
    this: u32,
    src: u32,
    a: u32,
    b: u32,
) -> Option<u32> {
    if src == 0 {
        if this != 0 {
            host.ray_seeds(this);
        }
        return Some(this);
    }
    if this == 0 || store.grid_edge_count(src) == 1 {
        return None;
    }
    store.copy_grid(this, src);
    if store.grid_edge_count(this) == 0 {
        return Some(this);
    }
    let (points, other) = store.grid_blocks(this);
    let n = u32::from(store.grid_edge_count(this));
    host.copy_blocks_one_two(a, points, b, points, n);
    let n = u32::from(store.grid_edge_count(this));
    host.copy_blocks_three_four(a, other, b, other, n);
    let n = u32::from(store.grid_edge_count(this));
    let (lo, hi) = cells::point_bounds((0..n).map(|k| store.vec4(points + 16 * k)));
    let half = cells::half_extent(lo, hi, store.grid_half_scale(this));
    store.store_grid_bounds(this, lo, hi, lo.lerp(hi, 0.5), half);
    Some(this)
}

/// Moves each of the grid's points by `vec` on three lanes; lane 3 is kept. Returns the number of points moved.
pub fn grid_add_edge<S: CollisionStore>(store: &mut S, this: u32, vec: Vec3) -> u32 {
    let mut moved = 0;
    while moved < u32::from(store.grid_edge_count(this)) {
        let at = store.grid_edge(this, moved);
        let sum = store.vec3(at) + vec;
        store.store_vec3(at, sum);
        moved += 1;
    }
    moved
}

/// The edge-pair test of the two edges `[a0, a1, b0, b1]` through the grid's rows. `t` is always given (1.01 when no
/// row beat it); the hit and normal only on a hit, whose sample bytes are stored into the grid.
pub fn edge_pair<S: CollisionStore>(store: &mut S, grid: u32, [a0, a1, b0, b1]: [Vec4; 4]) -> (f32, Option<[Vec4; 2]>) {
    let result = pair::edge_pair(&GridReads { store: &*store, grid }, a0, a1, b0, b1);
    let Some(hit) = result.hit else {
        return (result.t, None);
    };
    if let Some(bytes) = hit.samples {
        store.store_grid_sample_bytes(grid, bytes);
    }
    (result.t, Some([hit.point, hit.normal]))
}
