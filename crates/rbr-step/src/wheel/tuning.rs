//! NGP's wheel tuning words, and the tag blend binding.

use rbr_physics::mem::Mem;
use rbr_physics::wheel::layout::{ProbeTuning, WheelTuning};

use crate::ngp::{at, data_f32};
use crate::Ctx;

/// NGP's per-car load thresholds of the wheel step (`10172f58`, `10172f5c`, `10172f60`; `wheel_step`).
pub(crate) fn step_slip(ctx: &Ctx) -> [f32; 3] {
    [0x1017_2f58, 0x1017_2f5c, 0x1017_2f60].map(|a| data_f32(ctx, a))
}

/// NGP's per-car wheel constants (`10171300`, `10171304`, `10171308`; the last NGP also writes into the ground
/// probe's push at `0x53daa6`), and the probe's collision system, from `mem` alone (no call): what a direct caller
/// of the probe reads.
pub(crate) fn probe_tuning_mem(mem: &Mem) -> ProbeTuning {
    ProbeTuning {
        collision: rbr_physics::stage::layout::CollisionQuery::WheelProbe.system(mem),
        wheel: WheelTuning {
            fill: mem.f32(at(0x1017_1300).expect("hooked only with NGP")),
            weight: mem.f32(at(0x1017_1304).expect("hooked only with NGP")),
            pose: mem.f32(at(0x1017_1308).expect("hooked only with NGP")),
        },
    }
}
