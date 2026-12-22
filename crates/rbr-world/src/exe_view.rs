//! The executable's constant data, read-only (`rbr_formats::exe_data`): the vtables, function tables and constants of
//! `.rdata` that a step reads. It is an input of the step, not state: built once from the exe's words, shared by every
//! run, never written, and none of the typed state's ranges. The image's copy of `.rdata` is retired
//! ([`retired`]), so a step reads it through the view, not `Mem`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::OnceLock;

use rbr_formats::exe_data::{RUNS, SECTIONS};

/// `.rdata` as the loader maps it.
pub const RDATA: Range<u32> = SECTIONS[0].0..SECTIONS[0].0 + SECTIONS[0].1;

thread_local! {
    /// The vtable words of a synthetic image's objects on this thread ([`synthetic`]).
    static SYNTHETIC: RefCell<BTreeMap<u32, u32>> = const { RefCell::new(BTreeMap::new()) };
}

/// Puts `value` at `at` for this thread's reads, a vtable word of a synthetic image (a test's objects, whose classes
/// the exe has not; outside `.rdata`). A run on the game's image never calls it.
pub fn synthetic(at: u32, value: u32) {
    assert!(!RDATA.contains(&at), "exe view: a synthetic word at {at:#x} would shadow the exe's .rdata");
    SYNTHETIC.with_borrow_mut(|words| words.insert(at, value));
}

/// The word at `at` in `.rdata`; a word the exe's data does not hold reads as zero, as in the mapped image. Outside
/// `.rdata` only a test's [`synthetic`] words read; the game's lookups never touch that overlay.
pub fn u32(at: u32) -> u32 {
    if RDATA.contains(&at) && at & 3 == 0 {
        return words()[((at - RDATA.start) / 4) as usize];
    }
    SYNTHETIC
        .with_borrow(|words| words.get(&at).copied())
        .unwrap_or_else(|| panic!("exe view: {at:#x} is not an aligned .rdata word"))
}

/// The bytes `at..at + out.len()` of `.rdata` (a byte the exe's data does not hold reads as zero), when `.rdata`
/// holds them all: the boot's memory reads `.rdata` here (`store::boot_store`), never from pages.
pub fn read_rdata(at: u32, out: &mut [u8]) -> bool {
    let end = u64::from(at) + out.len() as u64;
    if !(RDATA.contains(&at) && end <= u64::from(RDATA.end)) {
        return false;
    }
    let words = words();
    for (k, byte) in out.iter_mut().enumerate() {
        let a = at + k as u32;
        crate::mem::exe_reads::read(a & !3);
        *byte = words[((a - RDATA.start) / 4) as usize].to_le_bytes()[(a & 3) as usize];
    }
    true
}

/// Whether any of `at..at + len` is in `.rdata`.
pub fn touches_rdata(at: u32, len: usize) -> bool {
    at < RDATA.end && u64::from(at) + len as u64 > u64::from(RDATA.start)
}

/// The float at `at` in `.rdata`.
pub fn f32(at: u32) -> f32 {
    f32::from_bits(u32(at))
}

/// The function at `object`'s vtable byte offset `slot_offset`: the target word of its vtable.
pub fn vtable_target<R: crate::store::Raw + ?Sized>(mem: &R, object: u32, slot_offset: u32) -> u32 {
    slot(mem.u32(object), slot_offset)
}

/// The function at vtable byte offset `slot` of the vtable at `vtable`.
pub fn slot(vtable: u32, slot: u32) -> u32 {
    u32(vtable.wrapping_add(slot))
}

/// The exe's static objects' addresses, which its `.data` holds at load and nothing writes: `E36Collect`'s object
/// (`BigB` collects on it; its content is `ecx`).
pub const COLLECT_OBJECT: u32 = 0x7c7040;

/// The collect object's three `.rdata` constants (1.0, 2.2 and 0.75), which `E36Collect` reads.
pub const COLLECT_CONSTANTS: [u32; 3] = [0x0079_5e14, 0x0073_9488, 0x0072_f448];

/// The `.data` words a step reads as constants: the pointer to the wall manager (`WALL_MANAGER_GLOBAL`, which the
/// raycast and the grid build read) and [`COLLECT_OBJECT`]. Each is a word of the exe's file data that no run writes.
const STATICS: [(u32, &str); 2] =
    [(0x007c_63c8, "exe static: wall manager"), (COLLECT_OBJECT, "exe static: collect object")];

/// The exe's `.data` word at `at`, one of [`STATICS`] as the file holds it.
pub fn data(at: u32) -> u32 {
    assert!(STATICS.iter().any(|&(word, _)| word == at), "exe view: {at:#x} is not a static word of the view");
    rbr_formats::exe_data::u32(at).expect("a static word is in the exe's data")
}

/// The `.data` ranges a step reads as constants, each as the exe's file holds it (the boot never writes them;
/// [`check_static_data`] asserts it at the build's end): the collect object's entry frame (its centre `+0x10` and axes
/// `+0x70`; its extents `+0x30` are the boot's) and the fence types (`g_fenceTypes`, 15 rows of 0x2c bytes).
const STATIC_DATA: [(Range<u32>, &str); 3] = [
    (COLLECT_OBJECT + 0x10..COLLECT_OBJECT + 0x20, "exe static: collect object entry centre"),
    (COLLECT_OBJECT + 0x70..COLLECT_OBJECT + 0xa0, "exe static: collect object entry axes"),
    (0x007d_81a0..0x007d_81a0 + 15 * 0x2c, "exe static: fence types"),
];

/// The word at `at` of a [`STATIC_DATA`] range as the exe's file holds it (a word the file leaves out is zero, as
/// the loader maps it); None outside them.
pub fn static_word(at: u32) -> Option<u32> {
    STATIC_DATA.iter().any(|(range, _)| range.contains(&at)).then(|| rbr_formats::exe_data::u32(at).unwrap_or(0))
}

/// Panics unless `mem` holds the exe's file data in every [`STATIC_DATA`] word, as the boot leaves them.
pub fn check_static_data(mem: &crate::mem::Mem) {
    for (range, name) in &STATIC_DATA {
        for at in range.clone().step_by(4) {
            let file = rbr_formats::exe_data::u32(at).unwrap_or(0);
            assert_eq!(mem.u32(at), file, "exe view: the boot wrote {name} at {at:#x}");
        }
    }
}

/// The image's copies of the view's words, named: retired from the image, so no step read reaches them.
pub fn retired() -> Vec<(Range<u32>, String)> {
    let statics = STATICS.iter().map(|&(at, name)| (at..at + 4, name.to_string()));
    let data = STATIC_DATA.iter().map(|(range, name)| (range.clone(), name.to_string()));
    std::iter::once((RDATA, "exe .rdata (the exe view)".to_string())).chain(statics).chain(data).collect()
}

fn words() -> &'static [u32] {
    static WORDS: OnceLock<Vec<u32>> = OnceLock::new();
    WORDS.get_or_init(|| {
        let mut words = vec![0; (RDATA.end - RDATA.start).div_ceil(4) as usize];
        for &(start, run) in RUNS {
            if RDATA.contains(&start) {
                let first = ((start - RDATA.start) / 4) as usize;
                words[first..first + run.len()].copy_from_slice(run);
            }
        }
        words
    })
}

/// The pointer globals the boot sets and no step writes, as the boot leaves them: the signal manager, the telemetry
/// receiver, the cell grid, the physics object (`g_1659b70`) and the words of it a step follows (its state `+0x20`,
/// its definition, the keeper, `+0x24`, and its step scratch `+0x28`), the physics definition (`g_1659b6c`), the
/// player's car (`g_8ef660`), the flow object (`g_165fa90`), the damage selection (`g_166084c`) and the season's
/// skill (the season daemon's +0x8e84, 0 outside a championship; the boot builds no daemon).
/// The boot builds them from its values (`boot::build`), and their image words are retired with them
/// ([`Singletons::retired`]); a run reads them through [`Scope`], the boot's construction, which has no scope yet,
/// through the image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Singletons {
    pub signal_manager: u32,
    pub telemetry: u32,
    pub cell_grid: u32,
    pub physics: u32,
    pub physics_state: u32,
    pub keeper: u32,
    pub step_scratch: u32,
    pub physics_def: u32,
    pub car: u32,
    pub flow: u32,
    pub damage_select: u32,
    pub manager_wall: u32,
    pub season_skill: u32,
}

/// The signal manager (`g_signalManager`).
pub const SIGNAL_MANAGER: u32 = 0x0089_3600;
/// The replay manager (`g_e19Ptr893634`), the telemetry receiver of the contact loop.
pub const TELEMETRY_GLOBAL: u32 = 0x0089_3634;
/// The physics object (`g_1659b70`).
pub const PHYSICS_GLOBAL: u32 = 0x0165_9b70;
/// The cell grid global (`g_8eb794`) the detectors look their cells up on (`CCellGrid`).
pub const CELL_GRID_GLOBAL: u32 = 0x008e_b794;
/// The physics definition global (`g_1659b6c`).
pub const PHYSICS_DEF: u32 = 0x0165_9b6c;
/// The wall manager global (`0x7c63c8`, one of [`STATICS`]): its word is the wall manager.
pub const WALL_MANAGER_GLOBAL: u32 = 0x007c_63c8;
/// The player's car (`g_8ef660`).
pub const CURRENT_CAR: u32 = 0x008e_f660;
/// The damage selection (`g_166084c`).
pub const DAMAGE_SELECT: u32 = 0x0166_084c;
/// The flow object (`g_165fa90`).
pub const FLOW_OBJECT: u32 = 0x0165_fa90;
/// The season daemon's pointer (`g_79host28`).
pub const SEASON_DAEMON: u32 = 0x007d_6128;

/// The wall manager (`WALL_MANAGER_GLOBAL`'s word, one of [`STATICS`]).
pub fn wall_manager() -> u32 {
    data(WALL_MANAGER_GLOBAL)
}

/// The wall manager's wall (`manager + 4`): the run's capture, else `mem`'s word.
pub fn manager_wall<R: crate::store::Raw + ?Sized>(mem: &R, manager: u32) -> u32 {
    match RUN.get() {
        Some(run) => {
            debug_assert_eq!(manager, wall_manager(), "the wall manager");
            run.manager_wall
        }
        None => mem.u32(manager + MANAGER_WALL_AT),
    }
}

/// The word at `this + at` of the physics object `this` (its state, keeper or step scratch): the run's capture, else
/// `mem`'s word (the boot's construction, a test's image).
pub fn physics_word<R: crate::store::Raw + ?Sized>(mem: &R, this: u32, at: u32) -> u32 {
    match RUN.get() {
        Some(run) => {
            debug_assert_eq!(this, run.physics, "a word of the physics object");
            match at {
                PHYSICS_STATE_AT => run.physics_state,
                KEEPER_AT => run.keeper,
                STEP_SCRATCH_AT => run.step_scratch,
                _ => panic!("the physics object's +{at:#x} is not captured"),
            }
        }
        None => mem.u32(this + at),
    }
}

/// The physics object's words a step follows: its state, its definition (the keeper) and its step scratch.
pub const PHYSICS_STATE_AT: u32 = 0x20;
pub const KEEPER_AT: u32 = 0x24;
pub const STEP_SCRATCH_AT: u32 = 0x28;
/// The season daemon's skill word.
const SEASON_SKILL_AT: u32 = 0x8E84;
/// The wall manager's wall (`+4` of the object `WALL_MANAGER_GLOBAL`, one of [`STATICS`], points at).
const MANAGER_WALL_AT: u32 = 4;

impl Singletons {
    /// The image words these replace, named.
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        let physics = self.physics;
        [
            (SIGNAL_MANAGER, "signal manager"),
            (TELEMETRY_GLOBAL, "telemetry global"),
            (CELL_GRID_GLOBAL, "cell grid"),
            (PHYSICS_GLOBAL, "physics object"),
            (physics + PHYSICS_STATE_AT, "physics state"),
            (physics + KEEPER_AT, "physics definition (keeper)"),
            (physics + STEP_SCRATCH_AT, "physics step scratch"),
            (PHYSICS_DEF, "physics definition global"),
            (CURRENT_CAR, "player car"),
            (FLOW_OBJECT, "flow object"),
            (DAMAGE_SELECT, "damage selection"),
            (wall_manager() + MANAGER_WALL_AT, "wall manager's wall"),
        ]
        .into_iter()
        .map(|(at, name)| (at..at + 4, format!("exe singleton: {name}")))
        .collect()
    }

    /// The player's car (`g_8ef660`).
    pub fn car(&self) -> u32 {
        self.car
    }

    /// The physics object's definition, the keeper.
    pub fn keeper(&self) -> u32 {
        self.keeper
    }

    /// The wall manager's wall.
    pub fn manager_wall(&self) -> u32 {
        self.manager_wall
    }
}

thread_local! {
    /// The singletons of the run on this thread ([`Scope`]); none while the boot constructs.
    static RUN: Cell<Option<Singletons>> = const { Cell::new(None) };
}

/// The singletons of the runs on this thread while it lives, the outer one restored on drop (`None`: the boot's
/// construction, which reads the image).
pub struct Scope(Option<Singletons>);

impl Scope {
    pub fn new(singletons: Option<Singletons>) -> Self {
        Scope(RUN.replace(singletons))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        RUN.set(self.0);
    }
}

/// Whether a run after the boot's handover is on this thread (its image is the constant blocks alone).
pub fn handed_over() -> bool {
    RUN.get().is_some()
}

/// The run's capture's field, else `mem`'s word at `at` (the boot's construction).
fn global<R: crate::store::Raw + ?Sized>(mem: &R, field: fn(&Singletons) -> u32, at: impl FnOnce(&R) -> u32) -> u32 {
    RUN.get().map_or_else(|| mem.u32(at(mem)), |run| field(&run))
}

/// The signal manager (`g_signalManager`).
pub fn signal_manager<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.signal_manager, |_| SIGNAL_MANAGER)
}

/// The telemetry receiver (`g_e19Ptr893634`).
pub fn telemetry<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.telemetry, |_| TELEMETRY_GLOBAL)
}

/// The cell grid (`g_8eb794`).
pub fn cell_grid<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.cell_grid, |_| CELL_GRID_GLOBAL)
}

/// The physics object (`g_1659b70`).
pub fn physics<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.physics, |_| PHYSICS_GLOBAL)
}

/// The physics object's state (`CPhysics::CState`, its `+0x20`).
pub fn physics_state<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.physics_state, |m| m.u32(PHYSICS_GLOBAL) + PHYSICS_STATE_AT)
}

/// The physics object's definition, the keeper (its `+0x24`).
pub fn keeper<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.keeper, |m| m.u32(PHYSICS_GLOBAL) + KEEPER_AT)
}

/// The physics object's step scratch (its `+0x28`).
pub fn step_scratch<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.step_scratch, |m| m.u32(PHYSICS_GLOBAL) + STEP_SCRATCH_AT)
}

/// The physics definition (`g_1659b6c`).
pub fn physics_def<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.physics_def, |_| PHYSICS_DEF)
}

/// The player's car (`g_8ef660`).
pub fn car<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.car, |_| CURRENT_CAR)
}

/// The flow object (`g_165fa90`).
pub fn flow<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.flow, |_| FLOW_OBJECT)
}

/// The damage selection (`g_166084c`).
pub fn damage_select<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.damage_select, |_| DAMAGE_SELECT)
}

/// The season's skill (the season daemon's +0x8e84).
pub fn season_skill<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    global(mem, |s| s.season_skill, |m| m.u32(SEASON_DAEMON) + SEASON_SKILL_AT)
}
