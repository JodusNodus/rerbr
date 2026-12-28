//! `CDrive`'s and `CDriveLine`'s small calls: the lanes, the drive line samples, the record getters and the
//! `E39` matrix helpers.

use super::drive_objects::{DriveObjects, Lane};
use super::drive_typed::{DriveView, Part};
use crate::math::le_or_unordered;
use crate::mem::Mem;
use crate::ntweak::DIRTY;
use crate::stage::store::StageStore;

/// The lanes `E39_ClearLanes` clears, from its `this`.
const CLEARED_LANES: [u32; 2] = [0x10, 0x44];

/// `E39_ClearLanes` (0x502c00, thiscall, no arguments) on the image: the lanes at `this+0x10` and `this+0x44` are set
/// dirty and zeroed (the original's `SetDirty` on each, then a float zero stored into its value).
pub fn clear_lanes(mem: &mut Mem, this: u32) {
    for at in CLEARED_LANES {
        Lane { dirty: 1, value: 0.0 }.store(mem, this + at);
    }
}

/// `E39_ClearLanes` on a drive's scratch member (`+0x10`): its lanes are the throttle and the clutch slip.
pub fn clear_drive_lanes(store: &mut DriveView) {
    let mut lanes = store.lanes();
    lanes.throttle_in = Lane { dirty: 1, value: 0.0 };
    lanes.clutch_slip = Lane { dirty: 1, value: 0.0 };
    store.store_lanes(&lanes);
}

/// `E12_SampleX` (0x475ea0, stdcall `(x)`, st0) on the drive line at the global `DRIVE_LINE`: the distance at the
/// position `x`, from the count and each entry's arc length. None where the original asserts (see `drive_line::interpolate_distance`).
pub fn distance_at<S: StageStore + ?Sized>(line: &S, x: f32) -> Option<f32> {
    let this = line.drive_line();
    crate::engine_driveline::drive_line::interpolate_distance(line.line_count(this), |k| line.line_distance(this, k), x)
}

/// `CDrive::M6DB0` (0x506db0): wheel `a`'s previous force, the float at `+0x64` of block `a` (0xc8 bytes) of the state at
/// `this+8` (`WheelBlock::prev_force`'s value), for any `a`.
pub fn wheel_prev_force(store: &DriveView, a: u32) -> f32 {
    f32::from_bits(store.word(Part::State, a.wrapping_mul(0xc8).wrapping_add(0x64)))
}

/// `CDrive::M6DD0` (0x506dd0): wheel `a`'s slip, the float at `+0x54` of block `a` (0xc8 bytes) of the state at `this+8`
/// (`WheelBlock::slip`'s value), for any `a`.
pub fn wheel_slip(store: &DriveView, a: u32) -> f32 {
    f32::from_bits(store.word(Part::State, a.wrapping_mul(0xc8).wrapping_add(0x54)))
}

/// `CDrive::SetTwo` (0x5043c0): wheel `a`'s offset and bias (`DriveOwn::wheel_offset`, `wheel_bias`): sets the `+0xc`
/// of the two sub-objects at `this + a * 0x10 + 0xe8` (to `x`) and `this + a * 0x10 + 0x128` (to `y`), each dirtied
/// first, for any `a`. Returns the eax the original leaves (`a * 0x10`).
pub fn set_wheel_offset_and_bias(store: &mut DriveView, a: u32, x: f32, y: f32) -> u32 {
    let base = a.wrapping_mul(0x10);
    for (at, v) in [(base.wrapping_add(0xe8), x), (base.wrapping_add(0x128), y)] {
        store.set_word(Part::Drive, at.wrapping_add(DIRTY), 1);
        store.set_word(Part::Drive, at.wrapping_add(0xc), v.to_bits());
    }
    base
}

/// `CDrive::Test4840` (0x504840): 1 when the drive's gate holds, else 0 (name ours). It counts the gear scales from the second
/// (the words at worker `+0x48`, indices 2 up to the gear count at def `+0x654`) above 0.2 (0x72f428). With a count,
/// the worker's enable word (`+0x78`) must be set, and then either the car's engine is on (`SimE980` of `car` (the
/// car at the state's `+0x580`, passed by the caller), plus `+0x690`) or 0.5 (0x795e18) is not above the speed term (`+0x8c`) and the ready word (`+0x7c`)
/// is set. Last, 0.2 must not be above the torque gain (`+0x84`), a NaN gain counting as not above. `engine_on` is
/// `SimE980` on the engine at its address (the caller's store of the engine).
pub fn drive_gate(
    damage: &std::cell::RefCell<super::DamageOptions>,
    drive: &super::DriveDefinition,
    objects: DriveObjects,
    car: u32,
    engine_on: impl FnOnce(u32) -> bool,
) -> u32 {
    let worker = objects.damage;
    let word = |off: u32| {
        damage.borrow().word(worker + off).unwrap_or_else(|| panic!("the drive damage block holds no word +{off:#x}"))
    };
    let float = |off: u32| f32::from_bits(word(off));
    let count = drive.accessors.gear_count;
    let above = (2..count).filter(|&i| float(0x48 + 4 * i) > 0.2).count();
    if above == 0 || word(0x78) == 0 {
        return 0;
    }
    let engine = car + 0x690;
    let engine_on = engine_on(engine);
    if !engine_on && (0.5 > float(0x8c) || word(0x7c) == 0) {
        return 0;
    }
    u32::from(le_or_unordered(0.2, float(0x84)))
}
