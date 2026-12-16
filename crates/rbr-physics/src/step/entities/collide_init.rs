//! `E33Mat34::CollideInit` (0x51bd30) and the grid copy it uses.

use crate::collision::grid_copy::GridCopy;
use crate::collision::store::SurfaceRecord;
use crate::entities::layout;
use crate::entities::layout::CollideHost;
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;

use crate::step::Host;

/// `E33Mat34::CollideInit`'s calls at the original's stack pointers; `s` is the frame base
/// (`((entry - 4) & !0xf) - 0x860`, as the port's `CollideFrame`), which places each call.
struct CollideCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    s: u32,
    /// The leaves the segment gate's walk found (the original's collider list), which the queries after it read.
    leaves: Vec<u32>,
}

impl CollideHost for CollideCalls<'_> {
    fn init_block(&mut self) {
        // `CE36SubBlock::Init` on the contact's query words: counted (the walk holds them).
        self.host.ran_direct();
    }

    fn gate_boxes(&mut self, body: u32) -> (Vec4, Vec4) {
        // The gate boxes at `+0xc0` and `+0xb0` (the port's `GATE_A` and `GATE_B`), through the kind dispatch.
        let (a, b) = (self.s + 0xc0, self.s + 0xb0);
        crate::step::entities::dispatch::entity_box(self.host, &mut self.mem, body, self.s - 0xc, a, b)
    }

    fn segment_gate(&mut self, host: u32, a: Vec4, b: Vec4) -> u32 {
        // `E39_SegTest70`'s port, counted as its run.
        self.host.ran_direct();
        self.leaves = crate::step::collision::segment_test_at(self.host, &mut self.mem, host, a.xyz(), b.xyz());
        u32::from(!self.leaves.is_empty())
    }

    fn transform(&mut self, body: u32) -> u32 {
        // Slot 0x30 is trivial on every class; the call's words are never read after it.
        crate::step::entities::dispatch::frame_of(self.host, &self.mem, body)
    }

    fn grid_source(&mut self, body: u32) -> u32 {
        crate::step::entities::dispatch::entity_grid(self.host, &self.mem, body)
    }

    fn build_grid(&mut self, source: u32, transform: u32, identity: u32) -> GridCopy {
        self.host.ran_direct();
        self.host.call_esp(self.s - 0x10);
        crate::step::collision::copy_grid_value_at(self.host, &mut self.mem, source, transform, identity)
            .expect("a grid with one point, or none with a source")
    }

    fn copy_from(&mut self) {
        self.host.ran_direct();
    }

    fn ray_query(&mut self, host: u32, a: Vec3, b: Vec3) -> Option<SurfaceRecord> {
        // `M_D760X` on the held grid, counted as its run (it writes no call words).
        crate::step::collision::mesh_ray_hit_in(self.host, &mut self.mem, host, a, b, &self.leaves)
    }

    fn fallback_query(&mut self, host: u32, a: Vec3) -> Option<SurfaceRecord> {
        // `E38Ops::M_EBC0`'s port, counted as its run.
        self.host.ran_direct();
        crate::step::collision::face_hit_at(self.host, &mut self.mem, host, a, &self.leaves)
    }

    fn ray_clear(&mut self) {
        self.host.ran_direct();
    }

    fn compose(&mut self, out: u32, identity: u32, point: Vec4, transform: u32) -> Vec4 {
        crate::step::entities::compose_a(self.host, &mut self.mem, identity, point, transform, out)
    }

    fn alloc_event(&mut self, size: u32) -> u32 {
        // `E36AllocEvent`'s port, counted as its run.
        self.host.ran_direct();
        crate::step::collision::alloc_event_at(self.host, &mut self.mem, size)
    }

    fn init_event(&mut self, sp: u32, event: u32, kind: u32, body: u32, (point, payload): (Vec4, &[u32; 16])) -> u32 {
        // `CCollisionEvent::InitFull`'s port, counted as its run.
        self.host.ran_direct();
        let esp = self.host.call_esp(sp);
        let zero = Vec4::default();
        crate::step::collision::init_full_values(
            self.host,
            &mut self.mem,
            esp,
            event,
            [kind, body, 0],
            payload,
            [point, zero],
        )
    }

    fn vertex_sample(&mut self, grid: &GridCopy, index: u32, event: u32) {
        // `CColGrid::SampleB`'s port, counted as its run. The sample bytes through the collision view (a car
        // grid's sample data is a held stage block).
        self.host.ran_direct();
        crate::step::collision::on_collision(self.host, &mut self.mem, |s| {
            let (first, second) = grid.vertex_sample(s, index);
            crate::collision::store::CollisionStore::store_event_samples(s, event, first, second)
        });
    }

    fn edge_sample(&mut self, grid: &GridCopy, index: u32, t: f32, event: u32) {
        // `CColGrid::SampleA`'s port, counted as its run (the sample bytes through the collision view).
        self.host.ran_direct();
        crate::step::collision::on_collision(self.host, &mut self.mem, |s| {
            let (first, second) = grid.edge_sample(s, index, t);
            crate::collision::store::CollisionStore::store_event_samples(s, event, first, second)
        });
    }

    fn report(&mut self, sink: u32, event: u32) {
        // Slot 0x4 only the solver ever receives: a direct call with a vtable check, not a kind match.
        crate::collision::layout::expect_solver(&self.mem, sink);
        self.host.ran_direct();
        crate::step::collision::on_collision(self.host, &mut self.mem, |s| {
            crate::collision::layout::list::insert(s, sink + 4, event)
        });
    }

    fn lerp(&mut self, a: Vec4, b: Vec4, t: f32) -> Vec4 {
        // `E11_VecLerp`'s port, a leaf binding: no call words, counted as its run.
        self.host.ran_direct();
        a.lerp(b, t)
    }

    fn normalize(&mut self, vector: Vec4) -> Vec4 {
        // `E01Vec4::Normalize`'s port, a leaf binding.
        self.host.ran_direct();
        vector.normalize()
    }

    fn length(&mut self, vector: Vec3) -> f32 {
        self.host.ran_direct();
        vector.length3()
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
        let mut calls = CollideCalls { host, mem: mem.clone(), s, leaves: Vec::new() };
        Some(layout::collide_init(&mut calls, mem, this, body, sink, esp))
    })
    .expect("the port runs")
}
