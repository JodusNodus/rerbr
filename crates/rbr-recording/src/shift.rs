//! The shift-point record a live stepping process writes after each frame (`rbr-standalone --live`; the viewer's
//! working dials light their shift lights from it, `rbr_render::dials`). Ours. Little-endian:
//!
//! ```text
//! u32 tag        'SHF1'
//! u32 length     84
//! f32 up[10]     each gear's upshift point, rpm (the VCU definition's `Gear<N>Upshift`, `*(car+0x850)` +0x18 +
//!                0x20 * gear; 0: none): 0 reverse, 1 neutral, 2 first gear, ...
//! f32 down[10]   each gear's downshift point, rpm (`Gear<N>Downshift`, +0x28 + 0x20 * gear)
//! f32 limit      the rev limit, rpm (`RPMLimit`, +0x188)
//! ```

use crate::live::{put_floats, Fields, Record};

/// The gears the record holds.
pub const GEARS: usize = 10;

/// One shift-point record.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ShiftPoints {
    pub up: [f32; GEARS],
    pub down: [f32; GEARS],
    pub limit: f32,
}

impl Record for ShiftPoints {
    const TAG: [u8; 4] = *b"SHF1";

    fn write(&self, out: &mut Vec<u8>) {
        put_floats(out, self.up.into_iter().chain(self.down).chain([self.limit]));
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        Some(ShiftPoints { up: payload.f32s()?, down: payload.f32s()?, limit: payload.f32()? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn a_record_round_trips() {
        let mut record = ShiftPoints { limit: 7500.0, ..ShiftPoints::default() };
        record.up[2] = 6000.0;
        record.down[3] = 3640.0;
        assert_eq!(round_trip(&record).len(), 84);
    }
}
