//! A hinged body's impulse on its car (`SimF350`) and the detach of a hinged or mounted body from its car (`SimDA60`,
//! `SimFD00`, `CMountedRigidBody::StepBig`). The detaches run on the solids' store (`SolidWords`): the body's and the
//! car's pose and velocities are their solids' words, held over a step.

use super::hinge_state::HINGE_OWNER;
use crate::entities::layout::ROOT_IDENTITY;
use crate::entities::{hinge_detach, hinge_impulse};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core;
use crate::physics_core::layout::{CELL_GRID_GLOBAL, INIT_PASS_SLOT, POST_CONTACT_SLOT, SIGNAL_MANAGER};
use crate::rigid_body::layout::SolidWords;

/// The original callees of the impulse (`CHingedRigidBody::SimF350`), at their entry stack pointers.
///
/// The impl holds the impulse's frame; the car calls enter at the original's depths, and the exclusion
/// (`E43_ExclA060`, a leaf run as the port) takes no stack pointer.
pub trait ImpulseCalls {
    /// `CCar::ToWorld` (0x4e68e0) of the hinge pose through the car: the hinge axis, four floats.
    fn xform(&mut self, car: u32, pose: u32) -> Vec4;
    /// The constructor (0x52f090) of the frame's `-0x10` scratch: no values, kept for the call's placement.
    fn construct(&mut self);
    /// `CFloat3::Scale` (0x473cd0) of the axis by the axial impulse: the scaled axis.
    fn scale(&mut self, vector: Vec4, scalar: f32) -> Vec4;
    /// The car's slot 0x128 with the impulse at `point`, the scaled axis and the magnitude: the hinge's axial part
    /// to the car.
    fn car_impulse(&mut self, car: u32, point: u32, scaled: Vec4, arg4: u32, magnitude: f32, arg7: u32);
    fn clear_car(&mut self, car: u32, body: u32);
    fn exclude(&mut self, body: u32, car: u32);
}

/// The owned-car path of `CHingedRigidBody::SimF350` (0x51f350): an impulse at a point changes the hinge rate by its
/// torque about the hinge axis over the hinge inertia, and its clamped axial part goes to the car; a clamped impulse
/// breaks the hinge (the link cleared, the body cleared from the car and excluded from it). Host calls and local buffers
/// use the original's aligned frame base, which is `(entry_esp - 4) & !0xf`. On the solids' store: the hinge rate and
/// the hinge point are the body's held words.
pub fn apply_impulse_owned<S: SolidWords>(
    mem: &mut S,
    this: u32,
    args: [u32; 8],
    calls: &mut impl ImpulseCalls,
) {
    let load = |mem: &S, at: u32| Vec4::from(mem.words::<4>(at).map(f32::from_bits));
    let car = mem.u32(this + 0x3d0);
    let def = mem.u32(this + 0x34);
    let t = calls.xform(car, def + 0x2c0);

    let point = args[0];
    let impulse = args[1];
    let p = load(mem, point);
    let b = load(mem, impulse);
    let origin = load(mem, this + 0x5c0);
    let arm = Vec3 { x: p.x - origin.x, y: p.y - origin.y, z: p.z - origin.z };
    let cross = arm.cross3(b.xyz());
    let c = cross.extend(0.0);
    let projection = hinge_impulse::torque_about_axis(t, c);
    let denominator = mem.f32(def + 0x4bc);
    calls.construct();
    let rate = mem.f32(this + 0x40c) + projection / denominator;
    mem.set_f32(this + 0x40c, rate);

    let dot_impulse = load(mem, impulse);
    let dot = dot_impulse.z * t.z + dot_impulse.y * t.y;
    let dot = dot + dot_impulse.x * t.x;
    let (dot, clamped) = hinge_impulse::clamp_axial_impulse(dot, mem.f32(0x731d00), mem.f32(0x73d3bc));
    let scaled = calls.scale(t, dot);

    if mem.u32(def + 0x50c) == 0 {
        let passed_dot = hinge_impulse::car_magnitude(dot);
        calls.car_impulse(mem.u32(this + 0x3d0), point, scaled, args[4], passed_dot, args[7]);
    }
    if clamped && mem.u32(def + 0x50c) == 0 {
        let link = mem.u32(this + 0x650);
        mem.set_u32(link, 0);
        mem.set_u32(link + 4, 0);
        calls.clear_car(car, this);
        calls.exclude(this, car);
    }
}

/// The detach signal (`CMultiSignal1<CSigDetachFromParent>`) and the body event signal in the signal object.
const DETACH_SIGNAL: u32 = 0xba58;
const BODY_EVENT_SIGNAL: u32 = 0xec98;
/// The physics object's `CState`.
const PHYSICS_STATE: u32 = 0x20;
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
    mem.set_words4(at, [v.x.to_bits(), v.y.to_bits(), v.z.to_bits(), v.w.to_bits()]);
}

/// A detach body event (kind 3): the owner, the pose before the detach and the pose after it.
#[derive(Clone, Copy, Debug)]
pub struct DetachEvent {
    pub owner: u32,
    pub before_position: Vec4,
    pub before_orientation: Vec4,
    pub after_position: Vec4,
    pub after_orientation: Vec4,
}

/// The original callees of the pose to the world (`CHingedRigidBody::SimDA60`). The impl holds the pose frame, which
/// places each call at the original's depth.
pub trait PoseToWorldCalls {
    /// `E33Mat34::ComposeA` (0x51b4c0) of the body position through the car: the position in the world.
    fn compose_a(&mut self, car: u32, src: u32, o2: u32) -> Vec4;
    /// `E15Shell::M83DD0` (0x483dd0) of the body orientation through the car's: the orientation in the world.
    /// Both are held addresses; the impl calls at the original's depth.
    fn quat_mul_da60(&mut self, car_orient: u32, body_orient: u32) -> Vec4;
}

/// `CHingedRigidBody::SimDA60` (0x51da60): the body's position and orientation go to the world through its car, and the
/// start pose takes them.
pub fn pose_to_world<S: SolidWords>(mem: &mut S, this: u32, calls: &mut impl PoseToWorldCalls) {
    let walker = mem.word(ROOT_IDENTITY);
    let car = mem.word(this + HINGE_OWNER);
    store4(mem, this + BODY_POSITION, calls.compose_a(car, this + BODY_POSITION, walker));
    let car = mem.word(this + HINGE_OWNER);
    store4(
        mem,
        this + BODY_ORIENTATION,
        calls.quat_mul_da60(car + BODY_ORIENTATION, this + BODY_ORIENTATION),
    );
    let pos = mem.words::<4>(this + BODY_POSITION);
    mem.set_words4(this + BODY_START_POSITION, pos);
    let orient = mem.words::<4>(this + BODY_ORIENTATION);
    mem.set_words4(this + BODY_START_ORIENTATION, orient);
}

/// The original callees of the detach (`CHingedRigidBody::SimFD00`). The impl holds the detach frame, which
/// places each call at the original's depth.
pub trait DetachCalls {
    /// `CHingedRigidBody::SimDA60` (0x51da60). The impl holds the detach
    /// frame; the pose enters at its original depth.
    fn pose_to_world(&mut self, mem: &mut Mem, body: u32);
    /// `CCar::ToWorld` (0x4e68e0) of the linear velocity through the car: the velocity in the world.
    fn to_world_linear(&mut self, car: u32, local: u32) -> Vec4;
    /// `CCar::ToWorld` (0x4e68e0) of the angular velocity through the car: the velocity in the world.
    fn to_world_angular(&mut self, car: u32, local: u32) -> Vec4;
    /// The body's virtual slot at `slot` (no arguments).
    fn slot(&mut self, mem: &mut Mem, body: u32, slot: u32);
    /// `CSolid::E43ClearAcc` (0x529e60).
    fn clear_accumulators(&mut self, mem: &mut Mem, body: u32);
    /// `E34Link10::UnlinkA` (0x4e41a0) on the body's entity link.
    fn unlink(&mut self, mem: &mut Mem, link: u32);
    /// `CEntity::E43_InitBD0` (0x519bd0).
    fn init_walker_marks(&mut self, mem: &mut Mem, body: u32);
    /// `CCellGrid::LookupTwin` (0x4e03b0) at the position's x and y words: returns the cell.
    fn cell_link_at(&mut self, mem: &mut Mem, grid: u32, x: u32, y: u32) -> u32;
    /// The cell move (0x4faeb0, cdecl).
    fn move_to_cell(&mut self, mem: &mut Mem, link: u32, cell: u32);
    /// `CPhysics::CState::RegWall` (0x5263d0).
    fn file_in_state(&mut self, mem: &mut Mem, state: u32, body: u32);
    /// `CMultiSignal1<CSigDetachFromParent>::Emit` (0x51f580) of `SimFD00`'s payload (its `+0x10` word).
    fn emit_detach_fd00(&mut self, signal: u32, payload: u32);
    /// `CMultiSignal1<CSigDetachFromParent>::Emit` (0x51f580) of `StepBig`'s payload (its `+0x18` word).
    fn emit_detach_big(&mut self, signal: u32, payload: u32);
    /// `CMultiSignal1<CSigMrRBodyEvent>::Emit` (0x51f7c0) of `SimFD00`'s event (its `+0x40` words).
    fn emit_event_fd00(&mut self, signal: u32, event: DetachEvent);
    /// `CMultiSignal1<CSigMrRBodyEvent>::Emit` (0x51f7c0) of `StepBig`'s event (its `+0x60` words).
    fn emit_event_big(&mut self, signal: u32, event: DetachEvent);
}

/// `CHingedRigidBody::SimFD00` (0x51fd00), the detach: a body with a parent and an entity list leaves its car. Its pose
/// and velocities go to the world, it leaves the car's list and is filed again in its cell and the physics state, and the
/// detach signal and a body event (kind 3, before and after) are emitted. Returns 1 for a detach, else 0.
pub fn detach_from_car<S: SolidWords>(mem: &mut S, this: u32, calls: &mut impl DetachCalls) -> u32 {
    if mem.word(this + BODY_PARENT) == 0 || mem.word(this + BODY_LINK_LIST) == 0 {
        return 0;
    }
    let before_position = load4(mem, this + BODY_POSITION);
    let before_orientation = load4(mem, this + BODY_ORIENTATION);
    calls.pose_to_world(mem.mem_mut(), this);
    detach_tail_fd00(
        mem,
        this,
        DetachEvent {
            owner: mem.word(this + BODY_OWNER_WORD),
            before_position,
            before_orientation,
            after_position: load4(mem, this + BODY_POSITION),
            after_orientation: load4(mem, this + BODY_ORIENTATION),
        },
        calls,
    );
    1
}

/// The calls the mounted detach (`CMountedRigidBody::StepBig`) makes besides the detach's (`DetachCalls`) and `M83DD0`
/// (`PoseToWorldCalls`). The impl holds the mounted frame, which places each call at the original's depth.
pub trait MountedDetachCalls: DetachCalls + PoseToWorldCalls {
    /// `CCar::WorldCompose` (0x4e6950) of the body position through the car: the position in the world.
    fn world_compose(&mut self, car: u32, point: u32) -> Vec4;
    /// `E15Shell::M83DD0` (0x483dd0) of the body orientation through the car's: the turned orientation.
    fn quat_mul_big(&mut self, car_orient: u32, body_orient: u32) -> Vec4;
    /// `E34Quat::Norm` (0x4e4c70) of the turned orientation into the body: no values, kept for the call's placement.
    /// The impl calls at the original's depth with the frame's turned orientation and the body's address.
    fn quat_norm(&mut self, body_orient: u32, quat: Vec4);
}

/// `CMountedRigidBody::StepBig` (0x522100), the mounted body's detach: as `SimFD00`, with its own pose step. The position
/// goes to the world through the car's `WorldCompose`, the orientation through `M83DD0` and `Norm`, and the start pose
/// (+0x330, +0x2a0) takes the new pose; then the detach. Returns 1 for a detach, else 0.
pub fn mounted_detach<S: SolidWords>(mem: &mut S, this: u32, calls: &mut impl MountedDetachCalls) -> u32 {
    if mem.word(this + BODY_PARENT) == 0 || mem.word(this + BODY_LINK_LIST) == 0 {
        return 0;
    }
    let before_position = load4(mem, this + BODY_POSITION);
    let before_orientation = load4(mem, this + BODY_ORIENTATION);
    let car = mem.word(this + HINGE_OWNER);
    store4(mem, this + BODY_POSITION, calls.world_compose(car, this + BODY_POSITION));
    let car = mem.word(this + HINGE_OWNER);
    let turned = calls.quat_mul_big(car + BODY_ORIENTATION, this + BODY_ORIENTATION);
    calls.quat_norm(this + BODY_ORIENTATION, turned);
    let pos = mem.words::<4>(this + BODY_POSITION);
    mem.set_words4(this + BODY_START_POSITION, pos);
    let orient = mem.words::<4>(this + BODY_ORIENTATION);
    mem.set_words4(this + BODY_START_ORIENTATION, orient);
    detach_tail_big(
        mem,
        this,
        DetachEvent {
            owner: mem.word(this + BODY_OWNER_WORD),
            before_position,
            before_orientation,
            after_position: load4(mem, this + BODY_POSITION),
            after_orientation: load4(mem, this + BODY_ORIENTATION),
        },
        calls,
    );
    1
}

/// The velocities into the world, on the solids' store: the linear and the angular go through the car, and the
/// body's lanes take the car's lanes plus the world's.
fn world_velocities<S: SolidWords>(mem: &mut S, this: u32, calls: &mut impl DetachCalls) {
    let car = mem.word(this + HINGE_OWNER);
    let linear = calls.to_world_linear(car, this + BODY_LINEAR);
    let car = mem.word(this + HINGE_OWNER);
    let angular = calls.to_world_angular(car, this + BODY_ANGULAR);
    for (at, world) in [(BODY_LINEAR, linear), (BODY_ANGULAR, angular)] {
        let car = mem.word(this + HINGE_OWNER);
        let lanes = [world.x.to_bits(), world.y.to_bits(), world.z.to_bits()];
        for k in 0..3u32 {
            let lane = hinge_detach::world_lane(
                f32::from_bits(mem.word(car + at + 4 * k)),
                f32::from_bits(lanes[k as usize]),
            );
            mem.set_word(this + at + 4 * k, lane.to_bits());
        }
    }
}

/// The body leaves its car's list and is filed again in its cell and the physics state.
fn file_again<S: SolidWords>(mem: &mut S, this: u32, calls: &mut impl DetachCalls) {
    calls.slot(mem.mem_mut(), this, POST_CONTACT_SLOT);
    calls.clear_accumulators(mem.mem_mut(), this);
    let list = mem.word(this + BODY_LINK_LIST);
    if list != 0 {
        mem.set_word(list + 8, mem.word(list + 8).wrapping_sub(1));
        calls.unlink(mem.mem_mut(), this + BODY_LINK);
    }
    mem.set_word(this + BODY_PARENT, 0);
    mem.set_word(this + HINGE_OWNER, 0);
    calls.slot(mem.mem_mut(), this, BODY_EVENT_SLOT);
    calls.init_walker_marks(mem.mem_mut(), this);
    let (x, y) = (mem.word(this + BODY_POSITION), mem.word(this + BODY_POSITION + 4));
    let grid = mem.word(CELL_GRID_GLOBAL);
    let cell = calls.cell_link_at(mem.mem_mut(), grid, x, y);
    calls.move_to_cell(mem.mem_mut(), this + BODY_CELL_LINK, cell);
    let state = mem.word(physics_core::layout::physics(mem.mem()) + PHYSICS_STATE);
    calls.file_in_state(mem.mem_mut(), state, this);
}

/// The detach after the pose for `SimFD00`: the velocities, the filing, the detach signal (its `+0x10` payload) and
/// the body event (its `+0x40` words).
fn detach_tail_fd00<S: SolidWords>(mem: &mut S, this: u32, event: DetachEvent, calls: &mut impl DetachCalls) {
    world_velocities(mem, this, calls);
    file_again(mem, this, calls);
    let signals = mem.word(SIGNAL_MANAGER);
    calls.emit_detach_fd00(signals + DETACH_SIGNAL, mem.word(this + BODY_OWNER_WORD));
    calls.slot(mem.mem_mut(), this, INIT_PASS_SLOT);
    let signals = mem.word(SIGNAL_MANAGER);
    calls.emit_event_fd00(signals + BODY_EVENT_SIGNAL, event);
}

/// The detach after the pose for `StepBig`: as `SimFD00`, with the payload at `+0x18` and the event at `+0x60`.
fn detach_tail_big<S: SolidWords>(mem: &mut S, this: u32, event: DetachEvent, calls: &mut impl DetachCalls) {
    world_velocities(mem, this, calls);
    file_again(mem, this, calls);
    let signals = mem.word(SIGNAL_MANAGER);
    calls.emit_detach_big(signals + DETACH_SIGNAL, mem.word(this + BODY_OWNER_WORD));
    calls.slot(mem.mem_mut(), this, INIT_PASS_SLOT);
    let signals = mem.word(SIGNAL_MANAGER);
    calls.emit_event_big(signals + BODY_EVENT_SIGNAL, event);
}
