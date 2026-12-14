//! NGP's wheel tuning words, and the tag blend binding.

use crate::mem::Mem;
use crate::step::Host;
use crate::wheel::layout::ProbeTuning;

/// NGP's per-car load thresholds of the wheel step (`10172f58`, `10172f5c`, `10172f60`; `wheel_step`).
pub(crate) fn step_slip(host: &dyn Host) -> [f32; 3] {
    host.typed().defs.ngp().step_slip
}

/// NGP's per-car wheel constants (`10171300`, `10171304`, `10171308`; the last NGP also writes into the ground
/// probe's push at `0x53daa6`), and the probe's collision system, from `mem` alone (no call): what a direct caller
/// of the probe reads.
pub(crate) fn probe_tuning_mem(host: &dyn Host, mem: &Mem) -> ProbeTuning {
    host.typed().defs.ngp().probe(mem)
}
