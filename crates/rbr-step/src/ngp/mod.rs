//! NGP.dll's running addresses and per-car data helpers (`rbr_physics::ngp`, `notes/ngp.md`). NGP.dll is relocated in
//! a running game, so its `.data` words are addressed relative to the image's base, which the runner sets for each run
//! ([`Scope`]; 0 without NGP).

mod address;

use crate::Ctx;
pub(crate) use address::{at, WALL_CLOCK};
pub use address::{base_in, file, file_at, original_for, set_wall_clock, Scope};

/// The pointer to NGP's settings object (`0x10013cd0` returns `*(*10174bb0)`).
pub(crate) const SETTINGS: u32 = 0x1017_4bb0;

/// NGP's game object (`*(*10174ba0)`, `0x10011cb0`), whose `+0x69c` bit 0 enables the progressive bump stop.
const GAME: u32 = 0x1017_4ba0;

/// The words NGP's strut step reads: its settings and game objects and its per-car fade words.
pub(crate) fn strut_words(mem: &rbr_physics::mem::Mem) -> rbr_physics::spring_damper::car::NgpWords {
    let word = |addr| at(addr).expect("hooked only with NGP");
    rbr_physics::spring_damper::car::NgpWords {
        settings: mem.u32(mem.u32(word(SETTINGS))),
        game: mem.u32(mem.u32(word(GAME))),
        step: rbr_physics::spring_damper::NgpStep {
            fade_threshold: mem.f32(word(0x1017_2ca8)),
            fade_scale: mem.f32(word(0x1017_2cac)),
        },
    }
}

/// The words NGP's tyre steps read: its settings object, the air's temperature, the relax rate and the airflow
/// factors.
pub(crate) fn tyre_words(mem: &rbr_physics::mem::Mem) -> rbr_physics::tyre::layout::car::NgpWords {
    let word = |addr| mem.f32(at(addr).expect("hooked only with NGP"));
    rbr_physics::tyre::layout::car::NgpWords {
        settings: mem.u32(mem.u32(at(SETTINGS).expect("hooked only with NGP"))),
        air_temperature: word(0x1017_1adc),
        relax_rate: word(0x1017_1478),
        factors: [word(0x1017_1470), word(0x1017_1474)],
    }
}

/// NGP's per-car axle split (`rbr_physics::engine_driveline::drive_wheels`).
pub(crate) const SPLIT: u32 = 0x1017_1a90;

pub(crate) fn f(word: u32) -> f32 {
    f32::from_bits(word)
}

/// The float at NGP.dll file address `addr` in its `.data` (as `10171ad8`, the air pressure).
pub(crate) fn data_f32(ctx: &Ctx, addr: u32) -> f32 {
    ctx.mem.f32(at(addr).expect("hooked only with NGP"))
}
