//! The subsystem globals `E46_AppInit` reads and publishes, the registrars, the wall relays, the physics object and
//! its state's entity lists, the cell grid and the CDef flags.

use crate::mem::Mem;

/// The subsystem globals `E46_AppInit` reads: the wall manager, the collision def and the water table.
pub const WALL_MANAGER_GLOBAL: u32 = 0x007c_63c8;
/// `g_8ef7e0`: the zero vector. An `E09Vec4` that `E46_AppInit` clears and nothing writes again (the original only
/// passes its address). Every collision event gets it as `CCollisionEvent::InitFull`'s fourth argument
/// (`E33MakeEvent`'s seventh): `InitFull` copies it to the event's +0xd0 and runs it through the body transform
/// (`E43PairWalk::MB560`).
pub const ZERO_VEC4: u32 = 0x008e_f7e0;
/// The signal manager (`g_signalManager`).
pub(crate) const SIGNAL_MANAGER: u32 = 0x0089_3600;
/// The replay manager (`g_e19Ptr893634`), the telemetry receiver of the contact loop.
pub const TELEMETRY_GLOBAL: u32 = 0x0089_3634;

pub fn wall_manager() -> u32 {
    crate::exe_view::data(WALL_MANAGER_GLOBAL)
}

pub fn signal_manager<R: crate::store::Raw + ?Sized>(mem: &R) -> u32 {
    crate::exe_view::signal_manager(mem)
}

/// A registrar node linked into the signal manager by `E46_AppInit`: the node, the manager's list head (its tail is at
/// +4 and its count at +8), and the globals that keep the previous tail (`prev`), a zero (`zero`) and the head's
/// address (`list`).
pub struct Registrar {
    pub node: u32,
    pub head: u32,
    pub prev: u32,
    pub zero: u32,
    pub list: u32,
}

/// The two registrar nodes `E46_AppInit` links, in the original's order.
pub const REGISTRARS: [Registrar; 2] = [
    Registrar { node: 0x0165_a338, head: 0x2e00, prev: 0x0165_a340, zero: 0x0165_a33c, list: 0x0165_a344 },
    Registrar { node: 0x0165_a39c, head: 0x3660, prev: 0x0165_a3a4, zero: 0x0165_a3a0, list: 0x0165_a3a8 },
];

/// The target of a wall relay (`E43HostRel` +0x18): the list whose count the release lowers.
pub fn relay_target(mem: &Mem, relay: u32) -> u32 {
    mem.u32(relay + 0x18)
}

/// The link of a wall relay (`E43HostRel` +0x10), the one `E34Link10::UnlinkA` takes.
pub fn relay_link(relay: u32) -> u32 {
    relay + 0x10
}

/// Lowers the count (+0x08) of the list at `target` by one.
pub fn release_target(mem: &mut Mem, target: u32) {
    let count = mem.u32(target + 8);
    mem.set_u32(target + 8, count.wrapping_sub(1));
}

/// The state of a `CPhysics` (+0x20).
pub fn state_of(mem: &Mem, physics: u32) -> u32 {
    crate::exe_view::physics_word(mem, physics, crate::exe_view::PHYSICS_STATE_AT)
}

/// The physics object (`g_1659b70`).
pub const PHYSICS_GLOBAL: u32 = 0x0165_9b70;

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
pub const CELL_GRID_GLOBAL: u32 = 0x008e_b794;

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

/// The physics definition's (`CPhysics::CDef`, at the physics object's `+0x24`) tail words a step reads:
/// `MaxTimeStep`, the gravity vector (`vecGravity`'s value), the step flags, the debug flags, the log and
/// drag-gate flags and the velocity clamp's limit and scale. Decoded at the boot's end (`store::defs`);
/// the definition is constant after the boot's `ngp_init`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhysicsDef {
    /// `MaxTimeStep` (`+0x1608c`).
    pub max_time_step: f32,
    /// `vecGravity`'s value (`+0x160b0`): the gravity vector, four lanes.
    pub gravity: [f32; 4],
    /// The step flags (`+0x160cc`).
    pub flags: u32,
    /// The debug flags (`+0x160e0`).
    pub debug_flags: u32,
    /// The log flags (`+0x160f4`): the drag and body gates' bits live here too.
    pub log_flags: u32,
    /// The velocity clamp's limit (`+0x1610c`).
    pub clamp_limit: f32,
    /// The velocity clamp's scale (`+0x1611c`).
    pub clamp_scale: f32,
    /// The tag the wheels' ray blocks take when the step flags have `0x400` (`+0x1614c`).
    pub pair_tag: u32,
}

/// The physics definition's tail span a lift reads whole (`+0x1608c..+0x16150`).
pub const PHYSICS_TAIL: std::ops::Range<u32> = 0x1608c..0x16150;

impl PhysicsDef {
    /// The definition tail at `keeper` (its address through the physics global's `+0x24`), from the image:
    /// `None` where the image does not hold it (a synthetic image, or the gravity sentinel in its place).
    pub fn lift(mem: &Mem, keeper: u32) -> Option<Self> {
        if keeper == 0
            || mem.try_read(keeper + PHYSICS_TAIL.start, (PHYSICS_TAIL.end - PHYSICS_TAIL.start) as usize).is_none()
        {
            return None;
        }
        let word = |off: u32| mem.u32(keeper + off);
        let float = |off: u32| f32::from_bits(word(off));
        Some(PhysicsDef {
            max_time_step: float(0x1608c),
            gravity: [0x160b0, 0x160b4, 0x160b8, 0x160bc].map(|off| float(off)),
            flags: word(0x160cc),
            debug_flags: word(0x160e0),
            log_flags: word(0x160f4),
            clamp_limit: float(0x1610c),
            clamp_scale: float(0x1611c),
            pair_tag: word(0x1614c),
        })
    }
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
