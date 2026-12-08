//! `E90Group`'s build (0x601270-0x602fe0): the segment, particle, spring, pin and bend pools.

use rbr_physics::entities::layout;
use rbr_physics::math::vec::Vec3;
use rbr_physics::mem::Mem;

use crate::enter;
use crate::{Ctx, Decline, Host, Regs, Return};

/// The group build's entry frame, which places the calls but `build_post`.
struct E90BuildHost<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: u32,
}

impl E90BuildHost<'_> {
    /// `CFenceHandler::BuildPost` (0x602fe0) entered at `sp`.
    fn build_post_at(&mut self, sp: u32, handler: u32, segment: u32, dummies: u32, mem: u32) -> u32 {
        let esp = enter(self.host, &mut self.mem, sp, &[segment, dummies, mem]);
        let mut calls = E90SegmentHost { host: self.host, mem: self.mem.clone(), frame: esp };
        layout::build_fence_post(&mut self.mem, handler, segment, dummies, mem, &mut calls)
    }
}

impl rbr_physics::entities::layout::FenceGroupCalls for E90BuildHost<'_> {
    fn allocate(&mut self, size: u32) -> u32 {
        self.host.call_at(self.frame - 0x28, 0x70bec2, 0, &[size]).eax
    }

    /// `E90SegPool::Init` (0x601270).
    fn init(&mut self, pool: u32, count: u32, mem: u32) -> u32 {
        let esp = enter(self.host, &mut self.mem, self.frame - 0x2c, &[count, mem]);
        layout::init_segment_pool(
            &mut self.mem,
            pool,
            count,
            mem,
            &mut E90SegPoolHost { host: self.host, frame: esp },
        )
    }

    /// `CFenceHandler::BuildPost` (0x602fe0): the first post and the loop's posts.
    fn build_first_post(&mut self, handler: u32, segment: u32, dummies: u32, mem: u32) -> u32 {
        self.build_post_at(self.frame - 0x30, handler, segment, dummies, mem)
    }

    fn build_next_post(&mut self, handler: u32, segment: u32, dummies: u32, mem: u32) -> u32 {
        self.build_post_at(self.frame - 0x34, handler, segment, dummies, mem)
    }

    /// `CFenceHandler::BuildSpan` (0x6029b0).
    fn build_span(&mut self, handler: u32, span: u32, prev: u32, post: u32, dummy: u32, mem: u32) -> u32 {
        let esp = enter(self.host, &mut self.mem, self.frame - 0x40, &[span, prev, post, dummy, mem]);
        let mut calls = E90SegmentHost { host: self.host, mem: self.mem.clone(), frame: esp };
        layout::build_fence_span(&mut self.mem, handler, span, prev, post, dummy, mem, &mut calls)
    }
}

/// The `Init` frame, which places each call at the original's depth. `release` is split: the `Init` path at `-0x24`,
/// the destroy path at `-0x20`.
struct E90SegPoolHost<'a> {
    host: &'a dyn Host,
    frame: u32,
}

/// `E90Seg::E90Seg` and `E90Seg::~E90Seg`, the element functions of the segment array's iterators.
const SEG_CTOR: u32 = 0x600ff0;
const SEG_DTOR: u32 = 0x601030;
/// The CRT's `eh vector constructor iterator` and `eh vector destructor iterator` (stdcall), and `operator delete`.
const VECTOR_CTOR: u32 = 0x70c408;
const VECTOR_DTOR: u32 = 0x70c4da;
const DELETE: u32 = 0x70c260;
const SEG_SIZE: u32 = 0x78;

impl rbr_physics::entities::layout::SegmentPoolCalls for E90SegPoolHost<'_> {
    fn allocate(&mut self, size: u32) -> u32 {
        self.host.call_at(self.frame - 0x24, 0x70bec2, 0, &[size]).eax
    }

    fn construct_all(&mut self, segments: u32, count: u32) {
        self.host.call_at(self.frame - 0x34, VECTOR_CTOR, 0, &[segments, SEG_SIZE, count, SEG_CTOR, SEG_DTOR]);
    }

    fn destroy_all(&mut self, segments: u32, count: u32) {
        self.host.call_at(self.frame - 0x30, VECTOR_DTOR, 0, &[segments, SEG_SIZE, count, SEG_DTOR]);
    }

    fn release_init(&mut self, block: u32) {
        self.release_at(self.frame - 0x24, block)
    }

    fn release_destroy(&mut self, block: u32) {
        self.release_at(self.frame - 0x20, block)
    }
}

impl E90SegPoolHost<'_> {
    fn release_at(&mut self, sp: u32, block: u32) {
        self.host.call_at(sp, DELETE, 0, &[block]);
    }
}

/// thiscall, no args, `ret 0`: `E90Seg::E90Seg` (0x600ff0), the cleared pools. Eax is the segment.
pub(super) fn e90_seg_ctor_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let eax = layout::construct_segment(&mut ctx.mem, r.ecx);
    Ok(Return::void(eax, 0))
}

/// thiscall, no args, `ret 0`: `E90Seg::~E90Seg` (0x601030), the pools emptied and their owned storage deleted.
pub(super) fn e90_seg_dtor_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    layout::destroy_segment(&mut ctx.mem, r.ecx, &mut E90SegPoolHost { host: ctx.host, frame: r.esp });
    Ok(Return::void(0, 0))
}

impl E90SegmentHost<'_> {
    /// `E90Seg::Init` (0x605b60) entered at `sp`.
    fn init_at(&mut self, sp: u32, segment: u32, dummy: u32) {
        let esp = enter(self.host, &mut self.mem, sp, &[dummy]);
        let mut calls = E90SegInitHost { host: self.host };
        layout::init_segment(&mut self.mem, segment, dummy, &mut calls);
        let _ = esp;
    }

    /// `E90PartPool::Init` (0x6026a0) entered at `sp`.
    fn parts_init_at(&mut self, sp: u32, segment: u32, count: u32, mem: u32) -> u32 {
        let esp = enter(self.host, &mut self.mem, sp, &[count, mem]);
        layout::init_particle_pool(&mut self.mem, segment, count, mem, &mut E90PoolHost { host: self.host, frame: esp })
    }

    /// `E90PtrTab::Init` (0x6027a0) entered at `sp`.
    fn springs_init_at(&mut self, sp: u32, segment: u32, count: u32, mem: u32) -> u32 {
        let esp = enter(self.host, &mut self.mem, sp, &[count, mem]);
        layout::init_spring_table(&mut self.mem, segment, count, mem, &mut E90PoolHost { host: self.host, frame: esp })
    }
}

/// The pool and segment adders, `E90Seg::Init` and the pool inits are not leaves: they keep their calls. The adders are
/// leaves called with exactly the words they pop, which the host runs without writing them: run here as a run counted.
/// The post or span build's frame, which places the single-depth calls.
struct E90SegmentHost<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: u32,
}

impl rbr_physics::entities::layout::FenceSegmentCalls for E90SegmentHost<'_> {
    /// `E90Seg::Init` (0x605b60).
    /// `E90Seg::Init` in the post (frame - 0x3c) and the span (frame - 0xa4).
    fn init_post(&mut self, segment: u32, dummy: u32) {
        self.init_at(self.frame - 0x3c, segment, dummy)
    }

    fn init_span(&mut self, segment: u32, dummy: u32) {
        self.init_at(self.frame - 0xa4, segment, dummy)
    }

    fn parts_init_post(&mut self, segment: u32, count: u32, mem: u32) -> u32 {
        self.parts_init_at(self.frame - 0x40, segment, count, mem)
    }

    fn parts_init_span(&mut self, segment: u32, count: u32, mem: u32) -> u32 {
        self.parts_init_at(self.frame - 0xa8, segment, count, mem)
    }

    fn springs_init_post(&mut self, segment: u32, count: u32, mem: u32) -> u32 {
        self.springs_init_at(self.frame - 0x40, segment, count, mem)
    }

    fn springs_init_span(&mut self, segment: u32, count: u32, mem: u32) -> u32 {
        self.springs_init_at(self.frame - 0xa8, segment, count, mem)
    }

    fn bends_init(&mut self, segment: u32, count: u32, mem: u32) -> u32 {
        let esp = enter(self.host, &mut self.mem, self.frame - 0x40, &[count, mem]);
        layout::init_bend_pool(&mut self.mem, segment, count, mem, &mut E90PoolHost { host: self.host, frame: esp })
    }

    fn pins_init(&mut self, segment: u32, count: u32, mem: u32) -> u32 {
        let esp = enter(self.host, &mut self.mem, self.frame - 0xa8, &[count, mem]);
        layout::init_pin_pool(&mut self.mem, segment, count, mem, &mut E90PoolHost { host: self.host, frame: esp })
    }

    fn add_particle(&mut self, segment: u32, pos: Vec3, inv_mass: f32) -> u32 {
        self.host.ran_direct();
        layout::add_particle(&mut self.mem, segment, pos, inv_mass)
    }

    fn add_pin(&mut self, segment: u32, particle: u32) {
        self.host.ran_direct();
        layout::add_pin(&mut self.mem, segment, particle);
    }

    fn add_spring(&mut self, segment: u32, a: u32, b: u32, kind: u32, stiffness: f32) -> u32 {
        self.host.ran_direct();
        layout::add_spring(&mut self.mem, segment, a, b, kind, stiffness)
    }

    fn add_fixed(&mut self, segment: u32, spring: u32) {
        self.host.ran_direct();
        layout::add_fixed(&mut self.mem, segment, spring);
    }

    fn add_bend(&mut self, segment: u32, spring: u32, particle: u32) {
        self.host.ran_direct();
        layout::add_bend(&mut self.mem, segment, spring, particle);
    }
}

/// `E90Group::Build` (0x601470), called at `sp` as the host would call it. Native allocation keeps the original
/// placement; the group loop and its segment/dummy links run through the typed layout port.
pub(super) fn build(host: &dyn Host, mem: &mut Mem, sp: u32, group: u32) {
    let esp = enter(host, mem, sp, &[]);
    layout::build_fence_group(mem, group, &mut E90BuildHost { host, mem: mem.clone(), frame: esp });
}

/// The D3DX normalise is a leaf called with exactly its words: run here as a run counted.
struct E90SegInitHost<'a> {
    host: &'a dyn Host,
}

impl rbr_physics::entities::layout::SegmentInitCalls for E90SegInitHost<'_> {
    fn normalize(&mut self, v: Vec3) -> Vec3 {
        self.host.ran_direct();
        layout::d3dx_vec3_normalize(v)
    }
}

/// The pool init's frame, which places that pool's calls.
struct E90PoolHost<'a> {
    host: &'a dyn Host,
    frame: u32,
}

impl E90PoolHost<'_> {
    /// `operator new[]` (0x70bf84) entered at `sp`.
    fn alloc(&mut self, sp: u32, size: u32) -> u32 {
        self.host.call_at(sp, 0x70bf84, 0, &[size]).eax
    }

    /// `operator delete[]` (0x70c27e) entered at `sp`.
    fn free(&mut self, sp: u32, block: u32) {
        self.host.call_at(sp, 0x70c27e, 0, &[block]);
    }
}

impl rbr_physics::entities::layout::ClothPoolCalls for E90PoolHost<'_> {
    fn allocate_pod(&mut self, size: u32) -> u32 {
        self.alloc(self.frame - 0x10, size)
    }

    fn release_pod(&mut self, block: u32) {
        self.free(self.frame - 0x0c, block)
    }

    fn allocate_particles(&mut self, size: u32) -> u32 {
        self.alloc(self.frame - 0x24, size)
    }

    fn release_particles(&mut self, block: u32) {
        self.free(self.frame - 0x24, block)
    }

    fn allocate_spring_blocks(&mut self, size: u32) -> u32 {
        self.alloc(self.frame - 0x18, size)
    }

    fn allocate_spring_ptrs(&mut self, size: u32) -> u32 {
        self.alloc(self.frame - 0x1c, size)
    }
    fn construct(&mut self, _element: u32) {
        // `E90_PartCtor` (0x602220) is `mov eax, ecx; ret`, a leaf run without words.
        self.host.ran_direct();
    }
}
