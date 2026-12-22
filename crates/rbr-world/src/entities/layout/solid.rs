//! The world's solids in typed storage (`notes/physics.md` "Store seam"): the `CSolid` words a step writes ([`Solid`]:
//! pose, matrix, velocities, the window's and the integrator's vectors, the accumulators, the sleep words), for the car's
//! own solids (the car, its wheels and its hinged and mounted bodies) and the stage's props (one entity table,
//! keyed by the solid's address), and their store ([`SolidView`]: a held word is the typed state's, any other
//! the image's). The pointers, the flags byte, the NTweak headers and dirty words (`SetDirty`), the scale `+0xd0`, the
//! state's diagonal and gate and the scratch block's pointers and unlisted words stay in the image. The step holds them
//! (from `Typed::at_boot`); their readers at their addresses in other subsystems run on `SolidWords` stores (notes).

use std::cell::Cell;
use std::ops::Range;

use crate::mem::Mem;
use crate::store::{Field, FieldInfo, Object, Value};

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
pub const HELD: Range<u32> = 0x100..0x3cc;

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
    pub start: u32,
    named: [bool; OWN_WORDS],
}

/// The words an own table spans at most.
pub const OWN_WORDS: usize = 0xa0;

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
    pub fn lift(mem: &Mem, at: u32, name: &'static str, own: Option<&'static OwnTable>) -> Self {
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

crate::object! {
    /// The hinged body's own words a step writes (beyond its solid's; names the model's): the limit springs'
    /// positions, the angle block and the angle and the rate (the values of their NTweak reals and the block's two
    /// words — the second is the angle tweak's dirty word, held with the block; the headers stay on the image), the
    /// pose's matrices, the hinge rotation, the refresh's copies, the pivot's outputs and the solve's
    /// value, the walks' outputs (`Xform8130`'s `+0x5c0`, `MB560`'s `+0x5f0` and `+0x610`: the hosts walk on the image at
    /// the address, then the result is taken into the held words, `Hinged::walk_out`) and the link pointer. Held with
    /// the body's solid (`rigid_body::layout::Solids`). On the image: the owner and definition pointers.
    pub struct Hinged, size 0x660 {
        spring_position @ 0x3e8: [f32; 2],
        angle_block @ 0x3f4: [u32; 2],
        angle @ 0x3fc: f32,
        rate_dirty @ 0x408: u32,
        rate @ 0x40c: f32,
        orientation_matrix @ 0x550: [[f32; 3]; 3],
        frame_matrix @ 0x574: [[f32; 3]; 3],
        rotation @ 0x598: [[f32; 3]; 3],
        offset @ 0x5c0: [f32; 4],
        offset_copy @ 0x5d0: [f32; 4],
        offset_result_copy @ 0x5e0: [f32; 4],
        carried_axis @ 0x5f0: [f32; 4],
        point_acceleration @ 0x600: [f32; 3],
        angular_acceleration @ 0x610: [f32; 4],
        frame_angular_acceleration @ 0x620: f32,
        solved @ 0x624: f32,
        link @ 0x650: u32,
    }
}

crate::object! {
    /// The mounted body's own word a step writes (beyond its solid's): the event-sent flag the first step sets. Held
    /// with the body's solid (`rigid_body::layout::Solids`). On the image: the owner, the enable pointer and the
    /// state it points at, the state and scratch objects (the scratch's words are the rigid body's).
    pub struct Mounted, size 0x590 {
        event_sent @ 0x584: u32,
    }
}
