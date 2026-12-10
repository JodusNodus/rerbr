//! The car's and body's forwarders to their members, accessors and small slots, the lights and the state object.

use crate::car_body::body_grid::GridCalls;
use crate::car_body::probe::{self};
use crate::car_body::{self as car, layout};
use crate::math::quat;
use crate::math::vec::Vec4;
use crate::mem::Mem;

use super::car_calls::{probe_scratch, Car, CarVf54};
use super::{on_car_in, Frame};
use crate::car_body::store::CarStore;
use crate::step::collision::BodyCallees;
use crate::step::enter;
use crate::step::entities::Op;
use crate::step::rigid_body::{set_solid_word, VF16_HELPER};
use crate::step::Host;

/// `Collide6000`'s body (the aligned locals below its entry: the frame aligned down to 16 bytes, then 0x58 and two
/// saved registers below it): the scaled direction at +0x30, the origin at +0x20, the edge's out-words at +0x50,
/// +0x1c, +0x40 and +0x18. The grid and the edge enter 28 bytes below the body (the original pushes the six EdgeEdge
/// arguments before its grid call); the hits' grid, with no pushes, 4 bytes below it.
struct Collide6000Host<'a> {
    host: &'a dyn Host,
    mem: Mem,
    body: u32,
}

impl<'a> Collide6000Host<'a> {
    fn new(host: &'a dyn Host, mem: &Mem, entry: u32, _car: u32) -> Self {
        let body = ((entry - 4) & !0xf) - 0x60;
        Collide6000Host { host, mem: mem.clone(), body }
    }
}

impl layout::EdgeProbeCalls for Collide6000Host<'_> {
    fn probe_grid(&mut self, car: u32) -> u32 {
        crate::step::entities::dispatch::entity_grid(self.host, &self.mem, car)
    }

    fn edge_edge(&mut self, grid: u32, dir: Vec4, origin: Vec4) -> u32 {
        let (v40, v50) = (self.body + 0x30, self.body + 0x20);
        dir.store(&mut self.mem, v40);
        origin.store(&mut self.mem, v50);
        let args = [v40, v50, self.body + 0x50, self.body + 0x1c, self.body + 0x40, self.body + 0x18];
        self.host.ran_direct();
        u32::from(crate::step::collision::edge_edge_at(self.host, &mut self.mem, grid, args))
    }

    fn hits_grid(&mut self, car: u32) -> u32 {
        crate::step::entities::dispatch::entity_grid(self.host, &self.mem, car)
    }

    fn take_grid_hits(&mut self, mem: &mut Mem, grid: u32) -> [u8; 2] {
        use crate::collision::store::CollisionStore;
        crate::step::collision::on_collision(self.host, mem, |s| s.take_grid_hit_flags(grid)).map(|b| b as u8)
    }
}

/// `CCar::Vf128x`'s frame: the composed point at -0x1c; the compose and the probe enter at -0x3c, the solid's
/// impulse at -0x50.
const IMPULSE_POINT_BELOW: u32 = 0x1c;
const IMPULSE_CALLS_SP_BELOW: u32 = 0x3c;
const IMPULSE_SOLID_SP_BELOW: u32 = 0x50;

struct Vf128xHost<'a> {
    host: &'a dyn Host,
    mem: Mem,
    frame: u32,
}

impl layout::CarImpulseCalls for Vf128xHost<'_> {
    fn compose_frames(&mut self, entity: u32, a: u32, car: u32) -> Vec4 {
        let out = self.frame - IMPULSE_POINT_BELOW;
        crate::step::entities::op(
            self.host,
            self.frame - IMPULSE_CALLS_SP_BELOW,
            entity,
            Op::ComposeA { src: a, o2: car, out },
        );
        Vec4::load(&self.mem, out)
    }

    fn edge_probe(&mut self, car: u32, point: Vec4) -> [u32; 2] {
        collide6000_at(self.host, &mut self.mem, self.frame - IMPULSE_CALLS_SP_BELOW, car, point)
    }

    fn solid_impulse(&mut self, car: u32, args: [u32; 8]) {
        crate::step::rigid_body::solid_impulse_at(
            self.host,
            &mut self.mem,
            self.frame - IMPULSE_SOLID_SP_BELOW,
            car,
            args,
        );
    }
}

/// `CCar::Clear480` (0x4e58f0) on `car` with `tag`: clear matching hinged slots (car+0x480..) through the held slot
/// ids after the nested SimFD00 decision.
pub(crate) fn clear480_at(host: &dyn Host, mem: &mut Mem, sp: u32, _car: u32, tag: u32) {
    let esp = enter(host, sp);
    let mut scratch = mem.clone();
    // The slots as ids; the detach runs on the bodies' addresses, the clear through the held slot ids.
    let typed = host.typed();
    for i in 0..4 {
        let body = typed.entities.hinged_slot(i).map_or(0, |id| typed.entities.address(id));
        if body == tag && crate::step::entities::sim_fd00_at(host, &mut scratch, esp - 0x10, body) != 0 {
            typed.entities.set_hinged_slot(i, None);
        }
    }
}

fn collide6000_body(host: &dyn Host, mem: &mut Mem, esp: u32, car: u32, dir: Vec4) -> [u32; 2] {
    let mut calls = Collide6000Host::new(host, mem, esp, car);
    layout::edge_probe(mem, car, dir, &mut calls)
}

/// `Collide6000` (0x4e6000) on `car` as the host's call at `sp`: the probe on `dir`, the words for `c` and `b`.
pub(crate) fn collide6000_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, dir: Vec4) -> [u32; 2] {
    let esp = enter(host, sp);
    collide6000_body(host, mem, esp, car, dir)
}

/// `CCar::Vf128x` (0x4e6100) on `car` entered at `entry` with eight words: matrix compose, collision probe and solid
/// impulse dispatch.
pub(crate) fn car_impulse_at(host: &dyn Host, mem: &mut Mem, entry: u32, car: u32, args: [u32; 8]) {
    let mut calls = Vf128xHost { host, mem: mem.clone(), frame: entry };
    layout::car_impulse(mem, car, args, &mut calls);
}

pub(super) const FLOW_OBJECT: u32 = 0x0165fa90;

/// `CCar::Vf40x` (0x4e7fb0) / `CCarBody::Vf40x` (0x4eb960): `helper` on `this`, then slot 17 of `this + at`.
fn helper_then_slot17_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, helper: u32, at: u32) -> u32 {
    let esp = enter(host, sp);
    let host_frame = Frame::new(host, esp);
    if helper == 0x4e1120 {
        crate::step::collision::body_vf40_at(&host_frame, mem, 0, this);
    } else if helper == VF16_HELPER {
        crate::step::rigid_body::vf16_helper_at(&host_frame, mem, this);
    } else {
        host_frame.call(helper, this, &[]);
    }
    let object = this + at;
    let slot = mem.u32(mem.u32(object) + 0x44);
    if slot == 0x4eb6a0 {
        return state_vf44x_at(&host_frame, mem, 0, object);
    }
    if slot == 0x4e33e0 {
        return crate::step::collision::reset_state_at(&host_frame, mem, 0, object);
    }
    match crate::step::trivial(&host_frame, slot, object) {
        Some(_) => 0,
        None => host_frame.call(slot, object, &[]).eax,
    }
}

/// `CCar::Vf40x` (0x4e7fb0): `CSolid::Vf40` and then slot 17 of `+0xa00`.
pub(crate) fn car_vf40x_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) -> u32 {
    helper_then_slot17_at(host, mem, sp, car, VF16_HELPER, 0xa00)
}

/// `CCarBody::Vf40x` (0x4eb960): `CBody::Vf40` (0x4e1120) and then slot 17 of `+0xd0`.
pub(crate) fn body_vf40x_at(host: &dyn Host, mem: &mut Mem, sp: u32, body: u32) -> u32 {
    helper_then_slot17_at(host, mem, sp, body, 0x4e1120, 0xd0)
}

/// `E34Quat::ToQuat` (0x4e4d10): `out = ToQuat(matrix)`, the 3x3 matrix at `matrix` into the quaternion at `out`.
pub(crate) fn to_quat_at(host: &dyn Host, mem: &mut Mem, matrix: u32, out: u32) {
    host.ran_direct();
    let m = crate::step::rigid_body::with_solids(host, mem, |s| {
        std::array::from_fn(|row| {
            std::array::from_fn(|col| crate::store::Raw::f32(s, matrix + 4 * (3 * row + col) as u32))
        })
    });
    let q = quat::to_quat(&m);
    for (k, lane) in [q.x, q.y, q.z, q.w].into_iter().enumerate() {
        set_solid_word(host, mem, out + 4 * k as u32, lane.to_bits());
    }
}

/// The drive member `Vf24x` tail-jumps to, `E39_Nop3860` (0x503860), does nothing and leaves eax 0.
struct Drive<'a>(&'a dyn Host);

impl car::forward::DriveCalls for Drive<'_> {
    fn drive(&mut self, _drive: u32) {
        self.0.ran_direct();
    }
}

/// `CCar::Vf24x` (0x4e58e0): tail-jumps to the drive member at `this+0x4b0` (`E39_Nop3860`).
pub(crate) fn vf24x_at(host: &dyn Host, car: u32) -> u32 {
    host.ran_direct();
    car::forward::forward_to_drive(&mut Drive(host), car);
    0
}

/// `CCar::Vf54x` (0x4e7f90): the E47 scratch reset followed by slot 1 of `m_scratch1690`.
pub(crate) fn reset_scratch_and_dispatch_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) -> u32 {
    let esp = enter(host, sp);
    let host_frame = Frame::new(host, esp);
    let mut calls = CarVf54 { mem: mem.clone(), host: &host_frame, car };
    on_car_in(&host_frame, mem, |m| layout::reset_scratch_and_dispatch(&mut calls, m, car))
        .unwrap_or_else(|_| unreachable!("the host answers every call"))
}

/// `MotionProbe` (0x4e7730, thiscall `(out*)`) on `car`, as the host's call at `sp`: the car's integer surface probe, its
/// `out` word stored; returns eax.
pub(super) fn motion_probe_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, out: u32) -> u32 {
    let esp = enter(host, sp);
    let frame = Frame::new(host, esp);
    let mut calls = Car { mem: mem.clone(), host: &frame, scratch: probe_scratch(esp) };
    let outcome = on_car_in(&frame, mem, |m| probe::motion_probe(&mut calls, m, car));
    mem.set_u32(out, outcome.out());
    outcome.ret()
}

/// `CCarBody::CState::Vf44x` (0x4eb6a0, slot 17): sets the flag, clears the owner's grid over the bounds and copies them
/// to the state.
pub(super) fn state_vf44x_at(host: &dyn Host, mem: &mut Mem, sp: u32, state: u32) -> u32 {
    let esp = enter(host, sp);
    let host_frame = Frame::new(host, esp);
    let mut calls = StateCallees { mem: mem.clone(), host: &host_frame };
    layout::reset_body_grid(&mut calls, mem, state, super::car_calls::scratch_at(esp))
        .expect("the state has no owner (the original faults)")
}

/// The state's calls: the owner's slot 12 (a thiscall through its vtable), `CBody::ClearGrid` and `E01Vec4::CopyFrom`.
struct StateCallees<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl GridCalls for StateCallees<'_> {
    fn grid(&mut self, owner: u32) -> u32 {
        let target = self.mem.u32(self.mem.u32(owner) + 0x30);
        crate::step::call_or_trivial(self.host, 0, target, owner, &[])
    }

    fn clear_grid(&mut self, owner: u32, grid: u32, plus: u32, minus: u32) {
        crate::step::collision::on_collision(self.host, &mut self.mem, |s| {
            crate::collision::layout::clear_grid(&mut BodyCallees(self.host), s, owner, grid, plus, minus)
        });
    }

    fn copy_from(&mut self, dst: u32, src: u32) -> u32 {
        crate::step::collision::copy_vec4(self.host, &mut self.mem, dst, src)
    }
}

/// `CCarBody::Vf9Cx` (0x4eb820): subtracts the body's base from the `n` points at `out`; returns `out`.
pub(super) fn subtract_points_at(host: &dyn Host, mem: &mut Mem, body: u32, out: u32, n: u32) -> u32 {
    assert!(n == 0 || mem.body_base(body).is_some(), "the body's base is null (the original faults)");
    host.ran_direct();
    let mut calls = BodyCalls { mem: mem.clone(), host };
    layout::scatter_points(&mut calls, mem, body, out, n, true);
    out
}

/// The body's slot 0 (`this`'s vtable, offset 0), a getter with no effect on the car.
struct BodyCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl car::body::BodyCalls for BodyCalls<'_> {
    fn entity_name(&mut self, body: u32) {
        let target = self.mem.u32(self.mem.u32(body));
        self.host.call(target, body, &[]);
    }
}

/// `NTweak::CE36SubBlock::Init` (0x4f3e80) on `block`: its port, without the call (as [`crate::step::trivial`]: no reader
/// reads the call's words).
pub(crate) fn init_sub_block(host: &dyn Host, mem: &mut Mem, block: u32) {
    host.ran_direct();
    car::light::sub_block_init(mem, block);
}

/// `CCar::BodyToWorldPair` (0x4e69c0) on `car` with `(a, b)`: `MB560(a, car's slot 12, b)` on the body's slot 12.
pub(crate) fn body_to_world_pair_at(host: &dyn Host, mem: &Mem, car: u32, a: u32, b: u32) {
    let body = mem.body(car);
    assert_ne!(body, 0, "the car has no body (the asm logs)");
    host.ran_direct();
    let slot = |this: u32| mem.u32(mem.u32(this) + 0x30);
    let own = crate::step::call_or_trivial(host, 0, slot(car), car, &[]);
    let receiver = crate::step::call_or_trivial(host, 0, slot(body), body, &[]);
    crate::step::entities::op(host, 0, receiver, Op::Mb560 { a, b: own, c: b });
}
