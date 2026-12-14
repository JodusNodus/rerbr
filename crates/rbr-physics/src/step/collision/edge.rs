//! The grid edge sweeps: `EdgeEdge`, its pair and walk, the edge normal and the gap store.

use crate::collision::grid_edge::{self, EdgeEdgeHit};
use crate::collision::layout::{self};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;

use super::on_grids;
use crate::step::Host;

/// `E37GridOps::EdgeEdge` on `grid` from `start` to `end` as values: the first hit, or `None` on a miss.
pub(crate) fn edge_edge_at(host: &dyn Host, mem: &mut Mem, grid: u32, start: Vec4, end: Vec3) -> Option<EdgeEdgeHit> {
    on_grids(host, mem, &[grid], |s| grid_edge::edge_edge(s, grid, start, end))
}

/// [`edge_edge_at`]'s hit written to the caller's output words (`point`, `distance`, `normal`, `word`), in the
/// sweep's store order (the distance, then the normal, then the point, then the word; the sample bytes the sweep
/// itself stored). 1 on a hit, else 0 (nothing written).
pub(crate) fn store_edge_hit(
    mem: &mut Mem,
    hit: Option<EdgeEdgeHit>,
    [point, distance, normal, word]: [u32; 4],
) -> u32 {
    let Some(hit) = hit else { return 0 };
    mem.set_f32(distance, hit.distance);
    hit.normal.store(mem, normal);
    hit.point.store(mem, point);
    mem.set_u32(word, hit.material);
    1
}

/// `E37GridOps::EdgePair` on `grid` with the two edges' ends: `t` and, on a hit, the hit and the normal.
pub(super) fn edge_pair_at(host: &dyn Host, mem: &mut Mem, grid: u32, ends: [Vec4; 4]) -> (f32, Option<[Vec4; 2]>) {
    on_grids(host, mem, &[grid], |s| layout::edge_pair(s, grid, ends))
}
