//! Collision events: their creation and the queries and impulses they run on their bodies, generic over the store.

use super::contact_solver;
use super::layout::event_pool::{self, partner_slot};
use super::layout::slots::{DOT_PRODUCTS_SLOT, TRANSFORM_SLOT};
use super::layout::{self, EventQueryFrame};
use super::store::{CollisionStore, Side};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;

/// What `E37EvOps::Emit4DC0` applies, its four arguments: the impulse's size and vector, the slip's speed and
/// velocity.
#[derive(Clone, Copy, Debug)]
pub struct Impulse {
    pub size: f32,
    pub slip_speed: f32,
    pub vector: Vec4,
    pub slip: Vec4,
}

/// The queries an event runs on its bodies. Each is entered at `sp`, the caller's frame pointer for that call;
/// `target` is the body's virtual slot. Every call returns its result.
pub trait EventBodyHost {
    /// The body's own pointer in the entity tree.
    fn transform(&mut self, sp: u32, target: u32, body: u32) -> u32;
    /// The pair walk: combines the row `a` and `b` into the pair result (placed at `out`).
    fn pair_walk(&mut self, sp: u32, event: u32, a: Vec4, b: u32, out: u32) -> Vec4;
    /// Composes the row `point` with `body`'s frame (placed at `out`).
    fn compose(&mut self, sp: u32, frame: u32, point: Vec4, body: u32, out: u32) -> Vec4;
    /// The body's dot-product query over the composed vectors, the slip gate and the two running floats: their new
    /// values (the original updates them in place).
    fn dot_products(
        &mut self,
        sp: u32,
        target: u32,
        body: u32,
        vectors: [Vec4; 3],
        gate: u32,
        acc: [f32; 2],
    ) -> [f32; 2];
}

/// The impulse an event applies to a body.
pub trait EventImpulseHost {
    /// `body`'s impulse (its slot `IMPULSE_SLOT`) at the event's `point`, with the other side's two id words and its
    /// materials at `materials`. Returns eax.
    fn impulse(&mut self, body: u32, point: Vec4, ids: [u32; 2], materials: [u32; 3], impulse: Impulse) -> u32;
}

fn side_body<S: CollisionStore>(store: &S, event: u32, side: Side) -> u32 {
    match side {
        Side::Body => store.event_body(event),
        Side::Partner => store.event_partner(event),
    }
}

/// Queries both bodies of the event: starts the two floats at zero, then walks each body's `along` and `other` rows
/// into temporaries, composes the body with the event's transform, and queries it with the running floats. Returns
/// the floats after the second body.
pub fn query_event_bodies<S: CollisionStore>(
    host: &mut impl EventBodyHost,
    store: &mut S,
    event: u32,
    rows: [Vec4; 2],
    gate: u32,
    sp: u32,
) -> [f32; 2] {
    let frame = layout::event_query_frame(sp);
    let acc = query_body(host, store, event, Side::Body, rows, gate, [0.0; 2], &frame);
    query_body(host, store, event, Side::Partner, rows, gate, acc, &frame)
}

/// One body of [`query_event_bodies`]: the walks of the two rows into temporaries, the transform, then the body's
/// query. Returns the running floats.
#[allow(clippy::too_many_arguments)]
fn query_body<S: CollisionStore>(
    host: &mut impl EventBodyHost,
    store: &mut S,
    event: u32,
    side: Side,
    rows: [Vec4; 2],
    gate: u32,
    acc: [f32; 2],
    frame: &EventQueryFrame,
) -> [f32; 2] {
    let mut walked = [Vec4::default(); 2];
    for ((row, out), walk) in rows.into_iter().zip([frame.walk_a, frame.walk_b]).zip(&mut walked) {
        let body = side_body(store, event, side);
        let r = host.transform(frame.transform_sp, store.vtable_slot(body, TRANSFORM_SLOT), body);
        *walk = host.pair_walk(frame.walk_sp, event, row, r, out);
    }
    let body = side_body(store, event, side);
    let r = host.transform(frame.transform_sp, store.vtable_slot(body, TRANSFORM_SLOT), body);
    let point = store.event_point(event);
    let composed = host.compose(frame.walk_sp, event, point, r, frame.composed);
    let body = side_body(store, event, side);
    let target = store.vtable_slot(body, DOT_PRODUCTS_SLOT);
    host.dot_products(frame.query_sp, target, body, [composed, walked[0], walked[1]], gate, acc)
}

/// Applies the event's impulse to its bodies, unless the event's suppression flags are set (returning the flags word
/// then). The first body gets the impulse with the partner slot; the second gets it reversed. Returns the second
/// body's result (0 without one).
pub fn apply_event_impulse<S: CollisionStore>(
    host: &mut impl EventImpulseHost,
    store: &mut S,
    event: u32,
    impulse: Impulse,
) -> u32 {
    let flags = store.event_flags(event);
    if flags & 0x6000 != 0 {
        return flags;
    }
    let body_a = store.event_body(event);
    if body_a != 0 {
        let ids = store.event_ids(event);
        let (id, word) = partner_slot(ids.second[0], ids.second[1], ids.first[0], ids.first[1]);
        let materials = store.event_materials_at(event, Side::Partner);
        host.impulse(body_a, store.event_point(event), [id, word], materials, impulse);
    }
    let body_b = store.event_partner(event);
    if body_b == 0 {
        return 0;
    }
    let reversed = Impulse { vector: impulse.vector.scale(-1.0), slip: impulse.slip.scale(-1.0), ..impulse };
    let materials = store.event_materials_at(event, Side::Body);
    host.impulse(body_b, store.event_point(event), store.event_ids(event).first, materials, reversed)
}

/// A side's point-velocity query (the body's slot `POINT_VELOCITY_SLOT`): the velocity of `body` at `point`.
pub trait PlaneDiffHost {
    fn point_velocity(&mut self, body: u32, point: Vec4) -> Vec3;
}

/// The velocity of the contact point on the body less that on the partner.
pub fn relative_point_velocity<S: CollisionStore>(host: &mut impl PlaneDiffHost, store: &mut S, event: u32) -> Vec3 {
    let body = side_velocity(host, store, event, Side::Body);
    let partner = side_velocity(host, store, event, Side::Partner);
    contact_solver::relative_velocity(body, partner)
}

/// One side of [`relative_point_velocity`]: the side's point velocity at the event's contact point, or zero.
fn side_velocity<S: CollisionStore>(host: &mut impl PlaneDiffHost, store: &mut S, event: u32, side: Side) -> Vec3 {
    let body = side_body(store, event, side);
    if body == 0 {
        Vec3::default()
    } else {
        host.point_velocity(body, store.event_point(event))
    }
}

/// Initializes the event's fields in order with the 16 payload words, then resolves the two contact points through
/// the body's tree pointer (compose and pair walk), and counts the event. Returns `event`.
pub fn init_full<S: CollisionStore>(
    host: &mut impl EventBodyHost,
    store: &mut S,
    event: u32,
    [kind, body, tag]: [u32; 3],
    payload: &[u32; 16],
    [point_a, point_b]: [Vec4; 2],
    sp: u32,
) -> u32 {
    let call_sp = layout::init_event_sp(sp);
    store.init_event(event, kind, body, tag, payload);

    // The compose and the walk stage their rows at the event's contact words (the walk's placement keys).
    let (compose_out, walk_out) = (event + event_pool::EVENT_POINT_BODY, event + event_pool::EVENT_WALKED);
    let body = store.event_body(event);
    let frame = host.transform(call_sp, store.vtable_slot(body, TRANSFORM_SLOT), body);
    let composed = host.compose(call_sp, frame, point_a, event, compose_out);
    let body = store.event_body(event);
    let frame = host.transform(call_sp, store.vtable_slot(body, TRANSFORM_SLOT), body);
    let walked = host.pair_walk(call_sp, frame, point_b, event, walk_out);
    store.store_event_contacts(event, composed, walked);
    store.count_event();
    event
}

/// Calls outside [`alloc_event`]: the fallback allocator when the pool is empty.
pub trait AllocEventHost {
    fn operator_new(&mut self, size: u32) -> u32;
}

/// Takes the free-list head, or allocates a new event when the pool is empty.
pub fn alloc_event<S: CollisionStore>(store: &mut S, size: u32, host: &mut impl AllocEventHost) -> u32 {
    let event = store.free_event();
    if event == 0 {
        return host.operator_new(size);
    }
    store.take_free_event(event);
    event
}

/// The nine argument words the event builder accepts, the four vectors they point at as values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MakeEventArgs {
    pub kind: u32,
    pub vector_a: Vec4,
    pub p3: u32,
    pub body_a: u32,
    pub body_b: u32,
    pub aux_a: Vec4,
    pub aux_b: Vec4,
    pub vector_b: Vec4,
    pub z2: u32,
}

/// Calls outside [`make_event`]: the body's grid lookup, the event allocator, and the full event initializer.
pub trait MakeEventHost<S = Mem> {
    fn body_grid(&mut self, mem: &S, body: u32) -> u32;
    fn alloc_event(&mut self, size: u32) -> u32;
    fn init_full(
        &mut self,
        mem: &mut S,
        event: u32,
        kind: u32,
        body_a: u32,
        points: [Vec4; 2],
        data: &[u32; 16],
    ) -> u32;
}

/// The event builder's stack-resident payload, before the full event initialization copies it.
pub fn payload<S: CollisionStore>(
    store: &mut S,
    args: MakeEventArgs,
    stack_tail: u32,
    host: &mut impl MakeEventHost<S>,
) -> [u32; 16] {
    let mut data = [0; 16];

    // The sub-block header words and the two event flags, cleared.
    data[8] = 0;
    data[9] = 0;
    data[10] = 0;
    data[11] = 0;
    data[12] = 0;

    let grid_b = host.body_grid(store, args.body_b);
    if grid_b != 0 {
        let [first, second] = store.take_grid_hit_flags(grid_b);
        data[12] = second;
        data[11] = first;
        let tag = store.grid_tag(grid_b);
        data[8] = tag;
        data[9] = tag;
    }

    for (lane, (a, b)) in [
        (args.vector_a.x, args.vector_b.x),
        (args.vector_a.y, args.vector_b.y),
        (args.vector_a.z, args.vector_b.z),
        (args.vector_a.w, args.vector_b.w),
    ]
    .into_iter()
    .enumerate()
    {
        data[lane] = a.to_bits();
        data[lane + 4] = b.to_bits();
    }
    data[13] = args.p3;
    data[14] = args.body_b;
    data[15] = stack_tail;
    data
}

/// Builds a collision event, leaving the full event initialization to `MakeEventHost`.
pub fn make_event<S: CollisionStore>(
    store: &mut S,
    args: MakeEventArgs,
    stack_tail: u32,
    host: &mut impl MakeEventHost<S>,
) -> u32 {
    let data = payload(store, args, stack_tail, host);
    let event = host.alloc_event(layout::EVENT_SIZE);
    if event == 0 {
        return 0;
    }

    let event = host.init_full(store, event, args.kind, args.body_a, [args.aux_a, args.aux_b], &data);
    if event != 0 {
        let grid_a = host.body_grid(store, args.body_a);
        if grid_a != 0 {
            let tag = store.grid_tag(grid_a);
            store.store_event_tag(event, tag);
        }
    }
    event
}

/// Builds the event through [`make_event`]; `stack_tail` is the payload's last word, which the builder frame holds
/// unwritten (`layout::make_event_tail`).
pub fn make_event_at<S: CollisionStore>(
    host: &mut impl MakeEventHost<S>,
    store: &mut S,
    args: MakeEventArgs,
    stack_tail: u32,
) -> u32 {
    make_event(store, args, stack_tail, host)
}
