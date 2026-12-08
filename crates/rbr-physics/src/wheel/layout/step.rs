//! `E51Wheel::M3DD30` (0x53dd30), the wheel step: the ground contact, the strut's spring and the slip.

use super::fields::{
    AXLE, BLEND_OPS, CAR, CAR_FORCE, CAR_SCRATCH, DAMAGE, DAMAGE_FACTOR, DAMAGE_STEERING, DAMAGE_TOP_MOUNT_UP, DEF,
    DEF_ANTI_ROLL_BAR_ID, DEF_ANTI_ROLL_BAR_SLOT, DEF_FLAGS, DEF_INVERSE_MASS, DEF_MAX_DEFORM_UP, DEF_PLATFORM_HEIGHT,
    DEF_TOP_MOUNT, DEF_TOP_MOUNT_DAMAGE_MAX_FORCE, DEF_TOP_MOUNT_DAMAGE_THRESHOLD, HUB_POSITION, HUB_VELOCITY,
    LAST_TAG_1, MATRIX_ROW_1, MATRIX_ROW_2, PROBE_DIRECTION, STRUT, STRUT_INNER_BUMP_POS, STRUT_LENGTH,
    STRUT_OUTER_BUMP_POS, STRUT_TWEAK, STRUT_VEL_TWEAK, TYRE_SCRATCH, WHEEL_ANGLE, WHEEL_ANGLE_TWEAK, WHEEL_INDEX,
    WORLD_AXLE, WORLD_DEF, WORLD_HUB,
};
use super::refresh_pose::{DEF_IS_STEERED, NEG_KNUCKLE_Z};
use super::store::WheelStore;
use super::typed::slot;
use crate::car_body::layout as car_layout;
use crate::entities::layout::ROOT_IDENTITY;
use crate::fpu::round_x87;
use crate::math::vec::{clear_vec4, Vec3, Vec4};
use crate::physics_core::layout::SIGNAL_MANAGER;
use crate::rigid_body::layout::{ANGULAR_VELOCITY, LINEAR_VELOCITY};
use crate::spring_damper::{StepInput, StepOutput};
use crate::tyre::layout::{StepArgs, StepOut};

/// The host calls of `wheel_step`, one method per original callee (`car_slot` is the car's vtable slot 12, called with
/// its arguments left on the stack for `pair_walk`, which pops them as the asm does).
///
/// Slice 3a (bisection): the by-address callees take and return values, but the physics side still maintains the
/// whole frame exactly as stage 2 did and the impl mirrors every input value back to the same scratch offset with the
/// same `esp`. The image is therefore word-for-word the stage-2 one; 3b removes the frame writes group by group and
/// 3c the impl mirror writes, each checked against the recordings.
pub trait StepCalls {
    /// `CBase::GetName` (0x52db10) on the strut.
    fn strut_name(&mut self, strut: u32) -> u32;
    /// `CBase::SetDirty` (0x52f450).
    fn set_dirty(&mut self, object: u32);
    /// `E51Wheel::M3B900` (0x53b900), the pose refresh (name ours). The travel goes as the call's argument, as the
    /// original passes it; no frame slot is involved.
    fn refresh(&mut self, this: u32, travel: f32);
    /// `E51Wheel::M3D520` (0x53d520), the ground probe. The impl runs it with the scratch `+0x130`/`+0x140` outs and
    /// the original `esp`, and returns the hit with the point and the normal; the caller stores them back to the
    /// frame (slice 3a mirror).
    fn ground_probe(&mut self, this: u32) -> GroundProbeOut;
    /// The car's vtable slot 12 (`[[car] + 0x30]`): the walker for `pair_walk` (the original leaves its arguments
    /// on the stack for `MB560` to pop; the value version takes none, the impl keeps the fallback).
    fn car_slot(&mut self, car: u32) -> u32;
    /// `E43PairWalk::MB560` (0x51b560): `a` carried from `walker`'s frame to `b`'s, returned (the original writes it
    /// to `c`).
    fn pair_walk(&mut self, walker: u32, a: Vec4, b: u32) -> Vec4;
    /// `CCar::Xform6950` (0x4e6950, world compose). The impl runs it with the hub at `this + HUB_POSITION` and the
    /// scratch `+0x80` out, and returns the composed hub; the caller stores it back to the frame (slice 3a mirror).
    fn world_compose(&mut self, car: u32, this: u32) -> Vec4;
    /// `CCar::Xform68E0` (0x4e68e0, to world). The impl runs it with the knuckle at `this + NEG_KNUCKLE_Z` and the
    /// scratch `+0x1C0` out, and returns the transformed knuckle; the caller stores it back (slice 3a mirror).
    fn to_world(&mut self, car: u32, this: u32) -> Vec4;
    /// `CCar::Fwd6DB0` (0x4e6600, through the thunk to `CDrive::M6DB0`): the spin rate of the car's wheel `wheel`; its st0
    /// result.
    fn spin_rate(&mut self, car: u32, wheel: u32) -> f32;
    /// `CCar::Fwd6DD0` (0x4e6610, `CDrive::M6DD0`): the drive's value for the wheel that, times -0.7, scales the axle into
    /// the moment (named by use); its st0 result.
    fn axle_term(&mut self, car: u32, wheel: u32) -> f32;
    /// `CCar::Fwd43C0` (0x4e6620, `CDrive::SetTwo`): the two values the tyre step left for the wheel `wheel` (named by
    /// use).
    fn set_drive_pair(&mut self, car: u32, wheel: u32, a: f32, b: f32);
    /// `CCar::GetA48` (0x4e6730, `CarStore::roll_bar_force`): the anti-roll bar's force on the cell `(id, slot)`; its st0
    /// result.
    fn roll_bar_force(&mut self, car: u32, id: u32, slot: u32) -> f32;
    /// `CCar::AddADC` (0x4e6660, `car_body::layout::add_steer_torque_sum`): adds `v` to the steered wheels' torque sum.
    fn add_steer_torque(&mut self, car: u32, v: f32);
    /// Ours, read-only research tooling (`rbr-standalone --steer-breakdown`): the steered wheel's add `read` describes,
    /// at its `AddADC`. Nothing by default; `read` reads the store and the frame, never writes them.
    fn steer_torque(&mut self, _read: &dyn Fn() -> SteerTorque) {}
    /// `CCar::SetA1C` (0x4e66a0, `car_body::layout::set_roll_bar_cell`): the anti-roll bar's cell `(id, slot)` takes `v`.
    fn set_roll_bar_cell(&mut self, car: u32, id: u32, slot: u32, v: f32);
    /// `CE36SubBlock::Init` (0x4f3e80): zeroes the three words at the scratch `+0x280` (the tyre-particle tags block).
    /// The impl keeps the scratch frame (decision 3's mechanism) for the zero.
    fn init_sub_block(&mut self);
    /// `CSolid::Step76` (0x529c80, `rigid_body::solid_rows::point_velocity`) on the body `body`: the velocity of the
    /// point. The impl runs it with the point at the scratch `+0x130` and the out at `+0x1D0`, and returns the three
    /// lanes; the caller stores them back to the frame (slice 3a mirror).
    fn point_velocity(&mut self, body: u32, point: Vec4) -> Vec3;
    /// `CSpringDamper::Step` (0x52e090) on the strut: its three outputs for `input`.
    fn spring_step(&mut self, strut: u32, input: StepInput) -> StepOutput;
    /// `CTyre::CScratch::SetStateField` (0x532470, `tyre::state::set_active`).
    fn set_tyre_active(&mut self, scratch: u32, v: u32);
    /// `CTyre::CScratch::SetState48` (0x533490, `tyre::state::set_penetration_depth`).
    fn set_penetration_depth(&mut self, scratch: u32, v: f32);
    /// `CTyre::CScratch::RelaxCount` (0x5358c0).
    fn relax_count(&mut self, scratch: u32, x: f32);
    /// `CTyre::CScratch::Step` (0x5360c0) on the scratch with `args`, returning its outputs.
    fn tyre_step(&mut self, scratch: u32, args: StepArgs) -> StepOut;
    /// `CWheel::Blend4` (0x539180, [`carcass_edges`](super::carcass_edges)). The impl runs it with the axle at
    /// `this + WORLD_AXLE`, the hub mirrored to the scratch `+0x80`, and the plus/minus outs at `+0x190`/`+0x170`.
    fn carcass_edges(&mut self, this: u32, hub: Vec4);
    /// `CWheel::Unk97a0` (0x5397a0, [`edge_forces`](super::edge_forces)). The impl runs it with the force, torque and
    /// reaction mirrored to the scratch `+0x1B0`/`+0x1A0`/`+0x20`, and returns the gated force; the caller stores it
    /// back to the frame (slice 3a mirror).
    fn edge_forces(&mut self, this: u32, force: Vec4, torque: Vec4, reaction: f32) -> Vec4;
    /// `E51Wheel::M3AB90` (0x53ab90, [`deform_top_mount`](super::deform_top_mount)).
    fn deform_top_mount(&mut self, this: u32);
    /// `E51Wheel::M3AC50` (0x53ac50, [`apply_hub_torque`](super::apply_hub_torque)): the torque on the hub, as the
    /// call's argument, as the original passes it.
    fn apply_hub_torque(&mut self, this: u32, torque: f32);
    /// `E51Wheel::M3AFB0` (0x53afb0, [`spin_cross`](super::spin_cross)). The impl runs it with the out at the scratch
    /// `+0xF0` and returns the three lanes; the caller stores them back to the frame (slice 3a mirror).
    fn spin_cross(&mut self, this: u32) -> Vec3;
    /// `E51MultiTire::Emit` (0x53d0d0) of the tyre-particle signal `multi_tire`, reading the sig block at the scratch
    /// `+0x1E0`. `normal` is the contact normal for the scratch `+0x220` copy, and the tags block and wheel index
    /// come from the wheel words; the impl writes all three, exactly as stage 2 did (slice 3a mirror moved inside).
    fn emit_tyre_particles(&mut self, this: u32, normal: Vec4, multi_tire: u32);
}

/// The margins of the travel clamp below the bump stop and above the droop stop (0.05, 0.02 m), the bound of the strut's
/// velocity (100 m/s), the wrap of the wheel's angle (20π) and the factor of the drive's axle term (-0.7).
const TRAVEL_LOW_MARGIN: f32 = 0.05;
const TRAVEL_HIGH_MARGIN: f32 = 0.02;
const MAX_STRUT_VEL: f32 = 100.0;
const ANGLE_WRAP: f32 = 62.831856;
const AXLE_TERM_SCALE: f32 = -0.7;

/// The multi-tire emitter's offset in the signal manager (`SIGNAL_MANAGER`); the car calls take `[ROOT_IDENTITY]`.
const STEP_TIRES_EMIT: u32 = 0x4518;
/// The world's flags (`WORLD+0x24`, then `+0x160cc`): the ground probe's bit, and the damage bit.
const FLAG_PROBE: u32 = 0x10000;
const FLAG_DAMAGE: u32 = 0x80000;
/// The car's linear velocity tweak (`+0x1b0`, its value at `LINEAR_VELOCITY`): the asm's null test is on its address.
const CAR_LINEAR_VELOCITY_TWEAK: u32 = 0x1B0;

/// The ground probe's out: the hit (1 when it found a contact) with the contact point and the normal the original
/// wrote at `+0x130` and `+0x140`.
pub struct GroundProbeOut {
    pub hit: u32,
    pub point: Vec4,
    pub normal: Vec4,
}

/// `E51Wheel::M3DD30` (0x53dd30, thiscall, `dt` on the stack): the slot-96 step. `frame` is the body's `esp`: the asm's
/// `[esp+k]` is `frame+k`, and the host calls get the frame's addresses, so the lanes the asm never writes keep the
/// original's stack contents. `slip` is the tyre load thresholds and slope of the step's steering damage: NGP's per-car
/// `10172f58`, `10172f5c` and `10172f60` (`0x53ea21`, `0x53ea2d`, `0x53ea45`). The x87 steps run at 53 bits, and the
/// host calls go where NGP's patched calls go (the host's concern).
pub fn wheel_step<S: WheelStore>(
    mem: &mut S,
    calls: &mut impl StepCalls,
    this: u32,
    dt: f32,
    frame: u32,
    slip: [f32; 3],
) {
    let f = frame;
    let def = mem.u32(this + DEF);
    let car = mem.u32(this + CAR);

    // The travel: the strut's two stops bound it between their limits (the travel at +0x5bc).
    // Vector helpers are pure locals (`crate::math::vec`): `clear` zeroes four lanes.
    let mut hub_force = Vec4::default();
    let mut hub_torque = Vec4::default();
    // Slice B1: the head slots that only feed value calls are locals (`reaction`, `sticking`, `damage_t`); the dead
    // `+0xBC` def word and the unread `+0x1C` travel word go with no replacement.
    let strut = this + STRUT;
    let name = calls.strut_name(strut);
    let low = mem.f32(name + STRUT_INNER_BUMP_POS) - TRAVEL_LOW_MARGIN;
    let name = calls.strut_name(strut);
    let travel_old = mem.f32(this + STRUT_LENGTH);
    let high = mem.f32(name + STRUT_OUTER_BUMP_POS) + TRAVEL_HIGH_MARGIN;
    let travel = if low <= travel_old {
        if travel_old > high {
            high
        } else {
            travel_old
        }
    } else {
        low
    };
    calls.set_dirty(this + STRUT_TWEAK);
    mem.set_f32(this + STRUT_LENGTH, travel);
    calls.refresh(this, mem.f32(this + STRUT_LENGTH));

    // Two rows of the wheel's matrix as locals. Lane 3 takes the frame's old `+0x6c` (RESIDUE, always 0), as the asm
    // leaves that stack word.
    let row2_copy = Vec4 {
        x: mem.solid_f32(this + MATRIX_ROW_2),
        y: mem.solid_f32(this + MATRIX_ROW_2 + 4),
        z: mem.solid_f32(this + MATRIX_ROW_2 + 8),
        w: f32::from_bits(mem.u32(f + 0x6C)),
    };
    let row1_copy = Vec4 {
        x: mem.solid_f32(this + MATRIX_ROW_1),
        y: mem.solid_f32(this + MATRIX_ROW_1 + 4),
        z: mem.solid_f32(this + MATRIX_ROW_1 + 8),
        w: f32::from_bits(mem.u32(f + 0x6C)),
    };
    let world_hub = calls.world_compose(car, this);
    let g = mem.u32(ROOT_IDENTITY);
    let row2_walk = car_walk(calls, car, row2_copy, g);
    // `scale` takes four lanes.
    row2_walk.scale(-1.0).store(mem, this + PROBE_DIRECTION);
    mem.set_solid_vec4(this + WORLD_AXLE, car_walk(calls, car, mem.solid_vec4(this + AXLE), g));
    calls.carcass_edges(this, world_hub);
    world_hub.store(mem, this + WORLD_HUB);
    let wheel_index = mem.u32(this + WHEEL_INDEX);
    let spin = calls.spin_rate(car, wheel_index);
    mem.set(this, slot::spin_rate, spin);

    // The ground probe, when the world's flag is set and it finds a contact.
    let world = mem.u32(car_layout::WORLD);
    let probe_flags = mem.u32(world + WORLD_DEF);
    let (reaction, sticking, damage_t, knuckle_dot, knuckle_world);
    let (ground, contact_point, contact_normal) = if mem.u32(probe_flags + DEF_FLAGS) & FLAG_PROBE != 0 {
        let probe = calls.ground_probe(this);
        (probe.hit, probe.point, probe.normal)
    } else {
        (0, Vec4::default(), Vec4::default())
    };
    if ground != 0 {
        (reaction, sticking, damage_t, knuckle_dot, knuckle_world) = ground_contact(
            mem,
            calls,
            this,
            dt,
            f,
            car,
            row1_copy,
            contact_point,
            contact_normal,
            &mut hub_force,
            &mut hub_torque,
        );
    } else {
        // Off the ground the contact vectors stay zero; the steer hook reads them but never runs in production.
        (reaction, sticking, damage_t, knuckle_dot, knuckle_world) = (0.0, 0.0, 0.0, 0.0, Vec4::default());
        mem.set(this, slot::on_ground, 0);
        mem.set_f32(f + 0x34, 0.0);
        clear_vec4().store(mem, f + 0xD0);
        clear_vec4().store(mem, f + 0x90);
        calls.set_penetration_depth(this + TYRE_SCRATCH, 0.0);
        calls.set_tyre_active(this + TYRE_SCRATCH, 0);
    }
    spring_and_slip(
        mem,
        calls,
        this,
        dt,
        car,
        def,
        slip,
        reaction,
        sticking,
        damage_t,
        knuckle_dot,
        &mut hub_force,
        &mut hub_torque,
        knuckle_world,
        contact_normal,
    );
}

/// The car's vtable slot 12, then `pair_walk` on its result with the same three (the asm leaves them on the stack
/// for `MB560` to pop). The value version loads `a` before the call and returns the walk; `b` is the other entity.
/// The caller stores the walk where stage 2's `c` went.
fn car_walk(calls: &mut impl StepCalls, car: u32, a: Vec4, b: u32) -> Vec4 {
    let walker = calls.car_slot(car);
    calls.pair_walk(walker, a, b)
}

/// The branch of `wheel_step` with a ground contact (`M3D520` returned 1): the contact's frame and its force. Returns
/// the tyre's reaction and sticking load with the damage dot `t` and the knuckle dot `x3` (the old `+0x20`, `+0x2C`,
/// `+0x7C` and `+0x34` words). The hub force/torque accumulators arrive by `&mut` (zeroed by the caller).
#[allow(clippy::too_many_arguments)]
fn ground_contact<S: WheelStore>(
    mem: &mut S,
    calls: &mut impl StepCalls,
    this: u32,
    dt: f32,
    f: u32,
    car: u32,
    row1_copy: Vec4,
    contact_point: Vec4,
    contact_normal: Vec4,
    hub_force: &mut Vec4,
    hub_torque: &mut Vec4,
) -> (f32, f32, f32, f32, Vec4) {
    mem.set(this, slot::on_ground, 1);
    let knuckle_world = calls.to_world(car, this);
    let g = mem.u32(ROOT_IDENTITY);
    let hub_walk = car_walk(calls, car, mem.solid_vec4(this + HUB_POSITION), g);
    // `cross` writes three lanes and leaves the fourth of its destination as it was.
    let cross = {
        let a = Vec3 {
            x: mem.solid_f32(car + ANGULAR_VELOCITY),
            y: mem.solid_f32(car + ANGULAR_VELOCITY + 4),
            z: mem.solid_f32(car + ANGULAR_VELOCITY + 8),
        };
        a.cross3(Vec3 { x: hub_walk.x, y: hub_walk.y, z: hub_walk.z })
    };
    // The car's linear velocity, unless the car is the null object (`car == -0x1b0`).
    let pf = if car.wrapping_add(CAR_LINEAR_VELOCITY_TWEAK) == 0 { 0 } else { car + LINEAR_VELOCITY };
    let hub_lin =
        Vec3 { x: mem.solid_f32(pf) + cross.x, y: mem.solid_f32(pf + 4) + cross.y, z: mem.solid_f32(pf + 8) + cross.z };
    let s = mem.get(this, slot::strut_velocity);
    let hub_vel = Vec4 {
        x: knuckle_world.x * s + hub_lin.x,
        y: knuckle_world.y * s + hub_lin.y,
        z: knuckle_world.z * s + hub_lin.z,
        // The old `+0xec` lane: a stale cross residue. Its only readers are the second loop's own w lane and the
        // `HUB_VELOCITY` store's w lane below, and that word is never read and sits outside the compared trace.
        w: 0.0,
    };
    hub_vel.store(mem, this + HUB_VELOCITY);
    clear_vec4().store(mem, f + 0x1B0);
    clear_vec4().store(mem, f + 0x1A0);
    calls.init_sub_block();
    clear_vec4().store(mem, f + 0x230);
    clear_vec4().store(mem, f + 0x1F0);
    clear_vec4().store(mem, f + 0x200);

    // Slice B5a: the tyre dressing (the `+0x210` copy of the world hub and the `+0x260` zeroes) goes with no
    // replacement; the release checks decide whether the tyre callee reads the caller's frame. The relative
    // velocity becomes a local with a zeroed w lane.
    let rel_vel;
    let ground_body = mem.get(this, slot::ground_body);
    if ground_body != 0 {
        let ground_vel = calls.point_velocity(ground_body, contact_point);
        rel_vel = Vec4 {
            x: hub_vel.x - ground_vel.x,
            y: hub_vel.y - ground_vel.y,
            z: hub_vel.z - ground_vel.z,
            // The old `+0x18c` lane: stale stack residue in stage 2 (the rel loop wrote three lanes). Its only
            // reader is the tyre call below.
            w: 0.0,
        };
    } else {
        rel_vel = Vec4::load(mem, this + HUB_VELOCITY);
    }

    let args = StepArgs {
        spin: mem.get(this, slot::spin_rate),
        dt,
        hub_height: mem.get(this, slot::speed_scale),
        slip_area_scale: mem.get(this, slot::sweep_residue),
        material: crate::tyre::layout::load_material(mem.mem(), this + BLEND_OPS),
        debug_words: [mem.u32(this + LAST_TAG_1), mem.u32(this + LAST_TAG_1 + 4), mem.u32(this + LAST_TAG_1 + 8)],
        copy_debug_words: crate::tyre::layout::load_step_flag(mem.mem()),
        normal: contact_normal,
        axle: Vec4::load(mem, this + WORLD_AXLE),
        velocity: rel_vel,
        contact_point,
        torque_in: Vec4::load(mem, f + 0x1A0),
    };
    let out = calls.tyre_step(this + TYRE_SCRATCH, args);
    let reaction = out.reaction_torque;
    let mut sticking = 0.0;
    if let Some(load) = out.sticking_load {
        sticking = load;
    }
    if let Some(block) = &out.block {
        crate::tyre::layout::store_output_block(mem.mem_mut(), f + 0x1E0, block);
    }
    let gated = calls.edge_forces(this, Vec4::load(mem, f + 0x1B0), Vec4::load(mem, f + 0x1A0), reaction);
    // Slice B5b: the emit dressing (the `+0x220` normal copy, the wheel index and the tags block) moves into the impl,
    // written from the passed normal and the wheel words; the frame readers are the emit callee only.
    calls.emit_tyre_particles(this, contact_normal, mem.u32(SIGNAL_MANAGER) + STEP_TIRES_EMIT);

    let r5 = calls.car_slot(car);
    let force_walk = calls.pair_walk(mem.u32(ROOT_IDENTITY), gated, r5);
    let r4 = calls.car_slot(car);
    // Slice 3d-a: the torque walk tries the pre-edge tyre torque. If the release checks pass, the edge callee
    // leaves its torque input alone and the frame word is redundant.
    let torque_walk = calls.pair_walk(mem.u32(ROOT_IDENTITY), out.torque, r4);

    let t = torque_walk.z * row1_copy.z + torque_walk.y * row1_copy.y + torque_walk.x * row1_copy.x;
    let knuckle = this + NEG_KNUCKLE_Z;
    let x1 = mem.f32(knuckle + 8) * force_walk.z;
    let x2 = mem.f32(knuckle + 4) * force_walk.y + x1;
    let x3 = x2 + force_walk.x * mem.f32(knuckle);
    mem.set_f32(f + 0x34, x3);
    let neg = 0.0 - x3;
    let knuckle_step = Vec4 {
        x: mem.f32(knuckle) * neg + force_walk.x,
        y: mem.f32(knuckle + 4) * neg + force_walk.y,
        z: mem.f32(knuckle + 8) * neg + force_walk.z,
        w: mem.f32(knuckle + 12) * neg + force_walk.w,
    };
    hub_force.x = knuckle_step.x + hub_force.x;
    hub_force.y = knuckle_step.y + hub_force.y;
    hub_force.z = knuckle_step.z + hub_force.z;
    hub_torque.x = hub_torque.x + torque_walk.x;
    hub_torque.y = hub_torque.y + torque_walk.y;
    hub_torque.z = hub_torque.z + torque_walk.z;
    calls.set_penetration_depth(this + TYRE_SCRATCH, mem.get(this, slot::speed_scale));
    (reaction, sticking, t, x3, knuckle_world)
}

/// The common tail of `wheel_step`: the strut's spring, the force and its slip, the car's side forces, the damage, and
/// the relaxation. The hub force/torque accumulators arrive by `&mut`.
#[allow(clippy::too_many_arguments)]
fn spring_and_slip<S: WheelStore>(
    mem: &mut S,
    calls: &mut impl StepCalls,
    this: u32,
    dt: f32,
    car: u32,
    def: u32,
    slip: [f32; 3],
    reaction: f32,
    sticking: f32,
    damage_t: f32,
    knuckle_dot: f32,
    hub_force: &mut Vec4,
    hub_torque: &mut Vec4,
    knuckle_world: Vec4,
    contact_normal: Vec4,
) {
    let round24 = round_x87;
    let [slip_lo, slip_hi, slip_k] = slip;
    let y = mem.def_f32(def, DEF_PLATFORM_HEIGHT) + mem.f32(this + STRUT_LENGTH);
    let input = StepInput {
        travel: mem.f32(this + STRUT_LENGTH),
        coordinate: y,
        velocity: mem.get(this, slot::strut_velocity),
    };
    let out = calls.spring_step(this + STRUT, input);
    let spring_stop = out.spring_stop_force;
    let breakpoint_offset = out.breakpoint_offset;
    let damping_coefficient = out.damping_coefficient;

    let roll_bar =
        calls.roll_bar_force(car, mem.def_u32(def, DEF_ANTI_ROLL_BAR_ID), mem.def_u32(def, DEF_ANTI_ROLL_BAR_SLOT));
    // Slice B6a: the spring value flow is locals; `knuckle_dot` is the old `+0x34` word (the knuckle dot on the
    // ground, 0.0 otherwise).
    let t = roll_bar + spring_stop + breakpoint_offset + knuckle_dot;
    let m = mem.def_f32(def, DEF_INVERSE_MASS);
    let num = t * m * dt + mem.get(this, slot::strut_velocity);
    let den = m * damping_coefficient * dt + 1.0;
    let vel = num / den;
    let vel = if -MAX_STRUT_VEL > vel {
        -MAX_STRUT_VEL
    } else if vel > MAX_STRUT_VEL {
        MAX_STRUT_VEL
    } else {
        vel
    };
    let old_vel = mem.get(this, slot::strut_velocity);
    let travel = vel * dt + mem.f32(this + STRUT_LENGTH);
    calls.set_dirty(this + STRUT_TWEAK);
    mem.set_f32(this + STRUT_LENGTH, travel);
    calls.set_dirty(this + STRUT_VEL_TWEAK);

    let q = (vel - old_vel) / dt / m;
    mem.set(this, slot::strut_velocity, vel);
    let s = knuckle_dot - q;
    let knuckle = this + NEG_KNUCKLE_Z;
    hub_force.x = mem.f32(knuckle) * s + hub_force.x;
    hub_force.y = mem.f32(knuckle + 4) * s + hub_force.y;
    hub_force.z = mem.f32(knuckle + 8) * s + hub_force.z;
    hub_force.w = mem.f32(knuckle + 12) * s + hub_force.w;
    let p = vel * damping_coefficient;
    mem.set(this, slot::roll_bar_force, roll_bar);
    mem.set(this, slot::spring_force, spring_stop);
    mem.set(this, slot::strut_force, s);
    let damper_sum = p + spring_stop + breakpoint_offset;
    mem.set(this, slot::damper_force, p + breakpoint_offset);

    let arm = Vec3 {
        x: mem.solid_f32(this + HUB_POSITION) - mem.def_f32(def, DEF_TOP_MOUNT),
        y: mem.solid_f32(this + HUB_POSITION + 4) - mem.def_f32(def, DEF_TOP_MOUNT + 4),
        z: mem.solid_f32(this + HUB_POSITION + 8) - mem.def_f32(def, DEF_TOP_MOUNT + 8),
    };
    let cross1 = arm.cross3(Vec3 { x: hub_force.x, y: hub_force.y, z: hub_force.z });
    // The add loop overwrote the cross slot (`+0xc0`), not the torque accumulator: the sum lives in its own local
    // and `hub_torque` keeps the pre-cross torque for the later adds.
    let cross1t = Vec3 { x: cross1.x + hub_torque.x, y: cross1.y + hub_torque.y, z: cross1.z + hub_torque.z };
    if mem.def_u32(def, DEF_IS_STEERED) != 0 {
        let dir = mem.get(this, slot::strut_dir);
        let v = dir.z * cross1t.z + dir.y * cross1t.y + dir.x * cross1t.x;
        let v = v * mem.get(this, slot::inv_arm) * mem.get(this, slot::inv_rack);
        calls.add_steer_torque(car, v);
        calls.steer_torque(&|| {
            let frame3 = |at: u32| mem.f32s::<3>(at);
            SteerTorque {
                wheel: mem.u32(this + WHEEL_INDEX),
                on_ground: mem.get(this, slot::on_ground) != 0,
                force: [hub_force.x, hub_force.y, hub_force.z],
                torque: [hub_torque.x, hub_torque.y, hub_torque.z],
                arm: [arm.x, arm.y, arm.z],
                strut_dir: [dir.x, dir.y, dir.z],
                axle: [frame3(this + AXLE), frame3(this + WORLD_AXLE)],
                travel: [frame3(this + NEG_KNUCKLE_Z), [knuckle_world.x, knuckle_world.y, knuckle_world.z]],
                normal: [contact_normal.x, contact_normal.y, contact_normal.z],
                gain: mem.get(this, slot::inv_arm) * mem.get(this, slot::inv_rack),
                added: v,
            }
        });
    }
    let cross2 = Vec3 {
        x: mem.solid_f32(this + HUB_POSITION),
        y: mem.solid_f32(this + HUB_POSITION + 4),
        z: mem.solid_f32(this + HUB_POSITION + 8),
    }
    .cross3(Vec3 { x: hub_force.x, y: hub_force.y, z: hub_force.z });
    hub_torque.x = cross2.x + hub_torque.x;
    hub_torque.y = cross2.y + hub_torque.y;
    hub_torque.z = cross2.z + hub_torque.z;
    let axle_term = calls.axle_term(car, mem.u32(this + WHEEL_INDEX));
    let axle_scale = round24(axle_term as f64 * AXLE_TERM_SCALE as f64) as f32;
    let axle = this + AXLE;
    hub_torque.x = mem.f32(axle) * axle_scale + hub_torque.x;
    hub_torque.y = mem.f32(axle + 4) * axle_scale + hub_torque.y;
    hub_torque.z = mem.f32(axle + 8) * axle_scale + hub_torque.z;
    hub_torque.w = mem.f32(axle + 12) * axle_scale + hub_torque.w;
    let spin = calls.spin_cross(this);
    let v = hub_force.x + mem.f32(this + CAR_FORCE);
    let d0 = hub_torque.x - spin.x;
    let d1 = hub_torque.y - spin.y;
    let d2 = hub_torque.z - spin.z;
    mem.set_f32(this + CAR_FORCE, v);
    let v = hub_force.y + mem.f32(this + CAR_FORCE + 4);
    mem.set_f32(this + CAR_FORCE + 4, v);
    let v = hub_force.z + mem.f32(this + CAR_FORCE + 8);
    mem.set_f32(this + CAR_FORCE + 8, v);
    hub_torque.x = d0;
    mem.set_f32(this + CAR_SCRATCH, d0 + mem.f32(this + CAR_SCRATCH));
    hub_torque.y = d1;
    mem.set_f32(this + CAR_SCRATCH + 4, d1 + mem.f32(this + CAR_SCRATCH + 4));
    hub_torque.z = d2;
    mem.set_f32(this + CAR_SCRATCH + 8, d2 + mem.f32(this + CAR_SCRATCH + 8));

    let damage = mem.u32(this + DAMAGE);
    let world = mem.u32(car_layout::WORLD);
    let damage_on = mem.u32(mem.u32(world + WORLD_DEF) + DEF_FLAGS) & FLAG_DAMAGE != 0;
    if damage_on {
        let v = mem.f32(damage + DAMAGE_FACTOR) * damper_sum;
        if v > mem.def_f32(def, DEF_TOP_MOUNT_DAMAGE_THRESHOLD) {
            let w = (v - mem.def_f32(def, DEF_TOP_MOUNT_DAMAGE_THRESHOLD))
                / (mem.def_f32(def, DEF_TOP_MOUNT_DAMAGE_MAX_FORCE) - mem.def_f32(def, DEF_TOP_MOUNT_DAMAGE_THRESHOLD));
            let sq = w * w + mem.f32(damage + DAMAGE_TOP_MOUNT_UP);
            mem.set_f32(damage + DAMAGE_TOP_MOUNT_UP, sq);
            if mem.f32(damage + DAMAGE_TOP_MOUNT_UP) > 1.0 {
                mem.set_f32(damage + DAMAGE_TOP_MOUNT_UP, 1.0);
            }
            calls.deform_top_mount(this);
            mem.set(this, slot::damage_changed, 1);
        }
        let v = mem.f32(damage + DAMAGE_FACTOR) * damage_t;
        calls.apply_hub_torque(this, v);
        let axle = this + AXLE;
        let s = mem.f32(axle + 8) * hub_force.z + mem.f32(axle + 4) * hub_force.y;
        let s = s + hub_force.x * mem.f32(axle);
        let x = 0.0 - s * mem.f32(damage + DAMAGE_FACTOR);
        if x > slip_lo {
            if x > slip_hi {
                mem.set_f32(damage + DAMAGE_STEERING, 1.0);
            } else {
                let v = (x - slip_lo) * slip_k;
                if v > mem.f32(damage + DAMAGE_STEERING) {
                    mem.set_f32(damage + DAMAGE_STEERING, v);
                }
            }
            mem.set(this, slot::damage_changed, 1);
        }
    }
    calls.set_drive_pair(car, mem.u32(this + WHEEL_INDEX), reaction, sticking);

    let v = mem.f32(this + STRUT_LENGTH) - mem.f32(damage + DAMAGE_TOP_MOUNT_UP) * mem.def_f32(def, DEF_MAX_DEFORM_UP);
    calls.set_roll_bar_cell(car, mem.def_u32(def, DEF_ANTI_ROLL_BAR_ID), mem.def_u32(def, DEF_ANTI_ROLL_BAR_SLOT), v);
    let spin = calls.spin_rate(car, mem.u32(this + WHEEL_INDEX));
    mem.set_f32(this + WHEEL_ANGLE, round24(spin as f64 * dt as f64) as f32 + mem.f32(this + WHEEL_ANGLE));
    calls.set_dirty(this + WHEEL_ANGLE_TWEAK);
    let x = mem.f32(this + WHEEL_ANGLE);
    let wrapped = if x > ANGLE_WRAP {
        Some(x - ANGLE_WRAP)
    } else if ANGLE_WRAP > x {
        Some(x + ANGLE_WRAP)
    } else {
        None
    };
    if let Some(v) = wrapped {
        calls.set_dirty(this + WHEEL_ANGLE_TWEAK);
        mem.set_f32(this + WHEEL_ANGLE, v);
    }
    calls.relax_count(this + TYRE_SCRATCH, dt);
    let spin = calls.spin_rate(car, mem.u32(this + WHEEL_INDEX));
    mem.set(this, slot::end_spin_rate, spin);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_are_the_originals() {
        // The float words at 0x72dd78, 0x72fcb4, 0x72bf10, 0x740bd4 and 0x72f43c.
        assert_eq!(TRAVEL_LOW_MARGIN.to_bits(), 0x3D4C_CCCD);
        assert_eq!(TRAVEL_HIGH_MARGIN.to_bits(), 0x3CA3_D70A);
        assert_eq!(MAX_STRUT_VEL.to_bits(), 0x42C8_0000);
        assert_eq!((-MAX_STRUT_VEL).to_bits(), 0xC2C8_0000);
        assert_eq!(ANGLE_WRAP.to_bits(), 0x427B_53D2);
        assert_eq!(AXLE_TERM_SCALE.to_bits(), 0xBF33_3333);
    }
}

/// What `wheel_step` adds to the car's steering torque sum for one steered wheel, read from the step's frame and the
/// wheel at its `AddADC` (ours, read-only: `rbr-standalone --steer-breakdown`). The vectors are in the car's frame
/// unless said. `added` is `strut_dir . (arm x force + torque) * gain`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteerTorque {
    pub wheel: u32,
    pub on_ground: bool,
    /// The force on the hub: the tyre's across the strut's travel and the strut's along it.
    pub force: [f32; 3],
    /// The tyre's torque.
    pub torque: [f32; 3],
    /// The hub from the strut's top mount.
    pub arm: [f32; 3],
    /// The steering axis.
    pub strut_dir: [f32; 3],
    /// The axle and the strut's travel direction, each in the car's frame and in the world (the world's travel
    /// direction and the normal are the contact's: stale off the ground).
    pub axle: [[f32; 3]; 2],
    pub travel: [[f32; 3]; 2],
    /// The surface normal, in the world.
    pub normal: [f32; 3],
    /// `inv_arm * inv_rack`.
    pub gain: f32,
    pub added: f32,
}
