//! `E33Mat34::CollideInit` (0x51bd30) and the grid copy it uses.

use crate::entities::layout;
use crate::entities::layout::CollideHost;
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::physics_core::layout::ZERO_VEC4;

use crate::step::Host;

/// `E33Mat34::CollideInit`'s calls at the original's stack pointers; `s` is the frame base
/// (`((entry - 4) & !0xf) - 0x860`, as the port's `CollideFrame`), which places each call.
struct CollideCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    s: u32,
}

impl CollideHost for CollideCalls<'_> {
    fn init_block(&mut self) {
        // The frame's query words at `+0x90` (the port's `WORDS`).
        crate::step::car_body::init_sub_block(self.host, &mut self.mem, self.s + 0x90);
    }

    fn gate_boxes(&mut self, body: u32) -> (Vec4, Vec4) {
        // The gate boxes at `+0xc0` and `+0xb0` (the port's `GATE_A` and `GATE_B`), through the kind dispatch.
        let (a, b) = (self.s + 0xc0, self.s + 0xb0);
        crate::step::entities::dispatch::entity_box(self.host, &mut self.mem, body, self.s - 0xc, a, b);
        (Vec4::load(&self.mem, a), Vec4::load(&self.mem, b))
    }

    fn segment_gate(&mut self, host: u32, a: Vec4, b: Vec4) -> u32 {
        // `E39_SegTest70`'s port, counted as its run.
        self.host.ran_direct();
        crate::step::collision::segment_test_at(self.host, &mut self.mem, host, a.xyz(), b.xyz(), 0)
    }

    fn transform(&mut self, body: u32) -> u32 {
        // Slot 0x30 is trivial on every class; the call's words are never read after it.
        crate::step::entities::dispatch::frame_of(self.host, &self.mem, body)
    }

    fn grid_source(&mut self, body: u32) -> u32 {
        crate::step::entities::dispatch::entity_grid(self.host, &self.mem, body)
    }

    fn build_grid(&mut self, source: u32, transform: u32, identity: u32) {
        self.host.ran_direct();
        let esp = self.s - 0x10;
        let grid = self.s + 0x190;
        crate::step::collision::copy_grid_at(self.host, &mut self.mem, esp, grid, source, transform, identity)
            .expect("a grid with one point, or none with a source");
    }

    fn copy_from(&mut self, _sp: u32, to: u32, from: u32) {
        crate::step::collision::copy_vec4(self.host, &mut self.mem, to, from);
    }

    fn ray_query(&mut self, _sp: u32, host: u32, a: u32, b: u32, out: u32) -> u32 {
        // `M_D760X` on the held grid, counted as its run (it writes no call words).
        let (a, b) = (crate::math::vec::Vec3::load(&self.mem, a), crate::math::vec::Vec3::load(&self.mem, b));
        crate::step::collision::mesh_ray_query_in(self.host, &mut self.mem, host, a, b, out, 0)
    }

    fn fallback_query(&mut self, _sp: u32, host: u32, a: u32, out: u32) -> u32 {
        // `E38Ops::M_EBC0`'s port, counted as its run.
        self.host.ran_direct();
        crate::step::collision::face_query_at(self.host, &mut self.mem, host, a, out, 0)
    }

    fn ray_clear(&mut self) {
        // The contact grid at `+0x190`.
        crate::step::collision::ray_clear_at(self.host, &mut self.mem, self.s + 0x190);
    }

    fn compose(&mut self, _sp: u32, identity: u32, point: u32, transform: u32, out: u32) {
        let row = crate::step::entities::load_row(self.host, &mut self.mem, point);
        let done = crate::step::entities::compose_a(self.host, &mut self.mem, identity, row, transform, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
    }

    fn alloc_event(&mut self, size: u32) -> u32 {
        // `E36AllocEvent`'s port, counted as its run.
        self.host.ran_direct();
        crate::step::collision::alloc_event_at(self.host, &mut self.mem, size)
    }

    fn init_event(&mut self, sp: u32, event: u32, kind: u32, body: u32, contact: u32, point: u32) -> u32 {
        // `CCollisionEvent::InitFull`'s port, counted as its run.
        let args = [kind, body, contact, ZERO_VEC4, point, 0];
        self.host.ran_direct();
        let esp = self.host.call_esp(sp);
        crate::step::collision::init_full_at(self.host, &mut self.mem, esp, event, args)
    }

    fn vertex_sample(&mut self, _sp: u32, grid: u32, index: u32, out_a: u32, out_b: u32) {
        // `CColGrid::SampleB`'s port, counted as its run.
        self.host.ran_direct();
        crate::step::collision::sample_b_at(&mut self.mem, grid, index, out_a, out_b);
    }

    fn edge_sample(&mut self, _sp: u32, grid: u32, index: u32, t: f32, out_a: u32, out_b: u32) {
        // `CColGrid::SampleA`'s port, counted as its run.
        self.host.ran_direct();
        crate::step::collision::sample_a_at(&mut self.mem, grid, index, t, out_a, out_b);
    }

    fn report(&mut self, sink: u32, event: u32) {
        // Slot 0x4 only the solver ever receives: a direct call with a vtable check, not a kind match.
        crate::collision::layout::expect_solver(&self.mem, sink);
        self.host.ran_direct();
        crate::collision::layout::list::insert(&mut self.mem, sink + 4, event);
    }

    fn lerp(&mut self, _sp: u32, a: u32, b: u32, t: f32, out: u32) {
        // `E11_VecLerp`'s port, a leaf binding: no call words, counted as its run.
        self.host.ran_direct();
        let v = Vec4::load(&self.mem, a).lerp(Vec4::load(&self.mem, b), t);
        v.store(&mut self.mem, out);
    }

    fn normalize(&mut self, _sp: u32, vector: u32) {
        // `E01Vec4::Normalize`'s port, a leaf binding.
        self.host.ran_direct();
        crate::collision::layout::vec4_normalize(&mut self.mem, vector);
    }

    fn length(&mut self, _sp: u32, vector: u32) -> f32 {
        crate::step::collision::length(self.host, &self.mem, vector)
    }

    fn body_flags(&self, mem: &Mem, body: u32) -> u32 {
        self.host.typed().entities.flags_at(body).unwrap_or_else(|| mem.u32(body + 0x60))
    }
}

/// `E33Mat34::CollideInit` on `this` with `(body, 0, sink)` from a caller, its eax.
pub(crate) fn collide_init(host: &dyn Host, sp: u32, this: u32, body: u32, sink: u32) -> u32 {
    host.ran_direct();
    let esp = host.call_esp(sp);
    let s = ((esp - 4) & !0xF) - 0x860;
    host.with_image(&mut |mem| {
        let mut calls = CollideCalls { host, mem: mem.clone(), s };
        Some(layout::collide_init(&mut calls, mem, this, body, sink, esp))
    })
    .expect("the port runs")
}
