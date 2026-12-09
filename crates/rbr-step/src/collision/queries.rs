//! The broad queries: `E36Collect` and the sphere/box tests, the rays and segment sweeps, the grid ops and samples.

use rbr_physics::collision::layout::entry::{collect_frame, CollectFrame, CollectHost, COMPOSE, PAIR_WALK};
use rbr_physics::collision::layout::grid_hosts::{AllocHost, GridOpsHost};
use rbr_physics::collision::layout::slots::TRANSFORM_SLOT;
use rbr_physics::collision::layout::solver_hosts::{self, CellQueryHost, RayHost, SampleHost};
use rbr_physics::collision::layout::{self, Body, CollisionView, GridSyncHost};
use rbr_physics::math::vec::{clear_vec4, Vec3, Vec4};
use rbr_physics::mem::Mem;
use rbr_physics::store::Raw;

use super::{
    Callees, BODY_GRID, E09_VEC4_CLEAR, E45_CELL_QUERY, ENTITY_VF118, NODE_OF, SAMPLE_INDEXED, SAMPLE_TABLE,
};
use crate::entities::Op;
use crate::rigid_body::OPERATOR_NEW;
use crate::stage::on_stage;
use crate::{Ctx, Decline, Host, Regs, Return};
use rbr_physics::entities::layout::{sample_indexed, Indexed};

/// thiscall `(a, b)`, ret 8: `CCollisionMeshOpen::CopyBounds` (0x4fb070), the mesh's lower bound to `a` and upper bound
/// to `b`. Eax is `b`, the second copy's result.
pub(super) fn mesh_copy_bounds(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, ..] = r.stack;
    Ok(Return::void(layout::mesh_copy_bounds(&mut ctx.mem, r.ecx, a, b), 8))
}

/// thiscall, no arguments: `CCollisionMeshOpen::IsActive` (0x4fb0b0), eax 1.
pub(super) fn mesh_is_active(_ctx: &mut Ctx, _r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(solver_hosts::mesh_is_active(), 0))
}

/// The calls of `E36Collect` (0x4f3950), holding its frame: each runs at the original's stack pointer below the
/// frame, with the vectors it takes and leaves in the frame's slots.
struct CollectCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: CollectFrame,
}

impl CollectCalls<'_> {
    /// A body's slot that takes no argument, entered at `sp`. The getters every body in the cells is asked
    /// (`CBody::Vf118`, `E43PairWalk::MFc00`) are read here.
    fn getter(&mut self, sp: u32, target: u32, owner: u32) -> u32 {
        match target {
            BODY_GRID => Body::new(owner).grid(&self.mem),
            ENTITY_VF118 => 0,
            NODE_OF => rbr_physics::entities::layout::node_of(owner),
            _ => self.host.call_at(sp, target, owner, &[]).eax,
        }
    }

    /// `target` (`COMPOSE` or `PAIR_WALK`) on `receiver` with `(from, matrix, to)`: replayed while what it reads
    /// stays as it was (`call_memo`), else run here, else the call.
    fn transform(&mut self, target: u32, receiver: u32, args: [u32; 3]) {
        let (host, sp) = (self.host, self.frame.transform_sp);
        let [from, matrix, to] = args;
        let run = |mem: &mut Mem| crate::entities::transform_direct(host, mem, sp, target, receiver, args);
        let key = crate::call_memo::Key([sp, target, receiver, from, matrix, to]);
        if !crate::call_memo::call(host, &mut self.mem, key, run) {
            host.call_at(sp, target, receiver, &args);
        }
    }
}

impl CollectHost for CollectCalls<'_> {
    fn collision_grid(&mut self, owner: u32) -> u32 {
        crate::entities::dispatch::entity_grid(self.host, &self.mem, owner)
    }

    fn transform_receiver(&mut self, owner: u32) -> u32 {
        // The original pushes the transform's arguments before this call and leaves them for the transform; the
        // slot takes none of them.
        let target = layout::vtable_slot(&self.mem, owner, TRANSFORM_SLOT);
        self.getter(self.frame.transform_sp, target, owner)
    }

    fn transform_entry(&mut self, target: u32, body: u32, from: u32, matrix: u32, to: u32) {
        let receiver = self.transform_receiver(body);
        self.transform(target, receiver, [from, matrix, to]);
    }

    fn transform_shape(&mut self, receiver: u32, hit: u32, matrix: u32) -> Vec4 {
        // The cells' slot is free: the walk took the query's heads as values.
        let out = self.frame.cells;
        self.transform(COMPOSE, receiver, [hit, matrix, out]);
        Vec4::load(&self.mem, out)
    }

    fn transform_scaled(&mut self, receiver: u32, axis: usize, scaled: Vec4, matrix: u32) -> Vec4 {
        let (from, to) = (self.frame.scaled[axis], self.frame.axes[axis]);
        scaled.store(&mut self.mem, from);
        self.transform(PAIR_WALK, receiver, [from, matrix, to]);
        Vec4::load(&self.mem, to)
    }

    fn query_cells(&mut self, lo: Vec3, hi: Vec3) -> [u32; 4] {
        let f = self.frame;
        lo.store(&mut self.mem, f.lo);
        hi.store(&mut self.mem, f.hi);
        // The held table's cells as values, else the call, which writes the cells it finds to the frame.
        super::box_cells_direct(self.host, &mut self.mem, f.lo, f.hi).unwrap_or_else(|| {
            super::call_grid(self.host, f.query_sp, E45_CELL_QUERY, 0, &[f.lo, f.hi, f.cells]);
            [0, 4, 8, 12].map(|k| self.mem.u32(f.cells + k))
        })
    }

    fn length(&mut self, vector: Vec4) -> f32 {
        self.host.ran_direct();
        vector.xyz().length3()
    }
}

/// thiscall on the E36 object (`ecx`) with `(body, list**, count*)`; eax is the 0 or 1 result.
pub(super) fn collect(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [body, list_out, count_out, ..] = r.stack;
    let eax = collect_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, body, list_out, count_out);
    Ok(Return::void(eax, 12))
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
    super::on_collision(host, mem, |s| {
        layout::entry::collect(s, frame, world, body, list_out, count_out, &mut calls)
    })
}

/// E38RaySeeds (0x4f6550): thiscall on the ray object; eax is the object (its `E09Vec4::Clear` calls return it).
pub(super) fn ray_seeds(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = RaySeedCalls { mem: ctx.mem.clone(), host: ctx.host, esp: r.esp };
    let eax = super::on_grids(ctx.host, &mut ctx.mem, &[r.ecx], |s| layout::ray_seeds(&mut calls, s, r.ecx));
    Ok(Return::void(eax, 0))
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

/// `E38RaySeeds`' `E09Vec4::Clear` calls, at the runner's placement below its entry `esp`, run here there (the
/// binding `vec4_clear` makes no call).
struct RaySeedCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    esp: u32,
}

impl RayHost for RaySeedCalls<'_> {
    fn vec4_clear(&mut self, at: u32) -> u32 {
        let sp = (self.esp - 0x1000) & !0xf;
        if sp != 0 {
            clear_vec4().store(&mut self.mem, at);
            return at;
        }
        self.host.call(E09_VEC4_CLEAR, at, &[]).eax
    }
}

/// CColGrid::SyncGrid (0x4f7090): thiscall on the grid with three stack words (`a`, which the transform takes as its
/// ecx, then `b` and `c`); eax is 1 when the grid has edges. The host's copy and transform scratch is below the call's
/// frame, `count` vectors (at most 127).
pub(super) fn grid_sync(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, c, ..] = r.stack;
    let flag = sync_grid_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, a, b, c)
        .ok_or(Decline::Unsupported("edge count above the scratch window"))?;
    Ok(Return::void(flag, 12))
}

/// `CColGrid::SyncGrid` entered at `esp` with `(a, b, c)`, as the binding runs it: 1 when the grid has edges.
/// `None` where the binding declines (nothing changed on that path).
pub(crate) fn sync_grid_at(
    host: &dyn Host,
    mem: &mut Mem,
    esp: u32,
    grid: u32,
    a: u32,
    b: u32,
    c: u32,
) -> Option<u32> {
    let count = u32::from(mem.u8(grid + 0x68d));
    if count > 127 {
        return None;
    }
    let scratch = esp - 0x800 - 16 * count;
    Some(layout::sync_grid(&mut Callees(host), mem, grid, a, b, c, scratch))
}

/// M_D760X (0x4fd760): thiscall on the grid with four stack words (the ray's start and end, the output record, and the
/// record list, or null for the grid's own list); eax is 1 on a hit.
pub(super) fn grid_ray(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [start, end, out, list, ..] = r.stack;
    let flag = mesh_ray_at(ctx.host, &mut ctx.mem, r.ecx, start, end, out, list);
    Ok(Return::void(flag, 16))
}

/// `M_D760X` on the grid with `(start, end, out, list)`, as the binding runs it: 1 on a hit. The samples run on
/// the held stage's table ([`Samples`]).
pub(crate) fn mesh_ray_at(
    host: &dyn Host,
    mem: &mut Mem,
    grid: u32,
    start: u32,
    end: u32,
    out: u32,
    list: u32,
) -> u32 {
    let mut samples = Samples { mem: mem.clone(), host };
    layout::mesh_ray_query(&mut samples, mem, grid, start, end, out, list)
}

/// A material table sample (0x520240) direct on the held stage's table, counted as a run (the binding reads nothing
/// of the stack but its arguments): `Some` per hit and per out-of-range surface index, `None` for a table with no
/// slots (whose eax is the caller's), where the caller calls the host.
pub(crate) fn sample_indexed_direct(host: &dyn Host, mem: &Mem, byte: u32, low: f32, high: f32) -> Option<u32> {
    let found = on_stage(host, mem, |s| sample_indexed(s, SAMPLE_TABLE, byte as u8, low, high));
    let eax = match found {
        Indexed::Texel(texel) => Some(texel),
        Indexed::OutOfRange => Some(0),
        Indexed::NoTable => None,
    };
    eax.inspect(|_| host.ran_direct())
}

/// `M_D760X`'s material table samples (0x520240): direct on the held stage's table, counted as a run (NGP's sampling;
/// the ray reads none of the call's words), else through the host.
struct Samples<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl SampleHost for Samples<'_> {
    fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
        sample_indexed_direct(self.host, &self.mem, byte, low, high).unwrap_or_else(|| {
            self.host.call(SAMPLE_INDEXED, SAMPLE_TABLE, &[byte, low.to_bits(), high.to_bits()]).eax
        })
    }
}

/// thiscall `(origin, end, out)`, ret 0xc: `CCollisionSystem::Vf00` (0x4fe810), the segment query on the system
/// (`layout::segment_query`); eax is 1 on a hit.
pub(super) fn system_vf00(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [origin, end, out, ..] = r.stack;
    let frame = layout::system_frame(r.esp);
    let mut calls = SystemCallsAt { host: ctx.host, mem: ctx.mem.clone(), frame };
    let eax = layout::segment_query(&mut calls, &mut ctx.mem, r.ecx, origin, end, out, frame);
    Ok(Return::void(eax, 0xc))
}

/// The lookups of `CCollisionSystem::Vf00` through the host, each at its entry stack pointer in the frame.
struct SystemCallsAt<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: layout::SystemFrame,
}

impl SampleHost for SystemCallsAt<'_> {
    fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
        // The table sample's port, counted as its run (the binding reads nothing of the call's words).
        sample_indexed_direct(self.host, &self.mem, byte, low, high).unwrap_or_else(|| {
            self.host
                .call_at(self.frame.sample_sp, SAMPLE_INDEXED, SAMPLE_TABLE, &[byte, low.to_bits(), high.to_bits()])
                .eax
        })
    }
}

/// E38SegmentSweep (0x4fad90): stdcall with four stack words (the segment's start and end, the hit tags, and the
/// distance). The query's scratch is below the caller's frame, as in the collect's.
pub(super) fn segment_sweep(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [start, end, out, distance, ..] = r.stack;
    let host = ctx.host;
    super::on_collision(host, &mut ctx.mem, |s| {
        layout::segment_sweep(&mut Callees(host), s, r.esp - 0x800, start, end, out, distance)
    });
    Ok(Return::void(0, 16))
}

/// E38RayClear (0x4f6740): thiscall on the ray object; leaves eax as the caller had it, which the port does not model.
pub(super) fn ray_clear(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    layout::ray_clear(&mut ctx.mem, r.ecx);
    Ok(Return::void(0, 0))
}

impl GridSyncHost for Callees<'_> {
    fn copy_transform(&mut self, _: &mut Mem, a: u32, edges: u32, worker: u32, out: u32, count: u32) {
        crate::entities::op(
            self.0,
            0,
            a,
            Op::CopyBlocks { src: edges, o2: worker, dst: out, n: count, three_four: false },
        );
    }

    fn copy_vec4(&mut self, mem: &mut Mem, dst: u32, src: u32) {
        super::copy_vec4(self.0, mem, dst, src);
    }
}

impl RayHost for Callees<'_> {
    fn vec4_clear(&mut self, at: u32) -> u32 {
        self.0.call(E09_VEC4_CLEAR, at, &[]).eax
    }
}

impl Callees<'_> {
    /// `E45_M40C0` over the box `lo`..`hi` to `cells`: the held table's cells as values, written here, else the call.
    fn cell_query(&mut self, store: &mut CollisionView, sp: u32, lo: u32, hi: u32, cells: u32) {
        let mem = store.mem_mut();
        match super::box_cells_direct(self.0, mem, lo, hi) {
            Some(found) => rbr_physics::physics_core::layout::set_cells(mem, cells, found),
            None => {
                super::call_grid(self.0, sp, E45_CELL_QUERY, 0, &[lo, hi, cells]);
            }
        }
    }
}

impl CellQueryHost<CollisionView<'_>> for Callees<'_> {
    fn query_cells(&mut self, store: &mut CollisionView, lo: u32, hi: u32, cells: u32) {
        self.cell_query(store, 0, lo, hi, cells);
    }
}

impl AllocHost for Callees<'_> {
    fn allocate(&mut self, bytes: u32) -> u32 {
        self.0.call(OPERATOR_NEW, 0, &[bytes]).eax
    }
}

/// `E39_SegTest170` (0x4ff170): fastcall on the collider (`ecx`) with `(a, b, out)`; eax is whether the walk found
/// anything. The query box is in the original's frame, 0x18 bytes below the entry esp.
pub(super) fn seg_test(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, out, ..] = r.stack;
    let eax = layout::seg_test(&mut ctx.mem, r.ecx, a, b, out, r.esp - 0x18);
    Ok(Return::void(eax, 12))
}

/// `E39_SegTest70` (0x4ff070): fastcall on the collider (`ecx`) with `(a, b, out)`; eax is whether the walk found
/// anything. The query box is in the original's frame, 0x18 bytes below the entry esp.
pub(super) fn segment_test(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a, b, out, ..] = r.stack;
    let eax = segment_test_at(&mut ctx.mem, r.esp, r.ecx, a, b, out);
    Ok(Return::void(eax, 12))
}

/// `E39_SegTest70` entered at `esp` with `(a, b, out)` on the collider, as the binding runs it: the query box is
/// at `esp - 0x18`.
pub(crate) fn segment_test_at(mem: &mut Mem, esp: u32, host: u32, a: u32, b: u32, out: u32) -> u32 {
    layout::segment_test(mem, host, a, b, out, esp - 0x18)
}

/// `E38Ops::M_EBC0`'s material table samples (0x520240), at its esp for them (0x8c below its entry).
struct FaceQueryCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    sp: u32,
}

impl SampleHost for FaceQueryCalls<'_> {
    fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
        // The table sample's port, counted as its run (the binding reads nothing of the call's words).
        sample_indexed_direct(self.host, &self.mem, byte, low, high).unwrap_or_else(|| {
            self.host.call_at(self.sp, SAMPLE_INDEXED, SAMPLE_TABLE, &[byte, low.to_bits(), high.to_bits()]).eax
        })
    }
}

/// `E38Ops::M_EBC0` (0x4febc0): thiscall on the collider with `(point, out, list)`, `ret 0xc`; eax is 1 on a hit. The
/// face tests (0x4fe2d0) run in Rust.
pub(super) fn face_query(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [point, out, list, ..] = r.stack;
    let eax = face_query_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, point, out, list);
    Ok(Return::void(eax, 12))
}

/// `E38Ops::M_EBC0` entered at `esp` with `(point, out, list)` on the collider, as the binding runs it: 1 on a hit.
pub(crate) fn face_query_at(
    host: &dyn Host,
    mem: &mut Mem,
    esp: u32,
    host_arg: u32,
    point: u32,
    out: u32,
    list: u32,
) -> u32 {
    let mut calls = FaceQueryCalls { host, mem: mem.clone(), sp: esp - 0x8c };
    layout::face_query(&mut calls, mem, host_arg, point, out, list)
}

/// The calls of `E37GridOps::M6610`, holding its entry esp: the seeds cleared where the binding stages them,
/// the copies as matrix calls.
struct GridOps<'a> {
    host: &'a dyn Host,
    mem: Mem,
    entry: u32,
}

impl GridOpsHost for GridOps<'_> {
    fn ray_seeds(&mut self, grid: u32) {
        // `E38RaySeeds`' port, whose binding reads nothing but its argument.
        super::ray_seeds_at(self.host, &mut self.mem, grid);
    }

    fn copy_blocks_one_two(&mut self, a: u32, src: u32, o2: u32, dst: u32, n: u32) {
        crate::entities::op(self.host, self.entry - 0x28, a, Op::CopyBlocks { src, o2, dst, n, three_four: false });
    }

    fn copy_blocks_three_four(&mut self, a: u32, src: u32, o2: u32, dst: u32, n: u32) {
        crate::entities::op(self.host, self.entry - 0x28, a, Op::CopyBlocks { src, o2, dst, n, three_four: true });
    }
}

/// E37GridOps::AddEdge (0x4f65b0): thiscall on the grid with `(vec*)`, ret 4. eax is the loop's pointer after a move
/// (`this + 0x48 + 16 n` for `n` points), else the caller's with its low byte the zero count (`mov al`).
pub(super) fn grid_add_edge(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let moved = layout::grid_add_edge(&mut ctx.mem, r.ecx, r.stack[0]);
    let eax = match moved {
        0 => r.eax & !0xff,
        n => r.ecx + 0x48 + 16 * n,
    };
    Ok(Return::void(eax, 4))
}

/// E37GridOps::M6610 (0x4f6610): thiscall on the grid with `(src, a, b)`, ret 0xc; eax is the grid. Declines a source
/// with one point (the asm's bounds loop would not end) and no grid with a source.
pub(super) fn grid_ops_m6610(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [src, a, b, ..] = r.stack;
    let eax = copy_grid_at(ctx.host, &mut ctx.mem, r.esp, r.ecx, src, a, b)
        .ok_or(Decline::Unsupported("a grid with one point, or none with a source"))?;
    Ok(Return::void(eax, 12))
}

/// `E37GridOps::M6610` entered at `entry` with `(src, a, b)`, as the binding runs it: the grid, or `None` where the
/// binding declines (nothing changed on that path). The seeds run here too ([`super::ray_seeds_at`]).
pub(crate) fn copy_grid_at(
    host: &dyn Host,
    mem: &mut Mem,
    entry: u32,
    grid: u32,
    src: u32,
    a: u32,
    b: u32,
) -> Option<u32> {
    let mut calls = GridOps { host, mem: mem.clone(), entry };
    super::on_grids(host, mem, &[grid, src], |s| layout::copy_grid(&mut calls, s, grid, src, a, b))
}

/// `CColGrid::SampleA` on `grid` with `(index, t, out_1, out_2)`. Eax as the original leaves it: `out_1`, or 0 (the grid's
/// data word) when the grid has no data.
pub(crate) fn sample_a_at(mem: &mut Mem, grid: u32, index: u32, t: f32, out_1: u32, out_2: u32) -> u32 {
    let samples = layout::edge_sample(mem, grid, index as usize, t);
    store_samples(mem, grid, out_1, out_2, samples)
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

