//! Bindings of NGP.dll's own functions (`rbr_physics::ngp`, `notes/ngp.md`). NGP.dll is relocated in a running game,
//! so its bindings are listed at file addresses (base `0x10000000`) and hooked at the image's base, which the
//! runner sets for each run ([`Scope`]; 0 without NGP, where they aren't hooked).

mod address;
mod calls;

pub(crate) use calls::Call;

use crate::car_body::{atmosphere_update, downforce_update};
use crate::engine_driveline::{
    axle_worker, curve_term_binding, drive_line_sample, drive_wrapper, engine_wrapper, starter_binding, wheel_latch,
    wheel_slip_value, CURVE_TERM, ENGINE_WRAPPER, STARTER,
};
use crate::{Binding, Ctx};
pub(crate) use address::{at, FILE_BASE, WALL_CLOCK};
pub use address::{base_in, file, file_at, original_for, set_wall_clock, Scope};

use crate::stage::sample_slot;
use crate::tyre::{compute_outputs, convection, damper_step1, damper_step1_scratch, damper_step2, step_wrapper};
use crate::wheel::tag_blend;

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

/// NGP's per-car axle split (`rbr_physics::engine_driveline::drive_wheels`).
pub(crate) const SPLIT: u32 = 0x1017_1a90;

pub(crate) fn f(word: u32) -> f32 {
    f32::from_bits(word)
}

/// The float at NGP.dll file address `addr` in its `.data` (as `10171ad8`, the air pressure).
pub(crate) fn data_f32(ctx: &Ctx, addr: u32) -> f32 {
    ctx.mem.f32(at(addr).expect("hooked only with NGP"))
}

const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("ngp", addr, name, run)
}

pub static BINDINGS: [Binding; 19] = [
    bind(0x1001_5fc0, "NGP drive line sampler (SampleBig)", drive_line_sample),
    bind(STARTER, "NGP starter (M6C90)", starter_binding),
    bind(0x1004_b5a0, "NGP atmosphere", atmosphere_update),
    bind(0x1004_7040, "NGP downforce", downforce_update),
    bind(0x1004_d2f0, "NGP DamperStep1", damper_step1),
    bind(0x1004_d3c0, "NGP DamperStep1 (scratch factor)", damper_step1_scratch),
    bind(0x1004_d380, "NGP DamperStep2", damper_step2),
    bind(0x1005_b4a0, "NGP ComputeOutputs wrapper", compute_outputs),
    bind(0x1004_7300, "NGP CDrive::M93A0", crate::engine_driveline::clutch_torque),
    bind(0x1005_e8a0, "NGP E51Wheel::M3D230", tag_blend),
    bind(0x1004_58c0, "NGP CDrive::M5FE0", wheel_slip_value),
    bind(0x1004_5b80, "NGP CDrive::M6260", wheel_latch),
    bind(0x1004_df40, "NGP E44MatTable slot lookup", sample_slot),
    bind(0x1004_8d50, "NGP CDrive::M9BC0 wrapper (diffs)", drive_wrapper),
    bind(0x1004_87f0, "NGP axle worker (drive types 4 and 5)", axle_worker),
    bind(0x1004_d410, "NGP tyre convection (RelaxStep's DamperStep1)", convection),
    bind(CURVE_TERM, "NGP E39_Hook4160 rewrite (curve term and heat)", curve_term_binding),
    bind(ENGINE_WRAPPER, "NGP engine wrapper (Fwd18E20's jmp)", engine_wrapper),
    bind(0x1005_b660, "NGP CScratch::Step wrapper", step_wrapper),
];
