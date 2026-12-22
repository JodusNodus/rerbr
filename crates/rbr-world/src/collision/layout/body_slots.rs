//! CBody::VfD8 (0x4e3070): the body's pass over the two ray buffers, testing each edge pair against the other body's
//! `VfE8` and recording the hits. The pass does no arithmetic of its own: it sequences host calls (rays, matrices, the
//! other body's virtuals, events) over the frame addresses that `layout` gives. CCar::VfD8x (0x4eaf10) is a tail jump
//! to it.

/// The frame of CBody::VfD8: the placement of the composed point (`aux`), which its compose keys on. The two matrix
/// operands, the two fetched grids, the contact record and the composed point are values of the pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeHitsFrame {
    pub aux: u32,
}

use super::record::ContactRecord;
use crate::collision::grid_copy::{ContactEnd, FramedGrid, GridCopy};
use crate::collision::grid_edge::EdgeEdgeHit;
use crate::math::vec::Vec4;

/// The calls VfD8 makes, in the original's order. The body and the other body are the implementor's; `worker` is the
/// matrix the other body returns from its slot 0x30 or 0x34.
pub trait EdgeHitsCalls {
    /// `E38RaySeeds` (0x4f6550) on a ray buffer, which the pass holds as a value.
    fn seeded(&mut self);
    /// `E33Mat34::FetchY` (0x51b780) on the matrix `matrix` with the other body's matrix `worker`: the grid it fills.
    fn fetch_grid(&mut self, matrix: FramedGrid<'_>, worker: u32) -> GridCopy;
    /// The other body's slot 0x34 matrix (`Vf34`).
    fn other_second_transform(&mut self) -> u32;
    /// The other body's slot 0x30 matrix (`Vf30`).
    fn other_transform(&mut self) -> u32;
    /// The body's own slot 0x30 matrix (`Vf30`).
    fn this_transform(&mut self) -> u32;
    /// `NTweak::CE36SubBlock::Init` (0x4f3e80) on the record's surface blend (the run; the pass clears it).
    fn sub_block_init(&mut self);
    /// The grid's edge count (`m_unk68D`).
    fn grid_count(&mut self) -> u32;
    /// The other body's slot 0xe8 (`VfE8`) on `twin` and `desc` (the ends `E33Mat34::Combine` makes of a fetched
    /// grid's vertex and the other body's matrix) with the record; true when the pair hit.
    fn grid_hit(&mut self, twin: ContactEnd, desc: ContactEnd, record: &mut ContactRecord) -> bool;
    /// `E33Mat34::ComposeA` (0x51b4c0) on the identity object: the record's `point` carried by `worker`, placed at
    /// `out`.
    fn compose(&mut self, out: u32, point: Vec4, worker: u32) -> Vec4;
    /// `E36AllocEvent(0xf0)` (0x4f4f10); 0 when no event is allocated.
    fn alloc_event(&mut self) -> u32;
    /// `CCollisionEvent::InitFull` (0x4f50e0) on `event`, with the body, the composed point and the record; returns
    /// the event.
    fn init_full(&mut self, event: u32, aux: Vec4, record: &ContactRecord) -> u32;
    /// `CColGrid::SampleB` (0x4e0950) on the grid for edge `index`, writing the event's two words (`+0xa4`, `+0xa8`).
    fn vertex_sample(&mut self, index: u32, event: u32);
    /// The event list's slot 1 (`Append`).
    fn append(&mut self, event: u32);
    /// `E38RayClear` (0x4f6740) on a ray buffer.
    fn cleared(&mut self);
}

/// CBody::VfD8 (0x4e3070) (name ours): the hit flag (1 when any edge pair hit, else 0).
pub fn record_edge_hits(
    calls: &mut impl EdgeHitsCalls,
    frame: &EdgeHitsFrame,
    a: FramedGrid<'_>,
    b: FramedGrid<'_>,
) -> u32 {
    calls.seeded();
    calls.seeded();
    let worker = calls.other_second_transform();
    let ray_a = calls.fetch_grid(a, worker);
    let worker = calls.other_transform();
    let ray_b = calls.fetch_grid(b, worker);
    let mut record = ContactRecord::new();
    calls.sub_block_init();
    record.clear_blend();
    let count = calls.grid_count();
    let mut hit_any = 0;
    for index in 0..count {
        let node = calls.other_transform();
        let desc = ContactEnd { point: ray_b.point(index), node };
        let node = calls.other_second_transform();
        let twin = ContactEnd { point: ray_a.point(index), node };
        if calls.grid_hit(twin, desc, &mut record) {
            hit_any = 1;
            let worker = calls.this_transform();
            let aux = calls.compose(frame.aux, record.point(), worker);
            let event = match calls.alloc_event() {
                0 => 0,
                allocated => calls.init_full(allocated, aux, &record),
            };
            calls.vertex_sample(index, event);
            calls.append(event);
        }
    }
    calls.cleared();
    calls.cleared();
    hit_any
}

/// The calls CBody::VfE8 (0x4e2f50) makes: the body's slot 0xf4 (`VfF4`, eight arguments) on this body, then the grid's
/// two flag bytes (+0x688, +0x689), which the original reads, clears, and stores in the record on a hit.
pub trait GridHitCalls<E = u32> {
    /// The body's `VfF4` (slot 0xf4) on `a`, `b` and the record (the rest of its arguments are the record's words);
    /// its eax.
    fn box_edge_hit(&mut self, a: E, b: E, record: &mut ContactRecord) -> u32;
    /// The grid's flag bytes (+0x688, +0x689), read and then cleared.
    fn take_grid_flags(&mut self) -> (u32, u32);
    /// This body (the record's owner on a hit).
    fn this(&self) -> u32;
}

/// CBody::VfE8 (0x4e2f50): the hit flag. Nothing is tested but the last argument (the record, the caller's frame, is
/// never null), so a miss returns 0 without touching the grid.
pub fn grid_hit<E: Copy>(calls: &mut impl GridHitCalls<E>, a: E, b: E, record: &mut ContactRecord, last: u32) -> u32 {
    if last == 0 {
        return 0;
    }
    if calls.box_edge_hit(a, b, record) == 0 {
        return 0;
    }
    let flags = calls.take_grid_flags();
    record.set_grid_hit(flags, calls.this());
    1
}

/// The frame of CBody::VfF4 (`box_edge_hit`): its two ends (its `a` and `b`; its other six arguments are the record's
/// words, a value), and the placements of the two box temporaries the FetchX calls write (`from` for `first`'s box,
/// `to` for `second`'s); the boxes themselves are values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxEdgeHitFrame<E = u32> {
    pub first: E,
    pub second: E,
    pub from: u32,
    pub to: u32,
}

/// The calls CBody::VfF4 (0x4e2e90) makes, in the original's order. A hit fills the record (its point, plane,
/// parameter and one surface), and composes the hit point and the normal on the body's slot-0x30 matrix.
pub trait BoxEdgeHitCalls<E = u32> {
    /// The body's slot 0x34 matrix (`Vf34`).
    fn second_transform(&mut self) -> u32;
    /// The body's slot 0x30 matrix (`Vf30`).
    fn transform(&mut self) -> u32;
    /// `E33Mat34::FetchX` (0x51b6c0) on `matrix`, placed at `out`, with the transform `t`: the box it writes.
    fn fetch_x(&mut self, matrix: E, out: u32, t: u32) -> Vec4;
    /// `E37GridOps::EdgeEdge` (0x4f8280) on the body's grid, the boxes as fetched (`to` read on three lanes): the
    /// hit.
    fn edge_edge(&mut self, from: Vec4, to: Vec4) -> Option<EdgeEdgeHit>;
    /// `E33Mat34::ComposeA` (0x51b4c0), thiscall on `transform` with `(point, the identity worker)`.
    fn compose(&mut self, transform: u32, point: Vec4) -> Vec4;
    /// `E33Mat34::ComposeB` (0x51b600), thiscall on `transform` with `(point, the identity worker)`; name ours, by use
    /// (the callers pass normals).
    fn compose_normal(&mut self, transform: u32, point: Vec4) -> Vec4;
}

/// CBody::VfF4 (0x4e2e90) (name ours): the hit flag. Both boxes are fetched through the body's matrices before the edge
/// test.
pub fn box_edge_hit<E: Copy>(
    calls: &mut impl BoxEdgeHitCalls<E>,
    frame: &BoxEdgeHitFrame<E>,
    record: &mut ContactRecord,
) -> u32 {
    let matrix_a = calls.second_transform();
    let from = calls.fetch_x(frame.first, frame.from, matrix_a);
    let matrix_b = calls.transform();
    let to = calls.fetch_x(frame.second, frame.to, matrix_b);
    let Some(hit) = calls.edge_edge(from, to) else {
        return 0;
    };
    record.set_edge_hit(&hit);
    record.set_single_surface();
    let transform = calls.transform();
    record.set_point(calls.compose(transform, record.point()));
    let transform = calls.transform();
    record.set_plane(calls.compose_normal(transform, record.plane()));
    1
}
