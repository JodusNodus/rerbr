//! `E51Wheel::M3DD30` (0x53dd30), the wheel step: the ground contact, the strut's spring and the slip.

use super::fields::{
    DAMAGE_FACTOR, DAMAGE_STEERING, DAMAGE_TOP_MOUNT_UP, DEF_ANTI_ROLL_BAR_ID, DEF_ANTI_ROLL_BAR_SLOT, DEF_FLAGS,
    DEF_INVERSE_MASS, DEF_MAX_DEFORM_UP, DEF_PLATFORM_HEIGHT, DEF_TOP_MOUNT, DEF_TOP_MOUNT_DAMAGE_MAX_FORCE,
    DEF_TOP_MOUNT_DAMAGE_THRESHOLD, HUB_POSITION, MATRIX_ROW_1, MATRIX_ROW_2, STRUT, STRUT_INNER_BUMP_POS,
    STRUT_OUTER_BUMP_POS, STRUT_TWEAK, STRUT_VEL_TWEAK, TYRE_SCRATCH, WHEEL_ANGLE_TWEAK, WORLD_DEF,
};
use super::refresh_pose::{hub_path, DEF_IS_STEERED};
use super::store::WheelStore;
use super::typed::slot;
use crate::car_body::layout as car_layout;
use crate::fpu::round_x87;
use crate::math::vec::{Vec3, Vec4};
use crate::physics_core::layout::SIGNAL_MANAGER;
use crate::rigid_body::layout::{ANGULAR_VELOCITY, LINEAR_VELOCITY};
use crate::spring_damper::{StepInput, StepOutput};
use crate::tyre::layout::{StepArgs, StepOut};
use crate::wheel::refresh::PathUse;

/// The calls of `wheel_step`, one method per original callee, values in and values out. Where a callee still runs
/// by address, its frame is the implementation's concern.
pub trait StepCalls {
    /// `CBase::GetName` (0x52db10) on the strut.
    fn strut_name(&mut self, strut: u32) -> u32;
    /// `CBase::SetDirty` (0x52f450).
    fn set_dirty(&mut self, object: u32);
    /// `E51Wheel::M3B900` (0x53b900), the pose refresh for the strut travel (name ours).
    fn refresh(&mut self, this: u32, travel: f32);
    /// Ours (experimental): the strut's force path (`wheel_step`). Never anything but [`ForcePath::Strut`] in NGP's.
    fn force_path(&mut self) -> ForcePath {
        ForcePath::Strut
    }
    /// `E51Wheel::M3D520` (0x53d520), the ground probe.
    fn ground_probe(&mut self, this: u32) -> GroundProbeOut;
    /// The car's vtable slot 12 (`[[car] + 0x30]`): the walker for `pair_walk`. The original leaves the walk's
    /// arguments on the stack across it.
    fn car_slot(&mut self, car: u32) -> u32;
    /// `E43PairWalk::MB560` (0x51b560): `a` carried from `walker`'s frame to `b`'s, returned (the original writes it
    /// to `c`).
    fn pair_walk(&mut self, walker: u32, a: Vec4, b: u32) -> Vec4;
    /// `CCar::Xform6950` (0x4e6950, world compose) of the hub at `this + HUB_POSITION`.
    fn world_compose(&mut self, car: u32, this: u32) -> Vec4;
    /// `CCar::Xform68E0` (0x4e68e0, to world) of the knuckle (the typed `neg_knuckle_z`).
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
    /// at its `AddADC`. Nothing by default; `read` reads the store, never writes it.
    fn steer_torque(&mut self, _read: &dyn Fn() -> SteerTorque) {}
    /// `CCar::SetA1C` (0x4e66a0, `car_body::layout::set_roll_bar_cell`): the anti-roll bar's cell `(id, slot)` takes `v`.
    fn set_roll_bar_cell(&mut self, car: u32, id: u32, slot: u32, v: f32);
    /// `CE36SubBlock::Init` (0x4f3e80) on the frame's tyre-particle tags block.
    fn init_sub_block(&mut self);
    /// `CSolid::Step76` (0x529c80, `rigid_body::solid_rows::point_velocity`) on the body `body`: the velocity of the
    /// point, three lanes.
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
    /// `CWheel::Blend4` (0x539180, [`carcass_edges`](super::carcass_edges)) with the axle at `this + WORLD_AXLE` and
    /// the world hub. The step reads neither of its outs.
    fn carcass_edges(&mut self, this: u32, hub: Vec4);
    /// `CWheel::Unk97a0` (0x5397a0, [`edge_forces`](super::edge_forces)): the force with the gated edge part.
    fn edge_forces(&mut self, this: u32, force: Vec4) -> Vec4;
    /// `E51Wheel::M3AB90` (0x53ab90, [`deform_top_mount`](super::deform_top_mount)).
    fn deform_top_mount(&mut self, this: u32);
    /// `E51Wheel::M3AC50` (0x53ac50, [`apply_hub_torque`](super::apply_hub_torque)).
    fn apply_hub_torque(&mut self, this: u32, torque: f32);
    /// `E51Wheel::M3AFB0` (0x53afb0, [`spin_cross`](super::spin_cross)), three lanes.
    fn spin_cross(&mut self, this: u32) -> Vec3;
    /// `E51MultiTire::Emit` (0x53d0d0) of the tyre-particle signal `multi_tire`, with the block the tyre step left,
    /// the wheel's index and tags and the contact normal.
    fn emit_tyre_particles(&mut self, this: u32, normal: Vec4, multi_tire: u32);
}

/// The force path of the strut's travel (ours, experimental: `notes/physics.md`, "Force path").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ForcePath {
    /// NGP's: the tyre force split along the knuckle's axis.
    #[default]
    Strut,
    /// The hub's own path, the pack's springs on the travel as they are: the wheel's rate is the pack's over `|path|²`.
    Full,
    /// The hub's own path with the pack's wheel rate, damping and mass kept (`PathUse::strut`).
    RatePreserving,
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

/// The ground probe's out: the hit (1 when it found a contact) with the contact point and the normal.
pub struct GroundProbeOut {
    pub hit: u32,
    pub point: Vec4,
    pub normal: Vec4,
}

/// What the ground contact leaves for the step's tail: all zero off the ground, but for the normal, which is the
/// probe's whenever it ran.
#[derive(Default)]
struct Contact {
    /// The tyre's reaction torque and sticking load, for the drive.
    reaction: f32,
    sticking: f32,
    /// The tyre's torque along the wheel's matrix row 1, for the hub's damage.
    torque_dot: f32,
    /// The tyre's force along the knuckle.
    knuckle_dot: f32,
    /// The force and the torque on the hub, in the car's frame.
    force: Vec3,
    torque: Vec3,
    /// The knuckle and the contact normal in the world (read by the steering breakdown only).
    knuckle_world: Vec4,
    normal: Vec4,
    /// Ours (experimental): how the hub's own path is used, when the strut's force path is it (`wheel_step`).
    path: Option<PathUse>,
}

/// Three floats of a solid's words at `at`.
fn solid3<S: WheelStore>(mem: &S, at: u32) -> Vec3 {
    Vec3 { x: mem.solid_f32(at), y: mem.solid_f32(at + 4), z: mem.solid_f32(at + 8) }
}

/// `E51Wheel::M3DD30` (0x53dd30, thiscall, `dt` on the stack): the slot-96 step. `slip` is the tyre load thresholds
/// and slope of the step's steering damage: NGP's per-car `10172f58`, `10172f5c` and `10172f60` (`0x53ea21`,
/// `0x53ea2d`, `0x53ea45`). The original's frame slots are locals here. A fourth lane the original leaves as its
/// unwritten stack word is 0.0, which is what the runner's stack holds there (`RESIDUE`).
pub fn wheel_step<S: WheelStore>(mem: &mut S, calls: &mut impl StepCalls, this: u32, dt: f32, slip: [f32; 3]) {
    let def = mem.load_def(this);
    let car = mem.load_car(this);

    // The travel: the strut's two stops bound it between their limits (the travel at +0x5bc).
    let strut = this + STRUT;
    let name = calls.strut_name(strut);
    let low = mem.def_f32(name, STRUT_INNER_BUMP_POS) - TRAVEL_LOW_MARGIN;
    let name = calls.strut_name(strut);
    let travel_old = mem.get(this, slot::strut_length);
    let high = mem.def_f32(name, STRUT_OUTER_BUMP_POS) + TRAVEL_HIGH_MARGIN;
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
    mem.set(this, slot::strut_length, travel);
    calls.refresh(this, travel);
    // Ours: the hub's path in place of the strut's axis, in the one slot every use of the axis reads.
    let mode = calls.force_path();
    let path = (mode != ForcePath::Strut).then(|| {
        let path = hub_path(mem, this, travel);
        mem.set(this, slot::neg_knuckle_z, path.extend(0.0));
        PathUse::new(path, mode == ForcePath::RatePreserving)
    });

    // Two rows of the wheel's matrix, the hub and the axle in the world.
    let row2 = solid3(mem, this + MATRIX_ROW_2).extend(0.0);
    let row1 = solid3(mem, this + MATRIX_ROW_1);
    let world_hub = calls.world_compose(car, this);
    let root = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
    mem.set(this, slot::probe_direction, car_walk(calls, car, row2, root).scale(-1.0));
    // The world axle's three lanes (lane 3 keeps its value, as the asm's three-lane store leaves it).
    let walked_axle = car_walk(calls, car, mem.get(this, slot::axle), root);
    mem.set(this, slot::world_axle, Vec4 { w: mem.get(this, slot::world_axle).w, ..walked_axle });
    calls.carcass_edges(this, world_hub);
    mem.set(this, slot::world_hub, world_hub);
    let spin = calls.spin_rate(car, mem.load_index(this));
    mem.set(this, slot::spin_rate, spin);

    // The ground probe, when the world's flag is set, and the contact when it finds one.
    let world = mem.u32(car_layout::WORLD);
    let probing = mem.def_u32(mem.u32(world + WORLD_DEF), DEF_FLAGS) & FLAG_PROBE != 0;
    let probe = probing.then(|| calls.ground_probe(this));
    let contact = match probe {
        Some(probe) if probe.hit != 0 => ground_contact(mem, calls, this, dt, car, (row1, path), probe),
        _ => {
            mem.set(this, slot::on_ground, 0);
            calls.set_penetration_depth(this + TYRE_SCRATCH, 0.0);
            calls.set_tyre_active(this + TYRE_SCRATCH, 0);
            Contact { normal: probe.map_or(Vec4::default(), |p| p.normal), ..Contact::default() }
        }
    };
    spring_and_slip(mem, calls, this, dt, car, def, slip, Contact { path, ..contact });
}

/// `a` carried from the car's frame to `b`'s: the car's vtable slot 12, then `pair_walk` on its result.
fn car_walk(calls: &mut impl StepCalls, car: u32, a: Vec4, b: u32) -> Vec4 {
    let walker = calls.car_slot(car);
    calls.pair_walk(walker, a, b)
}

/// The branch of `wheel_step` with a ground contact (`M3D520` returned 1): the contact's frame and the tyre's force.
fn ground_contact<S: WheelStore>(
    mem: &mut S,
    calls: &mut impl StepCalls,
    this: u32,
    dt: f32,
    car: u32,
    (row1, path): (Vec3, Option<PathUse>),
    probe: GroundProbeOut,
) -> Contact {
    mem.set(this, slot::on_ground, 1);
    let knuckle_world = calls.to_world(car, this);
    let root = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
    let hub_walk = car_walk(calls, car, mem.solid_vec4(this + HUB_POSITION), root);
    // The hub's velocity: the car's spin across the hub, its linear velocity unless the car is the null object
    // (`car == -0x1b0`), and the strut's along the knuckle.
    let cross = solid3(mem, car + ANGULAR_VELOCITY).cross3(hub_walk.xyz());
    let pf = if car.wrapping_add(CAR_LINEAR_VELOCITY_TWEAK) == 0 { 0 } else { car + LINEAR_VELOCITY };
    let hub_lin = solid3(mem, pf) + cross;
    let s = mem.get(this, slot::strut_velocity);
    // The cross leaves the fourth lane as the stack had it (0.0), and the last sum runs over four.
    let hub_vel = (knuckle_world.xyz().scale(s) + hub_lin).extend(knuckle_world.w * s + 0.0);
    mem.set(this, slot::hub_velocity, hub_vel);
    calls.init_sub_block();

    // The hub's velocity against the ground body's at the contact, when there is one (three lanes: the fourth is
    // the stack's).
    let ground_body = mem.get(this, slot::ground_body);
    let velocity = if ground_body != 0 {
        (hub_vel.xyz() - calls.point_velocity(ground_body, probe.point)).extend(0.0)
    } else {
        hub_vel
    };
    let blend_ops = mem.get(this, slot::blend_ops);
    let args = StepArgs {
        spin: mem.get(this, slot::spin_rate),
        dt,
        hub_height: mem.get(this, slot::speed_scale),
        slip_area_scale: mem.get(this, slot::sweep_residue),
        material: std::array::from_fn(|i| blend_ops[crate::tyre::layout::WORDS[i] as usize]),
        debug_words: mem.get(this, slot::last_tags),
        copy_debug_words: mem.debug_flags(),
        normal: probe.normal,
        axle: mem.get(this, slot::world_axle),
        velocity,
        contact_point: probe.point,
        torque_in: Vec4::default(),
    };
    let out = calls.tyre_step(this + TYRE_SCRATCH, args);
    let reaction = out.reaction_torque;
    let gated = calls.edge_forces(this, out.force);
    calls.emit_tyre_particles(this, probe.normal, mem.u32(SIGNAL_MANAGER) + STEP_TIRES_EMIT);

    // The force and the torque in the car's frame. `edge_forces` leaves the torque as the tyre step gave it.
    let walker = calls.car_slot(car);
    let force_walk = calls.pair_walk(root, gated, walker);
    let walker = calls.car_slot(car);
    let torque_walk = calls.pair_walk(root, out.torque, walker);

    let torque_dot = torque_walk.z * row1.z + torque_walk.y * row1.y + torque_walk.x * row1.x;
    // The force without its part along the knuckle, which the strut takes.
    let knuckle = mem.get(this, slot::neg_knuckle_z).xyz();
    let x1 = knuckle.z * force_walk.z;
    let x2 = knuckle.y * force_walk.y + x1;
    let knuckle_dot = x2 + force_walk.x * knuckle.x;
    // Ours: the path is not a unit vector, its force part is its projection.
    let take = path.map_or(0.0 - knuckle_dot, |p| (0.0 - knuckle_dot) * p.inv_sq);
    let force = Vec3::default() + (knuckle.scale(take) + force_walk.xyz());
    let torque = Vec3::default() + torque_walk.xyz();
    calls.set_penetration_depth(this + TYRE_SCRATCH, mem.get(this, slot::speed_scale));
    Contact {
        reaction,
        sticking: out.sticking_load.unwrap_or(0.0),
        torque_dot,
        knuckle_dot,
        force,
        torque,
        knuckle_world,
        normal: probe.normal,
        path,
    }
}

/// The common tail of `wheel_step`: the strut's spring, the force and its slip, the car's side forces, the damage, and
/// the relaxation.
#[allow(clippy::too_many_arguments)]
fn spring_and_slip<S: WheelStore>(
    mem: &mut S,
    calls: &mut impl StepCalls,
    this: u32,
    dt: f32,
    car: u32,
    def: u32,
    slip: [f32; 3],
    contact: Contact,
) {
    let round24 = round_x87;
    let [slip_lo, slip_hi, slip_k] = slip;
    let Contact {
        reaction, sticking, torque_dot, knuckle_dot, force: mut hub_force, torque: mut hub_torque, path, ..
    } = contact;
    let y = mem.def_f32(def, DEF_PLATFORM_HEIGHT) + mem.get(this, slot::strut_length);
    let input = StepInput {
        travel: mem.get(this, slot::strut_length),
        coordinate: y,
        velocity: mem.get(this, slot::strut_velocity),
    };
    let StepOutput { spring_stop_force: spring_stop, breakpoint_offset, damping_coefficient } =
        calls.spring_step(this + STRUT, input);

    let roll_bar =
        calls.roll_bar_force(car, mem.def_u32(def, DEF_ANTI_ROLL_BAR_ID), mem.def_u32(def, DEF_ANTI_ROLL_BAR_SLOT));
    let m = mem.def_f32(def, DEF_INVERSE_MASS);
    // Ours: the rate-preserving path scales the strut's forces, damping and inverse mass (`PathUse::strut`).
    let strut = (roll_bar + spring_stop + breakpoint_offset, damping_coefficient, m);
    let (strut_force, strut_damping, m) = path.map_or(strut, |p| p.strut(strut.0, strut.1, strut.2));
    let t = strut_force + knuckle_dot;
    let num = t * m * dt + mem.get(this, slot::strut_velocity);
    let den = m * strut_damping * dt + 1.0;
    let vel = num / den;
    let vel = if -MAX_STRUT_VEL > vel {
        -MAX_STRUT_VEL
    } else if vel > MAX_STRUT_VEL {
        MAX_STRUT_VEL
    } else {
        vel
    };
    let old_vel = mem.get(this, slot::strut_velocity);
    let travel = vel * dt + mem.get(this, slot::strut_length);
    calls.set_dirty(this + STRUT_TWEAK);
    mem.set(this, slot::strut_length, travel);
    calls.set_dirty(this + STRUT_VEL_TWEAK);

    let q = (vel - old_vel) / dt / m;
    mem.set(this, slot::strut_velocity, vel);
    let s = knuckle_dot - q;
    hub_force = hub_force + mem.get(this, slot::neg_knuckle_z).xyz().scale(path.map_or(s, |p| s * p.inv_sq));
    let p = vel * damping_coefficient;
    mem.set(this, slot::roll_bar_force, roll_bar);
    mem.set(this, slot::spring_force, spring_stop);
    mem.set(this, slot::strut_force, s);
    let damper_sum = p + spring_stop + breakpoint_offset;
    mem.set(this, slot::damper_force, p + breakpoint_offset);

    let hub_pos = solid3(mem, this + HUB_POSITION);
    let wheel_index = mem.load_index(this);
    let arm = Vec3 {
        x: hub_pos.x - mem.def_f32(def, DEF_TOP_MOUNT),
        y: hub_pos.y - mem.def_f32(def, DEF_TOP_MOUNT + 4),
        z: hub_pos.z - mem.def_f32(def, DEF_TOP_MOUNT + 8),
    };
    if mem.def_u32(def, DEF_IS_STEERED) != 0 {
        // The moment about the top mount, along the steering axis. The sum is its own: the hub's torque stays.
        let moment = arm.cross3(hub_force) + hub_torque;
        let dir = mem.get(this, slot::strut_dir);
        let v = dir.z * moment.z + dir.y * moment.y + dir.x * moment.x;
        let v = v * mem.get(this, slot::inv_arm) * mem.get(this, slot::inv_rack);
        calls.add_steer_torque(car, v);
        calls.steer_torque(&|| {
            let lanes = |v: Vec3| [v.x, v.y, v.z];
            SteerTorque {
                wheel: wheel_index,
                on_ground: mem.get(this, slot::on_ground) != 0,
                force: lanes(hub_force),
                torque: lanes(hub_torque),
                arm: lanes(arm),
                strut_dir: [dir.x, dir.y, dir.z],
                axle: [lanes(mem.get(this, slot::axle).xyz()), lanes(mem.get(this, slot::world_axle).xyz())],
                travel: [lanes(mem.get(this, slot::neg_knuckle_z).xyz()), lanes(contact.knuckle_world.xyz())],
                normal: lanes(contact.normal.xyz()),
                gain: mem.get(this, slot::inv_arm) * mem.get(this, slot::inv_rack),
                added: v,
            }
        });
    }
    hub_torque = hub_torque + hub_pos.cross3(hub_force);
    let axle_term = calls.axle_term(car, wheel_index);
    let axle_scale = round24(axle_term as f64 * AXLE_TERM_SCALE as f64) as f32;
    hub_torque = hub_torque + mem.get(this, slot::axle).xyz().scale(axle_scale);
    let hub_torque = hub_torque - calls.spin_cross(this);
    // The sums' first three lanes take the hub force and torque (lane 3 keeps its value, as the asm's
    // three-lane adds leave it).
    let (mut force_sum, mut scratch_sum) = (mem.get(this, slot::car_force), mem.get(this, slot::car_scratch));
    force_sum.x += hub_force.x;
    force_sum.y += hub_force.y;
    force_sum.z += hub_force.z;
    scratch_sum.x += hub_torque.x;
    scratch_sum.y += hub_torque.y;
    scratch_sum.z += hub_torque.z;
    mem.set(this, slot::car_force, force_sum);
    mem.set(this, slot::car_scratch, scratch_sum);

    let damage = mem.load_damage(this);
    let world = mem.u32(car_layout::WORLD);
    let damage_on = mem.def_u32(mem.u32(world + WORLD_DEF), DEF_FLAGS) & FLAG_DAMAGE != 0;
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
        let v = mem.f32(damage + DAMAGE_FACTOR) * torque_dot;
        calls.apply_hub_torque(this, v);
        let axle = mem.get(this, slot::axle);
        let s = axle.z * hub_force.z + axle.y * hub_force.y;
        let s = s + hub_force.x * axle.x;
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
    calls.set_drive_pair(car, wheel_index, reaction, sticking);

    let v =
        mem.get(this, slot::strut_length) - mem.f32(damage + DAMAGE_TOP_MOUNT_UP) * mem.def_f32(def, DEF_MAX_DEFORM_UP);
    calls.set_roll_bar_cell(car, mem.def_u32(def, DEF_ANTI_ROLL_BAR_ID), mem.def_u32(def, DEF_ANTI_ROLL_BAR_SLOT), v);
    let spin = calls.spin_rate(car, wheel_index);
    mem.set(this, slot::wheel_angle, round24(spin as f64 * dt as f64) as f32 + mem.get(this, slot::wheel_angle));
    calls.set_dirty(this + WHEEL_ANGLE_TWEAK);
    let x = mem.get(this, slot::wheel_angle);
    let wrapped = if x > ANGLE_WRAP {
        Some(x - ANGLE_WRAP)
    } else if ANGLE_WRAP > x {
        Some(x + ANGLE_WRAP)
    } else {
        None
    };
    if let Some(v) = wrapped {
        calls.set_dirty(this + WHEEL_ANGLE_TWEAK);
        mem.set(this, slot::wheel_angle, v);
    }
    calls.relax_count(this + TYRE_SCRATCH, dt);
    let spin = calls.spin_rate(car, wheel_index);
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
