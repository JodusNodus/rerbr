//! NGP.dll's running addresses and per-car `.data` helpers (`notes/ngp.md`). NGP.dll is relocated in a running
//! game, so its `.data` words are addressed relative to the image's base, which the runner sets for each run
//! ([`Scope`]; 0 without NGP).

use std::cell::Cell;

use crate::car_body::atmosphere::Atmosphere;
use crate::engine_driveline::layout::EngineTuning;
use crate::mem::Mem;
use crate::spring_damper::{car as strut_car, NgpStep};
use crate::tyre::layout::car as tyre_car;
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

/// The float at NGP.dll file address `addr` in its `.data` (as `10171ad8`, the air pressure).
pub fn data_f32(mem: &Mem, addr: u32) -> f32 {
    mem.f32(at(addr).expect("hooked only with NGP"))
}

/// The words NGP's strut step reads: its settings and game objects and its per-car fade words.
pub fn strut_words(mem: &Mem) -> strut_car::NgpWords {
    let word = |addr| at(addr).expect("hooked only with NGP");
    strut_car::NgpWords {
        settings: mem.u32(mem.u32(word(SETTINGS))),
        game: mem.u32(mem.u32(word(GAME))),
        step: NgpStep { fade_threshold: mem.f32(word(0x1017_2ca8)), fade_scale: mem.f32(word(0x1017_2cac)) },
    }
}

/// The words NGP's tyre steps read: its settings object, the air's temperature, the relax rate and the airflow
/// factors.
pub fn tyre_words(mem: &Mem) -> tyre_car::NgpWords {
    let word = |addr| data_f32(mem, addr);
    tyre_car::NgpWords {
        settings: mem.u32(mem.u32(at(SETTINGS).expect("hooked only with NGP"))),
        air_temperature: word(0x1017_1adc),
        relax_rate: word(0x1017_1478),
        factors: [word(0x1017_1470), word(0x1017_1474)],
    }
}

/// The VCU's shift cooldown, launch rpm and launch clutch band: NGP's per-car `.data`.
pub fn vcu_tuning(mem: &Mem) -> VcuTuning {
    let d = |a| data_f32(mem, a);
    VcuTuning {
        cooldown: d(0x1017_2db0),
        launch_rpm: d(0x1017_2db4),
        clutch_from: d(0x1017_1ae4),
        clutch_to: d(0x1017_2338),
        clutch_slope: d(0x1017_67c4),
        cut_margin: d(0x1017_1ab4),
    }
}

/// The engine stage's air and tuning words: NGP's `.data`.
pub fn engine_tuning(mem: &Mem) -> EngineTuning {
    let d = |a| data_f32(mem, a);
    EngineTuning {
        air: Atmosphere {
            temperature: d(0x1017_1adc),
            pressure: d(0x1017_1ad8),
            density: d(0x1017_1ae0),
            inv_pressure: d(0x1017_67c8),
            pressure_115: d(0x1017_67cc),
            pressure_0987: d(0x1017_67d0),
        },
        band: [d(0x1017_1ac4), d(0x1017_1ac8)],
        rev_gate: [d(0x1017_1aa8), d(0x1017_1aac), d(0x1017_1ab0)],
        misfire_speed: d(0x1017_1ab8),
        misfire_heat: d(0x1017_1ac0),
        stall_speed: d(0x1017_1abc),
    }
}

/// NGP's axle split for `M9BC0`'s leaves.
pub fn drive_split(mem: &Mem) -> f32 {
    data_f32(mem, SPLIT)
}

/// NGP's per-car wheel constants (`10171300`, `10171304`, `10171308`) and the probe's collision system.
pub fn probe_tuning(mem: &Mem) -> ProbeTuning {
    ProbeTuning {
        collision: crate::stage::layout::CollisionQuery::WheelProbe.system(mem),
        wheel: WheelTuning {
            fill: data_f32(mem, 0x1017_1300),
            weight: data_f32(mem, 0x1017_1304),
            pose: data_f32(mem, 0x1017_1308),
        },
    }
}
