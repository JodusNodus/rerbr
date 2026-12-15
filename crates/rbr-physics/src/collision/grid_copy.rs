//! A contact grid copied into a walk's frame, as a value: what the walks read of the original's 0x6b0-byte `CColGrid`
//! copy (`M6610`, `FetchY`). After the copy the transformed points and the bounds are the only words that differ from
//! the source's, and the hit bytes the edge tests leave the only ones written; everything else is the source's, so the
//! value holds the words the walks read and the pointers into the source's data.

use super::edge_pair::PairGrid;
use super::face_sweep::{Bounds, Face, FaceGrid};
use super::mesh_grid::{EDGES, VERTICES};
use super::store::CollisionStore;
use crate::math::vec::{Vec3, Vec4};

/// A contact query's end (the original's `Combine` pair object): a point and the transform node it is carried from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactEnd {
    pub point: Vec4,
    pub node: u32,
}

/// A grid object as the detectors hand it to a contact slot: the original's `(matrix, node)` pair object, whose matrix
/// is a grid copy in the detector's frame and whose node is the one the slot carries it from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramedGrid<'a> {
    pub grid: &'a GridCopy,
    pub node: u32,
}

/// A copied contact grid. The points past `count` are not held (the original's are the source's untransformed ones,
/// which no walk reads).
#[derive(Clone, Debug, PartialEq)]
pub struct GridCopy {
    /// The grid's box (`+0x00`..`+0x3f`), the half extent's lane 3 the scale the copy halves.
    pub low: Vec4,
    pub high: Vec4,
    pub centre: Vec4,
    pub half: Vec4,
    /// The vertices (`+0x40`), `count` of them.
    pub points: [Vec4; VERTICES],
    /// The vertex count (`+0x68d`), the edge-pair count (`+0x68c`), the face count (`+0x68b`), the status flags
    /// (`+0x68a`) and the material tag (`+0x68f`).
    pub count: u8,
    pub pair_count: u8,
    pub face_count: u8,
    pub status: u8,
    pub tag: u8,
    /// The two hit bytes the edge tests leave (`+0x688`).
    pub hits: [u8; 2],
    /// The source's sample data and tables, and its face rows (pointers into the source's data).
    pub sample_data: u32,
    pub sample_width: u16,
    pub sample_height: u16,
    pub sample_a: u32,
    pub sample_b: u32,
    pub faces: u32,
    /// The edge-pair rows (`+0x484`, six bytes each): the two vertices and the sample slots, `pair_count` of them.
    pub pairs: [[u8; 6]; EDGES],
    /// Per vertex, the sample slot (`+0x690`).
    pub sample_index: [u8; 0x20],
}

impl GridCopy {
    /// A grid with nothing in it: what `E38RaySeeds` leaves of the words the walks read (the box's other lanes are
    /// the stack's, `RESIDUE`).
    pub fn empty() -> Self {
        GridCopy {
            low: Vec4::default(),
            high: Vec4::default(),
            centre: Vec4::default(),
            half: Vec4::default(),
            points: [Vec4::default(); VERTICES],
            count: 0,
            pair_count: 0,
            face_count: 0,
            status: 0,
            tag: 0,
            hits: [0; 2],
            sample_data: 0,
            sample_width: 0,
            sample_height: 0,
            sample_a: 0,
            sample_b: 0,
            faces: 0,
            pairs: [[0; 6]; EDGES],
            sample_index: [0; 0x20],
        }
    }

    /// The grid at `src` as `store` holds it now: the words a copy of it carries to the walks.
    pub fn snapshot<S: CollisionStore + ?Sized>(store: &S, src: u32) -> Self {
        let mut grid = GridCopy::empty();
        grid.low = store.vec4(src);
        grid.high = store.vec4(src + 0x10);
        grid.centre = store.vec4(src + 0x20);
        grid.half = store.vec4(src + 0x30);
        grid.count = store.u8(src + 0x68d);
        grid.pair_count = store.u8(src + 0x68c);
        grid.face_count = store.u8(src + 0x68b);
        grid.status = store.u8(src + 0x68a);
        grid.tag = store.u8(src + 0x68f);
        grid.hits = store.grid_hit_bytes(src);
        grid.sample_data = store.u32(src + 0x400);
        grid.sample_width = store.u16(src + 0x404);
        grid.sample_height = store.u16(src + 0x406);
        grid.sample_a = store.u32(src + 0x408);
        grid.sample_b = store.u32(src + 0x40c);
        grid.faces = store.u32(src + 0x410);
        for (k, point) in grid.points.iter_mut().take(usize::from(grid.count)).enumerate() {
            *point = store.vec4(src + 0x40 + 0x10 * k as u32);
        }
        for (k, pair) in grid.pairs.iter_mut().take(usize::from(grid.pair_count)).enumerate() {
            let at = src + 0x484 + 6 * k as u32;
            *pair = std::array::from_fn(|i| store.u8(at + i as u32));
        }
        for (k, slot) in grid.sample_index.iter_mut().enumerate() {
            *slot = store.u8(src + 0x690 + k as u32);
        }
        grid
    }

    /// The points held, the rows the copy carries.
    pub fn held_points(&self) -> &[Vec4] {
        &self.points[..usize::from(self.count)]
    }

    /// The point `index`.
    pub fn point(&self, index: u32) -> Vec4 {
        self.points[index as usize]
    }

    /// The edge-pair row `index`.
    pub fn pair(&self, index: u32) -> [u8; 6] {
        self.pairs[index as usize]
    }

    /// The box the copy leaves once its points are carried: their bounds, centre and half extent, the half's lane 3
    /// the source's halved.
    pub fn rebound(&mut self) {
        let (lo, hi) = super::cells::point_bounds(self.held_points().iter().copied());
        self.half = super::cells::half_extent(lo, hi, self.half.w);
        self.low = lo;
        self.high = hi;
        self.centre = lo.lerp(hi, 0.5);
    }

    /// `CColGrid::SampleA` (0x4e0840): the surface samples along edge-pair `index` at `t` as `(o1, o2)`; `(0, 0)` for a
    /// grid without data.
    pub fn edge_sample<S: CollisionStore + ?Sized>(&self, store: &S, index: u32, t: f32) -> (u32, u32) {
        if self.sample_data == 0 {
            return (0, 0);
        }
        let pair = self.pair(index);
        let pb0 = self.sample_data.wrapping_add(u32::from(pair[4]) * 2);
        let pb1 = self.sample_data.wrapping_add(u32::from(pair[5]) * 2);
        let corners = super::cells::SampleCorners {
            x0: f32::from(store.u8(pb0)),
            y0: f32::from(store.u8(pb0 + 1)),
            x1: f32::from(store.u8(pb1)),
            y1: f32::from(store.u8(pb1 + 1)),
        };
        let (fx, fy) = super::cells::blend_sample(corners, t);
        self.sample_bytes_at(store, fx, fy)
    }

    /// `CColGrid::SampleB` (0x4e0950): the surface samples at vertex `index`, unblended, as `(o1, o2)`.
    pub fn vertex_sample<S: CollisionStore + ?Sized>(&self, store: &S, index: u32) -> (u32, u32) {
        if self.sample_data == 0 {
            return (0, 0);
        }
        let point = self.sample_data.wrapping_add(u32::from(self.sample_index[index as usize]) * 2);
        let scale = 0.003_906_25; // 1/256
        let fx = f32::from(store.u8(point)) * scale;
        let fy = f32::from(store.u8(point + 1)) * scale;
        self.sample_bytes_at(store, fx, fy)
    }

    fn sample_bytes_at<S: CollisionStore + ?Sized>(&self, store: &S, fx: f32, fy: f32) -> (u32, u32) {
        let o2 = u32::from(
            store.u8(self.sample_a.wrapping_add(super::cells::sample_index(self.sample_width, fx, fy) as u32)),
        );
        let o1 = u32::from(
            store.u8(self.sample_b.wrapping_add(super::cells::sample_index(self.sample_height, fx, fy) as u32)),
        );
        (o1, o2)
    }
}

/// The reads a sweep makes of a copied grid: its own words, and the source's data through the store.
pub struct CopyReads<'a, S: CollisionStore + ?Sized> {
    pub store: &'a S,
    pub grid: &'a GridCopy,
}

impl<S: CollisionStore + ?Sized> CopyReads<'_, S> {
    fn face_row(&self, index: u32) -> u32 {
        self.grid.faces.wrapping_add(index.wrapping_mul(7))
    }
}

impl<S: CollisionStore + ?Sized> FaceGrid for CopyReads<'_, S> {
    fn bounds(&mut self) -> Bounds {
        Bounds { centre: self.grid.centre.xyz(), half: self.grid.half.xyz() }
    }

    fn face_count(&mut self) -> u32 {
        u32::from(self.grid.face_count)
    }

    fn face_is_valid(&mut self, index: u32) -> bool {
        self.store.u8(self.face_row(index) + 3) != 0xff
    }

    fn face(&mut self, index: u32) -> Face {
        let row = self.face_row(index);
        Face { vertices: [self.store.u8(row), self.store.u8(row + 1), self.store.u8(row + 2)] }
    }

    fn sample_indices(&mut self, index: u32) -> [u8; 3] {
        let row = self.face_row(index);
        [self.store.u8(row + 4), self.store.u8(row + 5), self.store.u8(row + 6)]
    }

    fn vertices(&mut self, indices: [u8; 3]) -> [Vec3; 3] {
        indices.map(|k| self.grid.point(u32::from(k)).xyz())
    }

    fn material(&mut self) -> u32 {
        u32::from(self.grid.tag)
    }

    fn sample_dimensions(&mut self) -> Option<(u16, u16)> {
        (self.grid.sample_data != 0).then_some((self.grid.sample_width, self.grid.sample_height))
    }

    fn vertex_samples(&mut self, indices: [u8; 3]) -> [[u8; 2]; 3] {
        indices.map(|k| {
            let at = self.grid.sample_data + 2 * u32::from(k);
            [self.store.u8(at), self.store.u8(at + 1)]
        })
    }

    fn sample_bytes(&mut self, first: i32, second: i32) -> [u8; 2] {
        [
            self.store.u8(self.grid.sample_a.wrapping_add(first as u32)),
            self.store.u8(self.grid.sample_b.wrapping_add(second as u32)),
        ]
    }
}

impl<S: CollisionStore + ?Sized> PairGrid for CopyReads<'_, S> {
    fn row_count(&self) -> u32 {
        u32::from(self.grid.pair_count)
    }

    fn row(&self, index: u32) -> [u8; 2] {
        let pair = self.grid.pair(index);
        [pair[0], pair[1]]
    }

    fn vertex(&self, slot: u8) -> Vec3 {
        self.grid.point(u32::from(slot)).xyz()
    }

    fn sample_slot(&self, slot: u8) -> u8 {
        self.grid.sample_index[usize::from(slot)]
    }

    fn sample_pair(&self, sample: u8) -> [u8; 2] {
        let at = self.grid.sample_data + 2 * u32::from(sample);
        [self.store.u8(at), self.store.u8(at + 1)]
    }

    fn sample_dimensions(&self) -> Option<(u16, u16)> {
        (self.grid.sample_data != 0).then_some((self.grid.sample_width, self.grid.sample_height))
    }

    fn sample_bytes(&self, first: i32, second: i32) -> [u8; 2] {
        [
            self.store.u8(self.grid.sample_a.wrapping_add(first as u32)),
            self.store.u8(self.grid.sample_b.wrapping_add(second as u32)),
        ]
    }
}
