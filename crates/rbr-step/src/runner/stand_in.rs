//! The code outside the bindings that the runner runs as its known effect ([`StandIn`]): the empty functions,
//! the connections' `Invoke` trampolines and the CRT stand-ins, by their code or their address in the exe.

use rbr_physics::mem::Mem;

use super::{
    CRT_COS, CRT_DELETE, CRT_DELETE_ARRAY, CRT_NEW, CRT_NEW_ARRAY, CRT_SIN, QUERY_PERFORMANCE_COUNTER, VECTOR_CTOR,
    VECTOR_DTOR,
};

/// The code stand-ins the step and the boot's `CCar::UpdateA720` reach (a `ret n`, an `Invoke` trampoline), by address,
/// for an image without the exe's `.text` (`rbr-standalone --boot`): those a whole-stage run met,
/// the drive's hook under `UpdateMrr`, and 0x519e10, which the boot's run reaches
/// after it differs. 0x519dd0 is `CEntity`'s empty `Vf128x` slot, which the solver's `Emit4DC0` calls on a body (the
/// boot's run reaches it too), and 0x519bc0 its empty slot 9 (`E43Vf24`), which `StepForward` calls (the boot's
/// v2-gravel-impreza03-24 run). 0x5e3f10 and 0x4afa70 are the engine-fire connections' trampolines.
/// `tests::code_stand_ins_match_the_exe` checks them against the exe's code.
pub(super) const CODE_STAND_INS: [(u32, StandIn); 33] = [
    (0x499e60, StandIn::Ret(4)),
    (0x499e70, StandIn::Ret(4)),
    (0x499e90, StandIn::Ret(0)),
    (0x4ac490, StandIn::Ret(4)),
    (0x4ac790, StandIn::Ret(4)),
    (0x4e5830, StandIn::Ret(0)),
    (0x503aa0, StandIn::Ret(0)),
    (0x50d570, StandIn::Ret(4)),
    (0x519b80, StandIn::Ret(0)),
    (0x572ff0, StandIn::Ret(4)),
    (0x519e10, StandIn::Ret(0x18)),
    (0x519dd0, StandIn::Ret(0x20)),
    (0x519bc0, StandIn::Ret(4)),
    (0x47aa90, INVOKE),
    (0x491b10, INVOKE),
    (0x49b6e0, INVOKE),
    (0x4af5d0, INVOKE),
    (0x4af6e0, INVOKE),
    (0x4af900, INVOKE),
    (0x4d7900, INVOKE),
    (0x57a6e0, INVOKE),
    (0x57a740, INVOKE),
    (0x5e3c70, INVOKE),
    (0x5e3fd0, INVOKE),
    (0x5f7b50, INVOKE),
    (0x5fec70, INVOKE),
    (0x5fece0, INVOKE),
    (0x61f620, INVOKE),
    (0x61f740, INVOKE),
    (0x4ea830, VC_INVOKE),
    (0x5e5d10, VC_INVOKE),
    (0x5e3f10, INVOKE),
    (0x4afa70, INVOKE),
];
const INVOKE: StandIn = StandIn::Invoke { method: 0x14, owner_offset: None };
const VC_INVOKE: StandIn = StandIn::Invoke { method: 0x18, owner_offset: Some(0x1c) };

/// Code outside the bindings that the runner runs as its known effect. None of it is in `bindings()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandIn {
    /// `CConnection<..>::Invoke`, `mov eax, ecx; mov ecx, [eax + 0x10]; jmp [eax + 0x14]`: the method at
    /// `[conn + method]` on the owner `[conn + 0x10]`, with the same stack. The `VCCConn` form adds `[conn + 0x1c]` to
    /// the owner and jumps through +0x18.
    Invoke {
        method: u32,
        owner_offset: Option<u32>,
    },
    /// `ret n`.
    Ret(u32),
    /// The CRT sine and cosine wrappers, `fld [esp + 4]; fsin` (`fcos`); `ret`: `math::trig`'s model of the x87.
    Sin,
    Cos,
    /// The CRT's `eh vector constructor iterator` and `eh vector destructor iterator`.
    VectorCtor,
    VectorDtor,
    /// `QueryPerformanceCounter` (through the import table).
    Counter,
    /// The executable's CRT `operator new` and its `new[]` jump, and NGP's `operator new`, modeled by the runner-only
    /// allocator.
    Allocate,
    /// The executable's scalar and array `operator delete`, returning runner-only blocks to their size list.
    Free,
}

/// Whether `addr` is one of the `ret n` stand-ins of [`CODE_STAND_INS`] (the exe's empty functions).
pub(crate) fn is_ret(addr: u32) -> bool {
    CODE_STAND_INS.iter().any(|&(at, s)| at == addr && matches!(s, StandIn::Ret(_)))
}

/// The stand-in at `addr`, by its code bytes or its address.
pub fn stand_in(mem: &Mem, addr: u32) -> Option<StandIn> {
    // An image without the exe's code (`rbr-standalone --boot`) has the code stand-ins by address.
    let Some(code) = mem.try_read(addr, 11) else {
        return CODE_STAND_INS.iter().find_map(|&(at, s)| (at == addr).then_some(s)).or_else(|| by_address(mem, addr));
    };
    code_stand_in(&code).or_else(|| by_address(mem, addr))
}

/// The stand-in `code` (at least 11 bytes) is by itself: an `Invoke` trampoline or a `ret n`.
pub(super) fn code_stand_in(code: &[u8]) -> Option<StandIn> {
    if code[..8] == [0x8b, 0xc1, 0x8b, 0x48, 0x10, 0xff, 0x60, 0x14] {
        return Some(StandIn::Invoke { method: 0x14, owner_offset: None });
    }
    if code[..11] == [0x8b, 0xc1, 0x8b, 0x48, 0x1c, 0x03, 0x48, 0x10, 0xff, 0x60, 0x18] {
        return Some(StandIn::Invoke { method: 0x18, owner_offset: Some(0x1c) });
    }
    match code[0] {
        0xc3 => Some(StandIn::Ret(0)),
        0xc2 => Some(StandIn::Ret(u32::from(code[1]) | u32::from(code[2]) << 8)),
        _ => None,
    }
}

/// The stand-ins known by their address: the CRT's and `QueryPerformanceCounter`.
fn by_address(mem: &Mem, addr: u32) -> Option<StandIn> {
    Some(match addr {
        CRT_NEW | CRT_NEW_ARRAY => StandIn::Allocate,
        CRT_DELETE | CRT_DELETE_ARRAY => StandIn::Free,
        CRT_SIN => StandIn::Sin,
        CRT_COS => StandIn::Cos,
        VECTOR_CTOR => StandIn::VectorCtor,
        VECTOR_DTOR => StandIn::VectorDtor,
        _ if addr == mem.u32(QUERY_PERFORMANCE_COUNTER) => StandIn::Counter,
        _ if Some(addr) == crate::ngp::at(crate::engine_driveline::OPERATOR_NEW) => StandIn::Allocate,
        _ => return None,
    })
}
