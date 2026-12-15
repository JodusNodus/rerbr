//! The broad queries: `E36Collect` and the sphere/box tests, the rays and segment sweeps, the grid ops and samples.

use crate::collision::grid_copy::GridCopy;
use crate::collision::layout::entry::{collect_frame, CollectFrame, CollectHost};
use crate::collision::layout::grid_hosts::{AllocHost, GridOpsHost};
use crate::collision::layout::solver_hosts::{CellQueryHost, RayHost, SampleHost};
use crate::collision::layout::{self, CollisionView, GridSyncHost};
use crate::collision::store::SurfaceRecord;
use crate::math::vec::{clear_vec4, Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::detect::Xy;
use crate::store::Raw;

use super::Callees;
use crate::entities::layout::{sample_indexed, Indexed};
use crate::stage::layout::on_stage;
use crate::step::rigid_body::OPERATOR_NEW;
use crate::step::Host;

/// The calls of `E36Collect` (0x4f3950), holding its frame: each runs at the original's stack pointer below the
/// frame, with the vectors it takes and leaves in the frame's slots.
struct CollectCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: CollectFrame,
}

impl CollectCalls<'_> {
    /// `target` (`COMPOSE` or `PAIR_WALK`) on `receiver` with `(from, matrix, to)`, run directly.
    fn transform(&mut self, target: u32, receiver: u32, args: [u32; 3]) {
        assert!(
            crate::step::entities::transform_direct(self.host, &mut self.mem, target, receiver, args),
            "unknown collect transform {target:#x}"
        );
    }
}

impl CollectHost for CollectCalls<'_> {
    fn collision_grid(&mut self, owner: u32) -> u32 {
        crate::step::entities::dispatch::entity_grid(self.host, &self.mem, owner)
    }

    fn transform_receiver(&mut self, owner: u32) -> u32 {
        // Slot 0x30 is trivial on every class; the original leaves the transform's arguments for the transform.
        crate::step::entities::dispatch::frame_of(self.host, &self.mem, owner)
    }

    fn transform_entry(&mut self, target: u32, body: u32, from: u32, matrix: u32, to: u32) {
        let receiver = self.transform_receiver(body);
        self.transform(target, receiver, [from, matrix, to]);
    }

    fn transform_shape(&mut self, receiver: u32, hit: u32, matrix: u32) -> Vec4 {
        // The compose is placed at the cells' slot (free: the walk took the query's heads as values).
        // The shape is a captured stage block's record (the held block's row), else a row of the image's.
        let held = super::on_grids(self.host, &mut self.mem.clone(), &[0], |s| s.stage_row(hit));
        let row = held.unwrap_or_else(|| crate::step::entities::load_row(self.host, &mut self.mem, hit));
        crate::step::entities::compose_a(self.host, &mut self.mem, receiver, row, matrix, self.frame.cells)
    }

    fn transform_scaled(&mut self, receiver: u32, axis: usize, scaled: Vec4, matrix: u32) -> Vec4 {
        // The walk is placed at the axis' slot.
        crate::step::entities::mb560(self.host, &mut self.mem, receiver, scaled, matrix, self.frame.axes[axis])
    }

    fn query_cells(&mut self, lo: Vec3, hi: Vec3) -> [u32; 4] {
        let f = self.frame;
        let corners = [lo, hi].map(|c| Xy { x: c.x, y: c.y });
        super::box_cells_direct(self.host, &mut self.mem, corners[0], corners[1]).unwrap_or_else(|| {
            // Only the original's call reads the corners by address.
            lo.store(&mut self.mem, f.lo);
            hi.store(&mut self.mem, f.hi);
            crate::step::physics_core::box_cells_at(self.host, &mut self.mem, f.lo, f.hi, f.cells);
            [0, 4, 8, 12].map(|k| self.mem.u32(f.cells + k))
        })
    }

    fn length(&mut self, vector: Vec4) -> f32 {
        self.host.ran_direct();
        vector.xyz().length3()
    }
}

/// `E36Collect` entered at `esp` with `(body, list**, count*)` on the world, as the binding runs it: the 0 or 1
/// result. The original's frame holds the collect's temporaries, and its callees run below it (the original's
/// body esp: after `push ebp; and esp, -0x10; sub esp, 0xe4` and its three pushes).
pub(crate) fn collect_at(
    host: &dyn Host,
    mem: &mut Mem,
    esp: u32,
    world: u32,
    body: u32,
    list_out: u32,
    count_out: u32,
) -> u32 {
    let frame = ((esp - 4) & !0xF) - 0xF0;
    let mut calls = CollectCalls { host, mem: mem.clone(), frame: collect_frame(frame) };
    super::on_collision(host, mem, |s| layout::entry::collect(s, world, body, list_out, count_out, &mut calls))
}

/// `E38RaySeeds` on the ray object `ray` as a call makes it, counted as a run ([`Host::ran_direct`]), without the call's
/// words or its `Clear` calls' (none is read after them: residue audit, notes/physics.md "Store seam").
pub(crate) fn ray_seeds_at(host: &dyn Host, mem: &mut Mem, ray: u32) {
    /// The two vectors the seeds clear, cleared after them (the words do not overlap).
    struct Clears([u32; 2], usize);
    impl RayHost for Clears {
        fn vec4_clear(&mut self, at: u32) -> u32 {
            self.0[self.1] = at;
            self.1 += 1;
            at
        }
    }
    host.ran_direct();
    let mut clears = Clears([0; 2], 0);
    super::on_grids(host, mem, &[ray], |s| layout::ray_seeds(&mut clears, s, ray));
    for &at in &clears.0[..clears.1] {
        clear_vec4().store(mem, at);
    }
}

/// `E38RayClear` on the ray object `ray` as a call makes it, as [`ray_seeds_at`].
pub(crate) fn ray_clear_at(host: &dyn Host, mem: &mut Mem, ray: u32) {
    host.ran_direct();
    layout::ray_clear(mem, ray);
}

/// `CColGrid::SyncGrid` entered at `esp` with `(a, b, c)`, as the binding runs it: 1 when the grid has edges.
/// `None` where the binding declines (nothing changed on that path).
pub(crate) fn sync_grid_at(host: &dyn Host, mem: &mut Mem, grid: u32, a: u32, b: u32, c: u32) -> Option<u32> {
    super::on_collision(host, mem, |s| {
        let count = u32::from(s.u8(grid + 0x68d));
        if count > 127 {
            return None;
        }
        // The scratch below the caller's frame, at the placement a call here takes (the callers counted their enters).
        let scratch = host.call_esp(0) - 0x800 - 16 * count;
        Some(layout::sync_grid(&mut Callees(host), s, grid, a, b, c, scratch))
    })
}

/// `M_D760X` on `mem` without the call (a direct caller): the ray with the stage's material samples.
pub(crate) fn mesh_ray_query_in(
    host: &dyn Host,
    mem: &mut Mem,
    grid: u32,
    start: Vec3,
    end: Vec3,
    out: u32,
    list: u32,
) -> u32 {
    host.ran_direct();
    let mut samples = Samples { mem: mem.clone(), host };
    super::on_collision(host, mem, |s| layout::mesh_ray_query(&mut samples, s, grid, start, end, out, list))
}

/// [`mesh_ray_query_in`] with the hit record as a value.
pub(crate) fn mesh_ray_hit_in(
    host: &dyn Host,
    mem: &mut Mem,
    grid: u32,
    start: Vec3,
    end: Vec3,
    list: u32,
) -> Option<SurfaceRecord> {
    host.ran_direct();
    let mut samples = Samples { mem: mem.clone(), host };
    super::on_collision(host, mem, |s| layout::mesh_ray_hit(&mut samples, s, grid, start, end, list))
}

/// A material table sample (0x520240) on the held stage's table, counted as a run: texel on hit, else 0.
pub(crate) fn sample_indexed_at(host: &dyn Host, mem: &Mem, byte: u32, low: f32, high: f32) -> u32 {
    host.ran_direct();
    let found = on_stage(&host.typed(), mem, |s| sample_indexed(s, host.typed().sample_table, byte as u8, low, high));
    match found {
        Indexed::Texel(texel) => texel,
        Indexed::OutOfRange | Indexed::NoTable => 0,
    }
}

/// `M_D760X`'s material table samples (0x520240): direct on the held stage's table, counted as a run.
struct Samples<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl SampleHost for Samples<'_> {
    fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
        sample_indexed_at(self.host, &self.mem, byte, low, high)
    }
}

/// `CCollisionSystem::Vf00` (0x4fe810), the segment query on `system` (`layout::segment_query`); returns 1 on a hit.
pub(crate) fn system_vf00_at(host: &dyn Host, mem: &mut Mem, system: u32, origin: u32, end: u32, out: u32) -> u32 {
    layout::expect_collision_system(mem, system);
    host.ran_direct();
    let esp = host.call_esp(0);
    let frame = layout::system_frame(esp);
    let mut calls = SystemCallsAt { host, mem: mem.clone() };
    super::on_collision(host, mem, |s| layout::segment_query(&mut calls, s, system, origin, end, out, frame))
}

/// The lookups of `CCollisionSystem::Vf00` through the host.
struct SystemCallsAt<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl SampleHost for SystemCallsAt<'_> {
    fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
        sample_indexed_at(self.host, &self.mem, byte, low, high)
    }
}

/// `E38SegmentSweep` on `mem` without the call (a direct caller): the sweep with the collision's cell queries,
/// from `start` to `end` as values; a hit's distance and four tag words go to `distance` and `out`, in the order
/// the sweep's test writes them (the distance, then the tags).
pub(crate) fn segment_sweep_in(
    host: &dyn Host,
    mem: &mut Mem,
    scratch: u32,
    start: Vec3,
    end: Vec3,
    out: u32,
    distance: u32,
) {
    host.ran_direct();
    let mut calls = SweepCells { host, stage: scratch };
    let hit = super::on_collision(host, mem, |s| layout::segment_sweep(&mut calls, s, start, end));
    if let Some((dist, tags)) = hit {
        mem.set_f32(distance, dist);
        for (k, tag) in tags.iter().enumerate() {
            mem.set_u32(out + 4 * k as u32, *tag);
        }
    }
}

/// The segment sweep's cell queries, staging the box and heads at `stage` in the image for the address-taking
/// cell query.
struct SweepCells<'a> {
    host: &'a dyn Host,
    stage: u32,
}

impl CellQueryHost<CollisionView<'_>> for SweepCells<'_> {
    fn query_cells(&mut self, store: &mut CollisionView, lo: Vec3, hi: Vec3) -> [u32; 4] {
        let mem = store.mem_mut();
        lo.store(mem, self.stage);
        hi.store(mem, self.stage + 0x10);
        let cells = self.stage + 0x20;
        match super::box_cells_direct(self.host, mem, Xy { x: lo.x, y: lo.y }, Xy { x: hi.x, y: hi.y }) {
            Some(found) => {
                crate::physics_core::layout::set_cells(mem, cells, found);
                found
            }
            None => {
                crate::step::physics_core::box_cells_at(self.host, mem, self.stage, self.stage + 0x10, cells);
                [0, 1, 2, 3].map(|k| mem.u32(cells + 4 * k))
            }
        }
    }
}

impl GridSyncHost<crate::collision::layout::CollisionView<'_>> for Callees<'_> {
    fn copy_transform(
        &mut self,
        view: &mut crate::collision::layout::CollisionView<'_>,
        a: u32,
        edges: u32,
        worker: u32,
        out: u32,
        count: u32,
    ) {
        let n = count as usize;
        assert!(n <= crate::step::entities::ROWS_BUF, "CopyBlocks rows {n} exceed the buffer");
        // The edge vectors are the grid's (held by the collision view), not the image's.
        let mut rows = [Vec4::default(); crate::step::entities::ROWS_BUF];
        for (k, row) in rows[..n].iter_mut().enumerate() {
            *row = crate::collision::store::CollisionStore::vec4(&*view, edges + 16 * k as u32);
        }
        self.0.with_image(&mut |mem| {
            let mut done = [Vec4::default(); crate::step::entities::ROWS_BUF];
            crate::step::entities::copy_blocks(self.0, mem, a, &rows[..n], worker, false, out, &mut done[..n]);
            crate::step::entities::store_rows(self.0, mem, out, &done[..n]);
            None
        });
    }

    fn copy_vec4(&mut self, mem: &mut crate::collision::layout::CollisionView<'_>, dst: u32, src: u32) {
        super::copy_vec4(self.0, mem.mem_mut(), dst, src);
    }
}

impl RayHost for Callees<'_> {
    fn vec4_clear(&mut self, at: u32) -> u32 {
        self.0.ran_direct();
        self.0.with_image(&mut |mem| {
            clear_vec4().store(mem, at);
            None
        });
        at
    }
}

impl CellQueryHost<CollisionView<'_>> for Callees<'_> {
    fn query_cells(&mut self, store: &mut CollisionView, lo: Vec3, hi: Vec3) -> [u32; 4] {
        // The cell query still takes its box by address: staged below the caller's placement (consumed by the
        // query, its heads read back as values).
        let stage = self.0.call_esp(0) - 0x60;
        let (mem, cells) = (store.mem_mut(), stage + 0x20);
        lo.store(mem, stage);
        hi.store(mem, stage + 0x10);
        match super::box_cells_direct(self.0, mem, Xy { x: lo.x, y: lo.y }, Xy { x: hi.x, y: hi.y }) {
            Some(found) => {
                crate::physics_core::layout::set_cells(mem, cells, found);
                found
            }
            None => {
                crate::step::physics_core::box_cells_at(self.0, mem, stage, stage + 0x10, cells);
                [0, 1, 2, 3].map(|k| mem.u32(cells + 4 * k))
            }
        }
    }
}

impl AllocHost for Callees<'_> {
    fn allocate(&mut self, bytes: u32) -> u32 {
        self.0.call(OPERATOR_NEW, 0, &[bytes]).eax
    }
}

/// `E39_SegTest70` with `(a, b, out)` on the collider, as the binding runs it: the query box as values.
pub(crate) fn segment_test_at(host: &dyn Host, mem: &mut Mem, this: u32, a: Vec3, b: Vec3, out: u32) -> u32 {
    super::on_collision(host, mem, |s| layout::segment_test(s, this, a, b, out))
}

/// `E38Ops::M_EBC0`'s material table samples (0x520240).
struct FaceQueryCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl SampleHost for FaceQueryCalls<'_> {
    fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
        sample_indexed_at(self.host, &self.mem, byte, low, high)
    }
}

/// [`face_query_at`] with the point as a value and the hit record as one.
pub(crate) fn face_hit_at(host: &dyn Host, mem: &mut Mem, host_arg: u32, point: Vec3) -> Option<SurfaceRecord> {
    let mut calls = FaceQueryCalls { host, mem: mem.clone() };
    super::on_collision(host, mem, |s| layout::face_hit(&mut calls, s, host_arg, point, 0))
}

/// The calls of `E37GridOps::M6610`: the seeds cleared where the binding stages them, the copies as matrix calls.
struct GridOps<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl GridOps<'_> {
    /// `n` rows at `src` carried from `a`'s frame to `o2`'s into `dst`, on values.
    fn copy_blocks(&mut self, a: u32, src: u32, o2: u32, dst: u32, n: u32, three_four: bool) {
        let n = n as usize;
        assert!(n <= crate::step::entities::ROWS_BUF, "CopyBlocks rows {n} exceed the buffer");
        let (mut rows, mut done) =
            ([Vec4::default(); crate::step::entities::ROWS_BUF], [Vec4::default(); crate::step::entities::ROWS_BUF]);
        crate::step::entities::load_rows(self.host, &mut self.mem, src, &mut rows[..n]);
        crate::step::entities::copy_blocks(
            self.host,
            &mut self.mem,
            a,
            &rows[..n],
            o2,
            three_four,
            dst,
            &mut done[..n],
        );
        crate::step::entities::store_rows(self.host, &mut self.mem, dst, &done[..n]);
    }
}

impl GridOpsHost for GridOps<'_> {
    fn ray_seeds(&mut self, grid: u32) {
        // `E38RaySeeds`' port, whose binding reads nothing but its argument.
        super::ray_seeds_at(self.host, &mut self.mem, grid);
    }

    fn copy_blocks_one_two(&mut self, a: u32, src: u32, o2: u32, dst: u32, n: u32) {
        self.copy_blocks(a, src, o2, dst, n, false);
    }

    fn copy_blocks_three_four(&mut self, a: u32, src: u32, o2: u32, dst: u32, n: u32) {
        self.copy_blocks(a, src, o2, dst, n, true);
    }
}

/// `E37GridOps::M6610` as a value: the copy of the grid at `src` carried from `a`'s frame to `b`'s. The source's
/// snapshot, its points carried (the second table's carry runs for its calls' sake: nothing reads its rows), the box
/// rebuilt from the points. No source: the seeded grid. `None` for a source of a single point.
pub(crate) fn copy_grid_value_at(host: &dyn Host, mem: &mut Mem, src: u32, a: u32, b: u32) -> Option<GridCopy> {
    if src == 0 {
        host.ran_direct();
        return Some(GridCopy::empty());
    }
    let mut grid = super::on_grids(host, mem, &[src], |s| GridCopy::snapshot(&*s, src));
    if grid.count == 1 {
        return None;
    }
    let count = usize::from(grid.count);
    if count == 0 {
        return Some(grid);
    }
    assert!(count <= crate::step::entities::ROWS_BUF, "CopyBlocks rows {count} exceed the buffer");
    let (mut done, unread) = ([Vec4::default(); crate::step::entities::ROWS_BUF], [Vec4::default(); 30]);
    let rows = grid.points;
    crate::step::entities::copy_blocks(host, mem, a, &rows[..count], b, false, 0, &mut done[..count]);
    grid.points[..count].copy_from_slice(&done[..count]);
    crate::step::entities::copy_blocks(host, mem, a, &unread[..count], b, true, 0, &mut done[..count]);
    grid.rebound();
    Some(grid)
}

/// `E37GridOps::M6610` entered at `entry` with `(src, a, b)`, as the binding runs it: the grid, or `None` where the
/// binding declines (nothing changed on that path). The seeds run here too ([`super::ray_seeds_at`]).
pub(crate) fn copy_grid_at(
    host: &dyn Host,
    mem: &mut Mem,
    _entry: u32,
    grid: u32,
    src: u32,
    a: u32,
    b: u32,
) -> Option<u32> {
    let mut calls = GridOps { host, mem: mem.clone() };
    super::on_grids(host, mem, &[grid, src], |s| layout::copy_grid(&mut calls, s, grid, src, a, b))
}

/// `CColGrid::SampleB` on `grid` with `(index, out_1, out_2)`. Eax as [`sample_a_at`]'s.
pub(crate) fn sample_b_at(mem: &mut Mem, grid: u32, index: u32, out_1: u32, out_2: u32) -> u32 {
    let samples = layout::vertex_sample(mem, grid, index as usize);
    store_samples(mem, grid, out_1, out_2, samples)
}

/// The samples' stores of SampleA and SampleB; returns their eax.
fn store_samples(mem: &mut Mem, grid: u32, out_1: u32, out_2: u32, samples: (u32, u32)) -> u32 {
    let empty = layout::ColGrid::new(grid).data(mem) == 0;
    layout::store_samples(mem, out_1, out_2, samples);
    if empty {
        0
    } else {
        out_1
    }
}
