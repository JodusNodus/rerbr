//! The world's solids in typed storage (`notes/physics.md` "Store seam"): the `CSolid` words a step writes ([`Solid`]:
//! pose, matrix, velocities, the window's and the integrator's vectors, the accumulators, the sleep words), for the car's
//! own solids (the car, its wheels and its hinged and mounted bodies) and the stage's props (one entity table,
//! keyed by the solid's address), and their store ([`SolidView`]: a held word is the typed state's, any other
//! the image's). The pointers, the flags byte, the NTweak headers and dirty words (`SetDirty`), the scale `+0xd0`, the
//! state's diagonal and gate and the scratch block's pointers and unlisted words stay in the image. The step holds them
//! (from `Typed::at_boot`); their readers at their addresses in other subsystems run on `SolidWords` stores (notes).

use std::cell::Cell;
use std::ops::Range;

use super::mem_store::SolidWords;
use crate::car_body::layout::CarOwn;
use crate::entities::layout::Entities;
use crate::entities::layout::Hinged;
use crate::mem::Mem;
use crate::physics_core::layout::mounted_body::Mounted;
use crate::store::defs::Defs;
use crate::store::{Field, FieldInfo, Object, Raw, Value};

crate::object! {
    /// The words of a `CSolid` a step writes (names by use, `Body`'s; offsets the solid's). The quaternions and vectors
    /// are four words each; `matrix` is the state's matrix (`+0xe0 + 0x30`) and the word after it.
    pub struct Solid, size 0x3d0 {
        orientation @ 0x100: [f32; 4],
        matrix @ 0x110: [f32; 10],
        position @ 0x140: [f32; 4],
        extent @ 0x150: [f32; 4],
        sampled_dirty @ 0x178: u32,
        sampled @ 0x17c: f32,
        angular_velocity @ 0x190: [f32; 4],
        linear_velocity @ 0x1c0: [f32; 4],
        dirty @ 0x1d8: u32,
        is_active @ 0x1dc: u32,
        tweak_b_dirty @ 0x1e8: u32,
        very_soft @ 0x1ec: u32,
        prev_angular_velocity @ 0x200: [f32; 4],
        prev_linear_velocity @ 0x220: [f32; 4],
        accel_linear_est @ 0x230: [f32; 4],
        accel_angular_est @ 0x240: [f32; 4],
        accel_linear_filt @ 0x250: [f32; 4],
        accel_angular_filt @ 0x260: [f32; 4],
        sleep_timer @ 0x270: f32,
        sleep_armed @ 0x274: u32,
        progress @ 0x290: f32,
        start_orientation @ 0x2a0: [f32; 4],
        start_angular_velocity @ 0x2e0: [f32; 4],
        scratch_v70 @ 0x2f0: [f32; 4],
        scratch_v80 @ 0x300: [f32; 4],
        scratch @ 0x310: [f32; 4],
        angular_accel @ 0x320: [f32; 4],
        start_position @ 0x330: [f32; 4],
        start_linear_velocity @ 0x340: [f32; 4],
        scratch_vd0 @ 0x350: [f32; 4],
        scratch_ve0 @ 0x360: [f32; 4],
        force @ 0x370: [f32; 4],
        linear_accel @ 0x380: [f32; 4],
        scratch_w110 @ 0x390: u32,
        scratch_v120 @ 0x3a0: [f32; 4],
        scratch_w130 @ 0x3b0: u32,
        step_flags @ 0x3b4: u32,
        ring_tail @ 0x3c8: u32,
    }
}

/// The span of a solid its table covers: a word outside it is never typed.
pub(crate) const HELD: Range<u32> = 0x100..0x3cc;

/// The words of the held span.
const WORDS: usize = ((HELD.end - HELD.start) / 4) as usize;

/// For each word of the held span, whether [`Solid`]'s table names it (a word it does not is the image's).
const NAMED: [bool; WORDS] = {
    const ALL: [(u8, u16); (Solid::SIZE / 4) as usize] = crate::store::word_fields(Solid::FIELDS);
    let mut out = [false; WORDS];
    let mut k = 0;
    while k < WORDS {
        out[k] = ALL[k + (HELD.start / 4) as usize].0 != u8::MAX;
        k += 1;
    }
    out
};

/// The runs of named words in the held span (word indices `from..to`), and their count.
const RUNS_MAX: usize = 32;
const RUNS_AND_LEN: ([(u8, u8); RUNS_MAX], usize) = {
    let (mut runs, mut n, mut k) = ([(0, 0); RUNS_MAX], 0, 0);
    while k < WORDS {
        if NAMED[k] && (k == 0 || !NAMED[k - 1]) {
            runs[n].0 = k as u8;
        }
        if NAMED[k] && (k + 1 == WORDS || !NAMED[k + 1]) {
            runs[n].1 = (k + 1) as u8;
            n += 1;
        }
        k += 1;
    }
    (runs, n)
};
const RUNS: [(u8, u8); RUNS_MAX] = RUNS_AND_LEN.0;
const RUNS_LEN: usize = RUNS_AND_LEN.1;

/// The index in the held span of the word at byte `off` of a solid, where [`Solid`]'s table names it.
#[inline]
fn slot(off: u32) -> Option<usize> {
    let k = off.wrapping_sub(HELD.start);
    let i = (k / 4) as usize;
    (k.is_multiple_of(4) && i < WORDS && NAMED[i]).then_some(i)
}

/// The words of a body's own past its solid's that its table names (a hinged body's [`Hinged`], a mounted body's
/// [`Mounted`]), at most [`OWN_WORDS`] from the first: the object's size, its fields and, for each word from the first,
/// whether a field names it.
#[derive(Debug)]
pub struct OwnTable {
    pub size: u32,
    pub fields: &'static [FieldInfo],
    start: u32,
    named: [bool; OWN_WORDS],
}

/// The words an own table spans at most.
const OWN_WORDS: usize = 0xa0;

const fn own_table(size: u32, fields: &'static [FieldInfo]) -> OwnTable {
    let start = fields[0].at;
    assert!(start >= Solid::SIZE, "a body's own words follow its solid's");
    let mut named = [false; OWN_WORDS];
    let mut f = 0;
    while f < fields.len() {
        let (at, len) = (fields[f].at, fields[f].len);
        assert!(at % 4 == 0 && len % 4 == 0 && at + len <= size, "own fields are whole words in the object");
        let mut w = (at - start) / 4;
        while w < (at - start + len) / 4 {
            named[w as usize] = true;
            w += 1;
        }
        f += 1;
    }
    OwnTable { size, fields, start, named }
}

crate::object! {
    /// A wheel's own state (the embedded `E47SolidState` at `+0x3d0`, `wheel::layout::STATE`): the orientation it
    /// refreshes its rotation from and the rotation matrix `Vf17x` writes each step (the state's `+0x20` and `+0x30`),
    /// and the diagonal scale and its gate (`+0x70`/`+0x7c`) the state constructor sets and `Vf17x` reads each refresh.
    pub struct WheelState, size 0x450 {
        orientation @ 0x3f0: [f32; 4],
        matrix @ 0x400: [f32; 9],
        diagonal @ 0x440: [f32; 3],
        gate @ 0x44c: f32,
    }
}

/// The hinged, the mounted body's and the wheel's own tables.
pub static HINGED_OWN: OwnTable = own_table(Hinged::SIZE, Hinged::FIELDS);
pub static MOUNTED_OWN: OwnTable = own_table(Mounted::SIZE, Mounted::FIELDS);
pub static WHEEL_OWN: OwnTable = own_table(WheelState::SIZE, WheelState::FIELDS);

impl OwnTable {
    /// The index of the word at byte `off` of the body, where the table names it.
    #[inline]
    fn slot(&self, off: u32) -> Option<usize> {
        let k = off.wrapping_sub(self.start);
        let i = (k / 4) as usize;
        (k.is_multiple_of(4) && i < OWN_WORDS && self.named[i]).then_some(i)
    }

    /// The runs of named words (word indices `from..to`).
    fn runs(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        let mut k = 0;
        std::iter::from_fn(move || {
            let from = (k..OWN_WORDS).find(|&i| self.named[i])?;
            let to = (from..OWN_WORDS).find(|&i| !self.named[i]).unwrap_or(OWN_WORDS);
            k = to;
            Some(from..to)
        })
    }
}

/// A body's own words in typed storage, as [`HeldSolid`]'s (named words only).
#[derive(Clone, Debug)]
struct HeldOwn {
    table: &'static OwnTable,
    words: Cell<[u32; OWN_WORDS]>,
}

impl HeldOwn {
    /// The named words of the body at `at`, each read from the image (the others are not the body's to read).
    fn lift(mem: &Mem, at: u32, table: &'static OwnTable) -> Self {
        let mut words = [0; OWN_WORDS];
        for run in table.runs() {
            for k in run {
                words[k] = mem.u32(at + table.start + 4 * k as u32);
            }
        }
        HeldOwn { table, words: Cell::new(words) }
    }

    #[inline]
    fn cell(&self, off: u32) -> Option<&Cell<u32>> {
        self.table.slot(off).map(|i| &self.words.as_array_of_cells()[i])
    }
}

/// A solid in typed storage: its address, its name and its state, [`Solid`]'s words over the held span (one cell a
/// word, so a nested run reads and writes the same words; a word the table does not name is read and never used). A
/// hinged or a mounted body holds its own words too ([`OwnTable`]); `size` is its object's (a solid's, else its own table's).
#[derive(Clone, Debug)]
pub struct HeldSolid {
    pub at: u32,
    pub name: &'static str,
    size: u32,
    words: Cell<[u32; WORDS]>,
    own: Option<HeldOwn>,
}

impl PartialEq for HeldSolid {
    fn eq(&self, other: &Self) -> bool {
        let own = |s: &Self| s.own.as_ref().map(|o| o.words.get());
        (self.at, self.name, self.words.get(), own(self)) == (other.at, other.name, other.words.get(), own(other))
    }
}

impl HeldSolid {
    /// The solid at `at`, its span read at once, and its own words where `own` tables them.
    pub(crate) fn lift(mem: &Mem, at: u32, name: &'static str, own: Option<&'static OwnTable>) -> Self {
        let size = own.map_or(Solid::SIZE, |t| t.size);
        let own = own.map(|t| HeldOwn::lift(mem, at, t));
        HeldSolid { at, name, size, words: Cell::new(mem.u32s(at + HELD.start)), own }
    }

    /// The fields of the body's own words its table names (none for a solid alone).
    pub fn own_fields(&self) -> &'static [FieldInfo] {
        self.own.as_ref().map_or(&[], |o| o.table.fields)
    }

    /// The object's size: the bytes from `at` whose words this solid resolves.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Each named word at its byte offset in the object, the solid's then its own, as (offset, typed value): the
    /// frame record's lay-over.
    pub fn each_word(&self, mut f: impl FnMut(u32, u32)) {
        let words = self.words.get();
        for &(from, to) in &RUNS[..RUNS_LEN] {
            for (k, &word) in words.iter().enumerate().take(to as usize).skip(from as usize) {
                f(HELD.start + 4 * k as u32, word);
            }
        }
        if let Some(own) = &self.own {
            let own_words = own.words.get();
            for run in own.table.runs() {
                for k in run {
                    f(own.table.start + 4 * k as u32, own_words[k]);
                }
            }
        }
    }

    /// Each named word in turn, the solid's then its own (for the typed-state hash).
    pub fn for_each_word(&self, mut f: impl FnMut(u32)) {
        let words = self.words.get();
        for &(from, to) in &RUNS[..RUNS_LEN] {
            words[from as usize..to as usize].iter().for_each(|&w| f(w));
        }
        if let Some(own) = &self.own {
            let own_words = own.words.get();
            own.table.runs().flatten().for_each(|k| f(own_words[k]));
        }
    }

    #[inline]
    fn cells(&self) -> &[Cell<u32>; WORDS] {
        self.words.as_array_of_cells()
    }

    /// The word at byte `off` of the solid, where its table (or its own) names it.
    #[inline]
    pub fn word(&self, off: u32) -> Option<u32> {
        match slot(off) {
            Some(i) => Some(self.cells()[i].get()),
            None => self.own.as_ref()?.cell(off).map(Cell::get),
        }
    }

    /// Stores the word at byte `off` of the solid; false where its table (or its own) does not name it.
    #[inline]
    pub fn set_word(&self, off: u32, value: u32) -> bool {
        match slot(off) {
            Some(i) => {
                self.cells()[i].set(value);
                true
            }
            None => match self.own.as_ref().and_then(|o| o.cell(off)) {
                Some(c) => {
                    c.set(value);
                    true
                }
                None => false,
            },
        }
    }

    /// The field `f` of [`Solid`].
    #[inline]
    pub fn get<T: Value + Default>(&self, f: Field<T>) -> T {
        let mut value = T::default();
        let first = ((f.at - HELD.start) / 4) as usize;
        for k in 0..T::LEN / 4 {
            value.set_word(k, self.cells()[first + k as usize].get());
        }
        value
    }

    /// Stores the field `f` of [`Solid`].
    #[inline]
    pub fn set<T: Value>(&self, f: Field<T>, value: T) {
        let first = ((f.at - HELD.start) / 4) as usize;
        for k in 0..T::LEN / 4 {
            self.cells()[first + k as usize].set(value.word(k).expect("a field of whole words"));
        }
    }

    /// The own word at byte `at` of the body (a hinged or mounted body's [`OwnTable`] names it).
    fn own_cell(&self, at: u32) -> &Cell<u32> {
        let own = self.own.as_ref().unwrap_or_else(|| panic!("{} has no own words", self.name));
        own.cell(at).unwrap_or_else(|| panic!("{} holds no own word at {at:#x}", self.name))
    }

    /// The own field `f` (the body's [`OwnTable`] names it: a hinged body's [`Hinged`], a mounted body's [`Mounted`]).
    pub fn own<T: Value + Default>(&self, f: Field<T>) -> T {
        let mut value = T::default();
        for k in 0..T::LEN / 4 {
            value.set_word(k, self.own_cell(f.at + 4 * k).get());
        }
        value
    }

    /// Stores the own field `f`.
    pub fn set_own<T: Value>(&self, f: Field<T>, value: T) {
        for k in 0..T::LEN / 4 {
            self.own_cell(f.at + 4 * k).set(value.word(k).expect("a field of whole words"));
        }
    }
}

/// The rigid body's store over the entity table: a held word is the typed state's, any other the image's.
pub struct SolidView<'a> {
    mem: &'a mut Mem,
    entities: &'a Entities,
    defs: Option<&'a Defs>,
    car: Option<&'a CarOwn>,
    link_targets: Option<&'a crate::store::typed::LinkTargets>,
    drag_flags: Option<u32>,
    debug_flags: Option<u32>,
    hinges: Option<&'a [crate::store::defs::Held<crate::entities::layout::HingeDef>]>,
    damage_handler: Option<&'a crate::car_body::layout::DamageHandlerOwn>,
    collision: Option<&'a crate::collision::layout::CarCollision>,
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
    pub fn with_defs(self, defs: Option<&'a Defs>) -> Self {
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
    pub fn with_collision(self, collision: Option<&'a crate::collision::layout::CarCollision>) -> Self {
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
    fn image(&mut self) -> Option<&mut Mem> {
        None
    }

    #[inline]
    fn image_ref(&self) -> Option<&Mem> {
        None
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
        // A held definition's word (the solids' and hinged bodies' definitions, the physics settings):
        // the definitions' only copy after the boot.
        if let Some(word) = self.defs.and_then(|d| d.blocks.get(at)) {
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
        // A block inside the damage handler, or a held definition block, goes word by word through its typed
        // words (`word` serves the definitions); the rest through the held entities.
        match self.word_held(at) || self.defs.is_some_and(|d| d.blocks.owns(at, 4 * N)) {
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
