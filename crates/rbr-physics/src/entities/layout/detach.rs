//! A hinged body's impulse on its car (`SimF350`) and the detach of a hinged or mounted body from its car (`SimDA60`,
//! `SimFD00`, `CMountedRigidBody::StepBig`). The detaches run on the solids' store (`SolidWords`): the body's and the
//! car's pose and velocities are their solids' words, held over a step.

use super::hinge_state::HINGE_OWNER;

/// The root identity's walker count, and the two walker marks of a CEntity (the walker, then its serial).
const WALKER_COUNT: u32 = 8;
const WALKER_MARKS: [u32; 2] = [0x4, 0x20];

use crate::entities::{hinge_detach, hinge_impulse};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::layout::entity_lists::EntityListStore;
use crate::physics_core::layout::{INIT_PASS_SLOT, POST_CONTACT_SLOT};
use crate::rigid_body::impulse::ImpulseArgs;
use crate::rigid_body::layout::SolidWords;

/// The original callees of the impulse (`CHingedRigidBody::SimF350`), at their entry stack pointers.
///
/// The impl holds the impulse's frame; the car calls enter at the original's depths, and the exclusion
/// (`E43_ExclA060`, a leaf run as the port) takes no stack pointer.
pub trait ImpulseCalls {
    /// `CCar::ToWorld` (0x4e68e0) of the hinge pose through the car: the hinge axis, four floats.
    fn xform(&mut self, car: u32, pose: Vec4) -> Vec4;
    /// The constructor (0x52f090) of the frame's `-0x10` scratch: no values, kept for the call's placement.
    fn construct(&mut self);
    /// `CFloat3::Scale` (0x473cd0) of the axis by the axial impulse: the scaled axis.
    fn scale(&mut self, vector: Vec4, scalar: f32) -> Vec4;
    /// The car's slot 0x128 with the impulse at `point`, the scaled axis and the magnitude: the hinge's axial part
    /// to the car.
    fn car_impulse(&mut self, car: u32, args: ImpulseArgs);
    fn clear_car(&mut self, car: u32, body: u32);
    fn exclude(&mut self, body: u32, car: u32);
}

/// The owned-car path of `CHingedRigidBody::SimF350` (0x51f350): an impulse at a point changes the hinge rate by its
/// torque about the hinge axis over the hinge inertia, and its clamped axial part goes to the car; a clamped impulse
/// breaks the hinge (the link cleared, the body cleared from the car and excluded from it). Host calls and local buffers
/// use the original's aligned frame base, which is `(entry_esp - 4) & !0xf`. On the solids' store: the hinge rate and
/// the hinge point are the body's held words.
pub fn apply_impulse_owned<S: SolidWords>(mem: &mut S, this: u32, args: ImpulseArgs, calls: &mut impl ImpulseCalls) {
    let load = |mem: &S, at: u32| Vec4::from(mem.words::<4>(at).map(f32::from_bits));
    // The owner car (+0x3d0) through the held word (the owner id's address while held).
    let car = mem.word(this + HINGE_OWNER);
    let def = mem.u32(this + 0x34);
    let hinge = mem.hinge_definition(def);
    let [ax, ay, az, aw] = hinge.hinge_axis_rf;
    let (inertia, detach_hold) = (hinge.inertia, hinge.detach_hold);
    let t = calls.xform(car, Vec4 { x: ax, y: ay, z: az, w: aw });

    let p = args.point;
    let b = args.vector;
    let origin = load(mem, this + 0x5c0);
    let arm = Vec3 { x: p.x - origin.x, y: p.y - origin.y, z: p.z - origin.z };
    let cross = arm.cross3(b.xyz());
    let c = cross.extend(0.0);
    let projection = hinge_impulse::torque_about_axis(t, c);
    let denominator = inertia;
    calls.construct();
    let rate = mem.f32(this + 0x40c) + projection / denominator;
    mem.set_f32(this + 0x40c, rate);

    let dot = b.z * t.z + b.y * t.y;
    let dot = dot + b.x * t.x;
    let (dot, clamped) =
        hinge_impulse::clamp_axial_impulse(dot, crate::exe_view::f32(0x731d00), crate::exe_view::f32(0x73d3bc));
    let scaled = calls.scale(t, dot);

    if detach_hold == 0 {
        let passed_dot = hinge_impulse::car_magnitude(dot);
        calls.car_impulse(mem.word(this + HINGE_OWNER), hinge_impulse::car_impulse_args(args, scaled, passed_dot));
    }
    if clamped && detach_hold == 0 {
        let link = mem.word(this + 0x650);
        if !mem.set_link_target_word(link, 0) {
            mem.set_u32(link, 0);
        }
        if !mem.set_link_target_word(link + 4, 0) {
            mem.set_u32(link + 4, 0);
        }
        calls.clear_car(car, this);
        calls.exclude(this, car);
    }
}

/// The detach signal (`CMultiSignal1<CSigDetachFromParent>`) and the body event signal in the signal object.
const DETACH_SIGNAL: u32 = 0xba58;
const BODY_EVENT_SIGNAL: u32 = 0xec98;
/// The hinged body's parent, its entity link (+0x10, its list at +0x18), its owner word, cell link, orientation,
/// position, velocities, accumulators and the start pose.
const BODY_PARENT: u32 = 0x44;
const BODY_LINK: u32 = 0x10;
const BODY_LINK_LIST: u32 = 0x18;
const BODY_OWNER_WORD: u32 = 0x30;
const BODY_CELL_LINK: u32 = 0x160;
const BODY_ORIENTATION: u32 = 0x100;
const BODY_POSITION: u32 = 0x140;
const BODY_ANGULAR: u32 = 0x190;
const BODY_LINEAR: u32 = 0x1c0;
const BODY_START_ORIENTATION: u32 = 0x2a0;
const BODY_START_POSITION: u32 = 0x330;
/// The body's slot 36 (`E43Vf90`, the solid's body event, `rigid_body::emit::emit_body_event`), which `SimFD00` calls
/// between slot 21 (`E47_Vf54Helper`, [`POST_CONTACT_SLOT`]) and slot 18 (`E43Vf48`, [`INIT_PASS_SLOT`]).
const BODY_EVENT_SLOT: u32 = 0x90;

fn load4<S: SolidWords>(mem: &S, at: u32) -> Vec4 {
    Vec4::from(mem.words::<4>(at).map(f32::from_bits))
}

fn store4<S: SolidWords>(mem: &mut S, at: u32, v: Vec4) {
    mem.set_words4(at, [v.x, v.y, v.z, v.w].map(f32::to_bits));
}

/// A body's position and orientation.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub position: Vec4,
    pub orientation: Vec4,
}

fn pose<S: SolidWords>(mem: &S, this: u32) -> Pose {
    Pose { position: load4(mem, this + BODY_POSITION), orientation: load4(mem, this + BODY_ORIENTATION) }
}

/// A detach's body event (kind 3): the body's owner word, and its pose before and after the detach.
#[derive(Clone, Copy, Debug)]
pub struct DetachEvent {
    pub owner: u32,
    pub before: Pose,
    pub after: Pose,
}

/// The original callees of the pose to the world (`CHingedRigidBody::SimDA60`), as values. The impl holds the frame,
/// which places each call at the original's depth.
pub trait PoseToWorldCalls {
    /// `E33Mat34::ComposeA` (0x51b4c0) with the car as ecx: the point at `point` through `walker`.
    fn compose_a(&mut self, car: u32, point: u32, walker: u32) -> Vec4;
    /// `E15Shell::M83DD0` (0x483dd0) with the car's orientation (`this`) as ecx: the quaternion at `b` turned by it.
    fn quat_mul(&mut self, this: u32, b: u32) -> Vec4;
}

/// `CHingedRigidBody::SimDA60` (0x51da60): the body's position and orientation go to the world through its car, and the
/// start pose takes them.
pub fn pose_to_world<S: SolidWords>(mem: &mut S, this: u32, calls: &mut impl PoseToWorldCalls) {
    let walker = crate::entities::layout::identity_root();
    let car = mem.word(this + HINGE_OWNER);
    let position = calls.compose_a(car, this + BODY_POSITION, walker);
    store4(mem, this + BODY_POSITION, position);
    let car = mem.word(this + HINGE_OWNER);
    let orientation = calls.quat_mul(car + BODY_ORIENTATION, this + BODY_ORIENTATION);
    store4(mem, this + BODY_ORIENTATION, orientation);
    store4(mem, this + BODY_START_POSITION, position);
    store4(mem, this + BODY_START_ORIENTATION, orientation);
}

/// The original callees of the detach (`CHingedRigidBody::SimFD00`). The impl holds the frame, which places each call
/// at the original's depth.
pub trait DetachCalls {
    /// `CHingedRigidBody::SimDA60` (0x51da60).
    fn pose_to_world(&mut self, mem: &mut Mem, body: u32);
    /// `CCar::ToWorld` (0x4e68e0) of the linear velocity at `local` through the car.
    fn to_world_linear(&mut self, car: u32, local: u32) -> Vec4;
    /// `CCar::ToWorld` (0x4e68e0) of the angular velocity at `local` through the car.
    fn to_world_angular(&mut self, car: u32, local: u32) -> Vec4;
    /// The body's virtual slot at `slot` (no arguments).
    fn slot(&mut self, mem: &mut Mem, body: u32, slot: u32);
    /// `CSolid::E43ClearAcc` (0x529e60).
    fn clear_accumulators(&mut self, mem: &mut Mem, body: u32);
    /// `CLink::Unlink` (0x4e41a0).
    fn unlink(&mut self, mem: &mut Mem, link: u32);
    /// `CEntity::E43_InitBD0` (0x519bd0) ran: its words are [`init_walker_marks`]'s.
    fn ran_init_walker_marks(&mut self);
    /// `CCellGrid::LinkAt` (0x4e03b0): the cell link at `(x, y)`.
    fn cell_link_at(&mut self, mem: &mut Mem, grid: u32, x: u32, y: u32) -> u32;
    /// `E38MoveToCell` (0x4faeb0, cdecl).
    fn move_to_cell(&mut self, mem: &mut Mem, link: u32, cell: u32);
    /// `CPhysics::CState::RegWall` (0x5263d0).
    fn file_in_state(&mut self, mem: &mut Mem, state: u32, body: u32);
    /// `CMultiSignal1<CSigDetachFromParent>::Emit` (0x51f580) with the body's owner word.
    fn emit_detach(&mut self, signal: u32, owner: u32);
    /// `CMultiSignal1<CSigMrRBodyEvent>::Emit` (0x51f7c0) of the body event.
    fn emit_event(&mut self, signal: u32, event: DetachEvent);
}

/// `CHingedRigidBody::SimFD00` (0x51fd00), the detach: a body with a parent and an entity list leaves its car. Its pose
/// and velocities go to the world, it leaves the car's list and is filed again in its cell and the physics state, and the
/// detach signal and a body event (kind 3, before and after) are emitted. Returns 1 for a detach, else 0.
pub fn detach_from_car<S: SolidWords + EntityListStore>(mem: &mut S, this: u32, calls: &mut impl DetachCalls) -> u32 {
    if mem.word(this + BODY_PARENT) == 0 || mem.list_word(this + BODY_LINK_LIST) == 0 {
        return 0;
    }
    let (owner, before) = (mem.word(this + BODY_OWNER_WORD), pose(mem, this));
    calls.pose_to_world(mem.mem_mut(), this);
    detach_tail(mem, this, owner, before, calls);
    1
}

/// The calls the mounted detach (`CMountedRigidBody::StepBig`) makes besides the detach's (`DetachCalls`) and `M83DD0`
/// (`PoseToWorldCalls`).
pub trait MountedDetachCalls: DetachCalls + PoseToWorldCalls {
    /// `CCar::WorldCompose` (0x4e6950) with the car as ecx: the point at `point` into the world.
    fn world_compose(&mut self, car: u32, point: u32) -> Vec4;
    /// `E34Quat::Norm` (0x4e4c70) on `quat`: its unit quaternion into `out`.
    fn quat_norm(&mut self, quat: Vec4, out: u32);
}

/// `CMountedRigidBody::StepBig` (0x522100), the mounted body's detach: as `SimFD00`, with its own pose step. The position
/// goes to the world through the car's `WorldCompose`, the orientation through `M83DD0` and `Norm`, and the start pose
/// (+0x330, +0x2a0) takes the new pose; then the detach (`detach_tail`). Returns 1 for a detach, else 0.
pub fn mounted_detach<S: SolidWords + EntityListStore>(
    mem: &mut S,
    this: u32,
    calls: &mut impl MountedDetachCalls,
) -> u32 {
    if mem.word(this + BODY_PARENT) == 0 || mem.list_word(this + BODY_LINK_LIST) == 0 {
        return 0;
    }
    let (owner, before) = (mem.word(this + BODY_OWNER_WORD), pose(mem, this));
    let car = mem.word(this + HINGE_OWNER);
    let position = calls.world_compose(car, this + BODY_POSITION);
    store4(mem, this + BODY_POSITION, position);
    let car = mem.word(this + HINGE_OWNER);
    let turned = calls.quat_mul(car + BODY_ORIENTATION, this + BODY_ORIENTATION);
    calls.quat_norm(turned, this + BODY_ORIENTATION);
    store4(mem, this + BODY_START_POSITION, position);
    let orientation = load4(mem, this + BODY_ORIENTATION);
    store4(mem, this + BODY_START_ORIENTATION, orientation);
    detach_tail(mem, this, owner, before, calls);
    1
}

/// The detach after the pose, shared by `SimFD00` and `CMountedRigidBody::StepBig`: the velocities go to the world, the
/// body leaves its car's list and is filed again in its cell and the physics state, then the detach signal and the
/// body event (kind 3, its after pose read here) are emitted.
fn detach_tail<S: SolidWords + EntityListStore>(
    mem: &mut S,
    this: u32,
    owner: u32,
    before: Pose,
    calls: &mut impl DetachCalls,
) {
    let car = mem.word(this + HINGE_OWNER);
    let linear = calls.to_world_linear(car, this + BODY_LINEAR);
    let car = mem.word(this + HINGE_OWNER);
    let angular = calls.to_world_angular(car, this + BODY_ANGULAR);
    for (at, world) in [(BODY_LINEAR, linear), (BODY_ANGULAR, angular)] {
        let car = mem.word(this + HINGE_OWNER);
        for (k, lane) in (0..).step_by(4).zip([world.x, world.y, world.z]) {
            let lane = hinge_detach::world_lane(f32::from_bits(mem.word(car + at + k)), lane);
            mem.set_word(this + at + k, lane.to_bits());
        }
    }
    file_again(mem, this, calls);
    let signals = crate::exe_view::signal_manager(mem);
    calls.emit_detach(signals + DETACH_SIGNAL, mem.word(this + BODY_OWNER_WORD));
    calls.slot(mem.mem_mut(), this, INIT_PASS_SLOT);
    let event = DetachEvent { owner, before, after: pose(mem, this) };
    let signals = crate::exe_view::signal_manager(mem);
    calls.emit_event(signals + BODY_EVENT_SIGNAL, event);
}

/// The entity's walker marks at `this` (`+0x4` and `+0x20`, each with its serial after it): both get the root identity
/// and its count plus one.
fn init_walker_marks<S: SolidWords>(mem: &mut S, this: u32) {
    let walker = super::frames::identity_root();
    let serial = hinge_detach::next_serial(mem.word(walker + WALKER_COUNT));
    for at in WALKER_MARKS {
        mem.set_word(this + at, walker);
        mem.set_word(this + at + 4, serial);
    }
}

/// The body leaves its car's list and is filed again in its cell and the physics state.
/// The list words (the old list's count, the link) go through the store (held in a step).
fn file_again<S: SolidWords + EntityListStore>(mem: &mut S, this: u32, calls: &mut impl DetachCalls) {
    calls.slot(mem.mem_mut(), this, POST_CONTACT_SLOT);
    calls.clear_accumulators(mem.mem_mut(), this);
    let list = mem.list_word(this + BODY_LINK_LIST);
    if list != 0 {
        mem.set_list_word(list + 8, mem.list_word(list + 8).wrapping_sub(1));
        calls.unlink(mem.mem_mut(), this + BODY_LINK);
    }
    mem.set_word(this + BODY_PARENT, 0);
    mem.set_word(this + HINGE_OWNER, 0);
    calls.slot(mem.mem_mut(), this, BODY_EVENT_SLOT);
    calls.ran_init_walker_marks();
    init_walker_marks(mem, this);
    let (x, y) = (mem.word(this + BODY_POSITION), mem.word(this + BODY_POSITION + 4));
    let grid = crate::exe_view::cell_grid(mem);
    let cell = calls.cell_link_at(mem.mem_mut(), grid, x, y);
    calls.move_to_cell(mem.mem_mut(), this + BODY_CELL_LINK, cell);
    let state = crate::exe_view::physics_state(mem.mem());
    calls.file_in_state(mem.mem_mut(), state, this);
}
