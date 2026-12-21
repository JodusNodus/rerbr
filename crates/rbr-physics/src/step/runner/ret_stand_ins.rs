//! The exe's empty functions (`ret n`) the step reaches by address, for an image without the exe's `.text`
//! (`rbr-standalone --boot`): those a whole-stage run met, the drive's hook under `UpdateMrr`, and 0x519e10, which the
//! boot's run reaches after it differs. 0x519dd0 is `CEntity`'s empty `Vf128x` slot, which the solver's `Emit4DC0` calls
//! on a body (the boot's run reaches it too), and 0x519bc0 its empty slot 9 (`E43Vf24`), which `StepForward` calls (the
//! boot's v2-gravel-impreza03-24 run). `tests::ret_stand_ins_match_the_exe` checks them against the exe's code.

/// The `ret n` functions, with the bytes `n` pops.
pub(super) const RET_STAND_INS: [(u32, u32); 13] = [
    (0x499e60, 4),
    (0x499e70, 4),
    (0x499e90, 0),
    (0x4ac490, 4),
    (0x4ac790, 4),
    (0x4e5830, 0),
    (0x503aa0, 0),
    (0x50d570, 4),
    (0x519b80, 0),
    (0x572ff0, 4),
    (0x519e10, 0x18),
    (0x519dd0, 0x20),
    (0x519bc0, 4),
];

/// Whether `addr` is one of the exe's empty `ret n` functions of [`RET_STAND_INS`].
pub(crate) fn is_ret(addr: u32) -> bool {
    RET_STAND_INS.iter().any(|&(at, _)| at == addr)
}

/// The bytes `n` a `ret n` at `code` pops: `ret` is `c3` (0), `ret n` is `c2 n n`.
#[cfg(test)]
pub(super) fn ret_pops(code: &[u8]) -> Option<u32> {
    match code[0] {
        0xc3 => Some(0),
        0xc2 => Some(u32::from(code[1]) | u32::from(code[2]) << 8),
        _ => None,
    }
}
