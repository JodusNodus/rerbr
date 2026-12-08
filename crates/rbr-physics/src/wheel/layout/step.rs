//! `E51Wheel::M3DD30` (0x53dd30), the wheel step: the ground contact, the strut's spring and the slip.

use super::fields::{
    AXLE, BLEND_OPS, CAR, CAR_FORCE, CAR_SCRATCH, DAMAGE, DAMAGE_FACTOR, DAMAGE_STEERING, DAMAGE_TOP_MOUNT_UP, DEF,
    DEF_ANTI_ROLL_BAR_ID, DEF_ANTI_ROLL_BAR_SLOT, DEF_FLAGS, DEF_INVERSE_MASS, DEF_MAX_DEFORM_UP, DEF_PLATFORM_HEIGHT,
    DEF_TOP_MOUNT, DEF_TOP_MOUNT_DAMAGE_MAX_FORCE, DEF_TOP_MOUNT_DAMAGE_THRESHOLD, HUB_POSITION, HUB_VELOCITY,
    LAST_TAG_1, LAST_TAG_2, LAST_WEIGHT, MATRIX_ROW_1, MATRIX_ROW_2, PROBE_DIRECTION, STRUT, STRUT_INNER_BUMP_POS,
    STRUT_LENGTH, STRUT_OUTER_BUMP_POS, STRUT_TWEAK, STRUT_VEL_TWEAK, TYRE_SCRATCH, WHEEL_ANGLE, WHEEL_ANGLE_TWEAK,
    WHEEL_INDEX, WORLD_AXLE, WORLD_DEF, WORLD_HUB,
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
    /// `+0x1E0` (the block the tyre step left, with the wheel index first). The physics side maintains the sig, the
    /// normal copy at `+0x220` and the tags at `+0x280` exactly as stage 2 did (slice 3a mirror).
    fn emit_tyre_particles(&mut self, multi_tire: u32);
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
    clear_vec4().store(mem, f + 0x50);
    clear_vec4().store(mem, f + 0x40);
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

    // Two rows of the wheel's matrix, each loaded into the frame and copied to a frame slot. Lane 3 of each copy takes
    // the frame's old `+0x6c`, as the asm leaves it.
    mem.set_u32(f + 0x60, mem.solid_u32(this + MATRIX_ROW_2));
    mem.set_u32(f + 0x64, mem.solid_u32(this + MATRIX_ROW_2 + 4));
    mem.set_u32(f + 0x68, mem.solid_u32(this + MATRIX_ROW_2 + 8));
    mem.set_u32(f + 0xA0, mem.u32(f + 0x60));
    mem.set_u32(f + 0xA4, mem.u32(f + 0x64));
    mem.set_u32(f + 0xA8, mem.u32(f + 0x68));
    mem.set_u32(f + 0xAC, mem.u32(f + 0x6C));
    // `copy` takes four lanes.
    Vec4::load(mem, f + 0xA0).store(mem, f + 0x160);
    mem.set_u32(f + 0x60, mem.solid_u32(this + MATRIX_ROW_1));
    mem.set_u32(f + 0x64, mem.solid_u32(this + MATRIX_ROW_1 + 4));
    mem.set_u32(f + 0x68, mem.solid_u32(this + MATRIX_ROW_1 + 8));
    mem.set_u32(f + 0xA0, mem.u32(f + 0x60));
    mem.set_u32(f + 0xA4, mem.u32(f + 0x64));
    mem.set_u32(f + 0xA8, mem.u32(f + 0x68));
    mem.set_u32(f + 0xAC, mem.u32(f + 0x6C));
    Vec4::load(mem, f + 0xA0).store(mem, f + 0x120);
    calls.world_compose(car, this).store(mem, f + 0x80);
    let g = mem.u32(ROOT_IDENTITY);
    car_walk(mem, calls, car, f + 0x160, g, f + 0x150);
    car_walk(mem, calls, car, this + AXLE, g, this + WORLD_AXLE);
    calls.carcass_edges(this, Vec4::load(mem, f + 0x80));
    // `scale` takes four lanes.
    Vec4::load(mem, f + 0x150).scale(-1.0).store(mem, this + PROBE_DIRECTION);
    Vec4::load(mem, f + 0x80).store(mem, this + WORLD_HUB);
    let wheel_index = mem.u32(this + WHEEL_INDEX);
    let spin = calls.spin_rate(car, wheel_index);
    mem.set(this, slot::spin_rate, spin);

    // The ground probe, when the world's flag is set and it finds a contact.
    let world = mem.u32(car_layout::WORLD);
    let probe_flags = mem.u32(world + WORLD_DEF);
    let (reaction, sticking, damage_t);
    let ground = if mem.u32(probe_flags + DEF_FLAGS) & FLAG_PROBE != 0 {
        let probe = calls.ground_probe(this);
        probe.point.store(mem, f + 0x130);
        probe.normal.store(mem, f + 0x140);
        probe.hit
    } else {
        0
    };
    if ground != 0 {
        (reaction, sticking, damage_t) = ground_contact(mem, calls, this, dt, f, car);
    } else {
        (reaction, sticking, damage_t) = (0.0, 0.0, 0.0);
        mem.set(this, slot::on_ground, 0);
        mem.set_f32(f + 0x34, 0.0);
        clear_vec4().store(mem, f + 0xD0);
        clear_vec4().store(mem, f + 0x90);
        calls.set_penetration_depth(this + TYRE_SCRATCH, 0.0);
        calls.set_tyre_active(this + TYRE_SCRATCH, 0);
    }
    spring_and_slip(mem, calls, this, dt, f, car, def, slip, reaction, sticking, damage_t);
}

/// The car's vtable slot 12, then `pair_walk` on its result with the same three (the asm leaves them on the stack
/// for `MB560` to pop). The value version loads `a` and stores the walk to `c`; `b` is the other entity.
fn car_walk<S: WheelStore>(mem: &mut S, calls: &mut impl StepCalls, car: u32, a: u32, b: u32, c: u32) {
    // `a` may be a held solid (the hub position) or a frame slot; `c` a frame slot or a wheel word.
    let av = mem.solid_vec4(a);
    let walker = calls.car_slot(car);
    let out = calls.pair_walk(walker, av, b);
    mem.set_solid_vec4(c, out);
}

/// The branch of `wheel_step` with a ground contact (`M3D520` returned 1): the contact's frame and its force. Returns
/// the tyre's reaction and sticking load with the damage dot `t` (the old `+0x20`, `+0x2C` and `+0x7C` words).
fn ground_contact<S: WheelStore>(
    mem: &mut S,
    calls: &mut impl StepCalls,
    this: u32,
    dt: f32,
    f: u32,
    car: u32,
) -> (f32, f32, f32) {
    mem.set(this, slot::on_ground, 1);
    calls.to_world(car, this).store(mem, f + 0x1C0);
    let g = mem.u32(ROOT_IDENTITY);
    car_walk(mem, calls, car, this + HUB_POSITION, g, f + 0xA0);
    // `cross` writes three lanes and leaves the fourth of its destination as it was.
    {
        let a = Vec3 {
            x: mem.solid_f32(car + ANGULAR_VELOCITY),
            y: mem.solid_f32(car + ANGULAR_VELOCITY + 4),
            z: mem.solid_f32(car + ANGULAR_VELOCITY + 8),
        };
        let b = Vec3 { x: mem.f32(f + 0xA0), y: mem.f32(f + 0xA4), z: mem.f32(f + 0xA8) };
        let c = a.cross3(b);
        mem.set_f32(f + 0xE0, c.x);
        mem.set_f32(f + 0xE4, c.y);
        mem.set_f32(f + 0xE8, c.z);
    }
    // The car's linear velocity, unless the car is the null object (`car == -0x1b0`).
    let pf = if car.wrapping_add(CAR_LINEAR_VELOCITY_TWEAK) == 0 { 0 } else { car + LINEAR_VELOCITY };
    for k in 0..3 {
        let v = mem.solid_f32(pf + 4 * k) + mem.f32(f + 0xE0 + 4 * k);
        mem.set_f32(f + 0xE0 + 4 * k, v);
    }
    let s = mem.get(this, slot::strut_velocity);
    mem.set_f32(f + 0x1C, s);
    for k in 0..4 {
        let v = mem.f32(f + 0x1C0 + 4 * k) * s + mem.f32(f + 0xE0 + 4 * k);
        mem.set_f32(f + 0xE0 + 4 * k, v);
    }
    Vec4::load(mem, f + 0xE0).store(mem, this + HUB_VELOCITY);
    clear_vec4().store(mem, f + 0x1B0);
    clear_vec4().store(mem, f + 0x1A0);
    calls.init_sub_block();
    clear_vec4().store(mem, f + 0x230);
    clear_vec4().store(mem, f + 0x1F0);
    clear_vec4().store(mem, f + 0x200);

    mem.set_u32(f + 0x218, mem.u32(f + 0x88));
    mem.set_u32(f + 0x210, mem.u32(f + 0x80));
    mem.set_u32(f + 0x214, mem.u32(f + 0x84));
    mem.set_u32(f + 0x21C, mem.u32(f + 0x8C));
    mem.set_f32(f + 0x268, 0.0);
    mem.set_f32(f + 0x260, 0.0);
    mem.set_u32(f + 0x28C, 0);
    mem.set_f32(f + 0x274, 0.0);
    mem.set_f32(f + 0x264, 0.0);
    mem.set_f32(f + 0x278, 0.0);
    mem.set_f32(f + 0x270, 0.0);
    let ground_body = mem.get(this, slot::ground_body);
    if ground_body != 0 {
        let ground_vel = calls.point_velocity(ground_body, Vec4::load(mem, f + 0x130));
        mem.set_f32(f + 0x1D0, ground_vel.x);
        mem.set_f32(f + 0x1D4, ground_vel.y);
        mem.set_f32(f + 0x1D8, ground_vel.z);
        for k in 0..3 {
            let v = mem.f32(this + HUB_VELOCITY + 4 * k) - mem.f32(f + 0x1D0 + 4 * k);
            mem.set_f32(f + 0x180 + 4 * k, v);
        }
    } else {
        Vec4::load(mem, this + HUB_VELOCITY).store(mem, f + 0x180);
    }

    let args = StepArgs {
        spin: mem.get(this, slot::spin_rate),
        dt,
        hub_height: mem.get(this, slot::speed_scale),
        slip_area_scale: mem.get(this, slot::sweep_residue),
        material: crate::tyre::layout::load_material(mem.mem(), this + BLEND_OPS),
        debug_words: [mem.u32(this + LAST_TAG_1), mem.u32(this + LAST_TAG_1 + 4), mem.u32(this + LAST_TAG_1 + 8)],
        copy_debug_words: crate::tyre::layout::load_step_flag(mem.mem()),
        normal: Vec4::load(mem, f + 0x140),
        axle: Vec4::load(mem, this + WORLD_AXLE),
        velocity: Vec4::load(mem, f + 0x180),
        contact_point: Vec4::load(mem, f + 0x130),
        torque_in: Vec4::load(mem, f + 0x1A0),
    };
    let out = calls.tyre_step(this + TYRE_SCRATCH, args);
    out.force.store(mem, f + 0x1B0);
    out.torque.store(mem, f + 0x1A0);
    let reaction = out.reaction_torque;
    let mut sticking = 0.0;
    if let Some(load) = out.sticking_load {
        sticking = load;
    }
    if let Some(block) = &out.block {
        crate::tyre::layout::store_output_block(mem.mem_mut(), f + 0x1E0, block);
    }
    calls.edge_forces(this, Vec4::load(mem, f + 0x1B0), Vec4::load(mem, f + 0x1A0), reaction).store(mem, f + 0x1B0);
    mem.set_u32(f + 0x1E0, mem.u32(this + WHEEL_INDEX));
    Vec4::load(mem, f + 0x140).store(mem, f + 0x220); // `copy` takes four lanes.
    let tag_1 = mem.u32(this + LAST_TAG_1);
    let tag_2 = mem.u32(this + LAST_TAG_2);
    let weight = mem.u32(this + LAST_WEIGHT);
    mem.set_u32(f + 0x280, tag_1);
    mem.set_u32(f + 0x284, tag_2);
    mem.set_u32(f + 0x288, weight);
    calls.emit_tyre_particles(mem.u32(SIGNAL_MANAGER) + STEP_TIRES_EMIT);

    let r5 = calls.car_slot(car);
    {
        let av = Vec4::load(mem, f + 0x1B0);
        let out = calls.pair_walk(mem.u32(ROOT_IDENTITY), av, r5);
        out.store(mem, f + 0xD0);
    }
    let r4 = calls.car_slot(car);
    {
        let av = Vec4::load(mem, f + 0x1A0);
        let out = calls.pair_walk(mem.u32(ROOT_IDENTITY), av, r4);
        out.store(mem, f + 0x90);
    }

    let t = mem.f32(f + 0x98) * mem.f32(f + 0x128)
        + mem.f32(f + 0x94) * mem.f32(f + 0x124)
        + mem.f32(f + 0x90) * mem.f32(f + 0x120);
    let knuckle = this + NEG_KNUCKLE_Z;
    let x1 = mem.f32(knuckle + 8) * mem.f32(f + 0xD8);
    let x2 = mem.f32(knuckle + 4) * mem.f32(f + 0xD4) + x1;
    let x3 = x2 + mem.f32(f + 0xD0) * mem.f32(knuckle);
    mem.set_u32(f + 0x3C, knuckle);
    mem.set_f32(f + 0x34, x3);
    mem.set_u32(f + 0x38, f + 0x60);
    let neg = 0.0 - x3;
    mem.set_f32(f + 0x18, neg);
    mem.set_u32(f + 0x1C, f + 0xD0);
    for k in 0..4 {
        let v = mem.f32(knuckle + 4 * k) * neg + mem.f32(f + 0xD0 + 4 * k);
        mem.set_f32(f + 0x60 + 4 * k, v);
    }
    let v = mem.f32(f + 0x60) + mem.f32(f + 0x50);
    mem.set_f32(f + 0x50, v);
    let v = mem.f32(f + 0x64) + mem.f32(f + 0x54);
    mem.set_f32(f + 0x54, v);
    let v = mem.f32(f + 0x68) + mem.f32(f + 0x58);
    mem.set_f32(f + 0x58, v);
    let v = mem.f32(f + 0x40) + mem.f32(f + 0x90);
    mem.set_f32(f + 0x40, v);
    let v = mem.f32(f + 0x44) + mem.f32(f + 0x94);
    mem.set_f32(f + 0x44, v);
    let v = mem.f32(f + 0x48) + mem.f32(f + 0x98);
    mem.set_f32(f + 0x48, v);
    calls.set_penetration_depth(this + TYRE_SCRATCH, mem.get(this, slot::speed_scale));
    (reaction, sticking, t)
}

/// The common tail of `wheel_step`: the strut's spring, the force and its slip, the car's side forces, the damage, and
/// the relaxation.
fn spring_and_slip<S: WheelStore>(
    mem: &mut S,
    calls: &mut impl StepCalls,
    this: u32,
    dt: f32,
    f: u32,
    car: u32,
    def: u32,
    slip: [f32; 3],
    reaction: f32,
    sticking: f32,
    damage_t: f32,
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
    mem.set_f32(f + 0x24, out.spring_stop_force);
    mem.set_f32(f + 0x28, out.breakpoint_offset);
    mem.set_f32(f + 0x30, out.damping_coefficient);

    let roll_bar =
        calls.roll_bar_force(car, mem.def_u32(def, DEF_ANTI_ROLL_BAR_ID), mem.def_u32(def, DEF_ANTI_ROLL_BAR_SLOT));
    mem.set_f32(f + 0x38, roll_bar);
    let t = mem.f32(f + 0x38) + mem.f32(f + 0x24) + mem.f32(f + 0x28) + mem.f32(f + 0x34);
    let m = mem.def_f32(def, DEF_INVERSE_MASS);
    let num = t * m * dt + mem.get(this, slot::strut_velocity);
    let den = m * mem.f32(f + 0x30) * dt + 1.0;
    let vel = num / den;
    let vel = if -MAX_STRUT_VEL > vel {
        -MAX_STRUT_VEL
    } else if vel > MAX_STRUT_VEL {
        MAX_STRUT_VEL
    } else {
        vel
    };
    mem.set_f32(f + 0x1C, vel);
    let old_vel = mem.get(this, slot::strut_velocity);
    let travel = vel * dt + mem.f32(this + STRUT_LENGTH);
    mem.set_f32(f + 0x3C, old_vel);
    mem.set_f32(f + 0x18, travel);
    calls.set_dirty(this + STRUT_TWEAK);
    mem.set_f32(this + STRUT_LENGTH, mem.f32(f + 0x18));
    calls.set_dirty(this + STRUT_VEL_TWEAK);

    let q = (vel - mem.f32(f + 0x3C)) / dt / m;
    mem.set(this, slot::strut_velocity, vel);
    let s = mem.f32(f + 0x34) - q;
    mem.set_f32(f + 0x34, s);
    mem.set_u32(f + 0x3C, this + NEG_KNUCKLE_Z);
    mem.set_u32(f + 0x18, f + 0x50);
    for k in 0..4 {
        let v = mem.f32(this + NEG_KNUCKLE_Z + 4 * k) * s + mem.f32(f + 0x50 + 4 * k);
        mem.set_f32(f + 0x50 + 4 * k, v);
    }
    let p = vel * mem.f32(f + 0x30);
    let spring = mem.f32(f + 0x24);
    let breakpoint = mem.f32(f + 0x28);
    mem.set(this, slot::roll_bar_force, mem.f32(f + 0x38));
    mem.set(this, slot::spring_force, spring);
    mem.set(this, slot::strut_force, s);
    mem.set_f32(f + 0x34, p + spring + breakpoint);
    mem.set(this, slot::damper_force, p + breakpoint);

    let v0 = mem.solid_f32(this + HUB_POSITION) - mem.def_f32(def, DEF_TOP_MOUNT);
    let v1 = mem.solid_f32(this + HUB_POSITION + 4) - mem.def_f32(def, DEF_TOP_MOUNT + 4);
    let v2 = mem.solid_f32(this + HUB_POSITION + 8) - mem.def_f32(def, DEF_TOP_MOUNT + 8);
    mem.set_f32(f + 0x110, v0);
    mem.set_f32(f + 0x114, v1);
    mem.set_f32(f + 0x118, v2);
    {
        let a = Vec3 { x: mem.f32(f + 0x110), y: mem.f32(f + 0x114), z: mem.f32(f + 0x118) };
        let b = Vec3 { x: mem.f32(f + 0x50), y: mem.f32(f + 0x54), z: mem.f32(f + 0x58) };
        let c = a.cross3(b);
        mem.set_f32(f + 0xC0, c.x);
        mem.set_f32(f + 0xC4, c.y);
        mem.set_f32(f + 0xC8, c.z);
    }
    for k in 0..3 {
        let v = mem.f32(f + 0xC0 + 4 * k) + mem.f32(f + 0x40 + 4 * k);
        mem.set_f32(f + 0xC0 + 4 * k, v);
    }
    if mem.def_u32(def, DEF_IS_STEERED) != 0 {
        let dir = mem.get(this, slot::strut_dir);
        let v = dir.z * mem.f32(f + 0xC8) + dir.y * mem.f32(f + 0xC4) + dir.x * mem.f32(f + 0xC0);
        let v = v * mem.get(this, slot::inv_arm) * mem.get(this, slot::inv_rack);
        calls.add_steer_torque(car, v);
        calls.steer_torque(&|| steer_torque(mem, this, f, v));
    }
    {
        let a = Vec3 {
            x: mem.solid_f32(this + HUB_POSITION),
            y: mem.solid_f32(this + HUB_POSITION + 4),
            z: mem.solid_f32(this + HUB_POSITION + 8),
        };
        let b = Vec3 { x: mem.f32(f + 0x50), y: mem.f32(f + 0x54), z: mem.f32(f + 0x58) };
        let c = a.cross3(b);
        mem.set_f32(f + 0x100, c.x);
        mem.set_f32(f + 0x104, c.y);
        mem.set_f32(f + 0x108, c.z);
    }
    let v = mem.f32(f + 0x100) + mem.f32(f + 0x40);
    mem.set_f32(f + 0x40, v);
    let v = mem.f32(f + 0x104) + mem.f32(f + 0x44);
    mem.set_f32(f + 0x44, v);
    let v = mem.f32(f + 0x108) + mem.f32(f + 0x48);
    mem.set_f32(f + 0x48, v);
    let axle_term = calls.axle_term(car, mem.u32(this + WHEEL_INDEX));
    mem.set_f32(f + 0x38, round24(axle_term as f64 * AXLE_TERM_SCALE as f64) as f32);
    let axle = this + AXLE;
    mem.set_u32(f + 0x3C, axle);
    mem.set_u32(f + 0x18, f + 0x40);
    for k in 0..4 {
        let v = mem.f32(axle + 4 * k) * mem.f32(f + 0x38) + mem.f32(f + 0x40 + 4 * k);
        mem.set_f32(f + 0x40 + 4 * k, v);
    }
    let spin = calls.spin_cross(this);
    mem.set_f32(f + 0xF0, spin.x);
    mem.set_f32(f + 0xF4, spin.y);
    mem.set_f32(f + 0xF8, spin.z);
    let v = mem.f32(f + 0x50) + mem.f32(this + CAR_FORCE);
    let d0 = mem.f32(f + 0x40) - mem.f32(f + 0xF0);
    let d1 = mem.f32(f + 0x44) - mem.f32(f + 0xF4);
    let d2 = mem.f32(f + 0x48) - mem.f32(f + 0xF8);
    mem.set_f32(this + CAR_FORCE, v);
    let v = mem.f32(f + 0x54) + mem.f32(this + CAR_FORCE + 4);
    mem.set_f32(this + CAR_FORCE + 4, v);
    let v = mem.f32(f + 0x58) + mem.f32(this + CAR_FORCE + 8);
    mem.set_f32(this + CAR_FORCE + 8, v);
    mem.set_f32(f + 0x40, d0);
    mem.set_f32(this + CAR_SCRATCH, d0 + mem.f32(this + CAR_SCRATCH));
    mem.set_f32(f + 0x44, d1);
    mem.set_f32(this + CAR_SCRATCH + 4, d1 + mem.f32(this + CAR_SCRATCH + 4));
    mem.set_f32(f + 0x48, d2);
    mem.set_f32(this + CAR_SCRATCH + 8, d2 + mem.f32(this + CAR_SCRATCH + 8));

    let damage = mem.u32(this + DAMAGE);
    let world = mem.u32(car_layout::WORLD);
    let damage_on = mem.u32(mem.u32(world + WORLD_DEF) + DEF_FLAGS) & FLAG_DAMAGE != 0;
    if damage_on {
        let v = mem.f32(damage + DAMAGE_FACTOR) * mem.f32(f + 0x34);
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
        let s = mem.f32(axle + 8) * mem.f32(f + 0x58) + mem.f32(axle + 4) * mem.f32(f + 0x54);
        let s = s + mem.f32(f + 0x50) * mem.f32(axle);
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
    mem.set_f32(f + 0x18, round24(spin as f64 * dt as f64) as f32 + mem.f32(this + WHEEL_ANGLE));
    calls.set_dirty(this + WHEEL_ANGLE_TWEAK);
    mem.set_f32(this + WHEEL_ANGLE, mem.f32(f + 0x18));
    let x = mem.f32(this + WHEEL_ANGLE);
    let wrapped = if x > ANGLE_WRAP {
        Some(x - ANGLE_WRAP)
    } else if ANGLE_WRAP > x {
        Some(x + ANGLE_WRAP)
    } else {
        None
    };
    if let Some(v) = wrapped {
        mem.set_f32(f + 0x18, v);
        calls.set_dirty(this + WHEEL_ANGLE_TWEAK);
        mem.set_f32(this + WHEEL_ANGLE, mem.f32(f + 0x18));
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

/// The [`SteerTorque`] of the wheel `this` with the step's frame at `f`, at its `AddADC` of `added`.
fn steer_torque<S: WheelStore>(mem: &S, this: u32, f: u32, added: f32) -> SteerTorque {
    let v = |at: u32| mem.f32s::<3>(at);
    let dir = mem.get(this, slot::strut_dir);
    SteerTorque {
        wheel: mem.u32(this + WHEEL_INDEX),
        on_ground: mem.get(this, slot::on_ground) != 0,
        force: v(f + 0x50),
        torque: v(f + 0x40),
        arm: v(f + 0x110),
        strut_dir: [dir.x, dir.y, dir.z],
        axle: [v(this + AXLE), v(this + WORLD_AXLE)],
        travel: [v(this + NEG_KNUCKLE_Z), v(f + 0x1C0)],
        normal: v(f + 0x140),
        gain: mem.get(this, slot::inv_arm) * mem.get(this, slot::inv_rack),
        added,
    }
}
