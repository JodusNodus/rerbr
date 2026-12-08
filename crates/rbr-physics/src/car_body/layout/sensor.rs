//! The dash's sensor block (`CSigCarSensorData`, car +0x620): the brake count and
//! battery words the HUD record carries, in the image's units.

use crate::mem::Mem;

/// The car's sensor block member (+0x620).
pub fn sensor_block_at(car: u32) -> u32 {
    car + 0x620
}

/// The brake count word (+0x80): the E39 block's +0x80 as the count it is made from.
pub const BRAKES_AT: u32 = 0x80;
/// The battery word (+0x8c).
pub const BATTERY_AT: u32 = 0x8c;

/// The brake count, as the image holds it.
pub fn sensor_brakes(mem: &Mem, block: u32) -> u32 {
    mem.u32(block + BRAKES_AT)
}

/// The battery voltage, V, as the image holds it.
pub fn sensor_battery(mem: &Mem, block: u32) -> f32 {
    mem.f32(block + BATTERY_AT)
}
