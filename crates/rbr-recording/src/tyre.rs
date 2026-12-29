//! The tyre record (temperatures, wear and lost air) a live stepping process writes after each frame (`rbr-standalone --live`;
//! the viewer's HUD shows it, `rbr_render::hud::telemetry`). Ours. Little-endian:
//!
//! ```text
//! u32 tag         'TYR1'
//! u32 length      96
//! 4 wheels, 0 to 3, each:
//!   f32 surface   the mean of the tyre's eight sectors' surface temperatures, K (the tyre state's +0xd0 + 12 * k)
//!   f32 tread     the tread temperature under them, K (state +0x12c)
//!   f32 grip      the grip the tyre step last took from its temperatures (scratch +0x4bc: the tyre's `RubMyFct` at
//!                 the contact sector's surface, 0.6, and at the tread, 0.4, with the wet road's wear factor)
//!   f32 optimum   the temperature of the tyre's highest `RubMyFct` entry, K (its definition's +0x184 and +0x1a4)
//!   f32 wear      the mean of the eight sectors' wear, 0 new to 1 (the scratch's +0x414 table)
//!   f32 lost      the share of its air a cut has let out, 0 whole to 1 flat (the physical car's; NGP cuts no tyre)
//! ```
//!
//! A wheel not yet built is six zeros.

use crate::live::{put_floats, Fields, Record};
use crate::WHEELS;

/// One tyre's temperatures, wear and lost air.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tyre {
    pub surface: f32,
    pub tread: f32,
    pub grip: f32,
    pub optimum: f32,
    pub wear: f32,
    pub lost: f32,
}

impl Record for [Tyre; WHEELS] {
    const TAG: [u8; 4] = *b"TYR1";

    fn write(&self, out: &mut Vec<u8>) {
        put_floats(out, self.iter().flat_map(|t| [t.surface, t.tread, t.grip, t.optimum, t.wear, t.lost]));
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        let mut tyres = [Tyre::default(); WHEELS];
        for tyre in &mut tyres {
            let [surface, tread, grip, optimum, wear, lost] = payload.f32s()?;
            *tyre = Tyre { surface, tread, grip, optimum, wear, lost };
        }
        Some(tyres)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn a_record_round_trips() {
        let mut tyres = [Tyre::default(); WHEELS];
        tyres[1] = Tyre { surface: 351.5, tread: 338.0, grip: 0.97, optimum: 348.15, wear: 0.02, lost: 0.4 };
        assert_eq!(round_trip(&tyres).len(), 96);
    }
}
