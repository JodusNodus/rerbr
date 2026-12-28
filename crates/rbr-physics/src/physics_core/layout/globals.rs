//! The subsystem globals `E46_AppInit` reads and publishes, the registrars, the wall relays, the physics object and
//! its state's entity lists, the cell grid and the CDef flags.

use crate::mem::Mem;

pub use rbr_world::store::defs::{PhysicsDef, PHYSICS_TAIL};

/// The signal manager (`g_signalManager`).
pub use rbr_world::exe_view::SIGNAL_MANAGER;
/// The replay manager (`g_e19Ptr893634`), the telemetry receiver of the contact loop.
pub use rbr_world::exe_view::TELEMETRY_GLOBAL;
/// The subsystem globals `E46_AppInit` reads: the wall manager, the collision def and the water table.
pub use rbr_world::exe_view::WALL_MANAGER_GLOBAL;

pub use rbr_world::exe_view::wall_manager;

pub fn signal_manager<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    crate::exe_view::signal_manager(mem)
}

/// The state of a `CPhysics` (+0x20).
pub fn state_of(mem: &Mem, physics: u32) -> u32 {
    crate::exe_view::physics_word(mem, physics, crate::exe_view::PHYSICS_STATE_AT)
}

/// The physics object (`g_1659b70`).
pub use rbr_world::exe_view::PHYSICS_GLOBAL;

pub fn physics<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    crate::exe_view::physics(mem)
}

/// The entity lists of a `CPhysics::CState` (head, tail, count), as `CState::RegWall` (0x5263d0) picks them from the
/// entity's slots 0x8c (`end_step`), 0x80 (`takes_part`) and 0x88 (`wall`), names ours by the list each picks: +0x480
/// (the list `StepForward` ends each step on) for the first, +0x450 (the bodies) for the second, else +0x470 (the
/// walls) for the third and +0x460 for none.
pub fn entity_list(state: u32, end_step: bool, takes_part: bool, wall: bool) -> u32 {
    state
        + match (end_step, takes_part, wall) {
            (true, _, _) => 0x480,
            (false, true, _) => 0x450,
            (false, false, true) => 0x470,
            (false, false, false) => 0x460,
        }
}

/// The cell grid global (`g_8eb794`) the detectors look their cells up on (`CCellGrid`).
pub use rbr_world::exe_view::CELL_GRID_GLOBAL;

pub fn cell_grid<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    crate::exe_view::cell_grid(mem)
}

pub fn set_cell_grid(mem: &mut Mem, grid: u32) {
    mem.set_u32(CELL_GRID_GLOBAL, grid);
}

/// The CDef's flags word (`+0x160cc` of the CDef the physics global points to, at its `+0x24`).
pub fn def_flags(mem: &Mem) -> u32 {
    let def = crate::exe_view::keeper(mem);
    mem.u32(def + 0x160cc)
}

/// The CDef's debug flags word (`+0x160e0`, `DbgFlags`'s value, of the CDef the physics global points to).
pub fn def_debug_flags(mem: &Mem) -> u32 {
    let def = crate::exe_view::keeper(mem);
    mem.u32(def + 0x160e0)
}

/// The physics object global (`g_1659b70`).
pub fn physics_global<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    crate::exe_view::physics(mem)
}
