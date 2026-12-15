//! The collision body's grid calls and the grid bounds sync, generic over the store.

use super::grid_copy::ContactEnd;
use super::layout::body_hosts::{self as body_host, ClearGridHost, CornerHost};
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

/// When the grid has edge vectors, `b` and `c` take the lanewise min and max of the host-transformed vectors.
/// `scratch` is where the original stages the copied vectors; the min and max seed from the first. Returns 1 when the grid has edges, else
/// 0.
pub fn sync_grid<S: CollisionStore>(
    host: &mut impl GridSyncHost<S>,
    store: &mut S,
    grid: u32,
    a: u32,
    b: u32,
    c: u32,
    scratch: u32,
) -> u32 {
    let count = u32::from(store.grid_edge_count(grid));
    if count == 0 {
        return 0;
    }
    let worker = store.frame_root();
    let vectors = host.copy_transform(store, a, store.grid_edge(grid, 0), worker, scratch, count);
    host.copy_vec4(store, b, vectors[0]);
    host.copy_vec4(store, c, vectors[0]);
    for &vector in &vectors[1..] {
        let lower = store.vec4(b).min_lanes(vector);
        store.store_vec4(b, lower);
        let upper = store.vec4(c).max_lanes(vector);
        store.store_vec4(c, upper);
    }
    1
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

/// Synchronizes the bounds only when a grid is attached (`u32::MAX` otherwise).
pub fn clear_grid<S: CollisionStore>(
    host: &mut impl ClearGridHost,
    store: &S,
    body: u32,
    source: u32,
    lower: u32,
    upper: u32,
) -> u32 {
    let grid = store.body_grid(body);
    if grid == 0 {
        u32::MAX
    } else {
        host.sync_grid(grid, source, lower, upper)
    }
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
