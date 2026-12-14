//! `E51Wheel::M3D520` (0x53d520), the ground probe, and the wheel tuning NGP retunes.

use super::fields::{
    BLOCK_DIFF, BLOCK_TAG_1, BLOCK_TAG_2, BLOCK_WEIGHT, RAY_BLOCK_WORDS, RAY_DISTANCE, RAY_HIT, RAY_HIT_POINT,
    RAY_NORMAL, RAY_OFFSET, RAY_VALID, TYRE_SCRATCH,
};
use super::store::WheelStore;
use super::typed::{slot, Slot};
use crate::math::vec::{Vec3, Vec4};

/// The probe's scratch, as offsets from the body's frame `S` (its `esp` after the prologue, see `PROBE_PROLOGUE`): the
/// E46 output `rayWork` at `PROBE_RAYS` (the list `E45_M46A0` reads), the eight ray objects of `PROBE_RAY_SIZE` bytes
/// from `PROBE_RAY_BLOCKS` (the constructor and destructor iterators' array, 0x30 past the list), the hit buffer
/// `PROBE_HIT` (0x40 bytes: the hit's words, its distance at `PROBE_HIT_DIST`), the mesh cast's surface-record scratch
/// `PROBE_MESH_OUT` (the record's words at the ray block's `RAY_HIT_POINT` on), the sweep's 16-byte output and its
/// distance, and the vectors the casts take by pointer.
pub const PROBE_HIT: u32 = 0x90;
pub const PROBE_HIT_DIST: u32 = 0x30;
pub const PROBE_MESH_OUT: u32 = 0x00;
pub const PROBE_SWEEP_OUT: u32 = 0xD0;
pub const PROBE_SWEEP_DIST: u32 = 0x40;
pub const PROBE_RAYS: u32 = 0xE0;
pub const PROBE_RAY_BLOCKS: u32 = 0x110;
pub const PROBE_RAY_SIZE: u32 = 0x6B0;
/// The bytes of the scratch the probe uses: up to the end of the eight rays.
pub const PROBE_SCRATCH: u32 = PROBE_RAY_BLOCKS + 8 * PROBE_RAY_SIZE;
/// The body's frame below the entry's aligned `ebp`: the SEH record and its try level (16 bytes), the `_chkstk`
/// allocation (0x3694) and the three saved registers (12 bytes). `S` is that `esp`; the callees run below it.
pub const PROBE_PROLOGUE: u32 = 0x36B0;

/// The word the probe copies into the minus edge block's offset (`*0x739594`).
const MINUS_EDGE_OFFSET: u32 = 0x0073_9594;
/// The best-hit limit (`2.0`), the blend's average (`0.5`), and the plus edge block's offset (`0.1`).
const PROBE_LIMIT: f32 = 2.0;
const HALF: f32 = 0.5;
const PLUS_EDGE_OFFSET: f32 = 0.1;

/// The wheel constants NGP makes per-car values (`10171300`, `10171304`, `10171308`; `notes/ngp.md`): the ground
/// probe's test vector fill, the table lerp's first weight, and the pose (the centre ray's floor, the lerps' base).
/// 1.02 has them as constants: 0.4 (`0x72f664`), 0.15 (`0x72d154`) and 0.2 (`0x72f428`, and the probe's push).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelTuning {
    pub fill: f32,
    pub weight: f32,
    pub pose: f32,
}

/// What NGP retunes in the ground probe: the collision system its casts run on (NGP's own copy, where 1.02 has the
/// one at `g_7c755c`) and the wheel constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProbeTuning {
    pub collision: u32,
    pub wheel: WheelTuning,
}

/// One of the probe's three ray blocks, by its ray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayBlockId {
    /// The centre ray's block (`+0xc20`).
    Centre,
    /// The minus edge's block (`+0xc90`).
    Minus,
    /// The plus edge's block (`+0xd00`).
    Plus,
}

impl RayBlockId {
    /// The block's field in the wheel's typed state.
    pub fn slot(self) -> Slot<[u32; RAY_BLOCK_WORDS]> {
        match self {
            RayBlockId::Centre => slot::ray_centre,
            RayBlockId::Minus => slot::ray_edge_minus,
            RayBlockId::Plus => slot::ray_edge_plus,
        }
    }
}

/// The original callees the probe calls, each with the arguments the asm passes: the object `ecx` names first, then the
/// stack words in order. The callees with an `eax` return it. The probe's wheel words go to them as values; the
/// binding stages the values at addresses for the callees that still take them by address.
pub trait GroundCalls {
    /// `TyreTail_Get14` (0x5326c0) on the tyre scratch, then its state's effective radius
    /// (`tyre::layout::STATE_EFFECTIVE_RADIUS`): the tyre's as the step leaves it at this point.
    fn effective_radius(&mut self, scratch: u32) -> f32;
    /// `CWheel::Unk96e0` (0x5396e0) on the wheel (name ours).
    fn table_lerp_pair(&mut self, wheel: u32);
    /// `E39_SegTest170` (0x4ff170) on `object` with the segment's centre (the world hub) and half extents (the fill
    /// vector), and a null output.
    fn query_box_faces(&mut self, object: u32, centre: Vec3, half: Vec3);
    /// The eight rays' constructor iterator (`eh vector constructor iterator`, 0x70c408) over `blocks`.
    fn ray_blocks_init(&mut self, blocks: u32);
    /// The eight rays' destructor iterator (0x70c4da) over `blocks`.
    fn ray_blocks_fini(&mut self, blocks: u32);
    /// `E46_Kernel5bd0` (0x525bd0, `physics_core::layout::detector_calls::kernel_collect`): the entities between
    /// `centre` (the world hub) and `half` (the fill vector), mask 8, no exclusion, to `out`.
    fn collect_entities(&mut self, centre: Vec3, half: Vec3, out: u32);
    /// `E38Ops::M_D760X` (0x4fd760, `collision::mesh::mesh_ray_query`) on `object` with `(start, test, 0)`: its
    /// result; a hit's surface record goes to `out` (the probe's mesh scratch).
    fn mesh_ray_query(&mut self, object: u32, start: Vec3, test: Vec3, out: u32) -> u32;
    /// `E45_M46A0` (0x5246a0) with `(a, b, list, out)`: the sweep of the collected edges from `a` to `b`, its hit
    /// words to `out`; the hit object's pointer, or 0.
    fn cast_ray(&mut self, a: Vec3, b: Vec3, list: u32, out: u32) -> u32;
    /// The hit object's virtual at `+0x154` (ECX = `hit`): its eax.
    fn hit_flag(&mut self, hit: u32) -> u32;
    /// `E51Wheel::M3D460` (0x53d460, [`update_ray_block`](super::update_ray_block)) with `(block, limit, floor)`.
    fn update_ray_block(&mut self, block: RayBlockId, limit: f32, floor: f32);
    /// `E38_004FAD90` (0x4fad90, stdcall): `(a, b, c, d)`: the sweep from `a` along `b`'s test vector: its eax and
    /// the distance it writes.
    fn segment_sweep(&mut self, a: Vec3, b: Vec3) -> (u32, f32);
    /// `CWheel::Unk9290` (0x539290, [`pick_contact`](super::pick_contact)) on the wheel with `(a, b, out)`.
    fn pick_contact(&mut self, wheel: u32, a: RayBlockId, b: RayBlockId, out: u32);
    /// `CWheel::Unk9900` (0x539900) on the wheel with `(x, y, z)`.
    fn blend_tags(&mut self, wheel: u32, x: u32, y: u32, z: f32);
    /// `NTweak::CFloat3::LoadBinary` (0x4f3d20) on `to` with the data `value`.
    fn load_binary(&mut self, to: u32, value: Vec4);
}

/// `E01Vec4::CopyFrom` (0x43c5b0): the 16 bytes at `src` go to the wheel's field `to`.
fn copy_into<S: WheelStore>(mem: &mut S, this: u32, to: Slot<Vec4>, src: u32) {
    let v = Vec4::load(mem, src);
    mem.set(this, to, v);
}

/// A ray block's word at `off` (a `RAY_*`/`BLOCK_*` offset).
fn blk_word<S: WheelStore>(mem: &S, this: u32, blk: RayBlockId, off: u32) -> u32 {
    mem.get(this, blk.slot())[(off / 4) as usize]
}

/// A ray block's word at `off`, set.
fn blk_set<S: WheelStore>(mem: &mut S, this: u32, blk: RayBlockId, off: u32, word: u32) {
    let mut block = mem.get(this, blk.slot());
    block[(off / 4) as usize] = word;
    mem.set(this, blk.slot(), block);
}

/// A ray block's float at `off`.
fn blk_f32<S: WheelStore>(mem: &S, this: u32, blk: RayBlockId, off: u32) -> f32 {
    f32::from_bits(blk_word(mem, this, blk, off))
}

/// A ray block's vector at `off` (four words).
fn blk_vec4<S: WheelStore>(mem: &S, this: u32, blk: RayBlockId, off: u32) -> Vec4 {
    let block = mem.get(this, blk.slot());
    let at = (off / 4) as usize;
    Vec4 {
        x: f32::from_bits(block[at]),
        y: f32::from_bits(block[at + 1]),
        z: f32::from_bits(block[at + 2]),
        w: f32::from_bits(block[at + 3]),
    }
}

/// The block words a mesh cast's surface record writes (the record at `RAY_HIT_POINT`: the point, the normal, the
/// plane offset, the channels, the surfaces, the distance and the flags; the word at `+0x1c` it does not write).
const MESH_BLOCK_WORDS: [usize; 14] = [4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18];

/// Copies a cast's hit words from `src` (in the image, `count` words from its start) into `blk` at `RAY_HIT_POINT`.
fn copy_hit_words<S: WheelStore>(mem: &mut S, this: u32, blk: RayBlockId, src: u32, count: usize) {
    let mut block = mem.get(this, blk.slot());
    let at = (RAY_HIT_POINT / 4) as usize;
    for (k, word) in block[at..at + count].iter_mut().enumerate() {
        *word = mem.u32(src + 4 * k as u32);
    }
    mem.set(this, blk.slot(), block);
}

/// `a * s + b` in each lane (the asm's `mulps` then `addps`).
fn scaled_plus(a: Vec4, s: f32, b: Vec4) -> Vec4 {
    Vec4 { x: a.x * s + b.x, y: a.y * s + b.y, z: a.z * s + b.z, w: a.w * s + b.w }
}

/// The miss test of a ray cast, in the asm's order: no hit; the hit's `+0x154` says so; or the block already holds a
/// hit whose distance is not above the new one. The compare is false for a NaN, so a NaN distance misses.
fn ray_misses<S: WheelStore>(
    mem: &S,
    calls: &mut impl GroundCalls,
    this: u32,
    blk: RayBlockId,
    buf: u32,
    obj: u32,
) -> bool {
    obj == 0
        || calls.hit_flag(obj) != 0
        || (blk_word(mem, this, blk, RAY_HIT) != 0
            && !(blk_f32(mem, this, blk, RAY_DISTANCE) > mem.f32(buf + PROBE_HIT_DIST)))
}

/// Whether a hit takes the best so far: its flag byte has bit 4, and its distance is below `limit`.
fn hit_takes<S: WheelStore>(mem: &S, obj: u32, dist: f32, limit: f32) -> bool {
    (mem.solid_u32(obj + 0x60) as u8) & 4 != 0 && dist < limit
}

/// `E51Wheel::M3D520` (0x53d520, thiscall, `ret 8`): the ground probe. Three ray casts along the probe direction (from
/// the carcass edges `+0xa20` and `+0xa40` and the world hub `+0xa30`), each into its block (`+0xc90`, `+0xd00`,
/// `+0xc20`) with `M3D460`, then the blend of the hits into `out` (the contact point) and `normal` (the contact normal).
/// Returns 1 when the blend runs, 0 when no ray found a block to blend (the early return). `frame` is the body's `S`
/// (the scratch is `PROBE_SCRATCH` bytes above it); `normal` is the second stack argument.
pub fn ground_probe<S: WheelStore>(
    mem: &mut S,
    calls: &mut impl GroundCalls,
    this: u32,
    frame: u32,
    out: u32,
    normal: u32,
    tuning: ProbeTuning,
) -> u32 {
    let o = this;
    let hub = mem.get(o, slot::world_hub);
    let dir = mem.get(o, slot::probe_direction);
    let (minus, centre, plus) = (RayBlockId::Minus, RayBlockId::Centre, RayBlockId::Plus);
    let list = frame + PROBE_RAYS;
    let blocks = frame + PROBE_RAY_BLOCKS;
    let buf = frame + PROBE_HIT;
    let mesh_out = frame + PROBE_MESH_OUT;
    let object = tuning.collision;

    let radius = calls.effective_radius(o + TYRE_SCRATCH);
    blk_set(mem, o, minus, RAY_OFFSET, mem.u32(MINUS_EDGE_OFFSET));
    blk_set(mem, o, centre, RAY_OFFSET, 0.0f32.to_bits());
    blk_set(mem, o, plus, RAY_OFFSET, PLUS_EDGE_OFFSET.to_bits());
    mem.set(o, slot::ground_body, 0);
    let mut best = PROBE_LIMIT;
    calls.table_lerp_pair(o);
    let fill = Vec3 { x: tuning.wheel.fill, y: tuning.wheel.fill, z: tuning.wheel.fill };
    calls.query_box_faces(object, hub.xyz(), fill);
    calls.ray_blocks_init(blocks);
    calls.collect_entities(hub.xyz(), fill, list);

    // Ray 1: from the minus edge, its test vector is the probe direction plus the start; the hit goes to its block.
    let start = mem.get(o, slot::carcass_edge_minus);
    let test = scaled_plus(dir, 1.0, start);
    blk_set(mem, o, minus, RAY_HIT, calls.mesh_ray_query(object, start.xyz(), test.xyz(), mesh_out));
    if blk_word(mem, o, minus, RAY_HIT) != 0 {
        let mut block = mem.get(o, minus.slot());
        for &at in &MESH_BLOCK_WORDS {
            block[at] = mem.u32(mesh_out + 4 * (at - 4) as u32);
        }
        mem.set(o, minus.slot(), block);
    }
    let obj = calls.cast_ray(start.xyz(), test.xyz(), list, buf);
    if !ray_misses(mem, calls, o, minus, buf, obj) {
        blk_set(mem, o, minus, RAY_HIT, 1);
        copy_hit_words(mem, o, minus, buf, 16);
        let dist = mem.f32(buf + PROBE_HIT_DIST);
        if hit_takes(mem, obj, dist, PROBE_LIMIT) {
            mem.set(o, slot::ground_body, obj);
            best = dist;
        }
        calls.update_ray_block(minus, radius, mem.get(o, slot::sector_values)[1]);
    } else if blk_word(mem, o, minus, RAY_HIT) != 0 {
        calls.update_ray_block(minus, radius, mem.get(o, slot::sector_values)[1]);
    } else {
        blk_set(mem, o, minus, RAY_VALID, 0);
    }

    // Ray 2: from the plus edge (the same test vector form).
    let start = mem.get(o, slot::carcass_edge_plus);
    let test = scaled_plus(dir, 1.0, start);
    blk_set(mem, o, plus, RAY_HIT, calls.mesh_ray_query(object, start.xyz(), test.xyz(), mesh_out));
    if blk_word(mem, o, plus, RAY_HIT) != 0 {
        let mut block = mem.get(o, plus.slot());
        for &at in &MESH_BLOCK_WORDS {
            block[at] = mem.u32(mesh_out + 4 * (at - 4) as u32);
        }
        mem.set(o, plus.slot(), block);
    }
    let obj = calls.cast_ray(start.xyz(), test.xyz(), list, buf);
    if !ray_misses(mem, calls, o, plus, buf, obj) {
        blk_set(mem, o, plus, RAY_HIT, 1);
        copy_hit_words(mem, o, plus, buf, 16);
        let dist = mem.f32(buf + PROBE_HIT_DIST);
        if hit_takes(mem, obj, dist, best) {
            mem.set(o, slot::ground_body, obj);
            best = dist;
        }
        calls.update_ray_block(plus, radius, mem.get(o, slot::sector_values)[1]);
    } else if blk_word(mem, o, plus, RAY_HIT) != 0 {
        calls.update_ray_block(plus, radius, mem.get(o, slot::sector_values)[1]);
    } else {
        blk_set(mem, o, plus, RAY_VALID, 0);
    }

    // Ray 3: from the world hub; the hit goes to the centre block.
    let test = scaled_plus(dir, 1.0, hub);
    mem.set(o, slot::centre_ray_start, hub);
    mem.set(o, slot::centre_ray_end, test);
    mem.set(o, slot::probe_direction_copy, dir);
    blk_set(mem, o, centre, RAY_HIT, calls.mesh_ray_query(object, hub.xyz(), test.xyz(), mesh_out));
    if blk_word(mem, o, centre, RAY_HIT) != 0 {
        let mut block = mem.get(o, centre.slot());
        for &at in &MESH_BLOCK_WORDS {
            block[at] = mem.u32(mesh_out + 4 * (at - 4) as u32);
        }
        mem.set(o, centre.slot(), block);
    }
    let obj = calls.cast_ray(hub.xyz(), test.xyz(), list, buf);
    let miss = ray_misses(mem, calls, o, centre, buf, obj);
    if !miss {
        blk_set(mem, o, centre, RAY_HIT, 1);
        copy_hit_words(mem, o, centre, buf, 16);
        if hit_takes(mem, obj, mem.f32(buf + PROBE_HIT_DIST), best) {
            mem.set(o, slot::ground_body, obj);
        }
    } else if blk_word(mem, o, centre, RAY_HIT) == 0 {
        blk_set(mem, o, centre, RAY_VALID, 0);
        mem.set(o, slot::sweep_residue, 0.0);
    }
    if !miss || blk_word(mem, o, centre, RAY_HIT) != 0 {
        // The sweep path: the centre block's update with the pose floor, then the sweep from the hub along the probe.
        calls.update_ray_block(centre, radius, tuning.wheel.pose);
        let (hv, dist) = calls.segment_sweep(hub.xyz(), test.xyz());
        let residue = if hv != 0 && radius > dist { radius - dist } else { 0.0 };
        mem.set(o, slot::sweep_residue, residue);
    }

    // The blend. Without a block the probe clears its blocks and returns 0.
    fn valid<S: WheelStore>(mem: &S, o: u32, blk: RayBlockId) -> bool {
        blk_word(mem, o, blk, RAY_VALID) != 0
    }
    let edge_valid = valid(mem, o, minus) || valid(mem, o, plus);
    if !valid(mem, o, centre) && !edge_valid {
        calls.ray_blocks_fini(blocks);
        return 0;
    }
    // The asm stores the cross's three lanes only; lane 3 (+0xA9C) keeps its old value, and the stack copies read it.
    let cross = mem.get(o, slot::world_axle).cross3(dir);
    let axis = mem.get(o, slot::frame_axis);
    mem.set(o, slot::frame_axis, Vec4 { w: axis.w, ..cross });
    let distance = if valid(mem, o, minus) && valid(mem, o, plus) {
        let average = (blk_f32(mem, o, plus, BLOCK_DIFF) + blk_f32(mem, o, minus, BLOCK_DIFF)) * HALF;
        if !valid(mem, o, centre) || !(average > blk_f32(mem, o, centre, BLOCK_DIFF)) {
            calls.pick_contact(o, minus, plus, normal);
            average
        } else {
            calls.load_binary(normal, blk_vec4(mem, o, centre, RAY_NORMAL));
            blk_f32(mem, o, centre, BLOCK_DIFF)
        }
    } else {
        if !valid(mem, o, minus) {
            mem.set(o, minus.slot(), mem.get(o, plus.slot()));
        }
        if !valid(mem, o, centre) {
            blk_set(mem, o, centre, BLOCK_DIFF, radius.to_bits());
        }
        let centre_diff = blk_f32(mem, o, centre, BLOCK_DIFF);
        let edge_diff = blk_f32(mem, o, minus, BLOCK_DIFF);
        if !edge_valid {
            calls.load_binary(normal, blk_vec4(mem, o, centre, RAY_NORMAL));
            centre_diff
        } else if !valid(mem, o, centre) {
            calls.load_binary(normal, blk_vec4(mem, o, minus, RAY_NORMAL));
            (centre_diff + edge_diff) * HALF
        } else if centre_diff > edge_diff {
            calls.pick_contact(o, centre, minus, normal);
            (centre_diff + edge_diff) * HALF
        } else {
            calls.load_binary(normal, blk_vec4(mem, o, centre, RAY_NORMAL));
            centre_diff
        }
    };
    mem.set(o, slot::speed_scale, distance);
    scaled_plus(dir, distance, hub).store(mem, out);
    if blk_word(mem, o, centre, RAY_HIT) == 0 {
        let source = if blk_word(mem, o, minus, RAY_HIT) != 0 { minus } else { plus };
        mem.set(o, centre.slot(), mem.get(o, source.slot()));
    }
    calls.blend_tags(
        o,
        blk_word(mem, o, centre, BLOCK_TAG_1),
        blk_word(mem, o, centre, BLOCK_TAG_2),
        blk_f32(mem, o, centre, BLOCK_WEIGHT),
    );
    if blk_word(mem, o, centre, RAY_HIT) != 0 {
        copy_into(mem, o, slot::contact_point_copy, out);
    }
    if blk_word(mem, o, minus, RAY_HIT) != 0 {
        mem.set(o, slot::minus_hit_point_copy, blk_vec4(mem, o, minus, RAY_HIT_POINT));
    }
    if blk_word(mem, o, plus, RAY_HIT) != 0 {
        mem.set(o, slot::plus_hit_point_copy, blk_vec4(mem, o, plus, RAY_HIT_POINT));
    }
    calls.ray_blocks_fini(blocks);
    1
}
