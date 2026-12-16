//! The entities' small virtual slots: `CEntity`, `CDummyObject`, `CGround`, the exclusion test and the limit update.

use crate::collision::grid_copy::{ContactEnd, FramedGrid};
use crate::entities::exclusion::{exclusion_test, Excluder, ParentTest};
use crate::entities::ground;
use crate::entities::hinge_stops;
use crate::entities::layout;
use crate::entities::layout::DummyCalls;
use crate::entities::layout::{Entities, EntityId};
use crate::entities::slots::{self, FlagDispatch};
use crate::entities::store::EntityStore;
use crate::math::vec::Vec3;
use crate::mem::Mem;

use crate::step::rigid_body::with_solids;
use crate::step::{aligned_frame, Host};

/// The parent's test `CEntity::E43_ExclF80` makes first, on held ids.
struct ParentCalls<'a> {
    host: &'a dyn Host,
}

impl ParentTest for ParentCalls<'_> {
    fn parent_test(&mut self, parent: EntityId, other: EntityId) -> u32 {
        let typed = self.host.typed();
        let (this, other) = (excluder_of(&typed.entities, parent), excluder_of(&typed.entities, other));
        exclusion_test(self, &this, &other)
    }
}

/// `id` as the exclusion test sees it: its parent id and its held set.
fn excluder_of(entities: &Entities, id: EntityId) -> Excluder<'_> {
    Excluder { id, parent: entities.parent(id), members: entities.exclusion(id) }
}

/// `CEntity::E43_ExclF80` (0x519f80) on `this` with `other`: 0 when the entity excludes `other`. Both are resolved
/// to ids once, then the test compares ids (the parent recursion stays as it is in behaviour).
pub(crate) fn exclusion_test_at(host: &dyn Host, this: u32, other: u32) -> u32 {
    host.ran_direct();
    let typed = host.typed();
    let entities = &typed.entities;
    let id = |at: u32| entities.id(at).unwrap_or_else(|| panic!("entity {at:#x} is not in the entity table"));
    let (this_id, other_id) = (id(this), id(other));
    let (this, other) = (excluder_of(entities, this_id), excluder_of(entities, other_id));
    exclusion_test(&mut ParentCalls { host }, &this, &other)
}

/// The host calls of `CDummyObject::VfCC`, holding its frame (`frame`, its base): the origins fetched into `+0x1c`
/// and `+0xc` at `-0x10`, the hit handler at `-0x8`.
struct DummyCallsAt<'a> {
    host: &'a dyn Host,
    mem: Mem,
    scratch: u32,
}

impl DummyCalls for DummyCallsAt<'_> {
    fn origins(&mut self, a: ContactEnd, b: ContactEnd, arg: u32) -> [Vec3; 2] {
        [(a, self.scratch + 0x1c), (b, self.scratch + 0xc)].map(|(end, out)| {
            let done = crate::step::entities::compose_a(self.host, &mut self.mem, end.node, end.point, arg, out);
            Vec3 { x: done.x, y: done.y, z: done.z }
        })
    }

    fn group_on_hit(&mut self, group: u32) {
        super::e90::build(self.host, &mut self.mem, self.scratch - 0x8, group);
    }
}

/// `CDummyObject::VfCC` (0x6009b0) on `dummy` entered at `entry` with `(a, b)`: the overlap of the dummy's box with
/// the span of the two origins. Returns 0 on every path.
pub(crate) fn dummy_overlaps_at(
    host: &dyn Host,
    mem: &mut Mem,
    dummy: u32,
    entry: u32,
    a: ContactEnd,
    b: ContactEnd,
) -> u32 {
    let scratch = aligned_frame(host.call_esp(entry)).wrapping_sub(0x3c);
    let mut calls = DummyCallsAt { host, mem: mem.clone(), scratch };
    if let Some(crate::entities::layout::HeldWorld::Dummy(d)) = host.typed().entities.world_at(dummy) {
        let identity = crate::entities::layout::identity_root();
        let [origin_a, origin_b] = crate::entities::dummy::DummyCalls::origins(&mut calls, a, b, identity);
        let (c, half_span) = crate::entities::dummy::span(origin_a, origin_b);
        let center = crate::math::vec::Vec3 {
            x: f32::from_bits(d.center[0]),
            y: f32::from_bits(d.center[1]),
            z: f32::from_bits(d.center[2]),
        };
        let half = crate::math::vec::Vec3 {
            x: f32::from_bits(d.half[0]),
            y: f32::from_bits(d.half[1]),
            z: f32::from_bits(d.half[2]),
        };
        if crate::entities::dummy::overlaps(center, half, c, half_span) {
            crate::entities::dummy::DummyCalls::group_on_hit(&mut calls, d.group);
            // `group_on_hit` (`E90Group::Build`) may have just populated `span` (+0x7c) and `post` (+0x80).
            let span_seg = host.typed().entities.word(mem, dummy + 0x7c);
            if span_seg != 0 {
                host.typed().fences.borrow_mut().or_flags(span_seg, 8);
            }
            let post = host.typed().entities.word(mem, dummy + 0x80);
            if post != 0 {
                host.typed().fences.borrow_mut().or_flags(post, 8);
            }
        }
        return 0;
    }
    layout::dummy_span_test(mem, dummy, a, b, &mut calls);
    0
}

/// The host calls of `CEntity::E43VfD4`: the flags are read from the game's memory, and the slots are called at the depths
/// the original pushes them (`VfD8` and `VfDC` with five arguments enter 40 bytes below the entry esp, `Vf114` with none
/// enters 20 below).
struct FlagDispatchAt<'a> {
    mem: &'a Mem,
    host: &'a dyn Host,
    this: u32,
    esp: u32,
    /// The two grid objects the caller passes (`a` and `c`).
    pairs: [FramedGrid<'a>; 2],
}

impl FlagDispatch for FlagDispatchAt<'_> {
    fn flags(&mut self) -> (u32, u8) {
        self.mem.entity_flags(&self.host.typed().defs.blocks)
    }

    fn first_call(&mut self, args: [u32; 3]) -> u32 {
        let [other, _, list] = args;
        let [a, b] = self.pairs;
        crate::step::entities::dispatch::edge_hits(
            self.host,
            &mut self.mem.clone(),
            self.this,
            self.esp.wrapping_sub(40),
            a,
            b,
            other,
            list,
        )
    }

    fn check(&mut self, e: u32) -> u32 {
        // Slot 0x114 goes to the kind dispatch, so its targets are never reached by address.
        crate::step::entities::dispatch::contact_check(self.host, self.mem, e)
    }

    fn second_call(&mut self, args: [u32; 3]) -> u32 {
        let [other, _, list] = args;
        let [a, b] = self.pairs;
        crate::step::entities::dispatch::pair_pass(
            self.host,
            &mut self.mem.clone(),
            self.this,
            self.esp.wrapping_sub(40),
            a,
            b,
            other,
            list,
        )
    }
}

/// `CEntity::E43VfD4` (0x519ae0) on `this` entered at `entry` with its seven arguments: the two gated dispatches on
/// the entity. `pairs` are the grid objects the original takes by address as `a` and `c`; `rest` is `(e, f, g)`.
pub(crate) fn body_pair_response_at(
    host: &dyn Host,
    mem: &Mem,
    this: u32,
    sp: u32,
    pairs: [FramedGrid<'_>; 2],
    rest: [u32; 3],
) -> u32 {
    host.ran_direct();
    let entry = host.call_esp(sp);
    let mut calls = FlagDispatchAt { mem, host, this, esp: entry, pairs };
    slots::dispatch_by_flags(&mut calls, rest)
}

/// `CGround::VfE8` on the ground entered at `entry` with `(a, b, record)`.
pub(crate) fn ground_box_test_at(
    host: &dyn Host,
    mem: &mut Mem,
    ground: u32,
    entry: u32,
    ends: [ContactEnd; 2],
    record: &mut crate::collision::layout::ContactRecord,
) -> u32 {
    let mut calls =
        ProbeCallsAt { mem: mem.clone(), host, scratch: aligned_frame(host.call_esp(entry)), hit: [0.0; 13] };
    let [a, b] = ends;
    layout::box_probe(mem, ground, a, b, record, &mut calls)
}

/// The calls of `CGround::VfE8`, holding its frame: the two points fetched (their output slots `-0x50` and `-0x60`
/// name them), the query's record (the original's 13 floats at `-0x40`, the point's `w` a stack leftover nothing
/// reads: `RESIDUE`) held for the copy.
struct ProbeCallsAt<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
    hit: [f32; 13],
}

impl ground::ProbeCalls<ContactEnd> for ProbeCallsAt<'_> {
    fn transforms(&mut self, a: ContactEnd, b: ContactEnd, arg: u32) -> [Vec3; 2] {
        [(a, self.scratch - 0x50), (b, self.scratch - 0x60)].map(|(end, out)| {
            let done = crate::step::entities::compose_a(self.host, &mut self.mem, end.node, end.point, arg, out);
            Vec3 { x: done.x, y: done.y, z: done.z }
        })
    }

    fn query(&mut self, host: u32, [first, second]: [Vec3; 2]) -> Option<[f32; 13]> {
        // The collision system's slot 0: a direct call with a vtable check.
        let r = crate::step::collision::system_vf00_value(self.host, &mut self.mem, host, first, second)?;
        let residue = f32::from_bits(crate::step::RESIDUE);
        let bits = |w: u32| f32::from_bits(w);
        self.hit = [
            r.point.x,
            r.point.y,
            r.point.z,
            residue,
            r.normal.x,
            r.normal.y,
            r.normal.z,
            r.plane_offset,
            r.channels[0],
            r.channels[1],
            bits(r.surfaces[0]),
            bits(r.surfaces[1]),
            r.t,
        ];
        Some(self.hit)
    }

    fn copy_hit(&mut self) -> crate::math::vec::Vec4 {
        // `E01Vec4::CopyFrom`, a leaf binding: the copy here, counted as its run.
        self.host.ran_direct();
        let [x, y, z, w] = [self.hit[0], self.hit[1], self.hit[2], self.hit[3]];
        crate::math::vec::Vec4 { x, y, z, w }
    }
}

/// The limit update's call on the limit object (0x52f450).
struct FlagCall<'a> {
    mem: Mem,
    host: &'a dyn Host,
    object: u32,
}

impl hinge_stops::Calls for FlagCall<'_> {
    fn mark_dirty(&mut self) {
        super::hinge::set_dirty(self.host, &mut self.mem, self.object);
    }
}

/// `CEntity` 0x51f280, the limit update (see `crate::entities::hinge_stops`).
pub(super) fn limit_update(host: &dyn Host, mem: &mut Mem, this: u32) {
    let mut flag = FlagCall { mem: mem.clone(), host, object: layout::limit_object(this) };
    with_solids(host, mem, |s| {
        let body = s.entities().id(this).expect("hinged body not in table");
        layout::limit_update_at(s, body, &mut flag);
    });
}

/// `CSolid::E43ClearAcc` (0x529e60), the two accumulators cleared.
pub(crate) fn clear_acc(host: &dyn Host, mem: &mut Mem, this: u32) -> u32 {
    with_solids(host, mem, |s| layout::clear_solid_accumulators(s, this))
}
