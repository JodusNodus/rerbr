//! NGP's per-car tuning words in its `.data`, read the way the ports tune themselves.

use crate::Ctx;

use super::data_f32;

/// The VCU's shift cooldown, launch rpm and launch clutch band: NGP's per-car `10172db0`, `10172db4`, `10171ae4`,
/// `10172338` and `101767c4`.
pub(crate) fn vcu_tuning(ctx: &Ctx) -> rbr_physics::vcu::layout::Tuning {
    let d = |a| data_f32(ctx, a);
    rbr_physics::vcu::layout::Tuning {
        cooldown: d(0x1017_2db0),
        launch_rpm: d(0x1017_2db4),
        clutch_from: d(0x1017_1ae4),
        clutch_to: d(0x1017_2338),
        clutch_slope: d(0x1017_67c4),
        cut_margin: d(0x1017_1ab4),
    }
}
