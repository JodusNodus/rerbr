//! `E90Group`'s build (0x601270-0x602fe0): the segment, particle, spring, pin and bend pools.

use crate::entities::layout;
use crate::math::vec::Vec3;
use crate::mem::Mem;

use crate::step::enter;
use crate::step::Host;

/// The group build's entry frame, which places the calls but `build_post`.
struct E90BuildHost<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: u32,
}

impl E90BuildHost<'_> {
    /// `CFenceHandler::BuildPost` (0x602fe0) entered at `sp`.
    fn build_post_at(&mut self, sp: u32, handler: u32, segment: u32, dummies: u32, mem: u32) -> u32 {
        let esp = enter(self.host, sp);
        let mut calls = E90SegmentHost { host: self.host, mem: self.mem.clone(), frame: esp };
        layout::build_fence_post(&mut self.mem, handler, segment, dummies, mem, &mut calls)
    }
}

impl crate::entities::layout::FenceGroupCalls for E90BuildHost<'_> {
    fn allocate(&mut self, size: u32) -> u32 {
        self.host.call_at(self.frame - 0x28, 0x70bec2, 0, &[size]).eax
    }

    /// `E90SegPool::Init` (0x601270).
    fn init(&mut self, pool: u32, count: u32, mem: u32) -> u32 {
        let esp = enter(self.host, self.frame - 0x2c);
        let mut calls = E90SegPoolHost { host: self.host, mem: self.mem.clone(), frame: esp, release_sp: esp - 0x24 };
        layout::init_segment_pool(&mut self.mem, pool, count, mem, &mut calls)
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
        let esp = enter(self.host, self.frame - 0x40);
        let mut calls = E90SegmentHost { host: self.host, mem: self.mem.clone(), frame: esp };
        layout::build_fence_span(&mut self.mem, handler, span, prev, post, dummy, mem, &mut calls)
    }

    fn dummy_word(&self, mem: &Mem, at: u32) -> u32 {
        self.host.typed().entities.word(mem, at)
    }

    fn set_dummy_word(&mut self, mem: &mut Mem, at: u32, value: u32) {
        self.host.typed().entities.set_word(mem, at, value);
    }
}

/// The segment pool's calls, holding the entry esp of `Init` or of `~E90Seg`: `operator delete` enters at `-0x24`
/// from `Init`, at `-0x20` from the destructor (`release_sp`).
struct E90SegPoolHost<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: u32,
    release_sp: u32,
}

/// `operator delete` and the segment stride.
const DELETE: u32 = 0x70c260;
const SEG_SIZE: u32 = 0x78;

impl crate::entities::layout::SegmentPoolCalls for E90SegPoolHost<'_> {
    fn allocate(&mut self, size: u32) -> u32 {
        self.host.call_at(self.frame - 0x24, 0x70bec2, 0, &[size]).eax
    }

    fn construct_all(&mut self, segments: u32, count: u32) {
        self.host.ran_direct();
        let n = (count as i32).max(0) as u32;
        for i in 0..n {
            layout::construct_segment(&mut self.mem, segments.wrapping_add(i.wrapping_mul(SEG_SIZE)));
        }
    }

    fn destroy_all(&mut self, segments: u32, count: u32) {
        self.host.ran_direct();
        let n = (count as i32).max(0) as u32;
        let esp = crate::step::enter(self.host, self.frame - 0x30);
        for i in (0..n).rev() {
            let seg = segments.wrapping_add(i.wrapping_mul(SEG_SIZE));
            let mut calls =
                E90SegPoolHost { host: self.host, mem: self.mem.clone(), frame: esp, release_sp: esp - 0x20 };
            layout::destroy_segment(&mut self.mem, seg, &mut calls);
        }
    }

    fn release(&mut self, block: u32) {
        self.host.call_at(self.release_sp, DELETE, 0, &[block]);
    }
}

impl E90SegmentHost<'_> {
    /// `E90Seg::Init` (0x605b60) entered at `sp`.
    fn init_at(&mut self, sp: u32, segment: u32, dummy: u32) {
        enter(self.host, sp);
        layout::init_segment(&mut self.mem, segment, dummy, &mut E90SegInitHost { host: self.host });
    }

    /// `E90PartPool::Init` (0x6026a0) entered at `sp`.
    fn parts_init_at(&mut self, sp: u32, segment: u32, count: u32, mem: u32) -> u32 {
        let esp = enter(self.host, sp);
        layout::init_particle_pool(&mut self.mem, segment, count, mem, &mut E90PoolHost { host: self.host, frame: esp })
    }

    /// `E90PtrTab::Init` (0x6027a0) entered at `sp`.
    fn springs_init_at(&mut self, sp: u32, segment: u32, count: u32, mem: u32) -> u32 {
        let esp = enter(self.host, sp);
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

impl crate::entities::layout::FenceSegmentCalls for E90SegmentHost<'_> {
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
        let esp = enter(self.host, self.frame - 0x40);
        layout::init_bend_pool(&mut self.mem, segment, count, mem, &mut E90PoolHost { host: self.host, frame: esp })
    }

    fn pins_init(&mut self, segment: u32, count: u32, mem: u32) -> u32 {
        let esp = enter(self.host, self.frame - 0xa8);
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

    fn dummy_word(&self, mem: &Mem, at: u32) -> u32 {
        self.host.typed().entities.word(mem, at)
    }
}

/// `E90Group::Build` (0x601470), called at `sp` as the host would call it. Native allocation keeps the original
/// placement; the group loop and its segment/dummy links run through the typed layout port.
pub(super) fn build(host: &dyn Host, mem: &mut Mem, sp: u32, group: u32) {
    let esp = enter(host, sp);
    layout::build_fence_group(mem, group, &mut E90BuildHost { host, mem: mem.clone(), frame: esp });
}

/// The D3DX normalise is a leaf called with exactly its words: run here as a run counted.
struct E90SegInitHost<'a> {
    host: &'a dyn Host,
}

impl crate::entities::layout::SegmentInitCalls for E90SegInitHost<'_> {
    fn normalize(&mut self, v: Vec3) -> Vec3 {
        self.host.ran_direct();
        layout::d3dx_vec3_normalize(v)
    }

    fn dummy_word(&self, mem: &Mem, at: u32) -> u32 {
        self.host.typed().entities.word(mem, at)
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

impl crate::entities::layout::ClothPoolCalls for E90PoolHost<'_> {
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
