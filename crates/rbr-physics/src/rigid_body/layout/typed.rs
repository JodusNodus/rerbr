//! The rigid body's store over the entity table: a held word is the typed state's, any other the image's.
//! The held solids themselves ([`Solid`], [`HeldSolid`], the own tables) live in `rbr-world`
//! (`entities::layout::solid`), split out with the entity table; this module keeps the store view over
//! them and re-exports them.

use super::mem_store::SolidWords;
use crate::car_body::layout::CarOwn;
use crate::entities::layout::Entities;
use crate::mem::Mem;
use crate::store::defs::WorldDefs;
use crate::store::Raw;

#[allow(unused_imports)]
pub use rbr_world::entities::layout::solid::{
    HeldSolid, Mounted, OwnTable, Solid, WheelState, HELD, HINGED_OWN, MOUNTED_OWN, OWN_WORDS, WHEEL_OWN,
};

/// The rigid body's store over the entity table: a held word is the typed state's, any other the image's.
pub struct SolidView<'a> {
    mem: &'a mut Mem,
    entities: &'a Entities,
    defs: Option<&'a WorldDefs>,
    car: Option<&'a CarOwn>,
    link_targets: Option<&'a crate::store::typed::LinkTargets>,
    drag_flags: Option<u32>,
    debug_flags: Option<u32>,
    hinges: Option<&'a [crate::store::defs::Held<crate::entities::layout::HingeDef>]>,
    damage_handler: Option<&'a crate::car_body::layout::DamageHandlerOwn>,
    collision: Option<&'a crate::collision::layout::SolverState>,
}

impl<'a> SolidView<'a> {
    /// The word at `at` inside the damage handler's span where a typed home there holds it: the handler object's, or
    /// a registered hinge link target's (`SimEFE0`'s link flag).
    #[inline]
    fn handler_word(&self, at: u32) -> Option<u32> {
        let handler = self.damage_handler.filter(|h| h.spans(at))?;
        handler.word(at).or_else(|| self.link_targets.and_then(|t| t.borrow().get(&at).copied()))
    }

    /// Stores the word at `at` in its home of [`SolidView::handler_word`]; false where none holds it.
    #[inline]
    fn set_handler_word(&mut self, at: u32, value: u32) -> bool {
        let Some(handler) = self.damage_handler.filter(|h| h.spans(at)) else { return false };
        if handler.set_word(at, value) {
            return true;
        }
        match self.link_targets.and_then(|t| t.borrow_mut().get_mut(&at).map(|word| *word = value)) {
            Some(()) => true,
            None => false,
        }
    }

    /// The store over `mem` with `entities` held.
    pub fn new(mem: &'a mut Mem, entities: &'a Entities) -> Self {
        SolidView {
            mem,
            entities,
            defs: None,
            car: None,
            link_targets: None,
            drag_flags: None,
            debug_flags: None,
            hinges: None,
            damage_handler: None,
            collision: None,
        }
    }

    /// The view with the step's held definitions.
    pub fn with_defs(self, defs: Option<&'a WorldDefs>) -> Self {
        SolidView { defs, ..self }
    }

    /// The view with the car's typed state held too (the car words the hinge ports read).
    pub fn with_car(self, car: Option<&'a CarOwn>) -> Self {
        SolidView { car, ..self }
    }

    /// The view with the hinge link targets held too (the detach's cleared words).
    pub fn with_link_targets(self, link_targets: Option<&'a crate::store::typed::LinkTargets>) -> Self {
        SolidView { link_targets, ..self }
    }

    /// The view with the physics object's drag gate word held.
    pub fn with_drag_flags(self, drag_flags: Option<u32>) -> Self {
        SolidView { drag_flags, ..self }
    }

    /// The view with the physics definition's debug flags word held (the impulse tail's ring gate).
    pub fn with_debug_flags(self, debug_flags: Option<u32>) -> Self {
        SolidView { debug_flags, ..self }
    }

    /// The view with the hinged bodies' decoded definitions held (`store::defs`).
    pub fn with_hinges(
        self,
        hinges: Option<&'a [crate::store::defs::Held<crate::entities::layout::HingeDef>]>,
    ) -> Self {
        SolidView { hinges, ..self }
    }

    /// The held hinged definitions, where given.
    pub(crate) fn hinge_defs(&self) -> Option<&'a [crate::store::defs::Held<crate::entities::layout::HingeDef>]> {
        self.hinges
    }

    /// The view with the damage handler held too (the damage words the rigid-body ports touch).
    pub fn with_damage_handler(self, damage_handler: Option<&'a crate::car_body::layout::DamageHandlerOwn>) -> Self {
        SolidView { damage_handler, ..self }
    }

    /// The view with the collision's held records too (an event record is a frame node the walks read).
    pub fn with_collision(self, collision: Option<&'a crate::collision::layout::SolverState>) -> Self {
        SolidView { collision, ..self }
    }

    /// Whether the damage handler or the car's typed words hold the word at `at` (a block there goes word by word).
    fn word_held(&self, at: u32) -> bool {
        self.damage_handler.is_some_and(|h| h.word(at).is_some())
            || self.car.is_some_and(|c| c.address_word(at).is_some())
    }

    /// The car's typed state, where given.
    pub(crate) fn car(&self) -> Option<&'a CarOwn> {
        self.car
    }

    /// The entity table the view reads held words through.
    pub(crate) fn entities(&self) -> &'a Entities {
        self.entities
    }
}

/// The view's word accesses resolve a held solid's words too (a pointer a caller passes may point into a solid); the
/// bytes and `mem()` are the image's.
impl Raw for SolidView<'_> {
    #[inline]
    fn mem(&self) -> &Mem {
        self.mem
    }
    #[inline]
    fn mem_mut(&mut self) -> &mut Mem {
        self.mem
    }
    #[inline]
    fn u32(&self, at: u32) -> u32 {
        self.word(at)
    }
    #[inline]
    fn f32(&self, at: u32) -> f32 {
        f32::from_bits(self.word(at))
    }
    #[inline]
    fn u32s<const N: usize>(&self, at: u32) -> [u32; N] {
        self.words(at)
    }
    #[inline]
    fn f32s<const N: usize>(&self, at: u32) -> [f32; N] {
        self.words::<N>(at).map(f32::from_bits)
    }
    #[inline]
    fn set_u32(&mut self, at: u32, value: u32) {
        self.set_word(at, value)
    }
    #[inline]
    fn u8(&self, at: u32) -> u8 {
        match self.damage_handler.and_then(|h| h.word(at & !3)) {
            Some(w) => w.to_le_bytes()[(at & 3) as usize],
            None => self.mem.u8(at),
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
    fn set_f32(&mut self, at: u32, value: f32) {
        self.set_word(at, value.to_bits())
    }
}

impl crate::physics_core::layout::EntityListStore for SolidView<'_> {
    #[inline]
    fn list_word(&self, at: u32) -> u32 {
        self.entities.read(at).unwrap_or_else(|| self.mem.u32(at))
    }
    #[inline]
    fn set_list_word(&mut self, at: u32, value: u32) {
        if !self.entities.write(at, value) {
            self.mem.set_u32(at, value)
        }
    }
}

impl SolidWords for SolidView<'_> {
    #[inline]
    fn held_defs(&self) -> Option<&WorldDefs> {
        self.defs
    }

    #[inline]
    fn record_word(&self, at: u32) -> Option<u32> {
        self.collision.and_then(|c| c.word(Some(self.entities), at)).or_else(|| self.entities.read(at))
    }

    #[inline]
    fn node_at(&self, at: u32) -> Option<crate::entities::walk::Node> {
        self.entities.node_at(at)
    }

    #[inline]
    fn word(&self, at: u32) -> u32 {
        if let Some(word) = self.handler_word(at) {
            return word;
        }
        if let Some(word) = self.car.and_then(|own| own.address_word(at)) {
            return word;
        }
        // The car's sort key (its +0x30 word, `Body::state_owner` there) is the car state's held
        // word: the awake walk reads it here, never the retired image copy.
        match self.car.filter(|own| at == own.at + 0x30) {
            Some(own) => own
                .read(own.at, crate::car_body::layout::slot::sort_key)
                .unwrap_or_else(|| self.entities.word(self.mem, at)),
            None => self.entities.word(self.mem, at),
        }
    }

    #[inline]
    fn set_word(&mut self, at: u32, value: u32) {
        if self.set_handler_word(at, value) || self.car.is_some_and(|own| own.set_address_word(at, value)) {
            return;
        }
        match self.car.filter(|own| at == own.at + 0x30) {
            Some(own) => {
                own.write(own.at, crate::car_body::layout::slot::sort_key, value);
            }
            None => self.entities.set_word(self.mem, at, value),
        }
    }

    fn drag_flags(&self) -> u32 {
        self.drag_flags.unwrap_or_else(|| self.mem.u32(crate::exe_view::physics(self.mem) + 0x38))
    }

    fn debug_flags_word(&self) -> u32 {
        self.debug_flags.unwrap_or_else(|| crate::physics_core::layout::def_debug_flags(self.mem))
    }

    fn sort_key_word(&self, this: u32) -> Option<u32> {
        self.car.filter(|own| this == own.at).and_then(|own| own.read(own.at, crate::car_body::layout::slot::sort_key))
    }

    fn link_target_word(&self, at: u32) -> Option<u32> {
        self.link_targets.map(|targets| *targets.borrow().get(&at).expect("a hinge link target registers at attach"))
    }

    fn set_link_target_word(&mut self, at: u32, value: u32) -> bool {
        match self.link_targets {
            Some(targets) => {
                *targets.borrow_mut().get_mut(&at).expect("a hinge link target registers at attach") = value;
                true
            }
            None => false,
        }
    }

    #[inline]
    fn words<const N: usize>(&self, at: u32) -> [u32; N] {
        // A block inside the damage handler goes word by word through its typed words; the rest through the held
        // entities.
        match self.word_held(at) {
            true => std::array::from_fn(|k| self.word(at + 4 * k as u32)),
            false => self.entities.words(self.mem, at),
        }
    }

    #[inline]
    fn set_words4(&mut self, at: u32, words: [u32; 4]) {
        match self.word_held(at) {
            true => {
                for (k, word) in words.iter().enumerate() {
                    self.set_word(at + 4 * k as u32, *word);
                }
            }
            false => self.entities.set_words4(self.mem, at, words),
        }
    }
    #[inline]
    fn held(&self, this: u32) -> Option<&HeldSolid> {
        self.entities.held(this)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        ACCEL_ANGULAR_EST, ACCEL_ANGULAR_FILT, ACCEL_LINEAR_EST, ACCEL_LINEAR_FILT, ANGULAR_ACCEL, ANGULAR_VELOCITY,
        FORCE_ACCUM, LINEAR_ACCEL, LINEAR_VELOCITY, ORIENTATION, POSITION, PREV_ANGULAR_VELOCITY, PREV_LINEAR_VELOCITY,
        SCRATCH_ACCUM, SLEEP_TIMER, START_ANGULAR_VELOCITY, START_LINEAR_VELOCITY, START_ORIENTATION, START_POSITION,
        STEP_FLAGS, WINDOW_PROGRESS,
    };
    use super::*;
    use crate::car_body::layout::hinged_slot;
    use crate::entities::layout::Hinged;
    use crate::rigid_body::store::RigidStore;
    use crate::store::check_table;
    use crate::store::Object;

    #[test]
    fn table_is_ordered_and_fits_and_names_the_layout() {
        check_table::<Solid>();
        for (at, named) in [
            (Solid::orientation.at, ORIENTATION),
            (Solid::position.at, POSITION),
            (Solid::angular_velocity.at, ANGULAR_VELOCITY),
            (Solid::linear_velocity.at, LINEAR_VELOCITY),
            (Solid::prev_angular_velocity.at, PREV_ANGULAR_VELOCITY),
            (Solid::prev_linear_velocity.at, PREV_LINEAR_VELOCITY),
            (Solid::accel_linear_est.at, ACCEL_LINEAR_EST),
            (Solid::accel_angular_est.at, ACCEL_ANGULAR_EST),
            (Solid::accel_linear_filt.at, ACCEL_LINEAR_FILT),
            (Solid::accel_angular_filt.at, ACCEL_ANGULAR_FILT),
            (Solid::sleep_timer.at, SLEEP_TIMER),
            (Solid::progress.at, WINDOW_PROGRESS),
            (Solid::start_orientation.at, START_ORIENTATION),
            (Solid::start_angular_velocity.at, START_ANGULAR_VELOCITY),
            (Solid::scratch.at, SCRATCH_ACCUM),
            (Solid::angular_accel.at, ANGULAR_ACCEL),
            (Solid::start_position.at, START_POSITION),
            (Solid::start_linear_velocity.at, START_LINEAR_VELOCITY),
            (Solid::force.at, FORCE_ACCUM),
            (Solid::linear_accel.at, LINEAR_ACCEL),
            (Solid::step_flags.at, STEP_FLAGS),
        ] {
            assert_eq!(at, named);
        }
        for f in Solid::FIELDS {
            assert!(HELD.start <= f.at && f.at + f.len <= HELD.end, "{} outside the held span", f.name);
        }
        // The own tables: whole words in their span, the object sizes the constructors allocate.
        crate::store::check_table::<Hinged>();
        crate::store::check_table::<Mounted>();
        assert_eq!(Hinged::SIZE, crate::entities::layout::HINGED_SIZE);
        assert_eq!(Mounted::SIZE, crate::physics_core::layout::mounted_body::BODY_SIZE);
        for t in [&HINGED_OWN, &MOUNTED_OWN] {
            let last = t.fields.last().unwrap();
            assert!(last.at + last.len <= t.start + 4 * OWN_WORDS as u32, "an own table past its span");
        }
    }

    /// An empty physics state (its entity lists hold nothing), so [`Entities::lift`] finds no props; its address.
    fn empty_state(mem: &mut Mem) -> u32 {
        use crate::physics_core::layout::PHYSICS_GLOBAL;
        let (physics, state) = (0x30000, 0x31000);
        mem.map(PHYSICS_GLOBAL, &[0; 4]);
        mem.set_u32(PHYSICS_GLOBAL, physics);
        mem.map(physics, &[0; 0x24]);
        mem.set_u32(physics + 0x20, state);
        mem.map(state, &[0; 0x490]);
        state
    }

    /// A hinged body's own words are held with its solid: read and written held, the rest the image's.
    #[test]
    fn hinged_own_words_are_held_with_the_solid() {
        let (car, hinged) = (0x10000, 0x20000);
        let mut mem = Mem::new();
        empty_state(&mut mem);
        mem.map(car, &[0; 0x1d60]);
        mem.map(hinged, &[0; 0x660]);
        mem.set_u32(car, 0x0073_8b44);
        mem.set_u32(hinged, 0x0073_d23c);
        mem.set_u32(hinged_slot(car, 0), hinged);
        mem.set_f32(hinged + Hinged::angle.at, 0.5);
        mem.set_u32(hinged + 0x3f8, 7);
        let entities = Entities::lift(&mem, car, &[]);
        assert_eq!(entities.read(hinged + Hinged::angle.at), Some(0.5f32.to_bits()));
        assert_eq!(entities.read(hinged + 0x3f8), Some(7), "the angle block's second word is held with the block");
        assert!(entities.write(hinged + Hinged::solved.at, 2.0f32.to_bits()));
        assert!(entities.write(hinged + 0x610, 1), "the walk's output is held");
        assert!(entities.write(hinged + Hinged::link.at, 0x1234), "the link pointer is held");
        assert_eq!(mem.f32(hinged + Hinged::solved.at), 0.0);
        assert_eq!(entities.read(hinged + Hinged::solved.at), Some(2.0f32.to_bits()));
        assert!(entities.owned().iter().any(|(r, name)| r.start == hinged + 0x624 && name == "hinged0 solid solved"));
    }

    /// The world's other solids are held with the car's: a `CSolid` in an entity list lifts too, its words typed.
    #[test]
    fn props_are_held_with_the_car() {
        use crate::physics_core::layout::entity_list;
        let (car, prop) = (0x10000, 0x20000);
        let mut mem = Mem::new();
        let state = empty_state(&mut mem);
        mem.map(car, &[0; 0x1d60]);
        mem.map(prop, &[0; 0x3d0]);
        mem.set_u32(car, 0x0073_8b44);
        mem.set_u32(prop, super::super::SOLID_VTABLE);
        mem.set_f32(prop + POSITION, 1.0);
        let list = entity_list(state, false, true, false);
        mem.set_u32(list, prop);
        mem.set_u32(list + 4, prop);
        mem.set_u32(list + 8, 1);
        mem.set_u32(prop + 0x18, list);
        let entities = Entities::lift(&mem, car, &[]);
        assert!(entities.id(prop).is_some());
        assert_eq!(entities.read(prop + POSITION), Some(1.0f32.to_bits()));
        assert!(entities.write(prop + LINEAR_VELOCITY, 2.0f32.to_bits()));
        assert_eq!(mem.f32(prop + LINEAR_VELOCITY), 0.0);
        assert_eq!(entities.read(prop + LINEAR_VELOCITY), Some(2.0f32.to_bits()));
        assert!(entities.owned().iter().any(|(r, name)| r.start == prop + 0x140 && name == "prop solid position"));
    }

    /// A held solid's words are its typed state's, the rest the image's.
    #[test]
    fn view_reads_and_writes_held_words_only() {
        let (car, other) = (0x10000, 0x20000);
        let mut mem = Mem::new();
        empty_state(&mut mem);
        mem.map(car, &[0; 0x1d60]);
        mem.map(other, &[0; 0x400]);
        mem.set_u32(car, 0x0073_8b44);
        mem.set_f32(car + POSITION, 1.0);
        mem.set_u32(car + 0x34, 0x1234);
        let entities = Entities::lift(&mem, car, &[]);
        assert!(entities.id(car).is_some());
        let mut view = SolidView::new(&mut mem, &entities);
        assert_eq!(view.position(car).x, 1.0);
        view.store_linear_velocity(car, crate::math::vec::Vec4 { x: 2.0, y: 3.0, z: 4.0, w: 5.0 });
        view.store_linear_velocity(other, crate::math::vec::Vec4 { x: 6.0, y: 0.0, z: 0.0, w: 0.0 });
        assert_eq!(view.u32(car + 0x34), 0x1234);
        assert_eq!(mem.f32(car + LINEAR_VELOCITY), 0.0);
        assert_eq!(mem.f32(other + LINEAR_VELOCITY), 6.0);
        let velocity = |k: u32| entities.read(car + LINEAR_VELOCITY + 4 * k).map(f32::from_bits);
        assert_eq!((0..4).map(velocity).collect::<Vec<_>>(), [2.0, 3.0, 4.0, 5.0].map(Some));
    }
}
