//! NGP.dll's running addresses and per-car `.data` helpers (`notes/ngp.md`). NGP.dll is relocated in a running
//! game, so its `.data` words are addressed relative to the image's base, which the runner sets for each run
//! ([`Scope`]; 0 without NGP).

use std::cell::Cell;
use std::ops::Range;

use crate::car_body::atmosphere::Atmosphere;
use crate::engine_driveline::layout::EngineTuning;
use crate::mem::Mem;
use crate::spring_damper::{car as strut_car, NgpStep};
use crate::tyre::layout::car as tyre_car;
use crate::tyre::step_scale::SurfaceHeatPercent;
use crate::vcu::layout::Tuning as VcuTuning;
use crate::wheel::layout::{ProbeTuning, WheelTuning};

pub const FILE_BASE: u32 = 0x1000_0000;

/// NGP.dll's image size (`SizeOfImage` 0x1a2000), rounded up.
const SIZE: u32 = 0x0020_0000;

/// The pointer to NGP's settings object (`0x10013cd0` returns `*(*10174bb0)`).
pub const SETTINGS: u32 = 0x1017_4bb0;

/// NGP's game object (`*(*10174ba0)`, `0x10011cb0`), whose `+0x69c` bit 0 enables the progressive bump stop.
pub const GAME: u32 = 0x1017_4ba0;

/// NGP's per-car axle split (`crate::engine_driveline::drive_wheels`).
pub const SPLIT: u32 = 0x1017_1a90;

/// NGP's own CRT `operator new` (cdecl: size).
pub const OPERATOR_NEW: u32 = 0x1011_fe32;

thread_local! {
    /// NGP.dll's base for the run on this thread, 0 without NGP ([`Scope`]).
    static BASE: Cell<u32> = const { Cell::new(0) };
    /// NGP's wall clock (us) for this thread's step, when a playback replays a recording's ([`set_wall_clock`]).
    static WALL_CLOCK: Cell<Option<u64>> = const { Cell::new(None) };
}

/// The wall clock NGP's starter reads during the next steps on this thread (us, `QueryPerformanceCounter` as
/// `0x10111ce0` scales it), from a recording; `None` (the default) times the starter by simulation time.
pub fn set_wall_clock(us: Option<u64>) {
    WALL_CLOCK.set(us);
}

/// The current wall clock set on this thread ([`set_wall_clock`]).
pub fn wall_clock() -> Option<u64> {
    WALL_CLOCK.get()
}

/// NGP.dll's base for the runs on this thread while it lives, the outer one restored on drop. Each host (a pure
/// playback) holds its own base and opens a scope around its runs, so boots on several threads, or in
/// turn on one thread, don't see each other's.
pub struct Scope(u32);

impl Scope {
    pub fn new(base: u32) -> Self {
        Scope(BASE.replace(base))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        BASE.set(self.0);
    }
}

/// NGP.dll's base in a memory image, 0 without NGP: under NGP the `CCar::CDef` key dict (`0x8ef73c`) points at NGP's
/// copy of its table (file address `0x10171318`) instead of the exe's (`0x7c6578`, `notes/ngp.md` "Load path").
pub fn base_in(mem: &Mem) -> u32 {
    let table = mem.u32(0x8e_f73c + 0xc);
    if table == 0x7c_6578 || table == 0 {
        0
    } else {
        table.wrapping_sub(0x17_1318)
    }
}

/// NGP's trampolines to the original exe functions behind its patches (rbr-recomp `notes/ngp-replacements.md`,
/// "Trampoline to the original"): each calls the exe function with its own arguments and returns its result. The two
/// to `CScratch::Step` (`0x1005b540`) and `CSpringDamper::Step` (`0x10059e80`) are not listed: NGP's wrappers of those
/// steps run the kernels themselves.
const TRAMPOLINES: [(u32, u32); 14] = [
    (0x1006_0140, 0x52_e760),
    (0x1005_b370, 0x53_20c0),
    (0x1005_bb70, 0x53_4090),
    (0x1005_98a0, 0x52_dd70),
    (0x1004_b800, 0x51_8e20),
    (0x1004_5df0, 0x50_9bc0),
    (0x1004_5d20, 0x50_6b20),
    (0x1004_66b0, 0x50_4060),
    (0x1004_7650, 0x50_9210),
    (0x1004_7850, 0x50_9120),
    (0x1004_d060, 0x51_b4c0),
    (0x1004_dce0, 0x52_0940),
    (0x1003_3fc0, 0x61_e1b0),
    (0x1006_3f10, 0x60_1fb0),
];

/// The exe function the runner runs for the NGP code at `addr` (a running address): the target of a trampoline.
pub fn original_for(addr: u32) -> Option<u32> {
    let at = file(addr);
    TRAMPOLINES.iter().find_map(|&(t, exe)| (t == at).then_some(exe))
}

/// The file address `addr` at the image's base (`None` without NGP).
pub fn at(addr: u32) -> Option<u32> {
    let base = BASE.get();
    (base != 0).then(|| addr - FILE_BASE + base)
}

/// A hooked address back at the file base (unchanged outside NGP.dll).
pub fn file(addr: u32) -> u32 {
    file_at(BASE.get(), addr)
}

/// [`file`] with NGP.dll at `base` (0 without it).
pub fn file_at(base: u32, addr: u32) -> u32 {
    if base != 0 && (base..base + SIZE).contains(&addr) {
        addr - base + FILE_BASE
    } else {
        addr
    }
}

/// The `.data` words a step writes, held typed on [`crate::store::typed::Typed`]: the atmosphere's six
/// (recomputed by `apply_atmosphere` every engine step) and the drag factor (written by the downforce update every
/// drive step). Lifted once from the image after the boot's `ngp_init` (which writes the atmosphere's initial words),
/// never lowered during a step, and retired from the image at the end of boot: the image keeps its boot values.
#[derive(Clone, Debug, PartialEq)]
pub struct NgpAir {
    /// NGP.dll's running base in the image (0 without NGP).
    base: u32,
    air: Cell<Atmosphere>,
    drag_factor: Cell<f32>,
}

/// The words' file addresses, in [`NgpAir::words`]' order: [`Atmosphere`]'s fields, then the drag factor.
const AIR_WORDS: [u32; 7] = [0x1017_1adc, 0x1017_1ad8, 0x1017_1ae0, 0x1017_67c8, 0x1017_67cc, 0x1017_67d0, 0x1017_147c];

impl NgpAir {
    /// The words in `mem`, read once after `ngp_init`. The base is the run's ([`Scope`]) when set, else the image's.
    pub fn lift(mem: &Mem) -> Self {
        let base = match BASE.get() {
            0 => base_in(mem),
            base => base,
        };
        let [temperature, pressure, density, inv_pressure, pressure_115, pressure_0987, drag_factor] =
            if base == 0 { [0.0; 7] } else { AIR_WORDS.map(|addr| mem.f32(addr - FILE_BASE + base)) };
        let air = Atmosphere { temperature, pressure, density, inv_pressure, pressure_115, pressure_0987 };
        NgpAir { base, air: Cell::new(air), drag_factor: Cell::new(drag_factor) }
    }

    /// The air at the car's current height.
    pub fn atmosphere(&self) -> Atmosphere {
        self.air.get()
    }

    /// The drag factor `CCar::DragAndSpinDamp` reads.
    pub fn drag_factor(&self) -> f32 {
        self.drag_factor.get()
    }

    pub fn set_atmosphere(&self, air: Atmosphere) {
        self.air.set(air);
    }

    pub fn set_drag_factor(&self, drag_factor: f32) {
        self.drag_factor.set(drag_factor);
    }

    /// The words at their running addresses, [`AIR_WORDS`]' order (none without NGP).
    pub fn image_words(&self) -> Vec<(u32, u32)> {
        if self.base == 0 {
            return Vec::new();
        }
        let a = self.air.get();
        let values = [
            a.temperature,
            a.pressure,
            a.density,
            a.inv_pressure,
            a.pressure_115,
            a.pressure_0987,
            self.drag_factor.get(),
        ];
        AIR_WORDS.into_iter().zip(values).map(|(file, v)| (file - FILE_BASE + self.base, v.to_bits())).collect()
    }

    /// The words' byte ranges, named: retired from the image and held by the gate from the end of boot.
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        self.image_words().into_iter().map(|(at, _)| (at..at + 4, "ngp air".to_string())).collect()
    }
}

/// NGP's engine-runtime words a step reads and writes (`engine_wrapper`'s and the starter's): the held
/// starter time, the modes word, the speed ring (its header, map and blocks, held as typed entries),
/// and the idle table built at init (its xs/ys pairs and the class word the wrapper checks). Lifted
/// once after `ngp_init` beside [`NgpAir`], cloned by value with `Typed`; the ring's block allocations
/// keep their call (and their heap bases), only the contents are typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NgpEngine {
    /// The starter's kept time word pair (`0x10176718`), in microseconds.
    pub starter_held: u64,
    /// The modes word (`0x101767d4`): written at `car_init`, read per engine step.
    pub modes: u32,
    /// The speed ring's typed contents.
    pub ring: NgpRing,
    /// The idle table captured at the lift (absent without one).
    pub idle: IdleTable,
    retired: Vec<(Range<u32>, String)>,
}

/// NGP's idle table (`0x101767e8`): the xs/ys f64 pairs the torque lookup interpolates, and the class
/// word at `*table + 0x14` the wrapper checks against its lookup (`0x1004a700`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IdleTable {
    /// Whether a table was made.
    pub present: bool,
    /// The class word, compared with the lookup's address per step as the wrapper checks it.
    pub lookup: u32,
    /// The xs breakpoints.
    pub xs: std::sync::Arc<[f64]>,
    /// The ys values at the breakpoints.
    pub ys: std::sync::Arc<[f64]>,
}

/// The speed ring (`0x101767b0`): a header (self word, map, map size, offset, size), a map of block
/// pointers, and blocks of four floats. Held as flat typed entries by ring index (the map's mask keeps
/// an index inside one block's four), with which blocks were allocated.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NgpRing {
    /// Whether the header's self-check held at the lift (`**ring == ring`).
    pub valid: bool,
    /// The map's entry count (a power of two; the mask is count − 1).
    pub map_size: u32,
    /// The header's offset word (`+0xc`).
    pub off: u32,
    /// The header's size word (`+0x10`).
    pub size_word: u32,
    /// The entries by ring index (`map_size * 4` of them).
    pub entries: Vec<f32>,
    /// Which map blocks were allocated (their contents zero until then).
    pub blocks: Vec<bool>,
}

impl NgpRing {
    /// The ring slot the next shift takes: `(offset, size, index, block)`, or none when the ring would
    /// grow its map (the original's `ring_slot` arithmetic on the header words).
    pub fn slot(&self) -> Option<(u32, u32, u32, usize)> {
        let size = self.size_word.wrapping_sub(1);
        let off = if size == 0 { 0 } else { self.off.wrapping_add(1) };
        if off.wrapping_add(size) & 3 == 0 && self.map_size <= size.wrapping_add(4) >> 2 {
            return None;
        }
        let off = off & self.map_size.wrapping_mul(4).wrapping_sub(1);
        let pos = off.wrapping_add(size);
        Some((off, size, pos & 3, ((pos >> 2) & self.map_size.wrapping_sub(1)) as usize))
    }

    /// Whether map block `block` was allocated.
    pub fn block_present(&self, block: usize) -> bool {
        self.blocks.get(block).copied().unwrap_or(false)
    }

    /// Notes a block's allocation (its entries are already zero in the flat vec).
    pub fn note_block(&mut self, block: usize) {
        if let Some(slot) = self.blocks.get_mut(block) {
            *slot = true;
        }
    }

    /// Shifts `speed` into the ring at its slot and reports whether no entry exceeds `stall_speed`
    /// (the original's `ring_shift` on the typed entries).
    pub fn shift(&mut self, speed: f32, stall_speed: f32) -> bool {
        let (off, size, index, block) = self.slot().expect("checked before any writes");
        self.entries[block * 4 + index as usize] = speed;
        self.off = off;
        self.size_word = size.wrapping_add(1);
        let mask = self.entries.len() - 1;
        !(off..off.wrapping_add(size.wrapping_add(1))).any(|k| self.entries[k as usize & mask] > stall_speed)
    }
}

impl NgpEngine {
    /// NGP's engine-runtime words in `mem`, read once after `ngp_init` (the base as [`NgpAir::lift`]'s).
    pub fn lift(mem: &Mem) -> Self {
        let base = match BASE.get() {
            0 => base_in(mem),
            base => base,
        };
        if base == 0 {
            return NgpEngine::default();
        }
        let at = |addr: u32| addr - FILE_BASE + base;
        let word = |addr: u32| mem.u32(at(addr));
        let mut retired: Vec<(Range<u32>, String)> = Vec::new();
        let mut watch = |range: Range<u32>, name: &str| retired.push((range, name.to_string()));
        let starter_held = u64::from(word(0x1017_6718)) | u64::from(word(0x1017_671c)) << 32;
        watch(at(0x1017_6718)..at(0x1017_6718) + 8, "ngp starter held");
        let modes = word(0x1017_67d4);
        watch(at(0x1017_67d4)..at(0x1017_67d4) + 4, "ngp engine modes");
        // The speed ring: header, map and present blocks' floats.
        let ring_at = at(0x1017_67b0);
        let head = mem.u32(ring_at);
        let (map, map_size) = (mem.u32(ring_at + 4), mem.u32(ring_at + 8));
        let valid = head != 0 && mem.u32(head) == ring_at;
        assert!(map_size <= 1 << 20, "the speed ring's map size {map_size:#x} is implausible");
        let count = map_size as usize;
        let mut entries = vec![0.0f32; count * 4];
        let mut blocks = vec![false; count];
        for (k, entry) in entries.chunks_mut(4).enumerate() {
            let block = if map == 0 { 0 } else { mem.u32(map + 4 * k as u32) };
            if block != 0 {
                blocks[k] = true;
                for (slot, value) in entry.iter_mut().enumerate() {
                    *value = mem.f32(block + 4 * slot as u32);
                }
                watch(block..block + 16, "ngp speed ring block");
            }
        }
        watch(ring_at..ring_at + 0x14, "ngp speed ring");
        if map != 0 && count != 0 {
            watch(map..map + 4 * count as u32, "ngp speed ring map");
        }
        let ring = NgpRing {
            valid,
            map_size: if count != 0 { map_size } else { 0 },
            off: mem.u32(ring_at + 0xc),
            size_word: mem.u32(ring_at + 0x10),
            entries,
            blocks,
        };
        // The idle table: its object words and the xs/ys pairs.
        let table = word(0x1017_67e8);
        watch(at(0x1017_67e8)..at(0x1017_67e8) + 4, "ngp idle table pointer");
        let idle = if table == 0 {
            IdleTable::default()
        } else {
            let lookup = mem.u32(mem.u32(table) + 0x14);
            let (xs_at, end, ys_at) = (mem.u32(table + 8), mem.u32(table + 0xc), mem.u32(table + 0x14));
            let n = (end.wrapping_sub(xs_at) / 8) as usize;
            let pair = |base: u32| -> Vec<f64> {
                (0..n)
                    .map(|k| {
                        let at = base.wrapping_add(8 * k as u32);
                        f64::from_bits(u64::from(mem.u32(at)) | u64::from(mem.u32(at + 4)) << 32)
                    })
                    .collect()
            };
            watch(table..table + 0x18, "ngp idle table");
            if n != 0 {
                watch(xs_at..xs_at + 8 * n as u32, "ngp idle xs");
                watch(ys_at..ys_at + 8 * n as u32, "ngp idle ys");
            }
            IdleTable { present: true, lookup, xs: pair(xs_at).into(), ys: pair(ys_at).into() }
        };
        NgpEngine { starter_held, modes, ring, idle, retired }
    }

    /// The words' byte ranges, named: retired from the image and held by the gate from the end of boot.
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        self.retired.clone()
    }
}

/// The words of NGP's settings and game objects a step reads, constant after the boot's `ngp_init`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// The drivetrain loss word (`+0xe88`).
    pub loss: u32,
    pub surface_heat: SurfaceHeatPercent,
    /// The friction's speed fade of the front and the rear wheels (`+0xfe8`, `+0x1168`).
    pub speed_fade: [f32; 2],
    /// The strut's progressive bump stop: the settings' bit `0x20000` of `+0xe38` with the game object's `+0x69c` bit 0
    /// (`None` until NGP made the game object).
    pub progressive: Option<bool>,
}

/// NGP's per-car `.data` words that are constant after boot (`car_init` writes them), read once after the boot's
/// `ngp_init` and held with the definitions ([`crate::store::defs::Defs`]). The words a step writes (the atmosphere's,
/// the drag factor) are [`NgpAir`], held typed state a step owns.
#[derive(Clone, Debug, PartialEq)]
pub struct CarTuning {
    /// The words of NGP's settings and game objects a step reads (`None` until NGP made the settings object).
    pub settings: Option<Settings>,
    pub strut: NgpStep,
    /// The tyre's relax rate and airflow factors.
    pub relax_rate: f32,
    pub factors: [f32; 2],
    pub vcu: VcuTuning,
    pub probe: WheelTuning,
    pub step_slip: [f32; 3],
    /// The engine stage's words (its air is the atmosphere's: [`CarTuning::engine`]).
    pub band: [f32; 2],
    pub rev_gate: [f32; 3],
    pub misfire_speed: f32,
    pub misfire_heat: f32,
    pub stall_speed: f32,
    /// The axle split, the viscous gain and the engine's maximum torque (one word), the handbrake factor, the drive's
    /// speed scale, the idle band and the engine wrapper's braking and stall speed.
    pub split: f32,
    pub viscous_gain: f32,
    pub handbrake_factor: f32,
    pub drive_scale: f32,
    pub idle_band: f32,
    pub braking: f32,
    pub wrapper_stall_speed: f32,
    pub emit_impact: f32,
    /// The running addresses of the words read: what a step must not write.
    pub watched: Vec<u32>,
}

impl CarTuning {
    /// The words in `mem`, `None` without NGP. The base is the run's ([`Scope`]) when set (the boot's construction
    /// frames run before NGP patches its key dict), else the image's.
    pub fn read(mem: &Mem) -> Option<Self> {
        let base = match BASE.get() {
            0 => base_in(mem),
            base => base,
        };
        (base != 0).then(|| {
            let run = |addr| addr - FILE_BASE + base;
            let object = |word| match mem.u32(run(word)) {
                0 => 0,
                pointer => mem.u32(pointer),
            };
            let mut watched = Vec::new();
            let (settings, game) = (object(SETTINGS), object(GAME));
            let settings = (settings != 0).then(|| {
                let mut word = |off| {
                    watched.push(settings + off);
                    mem.u32(settings + off)
                };
                let flags = word(0xe38);
                Settings {
                    loss: word(0xe88),
                    surface_heat: SurfaceHeatPercent {
                        class_2: word(0xe98),
                        class_1: word(0xea8),
                        class_3: word(0xeb8),
                    },
                    speed_fade: [f32::from_bits(word(0xfe8)), f32::from_bits(word(0x1168))],
                    progressive: (game != 0).then(|| {
                        watched.push(game + 0x69c);
                        flags & 0x20000 != 0 && mem.u32(game + 0x69c) & 1 != 0
                    }),
                }
            });
            let mut d = |addr| {
                watched.push(run(addr));
                mem.f32(run(addr))
            };
            CarTuning {
                settings,
                strut: NgpStep { fade_threshold: d(0x1017_2ca8), fade_scale: d(0x1017_2cac) },
                relax_rate: d(0x1017_1478),
                factors: [d(0x1017_1470), d(0x1017_1474)],
                vcu: VcuTuning {
                    cooldown: d(0x1017_2db0),
                    launch_rpm: d(0x1017_2db4),
                    clutch_from: d(0x1017_1ae4),
                    clutch_to: d(0x1017_2338),
                    clutch_slope: d(0x1017_67c4),
                    cut_margin: d(0x1017_1ab4),
                },
                probe: WheelTuning { fill: d(0x1017_1300), weight: d(0x1017_1304), pose: d(0x1017_1308) },
                step_slip: [d(0x1017_2f58), d(0x1017_2f5c), d(0x1017_2f60)],
                band: [d(0x1017_1ac4), d(0x1017_1ac8)],
                rev_gate: [d(0x1017_1aa8), d(0x1017_1aac), d(0x1017_1ab0)],
                misfire_speed: d(0x1017_1ab8),
                misfire_heat: d(0x1017_1ac0),
                stall_speed: d(0x1017_1abc),
                split: d(SPLIT),
                viscous_gain: d(0x1017_1aa0),
                handbrake_factor: d(0x1017_1a94),
                drive_scale: d(0x1017_1aa4),
                idle_band: d(0x1017_1a98),
                braking: d(0x1017_234c),
                wrapper_stall_speed: d(0x1017_1a9c),
                emit_impact: d(0x1017_130c),
                watched,
            }
        })
    }

    /// The words NGP's strut step reads: its settings and game objects and its per-car fade words.
    pub fn strut(&self) -> strut_car::NgpWords {
        strut_car::NgpWords { progressive: self.settings.and_then(|s| s.progressive), step: self.strut }
    }

    /// The words NGP's tyre steps read; the air's temperature is the held atmosphere's (`air`).
    pub fn tyre(&self, air: Atmosphere) -> tyre_car::NgpWords {
        tyre_car::NgpWords {
            surface_heat: self.settings.map(|s| s.surface_heat),
            air_temperature: air.temperature,
            relax_rate: self.relax_rate,
            factors: self.factors,
        }
    }

    /// The engine stage's words; `air` is the held atmosphere.
    pub fn engine(&self, air: Atmosphere) -> EngineTuning {
        EngineTuning {
            air,
            band: self.band,
            rev_gate: self.rev_gate,
            misfire_speed: self.misfire_speed,
            misfire_heat: self.misfire_heat,
            stall_speed: self.stall_speed,
        }
    }

    /// The ground probe's tuning: its collision system is `mem`'s.
    pub fn probe(&self, mem: &Mem) -> ProbeTuning {
        ProbeTuning { collision: crate::stage::layout::CollisionQuery::WheelProbe.system(mem), wheel: self.probe }
    }
}

#[cfg(test)]
mod tests {
    use super::NgpRing;

    /// The typed ring's slot and shift walk its entries as the header arithmetic did: an unallocated
    /// block is noted, and the scan stops at the first entry over
    /// the stall speed.
    #[test]
    fn the_typed_ring_shifts_and_scans() {
        let mut ring =
            NgpRing { valid: true, map_size: 4, off: 0, size_word: 1, entries: vec![0.0; 16], blocks: vec![false; 4] };
        let (_, _, _, block) = ring.slot().expect("a slot");
        assert!(!ring.block_present(block));
        ring.note_block(block);
        assert!(ring.block_present(block));
        assert!(ring.shift(1.0, 2.0));
        assert_eq!(ring.size_word, 1);
        assert!(!ring.shift(3.0, 2.0));
        assert_eq!(ring.entries[0], 3.0);
    }
}
