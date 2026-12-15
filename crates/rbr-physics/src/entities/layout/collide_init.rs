//! `CGround::VfE8` (0x51c6f0) and `E33Mat34::CollideInit` (0x51bd30).

use crate::collision::grid_copy::GridCopy;
use crate::collision::layout::EVENT_SIZE;
use crate::collision::store::SurfaceRecord;
use crate::entities::collide;
use crate::math::vec::Vec3;
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::stage;

/// The calls `CollideInit` makes, each at its callee's entry stack pointer (the impl places them from the frame base
/// `s = ((entry - 4) & !0xF) - 0x860`). The vectors and records are the walk's values: the grid it builds, the hit
/// records of its queries and the payload words of its contacts are held by the walk, not in the frame.
pub trait CollideHost {
    /// `NTweak::CE36SubBlock::Init` (0x4f3e80) on the contact's query words: counted (the walk clears them).
    fn init_block(&mut self);
    /// bodyA's slot 0x120 (`CEntity::Vf120`): the two gate boxes, each four floats.
    fn gate_boxes(&mut self, body: u32) -> (Vec4, Vec4);
    /// The host's segment gate (0x4ff070) on `(a, b, 0)`. Non-zero when it passes.
    fn segment_gate(&mut self, host: u32, a: Vec4, b: Vec4) -> u32;
    /// bodyA's slot 0x30: its transform.
    fn transform(&mut self, body: u32) -> u32;
    /// bodyA's slot 0x118: the grid's source.
    fn grid_source(&mut self, body: u32) -> u32;
    /// `E37GridOps::M6610` (0x4f6610) on the walk's grid with `(source, transform, identity)`: the grid it builds.
    fn build_grid(&mut self, source: u32, transform: u32, identity: u32) -> GridCopy;
    /// `E01Vec4::CopyFrom` (0x43c5b0): counted (the walk copies the vector).
    fn copy_from(&mut self);
    /// `E38Ops::M_D760X` (0x4fd760) on the host with `(a, b, out, 0)`: the hit record, `None` on a miss.
    fn ray_query(&mut self, host: u32, a: Vec3, b: Vec3) -> Option<SurfaceRecord>;
    /// `E38Ops::M_EBC0` (0x4febc0) on the host with `(a, out, 0)`: the hit record, `None` on a miss.
    fn fallback_query(&mut self, host: u32, a: Vec3) -> Option<SurfaceRecord>;
    /// `E38RayClear` (0x4f6740) on the walk's grid: counted.
    fn ray_clear(&mut self);
    /// `E33Mat34::ComposeA` (0x51b4c0) on the identity object with `(point, transform, out)`: the composed row.
    /// `out` is the frame address the original writes it to (a placement).
    fn compose(&mut self, out: u32, identity: u32, point: Vec4, transform: u32) -> Vec4;
    /// `E36AllocEvent` (0x4f4f10, cdecl): a `size`-byte event, or 0.
    fn alloc_event(&mut self, size: u32) -> u32;
    /// `CCollisionEvent::InitFull` (0x4f50e0) on `event` with `(kind, body, contact, table, payload, 0)`: the contact's
    /// composed point, the host's zero table and the 16 payload words. Returns the event.
    fn init_event(&mut self, sp: u32, event: u32, kind: u32, body: u32, contact: (Vec4, &[u32; 16])) -> u32;
    /// `CColGrid::SampleB` (0x4e0950) on the grid with `(index, out_a, out_b)`.
    fn vertex_sample(&mut self, grid: &GridCopy, index: u32, out_a: u32, out_b: u32);
    /// `CColGrid::SampleA` (0x4e0840) on the grid with `(index, t, out_a, out_b)`.
    fn edge_sample(&mut self, grid: &GridCopy, index: u32, t: f32, out_a: u32, out_b: u32);
    /// The event sink's slot 1 (0x4fc9a0) with `event`.
    fn report(&mut self, sink: u32, event: u32);
    /// `E11_VecLerp` (0x473c90) on `a` with `(b, t)`.
    fn lerp(&mut self, a: Vec4, b: Vec4, t: f32) -> Vec4;
    /// `E01Vec4::Normalize` (0x43c6a0) on the vector: all four lanes.
    fn normalize(&mut self, vector: Vec4) -> Vec4;
    /// `CFloat3::Length` (0x473b30) of the vector (its x87 result).
    fn length(&mut self, vector: Vec3) -> f32;
    /// Reads bodyA's flags (+0x60) through the held entity table when present.
    fn body_flags(&self, mem: &Mem, body: u32) -> u32 {
        mem.u32(body + BODY_FLAGS)
    }
}

/// The collision-system copy used by entity collisions and ground probes.
fn collide_host(mem: &Mem) -> u32 {
    stage::layout::CollisionQuery::EntityCollision.system(mem)
}

/// bodyA's flags (+0x60), which `CollideInit` reads between its passes (bit 3: the second pass runs).
const BODY_FLAGS: u32 = 0x60;

/// The two samples `SampleA`/`SampleB` write into a collision event (`CCollisionEvent`, +0xa4 and +0xa8).
const EVENT_SAMPLES: [u32; 2] = [0xA4, 0xA8];

/// `CollideInit`'s frame: `s` is esp after the prologue (`push ebp`, `and esp, -0x10`, the exception record, 0x848
/// bytes of locals and three saved registers). The offsets are the asm's `esp`-relative ones; only the placements
/// the calls take are kept.
struct CollideFrame {
    s: u32,
}

impl CollideFrame {
    /// The contact: the composed point (+0) which `InitFull` takes as its first point, then the 16 words it copies
    /// from `+0x10`: the query's first four floats (its second point), the normal or plane (+0x20), the query's words
    /// (+0x30, +0x34, +0x38), two zero words (+0x3c, +0x40), a scale (+0x44, the fallback's +0x30 word) and bodyB
    /// (+0x48). `CE36SubBlock::Init` clears the block at +0x30 first.
    const CONTACT: u32 = 0x60;
    /// The query point (the fallback's contact is the point itself).
    const POINT: u32 = 0x20;

    fn at(&self, offset: u32) -> u32 {
        self.s + offset
    }
}

/// The contact's twenty words as the walk leaves them: a word it never wrote is `RESIDUE` (NaN-fill verdict,
/// notes/physics.md).
#[derive(Clone, Copy)]
struct Words([u32; 20]);

impl Words {
    const COMPOSED: usize = 0;
    const HIT: usize = 4;
    const PLANE: usize = 8;
    const QUERY: usize = 12;
    const ZERO: usize = 15;
    const SCALE: usize = 17;
    const OWNER: usize = 18;

    fn residue() -> Self {
        Words([crate::step::RESIDUE; 20])
    }

    fn vec4(&self, at: usize) -> Vec4 {
        let w = |k: usize| f32::from_bits(self.0[at + k]);
        Vec4 { x: w(0), y: w(1), z: w(2), w: w(3) }
    }

    fn set_vec4(&mut self, at: usize, v: Vec4) {
        self.0[at..at + 4].copy_from_slice(&[v.x, v.y, v.z, v.w].map(f32::to_bits));
    }

    fn set_xyz(&mut self, at: usize, v: [f32; 3]) {
        self.0[at..at + 3].copy_from_slice(&v.map(f32::to_bits));
    }

    fn xyz(&self, at: usize) -> [f32; 3] {
        let v = self.vec4(at);
        [v.x, v.y, v.z]
    }

    /// The words `InitFull` copies, from the query's first four floats.
    fn payload(&self) -> [u32; 16] {
        std::array::from_fn(|k| self.0[Self::HIT + k])
    }
}

/// What the walk holds of its frame: the query point, the pair walk's direction and the contact.
struct Frame {
    f: CollideFrame,
    point: Vec4,
    direction: Vec4,
    contact: Words,
}

/// A query's hit as the walk reads its output: the first four floats (lane w is the stack's, `RESIDUE`), the normal
/// with its plane offset, and the words the contact takes (the two surfaces and the second channel sum).
struct Hit {
    point: Vec4,
    normal: Vec4,
    words: [u32; 3],
    t: u32,
}

impl Hit {
    fn new(r: &SurfaceRecord) -> Self {
        Hit {
            point: r.point.extend(f32::from_bits(crate::step::RESIDUE)),
            normal: r.normal.extend(r.plane_offset),
            words: [r.surfaces[0], r.surfaces[1], r.channels[1].to_bits()],
            t: r.t.to_bits(),
        }
    }

    fn normal_xyz(&self) -> [f32; 3] {
        [self.normal.x, self.normal.y, self.normal.z]
    }
}

fn xyz(v: Vec4) -> Vec3 {
    v.xyz()
}

/// `E33Mat34::CollideInit(a, b, c)` (0x51bd30, thiscall on bodyB, `ret 0xc`): bodyA is `body`, `sink` is `c`, `entry`
/// is the entry esp. The gate boxes from bodyA's slot 0x120 must pass the host's segment gate; then the grid is built
/// from bodyA's grid source and transform, and its point is queried against each first-pass box (a hit is a kind-4
/// contact at the box, sampled with `SampleB`). With bodyA's flag bit 3 each second-pass box pair is queried both ways;
/// both hitting is a kind-5 contact at the probe between them, sampled with `SampleA` at the hit's fraction. Without any
/// hit the host's fallback query on the point gives a kind-4 contact at the point (moved by half the gate height when
/// the second pass did not run). Every contact is reported to the sink. Returns 1 when one was, else 0 (eax).
pub fn collide_init(host: &mut impl CollideHost, mem: &Mem, this: u32, body: u32, sink: u32, entry: u32) -> u32 {
    let mut frame = Frame {
        f: CollideFrame { s: ((entry - 4) & !0xF) - 0x860 },
        point: Vec4::default(),
        direction: Vec4::default(),
        contact: Words::residue(),
    };
    host.init_block();
    let (gate_a, gate_b) = host.gate_boxes(body);
    if host.segment_gate(collide_host(mem), gate_a, gate_b) == 0 {
        return 0;
    }
    // The query words are cleared, the scale is zero, bodyB is the owner, and two more words are zero.
    frame.contact.0[Words::QUERY..Words::QUERY + 3].fill(0);
    frame.contact.0[Words::SCALE] = 0;
    frame.contact.0[Words::OWNER] = this;
    frame.contact.0[Words::ZERO..Words::ZERO + 2].fill(0);
    let identity = super::frames::identity_root();
    let transform = host.transform(body);
    let source = host.grid_source(body);
    let grid = host.build_grid(source, transform, identity);
    host.copy_from();
    frame.point = grid.centre;
    let mut hit = false;
    for i in 0..u32::from(grid.count) {
        let edge = grid.point(i);
        let Some(found) = host.ray_query(collide_host(mem), xyz(grid.centre), xyz(edge)) else {
            continue;
        };
        let found = Hit::new(&found);
        frame.take_query(&found);
        let event = report_contact(host, &mut frame, body, edge, &found, collide::HIT_KIND);
        let [a, b] = EVENT_SAMPLES.map(|k| event + k);
        host.vertex_sample(&grid, i, a, b);
        host.report(sink, event);
        hit = true;
    }
    let point = frame.point;
    if host.body_flags(mem, body) & collide::SECOND_PASS == 0 {
        if !hit {
            if let Some(found) = host.fallback_query(collide_host(mem), xyz(point)) {
                fallback_hit(host, &mut frame, body, sink, &Hit::new(&found), (gate_a, gate_b), true);
                hit = true;
            }
        }
    } else {
        for i in 0..u32::from(grid.pair_count) {
            let [first, second, ..] = grid.pair(i);
            let (first, second) = (grid.point(u32::from(first)), grid.point(u32::from(second)));
            hit |= pair_hit(host, &mut frame, mem, body, sink, (&grid, i), (first, second));
        }
        if !hit {
            let point = frame.point;
            if let Some(found) = host.fallback_query(collide_host(mem), xyz(point)) {
                fallback_hit(host, &mut frame, body, sink, &Hit::new(&found), (gate_a, gate_b), false);
                hit = true;
            }
        }
    }
    host.ray_clear();
    u32::from(hit)
}

impl Frame {
    /// The query output's words and normal (or plane) to the contact.
    fn take_query(&mut self, found: &Hit) {
        self.contact.0[Words::QUERY..Words::QUERY + 3].copy_from_slice(&found.words);
        self.contact.set_vec4(Words::PLANE, found.normal);
    }
}

/// A contact's common tail: `InitFull`'s point is the query output's first four floats (`CopyFrom`), then bodyA's
/// transform composes `at` into the contact and an allocated event is initialised with `kind`. Returns the event (0
/// when the allocation failed).
fn report_contact(host: &mut impl CollideHost, frame: &mut Frame, body: u32, at: Vec4, found: &Hit, kind: u32) -> u32 {
    host.copy_from();
    frame.contact.set_vec4(Words::HIT, found.point);
    compose_contact(host, frame, body, at, false, kind)
}

/// Composes `at` through bodyA's transform into the contact (or, for a fallback contact, into the query point, which
/// is the contact) and initialises an event from the composed point and the contact's 16 words.
fn compose_contact(
    host: &mut impl CollideHost,
    frame: &mut Frame,
    body: u32,
    at: Vec4,
    on_point: bool,
    kind: u32,
) -> u32 {
    let s = frame.f.s;
    let transform = host.transform(body);
    let out = frame.f.at(if on_point { CollideFrame::POINT } else { CollideFrame::CONTACT });
    let composed = host.compose(out, super::frames::identity_root(), at, transform);
    if on_point {
        frame.point = composed;
    } else {
        frame.contact.set_vec4(Words::COMPOSED, composed);
    }
    let event = host.alloc_event(EVENT_SIZE);
    if event == 0 {
        return 0;
    }
    host.init_event(s - 0x1C, event, kind, body, (composed, &frame.contact.payload()))
}

/// The fallback hit (asm 0x51bf93 and 0x51c54d): the output's normal to the plane, `CopyFrom` of its point, its words;
/// without the second pass (`moved`) the point first moves against the normal by half the gate height. The contact is
/// the point itself.
fn fallback_hit(
    host: &mut impl CollideHost,
    frame: &mut Frame,
    body: u32,
    sink: u32,
    found: &Hit,
    (gate_a, gate_b): (Vec4, Vec4),
    moved: bool,
) {
    frame.contact.0[Words::SCALE] = found.t;
    frame.contact.set_vec4(Words::PLANE, found.normal);
    host.copy_from();
    frame.contact.set_vec4(Words::HIT, found.point);
    if moved {
        let point = [frame.point.x, frame.point.y, frame.point.z];
        let [x, y, z] = collide::fallback_point(point, found.normal_xyz(), gate_a.z, gate_b.z);
        frame.point = Vec4 { x, y, z, w: frame.point.w };
    }
    frame.contact.0[Words::QUERY..Words::QUERY + 3].copy_from_slice(&found.words);
    let at = frame.point;
    let event = compose_contact(host, frame, body, at, true, collide::HIT_KIND);
    host.report(sink, event);
}

/// One second-pass box pair (asm 0x51c110-0x51c4f8): `first` to `second`, then on a hit `second` to `first` into the
/// reverse output. Both hitting: the midpoint of the two outputs (`E11_VecLerp`), the direction from the summed normals
/// (or, when they cancel, from the midpoint to the point), normalised, and the probe from the midpoint along it queried
/// against the midpoint. A probe hit is the contact: its point, its words, and the query's normal or the plane through
/// the hit; the event is sampled at the hit's fraction from `first` to `second`. Returns whether it reported one.
fn pair_hit(
    host: &mut impl CollideHost,
    frame: &mut Frame,
    mem: &Mem,
    body: u32,
    sink: u32,
    (grid, index): (&GridCopy, u32),
    (first, second): (Vec4, Vec4),
) -> bool {
    let Some(out) = host.ray_query(collide_host(mem), xyz(first), xyz(second)) else {
        return false;
    };
    let Some(reverse) = host.ray_query(collide_host(mem), xyz(second), xyz(first)) else {
        return false;
    };
    let (out, reverse) = (Hit::new(&out), Hit::new(&reverse));
    let sum = collide::normal_sum(out.normal_xyz(), reverse.normal_xyz());
    frame.direction = Vec4 { x: sum[0], y: sum[1], z: sum[2], w: frame.direction.w };
    let mid = host.lerp(out.point, reverse.point, collide::MIDPOINT);
    frame.contact.set_vec4(Words::COMPOSED, mid);
    let cancel = collide::normals_cancel(sum);
    if cancel {
        let (p, mid) = (frame.point, frame.contact.xyz(Words::COMPOSED));
        frame.direction = Vec4 { x: p.x - mid[0], y: p.y - mid[1], z: p.z - mid[2], w: frame.direction.w };
    }
    frame.direction = host.normalize(frame.direction);
    let (n, mid) = ([frame.direction.x, frame.direction.y, frame.direction.z], frame.contact.xyz(Words::COMPOSED));
    frame.contact.set_xyz(Words::HIT, collide::probe_point(mid, n));
    let probe = frame.contact.vec4(Words::HIT);
    let Some(found) = host.ray_query(collide_host(mem), xyz(probe), xyz(frame.contact.vec4(Words::COMPOSED))) else {
        return false;
    };
    let found = Hit::new(&found);
    host.copy_from();
    frame.contact.set_vec4(Words::HIT, found.point);
    frame.contact.0[Words::QUERY..Words::QUERY + 3].copy_from_slice(&found.words);
    if cancel {
        frame.contact.set_vec4(Words::PLANE, found.normal);
    } else {
        let plane = collide::contact_plane(frame.contact.xyz(Words::HIT), n);
        frame.contact.set_vec4(Words::PLANE, Vec4 { x: plane[0], y: plane[1], z: plane[2], w: plane[3] });
    }
    let at = frame.contact.vec4(Words::COMPOSED);
    let event = compose_contact(host, frame, body, at, false, collide::PAIR_HIT_KIND);
    let (b, h, a) = (xyz(second), frame.contact.xyz(Words::HIT), xyz(first));
    let to_second_vector = Vec3 { x: b.x - h[0], y: b.y - h[1], z: b.z - h[2] };
    let span_vector = Vec3 { x: b.x - a.x, y: b.y - a.y, z: b.z - a.z };
    let to_second = host.length(to_second_vector);
    let span = host.length(span_vector);
    let [out_a, out_b] = EVENT_SAMPLES.map(|k| event + k);
    host.edge_sample(grid, index, to_second / span, out_a, out_b);
    host.report(sink, event);
    true
}
