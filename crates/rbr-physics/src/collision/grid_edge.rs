//! The collision grid's edge tests: the segment sweep over the triangle faces, the edge-pair walks, the grid copy
//! and the edge move, generic over the store. The sweeps are `face_sweep` and `edge_pair`; the grid reads are
//! `CollisionStore`.

use super::edge_pair as pair;
use super::face_sweep::{self, Bounds, Face, FaceGrid};
use super::grid_copy::{CopyReads, GridCopy};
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

/// The edge-pair test of the two edges `[a0, a1, b0, b1]` through a copied grid's rows: `t` is always given (1.01 when
/// no row beat it); the hit and normal only on a hit, whose sample bytes are the value's hit bytes.
pub fn edge_pair_copy<S: CollisionStore + ?Sized>(
    store: &S,
    grid: &mut GridCopy,
    [a0, a1, b0, b1]: [Vec4; 4],
) -> (f32, Option<[Vec4; 2]>) {
    let result = pair::edge_pair(&CopyReads { store, grid }, a0, a1, b0, b1);
    let Some(hit) = result.hit else {
        return (result.t, None);
    };
    if let Some(bytes) = hit.samples {
        grid.hits = bytes;
    }
    (result.t, Some([hit.point, hit.normal]))
}
