//! The sensor block `CCar::Sample9800` reads for the dash (`CSigCarSensorData`): the car's +0x620 (the drive's
//! `+0x170`) points at it, the drive's damage block (`DamageOptions::drive_base`, the image keeps no copy).

/// The brake count (+0x80) and battery scale (+0x8c; the battery sensor is the scale times 12) of the sensor block at
/// `block`. `word` reads the block's words: the held damage options' where they hold the block (retired from the
/// image).
pub fn sensor_brakes_and_battery(block: u32, word: impl Fn(u32) -> u32) -> (u32, f32) {
    (word(block + 0x80), f32::from_bits(word(block + 0x8c)))
}
