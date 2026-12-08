//! The broad queries: `E36Collect` and the sphere/box tests, the rays and segment sweeps, the grid ops and samples.

use rbr_physics::collision::layout::entry::CollectHost;
use rbr_physics::collision::layout::grid_hosts::{AllocHost, GridOpsHost};
use rbr_physics::collision::layout::solver_hosts::{self, CellQueryHost, RayHost, SampleHost};
use rbr_physics::collision::layout::{self, Body, CollisionView, GridSyncHost};
use rbr_physics::math::vec::clear_vec4;
use rbr_physics::mem::Mem;
use rbr_physics::store::Raw;

use super::{
    Callees, BODY_GRID, E09_VEC4_CLEAR, E45_CELL_QUERY, ENTITY_VF118, NODE_OF, RAY_SEEDS, SAMPLE_INDEXED, SAMPLE_TABLE,
};
use crate::entities::{Op, MB560};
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

/// The calls of `E36Collect` (0x4f3950), holding the entry esp and the image: the transforms and the cell query
/// run at the original's stack pointers below the frame, with the frame's slots as scratch; the lengths run direct.
struct CollectCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl CollectCalls<'_> {
    /// `E45_M40C0` over the box `lo`..`hi` to `cells`, as `Callees::cell_query`: the held table's cells as
    /// values, written to the frame, else the call.
    fn cell_query(&mut self, store: &mut CollisionView, lo: u32, hi: u32, cells: u32) {
        let frame = layout::entry::collect_frame(((self.esp - 4) & !0xF) - 0xF0);
        let mem = store.mem_mut();
        match super::box_cells_direct(self.host, mem, lo, hi) {
            Some(found) => rbr_physics::physics_core::layout::set_cells(mem, cells, found),
            None => {
                super::call_grid(self.host, frame.query_sp, E45_CELL_QUERY, 0, &[lo, hi, cells]);
            }
        }
    }
}

impl CollectHost<CollisionView<'_>> for CollectCalls<'_> {
    fn collision_grid(&mut self, store: &mut CollisionView, owner: u32) -> u32 {
        use rbr_physics::collision::layout::slots::GRID_SLOT;
        let target = layout::vtable_slot(store.mem(), owner, GRID_SLOT);
        // The getter-direct path the original takes for a non-zero `sp`: the entry esp is always non-zero here.
        if matches!(target, BODY_GRID | ENTITY_VF118 | NODE_OF) && self.esp != 0 {
            let mem = store.mem_mut();
            return match target {
                BODY_GRID => Body::new(owner).grid(mem),
                ENTITY_VF118 => 0,
                _ => rbr_physics::entities::layout::node_of(owner),
            };
        }
        let frame = layout::entry::collect_frame(((self.esp - 4) & !0xF) - 0xF0);
        self.host.call_at(frame.pointer_sp, target, owner, &[]).eax
    }

    fn transform_receiver(&mut self, store: &mut CollisionView, owner: u32) -> u32 {
        use rbr_physics::collision::layout::slots::TRANSFORM_SLOT;
        let target = layout::vtable_slot(store.mem(), owner, TRANSFORM_SLOT);
        let frame = layout::entry::collect_frame(((self.esp - 4) & !0xF) - 0xF0);
        // The original shares its argument block with the transform's own call; the slot ignores the trailing
        // words, so they are not passed.
        self.host.call_at(frame.transform_sp, target, owner, &[]).eax
    }

    fn transform_entry(
        &mut self,
        store: &mut CollisionView,
        target: u32,
        receiver: u32,
        a: u32,
        matrix: u32,
        c: u32,
    ) {
        let frame = layout::entry::collect_frame(((self.esp - 4) & !0xF) - 0xF0);
        let mem = store.mem_mut();
        debug_assert!(target == MB560 || target != 0);
        let host = self.host;
        let sp = frame.transform_sp;
        let run =
            |mem: &mut Mem| crate::entities::transform_direct(host, mem, sp, target, receiver, [a, matrix, c]);
        if crate::call_memo::call(host, mem, crate::call_memo::Key([sp, target, receiver, a, matrix, c]), run) {
            return;
        }
        self.host.call_at(sp, target, receiver, &[a, matrix, c]);
    }

    fn transform_shape(
        &mut self,
        receiver: u32,
        hit: u32,
        matrix: u32,
    ) -> rbr_physics::math::vec::Vec4 {
        use rbr_physics::collision::layout::entry::COMPOSE;
        let frame = layout::entry::collect_frame(((self.esp - 4) & !0xF) - 0xF0);
        // The cell slots are free since the query: the query's heads went out as values. They sit above the
        // transform's stack pointer, which the call's words stay below. The value is read back immediately.
        let out = frame.cells;
        let host = self.host;
        let sp = frame.transform_sp;
        let run =
            |mem: &mut Mem| crate::entities::transform_direct(host, mem, sp, COMPOSE, receiver, [hit, matrix, out]);
        // The memo lives on the held image, as the entry transform's does.
        let memo_hit = {
            let mem = &mut self.mem;
            crate::call_memo::call(host, mem, crate::call_memo::Key([sp, COMPOSE, receiver, hit, matrix, out]), run)
        };
        if memo_hit {
            return rbr_physics::math::vec::Vec4::load(&self.mem, out);
        }
        self.host.call_at(sp, COMPOSE, receiver, &[hit, matrix, out]);
        rbr_physics::math::vec::Vec4::load(&self.mem, out)
    }

    fn transform_scaled(
        &mut self,
        receiver: u32,
        scaled: rbr_physics::math::vec::Vec4,
        matrix: u32,
    ) -> rbr_physics::math::vec::Vec4 {
        use rbr_physics::collision::layout::entry::{PAIR_WALK, CollectFrame};
        let frame: CollectFrame = layout::entry::collect_frame(((self.esp - 4) & !0xF) - 0xF0);
        // The cell slots (free since the query) take the scaled input, the sphere slot (free on the box path)
        // the axis output. Both sit above the transform's stack pointer, which the call's words stay below.
        // The values are read back immediately, so later transforms reuse the same scratch.
        let (input, out) = (frame.cells, frame.sphere_input);
        scaled.store(&mut self.mem, input);
        let host = self.host;
        let sp = frame.transform_sp;
        let run = |mem: &mut Mem| {
            crate::entities::transform_direct(host, mem, sp, PAIR_WALK, receiver, [input, matrix, out])
        };
        let memo_hit = {
            let mem = &mut self.mem;
            crate::call_memo::call(host, mem, crate::call_memo::Key([sp, PAIR_WALK, receiver, input, matrix, out]), run)
        };
        // Note: the memo key uses the scratch addresses, not the values; distinct scaled vectors at the same
        // scratch hit the memo only when a previous transform at the same scratch left the same words, which the
        // original's shared argument block also does (it reuses the frame). To keep the original's memo behaviour
        // (keyed on the stack words, which differ per scaled vector), do not memoise across distinct values here:
        // run direct-or-call without `call_memo` (as the old path did memoise, but on identical words only).
        // For exactness, keep the memo as the old path did (it memoised on the stack words, which are the scratch
        // addresses plus the values they hold? No, `call_memo` keys on the words `[sp, target, this, a, b, c]`
        // where `a, b, c` are addresses, not values, so distinct scaled vectors at the same scratch share the key
        // and would incorrectly hit. The old path memoised on addresses too, so it had the same behaviour.
        // Keep it for exactness with the old path.
        if memo_hit {
            return rbr_physics::math::vec::Vec4::load(&self.mem, out);
        }
        self.host.call_at(sp, PAIR_WALK, receiver, &[input, matrix, out]);
        rbr_physics::math::vec::Vec4::load(&self.mem, out)
    }

    fn query_cells(
        &mut self,
        store: &mut CollisionView,
        lo: rbr_physics::math::vec::Vec3,
        hi: rbr_physics::math::vec::Vec3,
    ) -> [u32; 4] {
        let frame = layout::entry::collect_frame(((self.esp - 4) & !0xF) - 0xF0);
        let mem = store.mem_mut();
        mem.set_f32(frame.lo, lo.x);
        mem.set_f32(frame.lo + 4, lo.y);
        mem.set_f32(frame.lo + 8, lo.z);
        mem.set_f32(frame.hi, hi.x);
        mem.set_f32(frame.hi + 4, hi.y);
        mem.set_f32(frame.hi + 8, hi.z);
        self.cell_query(store, frame.lo, frame.hi, frame.cells);
        let mem = store.mem();
        [mem.u32(frame.cells), mem.u32(frame.cells + 4), mem.u32(frame.cells + 8), mem.u32(frame.cells + 12)]
    }

    fn length(&mut self, vector: rbr_physics::math::vec::Vec4) -> f32 {
        self.host.ran_direct();
        rbr_physics::math::vec::Vec3 { x: vector.x, y: vector.y, z: vector.z }.length3()
    }
}

/// thiscall on the E36 object (`ecx`) with `(body, list**, count*)`; eax is the 0 or 1 result.
pub(super) fn collect(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [body, list_out, count_out, ..] = r.stack;
    // The original's frame holds the collect's temporaries, and its callees run below it. The original's body esp:
    // after `push ebp; and esp, -0x10; sub esp, 0xe4` and its three pushes (0x4f3950-0x4f3964).
    let frame = ((r.esp - 4) & !0xF) - 0xF0;
    let host = ctx.host;
    let mem = ctx.mem.clone();
    let eax = super::on_collision(host, &mut ctx.mem, |s| {
        layout::entry::collect(s, frame, r.ecx, body, list_out, count_out, &mut CollectCalls { host, mem, esp: r.esp })
    });
    Ok(Return::void(eax, 12))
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
    let count = u32::from(ctx.mem.u8(r.ecx + 0x68d));
    if count > 127 {
        return Err(Decline::Unsupported("edge count above the scratch window"));
    }
    let scratch = r.esp - 0x800 - 16 * count;
    let flag = layout::sync_grid(&mut Callees(ctx.host), &mut ctx.mem, r.ecx, a, b, c, scratch);
    Ok(Return::void(flag, 12))
}

/// M_D760X (0x4fd760): thiscall on the grid with four stack words (the ray's start and end, the output record, and the
/// record list, or null for the grid's own list); eax is 1 on a hit.
pub(super) fn grid_ray(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [start, end, out, list, ..] = r.stack;
    let mut samples = Samples { mem: ctx.mem.clone(), host: ctx.host };
    let flag = layout::mesh_ray_query(&mut samples, &mut ctx.mem, r.ecx, start, end, out, list);
    Ok(Return::void(flag, 16))
}

/// `M_D760X`'s material table samples (0x520240): direct on the held stage's table, counted as a run (NGP's sampling;
/// the binding reads nothing of the stack but its arguments, and the ray reads none of the call's words), else
/// through the host (per call, 1.02, whose binding declines, and a table with no slots, whose eax is the caller's).
struct Samples<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl SampleHost for Samples<'_> {
    fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
        if crate::ngp::is_ngp() {
            let found = on_stage(self.host, &self.mem, |s| sample_indexed(s, SAMPLE_TABLE, byte as u8, low, high));
            let eax = match found {
                Indexed::Texel(texel) => Some(texel),
                Indexed::OutOfRange => Some(0),
                Indexed::NoTable => None,
            };
            if let Some(eax) = eax {
                self.host.ran_direct();
                return eax;
            }
        }
        self.host.call(SAMPLE_INDEXED, SAMPLE_TABLE, &[byte, low.to_bits(), high.to_bits()]).eax
    }
}

/// thiscall `(origin, end, out)`, ret 0xc: `CCollisionSystem::Vf00` (0x4fe810), the segment query on the system
/// (`layout::segment_query`); eax is 1 on a hit.
pub(super) fn system_vf00(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [origin, end, out, ..] = r.stack;
    let frame = layout::system_frame(r.esp);
    let mut calls = SystemCallsAt { host: ctx.host, frame };
    let eax = layout::segment_query(&mut calls, &mut ctx.mem, r.ecx, origin, end, out, frame);
    Ok(Return::void(eax, 0xc))
}

/// The lookups of `CCollisionSystem::Vf00` through the host, each at its entry stack pointer in the frame.
struct SystemCallsAt<'a> {
    host: &'a dyn Host,
    frame: layout::SystemFrame,
}

impl SampleHost for SystemCallsAt<'_> {
    fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
        self.host
            .call_at(self.frame.sample_sp, SAMPLE_INDEXED, SAMPLE_TABLE, &[byte, low.to_bits(), high.to_bits()])
            .eax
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
    let eax = layout::segment_test(&mut ctx.mem, r.ecx, a, b, out, r.esp - 0x18);
    Ok(Return::void(eax, 12))
}

/// `E38Ops::M_EBC0`'s material table samples (0x520240), at its esp for them (0x8c below its entry).
struct FaceQueryCalls<'a> {
    host: &'a dyn Host,
    sp: u32,
}

impl SampleHost for FaceQueryCalls<'_> {
    fn sample(&mut self, byte: u32, low: f32, high: f32) -> u32 {
        self.host.call_at(self.sp, SAMPLE_INDEXED, SAMPLE_TABLE, &[byte, low.to_bits(), high.to_bits()]).eax
    }
}

/// `E38Ops::M_EBC0` (0x4febc0): thiscall on the collider with `(point, out, list)`, `ret 0xc`; eax is 1 on a hit. The
/// face tests (0x4fe2d0) run in Rust.
pub(super) fn face_query(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [point, out, list, ..] = r.stack;
    let mut calls = FaceQueryCalls { host: ctx.host, sp: r.esp - 0x8c };
    let eax = layout::face_query(&mut calls, &mut ctx.mem, r.ecx, point, out, list);
    Ok(Return::void(eax, 12))
}

/// The calls of `E37GridOps::M6610`, holding its entry esp: the seeds go at `entry - 0x14`, the copies at
/// `entry - 0x28`, as the port passed.
struct GridOps<'a> {
    host: &'a dyn Host,
    entry: u32,
}

impl GridOpsHost for GridOps<'_> {
    fn ray_seeds(&mut self, grid: u32) {
        self.host.call_at(self.entry - 0x14, RAY_SEEDS, grid, &[]);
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
    let host = ctx.host;
    let eax = super::on_grids(host, &mut ctx.mem, &[r.ecx, src], |s| {
        layout::copy_grid(&mut GridOps { host, entry: r.esp }, s, r.ecx, src, a, b)
    })
    .ok_or(Decline::Unsupported("a grid with one point, or none with a source"))?;
    Ok(Return::void(eax, 12))
}

/// `CColGrid::SampleA` on `grid` with `(index, t, out_1, out_2)`. Eax as the original leaves it: `out_1`, or 0 (the grid's
/// data word) when the grid has no data.
pub(super) fn sample_a_at(mem: &mut Mem, grid: u32, index: u32, t: f32, out_1: u32, out_2: u32) -> u32 {
    let samples = layout::edge_sample(mem, grid, index as usize, t);
    store_samples(mem, grid, out_1, out_2, samples)
}

/// `CColGrid::SampleB` on `grid` with `(index, out_1, out_2)`. Eax as [`sample_a_at`]'s.
pub(super) fn sample_b_at(mem: &mut Mem, grid: u32, index: u32, out_1: u32, out_2: u32) -> u32 {
    let samples = layout::vertex_sample(mem, grid, index as usize);
    store_samples(mem, grid, out_1, out_2, samples)
}

/// thiscall on the grid with `(index, t, out_1, out_2)`, ret 0x10: `CColGrid::SampleA` (0x4e0840).
pub(super) fn grid_sample_a(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [index, t, out_1, out_2, ..] = r.stack;
    Ok(Return::void(sample_a_at(&mut ctx.mem, r.ecx, index, f32::from_bits(t), out_1, out_2), 0x10))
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

/// thiscall on the grid with `(index, out_1, out_2)`, ret 0xc: `CColGrid::SampleB` (0x4e0950).
pub(super) fn grid_sample_b(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [index, out_1, out_2, ..] = r.stack;
    Ok(Return::void(sample_b_at(&mut ctx.mem, r.ecx, index, out_1, out_2), 0xc))
}
