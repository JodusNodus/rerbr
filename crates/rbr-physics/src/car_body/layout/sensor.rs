//! The sensor block `CCar::Sample9800` reads for the dash (`CSigCarSensorData`): the car's +0x620 points at it.

use crate::mem::Mem;

/// The block's brake count (+0x80) and battery scale (+0x8c; the battery sensor is the scale times 12).
pub fn sensor_brakes_and_battery(mem: &Mem, car: u32) -> (u32, f32) {
    let block = mem.u32(car + 0x620);
    (mem.u32(block + 0x80), mem.f32(block + 0x8c))
}
