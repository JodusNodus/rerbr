//! The physics core's typed state on the image (`notes/physics.md` "Store seam"): the words of the physics object
//! (`CPhysics`), of its state (`CPhysics::CState`) and the two step globals that the step and the contact loop write
//! ([`CoreState`], one [`Slot`] per field), their access ([`CoreFields`]: `Mem`'s on the image, [`CoreView`]'s on the
//! held state), the core in typed storage ([`Core`], one per world, not per car) and the round trip. The pointers
//! (state, definition, scratch), the step counter's NTweak header and dirty word (`SetDirty`), the entity lists and
//! their nodes' links, the scratch's solver and its event list (the collision's), and the definition stay in the image.

use std::cell::Cell;
use std::ops::Range;

use super::globals::PHYSICS_GLOBAL;
use crate::collision::layout::CarCollision;
use crate::entities::layout::Entities;
use crate::mem::Mem;
use crate::rigid_body::layout::{HeldSolid, SolidWords};
use crate::store::defs::{Blocks, Defs};
use crate::store::typed::CarTyped;
use crate::store::{Object, Raw, Tabled, Value};

crate::object! {
    /// The physics object's changing words (`CPhysics`, at the physics global's word; names by use).
    pub struct PhysicsObj, size 0x64 {
        /// The solver's hits the contact loop counts under `DbgFlags` 0x20000: the pass's first count, its last and
        /// the maximum.
        hits @ 0x04: u32,
        hits_last @ 0x08: u32,
        hits_maximum @ 0x0c: u32,
        /// The contact loop's pass maximum and pass count.
        pass_maximum @ 0x14: u32,
        pass_count @ 0x18: u32,
        /// The solver's hit count after the penetration pass.
        contact_hit @ 0x1c: u32,
        /// The drag gate's word at +0x38: OR'd with the keeper's drag word per step.
        drag_flags @ 0x38: u32,
        /// The time keeper's address (the world's +0x40 word): constant after boot.
        timer_keeper @ 0x40: u32,
        /// The single stepper's delay and pending flag.
        single_step_delay @ 0x5c: u32,
        single_step_pending @ 0x60: u32,
    }
}

crate::object! {
    /// The physics state's changing words (`CPhysics::CState`, the physics object's `+0x20`).
    pub struct StateObj, size 0x28 {
        /// The counter tweak's dirty word (the `CUnsigned` at `+0x0c`, dirty at +8): set every substep.
        step_dirty @ 0x14: u32,
        /// The substep counter: the value of the NTweak `CUnsigned` at `+0x0c` (its header stays in the image).
        step_counter @ 0x18: u32,
        /// The physics clock, s.
        elapsed @ 0x20: f64,
    }
}

crate::object! {
    /// The step globals beside the physics global (`g_1659b70`): the step calls and the substep index the loop is in.
    pub struct StepGlobals, size 0xc {
        call_count @ 0x4: u32,
        step_index @ 0x8: u32,
    }
}

/// The core's typed state: the physics object's, its state's and the step globals' words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoreState {
    pub physics: PhysicsObj,
    pub state: StateObj,
    pub globals: StepGlobals,
}

/// Which object of the core a [`Slot`] is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Physics,
    State,
    Globals,
}

/// A field of [`CoreState`]: its object, its offset there (the image's word) and its place in the typed state.
pub struct Slot<T> {
    pub part: Part,
    pub at: u32,
    get: fn(&CoreState) -> T,
    set: fn(&mut CoreState, T),
}

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Slot<T> {}

/// The slots of [`CoreState`], one per field, named as the field.
#[allow(non_upper_case_globals)]
pub mod slot {
    use super::*;

    macro_rules! slots {
        ($($part:ident $obj:ident $member:ident: $($field:ident: $ty:ty),*;)*) => {
            $($(pub const $field: Slot<$ty> = Slot {
                part: Part::$part,
                at: $obj::$field.at,
                get: |c| c.$member.$field,
                set: |c, v| c.$member.$field = v,
            };)*)*
        };
    }

    slots! {
        Physics PhysicsObj physics: hits: u32, hits_last: u32, hits_maximum: u32, pass_maximum: u32, pass_count: u32,
            contact_hit: u32, drag_flags: u32, timer_keeper: u32, single_step_delay: u32, single_step_pending: u32;
        State StateObj state: step_counter: u32, step_dirty: u32, elapsed: f64;
        Globals StepGlobals globals: call_count: u32, step_index: u32;
    }
}

/// The core's typed fields as a store finds them: `Mem` on the image (the per-call path), [`CoreView`] on the step's
/// held state. `CoreStore` is implemented over it (`mem_store.rs`). `base` is the object's address: the physics
/// object, its state, or the physics global's for the globals. The words of the bodies the core reads at their
/// addresses are the entities' ([`SolidWords`]: held by the car's store, `CarView::with_entities`, and the core's,
/// `CoreView::with_entities`).
pub trait CoreFields: SolidWords {
    fn core_field<T: Value>(&self, base: u32, slot: Slot<T>) -> T;
    /// The physics definition keeper's address (the physics object's +0x24 word): the lifted one
    /// where a store holds the definitions, else the chase.
    fn physics_keeper(&self) -> u32 {
        crate::exe_view::keeper(self.mem())
    }
    fn set_core_field<T: Value>(&mut self, base: u32, slot: Slot<T>, value: T);
    /// The entity table a step holds, for the walks over the state lists. None on the image (the per-call path).
    fn entity_lists(&self) -> Option<&Entities> {
        None
    }
    /// The collision state a step holds, for reading event solid ids. None on the image (the per-call path).
    fn collision(&self) -> Option<&CarCollision> {
        None
    }
    /// The word at `at` of a collision event or a list head: the held collision state's, else the image's (the per-call
    /// path).
    fn held_event_word(&self, at: u32) -> u32 {
        match self.collision() {
            Some(c) => c.word(self.entity_lists(), at).unwrap_or_else(|| self.u32(at)),
            None => self.u32(at),
        }
    }
    /// The setup pointer (`+0x34`) of the body at `body`: the held car's or wheel's captured one, else the image's.
    fn body_def(&self, body: u32) -> u32 {
        self.u32(body + 0x34)
    }
}

impl CoreFields for Mem {
    #[inline]
    fn core_field<T: Value>(&self, base: u32, slot: Slot<T>) -> T {
        T::load(self, base + slot.at)
    }

    #[inline]
    fn set_core_field<T: Value>(&mut self, base: u32, slot: Slot<T>, value: T) {
        value.store(self, base + slot.at)
    }
}

/// The physics core in typed storage: where its objects are and their state, in a cell (the step's runs nest through
/// the host: the contact loop's and the car's step run inside the step and read or write the same words).
#[derive(Clone, Debug, PartialEq)]
pub struct Core {
    pub physics: u32,
    pub state_at: u32,
    pub state: Cell<CoreState>,
}

impl Core {
    /// Initialises a fresh [`Core`] directly at boot for the physics object at `physics` and its state at `state_at`
    /// (matching `CPhysics::CPhysics` + `CPhysics::CState::StateImage`: counters zero, `elapsed = 43185.0`).
    pub fn new_at_boot(physics: u32, state_at: u32) -> Self {
        let state = CoreState {
            physics: PhysicsObj {
                hits: 0,
                hits_last: 0,
                hits_maximum: 0,
                pass_maximum: 0,
                pass_count: 0,
                contact_hit: 0,
                drag_flags: 0,
                timer_keeper: 0,
                single_step_delay: 0,
                single_step_pending: 0,
            },
            state: StateObj { step_counter: 0, step_dirty: 0, elapsed: 43185.0 },
            globals: StepGlobals { call_count: 0, step_index: 0 },
        };
        Core { physics, state_at, state: Cell::new(state) }
    }

    /// The physics object the physics global points at, and its state, lifted from the image.
    /// Takes the boot constructors' image writes into the typed fields they fill on the image
    /// only (the drag word and the time keeper's address, set on the physics object at boot
    /// before the typed core exists).
    pub fn sync_boot_words(&self, mem: &Mem) {
        let mut state = self.state.get();
        state.physics.drag_flags = mem.u32(self.physics + slot::drag_flags.at);
        state.physics.timer_keeper = mem.u32(self.physics + slot::timer_keeper.at);
        state.state.step_dirty = mem.u32(self.state_at + slot::step_dirty.at);
        self.state.set(state);
    }

    pub fn lift(mem: &Mem) -> Self {
        let physics = mem.u32(PHYSICS_GLOBAL);
        let state_at = mem.u32(physics + super::step_forward::STEP_STATE_AT);
        let state = CoreState {
            physics: PhysicsObj::lift(mem, physics),
            state: StateObj::lift(mem, state_at),
            globals: StepGlobals::lift(mem, PHYSICS_GLOBAL),
        };
        Core { physics, state_at, state: Cell::new(state) }
    }

    /// The physics clock, s: the state's double, which `Record` is given and `StepForward` advances.
    pub fn clock(&self) -> f64 {
        self.state.get().state.elapsed
    }

    /// The drag gate's word (`CPhysics+0x38`).
    pub fn drag_flags(&self) -> u32 {
        self.state.get().physics.drag_flags
    }

    /// The address of the object `part`.
    fn base(&self, part: Part) -> u32 {
        match part {
            Part::Physics => self.physics,
            Part::State => self.state_at,
            Part::Globals => PHYSICS_GLOBAL,
        }
    }

    /// The field `slot` of the object at `base`, if this core holds it.
    #[inline]
    pub fn read<T>(&self, base: u32, slot: Slot<T>) -> Option<T> {
        (self.base(slot.part) == base).then(|| (slot.get)(&self.state.get()))
    }

    /// Stores the field `slot` of the object at `base`; false (nothing stored) unless this core holds it.
    #[inline]
    pub fn write<T>(&self, base: u32, slot: Slot<T>, value: T) -> bool {
        if self.base(slot.part) != base {
            return false;
        }
        let mut state = self.state.get();
        (slot.set)(&mut state, value);
        self.state.set(state);
        true
    }

    /// The core's tabled objects.
    pub fn tabled(&self) -> Vec<Tabled> {
        vec![
            Tabled::of::<PhysicsObj>("physics", self.physics),
            Tabled::of::<StateObj>("physics state", self.state_at),
            Tabled::of::<StepGlobals>("physics globals", PHYSICS_GLOBAL),
        ]
    }

    /// Every owned byte range, named by its object and field.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        self.tabled()
            .iter()
            .flat_map(|t| t.owned().map(|(f, r)| (r, format!("{} {}", t.name, f.name))).collect::<Vec<_>>())
            .collect()
    }

    /// The core as a store over `mem`.
    pub fn view<'a>(&'a self, mem: &'a mut Mem) -> CoreView<'a> {
        CoreView::new(mem, Some(self))
    }
}

/// The core's store over the held typed state: the held objects' fields typed, any other object's on the image (the
/// per-call path), the held entities' words typed ([`SolidWords`]), and the image for the rest.
pub struct CoreView<'a> {
    mem: &'a mut Mem,
    core: Option<&'a Core>,
    entities: Option<&'a Entities>,
    collision: Option<&'a CarCollision>,
    car: Option<&'a CarTyped>,
    defs: Option<&'a Defs>,
    stage: Option<&'a Blocks>,
    damage_handler: Option<&'a crate::car_body::layout::DamageHandlerOwn>,
}

impl<'a> CoreView<'a> {
    /// The store over `mem` with `core` held (none: every word on the image).
    pub fn new(mem: &'a mut Mem, core: Option<&'a Core>) -> Self {
        CoreView {
            mem,
            core,
            entities: None,
            collision: None,
            car: None,
            defs: None,
            stage: None,
            damage_handler: None,
        }
    }

    /// The store with the step's held definitions.
    pub fn with_defs(self, defs: Option<&'a Defs>) -> Self {
        CoreView { defs, ..self }
    }

    /// The store with the entity table held too (none: the entities' words on the image).
    pub fn with_entities(self, entities: Option<&'a Entities>) -> Self {
        CoreView { entities, ..self }
    }

    /// The store with the collision state held too (for event solid ids).
    pub fn with_collision(self, collision: Option<&'a CarCollision>) -> Self {
        CoreView { collision, ..self }
    }

    /// The store with the car held too: the setup pointers of its bodies ([`CoreFields::body_def`]).
    pub fn with_car(self, car: Option<&'a CarTyped>) -> Self {
        CoreView { car, ..self }
    }

    /// The store with the stage's held collision blocks too (none: the stage's data on the image).
    pub fn with_stage_blocks(self, stage: Option<&'a Blocks>) -> Self {
        CoreView { stage, ..self }
    }

    /// The store with the damage handler held too (none: its words on the image).
    pub fn with_damage_handler(self, damage_handler: Option<&'a crate::car_body::layout::DamageHandlerOwn>) -> Self {
        CoreView { damage_handler, ..self }
    }

    /// The held stage bytes at `at..at+len` where a block holds them whole.
    #[inline]
    fn stage_slice(&self, at: u32, len: usize) -> Option<&[u8]> {
        self.stage.and_then(|s| s.slice(at, len))
    }
}

impl Raw for CoreView<'_> {
    #[inline]
    fn mem(&self) -> &Mem {
        self.mem
    }
    #[inline]
    fn mem_mut(&mut self) -> &mut Mem {
        self.mem
    }

    /// A held stage block's byte where one holds it, else the image's.
    #[inline]
    fn u8(&self, at: u32) -> u8 {
        match self.damage_handler.and_then(|h| h.word(at & !3)) {
            Some(w) => w.to_le_bytes()[(at & 3) as usize],
            None => self
                .stage_slice(at, 1)
                .or_else(|| self.defs.and_then(|d| d.blocks.slice(at, 1)))
                .map_or_else(|| self.mem.u8(at), |b| b[0]),
        }
    }

    #[inline]
    fn set_u8(&mut self, at: u32, value: u8) {
        match self.damage_handler.and_then(|h| h.word(at & !3)) {
            Some(w) => {
                let mut bytes = w.to_le_bytes();
                bytes[(at & 3) as usize] = value;
                self.damage_handler.expect("checked above").set_word(at & !3, u32::from_le_bytes(bytes));
            }
            None => self.mem.set_u8(at, value),
        }
    }

    #[inline]
    fn u32(&self, at: u32) -> u32 {
        // The damage handler's words are its typed object's (the pose reads some by address here); a held
        // definition's word is its capture's (the gravity key in the physics definition, for one).
        self.damage_handler
            .and_then(|h| h.word(at))
            .or_else(|| self.stage.and_then(|s| s.get(at)))
            .or_else(|| self.defs.and_then(|d| d.blocks.get(at)))
            .unwrap_or_else(|| self.mem.u32(at))
    }

    #[inline]
    fn set_u32(&mut self, at: u32, value: u32) {
        if !self.damage_handler.is_some_and(|h| h.set_word(at, value)) {
            self.mem.set_u32(at, value);
        }
    }

    #[inline]
    fn f32(&self, at: u32) -> f32 {
        f32::from_bits(self.u32(at))
    }

    #[inline]
    fn u32s<const N: usize>(&self, at: u32) -> [u32; N] {
        match self.stage_slice(at, 4 * N).or_else(|| self.defs.and_then(|d| d.blocks.slice(at, 4 * N))) {
            Some(b) => std::array::from_fn(|k| u32::from_le_bytes(b[4 * k..4 * k + 4].try_into().expect("a word"))),
            None => std::array::from_fn(|k| self.u32(at + 4 * k as u32)),
        }
    }

    #[inline]
    fn f32s<const N: usize>(&self, at: u32) -> [f32; N] {
        self.u32s(at).map(f32::from_bits)
    }
}

impl super::entity_lists::EntityListStore for CoreView<'_> {
    #[inline]
    fn list_word(&self, at: u32) -> u32 {
        self.entities.and_then(|e| e.read(at)).unwrap_or_else(|| self.mem.u32(at))
    }
    #[inline]
    fn set_list_word(&mut self, at: u32, value: u32) {
        if !self.entities.is_some_and(|e| e.write(at, value)) {
            self.mem.set_u32(at, value)
        }
    }
}

/// A solid's word at its address: a held entity's where its table names it, else the image's.
impl SolidWords for CoreView<'_> {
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
        self.entities
            .and_then(|e| e.read(at))
            .or_else(|| self.defs.and_then(|d| d.blocks.get(at)))
            .unwrap_or_else(|| self.mem.u32(at))
    }

    #[inline]
    fn set_word(&mut self, at: u32, value: u32) {
        match self.entities {
            Some(e) => e.set_word(self.mem, at, value),
            None => self.mem.set_u32(at, value),
        }
    }

    #[inline]
    fn words<const N: usize>(&self, at: u32) -> [u32; N] {
        match self.defs.is_some_and(|d| d.blocks.owns(at, 4 * N)) {
            true => std::array::from_fn(|k| self.word(at + 4 * k as u32)),
            false => self.entities.map_or_else(|| self.u32s(at), |e| e.words(self.mem, at)),
        }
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

impl CoreFields for CoreView<'_> {
    #[inline]
    fn body_def(&self, body: u32) -> u32 {
        self.car.and_then(|c| c.body_def(body)).unwrap_or_else(|| SolidWords::word(self, body + 0x34))
    }

    #[inline]
    fn core_field<T: Value>(&self, base: u32, slot: Slot<T>) -> T {
        self.core.and_then(|c| c.read(base, slot)).unwrap_or_else(|| T::load(self.mem, base + slot.at))
    }

    #[inline]
    fn set_core_field<T: Value>(&mut self, base: u32, slot: Slot<T>, value: T) {
        if !self.core.is_some_and(|c| c.write(base, slot, value)) {
            value.store(self.mem, base + slot.at)
        }
    }

    #[inline]
    fn entity_lists(&self) -> Option<&Entities> {
        self.entities
    }

    #[inline]
    fn collision(&self) -> Option<&CarCollision> {
        self.collision
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::check_table;

    /// The core's typed state written into `mem` at its objects' addresses.
    fn lower(core: &Core, mem: &mut Mem) {
        let state = core.state.get();
        state.physics.lower(mem, core.physics);
        state.state.lower(mem, core.state_at);
        state.globals.lower(mem, PHYSICS_GLOBAL);
    }

    /// `lower(lift(image))` of the core's typed state into an empty image, compared with `mem` on every owned byte: their
    /// count, or the first byte that differs.
    fn round_trip(mem: &Mem) -> Result<usize, String> {
        let core = Core::lift(mem);
        let mut out = Mem::new();
        lower(&core, &mut out);
        let mut bytes = 0;
        for (range, name) in core.owned() {
            let len = (range.end - range.start) as usize;
            let (want, got) = (mem.read(range.start, len), out.read(range.start, len));
            if let Some(k) = want.iter().zip(&got).position(|(a, b)| a != b) {
                return Err(format!("{name} at {:#010x}: +{k:#x} differs after lower(lift)", range.start));
            }
            bytes += len;
        }
        Ok(bytes)
    }

    const PHYSICS: u32 = 0x2000;
    const STATE: u32 = 0x3000;

    fn image() -> Mem {
        let mut mem = Mem::new();
        mem.map(PHYSICS_GLOBAL, &[0; 0xc]);
        mem.map(PHYSICS, &(0..0x64u32).map(|k| (k * 7 + 3) as u8).collect::<Vec<_>>());
        mem.map(STATE, &(0..0x28u32).map(|k| (k * 13 + 5) as u8).collect::<Vec<_>>());
        mem.set_u32(PHYSICS_GLOBAL, PHYSICS);
        mem.set_u32(PHYSICS_GLOBAL + 4, 0x1234);
        mem.set_u32(PHYSICS_GLOBAL + 8, 7);
        mem.set_u32(PHYSICS + 0x20, STATE);
        mem
    }

    #[test]
    fn tables_are_ordered_and_fit() {
        check_table::<PhysicsObj>();
        check_table::<StateObj>();
        check_table::<StepGlobals>();
    }

    #[test]
    fn round_trip_keeps_every_owned_byte() {
        assert_eq!(round_trip(&image()), Ok(10 * 4 + 2 * 4 + 8 + 2 * 4));
    }

    /// The view's fields are the held state's for the held objects, the image's for another, and stores go to the same.
    #[test]
    fn view_holds_the_core_and_passes_the_rest() {
        let mut mem = image();
        let core = Core::lift(&mem);
        let mut view = core.view(&mut mem);
        view.set_core_field(PHYSICS, slot::pass_count, 9);
        view.set_core_field(STATE, slot::elapsed, 2.5);
        view.set_core_field(PHYSICS_GLOBAL, slot::step_index, 3);
        view.set_core_field(0x4000, slot::pass_count, 11);
        assert_eq!(view.core_field(PHYSICS, slot::pass_count), 9);
        assert_eq!(view.core_field(STATE, slot::elapsed), 2.5);
        assert_eq!(view.core_field(0x4000, slot::pass_count), 11);
        assert_ne!(mem.u32(PHYSICS + 0x18), 9);
        assert_eq!(mem.u32(PHYSICS_GLOBAL + 8), 7);
        assert_eq!(mem.u32(0x4018), 11);
        lower(&core, &mut mem);
        assert_eq!(mem.u32(PHYSICS + 0x18), 9);
        assert_eq!(f64::load(&mem, STATE + 0x20), 2.5);
        assert_eq!(mem.u32(PHYSICS_GLOBAL + 8), 3);
    }
}
