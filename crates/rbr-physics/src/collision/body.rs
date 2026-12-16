//! The collision body's grid calls and the grid bounds sync, generic over the store.

use super::grid_copy::ContactEnd;
use super::layout::body_hosts::{self as body_host, CornerHost};
use super::overlap;
use super::store::CollisionStore;
use crate::math::vec::Vec4;

/// Calls outside the grid sync. `copy_transform` copies `count` vectors from `edges` (staged at `out` where the
/// original stages them) and transforms them through `worker`, returning them; `copy_vec4` sets one vector to `value`
/// (the original copies it from the staged first). Both get the memory the sync works on.
pub trait GridSyncHost<S = crate::mem::Mem> {
    fn copy_transform(&mut self, mem: &mut S, a: u32, edges: u32, worker: u32, out: u32, count: u32) -> Vec<Vec4>;
    fn copy_vec4(&mut self, mem: &mut S, dst: u32, value: Vec4);
}

/// When the grid has edge vectors, `b` and `c` take the lanewise min and max of the host-transformed vectors
/// ([`grid_edge_bounds`]). Returns 1 when the grid has edges, else 0.
pub fn sync_grid<S: CollisionStore>(
    host: &mut impl GridSyncHost<S>,
    store: &mut S,
    grid: u32,
    a: u32,
    b: u32,
    c: u32,
    scratch: u32,
) -> u32 {
    match grid_edge_bounds(host, store, grid, a, scratch) {
        None => 0,
        Some([lower, upper]) => {
            host.copy_vec4(store, b, lower);
            host.copy_vec4(store, c, upper);
            1
        }
    }
}

/// The lanewise min and max of the grid's edge vectors carried by `a` (seeded from the first), `None` for a grid
/// without edges. `scratch` is where the original stages the carried vectors.
pub fn grid_edge_bounds<S: CollisionStore>(
    host: &mut impl GridSyncHost<S>,
    store: &mut S,
    grid: u32,
    a: u32,
    scratch: u32,
) -> Option<[Vec4; 2]> {
    let count = u32::from(store.grid_edge_count(grid));
    if count == 0 {
        return None;
    }
    let worker = store.frame_root();
    let vectors = host.copy_transform(store, a, store.grid_edge(grid, 0), worker, scratch, count);
    Some(vectors[1..].iter().fold([vectors[0]; 2], |[lower, upper], &v| [lower.min_lanes(v), upper.max_lanes(v)]))
}

/// `CBody::ClearGrid` (0x4e11a0) on values: the body's grid's edge bounds carried by `source` (`SyncGrid`'s, staged at
/// the scratch `scratch` gives for the grid's edge count), `None` without a grid or edges.
pub fn clear_grid<S: CollisionStore>(
    host: &mut impl GridSyncHost<S>,
    store: &mut S,
    body: u32,
    source: u32,
    scratch: impl FnOnce(u32) -> u32,
) -> Option<[Vec4; 2]> {
    let grid = store.body_grid(body);
    if grid == 0 {
        return None;
    }
    let scratch = scratch(u32::from(store.grid_edge_count(grid)));
    grid_edge_bounds(host, store, grid, source, scratch)
}

/// Whether the body has a grid.
pub fn body_has_grid<S: CollisionStore>(store: &S, body: u32) -> bool {
    body_host::has_grid(store.body_grid(body))
}

/// Whether the body's grid is active (read only when there is a grid).
pub fn body_grid_active<S: CollisionStore>(store: &S, body: u32) -> bool {
    let grid = store.body_grid(body);
    body_host::grid_active((grid != 0).then(|| store.grid_active(grid)))
}

/// Fetches both corners (host, placed in the scratch at `scratch`), then tests them against the body's bounds. Returns
/// the flag and the corners.
pub fn aabb_pretest<S: CollisionStore>(
    host: &mut impl CornerHost,
    store: &mut S,
    body: u32,
    first: ContactEnd,
    second: ContactEnd,
    scratch: u32,
) -> (u32, [Vec4; 2]) {
    let [first_at, second_at] = body_host::pretest_corners(scratch);
    let worker = store.frame_root();
    let first = host.fetch_x(first, first_at, worker);
    let second = host.fetch_x(second, second_at, worker);
    let (lower, upper) = store.body_bounds(body);
    (u32::from(overlap::corners_overlap_bounds(lower, upper, first, second)), [first, second])
}
