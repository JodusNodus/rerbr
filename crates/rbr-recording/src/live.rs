//! What a live stepping process (`rbr-standalone --live`) sends ([`Sent`]): an [`Answer`] for every picture, and
//! between them the step records (`crate::realtime::Step`). An answer is an FRM1 frame ([`crate::Frame`]), a HUD record
//! ([`Hud`]), a DMG1 record ([`Damage`]), the tagged records and the SCN1 scenery poses.
//!
//! A tagged record ([`Record`]) is a 4-byte tag, a u32 little-endian payload length and the payload. SCN1 is always
//! present and last, so it ends the list: a reader takes the tags it knows, skips the others by their length and stops
//! at SCN1, without waiting for the next frame. A process of another version may lack a record or send a shorter one.

use std::io::{self, ErrorKind, Read};

use crate::damage::Damage;
use crate::hud::Hud;
use crate::input::Payload;
use crate::pose::InteractivePose;
use crate::realtime::{Step, STEP_BYTES, STP1};
use crate::{invalid, parse_frame, word, Frame, CONTROL_BYTES, HEADER_BYTES, MAGIC, WHEELS, WHEEL_BYTES};

/// The tag that ends the tagged records: the scenery poses (a count, then 32 bytes per pose, not a length).
pub const SCN1: [u8; 4] = *b"SCN1";
/// Payload bytes a record may have, at most (a guard against a bad stream).
pub const MAX_PAYLOAD: usize = 1 << 24;
/// Scenery poses an answer may have, at most (likewise).
const MAX_POSES: usize = 100_000;

/// A tagged record: its tag and its payload.
pub trait Record: Sized {
    const TAG: [u8; 4];
    /// Appends the payload to `out`.
    fn write(&self, out: &mut Vec<u8>);
    /// The record from its payload, which it takes whole; `None` when it is not one.
    fn read(payload: &mut Fields) -> Option<Self>;
}

/// The record as it is sent: tag, length, payload.
pub fn record<R: Record>(record: &R) -> Vec<u8> {
    let mut records = Records::default();
    records.push(record);
    records.to_bytes()
}

/// The record in `payload` (the bytes after its tag and length).
pub fn from_payload<R: Record>(payload: &[u8]) -> Result<R, String> {
    let mut fields = Fields(payload);
    R::read(&mut fields)
        .filter(|_| fields.is_empty())
        .ok_or_else(|| format!("a bad {} record of {} bytes", String::from_utf8_lossy(&R::TAG), payload.len()))
}

/// Appends one record to `out`.
pub fn write_record(out: &mut Vec<u8>, tag: [u8; 4], payload: &[u8]) {
    out.extend_from_slice(&tag);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
}

/// The tagged records of an answer, each its tag and payload, in the order they are sent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Records(Vec<([u8; 4], Vec<u8>)>);

impl Records {
    pub fn push<R: Record>(&mut self, record: &R) {
        let mut payload = Vec::new();
        record.write(&mut payload);
        self.0.push((R::TAG, payload));
    }

    /// The record of `R`'s tag, `None` without one.
    pub fn get<R: Record>(&self) -> Result<Option<R>, String> {
        self.0.iter().find(|(tag, _)| *tag == R::TAG).map(|(_, payload)| from_payload(payload)).transpose()
    }

    /// The records as they are sent.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (tag, payload) in &self.0 {
            write_record(&mut out, *tag, payload);
        }
        out
    }

    /// Reads records up to the SCN1 tag, which is read too; its body is the caller's.
    pub fn read(reader: &mut impl Read) -> io::Result<Records> {
        let mut records = Vec::new();
        loop {
            let mut tag = [0; 4];
            reader.read_exact(&mut tag)?;
            if tag == SCN1 {
                return Ok(Records(records));
            }
            let mut len = [0; 4];
            reader.read_exact(&mut len)?;
            let len = u32::from_le_bytes(len) as usize;
            if len > MAX_PAYLOAD {
                return Err(invalid(format!("a {len}-byte live record")));
            }
            let mut payload = vec![0; len];
            reader.read_exact(&mut payload)?;
            records.push((tag, payload));
        }
    }
}

/// One answer: the car after its steps with what they emitted.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The FRM1 frame's bytes ([`Answer::frame`]).
    pub frame: Vec<u8>,
    pub hud: Hud,
    pub damage: Damage,
    pub records: Records,
    /// SCN1: the awake scenery's poses.
    pub poses: Vec<InteractivePose>,
}

impl Answer {
    pub fn frame(&self) -> Frame<'_> {
        parse_frame(&self.frame, 0).expect("an answer's frame is whole")
    }

    /// The payload periods the answer stands for, from the payload it echoes (1 for one that does not read).
    pub fn periods(&self) -> u32 {
        Payload::read(&self.frame().control).map_or(1, |payload| payload.periods())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out =
            [&self.frame[..], &self.hud.to_bytes(), &self.damage.to_bytes(), &self.records.to_bytes()].concat();
        out.extend_from_slice(&SCN1);
        put(&mut out, [self.poses.len() as u32]);
        for pose in &self.poses {
            put_pose(&mut out, pose.handle, pose.position, pose.orientation);
        }
        out
    }

    /// The next answer, past the step records before it; `None` at the end of the stream.
    pub fn read(reader: &mut impl Read) -> Result<Option<Answer>, String> {
        loop {
            match Sent::read(reader)? {
                Some(Sent::Step(_)) => {}
                Some(Sent::Answer(answer)) => return Ok(Some(*answer)),
                None => return Ok(None),
            }
        }
    }

    /// The answer whose frame begins with `magic`.
    fn read_after(magic: [u8; 4], reader: &mut impl Read) -> Result<Answer, String> {
        fn bytes<const N: usize>(reader: &mut impl Read) -> io::Result<[u8; N]> {
            let mut bytes = [0; N];
            reader.read_exact(&mut bytes).map(|()| bytes)
        }
        if u32::from_le_bytes(magic) != MAGIC {
            return Err(format!("the live process sent {:#010x}, not a frame", u32::from_le_bytes(magic)));
        }
        let what = |what: &'static str| move |e: io::Error| format!("the live process's {what}: {e}");
        let head: [u8; HEADER_BYTES - 4] = bytes(reader).map_err(what("frame"))?;
        let mut frame = [&magic[..], &head].concat();
        frame.resize(HEADER_BYTES + CONTROL_BYTES + word(&frame, 4) as usize + WHEELS * WHEEL_BYTES, 0);
        reader.read_exact(&mut frame[HEADER_BYTES..]).map_err(what("frame"))?;
        let hud = Hud::read(reader).map_err(what("HUD record"))?;
        let damage = Damage::read(reader).map_err(what("damage record"))?;
        let records = Records::read(reader).map_err(what("records"))?;
        let count = u32::from_le_bytes(bytes(reader).map_err(what("scenery count"))?) as usize;
        if count > MAX_POSES {
            return Err(format!("the live process sent {count} scenery poses"));
        }
        let mut poses = vec![0; POSE_BYTES * count];
        reader.read_exact(&mut poses).map_err(what("scenery poses"))?;
        let poses = Fields(&poses)
            .rest(|pose| {
                let (handle, position, orientation) = pose.pose()?;
                Some(InteractivePose { handle, position, orientation })
            })
            .expect("whole poses");
        Ok(Answer { frame, hud, damage, records, poses })
    }
}

/// What the process sends.
pub enum Sent {
    Answer(Box<Answer>),
    Step(Step),
}

impl Sent {
    /// Reads one answer or step record, `None` at the end of the stream.
    pub fn read(reader: &mut impl Read) -> Result<Option<Sent>, String> {
        let mut tag = [0; 4];
        match reader.read_exact(&mut tag) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e.to_string()),
        }
        if tag != STP1 {
            return Answer::read_after(tag, reader).map(|answer| Some(Sent::Answer(Box::new(answer))));
        }
        let mut body = [0; STEP_BYTES];
        reader.read_exact(&mut body).map_err(|e| format!("the live process's step record: {e}"))?;
        Ok(Some(Sent::Step(Step::from_body(&body))))
    }
}

/// CTL1: the car's control (`rbr_gameplay::control::CarControl`'s eight words, word 6 0 when unset) the frame's last
/// step took: the `CSigCarControl` payload the in-car driver turns the wheel by (LocoMotion `OnCarControl`), which the
/// frame's echoed input payload is not; zeros before the first step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control(pub [u8; CONTROL_BYTES]);

impl Record for Control {
    const TAG: [u8; 4] = *b"CTL1";

    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.0);
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        payload.array().map(Control)
    }
}

/// The little-endian fields of a payload, taken from its front in order; `None` past its end.
pub struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (bytes, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(bytes)
    }

    pub fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn f32(&mut self) -> Option<f32> {
        self.array().map(f32::from_le_bytes)
    }

    pub fn u32s<const N: usize>(&mut self) -> Option<[u32; N]> {
        let mut words = [0; N];
        for word in &mut words {
            *word = self.u32()?;
        }
        Some(words)
    }

    pub fn f32s<const N: usize>(&mut self) -> Option<[f32; N]> {
        self.u32s().map(|words| words.map(f32::from_bits))
    }

    /// A u32 count and as many entries.
    pub fn list<T>(&mut self, mut entry: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (0..self.u32()?).map(|_| entry(self)).collect()
    }

    /// Entries up to the payload's end.
    pub fn rest<T>(&mut self, mut entry: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        std::iter::from_fn(|| (!self.is_empty()).then(|| entry(self))).collect()
    }

    /// A body's pose ([`put_pose`]).
    pub(crate) fn pose(&mut self) -> Option<(u32, [f32; 3], [f32; 4])> {
        Some((self.u32()?, self.f32s()?, self.f32s()?))
    }
}

/// Appends a payload's words.
pub(crate) fn put(out: &mut Vec<u8>, words: impl IntoIterator<Item = u32>) {
    out.extend(words.into_iter().flat_map(u32::to_le_bytes));
}

pub(crate) fn put_floats(out: &mut Vec<u8>, floats: impl IntoIterator<Item = f32>) {
    put(out, floats.into_iter().map(f32::to_bits));
}

const POSE_BYTES: usize = 32;

/// Appends a body's pose: what it is, its position and its orientation, 32 bytes.
pub(crate) fn put_pose(out: &mut Vec<u8>, id: u32, position: [f32; 3], orientation: [f32; 4]) {
    put(out, [id]);
    put_floats(out, position.into_iter().chain(orientation));
}

/// The bits of the flags that are set.
pub(crate) fn flags<const N: usize>(flags: [(bool, u32); N]) -> u32 {
    flags.into_iter().filter(|(set, _)| *set).fold(0, |flags, (_, bit)| flags | bit)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::hud::RaceHud;
    use crate::splits::Splits;
    use std::fmt::Debug;

    /// Sends `record` and reads it back, and returns its payload; a byte less or more is no record.
    pub(crate) fn round_trip<R: Record + Debug + PartialEq>(record: &R) -> Vec<u8> {
        let bytes = [super::record(record), SCN1.to_vec()].concat();
        let payload = bytes[8..bytes.len() - 4].to_vec();
        assert_eq!(bytes[..4], R::TAG);
        assert_eq!(bytes[4..8], (payload.len() as u32).to_le_bytes());
        assert_eq!(Records::read(&mut &bytes[..]).unwrap().get::<R>().unwrap().as_ref(), Some(record));
        assert!(payload.is_empty() || from_payload::<R>(&payload[..payload.len() - 1]).is_err());
        assert!(from_payload::<R>(&[&payload[..], &[0]].concat()).is_err());
        payload
    }

    fn answer(records: Records) -> Answer {
        let mut frame = Vec::new();
        put(&mut frame, [MAGIC, 1, 3, 2, 8]);
        frame.resize(HEADER_BYTES + CONTROL_BYTES + 8 + WHEELS * WHEEL_BYTES, 7);
        let race = RaceHud { time: 16.5, countdown: -3.0, penalties: 10.0, running: true, jump_start: false };
        let pose = InteractivePose { handle: 40_001, position: [1.0, 2.0, 3.0], orientation: [0.0, 0.0, 0.0, 1.0] };
        Answer {
            frame,
            hud: Hud { gear: 2, engine_speed: 300.0, speed: 12.0, race: Some(race) },
            damage: Damage { zones: std::array::from_fn(|zone| zone as f32) },
            records,
            poses: vec![pose],
        }
    }

    #[test]
    fn answers_are_read_between_the_step_records() {
        let mut records = Records::default();
        records.push(&Splits { elapsed: 12.0, ..Splits::default() });
        records.0.push((*b"XYZ9", vec![9; 3]));
        records.push(&Control([5; CONTROL_BYTES]));
        let first = answer(records);
        // A process of another version: HUD1, no tagged record.
        let mut second = answer(Records::default());
        second.hud.race = None;
        let step = Step { step: 3, seq: 2, force: 0.25, control: [5; CONTROL_BYTES] };
        let stream = [&step.to_bytes()[..], &first.to_bytes(), &step.to_bytes(), &second.to_bytes()].concat();

        let mut reader = &stream[..];
        assert!(matches!(Sent::read(&mut reader), Ok(Some(Sent::Step(s))) if s == step));
        let read = Answer::read(&mut reader).unwrap().unwrap();
        assert_eq!(read, first);
        assert_eq!((read.frame().pre, read.frame().substeps, read.frame().car), (1, 2, &[7; 8][..]));
        assert_eq!(read.records.get::<Splits>().unwrap().map(|s| s.elapsed), Some(12.0));
        assert_eq!(read.records.get(), Ok(Some(Control([5; CONTROL_BYTES]))));
        let read = Answer::read(&mut reader).unwrap().unwrap();
        assert_eq!(read, second);
        assert_eq!(read.records.get::<Splits>(), Ok(None));
        assert_eq!(Answer::read(&mut reader), Ok(None));
    }

    #[test]
    fn a_broken_stream_is_an_error() {
        let bytes = answer(Records::default()).to_bytes();
        for cut in [HEADER_BYTES, HEADER_BYTES + CONTROL_BYTES, bytes.len() - 1] {
            assert!(Answer::read(&mut &bytes[..cut]).is_err(), "{cut} bytes");
        }
        assert!(Answer::read(&mut &[&b"XYZ9"[..], &bytes[4..]].concat()[..]).is_err());
        let mut records = Records::default();
        records.0.push((Control::TAG, vec![0; 4]));
        assert_eq!(records.get::<Control>(), Err("a bad CTL1 record of 4 bytes".to_owned()));
    }

    #[test]
    fn records_round_trip() {
        round_trip(&Control(std::array::from_fn(|i| i as u8)));
    }
}
