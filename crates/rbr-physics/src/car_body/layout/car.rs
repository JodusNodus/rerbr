//! `CCar`'s own words: the `CReal` record, the member offsets, the getters and setters the car-body ports read and
//! write, the flow and timer words. `CarStore` is implemented over `CarFields` (`typed.rs`): the car's typed fields
//! through it, the solid's words (pose, velocities, accumulators) through `SolidWords`, every other word on the image.

use super::car_parts::{wheel_list_at, TimeKeeperDiff};
use super::construct::{DEF_DANGEROUS_ACCELERATION, DEF_DRAG_COEFFICIENT, DEF_FRONTAL_AREA};
use super::typed::{cell_dirty_slot, cell_value_slot, slot, CarFields, STEP_MARK_STEERING};
use crate::car_body::helpers::{self, SurfaceBlend};
use crate::car_body::links::{Link, LinkRef, Links, List, ListRef};
use crate::car_body::store::{CarStore, Cell};
use crate::math::quat::Quat;
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::layout::typed::slot as core_slot;
pub use crate::physics_core::layout::PHYSICS_GLOBAL as WORLD;
use crate::rigid_body::layout::SolidWords;
use crate::store::Raw;

/// The vector of four words at `at` through the solids' store: a held solid's where its table names them.
pub(super) fn solid_vec4<S: SolidWords + ?Sized>(s: &S, at: u32) -> Vec4 {
    Vec4::from(s.words::<4>(at).map(f32::from_bits))
}

/// Stores the vector at `at` through the solids' store.
pub(super) fn store_solid_vec4<S: SolidWords + ?Sized>(s: &mut S, at: u32, v: Vec4) {
    s.set_words4(at, [v.x, v.y, v.z, v.w].map(f32::to_bits));
}

/// The first three of the four words at `at` through the solids' store.
fn solid_vec3<S: SolidWords + ?Sized>(s: &S, at: u32) -> Vec3 {
    let [x, y, z] = s.words::<3>(at).map(f32::from_bits);
    Vec3 { x, y, z }
}

/// A `CReal` record (0x10 bytes): the dirty flag at +0x8 (`CBase::SetDirty` writes 1) and the value at +0xc.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Real {
    pub dirty: u32,
    pub value: f32,
}

impl Real {
    pub fn load<R: Raw + ?Sized>(mem: &R, at: u32) -> Self {
        Real { dirty: mem.u32(at + 0x08), value: mem.f32(at + 0x0c) }
    }

    pub fn store<R: Raw + ?Sized>(&self, mem: &mut R, at: u32) {
        mem.set_u32(at + 0x08, self.dirty);
        mem.set_f32(at + 0x0c, self.value);
    }
}

/// Offset of the state object (`CCar::CState`, 0xc70 bytes) in the car: `CCar::StateAtb` returns it.
pub const STATE: u32 = 0xa00;

/// The car's state object address, as `CCar::StateAtb` returns it.
pub fn state_address(car: u32) -> u32 {
    car + STATE
}

/// `CCar` members the car-body ports read and write (rbr-recomp `notes/physics/car-body.md` 2a).
pub const STEP_COUNT: u32 = 0x950;
pub const SNAPSHOT_ON: u32 = 0x9e4;
pub const PARTIAL_CONTACT: u32 = 0x9e8;
pub const WALL_CONTACT: u32 = 0x9ec;
pub const DAMAGE_HANDLER: u32 = 0x9f4;
pub const ANGULAR_VELOCITY: u32 = 0x190;
pub const VELOCITY: u32 = 0x1c0;
pub const STEER_TARGET_RATE: u32 = 0xb1c;
pub const SPEED: u32 = 0x15fc;
pub const SPEED_PRE: u32 = 0x1600;
pub const OVERLOAD_FLAG: u32 = 0x1668;
pub const WALL_PENETRATION: u32 = 0x166c;
pub const OVERRIDE_TIMER: u32 = 0x1670;
pub const STEER_INPUT: u32 = 0x16a4;
pub const GRID_PUSHED: u32 = 0x16a8;
/// The car's force-feedback muted word (+0x1ec).
pub const FFB_MUTED_AT: u32 = 0x1EC;

/// The embedded `E47SolidScratch` member used by `CCar::Vf54x`.
pub fn solid_scratch_at(car: u32) -> u32 {
    car + 0x1690
}

/// The global `E60Flow::M5666b0` answers with when the flow's host object is not uniform.
const DAMAGE_SELECT: u32 = 0x0166_084C;

/// The global whose +0x8e84 word is the flow's mode when the host object is not tagged 0x7b (`E13`'s pointer).
const HOST_GLOBAL: u32 = 0x007D_6128;

/// Where `roll_bar_cell(i, j)` lives.
pub fn roll_bar_cell_at(car: u32, i: u32, j: u32) -> u32 {
    car + 0xa1c + (j + 4 * i) * 0x10
}

/// The CReal of the steering slew (+0xaf0; its value at +0xafc, `m_steerSlew`), which `StepEngine` moves.
pub fn steer_slew_at(car: u32) -> u32 {
    car + 0xaf0
}

/// The CReal of the steering target (+0xb00; its value is the word at +0xb0c, `steer_target`).
pub fn steer_target_at(car: u32) -> u32 {
    car + 0xb00
}

/// The CReal of the rate of `steer_target` (+0xb10; its value is the word at +0xb1c, `steer_target_rate`).
pub fn steer_target_rate_at(car: u32) -> u32 {
    car + 0xb10
}

/// The CReal of the steering torque sum (+0xad0; its value at +0xadc, see `steer_torque_sum`).
pub fn steer_torque_sum_at(car: u32) -> u32 {
    car + 0xad0
}

/// `CCarLightSystem::Attach(flags)` (0x4f1e00)'s words in the flag block at `flags`: +0, +0xc, +0x14, +8, +4, +0x18 and
/// +0x10 set to 1, in the asm's order. The block's pointer (the system's `+0x14`, stored first) is the caller's
/// (`LightPointers::flags`).
pub fn attach_lights<S: CarStore>(mem: &mut S, flags: u32) {
    for off in [0, 0xc, 0x14, 0x8, 0x4, 0x18, 0x10] {
        mem.set_u32(flags + off, 1);
    }
}

/// The link words: next at +0, prev at +4, owner at +8 (`CBodyLink`); zero is no pointer.
fn optional(word: u32) -> Option<u32> {
    (word != 0).then_some(word)
}

impl Links for Mem {
    fn link(&self, at: LinkRef) -> Link {
        let at = at.addr();
        Link {
            next: optional(self.u32(at)).map(LinkRef::new),
            prev: optional(self.u32(at + 4)).map(LinkRef::new),
            owner: optional(self.u32(at + 8)).map(ListRef::new),
        }
    }

    fn set_link(&mut self, at: LinkRef, link: Link) {
        self.set_next(at, link.next);
        self.set_prev(at, link.prev);
        self.set_u32(at.addr() + 8, link.owner.map_or(0, ListRef::addr));
    }

    fn set_next(&mut self, at: LinkRef, next: Option<LinkRef>) {
        self.set_u32(at.addr(), next.map_or(0, LinkRef::addr));
    }

    fn set_prev(&mut self, at: LinkRef, prev: Option<LinkRef>) {
        self.set_u32(at.addr() + 4, prev.map_or(0, LinkRef::addr));
    }

    /// The list head words: first at +0, last at +4, count at +8 (`E34LinkList10`).
    fn list(&self, at: ListRef) -> List {
        let at = at.addr();
        List {
            first: optional(self.u32(at)).map(LinkRef::new),
            last: optional(self.u32(at + 4)).map(LinkRef::new),
            count: self.u32(at + 8),
        }
    }

    fn set_list(&mut self, at: ListRef, list: List) {
        let at = at.addr();
        self.set_u32(at, list.first.map_or(0, LinkRef::addr));
        self.set_u32(at + 4, list.last.map_or(0, LinkRef::addr));
        self.set_u32(at + 8, list.count);
    }
}

/// Where the CReal of `cell` lives (its dirty flag at `+0x8`, its value at `+0xc`).
pub fn cell_at(car: u32, cell: Cell) -> u32 {
    match cell {
        Cell::SteerSlew => steer_slew_at(car),
        Cell::SteerTarget => steer_target_at(car),
        Cell::SteerTargetRate => steer_target_rate_at(car),
        Cell::SteerTorqueSum => steer_torque_sum_at(car),
        Cell::FfbTorque => car + 0xae0,
        Cell::SpeedSum => super::speed_sum_at(car),
        Cell::RollBar(i, j) => roll_bar_cell_at(car, i, j),
    }
}

/// The store: the bodies are the layout's reads and writes, the car's typed fields through `CarFields`.
impl<S: CarFields> CarStore for S {
    fn keeper_word(&self, off: u32) -> Option<u32> {
        CarFields::keeper_word(self, off)
    }

    fn physics_keeper(&self) -> u32 {
        CarFields::physics_keeper(self)
    }

    fn timer_keeper(&self) -> u32 {
        self.core_field(CarFields::world_addr(self), crate::physics_core::layout::typed::slot::timer_keeper)
    }

    /// The CReal of `cell`: its dirty flag and value typed when the car holds them (a cell the
    /// matrix's indices put elsewhere is the image's at its address, header words likewise).
    fn cell(&self, car: u32, cell: Cell) -> Real {
        let at = cell_at(car, cell);
        let value = match cell_value_slot(at.wrapping_sub(car) + 0xc) {
            Some(s) => self.field(car, s),
            None => self.f32(at + 0xc),
        };
        let dirty = match cell_dirty_slot(at.wrapping_sub(car) + 8) {
            Some(s) => self.field(car, s),
            None => self.u32(at + 8),
        };
        Real { dirty, value }
    }

    fn store_cell(&mut self, car: u32, cell: Cell, v: Real) {
        let at = cell_at(car, cell);
        match cell_dirty_slot(at.wrapping_sub(car) + 8) {
            Some(s) => self.set_field(car, s, v.dirty),
            None => self.set_u32(at + 8, v.dirty),
        }
        self.set_cell_value(car, cell, v.value);
    }

    fn set_cell_value(&mut self, car: u32, cell: Cell, v: f32) {
        let at = cell_at(car, cell);
        match cell_value_slot(at.wrapping_sub(car) + 0xc) {
            Some(s) => self.set_field(car, s, v),
            None => self.set_f32(at + 0xc, v),
        }
    }

    /// The step counter (+0x950).
    fn step_count(&self, car: u32) -> u32 {
        self.field(car, slot::step_count)
    }

    fn set_step_count(&mut self, car: u32, n: u32) {
        self.set_field(car, slot::step_count, n);
    }

    /// The mark's timer word (+0x954 + 4 mark), then its steering (+0x974 + 0x20 mark), as the asm stores them.
    fn set_step_mark(&mut self, car: u32, mark: u32, timer_word: u32, steering: u32) {
        let mut timers = self.field(car, slot::step_mark_timers);
        timers[mark as usize] = timer_word;
        self.set_field(car, slot::step_mark_timers, timers);
        self.set_field(car, STEP_MARK_STEERING[mark as usize], steering);
    }

    /// The steering input (+0x16a4), throttle (+0x1694) and brake (+0x1698) words.
    fn keep_controls(&mut self, car: u32, steering: u32, throttle: u32, brake: u32) {
        self.set_field(car, slot::steer_input, f32::from_bits(steering));
        self.set_field(car, slot::throttle, throttle);
        self.set_field(car, slot::brake, brake);
    }

    /// The flag word at +0x9f0.
    fn partial_contact_flag(&self, car: u32) -> u32 {
        self.field(car, slot::partial_contact_flag)
    }

    fn set_partial_contact_flag(&mut self, car: u32, v: u32) {
        self.set_field(car, slot::partial_contact_flag, v);
    }

    /// The countdown at +0x15e4.
    fn respawn_countdown(&self, car: u32) -> f32 {
        self.field(car, slot::respawn_countdown)
    }

    fn set_respawn_countdown(&mut self, car: u32, v: f32) {
        self.set_field(car, slot::respawn_countdown, v);
    }

    /// The words +0x1680 to +0x168c.
    fn clear_assistance_block(&mut self, car: u32) {
        self.set_field(car, slot::assistance_block, [0; 4]);
    }

    fn clear_respawn_vectors(&mut self, car: u32) {
        self.set_field(car, slot::respawn_cleared_0, Vec4::default());
        self.set_field(car, slot::respawn_cleared_1, Vec4::default());
    }

    /// `CCar::Get30` (0x4e67f0): the word at `this + 0x30`, the entity's sort key.
    fn sort_key(&self, car: u32) -> u32 {
        self.field(car, slot::sort_key)
    }

    /// `CCar::Get15F8` (0x4e6770, thiscall, st0): the float at `this + 0x15f8`, the car speed the slip query reads.
    fn forward_speed(&self, car: u32) -> f32 {
        self.field(car, slot::forward_speed)
    }

    /// `E60Flow::M5666b0` (0x5666b0, fastcall, `flow` in ecx): the host object's word at `+0x17854` when its first word is
    /// 0x7b (the `short` compare), else the global `DAMAGE_SELECT`. `MotionProbe` asks it before its probe.
    fn damage_select(&self, flow: u32) -> u32 {
        let host = self.u32(flow + 0xC98);
        if self.u8(host) == 0x7B && self.u8(host + 1) == 0 {
            self.u32(host + 0x17854)
        } else {
            self.u32(DAMAGE_SELECT)
        }
    }

    /// `E60Flow::M566640` (0x566640, thiscall, `flow` in ecx): 1 when the flow holds, else 0. The state word is the host's
    /// +0x17850 when the host's first word is 0x7b (the `short` compare), else the flow's own first word. The flow holds
    /// unless that word is 3 and the mode word (the host's +0x17858, else the global's +0x8e84) is 2 or more.
    fn flow_holds(&self, flow: u32) -> u32 {
        let host = self.u32(flow + 0xC98);
        let tagged = self.u8(host) == 0x7B && self.u8(host + 1) == 0;
        let state = if tagged { self.u32(host + 0x17850) } else { self.u32(flow) };
        if state != 3 {
            return 1;
        }
        let mode = if tagged { self.u32(host + 0x17858) } else { self.u32(self.u32(HOST_GLOBAL) + 0x8E84) };
        u32::from(mode < 2)
    }

    /// The lane word at `+0xa48 + 0x40 * i` (`CCar::GetA48`). Meaning unknown; the drive calls it with `i` 0 and 1.
    fn roll_bar_force(&self, car: u32, i: u32) -> f32 {
        self.cell(car, Cell::RollBar(i, 2)).value
    }

    /// The CReal at +0xad0: its value (+0xadc) is the steered wheels' torque sum (`AddADC`; `notes/ngp.md` "Force feedback").
    fn steer_torque_sum(&self, car: u32) -> Real {
        self.cell(car, Cell::SteerTorqueSum)
    }

    /// The word at +0xb0c (`CCar::GetB0C`): the steering rack position (`notes/ngp.md` "Force feedback").
    fn steer_target(&self, car: u32) -> f32 {
        self.field(car, slot::steer_target)
    }

    /// The word at +0xb1c (`CCar::GetB1C`): the rate of `steer_target`, by `notes/physics.md` "Car body".
    fn steer_target_rate(&self, car: u32) -> f32 {
        self.field(car, slot::steer_target_rate)
    }

    /// The target the slew moves toward (`m_steerInput`, +0x16a4).
    fn steer_input(&self, car: u32) -> f32 {
        self.field(car, slot::steer_input)
    }

    /// The setup word at `def + 0x22c`, `MaxSteeringLock` (the value of the key's CReal at `+0x220`).
    fn max_steering_lock(&self, car: u32) -> f32 {
        self.def_f32(self.def_address(car), 0x22c)
    }

    /// The snapshot flag (+0x9e4, `m_snapshotOn`): `StepEngine` calls `Snap9360` while it is set.
    fn snapshot_on(&self, car: u32) -> bool {
        self.field(car, slot::snapshot_on) != 0
    }

    /// The override timer (+0x1670): while above 0 the filtered steering torque is held at 0 (`CCar::UpdateFfbTorque`).
    fn override_timer(&self, car: u32) -> f32 {
        self.field(car, slot::override_timer)
    }

    /// The car speed (+0x15fc), m/s (rbr-recomp `notes/physics/car-body.md` 2a, inferred).
    fn speed(&self, car: u32) -> f32 {
        self.field(car, slot::speed)
    }

    /// The filtered steering torque, which force feedback reads: the CReal at +0xae0 (its value at +0xaec).
    fn ffb_torque(&self, car: u32) -> Real {
        self.cell(car, Cell::FfbTorque)
    }

    /// The car's setup (`CCar::CDef`) address: the pointer at +0x34.
    fn def_address(&self, car: u32) -> u32 {
        self.def_pointer(car)
    }

    /// The setup word at `def + 0x23c`, `SteeringRackRatio` (the value of the key's CReal at `+0x230`).
    fn steering_rack_ratio(&self, car: u32) -> f32 {
        self.def_f32(self.def_address(car), 0x23c)
    }

    /// The drag coefficient `Cd` (`def + 0x4490`, `notes/physics.md` "Car body": `DragCoefficient`).
    fn drag_coefficient(&self, car: u32) -> f32 {
        self.def_f32(self.def_address(car), DEF_DRAG_COEFFICIENT)
    }

    /// The frontal area `A` (`def + 0x4480`, `notes/physics.md` "Car body": `FrontArea`).
    fn frontal_area(&self, car: u32) -> f32 {
        self.def_f32(self.def_address(car), DEF_FRONTAL_AREA)
    }

    /// The car's velocity (`CCar::m_velocity`, three lanes at +0x1c0).
    fn velocity(&self, car: u32) -> Vec3 {
        solid_vec3(self, car + VELOCITY)
    }

    /// The car's angular velocity (`CCar::m_angularVelocity`, three lanes at +0x190).
    fn angular_velocity(&self, car: u32) -> Vec3 {
        solid_vec3(self, car + ANGULAR_VELOCITY)
    }

    /// The first and fifth lanes of damper `i` (at +0xa28 + 0x40 i and +0x10 more): their difference is its force.
    fn roll_bar_travels(&self, car: u32, i: u32) -> (f32, f32) {
        (self.cell(car, Cell::RollBar(i, 0)).value, self.cell(car, Cell::RollBar(i, 1)).value)
    }

    /// The setup gain of damper `i` (`def + 0x4460 + 0x10 i`).
    fn roll_bar_stiffness(&self, car: u32, i: u32) -> f32 {
        self.def_f32(self.def_address(car), 0x4460 + 0x10 * i)
    }

    /// The three inertia-like words of the def (`def + 0x130 + 4 i`, `CCar::Vf64x`'s divisors; their meaning is open).
    fn local_inverse_inertia(&self, car: u32) -> Vec3 {
        let def = self.def_address(car);
        let [x, y, z] = [0, 4, 8].map(|k| self.def_f32(def, 0x130 + k));
        Vec3 { x, y, z }
    }

    /// The vector at +0x15d0 (`CCar::Vf64x` blends it; its meaning is open). All four lanes are modelled: the blend runs
    /// `mulps` and `addps` over four lanes, and lane 3 comes from the walk's copy of its input's lane 3.
    fn smoothed_vector(&self, car: u32) -> Vec4 {
        self.field(car, slot::smoothed_vector)
    }

    /// Stores the four lanes of the vector at +0x15d0 (`smoothed_vector`).
    fn set_smoothed_vector(&mut self, car: u32, v: Vec4) {
        self.set_field(car, slot::smoothed_vector, v);
    }

    /// The word at +0x16ac (`CCar::Vf64x`): zero or not decides the external call.
    fn graph_2d(&self, car: u32) -> u32 {
        self.field(car, slot::graph_2d)
    }

    /// The world manager's flag word (the physics definition's `+0x160cc`).
    fn manager_flags(&self) -> u32 {
        self.def_u32(self.u32(self.u32(WORLD) + 0x24), 0x160cc)
    }

    /// The keeper's word at +0x160e0 (`CCar::Vf64x` tests bit 0x10 of it).
    fn settings_flags(&self) -> u32 {
        self.keeper_word(0x160e0).unwrap_or_else(|| self.u32(CarFields::physics_keeper(self) + 0x160e0))
    }

    /// The mounted body in slot `i` of the car's four (+0x490 + 4 i), or 0: the held slots while held, else the
    /// image's.
    fn mounted_body(&self, car: u32, i: u32) -> u32 {
        self.word(car + 0x490 + 4 * i)
    }

    /// The brake-wall penetration (`m_wallPenetration`, +0x166c, m): `Sim7AD0` acts only while it is above 0.
    fn wall_penetration(&self, car: u32) -> f32 {
        self.field(car, slot::wall_penetration)
    }

    /// The vector at +0x370, the seed `E46_Get370` returns (`Sim7AD0`'s `ToWorld` input). S70 adds into it.
    fn force_accumulator(&self, car: u32) -> Vec3 {
        solid_vec3(self, car + 0x370)
    }

    /// The inverse mass (`def + 0x16c`, `notes/physics.md` "Car body"): `Sim7AD0` divides by it.
    fn inverse_mass(&self, car: u32) -> f32 {
        self.def_f32(self.def_address(car), 0x16c)
    }

    /// The gravity (`Sim7AD0`'s gust): the world keeper's vector at `+0x160a0 + 0x10`, from the
    /// held def blocks where the lift captured the keeper, else the image's.
    fn gravity(&self) -> Vec3 {
        if let Some(x) = self.keeper_word(0x160b0) {
            let word = |off| self.keeper_word(off).unwrap_or_else(|| panic!("keeper word at {off:#x} not captured"));
            return Vec3 { x: f32::from_bits(x), y: f32::from_bits(word(0x160b4)), z: f32::from_bits(word(0x160b8)) };
        }
        let world = self.u32(WORLD);
        let keeper = self.u32(world + 0x24);
        Vec3::load(self, keeper + 0x160b0)
    }

    /// The time keeper's gate (`CCar::DragAndSpinDamp`): bit 0x4000 of the keeper's word at +0x160f4 or of the world's
    /// word at +0x38. The keeper is the world's pointer at +0x24.
    fn drag_pre_step_gate(&self) -> bool {
        let world = self.world_addr();
        let keeper_word =
            self.keeper_word(0x160f4).unwrap_or_else(|| self.u32(CarFields::physics_keeper(self) + 0x160f4));
        (keeper_word | self.core_field(world, core_slot::drag_flags)) & 0x4000 != 0
    }

    /// The body the car's transform reads (`+0x4a0`, `CCar::Xform6870`). The asm checks it for null first (the assert path).
    fn body(&self, car: u32) -> u32 {
        self.u32(car + 0x4a0)
    }

    /// Stores the body (`+0x4a0`): `Vf150x` makes a wheel the body when its flags say so.
    fn set_body(&mut self, car: u32, wheel: u32) {
        self.set_u32(car + 0x4a0, wheel);
    }

    /// `E19IsState2` (0x499900, fastcall on the replay object at the global 0x893634): 1 when its state word (+0x10) is 2,
    /// else 0.
    fn replay_is_state2(&self, replay: u32) -> u32 {
        u32::from(self.u32(replay + 0x10) == 2)
    }

    /// The world's timer card (`*(world + 0x20)`, the timers' owner).
    fn timer_card(&self) -> u32 {
        self.timer_state()
    }

    /// The timer's double (`*(timer card + 0x20)`: the physics clock), which the timekeeper records and the drive line's
    /// thunk reads.
    fn timer_double(&self) -> f64 {
        self.core_field(self.timer_card(), core_slot::elapsed)
    }

    /// The timer card's word at +0x18 (the physics substep counter; the position payload's last word).
    fn timer_word(&self) -> u32 {
        self.core_field(self.timer_card(), core_slot::step_counter)
    }

    /// The car's position lanes (`car + 0x140`, four words), the start of the position payload.
    fn position_words(&self, car: u32) -> [u32; 4] {
        self.words(car + 0x140)
    }

    /// The timer gap's arguments (`0x4a0290`): the keeper, which is the world's word at +0x40 (`ecx`), and the address of
    /// the timer's double, the card's +0x20 plus 0x20 (pushed).
    fn timer_gap_args(&self) -> (u32, u32) {
        (self.core_field(self.world_addr(), core_slot::timer_keeper), self.timer_state() + 0x20)
    }

    fn time_keeper_diff(&self, keeper: u32, current: u32) -> TimeKeeperDiff {
        let (origin, finish) = self.time_card_words(keeper);
        // `current` is the address of the physics clock (the core's field) as the step passes it.
        let end =
            finish.unwrap_or_else(|| self.core_field(current.wrapping_sub(core_slot::elapsed.at), core_slot::elapsed));
        TimeKeeperDiff { origin, end }
    }

    /// The word at +0x650 of a wheel's object, dereferenced `k` words: `*(wheel + 0x650) + 4 k` (`Vf6cx`'s tests).
    /// Both words through the held stores: the body is a held solid (its link word is the solid's), so
    /// the link comes from the typed state, never the image.
    fn hinged_state_word(&self, wheel: u32, k: u32) -> u32 {
        let at = self.word(wheel + 0x650) + 4 * k;
        CarFields::link_target_word(self, at).unwrap_or_else(|| self.word(at))
    }

    /// The wheel at +0x470 + 4 i (`CCar::m_wheels`), or None when the slot is empty (`GetDir` reads wheels 0 and 1):
    /// the held slots while held, else the image's.
    fn wheel(&self, car: u32, i: u32) -> Option<u32> {
        let wheel = self.word(wheel_list_at(car, i));
        (wheel != 0).then_some(wheel)
    }

    /// The wheel's attach flags (+0x60): the bits `Vf150x` tests.
    fn attach_flags(&self, wheel: u32) -> u32 {
        self.word(wheel + 0x60)
    }

    /// The wheel's def (+0x34, a `CDef`); its slot indices are at +0x4fc and +0x23c.
    fn wheel_def(&self, wheel: u32) -> u32 {
        self.u32(wheel + 0x34)
    }

    /// The hinged list's index in the wheel's def (+0x4fc).
    fn hinged_index(&self, wheel: u32) -> u32 {
        self.u32(self.wheel_def(wheel) + 0x4FC)
    }

    /// The mounted list's index in the wheel's def (+0x23c).
    fn mounted_index(&self, wheel: u32) -> u32 {
        self.u32(self.wheel_def(wheel) + 0x23C)
    }

    /// Stores the wheel's index in the car's wheel list (+0xeb4).
    fn set_wheel_index(&mut self, wheel: u32, i: u32) {
        self.set_u32(wheel + 0xEB4, i);
    }

    /// The grid object the car pushes its edge to (`CCar` +0x64, an `E37GridOps`); zero when there is none.
    fn grid_object(&self, car: u32) -> u32 {
        self.word(car + 0x64)
    }

    /// The grid flag `m_gridPushed` (+0x16a8): nonzero once the car's edge is in the grid (`PushGridEdge` sets it).
    fn grid_pushed(&self, car: u32) -> bool {
        self.field(car, slot::grid_pushed) != 0
    }

    /// Stores the grid flag (`CarStore::grid_pushed`), 1 when set.
    fn set_grid_pushed(&mut self, car: u32, pushed: bool) {
        self.set_field(car, slot::grid_pushed, pushed as u32);
    }

    /// The `+0xebc` word of the wheel at +0x470 + 4 i (`Vf6cx` counts the wheels that are on): the held slots while
    /// held, else the image's.
    fn wheel_contact(&self, car: u32, i: u32) -> u32 {
        self.wheel_on_ground(self.word(wheel_list_at(car, i)))
    }

    /// Stores the brake-wall penetration (+0x166c, `m_wallPenetration`).
    fn set_wall_penetration(&mut self, car: u32, v: f32) {
        self.set_field(car, slot::wall_penetration, v);
    }

    /// The time the wall has been in contact (+0x9ec, `m_tWallContact`).
    fn wall_contact(&self, car: u32) -> f32 {
        self.field(car, slot::wall_contact)
    }

    /// Stores the time the wall has been in contact (+0x9ec).
    fn set_wall_contact(&mut self, car: u32, v: f32) {
        self.set_field(car, slot::wall_contact, v);
    }

    /// The partial-contact time (+0x9e8, `m_tPartialContact`): `Vf6cx` adds the step to it.
    fn partial_contact(&self, car: u32) -> f32 {
        self.field(car, slot::partial_contact)
    }

    /// Stores the partial-contact time (+0x9e8).
    fn set_partial_contact(&mut self, car: u32, v: f32) {
        self.set_field(car, slot::partial_contact, v);
    }

    /// Stores the override timer (+0x1670, `m_tOverride`).
    fn set_override_timer(&mut self, car: u32, v: f32) {
        self.set_field(car, slot::override_timer, v);
    }

    /// The 50g flag (+0x1668, `m_flag50g`).
    fn overload_flag(&self, car: u32) -> bool {
        self.field(car, slot::overload_flag) != 0
    }

    /// The damage handler pointer (+0x9f4): the damage object the car is wired to.
    fn damage_handler(&self, car: u32) -> u32 {
        self.field(car, slot::damage_handler)
    }

    /// The vtable word at `at` (an entity object's `+0x0`): the held entity's where the table holds it.
    fn vtable_word(&self, at: u32) -> u32 {
        CarFields::vtable_word(self, at)
    }

    /// Sets the 50g flag (+0x1668, `m_flag50g`) to 1.
    fn set_overload_flag(&mut self, car: u32) {
        self.set_field(car, slot::overload_flag, 1);
    }

    /// Stores the speed before the update (+0x1600, `m_speedPre`): the hinged bodies read it from
    /// the held state (`CHingedRigidBody::SimCFF0`, the state's +0xc00).
    fn set_speed_pre(&mut self, car: u32, v: f32) {
        self.set_field(car, slot::speed_pre, v);
    }

    /// Stores the speed (+0x15fc, `m_speed`).
    fn set_speed(&mut self, car: u32, v: f32) {
        self.set_field(car, slot::speed, v);
    }

    /// Stores the negated y of the walk of the velocity (+0x15f8; its meaning is open).
    fn set_forward_speed(&mut self, car: u32, v: f32) {
        self.set_field(car, slot::forward_speed, v);
    }

    /// The direction opposite the velocity, four lanes (+0x1610, `m_dirBack`): the hinged bodies copy it by its
    /// address (`SimCFF0`'s `E01Vec4::CopyFrom` of the state's +0xc10), read through the car's typed words.
    fn set_dir_back(&mut self, car: u32, v: Vec4) {
        self.set_field(car, slot::dir_back, v);
    }

    /// The velocity with its fourth lane (+0x1c0, four lanes; `velocity` is the first three).
    fn velocity4(&self, car: u32) -> Vec4 {
        solid_vec4(self, car + VELOCITY)
    }

    /// The three words of the def at +0x230, +0x234, +0x238 (`Vf6cx`'s 50g test squares them).
    fn acceleration(&self, car: u32) -> Vec3 {
        solid_vec3(self, car + 0x230)
    }

    /// The dangerous acceleration (`CDef::m_dangerousAcceleration`, def +0x44b0).
    fn dangerous_acceleration(&self, car: u32) -> f32 {
        self.def_f32(self.def_address(car), DEF_DANGEROUS_ACCELERATION)
    }

    /// Whether the force-feedback output is muted: the car's word at +0x1ec (the gate `CSolid::E43Vf8C`, 0x5293e0, returns on).
    fn ffb_muted(&self, car: u32) -> bool {
        self.word(car + FFB_MUTED_AT) != 0
    }

    /// The setup word at `def + 0x44a0`, `MaxFFTorque` (the value of the key's CReal at `+0x4494`), which `FfbNorm`
    /// divides by.
    fn max_ff_torque(&self, car: u32) -> f32 {
        self.def_f32(self.def_address(car), 0x44A0)
    }

    /// The setup word at `def + 0x24c` (a working name): the gain of the drive's torque term in `Vf6cx`'s position.
    fn eff_wheel_radius(&self, car: u32) -> f32 {
        self.def_f32(self.def_address(car), 0x24C)
    }

    /// The word at +0x15f4 (the position's running value, `Vf6cx` and the payload's `* 0.001`).
    fn speed_sum(&self, car: u32) -> f32 {
        self.field(car, slot::speed_sum)
    }

    /// Stores the running sum at +0x15f4, dirtied (the `CReal` at +0x15e8).
    fn set_speed_sum(&mut self, car: u32, v: f32) {
        let cell = crate::car_body::accessors::set_cell(self.cell(car, Cell::SpeedSum), v);
        self.store_cell(car, Cell::SpeedSum, cell);
    }

    /// The hinged body in slot `i` (+0x480 + 4 i), or 0: the held slots while held, else the image's.
    fn hinged_body(&self, car: u32, i: u32) -> u32 {
        self.word(car + 0x480 + 4 * i)
    }

    /// Clears the hinged body's slot (+0x480 + 4 i) through the held slots.
    fn clear_hinged_body(&mut self, car: u32, i: u32) {
        self.set_word(car + 0x480 + 4 * i, 0);
    }

    /// Clears the mounted body's slot (+0x490 + 4 i) through the held slots.
    fn clear_mounted_body(&mut self, car: u32, i: u32) {
        self.set_word(car + 0x490 + 4 * i, 0);
    }

    /// The car's four wheel pointers (+0x470 to +0x47c): the held slots while held, else the image's
    /// (`CCar::UpdateA720` calls each one).
    fn wheel_pointers(&self, car: u32) -> [u32; 4] {
        std::array::from_fn(|i| self.word(wheel_list_at(car, i as u32)))
    }

    fn wheel_angle(&self, wheel: u32) -> f32 {
        CarFields::wheel_angle(self, wheel)
    }

    fn wheel_travel(&self, wheel: u32) -> f32 {
        CarFields::wheel_travel(self, wheel)
    }

    /// The wheels' rim speeds (|ωR|, m/s): each wheel's speed scale (+0xaa0) times its spin rate (+0xa50).
    fn wheel_speeds(&self, car: u32) -> [f32; 4] {
        use crate::wheel::layout::{SPEED_SCALE, SPIN_RATE};
        std::array::from_fn(|i| {
            let wheel = self.word(wheel_list_at(car, i as u32));
            if wheel == 0 {
                0.0
            } else {
                self.f32(wheel + SPEED_SCALE) * self.f32(wheel + SPIN_RATE)
            }
        })
    }

    /// The object the seed's frame words land in (the car's +0x34).
    fn setup_target(&self, car: u32) -> u32 {
        self.u32(car + 0x34)
    }

    /// The body gate of the point scatters (`CCarBody::Vf9Cx` and `VfA0x`): bit 0x1000 of the keeper's word at +0x160f4 or
    /// of the world's word at +0x38. The keeper is the world's pointer at +0x24, as in `drag_pre_step_gate`.
    fn body_pre_step_gate(&self) -> bool {
        let world = self.world_addr();
        let keeper_word =
            self.keeper_word(0x160f4).unwrap_or_else(|| self.u32(CarFields::physics_keeper(self) + 0x160f4));
        (keeper_word | self.core_field(world, core_slot::drag_flags)) & 0x1000 != 0
    }

    /// The base the scatters add or subtract: the lanes at +0x130 of the object at `body + 0x34`. None when that object's
    /// word at +0x120 is null: the original faults then.
    fn body_base(&self, body: u32) -> Option<Vec3> {
        let def = self.u32(body + 0x34);
        let f = |off| self.def_f32(def, off);
        (self.def_u32(def, 0x120) != 0).then(|| Vec3 { x: f(0x130), y: f(0x134), z: f(0x138) })
    }

    /// The `n` points at `out` (sixteen bytes each, lanes 0 to 3).
    fn load_points(&self, out: u32, n: u32) -> Vec<Vec4> {
        (0..n).map(|i| Vec4::load(self, out + 16 * i)).collect()
    }

    /// Stores lanes 0 to 2 of each point at `out` (lane 3 is not written, as the original).
    fn store_points(&mut self, out: u32, points: &[Vec4]) {
        for (i, p) in points.iter().enumerate() {
            let at = out + 16 * i as u32;
            self.set_f32(at, p.x);
            self.set_f32(at + 4, p.y);
            self.set_f32(at + 8, p.z);
        }
    }

    /// The drive line index at +0x17c, the word the drive line's thunk (`0x50a4f0`) takes.
    fn drive_line_word(&self, car: u32) -> u32 {
        self.word(car + 0x17C)
    }

    /// `E36Triple::MinPick` (0x4f3ec0) on the triple at `at`: the int pair and the float.
    fn dominant_surface(&self, at: u32) -> i32 {
        helpers::dominant_surface(SurfaceBlend {
            first: self.u32(at) as i32,
            second: self.u32(at + 4) as i32,
            weight: self.f32(at + 8),
        })
    }

    fn load_quat(&self, at: u32) -> Quat {
        let Vec4 { x, y, z, w } = solid_vec4(self, at);
        Quat { x, y, z, w }
    }

    fn store_quat(&mut self, at: u32, q: Quat) {
        store_solid_vec4(self, at, Vec4 { x: q.x, y: q.y, z: q.z, w: q.w });
    }

    fn zero_vec4(&mut self, at: u32) {
        store_solid_vec4(self, at, Vec4::default());
    }
}
