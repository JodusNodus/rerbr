//! The split record a live stepping process writes after each damage record, before the scenery (`rbr-standalone
//! --live`; the viewer shows the split comparison and the finish panel from it). Ours: the game's HUD reads the
//! signal, not a record. Little-endian:
//!
//! ```text
//! u32 tag          'SPL1'
//! u32 length       the payload's bytes: 24 + 8 * count, plus 72 with the standing
//! u32 flags        bit 0: the finish line was passed; bit 1: the race is over (its end page);
//!                  bit 2: it ended retired (DNF); bit 3: the standing follows the splits
//! u32 count        the split keys on the stage
//! f32 elapsed      the stage's clock since the start, s (the time card's, no penalties)
//! f32 race_time    the race clock, s, penalties included (the stage time once finished)
//! f32 penalties    the penalties the race clock took, s
//! f32 reference    the finish time from times.ini, s (NaN: none)
//! count times:
//!   f32 time       the split's time, s from the start (NaN: not passed)
//!   f32 reference  the split's reference time from times.ini, s (NaN: none)
//! with bit 3, the standing (the stage record and the personal best, `rbr_gameplay::record`):
//!   u32 verdict    0 nothing, 1 the personal best was beaten, 2 the stage record was
//!   u32 flags      bit 0: the stage has a personal best
//!   the stage record: u32 car, f32 split 1, f32 split 2, f32 finish time, 32 bytes holder (NUL-terminated)
//!   the personal best: u32 car, f32 split 1, f32 split 2, f32 finish time (zeros without one)
//! ```

use std::io;

use crate::invalid;
use crate::live::{self, flags, put, put_floats, Fields, Record};

/// The tag.
pub const SPL1: [u8; 4] = *b"SPL1";
/// The bytes of a stage record's holder.
const HOLDER_BYTES: usize = 32;
/// Most split keys a stage has (the time card holds 16).
pub const MAX_SPLITS: usize = 16;
/// The flag bits: a finished stage, a race that is over, and one that ended retired.
const FINISHED: u32 = 1;
const OVER: u32 = 2;
const RETIRED: u32 = 4;
const STANDING: u32 = 8;

/// One split: its time once the car passed it, and its reference time.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Split {
    pub time: Option<f32>,
    pub reference: Option<f32>,
}

/// A stage record or a personal best: the car, the splits and the finish time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mark {
    pub car: u32,
    pub splits: [f32; 2],
    pub time: f32,
    /// The record's holder; empty for a personal best.
    pub holder: String,
}

/// Which message the result shows (`rbr_gameplay::record::Verdict`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Verdict {
    #[default]
    None,
    PersonalBest,
    StageRecord,
}

/// The stage record and the personal best the race is compared with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Standing {
    pub record: Mark,
    pub personal: Option<Mark>,
    pub verdict: Verdict,
}

/// One split record.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Splits {
    pub finished: bool,
    /// The race is over: the game shows its end page and steps the car no more.
    pub over: bool,
    /// The race ended retired.
    pub retired: bool,
    pub elapsed: f32,
    pub race_time: f32,
    pub penalties: f32,
    pub reference_finish: Option<f32>,
    pub splits: Vec<Split>,
    /// The stage record and the personal best, when the stepping process has the saves.
    pub standing: Option<Standing>,
}

/// The NaN a missing value is written as.
pub(crate) fn value(x: Option<f32>) -> f32 {
    x.unwrap_or(f32::NAN)
}

/// The value a NaN stands for, `None`.
pub(crate) fn option(x: f32) -> Option<f32> {
    (!x.is_nan()).then_some(x)
}

/// A mark's words, without its holder.
fn put_mark(out: &mut Vec<u8>, mark: &Mark) {
    put(out, [mark.car]);
    put_floats(out, [mark.splits[0], mark.splits[1], mark.time]);
}

fn read_mark(payload: &mut Fields) -> Option<Mark> {
    Some(Mark { car: payload.u32()?, splits: payload.f32s()?, time: payload.f32()?, holder: String::new() })
}

impl Record for Splits {
    const TAG: [u8; 4] = SPL1;

    /// Splits past [`MAX_SPLITS`] are not written.
    fn write(&self, out: &mut Vec<u8>) {
        let count = self.splits.len().min(MAX_SPLITS);
        let flags = flags([
            (self.finished, FINISHED),
            (self.over, OVER),
            (self.retired, RETIRED),
            (self.standing.is_some(), STANDING),
        ]);
        put(out, [flags, count as u32]);
        put_floats(out, [self.elapsed, self.race_time, self.penalties, value(self.reference_finish)]);
        for split in &self.splits[..count] {
            put_floats(out, [value(split.time), value(split.reference)]);
        }
        if let Some(standing) = &self.standing {
            put(out, [standing.verdict as u32, u32::from(standing.personal.is_some())]);
            put_mark(out, &standing.record);
            let mut holder = [0; HOLDER_BYTES];
            let length = standing.record.holder.len().min(HOLDER_BYTES - 1);
            holder[..length].copy_from_slice(&standing.record.holder.as_bytes()[..length]);
            out.extend_from_slice(&holder);
            put_mark(out, &standing.personal.clone().unwrap_or_default());
        }
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        let [flags, count] = payload.u32s()?;
        if count as usize > MAX_SPLITS {
            return None;
        }
        Some(Splits {
            finished: flags & FINISHED != 0,
            over: flags & OVER != 0,
            retired: flags & RETIRED != 0,
            elapsed: payload.f32()?,
            race_time: payload.f32()?,
            penalties: payload.f32()?,
            reference_finish: option(payload.f32()?),
            splits: (0..count)
                .map(|_| Some(Split { time: option(payload.f32()?), reference: option(payload.f32()?) }))
                .collect::<Option<_>>()?,
            standing: if flags & STANDING != 0 { Some(read_standing(payload)?) } else { None },
        })
    }
}

fn read_standing(payload: &mut Fields) -> Option<Standing> {
    let [verdict, flags] = payload.u32s()?;
    let mut record = read_mark(payload)?;
    let holder = payload.bytes(HOLDER_BYTES)?.split(|&b| b == 0).next().unwrap_or_default();
    record.holder = String::from_utf8_lossy(holder).into_owned();
    let personal = read_mark(payload)?;
    Some(Standing {
        verdict: match verdict {
            1 => Verdict::PersonalBest,
            2 => Verdict::StageRecord,
            _ => Verdict::None,
        },
        record,
        personal: (flags & 1 != 0).then_some(personal),
    })
}

/// The record as the `.rrp.splits` file beside a replay holds it (`crate::replay`).
impl Splits {
    pub fn to_bytes(&self) -> Vec<u8> {
        live::record(self)
    }

    pub fn from_payload(payload: &[u8]) -> io::Result<Splits> {
        live::from_payload(payload).map_err(invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn a_record_round_trips_with_missing_values() {
        let record = Splits {
            finished: false,
            over: false,
            retired: false,
            elapsed: 61.5,
            race_time: 70.25,
            penalties: 10.0,
            reference_finish: Some(185.0),
            splits: vec![
                Split { time: Some(57.25), reference: Some(57.0) },
                Split { time: None, reference: None },
                Split { time: Some(120.0), reference: None },
            ],
            standing: None,
        };
        assert_eq!(round_trip(&record).len(), 24 + 3 * 8);
    }

    #[test]
    fn a_finished_record_without_splits_is_read() {
        round_trip(&Splits { finished: true, over: true, race_time: 5.0, ..Splits::default() });
        round_trip(&Splits { over: true, retired: true, ..Splits::default() });
    }

    #[test]
    fn the_standing_round_trips_and_a_missing_personal_best_stays_missing() {
        let mark = |car, time| Mark { car, splits: [time / 3.0, time / 2.0], time, holder: String::new() };
        let mut record = Splits {
            splits: vec![Split { time: Some(10.0), reference: None }],
            standing: Some(Standing {
                record: Mark { holder: "Richard Burns".into(), ..mark(2, 185.0) },
                personal: Some(mark(6, 190.5)),
                verdict: Verdict::PersonalBest,
            }),
            ..Splits::default()
        };
        assert_eq!(round_trip(&record).len(), 24 + 8 + 72);
        record.standing.as_mut().unwrap().personal = None;
        record.standing.as_mut().unwrap().verdict = Verdict::StageRecord;
        round_trip(&record);
    }

    #[test]
    fn a_bad_length_is_an_error() {
        assert!(Splits::from_payload(&[0; 7]).is_err());
    }
}
