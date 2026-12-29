//! The course record (`CRS1`) a live stepping process writes with each frame (`rbr_recording::live`): where the car is on
//! the stage's driveline and what lies ahead of it, for the HUD (`rbr_render::hud`). Payload, little-endian:
//!
//! ```text
//! f32 distance    the car's driveline distance, m (E12_SampleX of CCar +0x17c, the HUD's +0x20; NaN: off the driveline)
//! f32 start       the start key's distance, m (NaN: none)
//! f32 finish      the finish key's distance, m (NaN: none)
//! f32 clock       the start clock's time of day, s after midnight (`rbr_gameplay::weather::start_clock`; NaN: none)
//! u32 flags       bit 0: the car goes the wrong way (the HUD's M579590 test, `rbr_gameplay::driveline::wrong_way`); bits
//!                 8-15: the rally false starts for the warning banner (HUD +0x148,
//!                 `AssistSettings::false_start_warning`; 0 none)
//! u32 splits      the split keys' count, then their distances (f32 each)
//! u32 callouts    the PCN1 record's callout count, then each callout's key distance (f32), in PCN1's order
//! u32 stack       the pace stack's key count (`rbr_gameplay::markers::pace_stack`), then for each: u32 tag,
//!                 u32 word1, f32 distance, f32 x, y, z (the key's driveline point, physics frame; NaN: none)
//! ```
//!
//! Ours: the game's HUD reads the signals, not a record.

use crate::live::{flags, put, put_floats, Fields, Record};
use crate::splits::{option, value};

const WRONG_WAY: u32 = 1;
const FALSE_STARTS_SHIFT: u32 = 8;

/// One course record.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Course {
    pub distance: Option<f32>,
    pub start: Option<f32>,
    pub finish: Option<f32>,
    /// The start clock's time of day, s after midnight.
    pub clock: Option<f32>,
    /// The car goes the wrong way (the HUD's test, before its 2 s wait).
    pub wrong_way: bool,
    /// The rally false starts the warning banner names (0 none).
    pub false_starts: u8,
    pub splits: Vec<f32>,
    /// The key distance of each of the step's pace-note callouts, in PCN1's order.
    pub callouts: Vec<f32>,
    /// The pace stack's keys: the symbol key behind the car, when there is one, then the next ones.
    pub stack: Vec<StackKey>,
}

/// A key of the pace stack.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StackKey {
    pub tag: u32,
    pub word1: u32,
    pub distance: f32,
    /// The key's point on the driveline, physics frame (z up).
    pub position: Option<[f32; 3]>,
}

impl Record for Course {
    const TAG: [u8; 4] = *b"CRS1";

    fn write(&self, out: &mut Vec<u8>) {
        put_floats(out, [self.distance, self.start, self.finish, self.clock].map(value));
        put(out, [flags([(self.wrong_way, WRONG_WAY)]) | u32::from(self.false_starts) << FALSE_STARTS_SHIFT]);
        for list in [&self.splits, &self.callouts] {
            put(out, [list.len() as u32]);
            put_floats(out, list.iter().copied());
        }
        put(out, [self.stack.len() as u32]);
        for key in &self.stack {
            put(out, [key.tag, key.word1, key.distance.to_bits()]);
            put_floats(out, key.position.unwrap_or([f32::NAN; 3]));
        }
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        let [distance, start, finish, clock] = payload.f32s()?.map(option);
        let flags = payload.u32()?;
        Some(Course {
            distance,
            start,
            finish,
            clock,
            wrong_way: flags & WRONG_WAY != 0,
            false_starts: (flags >> FALSE_STARTS_SHIFT) as u8,
            splits: payload.list(Fields::f32)?,
            callouts: payload.list(Fields::f32)?,
            stack: payload.list(|key| {
                let ([tag, word1], distance, at) = (key.u32s()?, key.f32()?, key.f32s::<3>()?);
                Some(StackKey { tag, word1, distance, position: (!at[0].is_nan()).then_some(at) })
            })?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn a_record_round_trips() {
        let key = StackKey { tag: 3, word1: 0, distance: 1400.0, position: Some([1.0, 2.0, 3.0]) };
        round_trip(&Course {
            distance: Some(1234.5),
            start: Some(20.0),
            finish: None,
            clock: Some(29_700.0),
            wrong_way: true,
            false_starts: 2,
            splits: vec![3000.0, 6000.0],
            callouts: vec![1300.0],
            stack: vec![key, StackKey { position: None, ..key }],
        });
        round_trip(&Course::default());
    }
}
