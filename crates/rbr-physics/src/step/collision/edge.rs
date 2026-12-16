//! The grid edge sweeps: `EdgeEdge`, its pair and walk, the edge normal and the gap store.

use crate::collision::grid_edge::{self, EdgeEdgeHit};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;

use super::on_grids;
use crate::step::Host;

/// `E37GridOps::EdgeEdge` on `grid` from `start` to `end` as values: the first hit, or `None` on a miss.
pub(crate) fn edge_edge_at(host: &dyn Host, mem: &mut Mem, grid: u32, start: Vec4, end: Vec3) -> Option<EdgeEdgeHit> {
    on_grids(host, mem, &[grid], |s| grid_edge::edge_edge(s, grid, start, end))
}
