//! The wheel's axis, lerp, setter, tag and transform calls (`M3A8A0`-`M3D460`, `Copy100`, `Blend4`, `Unk9290`,
//! `Unk94d0`, `Unk97a0`) and the slot forwards.

use super::fields::{
    BLOCK_CLAMP_A, BLOCK_CLAMP_B, BLOCK_DIFF, BLOCK_TAG_1, BLOCK_TAG_2, BLOCK_TOTAL, BLOCK_WEIGHT, CAR_FLAG_XFORM,
    DEF_FLAGS, DEF_PAIR_TAG, EDGE_ACROSS, FLAG_PAIR_TAG, RAY_BLOCK_WORDS, RAY_DISTANCE, RAY_NORMAL, RAY_VALID, STRUT,
    STRUT_INNER_BUMP_POS, STRUT_OUTER_BUMP_POS, STRUT_TWEAK, XFORM_PAIRS,
};
use super::host::{transform_call, CarSlotCalls, CarXform, SlotCalls, StrutCalls, WalkCalls};
use super::store::WheelStore;
use super::typed::{slot, Slot};
use crate::car_body::layout::slot as car_slot;
use crate::car_body::transform::FRAME;
use crate::math::vec::{Vec3, Vec4};
use crate::rigid_body::layout::{ANGULAR_VELOCITY, LINEAR_VELOCITY};
use crate::wheel::axes::{self, Trig};
use crate::wheel::axis_force::{self, AxisForceIn};
use crate::wheel::{contact, hub, ray, strut, walk};

/// `M3D460` (0x53d460) on the ray block `blk`: when the CDef's flag bit is set, the block takes the CDef's pair tag for
/// both tags and a zero weight (written before `M3D230`). Then the blend runs, NGP's (`wheel::layout::tag_blend`, its call
/// at `0x53d49d`; 1.02's `M3D230` is not run), and the difference `distance - total` is read (after the call) and stored
/// at `+0x64`, limited by `ray::limit_ray` with `limit` and `floor`; its valid word and limit words follow.
pub fn update_ray_block<S: WheelStore>(
    mem: &mut S,
    this: u32,
    blk: Slot<[u32; RAY_BLOCK_WORDS]>,
    limit: f32,
    floor: f32,
) {
    let mut block = mem.get(this, blk);
    let def = mem.world_def();
    if mem.def_u32(def, DEF_FLAGS) & FLAG_PAIR_TAG != 0 {
        let tag = mem.u32(def + DEF_PAIR_TAG);
        block[(BLOCK_TAG_1 / 4) as usize] = tag;
        block[(BLOCK_TAG_2 / 4) as usize] = tag;
        block[(BLOCK_WEIGHT / 4) as usize] = 0.0f32.to_bits();
    }
    super::tag_blend::update(mem.mem_mut(), &mut block);
    let d = f32::from_bits(block[(RAY_DISTANCE / 4) as usize]) - f32::from_bits(block[(BLOCK_TOTAL / 4) as usize]);
    let out = ray::limit_ray(d, limit, floor);
    block[(BLOCK_DIFF / 4) as usize] = out.difference.to_bits();
    block[(RAY_VALID / 4) as usize] = u32::from(out.valid);
    if out.reset_limits {
        block[(BLOCK_CLAMP_A / 4) as usize] = 0.0f32.to_bits();
        block[(BLOCK_CLAMP_B / 4) as usize] = 0.0f32.to_bits();
    }
    mem.set(this, blk, block);
}

// The edge functions: each runs one original function in its order. They read the inputs and store the results between
// the host calls, as the asm does; the ports they call are pure. The tests and the binding call these.

/// `Blend4` (0x539180): the carcass edges, `b` moved along the axle `a` by plus (`c`) and minus (`d`) half the tyre's
/// `CarcassWidth`. `c` is stored before `a` and `b` are read again for `d`, as the asm does, so an overlap of `c` with an
/// operand gives the asm's `d`.
pub fn carcass_edges<S: WheelStore>(mem: &mut S, this: u32, a_at: u32, b_at: u32, c_at: u32, d_at: u32) {
    let k = mem.load_carcass_width(this) * 0.5;
    let c = hub::along_axle(Vec4::load(mem, a_at), k, Vec4::load(mem, b_at));
    c.store(mem, c_at);
    let d = hub::along_axle(Vec4::load(mem, a_at), 0.0 - k, Vec4::load(mem, b_at));
    d.store(mem, d_at);
    mem.set(this, slot::carcass_edge_minus, d);
    mem.set(this, slot::carcass_edge_plus, c);
    mem.set(this, slot::carcass_edge_plus_copy, c);
    mem.set(this, slot::carcass_edge_minus_copy, d);
}

/// `Blend4` (0x539180): the carcass edges, `hub` moved along `WORLD_AXLE` by plus and minus half the tyre's
/// `CarcassWidth`, stored directly into the wheel's edge slots without frame temporaries.
pub fn carcass_edges_typed<S: WheelStore>(mem: &mut S, this: u32, hub: Vec4) {
    let axle = mem.get(this, slot::world_axle);
    let k = mem.load_carcass_width(this) * 0.5;
    let c = hub::along_axle(axle, k, hub);
    let d = hub::along_axle(axle, 0.0 - k, hub);
    mem.set(this, slot::carcass_edge_minus, d);
    mem.set(this, slot::carcass_edge_plus, c);
    mem.set(this, slot::carcass_edge_plus_copy, c);
    mem.set(this, slot::carcass_edge_minus_copy, d);
}

/// `Unk9290` (0x539290): the contact normal of the ray blocks `a_at` and `b_at`. `out` is `m * axis`, then `+ world_axle *
/// second` and `+ probe_direction * first`. Each step is stored before the next reads `out`, which may overlap the
/// vectors.
pub fn pick_contact<S: WheelStore>(
    mem: &mut S,
    this: u32,
    a: Slot<[u32; RAY_BLOCK_WORDS]>,
    b: Slot<[u32; RAY_BLOCK_WORDS]>,
    out_at: u32,
) {
    let axis = mem.get(this, slot::frame_axis);
    let mix = contact::mix_contacts(
        axis,
        &contact::RayBlock::from_words(&mem.get(this, a)),
        &contact::RayBlock::from_words(&mem.get(this, b)),
    );
    axis.scale(mix.axis_scale).store(mem, out_at);
    let v = mem.get(this, slot::world_axle).scale(mix.second) + Vec4::load(mem, out_at);
    v.store(mem, out_at);
    let v = mem.get(this, slot::probe_direction).scale(mix.first) + Vec4::load(mem, out_at);
    v.store(mem, out_at);
}

/// `M3A8A0` (0x53a8a0): the car's eight transforms into the CDef's axes. The car is `this+0x44` when that is set and its
/// flags carry bit 3, else 0 (the calls still go to it). Each pair's source is read just before its call, after the calls
/// before it, and its result is stored after the call.
pub fn car_frames<S: WheelStore>(host: &mut impl CarXform, mem: &mut S, this: u32) {
    let obj = mem.load_xform_car(this);
    let car = if obj != 0 && mem.car_flags(obj) & CAR_FLAG_XFORM != 0 { obj } else { 0 };
    for (i, &(guard, src, out)) in XFORM_PAIRS.iter().enumerate() {
        let def = mem.load_def(this);
        let a = (def.wrapping_add(guard) != 0).then(|| mem.def_vec4(def, src));
        let v = transform_call(host, i, car, a);
        mem.store_def_vec4(def, out, v);
    }
}

/// `M3AEF0` (0x53aef0): the walk `MB560` on the world frame (its `c` is the walk output), then `strut_dir * gain + walk`
/// stored to the walk output. `GetB1C` is read only after the walk call, when `|inv_rack| > 0.001` (as the asm does).
pub fn steering_walk<S: WheelStore>(host: &mut impl WalkCalls, mem: &mut S, this: u32) -> Vec4 {
    let car = mem.load_car(this);
    let a = (car.wrapping_add(0x180) != 0).then(|| mem.solid_vec4(car + 0x190));
    let walk = host.pair_walk(mem.u32(FRAME), a, car);
    let (inv_arm, inv_rack) = (mem.get(this, slot::inv_arm), mem.get(this, slot::inv_rack));
    let gain = walk::steer_gain(inv_arm, inv_rack, || mem.car_field(car, car_slot::steer_target_rate));
    let v = walk::steered_walk(mem.get(this, slot::strut_dir), gain, walk);
    mem.set(this, slot::walk_out, v);
    v
}

/// `M3AFB0` (0x53afb0): runs `steering_walk`, then writes the spin's cross product to the caller's `p`.
pub fn spin_cross<S: WheelStore>(host: &mut impl WalkCalls, mem: &mut S, this: u32, p: u32) {
    let cross = spin_cross_typed(host, mem, this);
    cross.store(mem, p);
}

/// `M3AFB0` (0x53afb0) returning the spin cross vector directly.
pub fn spin_cross_typed<S: WheelStore>(host: &mut impl WalkCalls, mem: &mut S, this: u32) -> Vec3 {
    let walk = steering_walk(host, mem, this);
    walk::spin_cross(walk, mem.get(this, slot::axle), mem.get(this, slot::spin_rate))
}

/// `M3AB90` (0x53ab90): the deformed top mount, stored to `+0x570`.
pub fn deform_top_mount<S: WheelStore>(mem: &mut S, this: u32) {
    let v = axes::deformed_top_mount(&mem.load_top_mount_deform(this));
    mem.store_deformed_top_mount(this, v);
}

/// `M3A9E0` (0x53a9e0): the wobbled axle, stored to `+0x5f0`.
pub fn wobble_axle<S: WheelStore>(trig: &mut impl Trig, mem: &mut S, this: u32) {
    let v = axes::wobbled_axle(trig, &mem.load_axle_wobble(this));
    mem.store_wobbled_axle(this, v);
}

/// `M3AC50` (0x53ac50): the torque on the hub. The hub damage and the axle are stored when `torque` is above the CDef's
/// threshold.
pub fn apply_hub_torque<S: WheelStore>(trig: &mut impl Trig, mem: &mut S, this: u32, torque: f32) {
    let update = axes::apply_hub_torque(trig, &mem.load_hub_damage(this, torque));
    mem.store_hub_damage(this, update.as_ref());
}

/// `M3D030` (0x53d030): the car frames, the deformed top mount and the inclined axle, then the strut's two names
/// (`GetName`, each read after its call), `SetDirty`, the rest travel (stored before `M3B900`, which reads it), `M3B900`
/// and `UpdateAndReset`.
pub fn update_strut<S: WheelStore>(
    host: &mut (impl CarXform + StrutCalls),
    trig: &mut impl Trig,
    mem: &mut S,
    this: u32,
) {
    car_frames(host, mem, this);
    let deform = mem.load_top_mount_deform(this);
    mem.store_deformed_top_mount(this, axes::deformed_top_mount(&deform));
    let inclination = mem.load_inclination(this);
    mem.store_inclined_axle(this, &axes::inclined_axle(trig, &inclination));
    let strut = this + STRUT;
    let name = host.strut_name(strut);
    let bump_stop = mem.f32(name + STRUT_INNER_BUMP_POS);
    let name = host.strut_name(strut);
    let droop_stop = mem.f32(name + STRUT_OUTER_BUMP_POS);
    let travel = strut::rest_travel(bump_stop, droop_stop);
    host.mark_dirty(this + STRUT_TWEAK);
    mem.set(this, slot::strut_length, travel);
    host.refresh(this, travel);
    host.update_and_reset(strut);
}

/// `CWheel::E43Vf20` (0x539090, vtable slot 8): clears the wheel's linear (`+0x1c0`) and angular (`+0x190`) velocity,
/// calls the wheel's `Vf40` (`refresh_solid`, 0x53b5b0), then forwards `p` to `CSolid::E43Vf20` (`walk_children`,
/// 0x529200).
pub fn clear_and_forward<S: WheelStore>(host: &mut impl SlotCalls, mem: &mut S, this: u32, p: u32) {
    mem.set_solid_vec4(this + LINEAR_VELOCITY, Vec4::default());
    mem.set_solid_vec4(this + ANGULAR_VELOCITY, Vec4::default());
    host.refresh_solid(this);
    host.walk_children(this, p);
}

/// `CWheel::E43Vf5C` (0x539a90, vtable slot 23): the car's slot 28 (its force) with `this+0x9f0`, then its slot 29 (its
/// scratch) with `this+0xa00`. The asm reads the car again before the second call. Then both vectors are cleared and
/// `+0xa10` is zeroed.
pub fn forward_to_car_and_clear<S: WheelStore>(host: &mut impl CarSlotCalls, mem: &mut S, this: u32) {
    let car = mem.load_xform_car(this);
    host.accumulate_force(car, mem.get(this, slot::car_force));
    let car = mem.load_xform_car(this);
    host.accumulate_scratch(car, mem.get(this, slot::car_scratch));
    mem.set(this, slot::car_force, Vec4::default());
    mem.set(this, slot::car_scratch, Vec4::default());
    mem.set(this, slot::car_scratch_word, 0);
}

/// `CWheel::Unk94d0` (0x5394d0, thiscall on the wheel; stack `block`, `v`, `acc` and two words it does not read; `ret
/// 0x14`): `axis_force::axis_force` of the `velocity` on the edge ray block `block` (its normal and its `+0x5c`
/// scale), into the accumulator at `acc` and `this+0xe40` (name ours). `residue` is the remainder's lane 3, 0.0 where
/// the original leaves its stack word unwritten (`crate::RESIDUE` on the runner). Returns eax, the copy's destination.
pub fn edge_force<S: WheelStore>(
    mem: &mut S,
    this: u32,
    blk: Slot<[u32; RAY_BLOCK_WORDS]>,
    velocity: Vec4,
    acc: u32,
    residue: f32,
) -> u32 {
    let block = mem.get(this, blk);
    let input = AxisForceIn {
        axis: Vec4 {
            x: f32::from_bits(block[(RAY_NORMAL / 4) as usize]),
            y: f32::from_bits(block[(RAY_NORMAL / 4 + 1) as usize]),
            z: f32::from_bits(block[(RAY_NORMAL / 4 + 2) as usize]),
            w: f32::from_bits(block[(RAY_NORMAL / 4 + 3) as usize]),
        },
        scale: f32::from_bits(block[(BLOCK_CLAMP_A / 4) as usize]),
        probe_direction: mem.get(this, slot::probe_direction),
        velocity,
        force: Vec4::load(mem, acc),
        residue,
    };
    let out = axis_force::axis_force(&input);
    out.force.store(mem, acc);
    mem.set(this, slot::edge_across, out.across);
    this + EDGE_ACROSS
}

/// Whether an edge ray block is gated on: its valid word is nonzero and its `+0x5c` scale is not zero (a NaN scale counts
/// as nonzero, as the asm's `ucomiss` pair gives).
fn gated_on<S: WheelStore>(mem: &S, this: u32, blk: Slot<[u32; RAY_BLOCK_WORDS]>) -> bool {
    let block = mem.get(this, blk);
    block[(RAY_VALID / 4) as usize] != 0 && f32::from_bits(block[(BLOCK_CLAMP_A / 4) as usize]) != 0.0
}

/// The edge velocity of `Unk97a0`: the cross of the world axle and the probe direction scaled by the spin rate
/// times 0.2, plus the hub's velocity (lane 3 zero, as [`edge_forces`] notes).
fn edge_velocity<S: WheelStore>(mem: &S, this: u32) -> Vec4 {
    let cross = mem.get(this, slot::world_axle).cross3(mem.get(this, slot::probe_direction));
    let k = mem.get(this, slot::spin_rate) * 0.2;
    let hub = mem.get(this, slot::hub_velocity);
    Vec4 { x: hub.x + k * cross.x, y: hub.y + k * cross.y, z: hub.z + k * cross.z, w: 0.0 }
}

/// `CWheel::Unk97a0` (0x5397a0; returns 1 when an edge block is gated on) (name ours). The vector `v`, the velocity
/// of the edge, is the cross of the world axle and the probe direction, scaled by the spin rate times 0.2, plus the
/// hub's velocity. Each gated-on edge block (the plus edge's first) gets `v` through [`edge_force`], into the
/// accumulator at `acc`. The port sets the cross's lane 3 and `v`'s lane 3 to 0. The asm's four-lane multiply carries
/// the stack's old lane 3 through the cross into `v`, but `edge_force` reads only `v`'s first three lanes, so it has
/// no effect.
pub fn edge_forces<S: WheelStore>(mem: &mut S, this: u32, acc: u32) -> bool {
    let on_plus = gated_on(mem, this, slot::ray_edge_plus);
    let on_minus = gated_on(mem, this, slot::ray_edge_minus);
    if !on_plus && !on_minus {
        return false;
    }
    let v = edge_velocity(mem, this);
    if on_plus {
        edge_force(mem, this, slot::ray_edge_plus, v, acc, 0.0);
    }
    if on_minus {
        edge_force(mem, this, slot::ray_edge_minus, v, acc, 0.0);
    }
    true
}

/// [`edge_forces`] taking and returning `force` directly without staging through a stack slot.
pub fn edge_forces_typed<S: WheelStore>(mem: &mut S, this: u32, mut force: Vec4) -> Vec4 {
    let on_plus = gated_on(mem, this, slot::ray_edge_plus);
    let on_minus = gated_on(mem, this, slot::ray_edge_minus);
    if !on_plus && !on_minus {
        return force;
    }
    let v = edge_velocity(mem, this);
    for (on, blk) in [(on_plus, slot::ray_edge_plus), (on_minus, slot::ray_edge_minus)] {
        if on {
            let block = mem.get(this, blk);
            let input = AxisForceIn {
                axis: Vec4 {
                    x: f32::from_bits(block[(RAY_NORMAL / 4) as usize]),
                    y: f32::from_bits(block[(RAY_NORMAL / 4 + 1) as usize]),
                    z: f32::from_bits(block[(RAY_NORMAL / 4 + 2) as usize]),
                    w: f32::from_bits(block[(RAY_NORMAL / 4 + 3) as usize]),
                },
                scale: f32::from_bits(block[(BLOCK_CLAMP_A / 4) as usize]),
                probe_direction: mem.get(this, slot::probe_direction),
                velocity: v,
                force,
                residue: 0.0,
            };
            let out = axis_force::axis_force(&input);
            force = out.force;
            mem.set(this, slot::edge_across, out.across);
        }
    }
    force
}
