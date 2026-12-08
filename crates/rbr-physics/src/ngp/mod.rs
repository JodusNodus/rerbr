//! NGP 7.4.778 (Next Generation Physics), ported (`notes/ngp.md`). NGP is the 1.02 physics plus its own functions,
//! repointed constants and code edits in exe functions, and per-car values in its `.data`. The model functions now
//! live in the subsystems (`spring_damper`, `tyre`, `engine_driveline`, `car_body`, `wheel`, `stage`); what stays here
//! is [`sign`] and [`layout`]: NGP.dll's addresses, the game's records, the per-car init and the stage state.
//!
//! NGP's own code is SSE: every operation rounds to its type, unlike the exe's x87 code, which runs at 53-bit
//! precision under NGP (`notes/ngp.md`, "x87 precision").

pub mod layout;

/// NGP's sign: 0 for a zero, else -1 or 1 by the sign bit (NaN too, unlike 1.02's 0).
pub fn sign(x: f32) -> i32 {
    if x == 0.0 {
        0
    } else if x.is_sign_negative() {
        -1
    } else {
        1
    }
}
