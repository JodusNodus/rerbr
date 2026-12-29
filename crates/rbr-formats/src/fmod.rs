//! FMOD Studio banks (`<name>.bank` and `<name>.strings.bank`), as NGP's FMOD daemon loads them from `AudioFMOD/`
//! for a community car (`notes/formats.md` "Audio"): the recordings (the FSB5 sound bank inside, FMOD's headerless
//! Vorbis) and the events' parameter sheets, read far enough to play the loops as the bank lays them out.
//!
//! A bank is a RIFF file (`RIFF....FEV `) of chunks and `LIST`s. Each object's body starts with its 16-byte id;
//! lists inside a body are a u16 `count * 2 + 1` and a u16 element size. What is read, all of it ours from the
//! sample banks (no FMOD code was traced):
//!
//! - `PRMB` a parameter: id, 8 bytes, u16 name length, name, f32 min, f32 max;
//! - `WAV ` a waveform: id, u16, u32, u32 index in the FSB5;
//! - `LIST WAIT` a waveform instrument: `WAIB` (id, waveform id), `INST`, `PRPS`; `LIST MUIT` a multi instrument:
//!   `MUIB` (id), `PLST` (u32 mode, u32, list of {instrument id, f32 percent}), `INST`, `PRPS`;
//! - `INST` an instrument's settings: f32 volume (dB) at 16, f32 pitch (semitones) at 20, i32 loop count at 24 (-1
//!   loops for ever; 0 on every gear, ignition and blow-off instrument of the RSF banks), f32 trigger probability
//!   (percent) at 33, the auto-pitch parameter id at 53 with its reference value at 69 and the pitch at 0 at 73, and
//!   the track it plays on at 83;
//! - the mixing tree's buses, each with a `BUS` and a `PRPS`: `LIST GBUS` a track or a mixer group (`GBSB`: id, u16,
//!   parent id), `LIST IBUS` an event's input to the mixer (`IBSB`, the same), `LIST RBUS` a return (`RBSB`, the
//!   same) and `LIST MBUS` an event's master track or the mixer's master bus (`MBSB`: id). `BUS` is a u8, a u32,
//!   two lists of effect ids (taken as before and after the fader; an empty list is just its u16), a u16 and the
//!   f32 fader volume (dB);
//! - `PROP` an automated property: u32 property (0 volume, 1 pitch, 4 instrument volume), u32, the id of the `MAP`
//!   its curves' values go through, and the list of its automations;
//! - `CTRL` an automation: id, target object, curve id, u32 property; `CURV` its curve: id, id, list of points
//!   {f32 x, f32 y, f32 shape, u32 S-curve or not}, the shape of the way to the next ([`bent`]), y on the property's own
//!   scale (a volume's fader); `MAP` a value map: id, list of {f32 from, f32 to}, from that scale to dB, Hz...;
//! - `LIST PMLO` a parameter sheet: `PMLB` (id, parameter id, list of {instrument id, f32 start, f32 end, u8}) and
//!   `CTRO` (the list of the automations on its parameter);
//! - `LIST BEFF` an effect: `BEFB` (id, u32 FMOD DSP type), `PMEF` (u32 count, then per parameter a u32 type and a
//!   4-byte value: 0 a float, 1 an int; the others, data and bools, end what is read, except that the convolution
//!   reverb's impulse response is followed by its wet and dry levels and linked flag, read from the end), `PRPS`
//!   (property `1000 + k` automates parameter `k`); `LIST SEFF` a send: `SEFB` (id, the return bus id, f32 level dB);
//! - `EVTB` an event: its id, 32 bytes, its input bus id at 48 and its master track id at 64, the ids of its
//!   sheets somewhere in its body, and its user properties (a list of {u16 name length, name, f32 value}; all the
//!   RSF banks have one, `fluctuation_length`, on some events);
//! - `SND ` the FSB5 sound bank.
//!
//! The strings bank names the ids (`event:/engine_int`): `STDT` holds a radix tree of path pieces, the ids, and
//! for each id the tree node that ends its path.

use crate::le::{f32_at, u16_at, u32_at};
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;

pub type Id = [u8; 16];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn err<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error(message.into()))
}

/// The format version (`FMT` chunk, second word) up to which a bank is of the older layout: Assetto Corsa's banks are
/// 0x46, RSF's 0x77 ([`RSF_FORMAT`]). It moves a few fields (`PRMB`, `CTRL`, `PMLB`, `BEFB`) and a region
/// holds its length where RSF's holds its end.
const OLD_FORMAT: u32 = 0x50;
/// The last FMT version seen with RSF's layout (FMOD 2.02). Later ones (0x8c, NGP 7.5's FMOD 2.03) widen a `BUS`'s first
/// field and an `INST`'s byte 28 to a u32, and keep an instrument's trigger ranges in its `INST` ([`trigger_regions`])
/// instead of in the sheet's placements.
const RSF_FORMAT: u32 = 0x77;
/// The bytes the later layout's wider first field moves the rest of a `BUS` and an `INST` by.
const WIDER: usize = 3;
/// Where the trigger condition is in an `INST` of the later layout, before [`WIDER`].
const TRIGGERS: usize = 123;

/// The FSB5 codecs read: 16-bit PCM, and FMOD's Vorbis.
pub const PCM16: u32 = 2;
pub const VORBIS: u32 = 15;
/// The automated properties read.
const VOLUME: u32 = 0;
const PITCH: u32 = 1;
const INSTRUMENT_VOLUME: u32 = 4;
/// Property `1000 + k` is an effect's parameter `k`.
const EFFECT_PARAM: u32 = 1000;

/// A recording of the FSB5.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub name: String,
    pub rate: u32,
    pub channels: u8,
    pub frames: u32,
    /// The CRC32 of the Vorbis setup header the encoder used (FSB5 chunk 11).
    pub vorbis_crc: Option<u32>,
    /// Its FSB5's codec ([`PCM16`], [`VORBIS`], or another, not read).
    pub codec: u32,
    /// Its data in the bank's bytes.
    pub data: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub min: f32,
    pub max: f32,
}

/// What an automation sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    /// Decibels, added to the volume.
    VolumeDb,
    /// A gain factor (an instrument's volume automation, 0 to 1).
    Gain,
    /// Semitones, added to the pitch.
    Semitones,
    /// An effect's parameter `k` ([`Effect::params`]), set to the value.
    Effect(u32),
}

/// FMOD's DSP types of the effects the banks use (`FMOD_DSP_TYPE`).
pub const DSP_LOWPASS: u32 = 3;
pub const DSP_HIGHPASS: u32 = 5;
pub const DSP_FADER: u32 = 7;
pub const DSP_DISTORTION: u32 = 9;
pub const DSP_PARAMEQ: u32 = 12;
pub const DSP_COMPRESSOR: u32 = 18;
pub const DSP_SFXREVERB: u32 = 19;
pub const DSP_LOWPASS_SIMPLE: u32 = 20;
pub const DSP_HIGHPASS_SIMPLE: u32 = 26;
pub const DSP_PAN: u32 = 27;
pub const DSP_THREE_EQ: u32 = 28;
pub const DSP_CONVOLUTION_REVERB: u32 = 32;
pub const DSP_SEND: u32 = 24;
pub const DSP_LOUDNESS_METER: u32 = 30;
pub const DSP_CHANNEL_MIX: u32 = 33;
pub const DSP_MULTIBAND_EQ: u32 = 36;

/// An effect on a bus: its FMOD DSP type, its leading numeric parameters in FMOD's order (ints as floats), and the
/// automations of its parameters ([`Property::Effect`]). A send ([`DSP_SEND`]) has its level (dB) as parameter 0
/// and its return bus as `target`.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub kind: u32,
    pub params: Vec<f32>,
    pub automations: Vec<Automation>,
    pub target: Option<usize>,
}

/// A bus of the bank's mixing tree: an event's track or master track, an event's input to the mixer, a mixer group,
/// a return, or the master bus (no parent). Its signal runs through `pre`, its fader (`volume_db` plus its
/// [`Property::VolumeDb`] automations), then `post`, into its parent.
#[derive(Debug, Clone, PartialEq)]
pub struct Bus {
    /// `bus:/internal/engine_int` for the mixer's buses; empty for an event's.
    pub name: String,
    pub parent: Option<usize>,
    pub volume_db: f32,
    pub automations: Vec<Automation>,
    pub pre: Vec<Effect>,
    pub post: Vec<Effect>,
}

/// A property's curve over a parameter, its values already through the property's map.
#[derive(Debug, Clone, PartialEq)]
pub struct Automation {
    pub param: usize,
    pub property: Property,
    /// (parameter value, property value), by parameter value.
    pub points: Vec<[f32; 2]>,
}

/// An instrument's pitch following a parameter: `min` at 0, 1 at `reference`, linear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoPitch {
    pub param: usize,
    pub reference: f32,
    pub min: f32,
}

/// Where an instrument sits on a sheet: it plays while the parameter is in `start..=end`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub param: usize,
    pub start: f32,
    pub end: f32,
}

/// One instrument of an event's sheets, with its tracks' pitch automations folded in; it plays into `bus`, its
/// track.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// The samples it plays (a multi instrument's playlist), indices into [`Bank::samples`].
    pub samples: Vec<usize>,
    pub regions: Vec<Region>,
    pub auto_pitch: Option<AutoPitch>,
    /// The instrument's volume, dB.
    pub volume_db: f32,
    pub semitones: f32,
    /// How many times it plays again after the first (-1: for ever; a multi instrument: each time its next entry).
    pub loop_count: i32,
    /// The chance it plays when its regions are entered, percent.
    pub probability: f32,
    pub automations: Vec<Automation>,
    pub bus: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// `event:/engine_int`.
    pub name: String,
    pub layers: Vec<Layer>,
    /// The `fluctuation_length` user property (seconds), when the event has it.
    pub fluctuation_length: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct Bank {
    pub bytes: Vec<u8>,
    pub samples: Vec<Sample>,
    pub params: Vec<Param>,
    pub events: Vec<Event>,
    /// The mixing tree, by id order.
    pub buses: Vec<Bus>,
}

/// The CRCs of the Vorbis setup headers the player has (`rbr-sound`'s `data/fsb-vorbis/`; its test keeps the lists
/// equal): a bank with another cannot be decoded.
pub const KNOWN_SETUP_CRCS: [u32; 9] = [
    0xc4c3_0a29,
    0x3552_95ca,
    0x38aa_59ce,
    0x6d39_bf3e,
    0xf278_1a42,
    0x84d3_ac87,
    0x2ba1_a444,
    0x69ef_6302,
    0x56e8_ad09,
];

impl Bank {
    pub fn event(&self, name: &str) -> Option<&Event> {
        self.events.iter().find(|e| e.name == name)
    }

    /// Whether the player can play the bank: an engine event with recordings, every recording the events play in a
    /// codec it decodes (16-bit PCM, or Vorbis with a setup header it has), or why not.
    pub fn playable(&self) -> Result<(), String> {
        if !["event:/engine_int", "event:/engine_ext"]
            .iter()
            .any(|n| self.event(n).is_some_and(|e| !e.layers.is_empty()))
        {
            return Err("no engine recordings".to_owned());
        }
        for sample in self.events.iter().flat_map(|e| &e.layers).flat_map(|l| &l.samples).map(|&k| &self.samples[k]) {
            let known = match (sample.codec, sample.vorbis_crc) {
                (PCM16, _) => true,
                (VORBIS, Some(crc)) => KNOWN_SETUP_CRCS.contains(&crc),
                _ => false,
            };
            if !known {
                return Err(format!(
                    "{}: codec {} setup {:x?} not decoded",
                    sample.name, sample.codec, sample.vorbis_crc
                ));
            }
        }
        Ok(())
    }

    /// A sample's bytes (for Vorbis: u16-sized packets).
    pub fn sample_data(&self, sample: &Sample) -> &[u8] {
        &self.bytes[sample.data.clone()]
    }
}

/// A chunk, or a `LIST`'s kind and children.
enum Node<'a> {
    Chunk([u8; 4], &'a [u8]),
    List([u8; 4], Vec<Node<'a>>),
}

fn id_at(b: &[u8], at: usize) -> Option<Id> {
    b.get(at..at + 16)?.try_into().ok()
}

/// A `BUS` list of ids at `at` (an empty one is just its u16), and the offset after it.
fn ids_at(b: &[u8], at: usize) -> Option<(Vec<Id>, usize)> {
    let count = usize::from(u16_at(b, at)? >> 1);
    if count == 0 {
        return Some((Vec::new(), at + 2));
    }
    let size = usize::from(u16_at(b, at + 2)?);
    let ids = (0..count).map(|k| id_at(b, at + 4 + k * size)).collect::<Option<_>>()?;
    Some((ids, at + 4 + count * size))
}

/// A list at `at`: its elements' bytes, and the offset after it.
fn list_at(b: &[u8], at: usize) -> Option<(Vec<&[u8]>, usize)> {
    let count = usize::from(u16_at(b, at)? >> 1);
    if count == 0 {
        // An empty list still stores its element size when its low bit is set.
        return Some((Vec::new(), at + if u16_at(b, at)? & 1 == 1 { 4 } else { 2 }));
    }
    let size = usize::from(u16_at(b, at + 2)?);
    let items = (0..count).map(|k| b.get(at + 4 + k * size..at + 4 + (k + 1) * size)).collect::<Option<_>>()?;
    Some((items, at + 4 + count * size))
}

/// Deepest `LIST` nesting accepted. Real banks nest a handful of lists; deeper nesting is corruption, and
/// unbounded recursion would overflow the stack (as would dropping the tree it builds).
const MAX_DEPTH: usize = 64;

fn nodes(b: &[u8]) -> Option<Vec<Node<'_>>> {
    nodes_at(b, 0)
}

fn nodes_at(b: &[u8], depth: usize) -> Option<Vec<Node<'_>>> {
    if depth > MAX_DEPTH {
        return None;
    }
    let mut out = Vec::new();
    let mut at = 0;
    while at + 8 <= b.len() {
        let tag: [u8; 4] = b[at..at + 4].try_into().unwrap();
        let len = u32_at(b, at + 4).unwrap() as usize;
        let Some(body) = b.get(at + 8..at + 8 + len) else {
            // Some banks (an Assetto Corsa car's, a Yaris WRC's) carry a sound chunk length past the file's end; the
            // FSB5's own header holds its size.
            if &tag == b"SND " {
                out.push(Node::Chunk(tag, &b[at + 8..]));
            }
            break;
        };
        if (&tag == b"LIST" || &tag == b"RIFF") && len >= 4 {
            out.push(Node::List(body[..4].try_into().unwrap(), nodes_at(&body[4..], depth + 1)?));
        } else {
            out.push(Node::Chunk(tag, body));
        }
        at += 8 + len + (len & 1);
    }
    Some(out)
}

/// The chunks of a list's direct children with tag `tag`.
fn chunk<'a>(children: &[Node<'a>], tag: &[u8; 4]) -> Option<&'a [u8]> {
    children.iter().find_map(|n| match n {
        Node::Chunk(t, b) if t == tag => Some(*b),
        _ => None,
    })
}

/// The `PROP` chunks under a list's `PRPS`.
fn props<'a>(children: &[Node<'a>]) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    for n in children {
        if let Node::List(kind, inner) = n {
            if kind == b"PRPS" {
                out.extend(inner.iter().filter_map(|n| match n {
                    Node::Chunk(t, b) => (t == b"PROP").then_some(*b),
                    Node::List(..) => None,
                }));
            }
        }
    }
    out
}

/// A bus: parent id, fader dB, effect ids before and after the fader.
type BusObject = (Option<Id>, f32, Vec<Id>, Vec<Id>);

/// What the bank's objects say, by id, before the events are put together.
#[derive(Default)]
struct Objects<'a> {
    params: Vec<(Id, Param)>,
    /// Waveform id: (sound bank, sample).
    waveforms: HashMap<Id, (u32, u32)>,
    /// Instrument id: (sample waveform ids or playlist instrument ids, `INST`, is a multi instrument).
    instruments: HashMap<Id, (Vec<Id>, &'a [u8], bool)>,
    buses: HashMap<Id, BusObject>,
    /// Effect id: (DSP type, parameters).
    effects: HashMap<Id, (u32, Vec<f32>)>,
    /// Send id: (return bus id, level dB).
    sends: HashMap<Id, (Id, f32)>,
    /// Automation id: (target id, curve id).
    automations: HashMap<Id, (Id, Id)>,
    curves: HashMap<Id, Vec<Knot>>,
    maps: HashMap<Id, Vec<[f32; 2]>>,
    /// Automation id: (property, map id).
    automated: HashMap<Id, (u32, Id)>,
    /// (sheet id, parameter id, placements (instrument, its start and end when the sheet has them), automation ids).
    sheets: Vec<Sheet>,
    events: Vec<&'a [u8]>,
    sound_banks: Vec<&'a [u8]>,
    /// The bank is of Studio's older layout ([`OLD_FORMAT`], Assetto Corsa's).
    old: bool,
    /// How far the fields after a `BUS`'s first and an `INST`'s byte 28 are moved: [`WIDER`] in the later layout.
    shift: usize,
}

impl<'a> Objects<'a> {
    fn walk(&mut self, list: &[u8; 4], children: &[Node<'a>]) -> Option<()> {
        self.walk_at(list, children, 0)
    }

    fn walk_at(&mut self, list: &[u8; 4], children: &[Node<'a>], depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        match list {
            b"WAIT" => {
                let b = chunk(children, b"WAIB")?;
                self.instruments.insert(id_at(b, 0)?, (vec![id_at(b, 16)?], chunk(children, b"INST")?, false));
                self.props(children)?;
            }
            b"MUIT" => {
                let playlist = chunk(children, b"PLST")?;
                let (entries, _) = list_at(playlist, 8)?;
                let ids = entries.iter().map(|e| id_at(e, 0)).collect::<Option<_>>()?;
                let id = id_at(chunk(children, b"MUIB")?, 0)?;
                self.instruments.insert(id, (ids, chunk(children, b"INST")?, true));
                self.props(children)?;
            }
            b"GBUS" | b"IBUS" | b"RBUS" | b"MBUS" => {
                let (head, parent) = match list {
                    b"GBUS" => (chunk(children, b"GBSB")?, true),
                    b"IBUS" => (chunk(children, b"IBSB")?, true),
                    b"RBUS" => (chunk(children, b"RBSB")?, true),
                    _ => (chunk(children, b"MBSB")?, false),
                };
                let parent = if parent { Some(id_at(head, 18)?) } else { None };
                let bus = chunk(children, b"BUS ")?;
                let (pre, at) = ids_at(bus, 5 + self.shift)?;
                let (post, at) = ids_at(bus, at)?;
                self.buses.insert(id_at(head, 0)?, (parent, f32_at(bus, at + 2)?, pre, post));
                self.props(children)?;
            }
            b"SEFF" => {
                let head = chunk(children, b"SEFB")?;
                self.sends.insert(id_at(head, 0)?, (id_at(head, 16)?, f32_at(head, 32)?));
                self.props(children)?;
            }
            b"BEFF" => {
                let head = chunk(children, b"BEFB")?;
                let kind = u32_at(head, if self.old { 20 } else { 16 })?;
                let p = chunk(children, b"PMEF")?;
                let mut params = Vec::new();
                for k in 0..u32_at(p, 0)? as usize {
                    match (u32_at(p, 4 + 8 * k), u32_at(p, 8 + 8 * k)) {
                        (Some(0), Some(v)) => params.push(f32::from_bits(v)),
                        (Some(1), Some(v)) => params.push(v as i32 as f32),
                        (Some(3), _) if kind == DSP_CONVOLUTION_REVERB && k == 0 => {
                            // The impulse response (0 here), then the wet and dry levels and the linked flag at the
                            // end, before a trailing byte.
                            params.push(0.0);
                            let n = p.len().checked_sub(22)?;
                            if let (Some(0), Some(0)) = (u32_at(p, n), u32_at(p, n + 8)) {
                                params.extend([f32_at(p, n + 4)?, f32_at(p, n + 12)?]);
                            }
                            break;
                        }
                        _ => break,
                    }
                }
                self.effects.insert(id_at(head, 0)?, (kind, params));
                self.props(children)?;
            }
            b"PMLO" => {
                let b = chunk(children, b"PMLB")?;
                let placed = list_at(b, if self.old { 48 } else { 32 })?
                    .0
                    .iter()
                    .map(|e| {
                        // The later layout names the instrument only.
                        let range = f32_at(e, 16).zip(f32_at(e, 20));
                        // The older layout gives the region's length, not its end.
                        let range = range.map(|(start, v)| (start, if self.old { start + v } else { v }));
                        Some((id_at(e, 0)?, range))
                    })
                    .collect::<Option<_>>()?;
                let automations = match chunk(children, b"CTRO") {
                    Some(c) => list_at(c, 0)?.0.iter().map(|e| id_at(e, 0)).collect::<Option<_>>()?,
                    None => Vec::new(),
                };
                self.sheets.push((id_at(b, 0)?, id_at(b, 16)?, placed, automations));
            }
            _ => {
                for n in children {
                    match n {
                        Node::List(kind, inner) => self.walk_at(kind, inner, depth + 1)?,
                        Node::Chunk(tag, b) => self.chunk(tag, b)?,
                    }
                }
            }
        }
        Some(())
    }

    fn chunk(&mut self, tag: &[u8; 4], b: &'a [u8]) -> Option<()> {
        match tag {
            b"PRMB" => {
                let at = if self.old { 23 } else { 26 };
                let len = usize::from(u16_at(b, at - 2)?);
                let name = b.get(at..at + len)?;
                let name = String::from_utf8_lossy(name.split(|&c| c == 0).next()?).into_owned();
                let param = Param { name, min: f32_at(b, at + len)?, max: f32_at(b, at + 4 + len)? };
                self.params.push((id_at(b, 0)?, param));
            }
            b"WAV " => {
                self.waveforms.insert(id_at(b, 0)?, (u32_at(b, 18)?, u32_at(b, 22)?));
            }
            b"CTRL" => {
                self.automations.insert(id_at(b, 0)?, (id_at(b, 16)?, id_at(b, if self.old { 48 } else { 32 })?));
            }
            b"CURV" => {
                let knot = |p: &&[u8]| {
                    let at = [f32_at(p, 0)?, f32_at(p, 4)?];
                    Some(Knot { at, shape: f32_at(p, 8)?, s_curve: u32_at(p, 12)? != 0 })
                };
                let knots: Option<Vec<_>> = list_at(b, 32)?.0.iter().map(knot).collect();
                self.curves.insert(id_at(b, 0)?, knots?);
            }
            b"MAP " => {
                let pairs: Option<Vec<_>> =
                    list_at(b, 16)?.0.iter().map(|p| Some([f32_at(p, 0)?, f32_at(p, 4)?])).collect();
                self.maps.insert(id_at(b, 0)?, pairs?);
            }
            b"FMT " => {
                let version = u32_at(b, 4)?;
                self.old = version <= OLD_FORMAT;
                self.shift = if version > RSF_FORMAT { WIDER } else { 0 };
            }
            b"EVTB" => self.events.push(b),
            b"SND " => self.sound_banks.push(b),
            _ => {}
        }
        Some(())
    }

    fn props(&mut self, children: &[Node<'a>]) -> Option<()> {
        for p in props(children) {
            let property = u32_at(p, 0)?;
            let map = id_at(p, 8)?;
            for a in list_at(p, 24)?.0 {
                self.automated.insert(id_at(a, 0)?, (property, map));
            }
        }
        Some(())
    }
}

/// Piecewise linear through `points` (sorted by x), held at the ends.
pub fn interpolate(points: &[[f32; 2]], x: f32) -> f32 {
    let Some(first) = points.first() else { return 0.0 };
    if x <= first[0] {
        return first[1];
    }
    for w in points.windows(2) {
        let ([x0, y0], [x1, y1]) = (w[0], w[1]);
        if x <= x1 {
            return if x1 > x0 { y0 + (y1 - y0) * (x - x0) / (x1 - x0) } else { y1 };
        }
    }
    points[points.len() - 1][1]
}

/// An FSB5 sound bank's samples, with data ranges relative to `fsb`.
fn fsb5(fsb: &[u8]) -> Result<Vec<Sample>, Error> {
    let short = || Error("FSB5: short".to_owned());
    if fsb.get(..4) != Some(b"FSB5") {
        return err("SND: no FSB5");
    }
    let field = |k: usize| u32_at(fsb, 4 + 4 * k).ok_or_else(short);
    let (version, count, headers, names, data_size, codec) =
        (field(0)?, field(1)? as usize, field(2)? as usize, field(3)? as usize, field(4)? as usize, field(5)?);
    let header = if version == 0 { 0x40 } else { 0x3c };
    let data_start = header + headers + names;
    let mut at = header;
    // No reservation: `count` comes from the file and can be huge; the loop below fails at the first missing
    // header instead.
    let mut samples = Vec::new();
    let mut offsets = Vec::new();
    for _ in 0..count {
        let bits = u64::from_le_bytes(fsb.get(at..at + 8).ok_or_else(short)?.try_into().unwrap());
        at += 8;
        let mut rate = [4000, 8000, 11000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 96000]
            .get(((bits >> 1) & 0xf) as usize)
            .copied()
            .unwrap_or(44100);
        let mut channels = [1, 2, 6, 8][((bits >> 5) & 3) as usize];
        let offset = (((bits >> 7) & 0x7ff_ffff) << 5) as usize;
        let frames = ((bits >> 34) & 0x3fff_ffff) as u32;
        let mut more = bits & 1 == 1;
        let mut vorbis_crc = None;
        let mut layers = 1;
        while more {
            let head = u32_at(fsb, at).ok_or_else(short)?;
            let size = ((head >> 1) & 0xff_ffff) as usize;
            let body = fsb.get(at + 4..at + 4 + size).ok_or_else(short)?;
            match head >> 25 {
                1 => channels = *body.first().ok_or_else(short)?,
                2 => rate = u32_at(body, 0).ok_or_else(short)?,
                11 => vorbis_crc = u32_at(body, 0),
                // Vorbis intra-layers: the stream carries `channels` times this many channels (vgmstream `fsb5.c`;
                // the GC8 555's in-car recordings, 1 x 4, read as mono decode to noise at up to +40 dB).
                14 => layers = u32_at(body, 0).ok_or_else(short)?,
                _ => {}
            }
            more = head & 1 == 1;
            at += 4 + size;
        }
        if rate == 0 {
            return Err(Error("FSB5: a sample rate of 0".to_owned()));
        }
        let channels = u8::try_from(layers)
            .ok()
            .and_then(|l| channels.checked_mul(l))
            .filter(|&c| c > 0)
            .ok_or_else(|| Error(format!("FSB5: {channels} channels in {layers} layers")))?;
        offsets.push(offset);
        samples.push(Sample { name: String::new(), rate, channels, frames, vorbis_crc, codec, data: 0..0 });
    }
    let name_table = header + headers;
    for (k, sample) in samples.iter_mut().enumerate() {
        let at = name_table + u32_at(fsb, name_table + 4 * k).ok_or_else(short)? as usize;
        let name = fsb.get(at..).ok_or_else(short)?.split(|&c| c == 0).next().unwrap_or_default();
        sample.name = String::from_utf8_lossy(name).into_owned();
        let end = offsets.get(k + 1).copied().unwrap_or(data_size);
        let start = offsets[k];
        // Decreasing offsets give an inverted range, which would pass the length check below and panic in a
        // later slice; offsets past the data section are corruption too.
        if start > end || end > data_size {
            return Err(short());
        }
        sample.data = data_start + start..data_start + end;
        if sample.data.end > fsb.len() {
            return Err(short());
        }
    }
    Ok(samples)
}

/// The names of an Assetto Corsa car's `GUIDs.txt` (its bank has no strings bank): a line `{guid} name` each, the
/// guid in FMOD's byte order (the first three groups little-endian). An event's `cars/<car>/` is dropped
/// (`event:/cars/R2_ford_fiesta_2020/engine_int` is `event:/engine_int`), so the names are an RSF bank's.
pub fn guids(text: &str) -> HashMap<Id, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let Some((guid, name)) = line.trim().strip_prefix('{').and_then(|l| l.split_once("} ")) else { continue };
        let hex: Vec<u8> = guid.bytes().filter(|&c| c != b'-').collect();
        let nibble = |c: u8| (c as char).to_digit(16);
        let bytes: Option<Vec<u8>> =
            hex.chunks(2).map(|p| Some((nibble(p[0])? * 16 + nibble(*p.get(1)?)?) as u8)).collect();
        let Some(b) = bytes.filter(|b| b.len() == 16) else { continue };
        let mut id = [0u8; 16];
        id[..4].copy_from_slice(&[b[3], b[2], b[1], b[0]]);
        id[4..6].copy_from_slice(&[b[5], b[4]]);
        id[6..8].copy_from_slice(&[b[7], b[6]]);
        id[8..].copy_from_slice(&b[8..]);
        let name = match name.strip_prefix("event:/cars/") {
            Some(rest) => format!("event:/{}", rest.split_once('/').map_or(rest, |(_, e)| e)),
            None => name.to_owned(),
        };
        out.insert(id, name);
    }
    out
}

/// The strings bank's names, by id (or an AC car's `GUIDs.txt` in its place, [`guids`]).
pub fn strings(bytes: &[u8]) -> Result<HashMap<Id, String>, Error> {
    if bytes.first() == Some(&b'{') {
        return Ok(guids(&String::from_utf8_lossy(bytes)));
    }
    let short = || Error("strings bank: short STDT".to_owned());
    let at = bytes.windows(4).position(|w| w == b"STDT").ok_or(Error("strings bank: no STDT".to_owned()))?;
    let len = u32_at(bytes, at + 4).ok_or_else(short)? as usize;
    let b = bytes.get(at + 8..at + 8 + len).ok_or_else(short)?;
    let (nodes, next) = list_at(b, 4).ok_or_else(short)?;
    let (ids, next) = list_at(b, next).ok_or_else(short)?;
    let pool_len = usize::from(u16_at(b, next).ok_or_else(short)?);
    let pool = b.get(next + 2..next + 2 + pool_len).ok_or_else(short)?;
    let ends_at = next + 2 + pool_len;
    let count = usize::from(u16_at(b, ends_at).ok_or_else(short)?);
    // A node: u24 offset of its piece in the pool (0xffffff: none), u8, u24 first child, u8 child count.
    let node = |k: usize| -> Option<(u32, u32, u32)> {
        let n = nodes.get(k)?;
        let (a, c) = (u32_at(n, 0)?, u32_at(n, 4)?);
        Some((a & 0xff_ffff, c & 0xff_ffff, c >> 24))
    };
    let mut parent = HashMap::new();
    for k in 0..nodes.len() {
        let (_, first, children) = node(k).ok_or_else(short)?;
        for c in first..first + children {
            parent.insert(c as usize, k);
        }
    }
    let piece = |k: usize| -> Option<&[u8]> {
        let (offset, _, _) = node(k)?;
        if offset == 0xff_ffff {
            return Some(&[]);
        }
        pool.get(offset as usize..)?.split(|&c| c == 0).next()
    };
    let mut out = HashMap::new();
    for (k, id) in ids.iter().enumerate().take(count) {
        let at = ends_at + 2 + 3 * k;
        let leaf = b.get(at..at + 3).ok_or_else(short)?;
        let mut n = usize::from(leaf[0]) | usize::from(leaf[1]) << 8 | usize::from(leaf[2]) << 16;
        let mut pieces = Vec::new();
        // A node that is its own child (or any longer parent cycle) would loop forever: a path without a
        // repeat holds at most every node, so a longer walk is a cycle.
        for _ in 0..nodes.len() + 1 {
            let Some(&p) = parent.get(&n) else { break };
            pieces.push(piece(n).ok_or_else(short)?);
            n = p;
        }
        if parent.contains_key(&n) {
            return Err(Error("strings bank: a parent cycle".to_owned()));
        }
        let name: Vec<u8> = pieces.into_iter().rev().flatten().copied().collect();
        out.insert(id_at(id, 0).ok_or_else(short)?, String::from_utf8_lossy(&name).into_owned());
    }
    Ok(out)
}

/// A bank from its bytes and its strings bank's.
pub fn parse(bytes: Vec<u8>, strings_bank: &[u8]) -> Result<Bank, Error> {
    let mut names = strings(strings_bank)?;
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"FEV ") {
        return err("not an FMOD Studio bank (RIFF FEV)");
    }
    let tree = nodes(&bytes[12..]).ok_or(Error("bank: lists nested too deep".to_owned()))?;
    let mut o = Objects::default();
    o.walk(b"FEV ", &tree).ok_or(Error("bank: a short object".to_owned()))?;
    // The sound banks' samples one after the other; a waveform's (bank, sample) is an index into them.
    let mut samples = Vec::new();
    let mut first = Vec::new();
    for snd in &o.sound_banks {
        let start = snd.windows(4).position(|w| w == b"FSB5").ok_or(Error("SND: no FSB5".to_owned()))?;
        let base = snd.as_ptr() as usize - bytes.as_ptr() as usize + start;
        first.push(samples.len());
        samples.extend(
            fsb5(&snd[start..])?.into_iter().map(|s| Sample { data: s.data.start + base..s.data.end + base, ..s }),
        );
    }
    let waveforms: HashMap<Id, usize> =
        o.waveforms.iter().filter_map(|(id, &(bank, k))| Some((*id, first.get(bank as usize)? + k as usize))).collect();
    let param_index: HashMap<Id, usize> = o.params.iter().enumerate().map(|(k, (id, _))| (*id, k)).collect();
    // The mixing tree: each event's master track goes into its input bus.
    let mut routes = HashMap::new();
    for body in &o.events {
        if let (Some(input), Some(master)) = (id_at(body, 48), id_at(body, 64)) {
            if o.buses.contains_key(&input) && o.buses.contains_key(&master) {
                routes.insert(master, input);
            }
        }
    }
    if o.old {
        // The mixer's groups are in the game's master bank, not the car's: the buses the tracks name as parents and the
        // bank does not hold are taken as plain groups (0 dB, no effects) under one master.
        let missing: std::collections::BTreeSet<Id> =
            o.buses.values().filter_map(|b| b.0).filter(|p| !o.buses.contains_key(p)).collect();
        let master =
            missing.iter().copied().find(|id| names.get(id).is_some_and(|n| n == "bus:/")).unwrap_or([0xff; 16]);
        names.insert(master, "bus:/".to_owned());
        for id in missing.into_iter().chain([master]) {
            names.entry(id).or_insert_with(|| "bus:/group".to_owned());
            o.buses.insert(id, ((id != master).then_some(master), 0.0, Vec::new(), Vec::new()));
        }
    }
    let mut bus_ids: Vec<Id> = o.buses.keys().copied().collect();
    bus_ids.sort_unstable();
    let bus_index: HashMap<Id, usize> = bus_ids.iter().enumerate().map(|(k, id)| (*id, k)).collect();
    let mut effect_at = HashMap::new();
    let mut buses = Vec::new();
    for (k, id) in bus_ids.iter().enumerate() {
        let (parent, fader, pre, post) = &o.buses[id];
        let parent = parent.or(routes.get(id).copied()).and_then(|p| bus_index.get(&p).copied());
        let mut chain = |ids: &[Id], post: bool| -> Vec<Effect> {
            let mut out = Vec::new();
            for e in ids {
                let effect = if let Some((kind, params)) = o.effects.get(e) {
                    Effect { kind: *kind, params: params.clone(), automations: Vec::new(), target: None }
                } else if let Some((target, level)) = o.sends.get(e) {
                    let target = bus_index.get(target).copied();
                    Effect { kind: DSP_SEND, params: vec![*level], automations: Vec::new(), target }
                } else {
                    continue;
                };
                effect_at.insert(*e, (k, post, out.len()));
                out.push(effect);
            }
            out
        };
        let (pre, post) = (chain(pre, false), chain(post, true));
        let name = names.get(id).cloned().unwrap_or_default();
        buses.push(Bus { name, parent, volume_db: *fader, automations: Vec::new(), pre, post });
    }
    let mut events = Vec::new();
    for body in &o.events {
        let Some(name) = id_at(body, 0).and_then(|id| names.get(&id)) else { continue };
        let sheets: Vec<_> = o.sheets.iter().filter(|s| body.windows(16).skip(16).any(|w| w == s.0)).collect();
        let automations = automations(&o, &param_index, &sheets);
        // The automations of the event's buses and their effects.
        for (target, list) in &automations {
            if let Some(&k) = bus_index.get(target) {
                let volume = list.iter().filter(|a| a.property == Property::VolumeDb).cloned();
                buses[k].automations.extend(volume);
            } else if let Some(&(k, post, at)) = effect_at.get(target) {
                let effect = if post { &mut buses[k].post[at] } else { &mut buses[k].pre[at] };
                effect.automations.extend(list.iter().filter(|a| matches!(a.property, Property::Effect(_))).cloned());
            }
        }
        let layers = layers(&o, &param_index, &bus_index, &waveforms, &sheets, &automations, &samples)?;
        let fluctuation_length = user_property(body, "fluctuation_length");
        events.push(Event { name: name.clone(), layers, fluctuation_length });
    }
    let params = o.params.into_iter().map(|(_, p)| p).collect();
    Ok(Bank { bytes, samples, params, events, buses })
}

type Sheet = (Id, Id, Vec<(Id, Option<(f32, f32)>)>, Vec<Id>);

/// The trigger ranges at the end of a later layout's `INST` (`at`: a u32 byte length, then the condition), all of which
/// must hold: `range [AND (range [AND (...) END]) END]`, a range being u32 0x11, the parameter's id, u32 flags, f32
/// start and end. Another operator (none in the 9 banks read) is an error, not a guess.
fn trigger_regions(inst: &[u8], at: usize, param_index: &HashMap<Id, usize>) -> Result<Vec<Region>, Error> {
    const RANGE: u32 = 0x11;
    const AND: u32 = 0x1002;
    const END: u32 = 0x30;
    let short = || Error("INST: a short trigger condition".to_owned());
    let len = u32_at(inst, at).ok_or_else(short)? as usize;
    let mut b = inst.get(at + 4..).and_then(|b| b.get(..len)).ok_or_else(short)?;
    let mut regions = Vec::new();
    while !b.is_empty() {
        let size = match u32_at(b, 0).ok_or_else(short)? {
            RANGE => {
                let id = id_at(b, 4).ok_or_else(short)?;
                let (start, end) = f32_at(b, 24).zip(f32_at(b, 28)).ok_or_else(short)?;
                let param = *param_index.get(&id).ok_or(Error("INST: a trigger on an unknown parameter".to_owned()))?;
                regions.push(Region { param, start, end });
                32
            }
            AND | END => 4,
            op => return Err(Error(format!("INST: trigger operator {op:#x} not read"))),
        };
        b = &b[size..];
    }
    Ok(regions)
}

/// The value of the user property `name` in an event's body: its u16 name length and name, then an f32.
fn user_property(body: &[u8], name: &str) -> Option<f32> {
    let mut key = (name.len() as u16).to_le_bytes().to_vec();
    key.extend_from_slice(name.as_bytes());
    let at = body.windows(key.len()).position(|w| w == key)?;
    f32_at(body, at + key.len())
}

/// A point of an automation's curve, and the shape of the way to the next.
#[derive(Debug, Clone, Copy)]
struct Knot {
    at: [f32; 2],
    shape: f32,
    s_curve: bool,
}

/// How far a shape of 1 bends ([`bent`]). FMOD's manual gives its sign alone (over 0 it starts slowly); this is the value at
/// which the fades its editor lays where two recordings overlap, bent by 0.2547 in every bank, have equal power.
const BEND: f32 = 6.92;
/// The straight pieces a bent way between two knots, or one through a map, is drawn in.
const PIECES: usize = 24;

/// How much of the way from one knot's value to the next is done at `t` of the way across.
fn bent(t: f32, shape: f32, s_curve: bool) -> f32 {
    if s_curve {
        let half = |t: f32| 0.5 * bent(2.0 * t, shape, false);
        return if t < 0.5 { half(t) } else { 1.0 - half(1.0 - t) };
    }
    let k = BEND * shape;
    if k.abs() < 1e-3 {
        t
    } else {
        (k * t).exp_m1() / k.exp_m1()
    }
}

/// The curve through `knots` as points to go straight between ([`interpolate`]), their values through `map`. The way goes
/// along the property's own scale, a fader's, and only then through the map: straight between two volumes in dB, a
/// crossfade leaves a hole in its middle.
fn trace(knots: &[Knot], map: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mapped = |x: f32, y: f32| [x, if map.is_empty() { y } else { interpolate(map, y) }];
    let mut points: Vec<_> = knots.first().map(|k| mapped(k.at[0], k.at[1])).into_iter().collect();
    for pair in knots.windows(2) {
        let (Knot { at: [x0, y0], shape, s_curve }, [x1, y1]) = (pair[0], pair[1].at);
        let pieces = if y0 == y1 { 1 } else { PIECES };
        points.extend((1..=pieces).map(|k| {
            let t = k as f32 / pieces as f32;
            mapped(x0 + (x1 - x0) * t, y0 + (y1 - y0) * bent(t, shape, s_curve))
        }));
    }
    points
}

/// Each automation of an event's sheets, by its target.
fn automations(o: &Objects, param_index: &HashMap<Id, usize>, sheets: &[&Sheet]) -> HashMap<Id, Vec<Automation>> {
    let mut out: HashMap<Id, Vec<Automation>> = HashMap::new();
    for (_, param, _, list) in sheets {
        let Some(&param) = param_index.get(param) else { continue };
        for a in list {
            let (Some((target, curve)), Some((property, map))) = (o.automations.get(a), o.automated.get(a)) else {
                continue;
            };
            let property = match *property {
                VOLUME => Property::VolumeDb,
                PITCH => Property::Semitones,
                INSTRUMENT_VOLUME => Property::Gain,
                p if p >= EFFECT_PARAM => Property::Effect(p - EFFECT_PARAM),
                _ => continue,
            };
            let map = o.maps.get(map).map_or(&[][..], Vec::as_slice);
            let points = o.curves.get(curve).map_or(Vec::new(), |knots| trace(knots, map));
            out.entry(*target).or_default().push(Automation { param, property, points });
        }
    }
    out
}

/// The layers of an event with sheets `sheets` and automations `automations`.
fn layers(
    o: &Objects,
    param_index: &HashMap<Id, usize>,
    bus_index: &HashMap<Id, usize>,
    waveforms: &HashMap<Id, usize>,
    sheets: &[&Sheet],
    automations: &HashMap<Id, Vec<Automation>>,
    samples: &[Sample],
) -> Result<Vec<Layer>, Error> {
    let mut out: Vec<(Id, Layer)> = Vec::new();
    for (_, param, placed, _) in sheets {
        let Some(&param) = param_index.get(param) else { continue };
        for &(id, range) in placed {
            let region = range.map(|(start, end)| Region { param, start, end });
            if let Some((_, layer)) = out.iter_mut().find(|(i, _)| *i == id) {
                layer.regions.extend(region);
                continue;
            }
            let Some((parts, inst, multi)) = o.instruments.get(&id) else { continue };
            let played: Vec<Id> = if *multi {
                parts.iter().filter_map(|p| o.instruments.get(p)).filter(|(_, _, m)| !m).map(|(w, _, _)| w[0]).collect()
            } else {
                parts.clone()
            };
            let sample_list: Vec<usize> =
                played.iter().filter_map(|w| waveforms.get(w).copied()).filter(|&k| k < samples.len()).collect();
            if sample_list.is_empty() {
                continue;
            }
            let short = || Error("INST: short".to_owned());
            let auto_pitch = param_index.get(&id_at(inst, 53 + o.shift).ok_or_else(short)?).map(|&param| AutoPitch {
                param,
                reference: f32_at(inst, 69 + o.shift).unwrap_or(1.0),
                min: f32_at(inst, 73 + o.shift).unwrap_or(0.0),
            });
            let track = id_at(inst, 83 + o.shift);
            let regions = match region {
                Some(region) => vec![region],
                None => trigger_regions(inst, TRIGGERS + o.shift, param_index)?,
            };
            let mut layer = Layer {
                samples: sample_list,
                regions,
                auto_pitch,
                volume_db: f32_at(inst, 16).ok_or_else(short)?,
                semitones: f32_at(inst, 20).ok_or_else(short)?,
                loop_count: u32_at(inst, 24).ok_or_else(short)? as i32,
                probability: f32_at(inst, 33 + o.shift).ok_or_else(short)?,
                automations: automations.get(&id).cloned().unwrap_or_default(),
                bus: track.and_then(|t| bus_index.get(&t).copied()),
            };
            // The pitch automations of the tracks above it, up to the event's master track.
            let mut track = track;
            for _ in 0..16 {
                let Some(t) = track else { break };
                let Some((parent, ..)) = o.buses.get(&t) else { break };
                let pitch = automations.get(&t).into_iter().flatten().filter(|a| a.property == Property::Semitones);
                layer.automations.extend(pitch.cloned());
                track = *parent;
            }
            out.push((id, layer));
        }
    }
    Ok(out.into_iter().map(|(_, l)| l).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_is_linear_and_held_at_the_ends() {
        let points = [[1000.0, 0.0], [2000.0, 1.0]];
        assert_eq!([0.0, 1000.0, 1500.0, 2000.0, 9000.0].map(|x| interpolate(&points, x)), [0.0, 0.0, 0.5, 1.0, 1.0]);
        assert_eq!(interpolate(&[], 1.0), 0.0);
    }

    #[test]
    fn a_crossfade_keeps_its_power_and_a_bend_starts_slowly_or_fast() {
        let (out, into) = (|t| 1.0 - bent(t, 0.254_718_93, false), |t| bent(t, -0.254_718_93, false));
        assert!((out(0.5) - 0.5f32.sqrt()).abs() < 2e-3 && (into(0.5) - 0.5f32.sqrt()).abs() < 2e-3);
        for t in [0.1, 0.3, 0.7, 0.9] {
            let power: f32 = out(t) * out(t) + into(t) * into(t);
            assert!((power - 1.0).abs() < 0.06, "at {t}: {power}");
        }
        assert!(bent(0.5, 1.0, false) < 0.05 && bent(0.5, -1.0, false) > 0.95 && bent(0.3, 0.0, false) == 0.3);
        for shape in [-1.0, 0.0, 0.5] {
            for s_curve in [false, true] {
                assert_eq!([0.0, 1.0].map(|t| bent(t, shape, s_curve)), [0.0, 1.0]);
            }
        }
        assert!((bent(0.5, 0.5, true) - 0.5).abs() < 1e-6 && bent(0.25, 0.5, true) < 0.25);
    }

    #[test]
    fn a_volume_curve_goes_along_the_fader() {
        let fader = [[-42.0, -80.0], [-32.0, -40.0], [-20.0, -20.0], [-10.0, -10.0], [10.0, 10.0]];
        let knot = |x, y| Knot { at: [x, y], shape: 0.0, s_curve: false };
        let points = trace(&[knot(0.0, 0.0), knot(1.0, -42.0), knot(2.0, -42.0)], &fader);
        assert!((interpolate(&points, 0.5) + 21.0).abs() < 1.0, "half way down the fader is -21, not -40 dB");
        assert_eq!([0.0, 1.0, 1.5, 3.0].map(|x| interpolate(&points, x)), [0.0, -80.0, -80.0, -80.0]);
        assert!(trace(&[], &fader).is_empty());
        assert_eq!(trace(&[knot(0.0, 0.25)], &[]), [[0.0, 0.25]]);
    }

    /// A minimal valid FSB5: version 1, one PCM sample `"s"` of 16 bytes.
    fn fsb5_file() -> Vec<u8> {
        let mut b = b"FSB5".to_vec();
        for w in [1u32, 1, 8, 6, 16, PCM16] {
            b.extend_from_slice(&w.to_le_bytes());
        }
        b.resize(0x3c, 0);
        // Rate index 8 (44100), one channel, offset 0, 100 frames, no extra chunks.
        let bits = 16u64 | (100 << 34);
        b.extend_from_slice(&bits.to_le_bytes());
        // The name table: one offset word, then `"s\0"`.
        b.extend_from_slice(&4u32.to_le_bytes());
        b.extend_from_slice(b"s\0");
        b.extend_from_slice(&[0u8; 16]);
        b
    }

    #[test]
    fn guids_name_the_events_without_the_car_folder() {
        let names = guids(
            "{caedb890-def4-45f2-b4c2-f5ea3804b408} event:/cars/R2/backfire_ext\n{08f6ba78-f576-4f9f-a232-47657d5fec19} bus:/\nnot a line\n",
        );
        let id = [0x90, 0xb8, 0xed, 0xca, 0xf4, 0xde, 0xf2, 0x45, 0xb4, 0xc2, 0xf5, 0xea, 0x38, 0x04, 0xb4, 0x08];
        assert_eq!(names.get(&id).map(String::as_str), Some("event:/backfire_ext"));
        assert_eq!(names.len(), 2);
        assert_eq!(strings(b"{caedb890-def4-45f2-b4c2-f5ea3804b408} event:/e").unwrap().len(), 1);
    }

    /// The Assetto Corsa cars' banks of `AC_ROOT` (a `sfx/<car>.bank` and `GUIDs.txt` each) read: the older layout,
    /// engine events with recordings over `rpms`, recordings in a codec the player decodes.
    #[test]
    fn every_ac_bank_reads() {
        let Some(root) = std::env::var_os("AC_ROOT") else {
            eprintln!("skipping: AC_ROOT not set");
            return;
        };
        let cars = std::path::Path::new(&root).join("content/cars");
        let mut read = 0;
        for car in std::fs::read_dir(&cars).unwrap().flatten() {
            let sfx = car.path().join("sfx");
            let Ok(guids) = std::fs::read(sfx.join("GUIDs.txt")) else { continue };
            let folder = car.file_name().to_string_lossy().to_lowercase();
            let Some(bank) = std::fs::read_dir(&sfx).unwrap().flatten().map(|e| e.path()).find(|p| {
                p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == format!("{folder}.bank"))
            }) else {
                continue;
            };
            let name = bank.display();
            let parsed = match parse(std::fs::read(&bank).unwrap(), &guids) {
                Ok(parsed) => parsed,
                Err(e) => {
                    eprintln!("{name}: not read: {e}");
                    continue;
                }
            };
            match parsed.playable() {
                Ok(()) => {
                    read += 1;
                    assert!(parsed.params.iter().any(|p| p.name == "rpms"), "{name}: no rpms");
                }
                Err(e) => eprintln!("{name}: {e}"),
            }
            // The two the notes measure.
            if ["r2_ford_fiesta_2020", "hdt_wdt_toyota_yaris_wrc"].contains(&folder.as_str()) {
                assert_eq!(parsed.playable(), Ok(()), "{name}");
            }
        }
        eprintln!("{read} AC banks read");
        assert!(read > 0 || std::fs::read_dir(&cars).unwrap().count() == 0, "no AC bank read");
    }

    /// A minimal valid strings bank: one nameless id.
    fn strings_file() -> Vec<u8> {
        let mut body = vec![0u8; 4];
        // The node list: one root node (no piece, no children).
        body.extend_from_slice(&[3, 0, 8, 0, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0]);
        // The id list: one zero id.
        body.extend_from_slice(&[3, 0, 16, 0]);
        body.extend_from_slice(&[0u8; 16]);
        // An empty pool, one id, its leaf at node 0.
        body.extend_from_slice(&[0, 0, 1, 0, 0, 0, 0]);
        let mut out = b"STDT".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    /// `levels` nested `LIST` chunks around an empty chunk, built outside-in.
    fn nested_lists(levels: usize) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0FEV ".to_vec();
        b.resize(12 + 12 * levels + 8, 0);
        for k in 0..levels {
            let at = 12 + 12 * k;
            b[at..at + 4].copy_from_slice(b"LIST");
            let body = (12 * (levels - k)) as u32;
            b[at + 4..at + 8].copy_from_slice(&body.to_le_bytes());
        }
        b[12 + 12 * levels..][..4].copy_from_slice(b"CHNK");
        b
    }

    #[test]
    fn synthetic_fsb5_and_strings_bank_read() {
        let samples = fsb5(&fsb5_file()).unwrap();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].name, "s");
        assert_eq!((samples[0].rate, samples[0].channels, samples[0].frames), (44100, 1, 100));
        assert_eq!((samples[0].codec, samples[0].data.len()), (PCM16, 16));
        let names = strings(&strings_file()).unwrap();
        assert_eq!(names.get(&[0u8; 16]).map(String::as_str), Some(""));
        assert_eq!(names.len(), 1);
    }

    #[test]
    fn vorbis_intra_layers_multiply_the_channels() {
        let mut fsb = fsb5_file();
        fsb[0x3c] |= 1;
        // A type-14 chunk of 4 bytes: 4 layers.
        fsb.splice(0x44..0x44, [8u8, 0, 0, 28, 4, 0, 0, 0]);
        fsb[12..16].copy_from_slice(&16u32.to_le_bytes());
        assert_eq!(fsb5(&fsb).unwrap()[0].channels, 4);
        fsb[0x48] = 0;
        assert!(fsb5(&fsb).is_err());
    }

    #[test]
    fn damaged_fsb5_and_strings_bank_never_panic() {
        let fsb = fsb5_file();
        crate::damage::never_panics(&fsb, &[0, 0x7f, 0xff], |b| {
            let _ = fsb5(b);
        });
        let bank = strings_file();
        crate::damage::never_panics(&bank, &[0, 0x7f, 0xff], |b| {
            let _ = strings(b);
        });
    }

    #[test]
    fn strings_bank_parent_cycle_is_an_error() {
        let mut bad = strings_file();
        // The node is its own child (first 0, one child): the old walk looped forever.
        bad[12..16].copy_from_slice(&[0, 0, 0, 1]);
        assert!(strings(&bad).is_err());
    }

    #[test]
    fn fsb5_rejects_empty_chunks_zero_rates_and_inverted_offsets() {
        // A size-0 type-1 chunk has no byte to read the channel count from.
        let mut bad = fsb5_file();
        bad[0x3c] |= 1;
        bad.splice(0x44..0x44, [0u8, 0, 0, 2]);
        bad[12..16].copy_from_slice(&12u32.to_le_bytes());
        assert!(fsb5(&bad).is_err());
        // A type-2 chunk setting the rate to 0.
        let mut bad = fsb5_file();
        bad[0x3c] |= 1;
        bad.splice(0x44..0x44, [0u8, 0, 0, 4, 0, 0, 0, 0]);
        bad[12..16].copy_from_slice(&16u32.to_le_bytes());
        assert!(fsb5(&bad).is_err());
        // Two samples with decreasing offsets: an inverted range, which passed the length check.
        let mut bad = b"FSB5".to_vec();
        for w in [1u32, 2, 16, 12, 16, PCM16] {
            bad.extend_from_slice(&w.to_le_bytes());
        }
        bad.resize(0x3c, 0);
        bad.extend_from_slice(&(16u64 | (1 << 7) | (100 << 34)).to_le_bytes());
        bad.extend_from_slice(&(16u64 | (100 << 34)).to_le_bytes());
        bad.extend_from_slice(&8u32.to_le_bytes());
        bad.extend_from_slice(&10u32.to_le_bytes());
        bad.extend_from_slice(b"a\0b\0");
        bad.extend_from_slice(&[0u8; 16]);
        assert!(fsb5(&bad).is_err());
        // A huge sample count is an error, not a huge allocation.
        let mut bad = fsb5_file();
        bad[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(fsb5(&bad).is_err());
    }

    #[test]
    fn deeply_nested_lists_are_an_error() {
        assert!(parse(nested_lists(100_000), &strings_file()).is_err());
    }

    #[test]
    fn lists_count_twice_plus_one() {
        let b = [5, 0, 2, 0, 1, 2, 3, 4, 9];
        let (items, next) = list_at(&b, 0).unwrap();
        assert_eq!(items, [&[1, 2][..], &[3, 4][..]]);
        assert_eq!(next, 8);
        assert_eq!(list_at(&[1, 0, 8, 0], 0).unwrap(), (Vec::new(), 4));
    }

    /// The community banks of `RBR_FMOD_BANKS` (a folder, searched below) read as RSF's do, both layouts.
    #[test]
    fn every_community_bank_reads() {
        let Some(root) = std::env::var_os("RBR_FMOD_BANKS") else {
            eprintln!("skipping: RBR_FMOD_BANKS not set");
            return;
        };
        let (mut dirs, mut read) = (vec![std::path::PathBuf::from(root)], 0);
        while let Some(dir) = dirs.pop() {
            read += banks_read(&dir);
            dirs.extend(std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()));
        }
        assert!(read > 0, "no banks");
        eprintln!("{read} banks");
    }

    #[test]
    fn trigger_conditions_are_the_ranges_joined_by_and() {
        let params: HashMap<Id, usize> = [([1; 16], 0), ([2; 16], 1)].into();
        let range = |id: u8, start: f32, end: f32| {
            let mut b = 0x11u32.to_le_bytes().to_vec();
            b.extend([id; 16]);
            b.extend(0x5220u32.to_le_bytes());
            b.extend(start.to_le_bytes());
            b.extend(end.to_le_bytes());
            b
        };
        let inst = |parts: &[Vec<u8>]| {
            let body = parts.concat();
            [(body.len() as u32).to_le_bytes().to_vec(), body].concat()
        };
        let word = |w: u32| w.to_le_bytes().to_vec();
        let read = |b: &[u8]| trigger_regions(b, 0, &params);
        let both = inst(&[range(1, 1200.0, 8577.0), word(0x1002), range(2, 0.0, 1.0), word(0x30)]);
        let regions: Vec<_> = read(&both).unwrap().iter().map(|r| (r.param, r.start, r.end)).collect();
        assert_eq!(regions, [(0, 1200.0, 8577.0), (1, 0.0, 1.0)]);
        assert!(read(&inst(&[])).unwrap().is_empty());
        // Another operator, an unknown parameter and a cut condition are errors.
        assert!(read(&inst(&[range(1, 0.0, 1.0), word(0x1003), range(2, 0.0, 1.0), word(0x30)])).is_err());
        assert!(read(&inst(&[range(3, 0.0, 1.0)])).is_err());
        for cut in 0..both.len() {
            assert!(read(&both[..cut]).is_err());
        }
    }

    /// Every bank of `RBR_RSF`'s `AudioFMOD/` reads: plain banks, PCM or Vorbis samples (with a setup CRC), and an engine
    /// event inside and outside whose layers play recordings of the bank, their effects of the DSP types listed here.
    #[test]
    fn every_rsf_bank_reads() {
        let Some(root) = std::env::var_os("RBR_RSF") else {
            eprintln!("skipping: RBR_RSF not set");
            return;
        };
        let dir = std::path::Path::new(&root).join("AudioFMOD");
        let read = banks_read(&dir);
        assert!(read > 0, "no banks in {}", dir.display());
        eprintln!("{read} banks");
    }

    /// Reads and checks every bank of `dir`: how many.
    fn banks_read(dir: &std::path::Path) -> usize {
        let mut read = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let Some(stem) = name.strip_suffix(".bank").filter(|s| !s.ends_with(".strings")) else { continue };
            let strings = std::fs::read(dir.join(format!("{stem}.strings.bank"))).unwrap();
            let bank = parse(std::fs::read(&path).unwrap(), &strings).unwrap_or_else(|e| panic!("{name}: {e}"));
            for s in &bank.samples {
                assert!([PCM16, VORBIS].contains(&s.codec), "{name} {}: codec {}", s.name, s.codec);
                assert!(s.vorbis_crc.is_some() == (s.codec == VORBIS) && !s.data.is_empty(), "{name} {}", s.name);
            }
            // Loop counts and trigger chances in range, and every layer placed on a parameter.
            for e in &bank.events {
                for l in &e.layers {
                    assert!(!l.regions.is_empty(), "{name} {}: a layer without a region", e.name);
                    assert!((-1..=16).contains(&l.loop_count), "{name} {}: loop {}", e.name, l.loop_count);
                    assert!(l.probability > 0.0 && l.probability <= 100.0, "{name} {}: {}", e.name, l.probability);
                }
            }
            for event in ["event:/engine_int", "event:/engine_ext"] {
                let e = bank.event(event).unwrap_or_else(|| panic!("{name}: no {event}"));
                assert!(e.layers.len() >= 2, "{name} {event}: {} layers", e.layers.len());
                let rpm = e.layers.iter().filter(|l| l.regions.iter().any(|r| bank.params[r.param].name == "rpms"));
                assert!(rpm.count() >= 2, "{name} {event}: no rpm layers");
                let kinds = [
                    DSP_SEND,
                    DSP_LOWPASS,
                    DSP_HIGHPASS,
                    DSP_FADER,
                    DSP_DISTORTION,
                    DSP_PARAMEQ,
                    DSP_COMPRESSOR,
                    DSP_SFXREVERB,
                    DSP_LOWPASS_SIMPLE,
                    DSP_HIGHPASS_SIMPLE,
                    DSP_PAN,
                    DSP_THREE_EQ,
                    DSP_LOUDNESS_METER,
                    DSP_CONVOLUTION_REVERB,
                    DSP_CHANNEL_MIX,
                    DSP_MULTIBAND_EQ,
                ];
                for l in &e.layers {
                    let mut bus = l.bus;
                    let mut depth = 0;
                    while let Some(b) = bus {
                        for f in bank.buses[b].pre.iter().chain(&bank.buses[b].post) {
                            assert!(kinds.contains(&f.kind), "{name} {event}: DSP type {}", f.kind);
                        }
                        bus = bank.buses[b].parent;
                        depth += 1;
                        assert!(depth < 32, "{name} {event}: a bus loop");
                    }
                    // Every layer reaches the mixer's master bus.
                    let master = bank.buses.iter().position(|b| b.name == "bus:/");
                    assert!(depth >= 3 && master.is_some(), "{name} {event}: {depth} buses");
                }
            }
            // The fluctuation lengths the daemon reads (`NgpFmodDaemon.exe` 0x409ab0): on the two engine events and
            // the transmission of every bank.
            for event in ["event:/engine_int", "event:/engine_ext", "event:/transmission"] {
                let length = bank.event(event).and_then(|e| e.fluctuation_length);
                assert!(length.is_some_and(|l| (0.0..=2.0).contains(&l)), "{name} {event}: {length:?}");
            }
            read += 1;
        }
        read
    }
}
