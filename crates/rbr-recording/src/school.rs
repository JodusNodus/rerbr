//! The rally-school record `rbr-standalone --live` writes after MNU1, only for a school drive (flow mode 7): where
//! the lesson stands for the viewer's brief, toast and verdict panels (`rbr_render::hud::school`), and the frame's
//! speech for the school voice (`rbr_sound::voice::Speech::School`). A reader without the record (an older process)
//! shows no school panels. Little-endian body:
//!
//! ```text
//! u32 lesson    the lesson's index (0..16)
//! u32 state     0 the brief (the countdown, waiting for the confirm), 1 driving, 2 ended
//! u32 verdict   0 failed, 1..3 passed with grade n/4, 4 perfect; 0xffffffff before the end
//! f32 time      the end's race time, s (0 before the end)
//! f32 perfect   the lesson's perfect time, s (0 untimed)
//! f32 pass      the lesson's pass time, s (0 untimed)
//! u32 incident  the incident code of this answer (0 none, else the last `Incident` code of the answer's events)
//! u32 stop      1 when the flow moved since the last answer (brief -> driving -> ended, or a restart): the viewer
//!               stops the playing word and flushes the queue (`E25School::OnSignal` 0x4b8200 with `{0,0,0,raw 0}`)
//! u32 count     the ids that follow
//! u32[count]    the ids `Trigger` queued this answer, in order (each at priority 1, after a flush of the pending
//!               queue: `E25School::M80c0x` 0x4b80c0 over the pair's digit string)
//! u32 rcount    the reasons that follow (none before a failed end: `rbr_school::explain::failure_reasons`)
//! per reason: u32 lesson (0: a built-in key, 1: the lesson's own) + u32 len + [len]u8 key (UTF-8)
//! ```
//!
//! The first 28 bytes are the old body: a reader of it still works, and the new reader accepts it and the
//! speech-only body (with no reasons) too.

use crate::live::{put, put_floats, Fields, Record};

/// No verdict yet: the drive has not ended.
pub const NO_VERDICT: u32 = 0xffff_ffff;
/// The brief: the countdown waits for the confirm.
pub const STATE_BRIEF: u32 = 0;
/// The lesson is driven.
pub const STATE_DRIVING: u32 = 1;
/// The drive ended.
pub const STATE_ENDED: u32 = 2;

/// One failure reason: a locale key for the verdict panel (`rbr_school::explain::Reason`), resolved through
/// the English string table at the viewer's end (unknown keys are skipped there).
#[derive(Debug, Clone, PartialEq)]
pub struct Reason {
    /// The key is the lesson's own (from its `.dls` string block), else a built-in.
    pub lesson: bool,
    /// The locale key.
    pub key: String,
}

/// One rally-school record.
#[derive(Debug, Clone, PartialEq)]
pub struct School {
    pub lesson: u32,
    pub state: u32,
    pub verdict: u32,
    pub time: f32,
    pub perfect: f32,
    pub pass: f32,
    pub incident: u32,
    /// The flow moved since the last answer: the viewer stops the speech and flushes its queue.
    pub stop: bool,
    /// The ids `Trigger` queued this answer, in order.
    pub speech: Vec<u32>,
    /// The failed end's reasons, in the original's order (empty before a failed end).
    pub reasons: Vec<Reason>,
}

impl Default for School {
    /// The first lesson's brief, before the drive.
    fn default() -> School {
        School {
            lesson: 0,
            state: STATE_BRIEF,
            verdict: NO_VERDICT,
            time: 0.0,
            perfect: 0.0,
            pass: 0.0,
            incident: 0,
            stop: false,
            speech: Vec::new(),
            reasons: Vec::new(),
        }
    }
}

impl Record for School {
    const TAG: [u8; 4] = *b"SCH1";

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.lesson, self.state, self.verdict]);
        put_floats(out, [self.time, self.perfect, self.pass]);
        put(out, [self.incident, u32::from(self.stop), self.speech.len() as u32]);
        put(out, self.speech.iter().copied());
        put(out, [self.reasons.len() as u32]);
        for reason in &self.reasons {
            put(out, [u32::from(reason.lesson), reason.key.len() as u32]);
            out.extend_from_slice(reason.key.as_bytes());
        }
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        let mut school = School {
            lesson: payload.u32()?,
            state: payload.u32()?,
            verdict: payload.u32()?,
            time: payload.f32()?,
            perfect: payload.f32()?,
            pass: payload.f32()?,
            incident: payload.u32()?,
            ..School::default()
        };
        if !payload.is_empty() {
            school.stop = payload.u32()? != 0;
            school.speech = payload.list(Fields::u32)?;
        }
        if !payload.is_empty() {
            school.reasons = payload.list(|reason| {
                let lesson = reason.u32()? != 0;
                let length = reason.u32()? as usize;
                Some(Reason { lesson, key: std::str::from_utf8(reason.bytes(length)?).ok()?.to_owned() })
            })?;
        }
        Some(school)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{from_payload, tests::round_trip};

    #[test]
    fn the_record_round_trips() {
        let school = School {
            lesson: 2,
            state: STATE_ENDED,
            verdict: 3,
            time: 9.4,
            perfect: 9.0,
            pass: 10.0,
            incident: 4,
            stop: true,
            speech: vec![294, 295],
            reasons: Vec::new(),
        };
        assert_eq!(round_trip(&school).len(), 28 + 8 + 8 + 4);
        assert_eq!(School::default().verdict, NO_VERDICT);
        round_trip(&School::default());
    }

    #[test]
    fn the_reasons_round_trip() {
        let school = School {
            state: STATE_ENDED,
            verdict: 0,
            speech: vec![294],
            reasons: vec![
                Reason { lesson: true, key: "RS_NOBRAKES_F".into() },
                Reason { lesson: false, key: "TIMEFAIL".into() },
            ],
            ..School::default()
        };
        round_trip(&school);
    }

    #[test]
    fn the_older_bodies_read() {
        let school = School { lesson: 2, state: STATE_DRIVING, pass: 10.0, incident: 4, ..School::default() };
        let spoken = School { stop: true, speech: vec![294, 295], ..school.clone() };
        let body = round_trip(&spoken);
        assert_eq!(from_payload(&body[..28]), Ok(school), "the body without the speech");
        assert_eq!(from_payload(&body[..body.len() - 4]), Ok(spoken), "the body without the reasons");
        assert!(from_payload::<School>(&body[..32]).is_err(), "a cut count is no body");
    }
}
