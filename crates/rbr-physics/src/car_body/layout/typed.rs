//! The car's typed state on the image (`notes/physics.md` "Store seam"): the `CCar`'s own words that only the car's
//! functions read and write during a step ([`CarState`], one [`Slot`] per field), their access ([`CarFields`]: `Mem`'s
//! on the image, [`CarView`]'s on the held state), the car in typed storage ([`CarOwn`]). The solid's
//! words (`< +0x470`: pose, velocities, accumulators) are the solids' ([`SolidWords`], held with
//! [`CarView::with_solids`]); the pointers, the parts (drive, engine, VCU scratch, lights, passenger), the value cells'
//! headers (`SetDirty`) and every word another subsystem reads or writes at its address stay in the
//! image (the damage handler object is held whole, [`super::DamageHandlerOwn`]).

use std::cell::RefCell;
use std::ops::Range;

use crate::engine_driveline::layout::DamageOptions;
use crate::entities::layout::Entities;
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::physics_core::layout::typed::{Core, CoreFields, Slot as CoreSlot};
use crate::rigid_body::layout::{HeldSolid, SolidWords};
use crate::store::defs::Defs;
use crate::store::{Object, Raw, Value};
use crate::wheel::layout::{slot as wheel_slot, CarWheels};

/// A field of [`CarState`]: its offset in the car (the image's word) and its place in the typed state.
pub struct Slot<T> {
    pub at: u32,
    get: fn(&CarState) -> T,
    set: fn(&mut CarState, T),
}

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Slot<T> {}

/// `object!` with a [`Slot`] per field (`slot::field`), as the wheel's state.
macro_rules! car_state {
    (
        $(#[$meta:meta])*
        pub struct $name:ident, size $size:literal {
            $( $(#[$fmeta:meta])* $field:ident @ $at:literal : $ty:ty ),* $(,)?
        }
    ) => {
        crate::object! {
            $(#[$meta])*
            pub struct $name, size $size {
                $( $(#[$fmeta])* $field @ $at : $ty, )*
            }
        }

        /// The slots of [`CarState`], one per field, named as the field.
        #[allow(non_upper_case_globals)]
        pub mod slot {
            use super::*;
            $( pub const $field: Slot<$ty> = Slot { at: $at, get: |c| c.$field, set: |c, v| c.$field = v }; )*
        }
    };
}

car_state! {
    /// The car's typed state (names by use, `CarStore`): the controls step's counter, marks and kept controls, the
    /// contact timers and flags, the value cells' values (their headers stay in the image), the smoothed vector, the
    /// speeds and direction the step stores, the respawn countdown and the assistance block. Offsets are the car's.
    #[derive(Default)]
    pub struct CarState, size 0x1d60 {
        /// The entity sort key (`CCar::Get30`'s word at +0x30).
        sort_key @ 0x30: u32,
        /// `CCar::Vf4xx`'s downforce outputs (+0x4a4): the speed ratio squared and the front and rear forces.
        aero @ 0x4a4: [f32; 3],
        /// The passenger object's host and step-host pointers (+0x8b0 + 0x14/+0x40), constants the
        /// core store reads by address through this view.
        passenger_host @ 0x8c4: u32,
        /// The passenger's velocity row (+0x8b0 + 0x30): the step's walk writes it, the spring and the pull read it.
        passenger_velocity @ 0x8e0: Vec4,
        passenger_step_host @ 0x8f0: u32,
        /// The control update's step counter and, at its first four thousand-step marks, the timer word and the
        /// payload's steering.
        step_count @ 0x950: u32,
        step_mark_timers @ 0x954: [u32; 4],
        step_mark_steering_0 @ 0x974: u32,
        step_mark_steering_1 @ 0x994: u32,
        step_mark_steering_2 @ 0x9b4: u32,
        step_mark_steering_3 @ 0x9d4: u32,
        /// The snapshot flag, the partial and wall contact times, the partial-contact flag.
        snapshot_on @ 0x9e4: u32,
        partial_contact @ 0x9e8: f32,
        wall_contact @ 0x9ec: f32,
        partial_contact_flag @ 0x9f0: u32,
        /// The damage handler pointer (+0x9f4): the damage object the car is wired to.
        damage_handler @ 0x9f4: u32,
        /// The anti-roll bars' matrix cells `(i, j)` (dirty word then value, `+0xa24 + 0x10 (j + 4 i)`).
        roll_bar_0_0_dirty @ 0xa24: u32,
        roll_bar_0_0 @ 0xa28: f32,
        roll_bar_0_1_dirty @ 0xa34: u32,
        roll_bar_0_1 @ 0xa38: f32,
        roll_bar_0_2_dirty @ 0xa44: u32,
        roll_bar_0_2 @ 0xa48: f32,
        roll_bar_0_3_dirty @ 0xa54: u32,
        roll_bar_0_3 @ 0xa58: f32,
        roll_bar_1_0_dirty @ 0xa64: u32,
        roll_bar_1_0 @ 0xa68: f32,
        roll_bar_1_1_dirty @ 0xa74: u32,
        roll_bar_1_1 @ 0xa78: f32,
        roll_bar_1_2_dirty @ 0xa84: u32,
        roll_bar_1_2 @ 0xa88: f32,
        roll_bar_1_3_dirty @ 0xa94: u32,
        roll_bar_1_3 @ 0xa98: f32,
        /// The two vectors the respawn zeroes (`CCar::Vf180`); nothing the port runs reads them.
        respawn_cleared_0 @ 0xaa0: Vec4,
        respawn_cleared_1 @ 0xac0: Vec4,
        /// The steered wheels' torque sum, the filtered steering torque, the steering slew, target and target rate
        /// cells (dirty word then value each).
        steer_torque_sum_dirty @ 0xad8: u32,
        steer_torque_sum @ 0xadc: f32,
        ffb_torque_dirty @ 0xae8: u32,
        ffb_torque @ 0xaec: f32,
        // 0xaf8 (the steer-slew cell's dirty word) is the drive's transfer slot (`state - 0x98`): one word, held there.
        steer_slew @ 0xafc: f32,
        steer_target_dirty @ 0xb08: u32,
        steer_target @ 0xb0c: f32,
        steer_target_rate_dirty @ 0xb18: u32,
        steer_target_rate @ 0xb1c: f32,
        /// The light state's brake and neutral tweaks (`CCarLightSystem::CState` + 0x50 and + 0x60): dirty word, value.
        brake_light_dirty @ 0x1428: u32,
        brake_light @ 0x142c: u32,
        neutral_light_dirty @ 0x1438: u32,
        neutral_light @ 0x143c: u32,
        /// The passenger host's spring rows (the host at +0x1450): the rate, its target (the pull's rate vector), the
        /// offset and its target (the pull's offset vector).
        host_rate @ 0x1470: Vec4,
        host_rate_target @ 0x1490: Vec4,
        host_offset @ 0x14c0: Vec4,
        host_offset_target @ 0x14e0: Vec4,
        smoothed_vector @ 0x15d0: Vec4,
        respawn_countdown @ 0x15e4: f32,
        /// The speed sum's cell (dirty word then value).
        speed_sum_dirty @ 0x15f0: u32,
        speed_sum @ 0x15f4: f32,
        forward_speed @ 0x15f8: f32,
        speed @ 0x15fc: f32,
        /// The speed before the update (+0x1600, `m_speedPre`): the hinged slip reads it through the
        /// car's held state (its state object's +0xc00), never the image's stale copy.
        speed_pre @ 0x1600: f32,
        /// The direction opposite the velocity (+0x1610, `m_dirBack`): the hinged bodies copy it by its address.
        dir_back @ 0x1610: Vec4,
        overload_flag @ 0x1668: u32,
        wall_penetration @ 0x166c: f32,
        override_timer @ 0x1670: f32,
        /// The four words the outside assistance clears.
        assistance_block @ 0x1680: [u32; 4],
        /// The kept throttle and brake words and the steering input (the payload's words).
        throttle @ 0x1694: u32,
        brake @ 0x1698: u32,
        steer_input @ 0x16a4: f32,
        grid_pushed @ 0x16a8: u32,
        /// The graph word at +0x16ac (`CCar::Vf64x`): nonzero decides the graph call.
        graph_2d @ 0x16ac: u32,
    }
}

/// The slots of the step marks' steering, by mark.
pub const STEP_MARK_STEERING: [Slot<u32>; 4] =
    [slot::step_mark_steering_0, slot::step_mark_steering_1, slot::step_mark_steering_2, slot::step_mark_steering_3];

/// The slots of the value cells, typed: an offset of one of them (a cell's value, its real's `+0xc`) is typed, any
/// other cell value stays the image's.
const CELL_VALUES: [Slot<f32>; 14] = [
    slot::roll_bar_0_0,
    slot::roll_bar_0_1,
    slot::roll_bar_0_2,
    slot::roll_bar_0_3,
    slot::roll_bar_1_0,
    slot::roll_bar_1_1,
    slot::roll_bar_1_2,
    slot::roll_bar_1_3,
    slot::steer_torque_sum,
    slot::ffb_torque,
    slot::steer_slew,
    slot::steer_target,
    slot::steer_target_rate,
    slot::speed_sum,
];

/// The slots of the value cells' dirty words, typed like their values (a cell's real: header, dirty, value).
const CELL_DIRTIES: [Slot<u32>; 15] = [
    slot::roll_bar_0_0_dirty,
    slot::roll_bar_0_1_dirty,
    slot::roll_bar_0_2_dirty,
    slot::roll_bar_0_3_dirty,
    slot::roll_bar_1_0_dirty,
    slot::roll_bar_1_1_dirty,
    slot::roll_bar_1_2_dirty,
    slot::roll_bar_1_3_dirty,
    slot::steer_torque_sum_dirty,
    slot::ffb_torque_dirty,
    slot::steer_target_dirty,
    slot::steer_target_rate_dirty,
    slot::speed_sum_dirty,
    slot::brake_light_dirty,
    slot::neutral_light_dirty,
];

/// The typed slot of the cell dirty word at `offset` in the car, if it is one.
pub fn cell_dirty_slot(offset: u32) -> Option<Slot<u32>> {
    CELL_DIRTIES.into_iter().find(|s| s.at == offset)
}

/// The typed slot of the cell value at `offset` in the car, if it is one.
pub fn cell_value_slot(offset: u32) -> Option<Slot<f32>> {
    CELL_VALUES.into_iter().find(|s| s.at == offset)
}

/// The car's typed fields and the wheels' ground flags as a store finds them: `Mem` on the image (the per-call path),
/// [`CarView`] on the step's held state. `CarStore` is implemented over it (`car.rs`); the physics core's fields it reads
/// (the clock and the substep counter) are the core's (`CoreFields`).
pub trait CarFields: CoreFields {
    /// The physics definition's tail words where a store holds them (the held definitions'
    /// `PhysicsDef`); `None` reads the image's keeper chain.
    fn keeper_gravity(&self) -> Option<crate::math::vec::Vec3> {
        None
    }
    /// The keeper's debug flags word (`+0x160e0`) where held; `None` reads the image's.
    fn keeper_debug_flags(&self) -> Option<u32> {
        None
    }
    /// The keeper's log and drag-gate flags word (`+0x160f4`) where held; `None` reads the image's.
    fn keeper_log_flags(&self) -> Option<u32> {
        None
    }
    /// The keeper's `MaxTimeStep` (`+0x1608c`) where held; `None` reads the image's.
    fn keeper_max_time_step(&self) -> Option<f32> {
        None
    }
    /// The physics definition's step flags (`+0x160cc`) where held; the image chain's by default.
    fn def_step_flags(&self) -> u32 {
        self.u32(self.u32(crate::car_body::layout::WORLD) + 0x24 + 0x160cc)
    }

    /// The hinge link target's word at `at` where a store holds the targets; `None` reads the image's.
    fn link_target_word(&self, _at: u32) -> Option<u32> {
        None
    }

    /// The time card's origin double and finish time where set, at the card of `keeper` (through
    /// the keeper's card pointer): the image's where a store holds no typed keeper.
    fn time_card_words(&self, keeper: u32) -> (f64, Option<f64>) {
        let card = self.u32(keeper + 4);
        let at = |off: u32| f64::from_bits(u64::from(self.u32(card + off)) | u64::from(self.u32(card + off + 4)) << 32);
        (at(0x38), (self.u32(card + 0x58) != 0).then(|| at(0x50)))
    }

    /// The physics object's address (the world), where a store lifted it; 0 reads it on the image.
    /// The default chases the physics global.
    fn world_addr(&self) -> u32 {
        crate::exe_view::physics(self)
    }

    /// The physics definition keeper's address (the world's +0x24 word): the lifted one where a
    /// store has it, else the chase. (Not the time keeper's, at +0x40: a different object.)
    fn physics_keeper(&self) -> u32 {
        if self.world_addr() != 0 {
            crate::exe_view::keeper(self)
        } else {
            0
        }
    }

    /// The physics state's address (the timer card): the held core's where a store holds it, else
    /// the world's +0x20 word.
    fn timer_state(&self) -> u32 {
        if self.world_addr() != 0 {
            crate::exe_view::physics_state(self)
        } else {
            0
        }
    }

    /// The field `slot` of the car at `car`.
    fn field<T: Value>(&self, car: u32, slot: Slot<T>) -> T;
    /// Stores the field `slot` of the car at `car`.
    fn set_field<T: Value>(&mut self, car: u32, slot: Slot<T>, value: T);
    /// The ground flag of the wheel at `wheel` (the wheel's typed state's).
    fn wheel_on_ground(&self, wheel: u32) -> u32;
    /// The wheel angle of the wheel at `wheel` (the wheel's typed state's), read by the car's snapshot.
    fn wheel_angle(&self, wheel: u32) -> f32 {
        self.f32(wheel + wheel_slot::wheel_angle.at)
    }
    /// The strut travel of the wheel at `wheel` (the wheel's typed state's), read by the car's snapshot.
    fn wheel_travel(&self, wheel: u32) -> f32 {
        self.f32(wheel + wheel_slot::strut_length.at)
    }
    /// The moment arm of the wheel at `wheel` (the wheel's typed state's), read by NGP's downforce.
    fn wheel_arm(&self, wheel: u32) -> f32 {
        self.f32(wheel + wheel_slot::arm.at)
    }
    /// The vtable word at `at` (an entity object's `+0x0`): the held entity's where the table holds it.
    fn vtable_word(&self, at: u32) -> u32 {
        self.u32(at)
    }
    /// The car's setup (`CCar::CDef`) address: the pointer at `car+0x34` (the held car's definition's address, `CarView`).
    #[inline]
    fn def_pointer(&self, car: u32) -> u32 {
        self.u32(car + CAR_DEF)
    }
    /// The decoded car definition of `car` (the held definitions').
    #[inline]
    fn car_definition(&self, car: u32) -> super::CarDef {
        self.defs().car(self.def_pointer(car))
    }
    /// The word at `off` of the car definition at `def` (the image's; a typed store's held definition's, `CarView`).
    #[inline]
    fn def_u32(&self, def: u32, off: u32) -> u32 {
        self.u32(def + off)
    }
    #[inline]
    fn def_f32(&self, def: u32, off: u32) -> f32 {
        f32::from_bits(self.def_u32(def, off))
    }
}

impl CarFields for Mem {
    #[inline]
    fn field<T: Value>(&self, car: u32, slot: Slot<T>) -> T {
        T::load(self, car + slot.at)
    }

    #[inline]
    fn set_field<T: Value>(&mut self, car: u32, slot: Slot<T>, value: T) {
        value.store(self, car + slot.at)
    }

    #[inline]
    fn wheel_on_ground(&self, wheel: u32) -> u32 {
        self.u32(wheel + wheel_slot::on_ground.at)
    }
}

/// The car's setup pointer.
const CAR_DEF: u32 = 0x34;

/// The car's own state in typed storage: its address and state, in a `RefCell` borrowed for one field at a time, so
/// the car's runs nest through the host (the controls step runs the drive, whose wheels add to the torque sum; the
/// step runs the retire check) on the same state.
#[derive(Clone, Debug, PartialEq)]
pub struct CarOwn {
    pub at: u32,
    /// The car's setup (`CCar::CDef`) address (`car+0x34`): a constant word, read once at boot.
    pub def: u32,
    /// The light system's block pointers (`car+0x838`'s `+8` and `+0x14`), held here alone after boot.
    pub lights: LightPointers,
    pub state: RefCell<CarState>,
}

/// The car's light system (`CCarLightSystem`, `car+0x838`): its state block pointer (`+8`, the constructor's) and
/// flag block pointer (`+0x14`, `UpdateMrr`'s `Attach`). Constant after boot; the light setters take them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightPointers {
    pub state: u32,
    pub flags: u32,
}

impl LightPointers {
    /// The light system's offset in the car.
    pub const SYSTEM: u32 = 0x838;
    /// The state block pointer's and the flag block pointer's offsets in the light system.
    const STATE: u32 = 8;
    const FLAGS: u32 = 0x14;

    /// The constructor's state block pointer of the car at `car`'s light system (the flag block is attached later).
    pub fn constructed(mem: &Mem, car: u32) -> Self {
        LightPointers { state: mem.u32(car + Self::SYSTEM + Self::STATE), flags: 0 }
    }

    /// The two pointer words at their image addresses (the frame record's lay-over).
    pub fn image_words(self, car: u32) -> [(u32, u32); 2] {
        let system = car + Self::SYSTEM;
        [(system + Self::STATE, self.state), (system + Self::FLAGS, self.flags)]
    }

    /// The pointer word at the image address `at`, `None` for another address (the lamp reader's).
    pub fn word(self, car: u32, at: u32) -> Option<u32> {
        self.image_words(car).into_iter().find(|&(a, _)| a == at).map(|(_, w)| w)
    }

    /// The two pointer words' ranges, retired after boot.
    pub fn owned(car: u32) -> [(Range<u32>, String); 2] {
        let system = car + Self::SYSTEM;
        [
            (system + Self::STATE..system + Self::STATE + 4, "car lights state".to_string()),
            (system + Self::FLAGS..system + Self::FLAGS + 4, "car lights flags".to_string()),
        ]
    }
}

impl CarOwn {
    /// The constructor's state (`construct_car`): zero-filled, no control step counted and no mark yet.
    /// `UpdateMrr`'s first neutral control packet counts the first step on it.
    pub fn new_at_boot(car: u32, def: u32, lights: LightPointers) -> Self {
        let state = CarState {
            step_mark_timers: [u32::MAX; 4],
            override_timer: super::construct::OVERRIDE_TIMER_INITIAL,
            ..Default::default()
        };
        CarOwn { at: car, def, lights, state: RefCell::new(state) }
    }

    /// The damage handler the car is wired to (`+0x9f4`, `UpdateMrr`'s first store).
    pub fn damage_handler(&self) -> u32 {
        self.state.borrow().damage_handler
    }

    /// Wires the car to the damage handler at `handler` (`UpdateMrr`'s store; the image keeps no copy).
    pub fn set_damage_handler(&self, handler: u32) {
        self.state.borrow_mut().damage_handler = handler;
    }

    /// The car at `car`'s definition pointer, as the boot constructor takes it ([`CarOwn::new_at_boot`]).
    pub fn definition_of(mem: &Mem, car: u32) -> u32 {
        u32::load(mem, car + CAR_DEF)
    }

    /// Every owned word at its image address, in table order, through the same `word_of` mapping the table's
    /// `lower` writes (the one mapping behind both): for a reader that lays the typed state over the image bytes
    /// (the frame record: the car's own words sit inside the car's recorded bytes, and a step no longer lowers them).
    pub fn image_words(&self) -> Vec<(u32, u32)> {
        let state = self.state.borrow();
        let mut out = Vec::new();
        for f in CarState::FIELDS {
            for off in (f.at..f.at + f.len).step_by(4) {
                let word = state.word_of(off).unwrap_or_else(|| panic!("car own +{off:#x} holds no whole word"));
                out.push((self.at + off, word));
            }
        }
        out
    }

    /// The car's fields other homes read and write by address (the downforce words, the passenger's rows, the
    /// direction back): the typed state's word at `at`.
    pub fn address_word(&self, at: u32) -> Option<u32> {
        let off = at.wrapping_sub(self.at);
        Self::ADDRESSED.iter().any(|r| r.contains(&off)).then(|| self.state.borrow().word_of(off)).flatten()
    }

    /// Stores the word at `at` where [`CarOwn::address_word`] holds it; false elsewhere.
    pub fn set_address_word(&self, at: u32, value: u32) -> bool {
        let off = at.wrapping_sub(self.at);
        Self::ADDRESSED.iter().any(|r| r.contains(&off)) && self.state.borrow_mut().set_word_of(off, value)
    }

    /// The offsets [`CarOwn::address_word`] serves.
    const ADDRESSED: [Range<u32>; 9] = [
        0x4a4..0x4b0,
        0x8e0..0x8f0,
        0x1428..0x1430,
        0x1438..0x1440,
        0x1470..0x1480,
        0x1490..0x14a0,
        0x14c0..0x14d0,
        0x14e0..0x14f0,
        0x1610..0x1620,
    ];

    /// The field `slot` of the car at `car`, if it is this one.
    pub fn read<T>(&self, car: u32, slot: Slot<T>) -> Option<T> {
        (car == self.at).then(|| (slot.get)(&self.state.borrow()))
    }

    /// Writes `value` into `slot` where `car` is this car.
    pub fn write<T: Value>(&self, car: u32, slot: Slot<T>, value: T) -> Option<()> {
        (car == self.at).then(|| (slot.set)(&mut self.state.borrow_mut(), value))
    }

    /// Every owned byte range, named by its field.
    /// Every owned word at its image address, except the boot-synced words
    /// ([`CarOwn::synced_owned`]: the constructors write and read them on the image, so they
    /// retire after boot and sync at `Typed::at_boot`, the blend block's pattern).
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let at = self.at;
        CarState::FIELDS
            .iter()
            .filter(|f| !Self::boot_synced(f.name))
            .map(|f| (at + f.at..at + f.at + f.len, format!("car {}", f.name)))
            .collect()
    }

    /// Takes the boot constructors' image writes into the typed fields the image-only
    /// constructors fill: the cells' dirty words, the entity sort key, the graph word and the
    /// passenger host pointers (the blend block's pattern; the lift-shaped boot paths that
    /// construct the state typed-first never wrote them through the view).
    pub fn sync_boot_words(&self, mem: &Mem) {
        let mut state = self.state.borrow_mut();
        for s in CELL_DIRTIES.into_iter().chain([
            slot::sort_key,
            slot::graph_2d,
            slot::passenger_host,
            slot::passenger_step_host,
            slot::damage_handler,
            slot::brake_light,
            slot::neutral_light,
        ]) {
            (s.set)(&mut state, mem.u32(self.at + s.at));
        }
        state.aero = Value::load(mem, self.at + slot::aero.at);
        for s in [
            slot::passenger_velocity,
            slot::host_rate,
            slot::host_rate_target,
            slot::host_offset,
            slot::host_offset_target,
            slot::dir_back,
        ] {
            (s.set)(&mut state, Value::load(mem, self.at + s.at));
        }
    }

    /// The boot constructors write these fields on the image only (the cells' dirty words, the
    /// graph word, the passenger host pointers), so they are not owned (the boot guard) but
    /// retired after boot, synced at `Typed::at_boot`.
    fn boot_synced(name: &str) -> bool {
        name.ends_with("_dirty")
            || matches!(
                name,
                "graph_2d"
                    | "passenger_host"
                    | "passenger_step_host"
                    | "sort_key"
                    | "damage_handler"
                    | "brake_light"
                    | "neutral_light"
                    | "aero"
                    | "passenger_velocity"
                    | "host_rate"
                    | "host_rate_target"
                    | "host_offset"
                    | "host_offset_target"
                    | "dir_back"
            )
    }

    /// The boot-synced words' ranges, retired after boot (see [`CarOwn::owned`]).
    pub fn synced_owned(&self) -> Vec<(Range<u32>, String)> {
        let at = self.at;
        CarState::FIELDS
            .iter()
            .filter(|f| Self::boot_synced(f.name))
            .map(|f| (at + f.at..at + f.at + f.len, format!("car {}", f.name)))
            .collect()
    }
}

/// The car's store over the held typed state: the held car's fields and the held wheels' ground flags typed, any other
/// car's and wheel's on the image (the per-call path), the held solids' words typed ([`SolidWords`]), and the image for
/// the rest.
pub struct CarView<'a> {
    mem: &'a mut Mem,
    own: Option<&'a CarOwn>,
    wheels: Option<&'a CarWheels>,
    defs: Option<&'a Defs>,
    core: Option<&'a Core>,
    entities: Option<&'a Entities>,
    /// The damage options' typed home, where given (the handler's engine block words are its writers').
    damage: Option<&'a RefCell<DamageOptions>>,
    /// The stage's time keeper and card, where given (the timer gap reads the card's doubles here).
    time_keeper: Option<&'a crate::step::timekeeper::layout::TimeKeeperOwn>,
    /// The hinge link targets, where given (`Vf6cx`'s hinge state words are theirs).
    link_targets: Option<&'a crate::store::typed::LinkTargets>,
    /// The damage handler object, where given (the damage ports' by-address words are its).
    damage_handler: Option<&'a super::DamageHandlerOwn>,
    /// The drive, whose transfer slot is the car's steer-slew dirty word (the same word in the original).
    drive: Option<&'a crate::engine_driveline::layout::CarDrive>,
}

impl<'a> CarView<'a> {
    /// The store over `mem` with the car `own` and its `wheels` held (none: every word on the image).
    pub fn new(mem: &'a mut Mem, own: Option<&'a CarOwn>, wheels: Option<&'a CarWheels>) -> Self {
        CarView {
            mem,
            own,
            wheels,
            defs: None,
            core: None,
            entities: None,
            damage: None,
            time_keeper: None,
            link_targets: None,
            damage_handler: None,
            drive: None,
        }
    }

    /// The store with the step's typed definitions (none: the car's definition on the image).
    pub fn with_defs(self, defs: Option<&'a Defs>) -> Self {
        CarView { defs, ..self }
    }

    /// The store with the physics core `core` held too.
    pub fn with_core(self, core: Option<&'a Core>) -> Self {
        CarView { core, ..self }
    }

    /// The store with the entity table held too (none: the entities' words on the image).
    pub fn with_entities(self, entities: Option<&'a Entities>) -> Self {
        CarView { entities, ..self }
    }

    /// The store with the damage options held too (none: the option block on the image).
    pub fn with_damage(self, damage: Option<&'a RefCell<DamageOptions>>) -> Self {
        CarView { damage, ..self }
    }

    /// The store with the time keeper held too (none: the card's doubles on the image).
    pub fn with_time_keeper(self, time_keeper: Option<&'a crate::step::timekeeper::layout::TimeKeeperOwn>) -> Self {
        CarView { time_keeper, ..self }
    }

    /// The store with the hinge link targets held too (none: their words on the image).
    pub fn with_link_targets(self, link_targets: Option<&'a crate::store::typed::LinkTargets>) -> Self {
        CarView { link_targets, ..self }
    }

    /// The store with the drive held too (none: the transfer slot on the image).
    pub fn with_drive(self, drive: Option<&'a crate::engine_driveline::layout::CarDrive>) -> Self {
        CarView { drive, ..self }
    }

    /// The store with the damage handler held too (none: its words on the image).
    pub fn with_damage_handler(self, damage_handler: Option<&'a super::DamageHandlerOwn>) -> Self {
        CarView { damage_handler, ..self }
    }

    /// The damage options' word at the aligned `at`, where the block holds it.
    #[inline]
    fn damage_word(&self, at: u32) -> Option<u32> {
        self.damage.and_then(|d| d.borrow().word(at))
    }

    /// Writes the damage options' word at the aligned `at`; false where the block does not hold it.
    #[inline]
    fn set_damage_word(&mut self, at: u32, value: u32) -> bool {
        self.damage.is_some_and(|d| d.borrow_mut().set_word(at, value))
    }

    /// The word at the aligned `at` where a typed home inside the damage handler's span holds it: the damage
    /// options' blocks, the registered hinge link targets (the handler's hinged body words, which its functors
    /// clear) and the handler object's other words.
    #[inline]
    fn handler_word(&self, at: u32) -> Option<u32> {
        self.damage_word(at)
            .or_else(|| self.link_targets.and_then(|t| t.borrow().get(&at).copied()))
            .or_else(|| self.damage_handler.and_then(|h| h.word(at)))
    }

    /// Writes the word at the aligned `at` in its home of [`CarView::handler_word`]; false where none holds it.
    #[inline]
    fn set_handler_word(&mut self, at: u32, value: u32) -> bool {
        if self.set_damage_word(at, value) {
            return true;
        }
        if let Some(targets) = self.link_targets {
            if let Some(word) = targets.borrow_mut().get_mut(&at) {
                *word = value;
                return true;
            }
        }
        self.damage_handler.is_some_and(|h| h.set_word(at, value))
    }

    fn held(&self, car: u32) -> Option<&'a CarOwn> {
        self.own.filter(|own| own.at == car)
    }

    /// The held car's word at `at` where the core store reads car words by address (the passenger
    /// object's host pointers): the typed field's, never the image's stale copy.
    fn own_word(&self, at: u32) -> Option<u32> {
        if let Some(drive) = self.drive.filter(|d| d.image.state.wrapping_sub(0x98) == at) {
            return Some(drive.typed.borrow().transfer.to_bits());
        }
        let own = self.own?;
        match at.wrapping_sub(own.at) {
            0x8c4 => own.read(own.at, slot::passenger_host),
            0x8f0 => own.read(own.at, slot::passenger_step_host),
            _ => own.address_word(at),
        }
    }

    /// Stores the held car's word at `at` (the same by-address words [`CarView::own_word`]).
    fn set_own_word(&mut self, at: u32, value: u32) -> bool {
        if let Some(drive) = self.drive.filter(|d| d.image.state.wrapping_sub(0x98) == at) {
            drive.typed.borrow_mut().transfer = f32::from_bits(value);
            return true;
        }
        let Some(own) = self.own else { return false };
        match at.wrapping_sub(own.at) {
            0x8c4 => (slot::passenger_host.set)(&mut own.state.borrow_mut(), value),
            0x8f0 => (slot::passenger_step_host.set)(&mut own.state.borrow_mut(), value),
            _ => return own.set_address_word(at, value),
        }
        true
    }
}

impl Raw for CarView<'_> {
    #[inline]
    fn mem(&self) -> &Mem {
        self.mem
    }
    #[inline]
    fn mem_mut(&mut self) -> &mut Mem {
        self.mem
    }

    /// Each byte the damage options hold is theirs, every other byte the image's (an unaligned word is
    /// its bytes).
    #[inline]
    fn u8(&self, at: u32) -> u8 {
        match self.handler_word(at & !3) {
            Some(w) => w.to_le_bytes()[(at & 3) as usize],
            None => self.mem.u8(at),
        }
    }

    #[inline]
    fn u32(&self, at: u32) -> u32 {
        if at & 3 == 0 {
            self.own_word(at).or_else(|| self.handler_word(at)).unwrap_or_else(|| self.mem.u32(at))
        } else {
            u32::from_le_bytes(std::array::from_fn(|i| self.u8(at.wrapping_add(i as u32))))
        }
    }

    #[inline]
    fn f32(&self, at: u32) -> f32 {
        f32::from_bits(self.u32(at))
    }

    #[inline]
    fn u32s<const N: usize>(&self, at: u32) -> [u32; N] {
        std::array::from_fn(|k| self.u32(at.wrapping_add(4 * k as u32)))
    }

    #[inline]
    fn f32s<const N: usize>(&self, at: u32) -> [f32; N] {
        std::array::from_fn(|k| self.f32(at.wrapping_add(4 * k as u32)))
    }

    #[inline]
    fn set_u8(&mut self, at: u32, value: u8) {
        match self.handler_word(at & !3) {
            Some(w) => {
                let mut bytes = w.to_le_bytes();
                bytes[(at & 3) as usize] = value;
                self.set_handler_word(at & !3, u32::from_le_bytes(bytes));
            }
            None => self.mem.set_u8(at, value),
        }
    }

    #[inline]
    fn set_u32(&mut self, at: u32, value: u32) {
        if at & 3 == 0 {
            if !self.set_own_word(at, value) && !self.set_handler_word(at, value) {
                self.mem.set_u32(at, value)
            }
        } else {
            for (i, byte) in value.to_le_bytes().into_iter().enumerate() {
                self.set_u8(at.wrapping_add(i as u32), byte);
            }
        }
    }

    #[inline]
    fn set_f32(&mut self, at: u32, value: f32) {
        self.set_u32(at, value.to_bits())
    }
}

/// A solid's word at its address: a held entity's where its table names it, else the image's.
impl SolidWords for CarView<'_> {
    #[inline]
    fn defs(&self) -> &Defs {
        self.defs.expect("the view holds the step's definitions")
    }

    #[inline]
    fn def_max_time_step(&self) -> f32 {
        match self.defs.and_then(|d| d.physics_def()) {
            Some(physics) => physics.max_time_step,
            None => SolidWords::def_max_time_step(self),
        }
    }

    #[inline]
    fn impulse_clamps(&self) -> (f32, f32) {
        match self.defs.and_then(|d| d.physics_def()) {
            Some(physics) => (physics.clamp_limit, physics.clamp_scale),
            None => SolidWords::impulse_clamps(self),
        }
    }

    #[inline]
    fn def_log_flags(&self) -> u32 {
        match self.defs.and_then(|d| d.physics_def()) {
            Some(physics) => physics.log_flags,
            None => SolidWords::def_log_flags(self),
        }
    }
    #[inline]
    fn word(&self, at: u32) -> u32 {
        // The damage options' blocks (inside the handler span) are theirs where they name the
        // word; the handler object's other words are its typed object's; the rest is the
        // entities' or the image's.
        self.handler_word(at)
            .or_else(|| self.own.and_then(|own| own.address_word(at)))
            .unwrap_or_else(|| self.entities.map_or_else(|| self.mem.u32(at), |e| e.word(self.mem, at)))
    }

    #[inline]
    fn set_word(&mut self, at: u32, value: u32) {
        if self.set_handler_word(at, value) || self.own.is_some_and(|own| own.set_address_word(at, value)) {
            return;
        }
        match self.entities {
            Some(e) => e.set_word(self.mem, at, value),
            None => self.mem.set_u32(at, value),
        }
    }

    #[inline]
    fn words<const N: usize>(&self, at: u32) -> [u32; N] {
        std::array::from_fn(|k| self.word(at + 4 * k as u32))
    }

    #[inline]
    fn set_words4(&mut self, at: u32, words: [u32; 4]) {
        match self.entities {
            Some(e) => e.set_words4(self.mem, at, words),
            None => self.mem.set_words4(at, words),
        }
    }
    #[inline]
    fn held(&self, this: u32) -> Option<&HeldSolid> {
        self.entities?.held(this)
    }
}

impl CoreFields for CarView<'_> {
    #[inline]
    fn core_field<T: Value>(&self, base: u32, slot: CoreSlot<T>) -> T {
        self.core.and_then(|c| c.read(base, slot)).unwrap_or_else(|| T::load(self.mem, base + slot.at))
    }

    #[inline]
    fn set_core_field<T: Value>(&mut self, base: u32, slot: CoreSlot<T>, value: T) {
        if !self.core.is_some_and(|c| c.write(base, slot, value)) {
            value.store(self.mem, base + slot.at)
        }
    }
}

impl CarFields for CarView<'_> {
    #[inline]
    fn keeper_gravity(&self) -> Option<crate::math::vec::Vec3> {
        self.defs.and_then(|d| d.physics_def()).map(|p| crate::math::vec::Vec3 {
            x: p.gravity[0],
            y: p.gravity[1],
            z: p.gravity[2],
        })
    }

    #[inline]
    fn keeper_debug_flags(&self) -> Option<u32> {
        self.defs.and_then(|d| d.physics_def()).map(|p| p.debug_flags)
    }

    #[inline]
    fn keeper_log_flags(&self) -> Option<u32> {
        self.defs.and_then(|d| d.physics_def()).map(|p| p.log_flags)
    }

    #[inline]
    fn keeper_max_time_step(&self) -> Option<f32> {
        self.defs.and_then(|d| d.physics_def()).map(|p| p.max_time_step)
    }

    #[inline]
    fn def_step_flags(&self) -> u32 {
        match self.defs.and_then(|d| d.physics_def()) {
            Some(physics) => physics.flags,
            None => CarFields::def_step_flags(self),
        }
    }

    fn link_target_word(&self, at: u32) -> Option<u32> {
        self.link_targets.map(|targets| *targets.borrow().get(&at).expect("a hinge link target registers at attach"))
    }

    fn time_card_words(&self, keeper: u32) -> (f64, Option<f64>) {
        match self.time_keeper.filter(|o| o.keeper_at == keeper) {
            Some(o) => o.card_words(),
            None => CarFields::time_card_words(self, keeper),
        }
    }

    fn timer_state(&self) -> u32 {
        match self.core.filter(|c| c.state_at != 0) {
            Some(c) => c.state_at,
            None => CarFields::timer_state(self),
        }
    }

    #[inline]
    fn field<T: Value>(&self, car: u32, slot: Slot<T>) -> T {
        match self.held(car) {
            Some(own) => (slot.get)(&own.state.borrow()),
            None => T::load(self.mem, car + slot.at),
        }
    }

    #[inline]
    fn set_field<T: Value>(&mut self, car: u32, slot: Slot<T>, value: T) {
        match self.held(car) {
            Some(own) => (slot.set)(&mut own.state.borrow_mut(), value),
            None => value.store(self.mem, car + slot.at),
        }
    }

    #[inline]
    fn wheel_on_ground(&self, wheel: u32) -> u32 {
        let on_ground = wheel_slot::on_ground;
        self.wheels.and_then(|w| w.read(wheel, on_ground)).unwrap_or_else(|| self.mem.u32(wheel + on_ground.at))
    }

    #[inline]
    fn wheel_angle(&self, wheel: u32) -> f32 {
        self.wheels
            .and_then(|w| w.read(wheel, wheel_slot::wheel_angle))
            .unwrap_or_else(|| self.mem.f32(wheel + wheel_slot::wheel_angle.at))
    }

    #[inline]
    fn wheel_travel(&self, wheel: u32) -> f32 {
        self.wheels
            .and_then(|w| w.read(wheel, wheel_slot::strut_length))
            .unwrap_or_else(|| self.mem.f32(wheel + wheel_slot::strut_length.at))
    }

    #[inline]
    fn wheel_arm(&self, wheel: u32) -> f32 {
        self.wheels
            .and_then(|w| w.read(wheel, wheel_slot::arm))
            .unwrap_or_else(|| self.mem.f32(wheel + wheel_slot::arm.at))
    }

    #[inline]
    fn vtable_word(&self, at: u32) -> u32 {
        self.entities.and_then(|e| e.read(at)).unwrap_or_else(|| self.u32(at))
    }

    #[inline]
    fn def_pointer(&self, car: u32) -> u32 {
        self.held(car).expect("the car is held").def
    }

    #[inline]
    fn def_u32(&self, def: u32, off: u32) -> u32 {
        match self.defs {
            Some(defs) => defs.blocks.word(def + off),
            None => self.mem.u32(def + off),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::car::*;
    use super::*;
    use crate::car_body::store::{CarStore, Cell};
    use crate::store::check_table;

    const CAR_AT: u32 = 0x10000;

    #[test]
    fn table_is_ordered_and_fits_and_names_the_layout() {
        check_table::<CarState>();
        for (at, named) in [
            (slot::step_count.at, STEP_COUNT),
            (slot::snapshot_on.at, SNAPSHOT_ON),
            (slot::partial_contact.at, PARTIAL_CONTACT),
            (slot::wall_contact.at, WALL_CONTACT),
            (slot::partial_contact_flag.at, super::super::PARTIAL_CONTACT_FLAG),
            (slot::steer_target_rate.at, STEER_TARGET_RATE),
            (slot::speed.at, SPEED),
            (slot::overload_flag.at, OVERLOAD_FLAG),
            (slot::wall_penetration.at, WALL_PENETRATION),
            (slot::override_timer.at, OVERRIDE_TIMER),
            (slot::steer_input.at, STEER_INPUT),
            (slot::grid_pushed.at, GRID_PUSHED),
            (slot::throttle.at, super::super::THROTTLE_AT),
            (slot::brake.at, super::super::BRAKE_AT),
        ] {
            assert_eq!(at, named);
        }
        for mark in 0..4 {
            assert_eq!(STEP_MARK_STEERING[mark as usize].at, super::super::step_mark_steering_at(0, mark));
            assert_eq!(slot::step_mark_timers.at + 4 * mark, super::super::step_mark_timer_at(0, mark));
        }
        for (i, j) in (0..2).flat_map(|i| (0..4).map(move |j| (i, j))) {
            assert!(cell_value_slot(roll_bar_cell_at(0, i, j) + 0xc).is_some(), "({i}, {j})");
        }
        for at in [steer_slew_at(0), steer_target_at(0), steer_target_rate_at(0), steer_torque_sum_at(0)] {
            assert!(cell_value_slot(at + 0xc).is_some(), "{at:#x}");
        }
        // The pointers, the solid's words, the cells' headers and the parts are not owned.
        for at in [0x34, 0x140, 0x190, 0x1c0, 0x370, 0x470, 0x4a0, 0x4b0, 0x690, 0x1690].into_iter() {
            assert!(CarState::field_at(at).is_none(), "{at:#x}");
        }
    }

    /// A car image of `pattern`-derived bytes.
    fn image(pattern: u8) -> Mem {
        let mut mem = Mem::new();
        let bytes: Vec<u8> = (0..0x1d60u32).map(|k| (k as u8).wrapping_mul(29) ^ pattern ^ (k >> 8) as u8).collect();
        mem.map(CAR_AT, &bytes);
        mem
    }

    /// The car at [`CAR_AT`] as `mem` holds it.
    fn lifted(mem: &Mem) -> CarOwn {
        CarOwn {
            at: CAR_AT,
            def: u32::load(mem, CAR_AT + CAR_DEF),
            lights: LightPointers::default(),
            state: RefCell::new(CarState::lift(mem, CAR_AT)),
        }
    }

    #[test]
    fn the_view_reads_and_writes_the_held_state_and_the_image_otherwise() {
        let mut mem = image(0);
        let held = lifted(&mem);
        let mut view = CarView::new(&mut mem, Some(&held), None);
        view.set_override_timer(CAR_AT, 2.5);
        view.set_wall_contact(CAR_AT, 0.25);
        let cell = view.cell(CAR_AT, Cell::FfbTorque);
        view.store_cell(CAR_AT, Cell::FfbTorque, crate::car_body::accessors::set_cell(cell, 7.0));
        assert_eq!(view.override_timer(CAR_AT), 2.5);
        assert_eq!(view.ffb_torque(CAR_AT).value, 7.0);
        // The cell's dirty word is held with its value; both wait for the lower.
        assert_eq!(mem.u32(CAR_AT + 0xae8), image(0).u32(CAR_AT + 0xae8));
        assert_eq!(mem.u32(CAR_AT + OVERRIDE_TIMER), image(0).u32(CAR_AT + OVERRIDE_TIMER));
        held.state.borrow().lower(&mut mem, CAR_AT);
        assert_eq!(mem.f32(CAR_AT + OVERRIDE_TIMER), 2.5);
        assert_eq!(mem.f32(CAR_AT + WALL_CONTACT), 0.25);
        assert_eq!(mem.f32(CAR_AT + 0xaec), 7.0);
        assert_eq!(mem.u32(CAR_AT + 0xae8), 1);
        // Another car is the image's.
        let mut other = image(7);
        other.map(0x30000, &[0; 0x1d60]);
        let mut view = CarView::new(&mut other, Some(&held), None);
        view.set_override_timer(0x30000, 1.5);
        assert_eq!(other.f32(0x30000 + OVERRIDE_TIMER), 1.5);
    }

    #[test]
    fn image_words_are_the_words_lower_writes() {
        let a = image(0);
        let own = lifted(&a);
        let mut b = image(0x5a);
        own.state.borrow().lower(&mut b, CAR_AT);
        for (at, word) in own.image_words() {
            assert_eq!(b.u32(at), word, "{at:#x}");
        }
    }

    #[test]
    fn lower_writes_the_owned_words_and_nothing_else() {
        let a = image(0);
        let state = CarState::lift(&a, CAR_AT);
        let mut b = image(0x5a);
        state.lower(&mut b, CAR_AT);
        let owned: Vec<_> = CarState::owned(CAR_AT).collect();
        for at in CAR_AT..CAR_AT + 0x1d60 {
            let want = if owned.iter().any(|r| r.contains(&at)) { &a } else { &image(0x5a) };
            assert_eq!(b.u8(at), want.u8(at), "{at:#x}");
        }
    }
}
