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

use super::edge::edge_edge_at;
use super::solver::{alloc_event_at, init_full_values, make_event_at};
use crate::collision::layout::ContactRecord;

/// The placement a value output's carry keys on (`matrices::carried`'s `out_at`): no solid's pose lies at it.
const VALUE_OUT: u32 = 0;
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

    fn sub_block_init(&mut self) {
        self.host.ran_direct();
    }

    fn grid_count(&mut self) -> u32 {
        let grid = super::body_grid_of(self.host, self.mem, self.this);
        u32::from(super::grid_byte_at(self.host, self.mem, grid, 0x68d))
    }

    fn grid_hit(&mut self, twin: ContactEnd, desc: ContactEnd, record: &mut ContactRecord) -> bool {
        crate::step::entities::dispatch::ends_test(
            self.host,
            &mut self.mem.clone(),
            self.other,
            0,
            [twin, desc],
            record,
            1,
        ) != 0
    }

    fn compose(&mut self, out: u32, point: Vec4, worker: u32) -> Vec4 {
        let identity = crate::entities::layout::identity_root();
        crate::step::entities::compose_a(self.host, &mut self.mem.clone(), identity, point, worker, out)
    }

    fn alloc_event(&mut self) -> u32 {
        let mem = &mut self.mem.clone();
        self.host.ran_direct();
        alloc_event_at(self.host, mem, layout::EVENT_SIZE)
    }

    fn init_full(&mut self, event: u32, aux: Vec4, record: &ContactRecord) -> u32 {
        let mem = &mut self.mem.clone();
        self.host.ran_direct();
        let esp = self.host.call_esp(0);
        // The second point is the zero vector (`ZERO_VEC4`: cleared at init, never written).
        let points = [aux, Vec4::default()];
        init_full_values(self.host, mem, esp, event, [0, self.this, 0], &record.words(), points)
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
    fn box_edge_hit(&mut self, a: ContactEnd, b: ContactEnd, record: &mut ContactRecord) -> u32 {
        let sp = self.sp - VF_E8_CALL_SP;
        crate::step::entities::dispatch::edge_test(self.host, &mut *self.mem, self.this, sp, [a, b], record)
    }

    fn take_grid_flags(&mut self) -> (u32, u32) {
        let this = self.this;
        super::on_collision(self.host, self.mem, |s| s.take_body_grid_flags(this))
    }

    fn this(&self) -> u32 {
        self.this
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

    fn edge_edge(&mut self, from: Vec4, to: Vec4) -> Option<EdgeEdgeHit> {
        let grid = super::body_grid_of(self.host, self.mem, self.this);
        self.host.ran_direct();
        edge_edge_at(self.host, self.mem, grid, from, to.xyz())
    }

    // The record is a value: no pose lies in its placement (`VALUE_OUT`).
    fn compose(&mut self, transform: u32, point: Vec4) -> Vec4 {
        let identity = crate::entities::layout::identity_root();
        crate::step::entities::compose_a(self.host, self.mem, transform, point, identity, VALUE_OUT)
    }

    fn compose_normal(&mut self, transform: u32, point: Vec4) -> Vec4 {
        let identity = crate::entities::layout::identity_root();
        crate::step::entities::compose_b(self.host, self.mem, transform, point, identity, VALUE_OUT)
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
    record: &mut ContactRecord,
    last: u32,
) -> u32 {
    let mut calls = E8CallsAt { mem, host, this, sp: entry };
    body_slots::grid_hit(&mut calls, a, b, record, last)
}

/// `CBody::VfF4` on the body `this` with its two ends and the record (its six other words), as the binding runs it:
/// the hit flag. The transforms go to the kind dispatch.
pub(crate) fn body_edge_test_at(
    host: &dyn Host,
    mem: &mut Mem,
    this: u32,
    entry: u32,
    ends: [ContactEnd; 2],
    record: &mut ContactRecord,
) -> u32 {
    let frame = layout::box_edge_hit_frame(entry, ends);
    let mut calls = F4CallsAt { mem, host, this };
    body_slots::box_edge_hit(&mut calls, &frame, record)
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
