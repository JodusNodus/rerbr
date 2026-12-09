//! NGP.dll's running addresses: the thread-local base ([`Scope`]), file and running conversion, and the trampoline and emit-wrapper tables.

use std::cell::Cell;

use rbr_physics::mem::Mem;

pub(crate) const FILE_BASE: u32 = 0x1000_0000;

/// NGP.dll's image size (`SizeOfImage` 0x1a2000), rounded up.
const SIZE: u32 = 0x0020_0000;

thread_local! {
    /// NGP.dll's base for the run on this thread, 0 without NGP ([`Scope`]).
    static BASE: Cell<u32> = const { Cell::new(0) };
    /// NGP's wall clock (us) for this thread's step, when a playback replays a recording's ([`set_wall_clock`]).
    pub(crate) static WALL_CLOCK: Cell<Option<u64>> = const { Cell::new(None) };
}

/// The wall clock NGP's starter reads during the next steps on this thread (us, `QueryPerformanceCounter` as
/// `0x10111ce0` scales it), from a recording; `None` (the default) times the starter by simulation time.
pub fn set_wall_clock(us: Option<u64>) {
    WALL_CLOCK.set(us);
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

/// NGP's trampolines to the original exe functions behind its patches (rbr-recomp `notes/ngp-replacements.md`, "Trampoline to
/// the original"): each calls the exe function with its own arguments and returns its result. The two to
/// `CScratch::Step` (`0x1005b540`) and `CSpringDamper::Step` (`0x10059e80`) are not listed: NGP's wrappers of those
/// steps are bound and run the kernels themselves.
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

/// The exe function the runner runs for the NGP code at `addr` (a running address): the target of a trampoline,
/// or the 1.02 emit an emit wrapper stands for.
pub fn original_for(addr: u32) -> Option<u32> {
    let at = file(addr);
    TRAMPOLINES.iter().find_map(|&(t, exe)| (t == at).then_some(exe))
}

/// The file address `addr` at the image's base (`None` without NGP).
pub(crate) fn at(addr: u32) -> Option<u32> {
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
