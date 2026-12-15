//! The engine's typed state on the image (`notes/physics.md` "Store seam"): its tables ([`EngineObj`], the `CEngine`'s
//! own words a step changes; [`EngineStateObj`], its state's), where they live ([`EngineImage`]) with their lift and
//! lower, the car's engine in typed storage ([`CarEngine`]), its store ([`EngineView`]).
//!
//! The engine's ports reach its words by the original's offsets from `this` and the state (the intake entries, the
//! damper blocks and the lanes are records several kernels read differently), so the view serves the store's words
//! (`Raw`): a word a held engine's table names is its typed state's, any other the image's. The records load and
//! store through those words, as do the damper blocks. A step does not lower the engine: the typed state is the
//! only copy from the first step (the lift and lower remain for the boot image and the per-call path). The
//! pointers, the option block (the damage handler's engine block: its functors and NGP's engine wrapper read and
//! write it there) and the state's `EngineNoise` payload (`+0x2c..+0x5c`, read at its address by the emit's
//! listeners; the misfire output at `+0x3c` is its only record word) stay in the image. A step's view also serves
//! the engine's definition from the step's held definitions (`store::defs`, read only; `EngineDefinition`).

use std::cell::RefCell;
use std::ops::Range;

use super::drive_objects::{IntLane, Lane};
use super::engine_definition::EngineDefinition;
use super::engine_objects::{EngineObjects, ENGINE_DEF_PTR, ENGINE_OPTIONS_PTR, ENGINE_STATE_PTR};
use crate::mem::Mem;
use crate::store::defs::{self, DefBlocks, Defs, Held};
use crate::store::{Object, Raw, Tabled};

crate::object! {
    /// `CEngine`'s own words a step changes (the car's `+0x690`). The pedal is the scratch's first `CReal` (`+0x14`),
    /// its cosine the second (`+0x24`, `SimEBB0`); `heat_total` the `CReal` at `+0x4c` (`Sim8610`). The heat rates are
    /// `Sim8890`'s outputs (the radiator's, the sim's accumulated, the engine's), `abs_term` `Sim8B20`'s, `signal` and
    /// `stall_sum` `Sim8CF0`'s, `heat_output` `Sim8890`'s clamped sum.
    #[derive(Default)]
    pub struct EngineObj, size 0x19c {
        crank_delta @ 0x10: f32,
        pedal @ 0x1c: Lane,
        pedal_cosine @ 0x2c: Lane,
        heat_total @ 0x54: Lane,
        radiator_rate @ 0x64: f32,
        heat_rate @ 0x68: f32,
        engine_rate @ 0x6c: f32,
        abs_term @ 0x78: f32,
        signal @ 0x184: f32,
        stall_sum @ 0x190: f32,
        misfire_level @ 0x194: f32,
        heat_output @ 0x198: f32,
    }
}

crate::object! {
    /// `CEngine::CState`'s words a step changes, outside its `EngineNoise` payload (names by use in
    /// `EngineState`). `radiator` and `coolant` are `Sim8890`'s two weighted values (`+0x28` the coolant temperature),
    /// `boost` and `band` the turbo's two damper blocks (`+0x68` the boost pressure), `entries` the four intake entries
    /// (0x38 bytes each: `Sim8D90`'s key and value, `SimD6F0`'s split, `SimED70`'s curve, `Sim80D0`'s flow words). The
    /// lanes are `CReal`s' dirty and value words; `cycle` the step counter `Sim8E20` counts (an unsigned's).
    #[derive(Default)]
    pub struct EngineStateObj, size 0x280 {
        misfire @ 0x10: [f32; 3],
        radiator @ 0x1c: [f32; 2],
        coolant @ 0x24: [f32; 2],
        /// The speed copy (`Sim8CF0` writes `speed` there) and the engine word it sets beside it.
        speed_copy @ 0x2c: f32,
        engine_word_copy @ 0x30: u32,
        /// The turbo step's words: the turbo speed's copy, the boost pressure scaled by the air's inverse
        /// pressure, and the excess flow and ratio the blow-off terms leave.
        turbo_speed_copy @ 0x34: f32,
        boost_scaled @ 0x38: f32,
        /// The misfire output word (`Sim8CF0`'s counterpart in the state record).
        misfire_out @ 0x3c: f32,
        /// `Sim8890`'s radiator flow (`overheat_step`'s output at +0x40).
        radiator_flow @ 0x40: f32,
        excess_flow @ 0x44: f32,
        excess_ratio @ 0x48: f32,
        /// The four cylinders' fired flags (`slot_roll`: 1 when the slot fires).
        cylinder_fired @ 0x4c: [u32; 4],
        turbo_speed @ 0x5c: f32,
        boost @ 0x60: [f32; 4],
        band @ 0x70: [f32; 4],
        extra_stage @ 0x80: f32,
        extra_share @ 0x84: f32,
        entries @ 0x88: [[u32; 14]; 4],
        cut_flags @ 0x168: [u32; 4],
        crank_angle @ 0x178: f32,
        crank_count @ 0x17c: u32,
        crank_count_prev @ 0x180: u32,
        signed_rate @ 0x184: f32,
        speed @ 0x188: f32,
        intake_temperature @ 0x1a4: Lane,
        intake_pressure @ 0x1b4: Lane,
        intake_flow @ 0x1d4: Lane,
        air_numerator @ 0x1dc: f32,
        entry_torque @ 0x1e0: f32,
        /// The headers (vtable, name) of the `CReal`s at `+0x1e4`/`+0x1f4` whose dirty word and value are
        /// `smoothed`/`solved`: constant after boot, held so the state record has no gap.
        smoothed_header @ 0x1e4: [u32; 2],
        smoothed @ 0x1ec: Lane,
        solved_header @ 0x1f4: [u32; 2],
        solved @ 0x1fc: Lane,
        torque_average @ 0x20c: Lane,
        signed_average @ 0x21c: Lane,
        cycle @ 0x230: IntLane,
        torque_accum @ 0x238: f32,
        threshold_value @ 0x23c: f32,
        abs_value @ 0x248: Lane,
        scaled_value @ 0x258: Lane,
        compliance @ 0x268: Lane,
        torque @ 0x270: f32,
    }
}

/// The engine's typed state: its own words and its state's, and the roll table `SimD870` keeps in the exe's data (one
/// float's bits per slot).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineTyped {
    pub own: EngineObj,
    pub state: EngineStateObj,
    pub roll: [u32; 4],
}

/// The roll table's words as the image holds them.
pub fn roll_table_of(mem: &Mem) -> [u32; 4] {
    std::array::from_fn(|k| mem.u32(super::ROLL_TABLE + 4 * k as u32))
}

/// The roll table as the exe's data starts it (zero where the exe's data holds nothing): a boot's input.
pub fn roll_table_at_start() -> [u32; 4] {
    std::array::from_fn(|k| rbr_formats::exe_data::u32(super::ROLL_TABLE + 4 * k as u32).unwrap_or(0))
}

/// The roll table's index at the aligned address `at`.
#[inline(always)]
fn roll_slot(at: u32) -> Option<usize> {
    let off = at.wrapping_sub(super::ROLL_TABLE);
    (off < 16).then_some((off / 4) as usize)
}

/// `obj`'s owned words at `base + offset`, in table order, through the same `word_of` the view reads (the one
/// mapping `lower` writes and `words` lays over).
/// The engine's option block (`EngineObjects::options`, the damage handler's engine block at its
/// `+0x3aac`): the one typed home for the words its two writers share — the damage handler's seed word
/// (`+0x0`, a pointer to the seed storage) and zone floats (the damage parts at the stall terms'
/// `+0x8/+0x18/+0x28/+0x38`, the damage words at `+0x54/+0x5c/+0x60`), and the engine's roll gate
/// (`+0x4`), stage and load terms, `first_gate` health (`+0x58`/`+0x5c`) and `rev_gate` alive word
/// (`+0x74`). Held by value on `Typed` beside the engine's typed state, so a snapshot clones it; the
/// engine's and the car's views serve its range from here and every other word as before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageOptions {
    base: u32,
    words: [u32; 30],
    /// The drive's damage block (`DriveObjects::damage`, the handler's at its `+0x3a18`): the diff
    /// enables the handler's `fail_differential` clears, the released word and the `DriveDamage`
    /// fields, held beside the engine block. The gear scales (`+0x48..+0x70`) are held with it.
    drive_base: u32,
    drive_words: [u32; 37],
    /// The RNG seed storage the block's first word points at (the handler's `DAMAGE_SEED` word, stepped
    /// by its functors and read by the engine's roll): address and value.
    seed_at: u32,
    seed: u32,
}

impl Default for DamageOptions {
    fn default() -> Self {
        DamageOptions { base: 0, words: [0; 30], drive_base: 0, drive_words: [0; 37], seed_at: 0, seed: 0 }
    }
}

impl DamageOptions {
    /// The block's size in bytes (its last word is the alive word at `+0x74`).
    pub const SIZE: u32 = 0x78;
    /// The drive block's size in bytes.
    pub const DRIVE_SIZE: u32 = 37 * 4;

    /// Attaches the engine block at `base` (`CEngine::Set48`, `UpdateMrr`'s engine attach) with its `words` and the
    /// seed word its first word points at (`seed` of that address), both taken from their home before it (the
    /// damage handler).
    pub fn attach_engine(&mut self, base: u32, words: &[u32], seed: impl FnOnce(u32) -> u32) {
        self.base = base;
        self.words = words.try_into().expect("the engine block's words");
        self.seed_at = self.words[0];
        self.seed = if self.seed_at != 0 { seed(self.seed_at) } else { 0 };
    }

    /// Attaches the drive's damage block at `base` (`E39_Link3AB0`, `UpdateMrr`'s drive attach) with its `words`,
    /// taken from their home before it (the damage handler).
    pub fn attach_drive(&mut self, base: u32, words: &[u32]) {
        self.drive_base = base;
        self.drive_words = words.try_into().expect("the drive block's words");
    }

    /// The block's base address (0 without an engine).
    pub fn base(&self) -> u32 {
        self.base
    }

    /// The drive's damage block's base address (the drive's `+0x170`, the car's sensor block at `+0x620`).
    pub fn drive_base(&self) -> u32 {
        self.drive_base
    }

    /// The aligned word at `at`, where the block holds it.
    #[inline]
    pub fn word(&self, at: u32) -> Option<u32> {
        if self.seed_at != 0 && at == self.seed_at {
            return Some(self.seed);
        }
        if let Some(word) = self.drive_word(at) {
            return Some(word);
        }
        let off = at.wrapping_sub(self.base);
        (self.base != 0 && (off as usize) < self.words.len() * 4 && off.is_multiple_of(4))
            .then(|| self.words[(off / 4) as usize])
    }

    /// The drive block's word at `at`, where it holds it.
    #[inline]
    fn drive_word(&self, at: u32) -> Option<u32> {
        let off = at.wrapping_sub(self.drive_base);
        (self.drive_base != 0 && (off as usize) < self.drive_words.len() * 4 && off.is_multiple_of(4))
            .then(|| self.drive_words[(off / 4) as usize])
    }

    /// Writes the aligned word at `at`; false where the block does not hold it.
    #[inline]
    pub fn set_word(&mut self, at: u32, value: u32) -> bool {
        if self.seed_at != 0 && at == self.seed_at {
            self.seed = value;
            return true;
        }
        let doff = at.wrapping_sub(self.drive_base);
        if self.drive_base != 0 && (doff as usize) < self.drive_words.len() * 4 && doff.is_multiple_of(4) {
            self.drive_words[(doff / 4) as usize] = value;
            return true;
        }
        let off = at.wrapping_sub(self.base);
        if self.base != 0 && (off as usize) < self.words.len() * 4 && off.is_multiple_of(4) {
            self.words[(off / 4) as usize] = value;
            true
        } else {
            false
        }
    }

    /// The blocks' byte ranges, named: retired from the image and held by the gate from the end of
    /// boot.
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        let mut retired = Vec::new();
        if self.base != 0 {
            retired.push((self.base..self.base + Self::SIZE, "damage options".to_string()));
        }
        if self.seed_at != 0 {
            retired.push((self.seed_at..self.seed_at + 4, "damage seed".to_string()));
        }
        if self.drive_base != 0 {
            retired.push((self.drive_base..self.drive_base + Self::DRIVE_SIZE, "drive damage".to_string()));
        }
        retired
    }

    /// The float at `at`, where the block holds it.
    #[inline]
    pub fn float(&self, at: u32) -> Option<f32> {
        self.word(at).map(f32::from_bits)
    }

    /// Writes the float at `at`; false where the block does not hold it.
    #[inline]
    pub fn set_float(&mut self, at: u32, value: f32) -> bool {
        self.set_word(at, value.to_bits())
    }
}

fn object_words<T: Object>(obj: &T, base: u32, word_of: impl Fn(&T, u32) -> Option<u32>, out: &mut Vec<(u32, u32)>) {
    for f in T::FIELDS {
        for off in (f.at..f.at + f.len).step_by(4) {
            let word = word_of(obj, off).unwrap_or_else(|| panic!("{} +{off:#x} holds no whole word", T::NAME));
            out.push((base + off, word));
        }
    }
}

/// Where an engine's typed state lives in the image: the engine and the objects it points at (constant words, read once).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineImage {
    pub engine: u32,
    pub state: u32,
    pub def: u32,
    pub options: u32,
}

impl EngineImage {
    /// The engine at `engine`, its objects as its pointers give them.
    pub fn of(mem: &Mem, engine: u32) -> Self {
        let objects = EngineObjects::at(mem, engine);
        EngineImage { engine, state: objects.state, def: objects.def, options: objects.options }
    }

    /// The option block's pointer as the image laid it (`+0x48`, `UpdateMrr`'s attach): held here alone.
    pub fn pointer_word(&self) -> (u32, u32) {
        (self.engine + super::engine_objects::ENGINE_OPTIONS_PTR, self.options)
    }

    /// The engine's objects: the pointers read at boot.
    pub fn objects(&self) -> EngineObjects {
        EngineObjects { def: self.def, state: self.state, options: self.options }
    }

    /// The engine's typed state, read from the image.
    pub fn lift(&self, mem: &Mem) -> EngineTyped {
        EngineTyped {
            own: EngineObj::lift(mem, self.engine),
            state: EngineStateObj::lift(mem, self.state),
            roll: roll_table_of(mem),
        }
    }

    /// Every owned word of `e` at its image address, in the tables' order ([`CarEngine::image_words`]).
    pub fn words(&self, e: &EngineTyped) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        object_words(&e.own, self.engine, EngineObj::word_of, &mut out);
        object_words(&e.state, self.state, EngineStateObj::word_of, &mut out);
        out
    }

    /// Writes the engine's typed state back: every owned word, nothing else.
    pub fn lower(&self, e: &EngineTyped, mem: &mut Mem) {
        e.own.lower(mem, self.engine);
        e.state.lower(mem, self.state);
        for (k, word) in e.roll.into_iter().enumerate() {
            mem.set_u32(super::ROLL_TABLE + 4 * k as u32, word);
        }
    }

    /// The owned byte ranges with their names. The state record's own words (`misfire_out` and the
    /// damper tweaks' headers) are not owned: the boot constructors write their image copy before the typed
    /// engine is built (and may not read owned words back), so the image copy serves the per-call
    /// store until the sync at `Typed::at_boot` seeds the typed fields from it.
    pub fn owned(&self) -> impl Iterator<Item = (Range<u32>, String)> + '_ {
        let own = EngineObj::owned(self.engine).map(|r| (r, "engine".to_string()));
        let state = EngineStateObj::owned(self.state)
            .filter(move |r| !Self::RECORD_WORDS.contains(&(r.start - self.state)))
            .map(|r| (r, "engine state".to_string()));
        let roll = super::ROLL_TABLE..super::ROLL_TABLE + 16;
        own.chain(state).chain(std::iter::once((roll, "engine roll table".to_string())))
    }

    /// The state record's own words' offsets (`misfire_out`, the damper tweaks' headers): typed, not owned (see [`Self::owned`]).
    const RECORD_WORDS: [u32; 5] = [0x3c, 0x40, 0x4c, 0x1e4, 0x1f4];

    /// The state record's own words' ranges: retired after boot like every other typed word, so a stale image
    /// access panics under poison.
    pub fn record_owned(&self) -> impl Iterator<Item = (Range<u32>, String)> + '_ {
        EngineStateObj::owned(self.state)
            .filter(move |r| Self::RECORD_WORDS.contains(&(r.start - self.state)))
            .map(|r| (r, "engine state record".to_string()))
    }

    /// The engine's tables at their addresses, for the twin's compare.
    pub fn tabled(&self) -> Vec<Tabled> {
        vec![Tabled::of::<EngineObj>("engine", self.engine), Tabled::of::<EngineStateObj>("engine state", self.state)]
    }

    /// The word at the aligned address `at` where `e` holds it; `typed` is borrowed only for an address in its objects.
    #[inline(always)]
    fn word(&self, typed: &RefCell<EngineTyped>, at: u32) -> Option<u32> {
        let (own, state) = (at.wrapping_sub(self.engine), at.wrapping_sub(self.state));
        if own == ENGINE_DEF_PTR {
            Some(self.def)
        } else if own == ENGINE_STATE_PTR {
            Some(self.state)
        } else if own == ENGINE_OPTIONS_PTR {
            Some(self.options)
        } else if own < EngineObj::SIZE {
            typed.borrow().own.word_of(own)
        } else if state < EngineStateObj::SIZE {
            typed.borrow().state.word_of(state)
        } else {
            roll_slot(at).map(|k| typed.borrow().roll[k])
        }
    }

    /// Writes the word at the aligned address `at` where `typed` holds it; false where it does not.
    #[inline(always)]
    fn set_word(&self, typed: &RefCell<EngineTyped>, at: u32, value: u32) -> bool {
        let (own, state) = (at.wrapping_sub(self.engine), at.wrapping_sub(self.state));
        if own < EngineObj::SIZE {
            typed.borrow_mut().own.set_word_of(own, value)
        } else if state < EngineStateObj::SIZE {
            typed.borrow_mut().state.set_word_of(state, value)
        } else if let Some(k) = roll_slot(at) {
            typed.borrow_mut().roll[k] = value;
            true
        } else {
            false
        }
    }
}

/// An engine in typed storage: where it lives in the image and its state. The state is in a cell borrowed by each word
/// access alone: the engine's step calls other engine entries through the host (`Sim80D0`), which run on the same state.
#[derive(Clone, Debug, PartialEq)]
pub struct CarEngine {
    pub image: EngineImage,
    pub typed: RefCell<EngineTyped>,
}

impl CarEngine {
    /// The engine constructor's state. `UpdateMrr`'s engine call is a no-op; NGP updates the gas and coolant
    /// terms on these values when it initialises the car. Reads only the state pointer.
    pub fn new_at_boot(image: EngineImage, roll: [u32; 4]) -> Self {
        let mut air =
            crate::spring_damper::UpdateTerms { scale: 0.0, numerator: 293.15, denominator: 110_300.0, response: 0.03 };
        crate::spring_damper::solve_scale(&mut air, 287.0);
        let air = [air.scale, air.numerator, air.denominator, air.response];
        let state = EngineStateObj {
            radiator: [5.2, 373.0],
            coolant: [1.5, 373.0],
            boost: air,
            band: air,
            extra_stage: 1.0,
            entries: std::array::from_fn(|_| {
                let mut entry = [0; 14];
                for (word, value) in [(2, 1.0_f32), (6, 0.01), (12, 1.0)] {
                    entry[word] = value.to_bits();
                }
                entry
            }),
            cut_flags: [1; 4],
            intake_temperature: Lane { dirty: 1, value: 293.14 },
            intake_pressure: Lane { dirty: 1, value: 101_300.0 },
            air_numerator: 293.14,
            entry_torque: 293.14,
            threshold_value: 423.0,
            abs_value: Lane { dirty: 1, value: 0.0 },
            ..Default::default()
        };
        CarEngine { image, typed: RefCell::new(EngineTyped { own: EngineObj::default(), state, roll }) }
    }

    /// The engine at `engine`, lifted from the image.
    pub fn of(mem: &Mem, engine: u32) -> Self {
        let image = EngineImage::of(mem, engine);
        CarEngine { image, typed: RefCell::new(image.lift(mem)) }
    }

    /// Every owned word at its image address, in the tables' order: the words [`EngineImage::lower`] writes, for
    /// a reader that lays the typed state over the image bytes (the frame record: the engine and its state sit
    /// inside the car's recorded bytes, and a step no longer lowers them).
    pub fn image_words(&self) -> Vec<(u32, u32)> {
        self.image.words(&self.typed.borrow())
    }

    /// Whether this is the engine at `engine`.
    pub fn is(&self, engine: u32) -> bool {
        self.image.engine == engine
    }

    /// The state record's own words (`misfire_out`, the damper tweaks' headers) lifted from the finished boot
    /// image into the typed state (see [`EngineImage::owned`]).
    pub fn sync_record_words(&self, mem: &Mem) {
        let mut typed = self.typed.borrow_mut();
        typed.state.misfire_out = mem.f32(self.image.state + 0x3c);
        typed.state.radiator_flow = mem.f32(self.image.state + 0x40);
        typed.state.cylinder_fired = std::array::from_fn(|k| mem.u32(self.image.state + 0x4c + 4 * k as u32));
        let header = |at: u32| [mem.u32(at), mem.u32(at + 4)];
        typed.state.smoothed_header = header(self.image.state + 0x1e4);
        typed.state.solved_header = header(self.image.state + 0x1f4);
    }

    /// The engine as a store: its state here, the rest of the image in `mem`.
    pub fn view<'a>(&'a self, mem: &'a mut Mem) -> EngineView<'a> {
        EngineView { mem, held: (self.image, &self.typed), def: None, blocks: None, damage: None, damage_handler: None }
    }

    /// Every owned byte range, named.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        self.image.owned().collect()
    }

    /// The state record's own words, retired but not owned ([`EngineImage::record_owned`]).
    pub fn record_owned(&self) -> Vec<(Range<u32>, String)> {
        self.image.record_owned().collect()
    }
}

/// The engine's view (`EngineTables`, `DamperBlocks`) over a held engine's typed state and the image
/// ([`CarEngine::view`]): each word the held engine's
/// tables name is its typed state's, each word of a held definition ([`EngineView::with_defs`]) the definition's, every
/// other the image's.
pub struct EngineView<'a> {
    mem: &'a mut Mem,
    held: (EngineImage, &'a RefCell<EngineTyped>),
    def: Option<&'a Held<EngineDefinition>>,
    /// The held definition blocks the engine definition's words not decoded in `def` are read from.
    blocks: Option<&'a DefBlocks>,
    /// The damage options' typed home, where given (the option block's words are its writers').
    damage: Option<&'a RefCell<DamageOptions>>,
    /// The damage handler object, where given (its words outside the option blocks are its).
    damage_handler: Option<&'a crate::car_body::layout::DamageHandlerOwn>,
}

impl<'a> EngineView<'a> {
    /// The view with the engine definition `defs` holds read from it (read only: a write goes to the image).
    pub fn with_defs(self, defs: Option<&'a Defs>) -> Self {
        EngineView { def: defs.and_then(|d| d.engine.as_ref()), blocks: defs.map(|d| &*d.blocks), ..self }
    }

    /// The view with the damage options held too (none: the option block on the image).
    pub fn with_damage(self, damage: Option<&'a RefCell<DamageOptions>>) -> Self {
        EngineView { damage, ..self }
    }

    /// The view with the damage handler held too (none: its words outside the option blocks on the image).
    pub fn with_damage_handler(self, damage_handler: Option<&'a crate::car_body::layout::DamageHandlerOwn>) -> Self {
        EngineView { damage_handler, ..self }
    }

    /// The held engine's word at the aligned address `at`, where it holds it.
    #[inline(always)]
    fn engine_word(&self, at: u32) -> Option<u32> {
        let (image, typed) = self.held;
        image.word(typed, at)
    }

    /// The held engine's or the held definition's word at the aligned address `at`, where one holds it.
    #[inline(always)]
    fn held_word(&self, at: u32) -> Option<u32> {
        if let Some(word) = self.damage.and_then(|d| d.borrow().word(at)) {
            return Some(word);
        }
        if let Some(word) = self.damage_handler.and_then(|h| h.word(at)) {
            return Some(word);
        }
        if let Some(word) = self.engine_word(at) {
            return Some(word);
        }
        let held = self.def?;
        match held.def.word(at.wrapping_sub(held.at)) {
            Some(word) => Some(defs::checked(word, || self.mem.u32(at))),
            None => self.blocks?.get(at),
        }
    }

    /// Writes the held engine's word at the aligned address `at`; false where it does not hold it.
    #[inline(always)]
    fn set_held_word(&mut self, at: u32, value: u32) -> bool {
        if self.damage.is_some_and(|d| d.borrow_mut().set_word(at, value)) {
            return true;
        }
        if self.damage_handler.is_some_and(|h| h.set_word(at, value)) {
            return true;
        }
        let (image, typed) = self.held;
        image.set_word(typed, at, value)
    }
}

/// Each byte the held engine's tables name is its typed state's, every other byte the image's (an unaligned word is
/// its bytes).
impl Raw for EngineView<'_> {
    fn mem(&self) -> &Mem {
        self.mem
    }

    fn mem_mut(&mut self) -> &mut Mem {
        self.mem
    }

    #[inline(always)]
    fn u8(&self, at: u32) -> u8 {
        match self.held_word(at & !3) {
            Some(w) => w.to_le_bytes()[(at & 3) as usize],
            None => self.mem.u8(at),
        }
    }

    #[inline(always)]
    fn u32(&self, at: u32) -> u32 {
        if at & 3 == 0 {
            self.held_word(at).unwrap_or_else(|| self.mem.u32(at))
        } else {
            u32::from_le_bytes(std::array::from_fn(|i| self.u8(at.wrapping_add(i as u32))))
        }
    }

    #[inline(always)]
    fn f32(&self, at: u32) -> f32 {
        f32::from_bits(self.u32(at))
    }

    #[inline(always)]
    fn u32s<const N: usize>(&self, at: u32) -> [u32; N] {
        std::array::from_fn(|k| self.u32(at.wrapping_add(4 * k as u32)))
    }

    #[inline(always)]
    fn f32s<const N: usize>(&self, at: u32) -> [f32; N] {
        std::array::from_fn(|k| self.f32(at.wrapping_add(4 * k as u32)))
    }

    #[inline(always)]
    fn set_u8(&mut self, at: u32, value: u8) {
        // The writable held words: the damage options' and the engine's (the definition is read only).
        let held = self
            .damage
            .and_then(|d| d.borrow().word(at & !3))
            .or_else(|| self.engine_word(at & !3))
            .or_else(|| self.damage_handler.and_then(|h| h.word(at & !3)));
        match held {
            Some(w) => {
                let mut bytes = w.to_le_bytes();
                bytes[(at & 3) as usize] = value;
                if !self.set_held_word(at & !3, u32::from_le_bytes(bytes)) {
                    self.damage_handler
                        .expect("the handler held the word")
                        .set_word(at & !3, u32::from_le_bytes(bytes));
                }
            }
            None => self.mem.set_u8(at, value),
        }
    }

    #[inline(always)]
    fn set_u32(&mut self, at: u32, value: u32) {
        if at & 3 == 0 {
            if !self.set_held_word(at, value) {
                self.mem.set_u32(at, value)
            }
        } else {
            for (i, byte) in value.to_le_bytes().into_iter().enumerate() {
                self.set_u8(at.wrapping_add(i as u32), byte);
            }
        }
    }

    #[inline(always)]
    fn set_f32(&mut self, at: u32, value: f32) {
        self.set_u32(at, value.to_bits())
    }
}

#[cfg(test)]
mod tests {
    use super::super::engine_objects::{EngineOwn, EngineState};
    use super::*;
    use crate::store::check_table;

    const ENGINE: u32 = 0x1000;
    const STATE: u32 = 0x4000;
    const OPTIONS: u32 = 0x8000;
    const SEED_AT: u32 = 0x9000;

    /// The option block's typed home holds its words and the seed storage its first word points at;
    /// a word outside the block is not held.
    #[test]
    fn damage_options_hold_the_block_and_its_seed() {
        let mut mem = Mem::new();
        mem.map(OPTIONS, &vec![0; DamageOptions::SIZE as usize]);
        mem.map(SEED_AT, &[0; 4]);
        mem.set_u32(OPTIONS, SEED_AT);
        mem.set_f32(OPTIONS + 0x58, 1.5);
        mem.set_u32(SEED_AT, 77);
        mem.map(SEED_AT + 0x1000, &[0; 0x94]);
        let lift = |mem: &Mem| {
            let words = |at: u32, size: u32| (at..at + size).step_by(4).map(|at| mem.u32(at)).collect::<Vec<_>>();
            let mut held = DamageOptions::default();
            held.attach_drive(SEED_AT + 0x1000, &words(SEED_AT + 0x1000, DamageOptions::DRIVE_SIZE));
            held.attach_engine(OPTIONS, &words(OPTIONS, DamageOptions::SIZE), |at| mem.u32(at));
            held
        };
        let mut held = lift(&mem);
        assert_eq!(held.word(OPTIONS + 0x58), Some(1.5f32.to_bits()));
        assert_eq!(held.word(SEED_AT), Some(77));
        assert_eq!(held.word(OPTIONS + DamageOptions::SIZE), None);
        assert!(held.set_word(OPTIONS + 0x74, 3));
        assert!(held.set_word(SEED_AT, 78));
        assert_eq!(held.word(OPTIONS + 0x74), Some(3));
        assert_eq!(held.word(SEED_AT), Some(78));
        // The drive block: enables, fields and the gear scales held.
        mem.set_u32(SEED_AT + 0x1000 + 4, 1);
        mem.set_u32(SEED_AT + 0x1000 + 0x80, 1);
        let mut held = lift(&mem);
        assert_eq!(held.word(SEED_AT + 0x1000 + 4), Some(1));
        assert_eq!(held.word(SEED_AT + 0x1000 + 0x80), Some(1));
        assert_eq!(held.word(SEED_AT + 0x1000 + 0x48), Some(0));
        assert_eq!(held.word(SEED_AT + 0x1000 + 0x94), None);
        assert!(held.set_word(SEED_AT + 0x1000 + 0xc, 0));
        assert_eq!(held.word(SEED_AT + 0x1000 + 0xc), Some(0));
        assert!(held.set_word(SEED_AT + 0x1000 + 0x48, 5));
        assert_eq!(held.word(SEED_AT + 0x1000 + 0x48), Some(5));
    }

    #[test]
    fn tables_are_ordered_and_fit_and_hold_whole_words() {
        check_table::<EngineObj>();
        check_table::<EngineStateObj>();
        let e = EngineTyped {
            own: EngineObj::lift(&image(0), ENGINE),
            state: EngineStateObj::lift(&image(0), STATE),
            roll: [0; 4],
        };
        for (base, fields) in [(ENGINE, EngineObj::FIELDS), (STATE, EngineStateObj::FIELDS)] {
            for f in fields {
                assert!(f.at % 4 == 0 && f.len % 4 == 0, "{}", f.name);
                let img = EngineImage { engine: ENGINE, state: STATE, def: 0, options: 0 };
                for k in (0..f.len).step_by(4) {
                    assert!(img.word(&RefCell::new(e), base + f.at + k).is_some(), "{} +{k:#x}", f.name);
                }
            }
        }
        // The pointers, the payload and the graphs are not owned.
        for off in [0x4, 0x8, 0x44, 0x48] {
            assert!(EngineObj::field_at(off).is_none(), "engine {off:#x}");
        }
        for off in [0xc, 0x274, 0x278] {
            assert!(EngineStateObj::field_at(off).is_none(), "state {off:#x}");
        }
    }

    /// The engine and its state mapped with `pattern`-derived bytes, the state pointer set.
    fn image(pattern: u8) -> Mem {
        let mut mem = Mem::new();
        let bytes = |n: u32, salt: u8| (0..n).map(|k| (k as u8).wrapping_mul(29) ^ salt ^ pattern).collect::<Vec<_>>();
        mem.map(ENGINE, &bytes(0x200, 1));
        mem.map(STATE, &bytes(0x280, 2));
        mem.map(crate::engine_driveline::layout::ROLL_TABLE, &bytes(16, 3));
        mem.set_u32(ENGINE + ENGINE_STATE_PTR, STATE);
        mem
    }

    #[test]
    fn view_writes_the_held_state_word() {
        let mut mem = image(0);
        let engine = CarEngine {
            image: EngineImage::of(&mem, ENGINE),
            typed: RefCell::new(EngineImage::of(&mem, ENGINE).lift(&mem)),
        };
        let before = mem.u32(STATE + 0x184);
        engine.view(&mut mem).set_f32(STATE + 0x184, 3.5);
        assert_eq!(engine.typed.borrow().state.signed_rate, 3.5);
        assert_eq!(mem.u32(STATE + 0x184), before, "the image word is not written");
    }

    #[test]
    fn lower_writes_the_lifted_owned_words_and_nothing_else() {
        let a = image(0);
        let image_a = EngineImage::of(&a, ENGINE);
        let e = image_a.lift(&a);
        let mut b = image(0x5a);
        image_a.lower(&e, &mut b);
        let owned: Vec<_> = image_a.owned().map(|(r, _)| r).collect();
        for (base, len) in [(ENGINE, 0x200), (STATE, 0x280)] {
            for at in base..base + len {
                let want = if owned.iter().any(|r| r.contains(&at)) { &a } else { &b };
                assert_eq!(b.u8(at), want.u8(at), "{at:#x}");
            }
        }
        assert_eq!(EngineImage::of(&b, ENGINE).lift(&b), e);
    }

    #[test]
    fn image_words_are_the_words_lower_writes() {
        let a = image(0);
        let image_a = EngineImage::of(&a, ENGINE);
        let e = image_a.lift(&a);
        let mut b = image(0x5a);
        image_a.lower(&e, &mut b);
        let engine = CarEngine { image: image_a, typed: RefCell::new(e) };
        for (at, word) in engine.image_words() {
            assert_eq!(b.u32(at), word, "{at:#x}");
        }
    }

    #[test]
    fn the_held_view_reads_and_writes_as_the_image_does() {
        let mut mem = image(0);
        let engine = CarEngine::of(&mem, ENGINE);
        let mut view = engine.view(&mut mem);
        // Every word and byte of both objects, aligned or not, reads as the image's and writes through.
        for (base, len) in [(ENGINE, 0x200), (STATE, 0x280)] {
            for at in base..base + len {
                assert_eq!(view.u8(at), image(0).u8(at), "{at:#x}");
                if at + 4 <= base + len {
                    assert_eq!(view.u32(at), image(0).u32(at), "{at:#x}");
                }
            }
        }
        let words: Vec<u32> = (ENGINE..ENGINE + 0x1fc).step_by(4).chain((STATE..STATE + 0x27c).step_by(4)).collect();
        for &at in &words {
            if at != ENGINE + ENGINE_STATE_PTR {
                view.set_u32(at, at ^ 0xdead_beef);
            }
        }
        view.set_u32(STATE + 0x189, 0x1122_3344);
        view.set_u8(ENGINE + 0x1d, 0x77);
        let state = EngineState::load(&view, STATE);
        let own = EngineOwn::load(&view, ENGINE);
        engine.image.lower(&engine.typed.borrow(), &mut mem);
        let mut want = image(0);
        for &at in &words {
            if at != ENGINE + ENGINE_STATE_PTR {
                want.set_u32(at, at ^ 0xdead_beef);
            }
        }
        want.set_u32(STATE + 0x189, 0x1122_3344);
        want.set_u8(ENGINE + 0x1d, 0x77);
        assert_eq!(mem.read(ENGINE, 0x200), want.read(ENGINE, 0x200));
        assert_eq!(mem.read(STATE, 0x280), want.read(STATE, 0x280));
        // The records read through the view are the image's (compared as the bytes they store: NaN patterns).
        let mut stored = want.clone();
        state.store(&mut stored, STATE);
        own.store(&mut stored, ENGINE);
        assert_eq!(stored.read(ENGINE, 0x200), want.read(ENGINE, 0x200));
        assert_eq!(stored.read(STATE, 0x280), want.read(STATE, 0x280));
    }
}
