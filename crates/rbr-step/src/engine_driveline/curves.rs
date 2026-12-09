//! The `E39_*` row and table helpers.

use rbr_physics::engine_driveline::{drive_curve, layout};
use rbr_physics::mem::Mem;

/// `E39_Worker4060` on the curve state `state`, the block `c` and the def `n` (read on `mem`).
pub(crate) fn row_value_of(mem: &Mem, state: &mut layout::CurveState, dt: f32, c: u32, n: u32, s: f32) -> f64 {
    let row = layout::CurveRow::load(mem, layout::curve_row_at(n, layout::BrakeBlock::row_index(mem, c)));
    let tables = layout::CurveTables::load(mem, n);
    let block_gain = layout::BrakeBlock::gain(mem, c);
    drive_curve::row_value(dt, &row, state, &tables, block_gain, s)
}

// The E41 helpers (stdcall).

// CEngine.
