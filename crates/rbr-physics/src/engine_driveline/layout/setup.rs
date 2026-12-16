//! `CDrive::M8770`, which copies the drive setup into the definition. (The gear rows' selection from the options
//! is a pure function of the decoded setup and options: `crate::load::layout::select_gear_rows`.)

use crate::mem::Mem;
use crate::ntweak::set_dirty;

/// The setup's gear rows (`E13Mixed50`, 0x50 bytes each) and a tweak's value, after its header.
const SETUP_ROWS: u32 = 0x3C;
/// The setup rows of the final drive and the drop gear.
const SETUP_FINAL_DRIVE: u32 = 0x35C;
const SETUP_DROP_GEAR: u32 = 0x3AC;
const TWEAK_VALUE: u32 = 0xC;

/// The tweaks `CDrive::M8770` copies from the drive setup into the drive definition (setup offset, definition offset):
/// the three differentials' torques, then the twelve gear rows' five tweaks each.
fn setup_tweaks_in_def() -> impl Iterator<Item = (u32, u32)> {
    [(0xC, 0x4C), (0x1C, 0xAC), (0x2C, 0x10C)]
        .into_iter()
        .chain((0..12 * 5).map(|k| (SETUP_ROWS + 0x10 * k, 0x688 + 0x10 * k)))
}
/// The definition's tweaks `M8770` sets from [`drive::SetupTerms`](crate::engine_driveline::drive::SetupTerms): the final ratio, the
/// footbrake pressure, and the four wheels' brake ratios (front, front, rear, rear).
const DEF_FINAL_RATIO: u32 = 0xA48;
const DEF_FOOTBRAKE: u32 = 0x614;
const DEF_BRAKE_RATIOS: [u32; 4] = [0x20C, 0x2FC, 0x3EC, 0x4DC];
/// The setup's front and rear brake pressures.
const SETUP_FRONT_PRESSURE: u32 = 0x55C;
const SETUP_REAR_PRESSURE: u32 = 0x60C;

/// `CDrive::M8770(setup)` (0x508770) on the drive definition `def` (the drive's `+4`): each copied tweak's name, dirty
/// flag and value words, then the derived values, each tweak marked dirty first.
pub fn drive_setup_into_def(mem: &mut Mem, def: u32, setup: u32) {
    for (from, to) in setup_tweaks_in_def() {
        for word in [4, 8, 0xC] {
            mem.set_u32(def + to + word, mem.u32(setup + from + word));
        }
    }
    let terms = crate::engine_driveline::drive::setup_terms(
        mem.f32(setup + SETUP_FINAL_DRIVE + TWEAK_VALUE),
        mem.f32(setup + SETUP_DROP_GEAR + TWEAK_VALUE),
        mem.f32(setup + SETUP_FRONT_PRESSURE + TWEAK_VALUE),
        mem.f32(setup + SETUP_REAR_PRESSURE + TWEAK_VALUE),
    );
    let ratios = [terms.front, terms.front, terms.rear, terms.rear];
    for (at, value) in [(DEF_FINAL_RATIO, terms.final_ratio), (DEF_FOOTBRAKE, terms.footbrake)]
        .into_iter()
        .chain(DEF_BRAKE_RATIOS.into_iter().zip(ratios))
    {
        set_dirty(mem, def + at);
        mem.set_f32(def + at + TWEAK_VALUE, value);
    }
}
