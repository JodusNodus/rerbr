//! The gearbox record a live stepping process writes after each frame (`rbr-standalone --live`; the viewer's H-shifter
//! rev-matches from it). Ours. Little-endian:
//!
//! ```text
//! u32 tag          'GBX1'
//! u32 length       44
//! f32 drive_speed  the engine speed per unit of gear ratio the wheels give (rad/s): the drive state's +0x384 times
//!                  the definition's +0xa54, the term `CDrive::M5A10` (0x505a10) compares the engine speed over the
//!                  gear's ratio with
//! u32 count        the gear count (`NumberOfGears`, the definition's +0x654), reverse and neutral included
//! f32 ratios[9]    each gear's ratio (the definition's gear bands, +0x694 + 0x50 * gear): 0 reverse, 1 neutral,
//!                  2 first gear, ...
//! ```
//!
//! So the engine speed in gear `g` with the clutch engaged is about `ratios[g] * drive_speed`.

use crate::live::{put, put_floats, Fields, Record};

/// The ratios the record holds.
pub const GEARS: usize = 9;

/// One gearbox record.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Gearbox {
    pub drive_speed: f32,
    pub count: u32,
    pub ratios: [f32; GEARS],
}

impl Gearbox {
    /// The engine speed gear `gear` would give with the clutch engaged, rad/s; `None` for a gear the car does not have.
    pub fn engine_speed(&self, gear: u8) -> Option<f32> {
        let ratio = *self.ratios.get(usize::from(gear)).filter(|_| u32::from(gear) < self.count)?;
        Some((ratio * self.drive_speed).abs())
    }
}

impl Record for Gearbox {
    const TAG: [u8; 4] = *b"GBX1";

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.drive_speed.to_bits(), self.count]);
        put_floats(out, self.ratios);
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        Some(Gearbox { drive_speed: payload.f32()?, count: payload.u32()?, ratios: payload.f32s()? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn a_record_round_trips() {
        let record = Gearbox { drive_speed: 42.5, count: 7, ratios: [-3.5, 0.0, 3.2, 2.1, 1.5, 1.2, 1.0, 0.0, 0.0] };
        assert_eq!(round_trip(&record).len(), 44);
        assert_eq!(record.engine_speed(0), Some(148.75));
        assert_eq!(record.engine_speed(3), Some(2.1 * 42.5));
        assert_eq!(record.engine_speed(7), None);
    }
}
