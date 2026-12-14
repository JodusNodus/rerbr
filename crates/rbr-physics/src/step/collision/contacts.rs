//! `CBody`'s contact slots (`VfD0`, `VfD8`, `VfDC`, `VfE8`, `VfF4`; `crate::collision::layout::{body_slots, collide_hosts}`).

use crate::collision::grid_contact::ContactKind;
use crate::collision::grid_edge::EdgeEdgeHit;
use crate::collision::layout::body_slots::{self, BoxEdgeHitCalls, EdgeHitsCalls, GridHitCalls};
use crate::collision::layout::collide_hosts::{GridContactHost, PairContactHost};
use crate::collision::layout::{self, Body};
use crate::collision::store::CollisionStore;
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::layout::ZERO_VEC4;

use super::edge::{edge_edge_at, edge_pair_at};
use super::queries::{sample_a_at, sample_b_at};
use super::solver::{alloc_event_at, init_full_at, make_event_at};
use crate::step::Host;

/// The calls of CBody::VfD8 through the host: the original callees at their own stack pointers (the host places them
/// below the frame), and the other body's and this body's virtuals through their vtables.
struct D8CallsAt<'a> {
    mem: &'a Mem,
    host: &'a dyn Host,
    this: u32,
    other: u32,
    list: u32,
}

impl EdgeHitsCalls for D8CallsAt<'_> {
    fn ray_seeds(&mut self, ray: u32) {
        super::ray_seeds_at(self.host, &mut self.mem.clone(), ray);
    }

    fn fetch_y(&mut self, matrix: u32, out: u32, worker: u32) {
        crate::step::entities::fetch_y_at(self.host, &mut self.mem.clone(), matrix, out, worker);
    }

    fn other_second_transform(&mut self) -> u32 {
        crate::step::entities::dispatch::second_frame_of(self.host, self.mem, self.other)
    }

    fn other_transform(&mut self) -> u32 {
        crate::step::entities::dispatch::frame_of(self.host, self.mem, self.other)
    }

    fn this_transform(&mut self) -> u32 {
        crate::step::entities::dispatch::frame_of(self.host, self.mem, self.this)
    }

    fn combine(&mut self, out: u32, src: u32, worker: u32) {
        use crate::entities::store::EntityStore;
        self.mem.clone().store_pair(out, src, worker);
    }

    fn sub_block_init(&mut self, block: u32) {
        crate::step::car_body::init_sub_block(self.host, &mut self.mem.clone(), block);
    }

    fn grid_count(&mut self) -> u32 {
        layout::grid_edge_count(self.mem, self.this)
    }

    fn grid_hit(&mut self, twin: u32, desc: u32, payload: u32) -> bool {
        crate::step::entities::dispatch::box_test(
            self.host,
            &mut self.mem.clone(),
            self.other,
            0,
            twin,
            desc,
            0x8000_0001,
            payload,
            1,
        ) != 0
    }

    fn compose(&mut self, out: u32, payload: u32, worker: u32) {
        let identity = self.mem.u32(layout::IDENTITY_WORKER_SLOT);
        let row = crate::step::entities::load_row(self.host, &mut self.mem.clone(), payload);
        let done = crate::step::entities::compose_a(self.host, &mut self.mem.clone(), identity, row, worker, out);
        crate::step::entities::store_row(self.host, &mut self.mem.clone(), out, done);
    }

    fn alloc_event(&mut self) -> u32 {
        let mem = &mut self.mem.clone();
        self.host.ran_direct();
        alloc_event_at(self.host, mem, layout::EVENT_SIZE)
    }

    fn init_full(&mut self, event: u32, aux: u32, payload: u32) -> u32 {
        let mem = &mut self.mem.clone();
        let args = [0, self.this, aux, ZERO_VEC4, payload, 0];
        self.host.ran_direct();
        let esp = self.host.call_esp(0);
        init_full_at(self.host, mem, esp, event, args)
    }

    fn vertex_sample(&mut self, index: u32, event: u32) {
        let grid = Body::new(self.this).grid(self.mem);
        let (out_a, out_b) = (event + 0xa4, event + 0xa8);
        let mem = &mut self.mem.clone();
        self.host.ran_direct();
        sample_b_at(mem, grid, index, out_a, out_b);
    }

    fn append(&mut self, event: u32) {
        // Slot 0x4 only the solver ever receives: a direct call with a vtable check, not a kind match.
        let list = self.list;
        layout::expect_solver(self.mem, list);
        self.host.ran_direct();
        layout::list::insert(&mut self.mem.clone(), list + 4, event);
    }

    fn ray_clear(&mut self, ray: u32) {
        super::ray_clear_at(self.host, &mut self.mem.clone(), ray);
    }
}
/// CBody::VfD0's calls: the frame addresses the port gives, except the four single-frame placement-only calls
/// (`collide_init`, `grid_active` and `active` from the grid walk, `second_transform` from the pair walk), which
/// the struct places from the binding's entry `esp` at the offsets the port passed. `mem` reads the entities'
/// vtables.
struct VfD0Calls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl VfD0Calls<'_> {}

impl GridContactHost for VfD0Calls<'_> {
    fn ray_seeds(&mut self, grid: u32) {
        super::ray_seeds_at(self.host, &mut self.mem, grid);
    }

    fn ray_clear(&mut self, grid: u32) {
        super::ray_clear_at(self.host, &mut self.mem, grid);
    }

    fn collide_init(&mut self, other: u32, body: u32, list: u32) -> u32 {
        // Grid walk only (`grid_contacts`): its `call_sp(4)`.
        let sp = layout::grid_walk_frame(self.esp).call_sp(4);
        crate::step::entities::collide_init(self.host, sp, other, body, list)
    }

    fn transform(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::frame_of(self.host, &self.mem, entity)
    }

    fn grid_active(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::grid_active(self.host, &self.mem, entity)
    }

    fn grid(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::entity_grid(self.host, &self.mem, entity)
    }

    fn active(&mut self, entity: u32) -> u32 {
        crate::step::entities::dispatch::takes_part(self.host, &mut self.mem, entity)
    }

    fn contact_query(&mut self, sp: u32, entity: u32, [desc_a, desc_b]: [u32; 2]) -> Option<[Vec4; 2]> {
        use layout::GridWalkFrame as F;
        let f = layout::grid_walk_frame(self.esp);
        let (hit, normal, material) = (f.at(F::HIT), f.at(F::NORMAL), f.at(F::MATERIAL));
        let args = [desc_a, desc_b, hit, f.at(F::U), normal, f.at(F::T), material, material];
        let found = crate::step::entities::dispatch::contact_query(self.host, &mut self.mem, entity, sp, args) != 0;
        found.then(|| [hit, normal].map(|at| Vec4::load(&self.mem, at)))
    }

    fn append(&mut self, list: u32, event: u32) {
        // Slot 0x4 only the solver ever receives: a direct call with a vtable check, not a kind match.
        layout::expect_solver(&self.mem, list);
        self.host.ran_direct();
        layout::list::insert(&mut self.mem, list + 4, event);
    }

    fn fetch_y(&mut self, _sp: u32, matrix: u32, out: u32, transform: u32) {
        crate::step::entities::fetch_y_at(self.host, &mut self.mem, matrix, out, transform);
    }

    fn fetch_x(&mut self, _sp: u32, matrix: u32, out: u32, transform: u32) -> Vec4 {
        crate::step::entities::fetch_x(self.host, &mut self.mem, matrix, transform, out)
    }

    fn combine(&mut self, _sp: u32, desc: u32, point: u32, transform: u32) {
        use crate::entities::store::EntityStore;
        self.mem.store_pair(desc, point, transform);
    }

    fn combine_twin(&mut self, _sp: u32, desc: u32, point: u32, transform: u32) {
        use crate::entities::store::EntityStore;
        self.mem.store_pair(desc, point, transform);
    }

    fn compose(&mut self, transform: u32, point: Vec4, other: u32, out: u32) -> Vec4 {
        crate::step::entities::compose_a(self.host, &mut self.mem, transform, point, other, out)
    }

    fn compose_normal(&mut self, transform: u32, point: Vec4, other: u32, out: u32) -> Vec4 {
        crate::step::entities::compose_b(self.host, &mut self.mem, transform, point, other, out)
    }

    fn grid_copy(&mut self, sp: u32, grid: u32, src: u32, a: u32, b: u32) {
        self.host.ran_direct();
        let esp = self.host.call_esp(sp);
        super::copy_grid_at(self.host, &mut self.mem, esp, grid, src, a, b)
            .expect("a grid with one point, or none with a source");
    }

    fn edge_edge(&mut self, grid: u32, from: Vec4, to: Vec3) -> Option<EdgeEdgeHit> {
        self.host.ran_direct();
        edge_edge_at(self.host, &mut self.mem, grid, from, to)
    }

    fn normalize(&mut self, vector: Vec4) -> Vec4 {
        self.host.ran_direct();
        vector.normalize()
    }

    fn add(&mut self, a: Vec4, b: Vec4) -> Vec4 {
        self.host.ran_direct();
        (b.xyz() + a.xyz()).extend(f32::from_bits(crate::step::RESIDUE))
    }

    fn sub(&mut self, a: Vec4, b: Vec4) -> Vec4 {
        self.host.ran_direct();
        (a.xyz() - b.xyz()).extend(f32::from_bits(crate::step::RESIDUE))
    }

    fn make_event(
        &mut self,
        sp: u32,
        kind: ContactKind,
        hit: Vec4,
        body: u32,
        other: u32,
        at: Vec4,
        normal: Vec4,
    ) -> u32 {
        use layout::GridWalkFrame as F;
        let f = layout::grid_walk_frame(self.esp);
        let at_slot = f.at(if kind == ContactKind::Point { F::AT } else { F::EDGE_MID });
        let (hit_at, normal_at) = (f.at(F::HIT), f.at(F::NORMAL));
        for (at, value) in [(hit_at, hit), (at_slot, at), (normal_at, normal)] {
            value.store(&mut self.mem, at);
        }
        let args = [kind as u32, hit_at, 0, body, other, at_slot, ZERO_VEC4, normal_at, 0];
        self.host.ran_direct();
        let esp = self.host.call_esp(sp);
        make_event_at(self.host, &mut self.mem, esp, args)
    }

    fn vertex_sample(&mut self, grid: u32, index: u32, out_a: u32, out_b: u32) {
        self.host.ran_direct();
        sample_b_at(&mut self.mem, grid, index, out_a, out_b);
    }

    fn edge_sample(&mut self, grid: u32, index: u32, t: f32, out_a: u32, out_b: u32) {
        self.host.ran_direct();
        sample_a_at(&mut self.mem, grid, index, t, out_a, out_b);
    }
}

impl PairContactHost for VfD0Calls<'_> {
    fn second_transform(&mut self, entity: u32) -> u32 {
        // Pair walk only (`pair_contacts`): its `call_sp(1)` places the call, but the slot is trivial.
        crate::step::entities::dispatch::second_frame_of(self.host, &self.mem, entity)
    }

    fn edge_pair(&mut self, grid: u32, ends: [Vec4; 4]) -> (f32, Option<[Vec4; 2]>) {
        self.host.ran_direct();
        edge_pair_at(self.host, &mut self.mem, grid, ends)
    }

    fn pair_event(&mut self, sp: u32, hit: Vec4, t: u32, body: u32, other: u32, at: Vec4, normal: Vec4) -> u32 {
        use layout::PairWalkFrame as F;
        let f = layout::pair_walk_frame(self.esp);
        let (hit_at, at_at, normal_at) = (f.at(F::HIT), f.at(F::AT), f.at(F::NORMAL));
        for (at, value) in [(hit_at, hit), (at_at, at), (normal_at, normal)] {
            value.store(&mut self.mem, at);
        }
        let args = [1, hit_at, t, body, other, at_at, ZERO_VEC4, normal_at, 0];
        self.host.ran_direct();
        let esp = self.host.call_esp(sp);
        make_event_at(self.host, &mut self.mem, esp, args)
    }
}

/// The calls of CBody::VfE8 through the host: `VfF4` (slot 0xf4) on this body, entered 0x2c below the entry esp (the
/// original pushes its eight arguments after `esi` and `edi`).
struct E8CallsAt<'a> {
    mem: &'a mut Mem,
    host: &'a dyn Host,
    this: u32,
    sp: u32,
}

/// The entry esp of `VfF4` when the original calls it from CBody::VfE8's frame.
const VF_E8_CALL_SP: u32 = 0x2c;

impl GridHitCalls for E8CallsAt<'_> {
    fn box_edge_hit(&mut self, a: u32, b: u32, record: u32) -> u32 {
        let args = layout::grid_hit_args(a, b, record);
        crate::step::entities::dispatch::edge_test(self.host, &mut *self.mem, self.this, self.sp - VF_E8_CALL_SP, args)
    }

    fn take_grid_flags(&mut self) -> (u32, u32) {
        let this = self.this;
        super::on_collision(self.host, self.mem, |s| s.take_body_grid_flags(this))
    }

    fn store_hit(&mut self, record: u32, flags: (u32, u32)) {
        layout::store_grid_hit(self.mem, record, flags, self.this);
    }
}

/// The calls of CBody::VfF4 through the host, each at the entry stack pointer the original gives its callee (`sp` is
/// the saved-register frame's bottom, `layout::box_edge_hit_sp`).
struct F4CallsAt<'a> {
    mem: &'a mut Mem,
    host: &'a dyn Host,
    this: u32,
}

impl F4CallsAt<'_> {}

impl BoxEdgeHitCalls for F4CallsAt<'_> {
    fn second_transform(&mut self) -> u32 {
        crate::step::entities::dispatch::second_frame_of(self.host, self.mem, self.this)
    }

    // The original pushes the compose arguments before the second and third calls, so those run lower; the callee
    // takes none, and nothing it writes is read after the call, so the entry at `sp - 4` is equivalent.
    fn transform(&mut self) -> u32 {
        crate::step::entities::dispatch::frame_of(self.host, self.mem, self.this)
    }

    fn fetch_x(&mut self, matrix: u32, out: u32, t: u32) -> crate::math::vec::Vec4 {
        crate::step::entities::fetch_x(self.host, self.mem, matrix, t, out)
    }

    fn edge_edge(
        &mut self,
        from: crate::math::vec::Vec4,
        to: crate::math::vec::Vec4,
        hit: u32,
        t: u32,
        normal: u32,
        material: u32,
    ) -> bool {
        let grid = Body::new(self.this).grid(self.mem);
        self.host.ran_direct();
        let found = edge_edge_at(self.host, self.mem, grid, from, to.xyz());
        super::edge::store_edge_hit(self.mem, found, [hit, t, normal, material]) != 0
    }

    fn store_hit(&mut self, f: u32, g: u32, h: u32) {
        layout::store_box_edge_hit(self.mem, f, g, h);
    }

    fn compose(&mut self, transform: u32, point: u32, out: u32) {
        let identity = self.mem.u32(layout::IDENTITY_WORKER_SLOT);
        let row = crate::step::entities::load_row(self.host, self.mem, point);
        let done = crate::step::entities::compose_a(self.host, self.mem, transform, row, identity, out);
        crate::step::entities::store_row(self.host, self.mem, out, done);
    }

    fn compose_normal(&mut self, transform: u32, point: u32, out: u32) {
        let identity = self.mem.u32(layout::IDENTITY_WORKER_SLOT);
        let row = crate::step::entities::load_row(self.host, self.mem, point);
        let done = crate::step::entities::compose_b(self.host, self.mem, transform, row, identity, out);
        crate::step::entities::store_row(self.host, self.mem, out, done);
    }
}

/// `CBody::VfE8` on the body `this` with `(a, b, record, last)`, as the binding runs it: the hit flag. The `VfF4`
/// call goes to the kind dispatch.
#[allow(clippy::too_many_arguments)]
pub(crate) fn body_box_test_at(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    entry: u32,
    a: u32,
    b: u32,
    record: u32,
    last: u32,
) -> u32 {
    let mut calls = E8CallsAt { mem, host, this, sp: entry };
    body_slots::grid_hit(&mut calls, a, b, record, last)
}

/// `CBody::VfF4` on the body `this` with its eight words, as the binding runs it: the hit flag. The transforms go
/// to the kind dispatch.
pub(crate) fn body_edge_test_at(host: &dyn Host, mem: &mut Mem, this: u32, entry: u32, args: [u32; 8]) -> u32 {
    let frame = layout::box_edge_hit_frame(entry, args);
    let mut calls = F4CallsAt { mem, host, this };
    body_slots::box_edge_hit(&mut calls, &frame)
}

/// `CBody::VfD8` on the body `this` with `(a, b, other, _, list)`, as the binding runs it. The virtuals go to the
/// kind dispatch.
#[allow(clippy::too_many_arguments)]
pub(crate) fn body_d8_at(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    entry: u32,
    a: u32,
    b: u32,
    other: u32,
    list: u32,
) -> u32 {
    let frame = layout::record_edge_hits_frame(entry, a, b);
    let mut calls = D8CallsAt { mem, host, this, other, list };
    body_slots::record_edge_hits(&mut calls, &frame)
}

/// `CBody::VfDC` on the body `this` with `(a, b, other, _, list)`, as the binding runs it. The virtuals go to the
/// kind dispatch.
#[allow(clippy::too_many_arguments)]
pub(crate) fn body_dc_at(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    entry: u32,
    a: u32,
    b: u32,
    other: u32,
    list: u32,
) -> u32 {
    let mut calls = VfD0Calls { host, mem: mem.clone(), esp: entry };
    super::on_collision(host, mem, |s| layout::pair_contacts(&mut calls, s, this, a, b, other, list, entry))
}

/// `CBody::VfD0` on `this` with `(matrix, other, list)`, run here ([`body_vf_d0`]'s port).
pub(crate) fn body_d0_at(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    entry: u32,
    matrix: u32,
    other: u32,
    list: u32,
) -> u32 {
    let mut calls = VfD0Calls { host, mem: mem.clone(), esp: entry };
    super::on_collision(host, mem, |s| layout::grid_contacts(&mut calls, s, this, matrix, other, list, entry))
}
