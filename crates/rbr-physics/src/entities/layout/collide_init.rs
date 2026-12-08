//! `CGround::VfE8` (0x51c6f0) and `E33Mat34::CollideInit` (0x51bd30).

use super::frames::ROOT_IDENTITY;
use crate::entities::collide;
use crate::entities::ground::ProbeScratch;
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::stage;

/// A mesh query's hit: the point (w is the stack's residue, 0.0), the plane (the normal and its offset) and the
/// contact's words and scale.
#[derive(Clone, Copy, Debug)]
pub struct QueryOut {
    pub point: Vec4,
    pub plane: Vec4,
    pub words: [u32; 3],
    pub t: f32,
}

/// A grid contact for `InitFull`: the composed point, the query's point, its plane, its words, its scale and bodyB.
/// The zeros (`+0x3c`, `+0x40`) are always zero; the impl writes them.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub point: Vec4,
    pub hit: Vec4,
    pub plane: Vec4,
    pub words: [u32; 3],
    pub scale: f32,
    pub owner: u32,
}

/// The calls `CollideInit` makes. The impl holds the frame base `s` (`((entry - 4) & !0xF) - 0x860`), which places
/// each call at the original's depth. The contact grid (`+0x190`) stays in the impl's scratch: the port never names
/// it.
pub trait CollideHost {
    /// `NTweak::CE36SubBlock::Init` (0x4f3e80) on the frame's query words (`+0x90`).
    fn init_block(&mut self);
    /// bodyA's slot 0x120 (`CEntity::Vf120`): the two gate boxes, each four floats.
    fn gate_boxes(&mut self, body: u32) -> (Vec4, Vec4);
    /// The host's segment gate (0x4ff070) on `(a, b, 0)`. Non-zero when it passes.
    fn segment_gate(&mut self, host: u32, a: Vec4, b: Vec4) -> u32;
    /// bodyA's slot 0x30: its transform.
    fn transform(&mut self, body: u32) -> u32;
    /// bodyA's slot 0x118: the grid's source.
    fn grid_source(&mut self, body: u32) -> u32;
    /// `E37GridOps::M6610` (0x4f6610) on the frame's grid (`+0x190`) with `(source, transform, identity)`.
    fn build_grid(&mut self, source: u32, transform: u32, identity: u32);
    /// The grid's point (`+0x20`).
    fn grid_point(&mut self) -> Vec4;
    /// The grid's first-pass box count.
    fn grid_count(&mut self) -> u32;
    /// The grid's second-pass pair count.
    fn pair_count(&mut self) -> u32;
    /// The `i`th second-pass pair's boxes, each four floats.
    fn pair_boxes(&mut self, index: u32) -> (Vec4, Vec4);
    /// `E01Vec4::CopyFrom` (0x43c5b0) of the query's point to the hit: the copy, as values.
    fn copy_query_point(&mut self, query: Vec4) -> Vec4;
    /// `E38Ops::M_D760X` (0x4fd760) of the point against the `i`th first-pass box. `None` on a miss.
    fn query_first(&mut self, point: Vec4, index: u32) -> Option<QueryOut>;
    /// `E38Ops::M_D760X` (0x4fd760) of the `i`th second-pass pair forward (`first` to `second`). `None` on a miss.
    fn query_pair(&mut self, index: u32) -> Option<QueryOut>;
    /// `E38Ops::M_D760X` (0x4fd760) of the `i`th second-pass pair backward (`second` to `first`). `None` on a miss.
    fn query_pair_reverse(&mut self, index: u32) -> Option<QueryOut>;
    /// `E38Ops::M_D760X` (0x4fd760) of the probe (`hit` to `contact`). `None` on a miss.
    fn query_probe(&mut self, hit: Vec4, contact: Vec4) -> Option<QueryOut>;
    /// `E38Ops::M_EBC0` (0x4febc0) of the point. `None` on a miss.
    fn fallback_query(&mut self, point: Vec4) -> Option<QueryOut>;
    /// `E38RayClear` (0x4f6740) on the frame's grid (`+0x190`).
    fn ray_clear(&mut self);
    /// `E33Mat34::ComposeA` (0x51b4c0) of the `i`th first-pass box through `transform`.
    fn compose_edge(&mut self, index: u32, transform: u32) -> Vec4;
    /// `E33Mat34::ComposeA` (0x51b4c0) of the point through `transform`.
    fn compose_point(&mut self, point: Vec4, transform: u32) -> Vec4;
    /// `E33Mat34::ComposeA` (0x51b4c0) of the contact through `transform`.
    fn compose_contact(&mut self, contact: Vec4, transform: u32) -> Vec4;
    /// `CCollisionEvent::InitFull` (0x4f50e0) of a grid contact (`+0x60`).
    fn init_grid_event(&mut self, kind: u32, body: u32, contact: Contact) -> u32;
    /// `CCollisionEvent::InitFull` (0x4f50e0) of a point contact (`+0x20`): the composed `point` with the query's
    /// `hit`, `plane`, `words` and `t`, the pair `index` and, after the second pass, the normal source. The impl owns
    /// the overlapping frame words.
    fn init_point_event(
        &mut self,
        kind: u32,
        body: u32,
        point: Vec4,
        hit: Vec4,
        plane: Vec4,
        words: [u32; 3],
        t: f32,
        pair_index: u32,
        second_pass: bool,
    ) -> u32;
    /// `CColGrid::SampleB` (0x4e0950) of the `index`th box into the event at `event`.
    fn vertex_sample(&mut self, event: u32, index: u32);
    /// `CColGrid::SampleA` (0x4e0840) of the `index`th pair at `t` into the event at `event`.
    fn edge_sample(&mut self, event: u32, index: u32, t: f32);
    /// The event sink's slot 1 (0x4fc9a0) with `event`.
    fn report(&mut self, sink: u32, event: u32);
    /// `E11_VecLerp` (0x473c90) of `a` and `b` at `t`.
    fn lerp(&mut self, a: Vec4, b: Vec4, t: f32) -> Vec4;
    /// `E01Vec4::Normalize` (0x43c6a0) of the direction.
    fn normalize(&mut self, vector: Vec3) -> Vec3;
    /// `CFloat3::Length` (0x473b30) of the hit to the second box: the length, as values.
    fn to_second_length(&mut self, to_second: Vec3) -> f32;
    /// `CFloat3::Length` (0x473b30) of the first to the second box: the length, as values.
    fn span_length(&mut self, span: Vec3) -> f32;
}

/// The collision-system copy used by entity collisions and ground probes.
fn collide_host(mem: &Mem) -> u32 {
    stage::layout::CollisionQuery::EntityCollision.system(mem)
}

/// The frame of `CGround::VfE8` (`box_probe`) below its entry stack pointer `esp`: the scratch, and the entry stack
/// pointers of its calls (`FetchX` on both transforms, the host's query, and `CopyFrom`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbeFrame {
    pub scratch: ProbeScratch,
    pub fetch_sp: u32,
    pub query_sp: u32,
    pub copy_sp: u32,
}

pub fn box_probe_frame(esp: u32) -> ProbeFrame {
    let base = (esp - 4) & !0xf;
    ProbeFrame {
        scratch: ProbeScratch { first: base - 0x50, second: base - 0x60, out: base - 0x40 },
        fetch_sp: base - 0x7c,
        query_sp: base - 0x80,
        copy_sp: base - 0x78,
    }
}

/// bodyA's flags (+0x60), which `CollideInit` reads between its passes (bit 3: the second pass runs).
const BODY_FLAGS: u32 = 0x60;

/// `E33Mat34::CollideInit(a, b, c)` (0x51bd30, thiscall on bodyB, `ret 0xc`): bodyA is `body`, `sink` is `c`, `entry`
/// is the entry esp. The gate boxes from bodyA's slot 0x120 must pass the host's segment gate; then the grid is built
/// from bodyA's grid source and transform, and its point is queried against each first-pass box (a hit is a kind-4
/// contact at the box, sampled with `SampleB`). With bodyA's flag bit 3 each second-pass box pair is queried both ways;
/// both hitting is a kind-5 contact at the probe between them, sampled with `SampleA` at the hit's fraction. Without any
/// hit the host's fallback query on the point gives a kind-4 contact at the point (moved by half the gate height when
/// the second pass did not run). Every contact is reported to the sink. Returns 1 when one was, else 0 (eax).
pub fn collide_init(host: &mut impl CollideHost, mem: &mut Mem, this: u32, body: u32, sink: u32, entry: u32) -> u32 {
    let _entry = entry;
    host.init_block();
    let (gate_a, gate_b) = host.gate_boxes(body);
    if host.segment_gate(collide_host(mem), gate_a, gate_b) == 0 {
        return 0;
    }
    let identity = mem.u32(ROOT_IDENTITY);
    let transform = host.transform(body);
    let source = host.grid_source(body);
    host.build_grid(source, transform, identity);
    let point = host.grid_point();
    let count = host.grid_count();
    let mut hit = false;
    for i in 0..count {
        let Some(query) = host.query_first(point, i) else {
            continue;
        };
        let hit_point = host.copy_query_point(query.point);
        let composed = host.compose_edge(i, transform);
        let contact = Contact {
            point: composed,
            hit: hit_point,
            plane: query.plane,
            words: query.words,
            scale: 0.0,
            owner: this,
        };
        let event = host.init_grid_event(collide::HIT_KIND, body, contact);
        if event == 0 {
            continue;
        }
        host.vertex_sample(event, i);
        host.report(sink, event);
        hit = true;
    }
    if mem.u32(body + BODY_FLAGS) & collide::SECOND_PASS == 0 {
        if !hit {
            if let Some(query) = host.fallback_query(point) {
                fallback_hit(host, body, sink, gate_a, gate_b, point, query, 0, true);
                hit = true;
            }
        }
    } else {
        let pair_count = host.pair_count();
        for i in 0..pair_count {
            if pair_hit(host, body, sink, point, i, transform) {
                hit = true;
            }
        }
        if !hit {
            if let Some(query) = host.fallback_query(point) {
                fallback_hit(host, body, sink, gate_a, gate_b, point, query, pair_count, false);
                hit = true;
            }
        }
    }
    host.ray_clear();
    u32::from(hit)
}

/// The fallback hit: the contact is the point itself, moved against the normal by half the gate height without the
/// second pass (`moved`).
#[allow(clippy::too_many_arguments)]
fn fallback_hit(
    host: &mut impl CollideHost,
    body: u32,
    sink: u32,
    gate_a: Vec4,
    gate_b: Vec4,
    mut point: Vec4,
    query: QueryOut,
    pair_index: u32,
    moved: bool,
) {
    if moved {
        let normal = query.plane;
        let moved_point = collide::fallback_point(
            [point.x, point.y, point.z],
            [normal.x, normal.y, normal.z],
            gate_a.z,
            gate_b.z,
        );
        point = Vec4 { x: moved_point[0], y: moved_point[1], z: moved_point[2], w: point.w };
    }
    let hit = host.copy_query_point(query.point);
    let transform = host.transform(body);
    let composed = host.compose_point(point, transform);
    let event = host.init_point_event(
        collide::HIT_KIND,
        body,
        composed,
        hit,
        query.plane,
        query.words,
        query.t,
        pair_index,
        !moved,
    );
    if event != 0 {
        host.report(sink, event);
    }
}

/// One second-pass box pair: both directions hitting gives the midpoint, the direction from the summed normals (or,
/// when they cancel, from the midpoint to the point), normalised, and the probe from the midpoint along it queried
/// against the midpoint. A probe hit is the contact, sampled at the hit's fraction. Returns whether it reported one.
fn pair_hit(
    host: &mut impl CollideHost,
    body: u32,
    sink: u32,
    point: Vec4,
    index: u32,
    transform: u32,
) -> bool {
    let (Some(query), Some(reverse)) = (host.query_pair(index), host.query_pair_reverse(index)) else {
        return false;
    };
    let mid = host.lerp(query.point, reverse.point, collide::MIDPOINT);
    let sum = collide::normal_sum(
        [query.plane.x, query.plane.y, query.plane.z],
        [reverse.plane.x, reverse.plane.y, reverse.plane.z],
    );
    let cancel = collide::normals_cancel(sum);
    let direction = if cancel {
        Vec3 { x: point.x - mid.x, y: point.y - mid.y, z: point.z - mid.z }
    } else {
        Vec3 { x: sum[0], y: sum[1], z: sum[2] }
    };
    let n = host.normalize(direction);
    let probe = Vec4 { x: mid.x + n.x, y: mid.y + n.y, z: mid.z + n.z, w: 0.0 };
    let Some(probe_query) = host.query_probe(probe, mid) else {
        return false;
    };
    let hit = host.copy_query_point(probe_query.point);
    let plane = if cancel {
        probe_query.plane
    } else {
        let plane = collide::contact_plane([hit.x, hit.y, hit.z], [n.x, n.y, n.z]);
        Vec4 { x: plane[0], y: plane[1], z: plane[2], w: plane[3] }
    };
    let composed = host.compose_contact(mid, transform);
    let contact = Contact {
        point: composed,
        hit,
        plane,
        words: probe_query.words,
        scale: 0.0,
        owner: 0,
    };
    let event = host.init_grid_event(collide::PAIR_HIT_KIND, body, contact);
    if event == 0 {
        return false;
    }
    let (first, second) = host.pair_boxes(index);
    let to_second = Vec3 {
        x: second.x - hit.x,
        y: second.y - hit.y,
        z: second.z - hit.z,
    };
    let span = Vec3 {
        x: second.x - first.x,
        y: second.y - first.y,
        z: second.z - first.z,
    };
    let to_second_len = host.to_second_length(to_second);
    let span_len = host.span_length(span);
    host.edge_sample(event, index, to_second_len / span_len);
    host.report(sink, event);
    true
}
