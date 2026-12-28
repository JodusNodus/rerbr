//! Reader for the scenery animations `SGA/*.sga` (one per animated stage
//! object: birds, marshals, the countdown, the prize-giving).
//!
//! Container: the same 3DS Max export framing as the car and scenery models
//! (see [`crate::sgc`]): the 23-byte banner, then records of `[u32
//! header_len = 12][u32 kind][u32 subtype][u32 1][u32 body_len][body]`
//! tiling the file. Every retail file holds one kind-20 range record and
//! kind-6/subtype-21 animation records. The LocoMotion scene loader
//! `LM_LoadScene` (`LocoMotion.dll` 1.02, `0x10018130`) reads the 6/21
//! records and the 20/0 range (`AddNamedRange`); anything else in the
//! 6/21 switch is skipped by its length. See `notes/formats.md` "Characters".
//!
//! A 6/21 body is a controller binding: a NUL-terminated `<node>::<slot>`
//! name, an inner header `[u32 len = 12][u32 type][u32 subtype][u32 1]`, a
//! controller length, and the controller bytes. The loader dispatches on the
//! inner type (`src/locomotion/CLM_SceneLoader.cpp`, `CLM_ControllerLoader.
//! cpp`, `CLM_TrackLoader.cpp`):
//!
//! - `(7, 33)` sampled PRS (`LoadPRSSampled`, `0x10014660`): a sample
//!   count word and the samples in one of three shapes, told apart by
//!   length — times-then-matrices (the loader's order; 3,859 retail
//!   bindings), interleaved `(time, matrix)` pairs (41 bindings in two
//!   unreferenced prize-can files), or one pair whose count word (293)
//!   disagrees with it (19 bindings in one unreferenced file).
//! - `(8, 31)` XYZ position: three float controllers (`::x`, `::y`, `::z`).
//! - `(10, 0)` scale and `(11, 24)` float (the `Camera ROTO` roll): one
//!   track each. Track types are linear (`0x2e` float, `0x2d` scale) and
//!   Bezier (`0x26` float, `0x25` scale); each track starts with two
//!   out-of-range words and a key count.
//! - `(22, 0)` IK chain: skipped by the loader (no switch case).
//!
//! The `(7, 28)` plain PRS, `(8, 26)` vector position, rotation (9),
//! look-at (`0x1e`), Euler (`0x20`), link-constraints (`0x1d`) and IK-load
//! (`0xc`/`0x14`) bindings the loader also accepts never occur in retail
//! files and are rejected here as unknown.
//!
//! All reads are bounds-checked against the record body, and [`parse`]
//! requires every body to be consumed exactly.

use crate::sg_framing::{self, Reader};

pub use crate::sg_framing::FileKind;
pub use crate::sg_framing::BANNER;

const KIND_ANIMATION: u32 = 6;
const SUBTYPE_ANIMATION: u32 = 21;
const KIND_RANGE: u32 = 20;

/// Inner controller types (`tag2[0]` in `LM_LoadScene`).
const INNER_SAMPLED_PRS: u32 = 7;
const INNER_POSITION_XYZ: u32 = 8;
const INNER_SCALE: u32 = 10;
const INNER_FLOAT: u32 = 11;
/// Inner subtypes dispatched by the loader.
const SUBTYPE_SAMPLED: u32 = 33;
const SUBTYPE_POSITION_XYZ: u32 = 31;

/// Track header type word (`chunk[0]`): a track of this controller's kind
/// follows. Other values mean an unanimated controller.
const TRACK: u32 = 13;

/// Float track types (`LoadFloatTrack`, `0x100160f0`).
pub const FLOAT_BEZIER: u32 = 0x26;
pub const FLOAT_LINEAR: u32 = 0x2e;
/// Scale track types (`LoadScaleTrack`, `0x10016c90`).
pub const SCALE_BEZIER: u32 = 0x25;
pub const SCALE_LINEAR: u32 = 0x2d;

pub use crate::sg_framing::Record;

/// Failure to read a scenery animation. The variants live in
/// [`sg_framing::Error`](crate::sg_framing::Error).
///
/// The animation reader never constructs
/// [`Trailing`](crate::sg_framing::Error::Trailing) or
/// [`UnknownSubtype`](crate::sg_framing::Error::UnknownSubtype); the banner
/// reports [`FileKind::Sga`].
pub type Error = crate::sg_framing::Error;

/// A decoded record.
#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    /// Kind 6, subtype 21: one controller binding for a scene node.
    Animation(Animation),
    /// Kind 20, subtype 0: the controller range (`AddNamedRange`).
    Range(NamedRange),
}

/// One 6/21 controller binding: the target node slot and its controller.
#[derive(Debug, Clone, PartialEq)]
pub struct Animation {
    /// `<node>::<slot>` name, e.g. `D_pelvis::PRS` or `Camera ROTO::Roll`.
    pub name: String,
    pub controller: Controller,
}

/// A decoded controller binding.
#[derive(Debug, Clone, PartialEq)]
pub enum Controller {
    /// Inner (7, 33) in times-then-matrices order: the order
    /// `LoadPRSSampled` (`0x10014660`) reads.
    SampledPrs(SampledPrs),
    /// Inner (7, 33) as interleaved `(time, matrix)` pairs. Same data as
    /// [`Controller::SampledPrs`] in file order; only the two prize-can
    /// files (`anim2_REDBULL_BurnsCAN_01`, `anim2_REDBULL_playerCAN_a_01`,
    /// unreferenced by any script) use it, and the traced loader does not
    /// read this order — how the game plays them is open.
    InterleavedPrs(SampledPrs),
    /// Inner (7, 33) with one 3x4 matrix and two unexplained words. Only
    /// `anim2_REDBULL_playerCAN_b_01` (referenced by no script) uses it:
    /// `count` is 293 and `head` runs `i * 293 * 52` over the 19 records
    /// in file order, as if each binding held 293 samples. Both meanings
    /// are open — the loader would read `count` as a sample count and
    /// over-read the payload.
    SingleMatrix { count: u32, head: u32, matrix: [[f32; 4]; 3] },
    /// Inner (8, 31): three float tracks (the loader's `::x`, `::y`, `::z`).
    PositionXyz(PositionXyz),
    /// Inner (10, 0): one scale track.
    Scale(Track<ScaleKey>),
    /// Inner (11, 24): one float track.
    Float(Track<FloatKey>),
    /// Inner (22, 0): IK chain. Skipped by the loader (no switch case), so
    /// the payload shape is not decoded; retail payloads are always the
    /// 4-byte skip word 0.
    SkippedIk,
}

/// Baked PRS samples (`LoadPRSSampled`, `0x10014660`).
#[derive(Debug, Clone, PartialEq)]
pub struct SampledPrs {
    /// Sample times, one per matrix.
    pub times: Vec<f32>,
    /// One 3x4 matrix per sample, in file order.
    pub samples: Vec<[[f32; 4]; 3]>,
}

/// Three float tracks forming an XYZ position controller.
#[derive(Debug, Clone, PartialEq)]
pub struct PositionXyz {
    pub x: Track<FloatKey>,
    pub y: Track<FloatKey>,
    pub z: Track<FloatKey>,
}

/// One keyed track: out-of-range behaviour words and the keys.
#[derive(Debug, Clone, PartialEq)]
pub struct Track<K> {
    pub before: i32,
    pub after: i32,
    pub keys: Vec<K>,
}

/// One linear or Bezier float key (`LoadFloatTrack`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatKey {
    pub time: f32,
    pub value: f32,
    /// Bezier tangents only (`FLOAT_BEZIER`); `None` for linear keys.
    pub tangents: Option<([f32; 2], [f32; 2])>,
}

/// One linear or Bezier scale key (`LoadScaleTrack`): a scale vector with an
/// axis-angle rotation, plus Bezier extras.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScaleKey {
    pub time: f32,
    pub scale: [f32; 3],
    pub angle: f32,
    pub axis: [f32; 3],
    /// Four extra vectors, in the loader's store order (slots 13, 7, 16,
    /// 10). `None` for linear keys.
    pub extras: Option<[[f32; 3]; 4]>,
}

/// The kind-20 controller range: two floats passed to `AddNamedRange`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NamedRange {
    pub start: f32,
    pub end: f32,
}

/// Reads the banner and the record list. Records must tile the file exactly.
pub fn records(bytes: &[u8]) -> Result<Vec<Record<'_>>, Error> {
    sg_framing::records(bytes, FileKind::Sga)
}

/// Decodes every record of a scenery animation in file order.
pub fn parse(bytes: &[u8]) -> Result<Vec<Element>, Error> {
    records(bytes)?.iter().map(element).collect()
}

fn element(rec: &Record<'_>) -> Result<Element, Error> {
    let mut r = Reader::new(rec);
    let out = match (rec.kind, rec.subtype) {
        (KIND_ANIMATION, SUBTYPE_ANIMATION) => Element::Animation(animation(&mut r)?),
        (KIND_RANGE, 0) => Element::Range(NamedRange { start: r.f32()?, end: r.f32()? }),
        _ => return Err(Error::UnknownBinding { offset: rec.offset, controller: rec.kind, subtype: rec.subtype }),
    };
    r.finish()?;
    Ok(out)
}

/// A 6/21 body: name, inner header, controller length, controller bytes. The
/// length word is checked against the bytes that remain; the loader skips by
/// it after the call.
fn animation(r: &mut Reader<'_>) -> Result<Animation, Error> {
    let name = r.cstr()?;
    let (kind, subtype, controller_len) = r.header()?;
    if controller_len != r.remaining() {
        return Err(r.bad("animation controller length mismatch"));
    }
    let decoded = match (kind, subtype) {
        (INNER_SAMPLED_PRS, SUBTYPE_SAMPLED) => sampled_prs(r)?,
        (INNER_POSITION_XYZ, SUBTYPE_POSITION_XYZ) => Controller::PositionXyz(position_xyz(r)?),
        (INNER_SCALE, _) => Controller::Scale(controller(r, scale_track)?),
        (INNER_FLOAT, _) => Controller::Float(controller(r, float_track)?),
        // IK chain: the loader has no switch case for inner type 22, so it
        // skips these by the length word. Retail payloads are always empty
        // (`controller_len` 0); anything else is not this shape.
        (22, 0) => {
            if controller_len != 0 {
                return Err(r.bad("IK binding carries payload"));
            }
            Controller::SkippedIk
        }
        _ => return Err(r.unknown_binding(kind, subtype)),
    };
    Ok(Animation { name, controller: decoded })
}

/// Inner (7, 33): a sample count word and the samples.
///
/// Three retail shapes, told apart by the remaining length (52 bytes per
/// sample): `52 * count` is times-then-matrices (the loader's order),
/// `52 * (count + 1)` is interleaved `(time, matrix)` pairs, and a lone
/// 52 bytes are two unexplained words and one matrix.
fn sampled_prs(r: &mut Reader<'_>) -> Result<Controller, Error> {
    let count = r.u32()?;
    let count_usize = count as usize;
    if count_usize > (1 << 20) {
        return Err(r.bad("sample count overflows"));
    }
    let rest = r.remaining();
    if rest == count_usize * 52 {
        let mut times = Vec::with_capacity(count_usize.min(1 << 20));
        for _ in 0..count_usize {
            times.push(r.f32()?);
        }
        let mut samples = Vec::with_capacity(count_usize.min(1 << 16));
        for _ in 0..count_usize {
            samples.push(r.matrix()?);
        }
        return Ok(Controller::SampledPrs(SampledPrs { times, samples }));
    }
    if rest == (count_usize + 1) * 52 {
        let mut times = Vec::with_capacity(count_usize + 1);
        let mut samples = Vec::with_capacity(count_usize + 1);
        for _ in 0..count_usize + 1 {
            times.push(r.f32()?);
            samples.push(r.matrix()?);
        }
        return Ok(Controller::InterleavedPrs(SampledPrs { times, samples }));
    }
    if rest == 52 {
        return Ok(Controller::SingleMatrix { count, head: r.u32()?, matrix: r.matrix()? });
    }
    Err(r.bad("sampled PRS length matches no sample order"))
}

/// Inner (8, 31): three nested float controllers. The loader names them
/// `<name>::x|y|z` and does not check the wrapper chunk, so neither do we.
fn position_xyz(r: &mut Reader<'_>) -> Result<PositionXyz, Error> {
    let mut axis = || framed(r, |r, _, _| controller(r, float_track));
    Ok(PositionXyz { x: axis()?, y: axis()?, z: axis()? })
}

/// A part framed as the records are: `f` reads its body, given the header's
/// type and subtype. The loader skips by the length after the call, so the
/// read must land exactly at its end.
fn framed<T>(r: &mut Reader<'_>, f: impl FnOnce(&mut Reader<'_>, u32, u32) -> Result<T, Error>) -> Result<T, Error> {
    let (kind, subtype, length) = r.header()?;
    let after = r.remaining().checked_sub(length).ok_or_else(|| r.bad("controller runs past the body"))?;
    let part = f(r, kind, subtype)?;
    if r.remaining() != after {
        return Err(r.bad("controller length mismatch"));
    }
    Ok(part)
}

/// A float or scale controller: when its type word is [`TRACK`], the track
/// `keys` reads for its track type.
fn controller<K>(
    r: &mut Reader<'_>,
    keys: impl FnOnce(&mut Reader<'_>, u32) -> Result<Track<K>, Error>,
) -> Result<Track<K>, Error> {
    framed(r, |r, kind, track_type| match kind {
        TRACK => keys(r, track_type),
        _ => Ok(Track { before: 0, after: 0, keys: Vec::new() }),
    })
}

/// A track: two out-of-range words, a key count and the keys `key` reads.
fn track<K>(r: &mut Reader<'_>, key: impl Fn(&mut Reader<'_>) -> Result<K, Error>) -> Result<Track<K>, Error> {
    let (before, after) = (r.i32()?, r.i32()?);
    let count = r.count()?;
    let mut keys = Vec::with_capacity(count.min(1 << 20));
    for _ in 0..count {
        keys.push(key(r)?);
    }
    Ok(Track { before, after, keys })
}

/// Linear (`time, value`) or Bezier (`time, value, in-tangent, out-tangent`)
/// float keys.
fn float_track(r: &mut Reader<'_>, track_type: u32) -> Result<Track<FloatKey>, Error> {
    track(r, |r| {
        let (time, value) = (r.f32()?, r.f32()?);
        let tangents = match track_type {
            FLOAT_LINEAR => None,
            FLOAT_BEZIER => Some((r.vec2()?, r.vec2()?)),
            _ => return Err(r.unknown_binding(INNER_FLOAT, track_type)),
        };
        Ok(FloatKey { time, value, tangents })
    })
}

/// Linear (`time, scale, angle, axis`) or Bezier (plus four extra vectors, in
/// the loader's slot order 13, 7, 16, 10) scale keys.
fn scale_track(r: &mut Reader<'_>, track_type: u32) -> Result<Track<ScaleKey>, Error> {
    track(r, |r| {
        let (time, scale, angle, axis) = (r.f32()?, r.vec3()?, r.f32()?, r.vec3()?);
        let extras = match track_type {
            SCALE_LINEAR => None,
            SCALE_BEZIER => Some([r.vec3()?, r.vec3()?, r.vec3()?, r.vec3()?]),
            _ => return Err(r.unknown_binding(INNER_SCALE, track_type)),
        };
        Ok(ScaleKey { time, scale, angle, axis, extras })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sg_framing::fixture::{f32s, file, framed};

    /// A 6/21 body: the name and the framed controller.
    fn binding(name: &str, controller: u32, subtype: u32, payload: &[u8]) -> Vec<u8> {
        [name.as_bytes(), &[0], &framed(controller, subtype, payload)].concat()
    }

    fn float_controller_bytes(track_type: u32, keys: &[f32]) -> Vec<u8> {
        // `keys` as (time, value) pairs for linear, plus tangents for Bezier.
        let mut track = 0i32.to_le_bytes().to_vec();
        track.extend_from_slice(&0i32.to_le_bytes());
        track.extend_from_slice(&((keys.len() / 2) as i32).to_le_bytes());
        for pair in keys.chunks(2) {
            track.extend(f32s(&[pair[0], pair[1]]));
            if track_type == FLOAT_BEZIER {
                track.extend(f32s(&[0.0, 0.0, 0.0, 0.0]));
            }
        }
        framed(TRACK, track_type, &track)
    }

    #[test]
    fn sampled_prs_reads_times_and_matrices() {
        let mut payload = 2u32.to_le_bytes().to_vec();
        payload.extend(f32s(&[0.0, 0.04]));
        payload.extend(f32s(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
        payload.extend(f32s(&[1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
        let body = binding("D_pelvis::PRS", INNER_SAMPLED_PRS, SUBTYPE_SAMPLED, &payload);
        let bytes = file(&[(KIND_ANIMATION, SUBTYPE_ANIMATION, body)]);
        let Element::Animation(anim) = &parse(&bytes).expect("parse")[0] else {
            panic!("expected animation");
        };
        assert_eq!(anim.name, "D_pelvis::PRS");
        let Controller::SampledPrs(sampled) = &anim.controller else {
            panic!("expected sampled PRS");
        };
        assert_eq!(sampled.times, [0.0, 0.04]);
        assert_eq!(sampled.samples.len(), 2);
        assert_eq!(sampled.samples[1][0], [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn position_scale_and_float_bindings() {
        let axis = float_controller_bytes(FLOAT_LINEAR, &[0.0, 22.5]);
        let position = framed(11, 24, &axis).repeat(3);
        let scale_track = {
            let mut t = 0i32.to_le_bytes().to_vec();
            t.extend_from_slice(&0i32.to_le_bytes());
            t.extend_from_slice(&1i32.to_le_bytes());
            t.extend(f32s(&[0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0]));
            t
        };
        let scale = framed(TRACK, SCALE_LINEAR, &scale_track);
        let bytes = file(&[
            (
                KIND_ANIMATION,
                SUBTYPE_ANIMATION,
                binding("Camera ROTO::Position", INNER_POSITION_XYZ, SUBTYPE_POSITION_XYZ, &position),
            ),
            (KIND_ANIMATION, SUBTYPE_ANIMATION, binding("Camera ROTO::Scale", INNER_SCALE, 0, &scale)),
            (KIND_ANIMATION, SUBTYPE_ANIMATION, binding("Camera ROTO::Roll", INNER_FLOAT, 24, &axis)),
            (KIND_RANGE, 0, f32s(&[-0.4, 8.0])),
        ]);
        let elements = parse(&bytes).expect("parse");
        assert_eq!(elements.len(), 4);
        let Element::Animation(position_anim) = &elements[0] else {
            panic!("expected position");
        };
        let Controller::PositionXyz(xyz) = &position_anim.controller else {
            panic!("expected XYZ");
        };
        assert_eq!(xyz.x.keys.len(), 1);
        assert_eq!(xyz.x.keys[0].value, 22.5);
        let Element::Range(range) = &elements[3] else {
            panic!("expected range");
        };
        assert_eq!(range.start, -0.4);
    }

    #[test]
    fn unknown_bindings_are_errors() {
        // Inner (9, 27): a rotation binding, never in retail files.
        let body = binding("D_pelvis::PRS", 9, 27, &[0u8; 4]);
        let bytes = file(&[(KIND_ANIMATION, SUBTYPE_ANIMATION, body)]);
        assert!(matches!(parse(&bytes), Err(Error::UnknownBinding { .. })));
    }

    #[test]
    fn damaged_files_never_panic() {
        let mut payload = 730u32.to_le_bytes().to_vec();
        payload.extend(vec![0u8; 730 * 4 + 730 * 48]);
        let body = binding("D_pelvis::PRS", INNER_SAMPLED_PRS, SUBTYPE_SAMPLED, &payload);
        let bytes = file(&[(KIND_ANIMATION, SUBTYPE_ANIMATION, body)]);
        crate::damage::never_panics(&bytes, &[0, 0x7f, 0xff], |b| {
            let _ = parse(b);
        });
    }
}
