//! `CDrive`'s inputs and accessors, the signal emits, the matrix helpers and the forwarded members.

use rbr_physics::engine_driveline::layout::DriveView;
use rbr_physics::engine_driveline::store::DriveStore;
use rbr_physics::engine_driveline::{drive, layout};
use rbr_physics::mem::Mem;

use super::{is_held, on_drive_in};
use crate::Host;

/// The step holds the drive for its inputs.
const HELD: &str = "the drive step holds the drive";

/// `CDrive::Set4820`'s body (0x504820) on the drive's store: the clutch slip into its lanes. Also the VCU's direct call.
pub(crate) fn clutch_slip(d: &mut DriveView, slip: f32) {
    let mut lanes = d.lanes();
    drive::set_clutch_slip(&mut lanes, slip);
    d.store_lanes(&lanes);
}

/// `CDrive::Set4510` (0x504510): `jmp [[this+0x10]+4]` with `this+0x10`, the scratch member. Its slot 1 is
/// `CScratch::Vf04` (0x502c00, `clear_lanes`).
pub(crate) fn reset_drive_part(host: &dyn Host, mem: &mut Mem, drive: u32) {
    const SCRATCH_VF04: u32 = 0x502c00;
    let scratch = drive + layout::DRIVE_SCRATCH;
    assert_eq!(mem.u32(mem.u32(scratch) + 4), SCRATCH_VF04, "the scratch member's slot 1 is not Vf04");
    assert!(is_held(host, drive), "{HELD}");
    on_drive_in(host, mem, drive, |d| layout::clear_drive_lanes(d));
}
