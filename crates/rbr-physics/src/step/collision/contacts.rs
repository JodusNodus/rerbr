//! `CBody`'s contact slots (`VfD0`, `VfD8`, `VfDC`, `VfE8`, `VfF4`; `crate::collision::layout::{body_slots, collide_hosts}`).

use crate::collision::grid_contact::ContactKind;
use crate::collision::grid_copy::{ContactEnd, FramedGrid, GridCopy};
use crate::collision::grid_edge::EdgeEdgeHit;
use crate::collision::layout::body_slots::{self, BoxEdgeHitCalls, EdgeHitsCalls, GridHitCalls};
use crate::collision::layout::collide_hosts::{GridContactHost, PairContactHost};
use crate::collision::layout::{self};
use crate::collision::store::CollisionStore;
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::layout::ZERO_VEC4;

use super::edge::edge_edge_at;
use super::solver::{alloc_event_at, init_full_at, make_event_at};
use crate::collision::layout::event_pool::MakeEventArgs;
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
    fn seeded(&mut self) {
        self.host.ran_direct();
    }

    fn fetch_grid(&mut self, matrix: FramedGrid<'_>, worker: u32) -> GridCopy {
        crate::step::entities::fetch_grid(self.host, &mut self.mem.clone(), matrix, worker)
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

    fn sub_block_init(&mut self, block: u32) {
        crate::step::car_body::init_sub_block(self.host, &mut self.mem.clone(), block);
    }

    fn grid_count(&mut self) -> u32 {
        let grid = super::body_grid_of(self.host, self.mem, self.this);
        u32::from(super::grid_byte_at(self.host, self.mem, grid, 0x68d))
    }

    fn grid_hit(&mut self, twin: ContactEnd, desc: ContactEnd, payload: u32) -> bool {
        crate::step::entities::dispatch::ends_test(
            self.host,
            &mut self.mem.clone(),
            self.other,
            0,
            [twin, desc],
            payload,
            1,
        ) != 0
    }

    fn compose(&mut self, out: u32, payload: u32, worker: u32) {
        let identity = crate::entities::layout::identity_root();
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
        let grid = super::body_grid_of(self.host, self.mem, self.this);
        self.host.ran_direct();
        let (first, second) =
            super::on_collision(self.host, &mut self.mem.clone(), |s| layout::vertex_sample(&*s, grid, index as usize));
        super::on_collision(self.host, &mut self.mem.clone(), |s| s.store_event_samples(event, first, second));
    }

    fn append(&mut self, event: u32) {
        // Slot 0x4 only the solver ever receives: a direct call with a vtable check, not a kind match.
        let list = self.list;
        layout::expect_solver(self.mem, list);
        self.host.ran_direct();
        super::on_collision(self.host, &mut self.mem.clone(), |s| layout::list::insert(s, list + 4, event));
    }

    fn cleared(&mut self) {
        self.host.ran_direct();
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

    fn contact_query(&mut self, sp: u32, entity: u32, descs: [ContactEnd; 2]) -> Option<[Vec4; 2]> {
        crate::step::entities::dispatch::contact_query(self.host, &mut self.mem, entity, sp, descs)
    }

    fn append(&mut self, list: u32, event: u32) {
        // Slot 0x4 only the solver ever receives: a direct call with a vtable check, not a kind match.
        layout::expect_solver(&self.mem, list);
        self.host.ran_direct();
        super::on_collision(self.host, &mut self.mem, |s| layout::list::insert(s, list + 4, event));
    }

    fn compose(&mut self, transform: u32, point: Vec4, other: u32, out: u32) -> Vec4 {
        crate::step::entities::compose_a(self.host, &mut self.mem, transform, point, other, out)
    }

    fn compose_normal(&mut self, transform: u32, point: Vec4, other: u32, out: u32) -> Vec4 {
        crate::step::entities::compose_b(self.host, &mut self.mem, transform, point, other, out)
    }

    fn seeded(&mut self) {
        self.host.ran_direct();
    }

    fn cleared(&mut self) {
        self.host.ran_direct();
    }

    fn fetch_grid(&mut self, _sp: u32, matrix: FramedGrid<'_>, transform: u32) -> GridCopy {
        crate::step::entities::fetch_grid(self.host, &mut self.mem, matrix, transform)
    }

    fn copy_grid(&mut self, sp: u32, src: u32, a: u32, b: u32) -> GridCopy {
        self.host.ran_direct();
        self.host.call_esp(sp);
        super::copy_grid_value_at(self.host, &mut self.mem, src, a, b)
            .expect("a grid with one point, or none with a source")
    }

    fn edge_edge(&mut self, grid: &mut GridCopy, from: Vec4, to: Vec3) -> Option<EdgeEdgeHit> {
        self.host.ran_direct();
        super::on_collision(self.host, &mut self.mem, |s| {
            crate::collision::grid_edge::edge_edge_copy(&*s, grid, from, to)
        })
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
        let zero = Vec4::default();
        let args = MakeEventArgs {
            kind: kind as u32,
            vector_a: hit,
            p3: 0,
            body_a: body,
            body_b: other,
            aux_a: at,
            aux_b: zero,
            vector_b: normal,
            z2: 0,
        };
        self.host.ran_direct();
        let esp = self.host.call_esp(sp);
        make_event_at(self.host, &mut self.mem, esp, args)
    }

    fn vertex_sample(&mut self, grid: &GridCopy, index: u32) -> (u32, u32) {
        self.host.ran_direct();
        // The sample bytes through the collision view (a car grid's sample data is a held stage block).
        super::on_collision(self.host, &mut self.mem, |s| grid.vertex_sample(s, index))
    }

    fn edge_sample(&mut self, grid: &GridCopy, index: u32, t: f32) -> (u32, u32) {
        self.host.ran_direct();
        super::on_collision(self.host, &mut self.mem, |s| grid.edge_sample(s, index, t))
    }
}

impl PairContactHost for VfD0Calls<'_> {
    fn second_transform(&mut self, entity: u32) -> u32 {
        // Pair walk only (`pair_contacts`): its `call_sp(1)` places the call, but the slot is trivial.
        crate::step::entities::dispatch::second_frame_of(self.host, &self.mem, entity)
    }

    fn edge_pair(&mut self, grid: &mut GridCopy, ends: [Vec4; 4]) -> (f32, Option<[Vec4; 2]>) {
        self.host.ran_direct();
        // The copy's sample reads through the collision view (a car grid's sample data is a held stage block).
        super::on_collision(self.host, &mut self.mem, |s| crate::collision::grid_edge::edge_pair_copy(s, grid, ends))
    }

    fn pair_event(&mut self, sp: u32, hit: Vec4, t: u32, body: u32, other: u32, at: Vec4, normal: Vec4) -> u32 {
        let zero = Vec4::default();
        let args = MakeEventArgs {
            kind: 1,
            vector_a: hit,
            p3: t,
            body_a: body,
            body_b: other,
            aux_a: at,
            aux_b: zero,
            vector_b: normal,
            z2: 0,
        };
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

impl GridHitCalls<ContactEnd> for E8CallsAt<'_> {
    fn box_edge_hit(&mut self, a: ContactEnd, b: ContactEnd, record: u32) -> u32 {
        let rest = layout::grid_hit_rest(record);
        let sp = self.sp - VF_E8_CALL_SP;
        crate::step::entities::dispatch::edge_test(self.host, &mut *self.mem, self.this, sp, [a, b], rest)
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

impl BoxEdgeHitCalls<ContactEnd> for F4CallsAt<'_> {
    fn second_transform(&mut self) -> u32 {
        crate::step::entities::dispatch::second_frame_of(self.host, self.mem, self.this)
    }

    // The original pushes the compose arguments before the second and third calls, so those run lower; the callee
    // takes none, and nothing it writes is read after the call, so the entry at `sp - 4` is equivalent.
    fn transform(&mut self) -> u32 {
        crate::step::entities::dispatch::frame_of(self.host, self.mem, self.this)
    }

    fn fetch_x(&mut self, end: ContactEnd, out: u32, t: u32) -> crate::math::vec::Vec4 {
        crate::step::entities::compose_a(self.host, self.mem, end.node, end.point, t, out)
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
        let grid = super::body_grid_of(self.host, self.mem, self.this);
        self.host.ran_direct();
        let found = edge_edge_at(self.host, self.mem, grid, from, to.xyz());
        super::edge::store_edge_hit(self.mem, found, [hit, t, normal, material]) != 0
    }

    fn store_hit(&mut self, f: u32, g: u32, h: u32) {
        layout::store_box_edge_hit(self.mem, f, g, h);
    }

    fn compose(&mut self, transform: u32, point: u32, out: u32) {
        let identity = crate::entities::layout::identity_root();
        let row = crate::step::entities::load_row(self.host, self.mem, point);
        let done = crate::step::entities::compose_a(self.host, self.mem, transform, row, identity, out);
        crate::step::entities::store_row(self.host, self.mem, out, done);
    }

    fn compose_normal(&mut self, transform: u32, point: u32, out: u32) {
        let identity = crate::entities::layout::identity_root();
        let row = crate::step::entities::load_row(self.host, self.mem, point);
        let done = crate::step::entities::compose_b(self.host, self.mem, transform, row, identity, out);
        crate::step::entities::store_row(self.host, self.mem, out, done);
    }
}

/// `CBody::VfE8` on the body `this` with `(ends, record, last)`, as the binding runs it: the hit flag. The `VfF4`
/// call goes to the kind dispatch.
#[allow(clippy::too_many_arguments)]
pub(crate) fn body_box_test_at(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    entry: u32,
    [a, b]: [ContactEnd; 2],
    record: u32,
    last: u32,
) -> u32 {
    let mut calls = E8CallsAt { mem, host, this, sp: entry };
    body_slots::grid_hit(&mut calls, a, b, record, last)
}

/// `CBody::VfF4` on the body `this` with its two ends and six words, as the binding runs it: the hit flag. The
/// transforms go to the kind dispatch.
pub(crate) fn body_edge_test_at(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    entry: u32,
    ends: [ContactEnd; 2],
    rest: [u32; 6],
) -> u32 {
    let frame = layout::box_edge_hit_frame(entry, ends, rest);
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
    a: FramedGrid<'_>,
    b: FramedGrid<'_>,
    other: u32,
    list: u32,
) -> u32 {
    let frame = layout::record_edge_hits_frame(entry);
    let mut calls = D8CallsAt { mem, host, this, other, list };
    body_slots::record_edge_hits(&mut calls, &frame, a, b)
}

/// `CBody::VfDC` on the body `this` with `(a, b, other, _, list)`, as the binding runs it. The virtuals go to the
/// kind dispatch.
#[allow(clippy::too_many_arguments)]
pub(crate) fn body_dc_at(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    entry: u32,
    a: FramedGrid<'_>,
    b: FramedGrid<'_>,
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
    matrix: FramedGrid<'_>,
    other: u32,
    list: u32,
) -> u32 {
    let mut calls = VfD0Calls { host, mem: mem.clone(), esp: entry };
    super::on_collision(host, mem, |s| layout::grid_contacts(&mut calls, s, this, matrix, other, list, entry))
}
