//! The backend's mixer: plays the voice commands into stereo frames at the output rate, without a device (the
//! device output is `crate::device`, an offline render calls [`Mixer::render`] itself). It streams the granular
//! engine through `MixScale` ([`crate::engine::mix_scale`]) and `E30Engine::Vf08`'s filter, plays its
//! two reflections ([`crate::reflections`]), loops the whine, turbo, tyre, wind and siren samples at
//! their pitch, synthesises the rain, plays the one-shots, and plays the speech voice's queue.
//!
//! The car's voices take the distance gain of the distances the original sets on each (DirectSound's default rolloff,
//! [`distance_gain`]; the tyre loops the software 3D path's [`software_gain`]; the 2D whine and wetness none) and
//! their side from where the car is from the camera ([`Command::Listener`]). The engine takes `E30Engine::Vf08`'s
//! one-pole filter ([`engine_filter`]). The speech queue is `SOUND::CSpeech`'s (ours: unbounded, the original's has 10 entries), placed by priority
//! as `SpInsert` does ([`speech_slot`]), with the pause [`Command::SpeechGap`] gives after each word.
//!
//! Ours, not traced (rbr-recomp `notes/sound.md` 4.3): the sample voices' band-limited interpolation ([`voices::interpolate`],
//! standing for DirectSound's resampler), gains move to a new value over about 10 ms instead of at once, the sides
//! are a plain balance (not DirectSound's 3D panning), and at most [`MAX_RANGED`] ranged impacts play at once,
//! [`RANGED_SPACING`] apart. Speech plays at gain 1. The mix takes a fixed master gain ([`HEADROOM`]) and goes
//! through a look-ahead limiter ([`limiter`]) instead of a hard clamp. The one-shots ask for a place under the
//! limit of [`SOUND_LIMIT`] sounds (ours 32, the original's 16). For a cleaner sound (ours, not the
//! original's): loops cross their seam with a fade ([`voices::seamless`]), one-shots fade in and out at their edges
//! and when stopped, the gravel hits, squeaks, rattles and impacts vary a little in pitch and gain
//! ([`VARIATION`]), and in the car the voices 1.02 means to low-pass take its filter ([`CABIN_CUTOFF`]).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use rbr_formats::fmod::Bus;

use crate::data::{CarBank, Distances, Wave};
use crate::engine::{mix_gain, mix_scale, Engine, Rng};
use crate::extras::{self, Bus as ExtraBus, Extra, Heard};
use crate::fmod::LoopWaves;
use crate::places::Source;
use crate::reflections::Reflections;
use crate::voice::{Command, Loop, Material, Repeat, Shot, Speech, WheelLoop};
use crate::world::{distance_gain, DEFAULT_MAX_DISTANCE};

mod around;
mod cabin;
mod cuts;
mod dsp;
mod fmod_mix;
mod intercom;
mod limiter;
mod open;
mod rain;
pub(crate) mod stage;
mod struck;
pub(crate) mod voices;

use around::Around;
use cabin::{Cabin, Knock};
use cuts::Cuts;
pub(crate) use fmod_mix::fmod_loudness;
use fmod_mix::Tree;
use intercom::Intercom;
use limiter::Limiter;
use open::Open;
use rain::Rain;
pub use stage::Listening;
use stage::Stage;
use voices::{at_rms, balance, seamless, Family, Gain, LoopVoice, OnePole, Playing, WheelTyres};

/// The 16-bit range the samples are in.
pub(crate) const FULL_SCALE: f32 = 32768.0;
/// The engine's filter in the car (`E30Engine::Vf08` 0x4ced95: `E32Flt::SetCoef(400, 44100)`, then `Run` at 2).
const INSIDE_CUTOFF: f32 = 400.0;
/// Ours, for a rally car's bare cabin instead of 1.02's 400 Hz alone (which leaves the engine as heard through a
/// road car's doors): the 400 Hz low-pass at [`INSIDE_LOW_GAIN`] for the body's boom, plus the engine through a
/// [`CABIN_BRIGHT_CUTOFF`] low-pass at [`INSIDE_BRIGHT_GAIN`] for the induction and exhaust rasp. The gains keep the
/// in-car engine's level on the tanner drive.
const INSIDE_LOW_GAIN: f32 = 1.1;
const CABIN_BRIGHT_CUTOFF: f32 = 5000.0;
const INSIDE_BRIGHT_GAIN: f32 = 0.9;
/// Outside, above this rpm the engine gets its low-passed self (at `Car%d_LowShelfFrequency`) mixed in at
/// `(rpm - 2500) * 0.0004 * 2` (0x4cee35-0x4cee61: 0x734d7c, 0x731d08, 0x72ad94).
const OUTSIDE_LOW_RPM: f32 = 2500.0;
const OUTSIDE_LOW_PER_RPM: f32 = 0.0004 * 2.0;
/// The in-car low-pass of the squeaks, bottoming, driveshaft clunks and the tyres' rolling loops (`E31Mgr::M4870`
/// 0x4d4870: `SetRate(1000)` with the in-car flag set and the skid flag clear; 1.02 also sets it on the gravel hits).
/// 1.02 sets it but runs it only on software-mixed voices, so on DirectSound nothing is filtered (`notes/sound.md`);
/// ours runs it, so in the car the tyres' roar and the body's knocks come through the floor, and (ours) the wind
/// through the cabin; the stones take [`STONE_CUTOFF`] instead.
const CABIN_CUTOFF: f32 = 1000.0;
/// In the car the stones (the gravel hits) ring the bare shell instead (ours): a [`STONE_CUTOFF`] low-pass that
/// keeps their crack but takes off the hiss, at [`STONE_GAIN`] so the shower of them stays under the engine.
const STONE_CUTOFF: f32 = 2500.0;
const STONE_GAIN: f32 = 0.6;
/// In the rally cabin (`crate::cabin`) the blow-off and the dog rings come through the floor too: the samples are as heard
/// beside the car. The exhaust's pops and the gear changes are the cabin's own hits ([`Mixer::knock`]).
const THROUGH_FLOOR: f32 = 900.0;
/// In the car the verge's loops (`crate::verge`) come through the shell duller than the stones, a [`VERGE_CUTOFF`]
/// low-pass at [`VERGE_GAIN`] (ours): they are hiss (the patter has 78 % of its energy above 5 kHz), of which the
/// stones' filter left 14 to 18 % above 5 kHz and this one 7 to 9 %; the cabin's 1 kHz filter without the gain left
/// them 21 to 29 dB under the mix, not to be heard.
const VERGE_CUTOFF: f32 = 1200.0;
const VERGE_GAIN: f32 = 3.5;
/// Time constant of the gain moves, seconds (ours).
pub(crate) const GAIN_TIME: f32 = 0.01;
/// The RMS the tyre loops are brought to (ours, -12 dBFS): the retail loops lie 7 dB apart (tarmac rolling -14.9
/// dBFS, tarmac skid -7.9), so each change of skid state or surface jumped by as much on top of the level model.
const SURFACE_RMS: f32 = 0.251 * FULL_SCALE;
/// The tyre loops' gain is the model's to this power (ours): the level model triples a wheel's gain from tarmac to
/// gravel (+9 dB at once on the Lancer drive leaving the road); the curve halves that in dB, and [`TYRE_TRIM`] (-5 dB)
/// puts the tarmac roll back about where it was and full gravel under the engine instead of 5 dB over it. The 2: a
/// surface's two voices play at their own shares (`tyre::Tyres::step`), where 1.02 plays both at the first's and so
/// doubles a one-material surface's loop; the 2 keeps that level exactly, and a mixed surface's two loops come to the
/// same power.
const TYRE_CURVE: f32 = 0.5;
const TYRE_TRIM: f32 = 2.0 * 0.56;
/// The share of the way to a new tyre pitch one step's command moves ([`TYRE_TIME`] over 7 ms steps).
const TYRE_PITCH_STEP: f32 = 0.07;
/// Time constant of the tyre loops' and the rumble's gain moves and of the tyre pitch, seconds (ours): a change of
/// surface or skid state, or a wheel leaving the ground, fades over about [`TYRE_TIME`] three times instead of
/// cutting.
const TYRE_TIME: f32 = 0.1;
/// The sounds the original's mixer plays at once (`E30DXMixer +0x440`: `Vf04` 0x4cfdca sets 16 when the option
/// `Set440` 0x4cf360 gives is 0). `Vf48` (0x4cf940) and `Vf4c` (0x4cf840) hand a new sound the silent stand-in
/// (`+0x40`, which `E32Factory::Make3` 0x4db570 deletes) once `[+0x280]+0x106f8` reaches it; `E31Master::Vf08`
/// (0x4d4980) recounts the sounds playing once a frame, so every request in a frame sees the same count. On XP with
/// hardware voices every sound played; on current systems the original refuses most one-shots (`notes/sound.md`).
/// Ours is 32, so the stones and pops play much as they did with hardware voices (at 16 about two in three were
/// refused) while a crash still cannot pile up sounds without end.
pub const SOUND_LIMIT: usize = 32;
/// The race's sounds that always count. The harness's live list (`notes/verification.md` "Plugin", `RBR_POPS`) has 11 (the base
/// object, the mono and stereo Ogg streams, the turbo, the four tyres, the transmission, the two reflections and the
/// exhaust, less the one the count leaves out), but 9 is what gives each caller the original's made and refused
/// counts at 60 frames a second (rbr-recomp `notes/sound.md` 2.5); the two are open.
const RACE_SOUNDS: usize = 9;

/// The mix's master gain (ours): every retail sample is normalised to full scale and the original sums its voices
/// past it. 0.8 matched the original's level on the tanner drive (rbr-recomp `notes/sound.md` 2.6), clipping 2-3% of
/// its samples; at 0.5 (about 4 dB down) the [`limiter`] leaves about four in five samples untouched there and takes
/// more than 3 dB off under 3% of them, where at 0.8 it worked nearly all the time and pumped.
pub(crate) const HEADROOM: f32 = 0.5;
/// Above this the output bends smoothly toward 1 instead of clipping (ours).
const KNEE: f32 = 0.8;
/// The extras' one-shots playing at once at most (ours, `crate::extras`): a new one past it is skipped. They are
/// counted apart from the retail one-shots, whose places under [`SOUND_LIMIT`] they leave alone.
const EXTRA_SHOTS: usize = 8;
/// The most a repeated hit's pitch and gain stray from what the model asks, as a share (ours: the same sample at the
/// same pitch many times a second sounds mechanical).
const VARIATION: [f32; 2] = [0.04, 0.15];

/// An FMOD bank's loops, recordings and mixing tree, built before taking the mixer lock (building the tree
/// runs every bus's effects and allocates the reverb buffers) so the audio callback never waits on it. Swapped
/// in under the lock with [`Mixer::swap_fmod`]; the old one drops after the lock is released.
pub(crate) struct PreparedFmod {
    loops: Vec<(LoopVoice, usize)>,
    waves: Vec<Arc<Wave>>,
    tree: Tree,
}

/// The last stage after the [`limiter`] (ours): linear up to [`KNEE`], then a tanh curve that never passes 1.
pub(crate) fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh())
    }
}

/// `E30Engine::Vf08`'s (0x4cebc0) filter on one engine sample after `MixScale`, the filter tuned as the camera
/// asks: in the car the low-passed sample (ours: with the bright cabin path, [`INSIDE_LOW_GAIN`]); outside the sample plus its low-passed self at
/// `low` ([`OUTSIDE_LOW_PER_RPM`] above [`OUTSIDE_LOW_RPM`]), untouched below (`E32Flt::Mix` is not called, so the
/// filter's state stands still). The replay's and the TV cameras' branch (a cutoff of `22050 - d * 21500` from a
/// direction product `d`, else 450 Hz mixed in at 2) is not modelled: those play as outside.
fn engine_filter(filter: &mut OnePole, bright: &mut OnePole, s: f32, inside: bool, low: f32) -> f32 {
    if inside {
        filter.run(s) * INSIDE_LOW_GAIN + bright.run(s) * INSIDE_BRIGHT_GAIN
    } else if low > 0.0 {
        s + filter.run(s) * low
    } else {
        s
    }
}

/// The sample banks the one-shots and the speech pick from.
#[derive(Debug, Clone, Default)]
struct Banks {
    blow_off: Vec<Arc<Wave>>,
    gear_changes: Vec<Arc<Wave>>,
    offroad: Vec<Arc<Wave>>,
    ranged: Vec<Arc<Wave>>,
    crash: [Vec<Arc<Wave>>; 4],
    screams: Vec<Arc<Wave>>,
    go: Vec<Arc<Wave>>,
    birds: Vec<Arc<Wave>>,
    bird_hit: Vec<Arc<Wave>>,
    grus: Vec<Arc<Wave>>,
    /// Ours: the gravel hits heard in the car (`data::CarBank::grus_inside`), empty but in our set.
    grus_inside: Vec<Arc<Wave>>,
    squeaks: Vec<Arc<Wave>>,
    bottomings: Vec<Arc<Wave>>,
    drive_shafts: Vec<Arc<Wave>>,
    exhaust_pops: Vec<Arc<Wave>>,
    pops: Vec<Arc<Wave>>,
    bangs: Vec<Arc<Wave>>,
    fire: Vec<Arc<Wave>>,
    ignition: Vec<Arc<Wave>>,
    dog_rings: Vec<Arc<Wave>>,
    wiper: Vec<Arc<Wave>>,
    /// Ours: the embedded wiper strokes on wet and dry glass (`data::GlassBank`).
    wiper_wet: Vec<Arc<Wave>>,
    wiper_dry: Vec<Arc<Wave>>,
    surfaces: HashMap<(Material, bool), Arc<Wave>>,
    numbers: Vec<Arc<Wave>>,
    damage: Vec<Arc<Wave>>,
    /// A co-driver mod's voice (`Speech::Sample`).
    voice: Vec<Arc<Wave>>,
    /// The rally school's English samples by id (`Speech::School`), empty until [`Mixer::swap_school`].
    school: HashMap<u32, Arc<Wave>>,
}

fn shared(waves: &[Wave]) -> Vec<Arc<Wave>> {
    waves.iter().cloned().map(Arc::new).collect()
}

/// Which distances a car voice takes from the camera. Each is what the original sets on the voice after creating it
/// (`E30DXSound::Vf48` 0x4d21e0 creates the DirectSound buffer after the voice reset 0x4dcbf0, whose `+0x74` 10 and
/// `+0x78` 1 reach no buffer, so a voice nobody sets keeps DirectSound's defaults: [`DEFAULT_DISTANCES`]).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    /// The engine stream (`E30Engine::Vf04` 0x4cf220: `+0x78` `SOUNDDEF::EXHAUST` min, then `+0x74` its max).
    Exhaust,
    /// The turbo stream (`CDXTurbo` 0x4d3bf4: flags 0x98, 3D, no distance call): DirectSound's defaults.
    Turbo,
    /// The blow-off valve (`E31Turbo::M3cb0` 0x4d3d2c: `+0x78` 2, then `+0x74` 40).
    BlowOff,
    /// A wheel's surface loops on the software path ([`software_gain`]).
    Tire,
    Ranged,
    /// The off-road rattles' own distances (`Mce10`: 10 to 20 m as called).
    Offroad,
    ExhaustPop,
    /// The gravel hits' (`M7330`: 1 to 10 m as called), the fire's (`Md1c0`: min 20 m) and DirectSound's defaults (1 m
    /// and 1e9 m: the squeaks, the bottoming and the driveshaft clunks).
    Grus,
    Fire,
    /// The ignition's (`Vf54`: `+0x78` 1, then `+0x78` 10) and the broken cooler's (`Md2b0`: `+0x78` 1, then 5): the
    /// min both.
    Ignition,
    Cooler,
    Default,
    /// A 2D voice, no distance gain: the gear and diff whine (`CDXTransmission` 0x4d2fe0, 0x4d3260: flags 0x200 and
    /// 0x90, no `CTRL3D`; they play in the car only) and the wetness on the software path.
    Flat,
}

/// The blow-off valve's distances (`+0x78` 2, then `+0x74` 40, as called).
const BLOW_OFF_DISTANCES: (f32, f32) = (2.0, 40.0);
/// The tyre loops' distances on the software path (`CTireSnd::M6cb0` 0x4d6cb0: `+0x78` 10, then `+0x74` 40 on each
/// wheel's two surface voices), which `E30MixerBase::Mce250` reads from the voice's own fields (`+0x80` min, `+0x7c`
/// max), so 1.02 and NGP play them alike. The hardware path (`M69a0` 0x4d69a0, 0x21 or more free hardware channels)
/// sets 2 and 10 m instead and plays them through DirectSound 3D: not modelled.
const TIRE_DISTANCES: (f32, f32) = (10.0, 40.0);
/// `M7ea0` (0x4d7f28) renders a wheel's loops at `Mce250`'s gain times 0.7 (0x72f674).
const SOFTWARE_TIRE_SCALE: f32 = 0.7;

/// `E30MixerBase::Mce250`'s (0x4ce250) gain of a voice at `distance`: its own volume up to `min`, falling linearly to
/// its outside volume (0 on every retail voice, `SOUNDDEF OutsideVolume`) at `max`, the outside volume past it.
pub fn software_gain(distance: f32, (min, max): (f32, f32)) -> f32 {
    if distance > max {
        0.0
    } else if min > distance {
        1.0
    } else {
        1.0 - (distance - min) / (max - min)
    }
}

/// The off-road rattles' distances (`CCarSound::Mce10` 0x4ace10: `+0x78` 10, then `+0x74` 20 outside the car, 11 in
/// it, at 0x4acf08-0x4acf1e; in the car the same gain, where the camera is within 10 m of the car).
const OFFROAD_DISTANCES: (f32, f32) = (10.0, 20.0);
/// The gravel hits' (`CTireSnd::M7330` 0x4d7330: `+0x74` 10 at 0x4d7530, then `+0x78` 1 at 0x4d753c): 1 to 10 m.
const GRUS_DISTANCES: (f32, f32) = (1.0, 10.0);
/// The fire's (`Md1c0`'s second `+0x78` call patched to `+0x74`, which NGP's patch of `E30DXSound` 0x4d295f makes
/// `SetMaxDistance`; 1.02's `+0x74` and `+0x78` both set the min distance): 1 to 20 m.
const FIRE_DISTANCES: (f32, f32) = (1.0, 20.0);
const DEFAULT_DISTANCES: (f32, f32) = (1.0, DEFAULT_MAX_DISTANCE);
const IGNITION_MIN: f32 = 10.0;
const COOLER_MIN: f32 = 5.0;
/// At most this many ranged impacts play at once, and a new one needs this many seconds since the last (ours:
/// scraping and a crash change the damage payload nearly every step).
pub const MAX_RANGED: usize = 3;
pub const RANGED_SPACING: f32 = 0.08;

/// Whether a new ranged impact plays, `since` seconds after the last with `playing` still playing.
pub fn ranged_plays(since: f32, playing: usize) -> bool {
    since >= RANGED_SPACING && playing < MAX_RANGED
}

/// `SpInsert`'s (0x4dd4d0) place for an entry of priority `pri` in a queue of priorities `queue`: after the last
/// entry whose priority, read back as the signed top two bits, is at least `pri`; else first. So a damage call
/// (priority 2, read back as -2) goes before everything, and a pace note (0) after the last queued note.
pub fn speech_slot(queue: impl IntoIterator<Item = u32>, pri: u32) -> usize {
    queue.into_iter().enumerate().fold(0, |at, (i, p)| if pri as i32 <= ((p << 30) as i32) >> 30 { i + 1 } else { at })
}

/// The priorities the game queues with: pace notes and countdown numbers 0 (`E25Handler::M6510`, `Vf48`), damage
/// calls 2 (`CCarSound::OnSpeech`).
const NOTE_PRIORITY: u32 = 0;
const DAMAGE_PRIORITY: u32 = 2;

/// How loud a wall beside the car sends a bank's engine back in the rally cabin's sound, as a gain on it: 11 dB down, for the
/// 6 m of way there and back that the engine's own sound to the driver has not. Heard as from [`ECHO_FROM`] m, which lets it
/// through up to 2 kHz: 1.02's 750 Hz in the car leave nothing of the swish.
const ECHO: f32 = 0.28;
const ECHO_FROM: f32 = 8.0;

/// The mixer's layers, for [`Mixer::solo`]: the engine stream, its reflections, the named loops (whine, turbo,
/// wind, siren, helicopter, cooler, grind), the tyre surface loops, the rumble and wetness, an FMOD bank's mix, the
/// rain, the one-shots and the speech.
pub const LAYERS: [&str; 9] = ["engine", "reflections", "loops", "tyres", "wheel", "fmod", "rain", "shots", "speech"];

/// The player's sound volume options (`0x01660e08` + 4 k, linear; the test install's profile has 0.9 for each), and
/// which voices each scales (their gain call sites in the original): the engine (`CalcVol`'s engine and reflections,
/// `E31Transmission`'s whines), the co-driver (`E31Speech::Vf08`, the `GO` at 0x4ba690), the effects (the turbo, the
/// blow-off, the wind, the rain, the impacts, squeaks, bottomings, pops and the other one-shots) and the tyres
/// (`E31Tire`'s surface loops, wetness, rumble and gravel hits). An FMOD bank's voices take the engine option.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volumes {
    pub engine: f32,
    pub codriver: f32,
    pub effects: f32,
    pub tyres: f32,
}

impl Default for Volumes {
    fn default() -> Volumes {
        Volumes { engine: 1.0, codriver: 1.0, effects: 1.0, tyres: 1.0 }
    }
}

impl Volumes {
    /// Parses `E,C,F,T` (the engine, co-driver, effects and tyres options) from `--volumes`.
    pub fn parse(text: &str) -> Result<Volumes, String> {
        let parts: Vec<f32> =
            text.split(',').map(str::parse).collect::<Result<_, _>>().map_err(|e| format!("--volumes: {e}"))?;
        let [engine, codriver, effects, tyres] = parts[..] else {
            return Err(format!("--volumes {text}: engine,codriver,effects,tyres"));
        };
        if !parts.iter().all(|v| v.is_finite() && *v >= 0.0) {
            return Err(format!("--volumes {text}: each needs 0 or more"));
        }
        Ok(Volumes { engine, codriver, effects, tyres })
    }

    /// A one-shot's option.
    fn shot(&self, shot: Shot) -> f32 {
        match shot {
            Shot::Grus(_) => self.tyres,
            Shot::Go => self.codriver,
            _ => self.effects,
        }
    }
}

/// The mixer.
pub struct Mixer {
    rate: u32,
    /// The user's volume (linear).
    pub volume: f32,
    pub volumes: Volumes,
    /// Plays one of [`LAYERS`] alone (an index; `None` plays all), for level checks (ours).
    pub solo: Option<usize>,
    engine: Engine,
    engine_gain: Gain,
    /// `MixScale`'s gain at the end of the last block.
    mix_gain: f32,
    reflections: Reflections,
    reflections_gain: Gain,
    doors_off: [bool; 2],
    roadside: Option<crate::reflections::Roadside>,
    /// The engine's `E32Flt` (`E30Engine +0xf0`) and the outside cutoff (`CCarSound +0x41934`).
    filter: OnePole,
    /// The bright cabin path in the car ([`CABIN_BRIGHT_CUTOFF`]).
    bright: OnePole,
    low_shelf_frequency: f32,
    inside: bool,
    /// By key, so the mix sums them in the same order on every run.
    loops: BTreeMap<Loop, LoopVoice>,
    tyres: [WheelTyres; 4],
    /// Each wheel's rumble (0-3) and wetness (4-7) loops.
    wheel_loops: [LoopVoice; 8],
    rain: Rain,
    /// Ours: the recorded rain heard in the car, light and heavy ([`Command::CabinRain`]).
    cabin_rain: [LoopVoice; 2],
    banks: Banks,
    /// Ours: the extras (`crate::extras`), empty but in our set: the loops' voices by extra (summed in the same order
    /// on every run), the one-shots' recordings and those playing.
    extra_loops: BTreeMap<Extra, LoopVoice>,
    extra_shots: BTreeMap<Extra, Arc<Wave>>,
    extra_playing: Vec<Playing>,
    playing: Vec<Playing>,
    /// One-shots and speech stopped early, fading out ([`Playing::stop`]).
    fading: Vec<Playing>,
    speech: VecDeque<(u32, Arc<Wave>)>,
    speaking: Option<Playing>,
    /// The line the co-driver speaks over, with it on.
    intercom: Option<Intercom>,
    /// The pause after each word, and what is left of it.
    speech_gap: f32,
    speech_wait: f32,
    /// The car voices' distances, and where the car is from the camera.
    distances: Distances,
    car_distance: f32,
    car_pan: f32,
    /// The pitch factor of the car's voices heard from outside (1 inside): the Doppler shift. Ours.
    doppler: f32,
    /// Seconds since the last ranged impact started.
    since_ranged: f32,
    /// The sounds playing at the last frame's count ([`Command::Frame`], [`SOUND_LIMIT`]), and each one-shot kind's
    /// made and refused requests.
    sounds: usize,
    tally: BTreeMap<String, [u32; 2]>,
    /// An FMOD bank's loops, one per slot, with their buses, its recordings, the one-shots playing and their buses,
    /// and its mixing tree (`crate::fmod`; empty without one).
    fmod_loops: Vec<(LoopVoice, usize)>,
    fmod_waves: Vec<Arc<Wave>>,
    fmod_playing: Vec<(Playing, usize, Option<u16>)>,
    fmod_tree: Tree,
    rng: Rng,
    /// The hits' variation ([`VARIATION`]), apart from `rng` so the picks stay as they were.
    variation: Rng,
    limiter: Limiter,
    /// Ours: the car's sounds at their places on it ([`Mixer::listen`]); `None` plays them all at its side.
    stage: Option<Stage>,
    /// Ours: the rally cabin's own sound ([`Command::Cabin`]); `None` until one comes.
    cabin: Option<Box<Cabin>>,
    /// The cabin's panels, which send the mix to the two ears each in its own way, with the rally cabin's sound on.
    around: Option<Box<Around>>,
    /// The car in the open air, while it is heard from outside with the rally cabin's sound on.
    open: Option<Box<Open>>,
    /// The engine's dropped firings, with the rally cabin's sound on.
    cuts: Option<Cuts>,
    /// A bank's engine off the roadside, with the rally cabin's sound on: 1.02's own reflections hear 1.02's engine only.
    echoes: Option<Reflections>,
    /// Gain move per sample, and the tyre loops' ([`TYRE_TIME`]).
    k: f32,
    tyre_k: f32,
    scratch: Vec<f32>,
    /// One layer's frames before they join the mix.
    layer: Vec<[f32; 2]>,
}

/// A hit or effect sample's lookup: its bank, the sample's index, its distances and its family.
type Bank<'a> = (&'a [Arc<Wave>], usize, Place, Option<Family>);

/// Where on the car a loop is made; `None` for the world's and those all round the listener, which keep their side.
fn loop_source(voice: Loop) -> Option<Source> {
    match voice {
        Loop::Turbo | Loop::Cooler => Some(Source::Engine),
        Loop::Gearbox => Some(Source::Gearbox),
        // The rear axle, by the exhaust's end.
        Loop::Diff => Some(Source::Exhaust),
        Loop::WiperMotor => Some(Source::Windscreen),
        Loop::Slide => Some(Source::Impact),
        Loop::Engine | Loop::Wind | Loop::Siren | Loop::Helicopter | Loop::Grind | Loop::Grass | Loop::Brush => None,
    }
}

/// Where on the car a one-shot is made when its command does not say; `None` as [`loop_source`]'s, and for the crew's
/// voices.
fn source(shot: Shot) -> Option<Source> {
    match shot {
        Shot::BlowOff | Shot::Ignition | Shot::Fire => Some(Source::Engine),
        Shot::ExhaustPop(_) | Shot::Pop(_) | Shot::Bang(_) => Some(Source::Exhaust),
        Shot::GearChange | Shot::DogRing(_) | Shot::Offroad(_) => Some(Source::Gearbox),
        Shot::Grus(_) | Shot::Squeak(_) | Shot::Bottoming(_) | Shot::DriveShaft(_) => Some(Source::Gearbox),
        Shot::Ranged(_) => Some(Source::Impact),
        Shot::WiperEngine | Shot::WiperUp | Shot::WiperDown | Shot::WiperWet(_) | Shot::WiperDry(_) => {
            Some(Source::Windscreen)
        }
        Shot::Go | Shot::Scream(_) | Shot::Bird(_) | Shot::BirdHit => None,
    }
}

/// Where on the car an extra is made; `None` as [`loop_source`]'s.
fn extra_source(extra: Extra) -> Option<Source> {
    match extra {
        _ if !matches!(extra.def().heard, Heard::Car { .. }) => None,
        Extra::CoolingFan => Some(Source::Engine),
        Extra::GlassHit | Extra::GlassCrack => Some(Source::Windscreen),
        // Which wheel or panel is not told.
        _ => Some(Source::Gearbox),
    }
}

impl Mixer {
    pub fn new(bank: &CarBank, rate: u32, volume: f32) -> Mixer {
        let voice = |wave: &Wave| LoopVoice { wave: Arc::new(seamless(wave)), pitch: 1.0, ..LoopVoice::default() };
        let loops = BTreeMap::from([
            (Loop::Gearbox, voice(&bank.transmission)),
            (Loop::Diff, voice(&bank.transmission)),
            (Loop::Turbo, voice(&bank.turbo)),
            (Loop::Wind, voice(&bank.wind)),
            (Loop::Siren, voice(&bank.siren)),
            (Loop::Helicopter, voice(&bank.helicopter)),
            (Loop::Cooler, voice(&bank.cooler)),
            (Loop::WiperMotor, voice(&bank.glass.motor)),
            (Loop::Grass, voice(&bank.grass)),
            (Loop::Brush, voice(&bank.brush)),
            (Loop::Slide, voice(&bank.surfaces[0][1])),
        ]);
        let materials = [Material::Gravel, Material::Tarmac, Material::Snow];
        let banks = Banks {
            blow_off: shared(std::slice::from_ref(&bank.blow_off)),
            gear_changes: shared(&bank.gear_changes),
            offroad: shared(&bank.offroad),
            ranged: shared(&bank.ranged),
            crash: std::array::from_fn(|k| shared(&bank.crash[k])),
            screams: shared(&bank.screams),
            go: shared(std::slice::from_ref(&bank.go)),
            birds: shared(&bank.birds),
            bird_hit: shared(std::slice::from_ref(&bank.bird_hit)),
            grus: shared(&bank.grus),
            grus_inside: shared(&bank.grus_inside),
            squeaks: shared(&bank.squeaks),
            bottomings: shared(&bank.bottomings),
            drive_shafts: shared(&bank.drive_shafts),
            exhaust_pops: shared(&bank.exhaust_pops),
            pops: shared(&bank.pops),
            bangs: shared(&bank.bangs),
            fire: shared(std::slice::from_ref(&bank.fire)),
            ignition: shared(std::slice::from_ref(&bank.ignition)),
            dog_rings: shared(&bank.dog_rings),
            wiper: shared(&bank.wiper),
            wiper_wet: shared(&bank.glass.wet),
            wiper_dry: shared(&bank.glass.dry),
            surfaces: materials
                .iter()
                .zip(&bank.surfaces)
                .flat_map(|(&m, pair)| {
                    let surface = |w: &Wave| Arc::new(seamless(&at_rms(w, SURFACE_RMS)));
                    [((m, false), surface(&pair[0])), ((m, true), surface(&pair[1]))]
                })
                .collect(),
            numbers: shared(&bank.codriver.numbers),
            damage: shared(&bank.codriver.damage),
            voice: Vec::new(),
            school: HashMap::new(),
        };
        Mixer {
            rate,
            volume,
            volumes: Volumes::default(),
            solo: None,
            engine: Engine::new(bank.engine.clone(), rate, 0x5eed),
            engine_gain: Gain::default(),
            mix_gain: 1.0,
            reflections: Reflections::default(),
            reflections_gain: Gain::default(),
            doors_off: [false; 2],
            roadside: None,
            filter: OnePole::new(rate, bank.car.low_shelf_frequency),
            bright: OnePole::new(rate, CABIN_BRIGHT_CUTOFF),
            low_shelf_frequency: bank.car.low_shelf_frequency,
            inside: false,
            loops,
            tyres: Default::default(),
            wheel_loops: std::array::from_fn(|k| voice([&bank.rumble, &bank.wetness][k / 4])),
            rain: Rain::new(rate),
            cabin_rain: bank.glass.rain.each_ref().map(voice),
            banks,
            extra_loops: (bank.extras.iter().filter(|(e, _)| e.def().looped).map(|(e, w)| (*e, voice(w)))).collect(),
            extra_shots: (bank.extras.iter())
                .filter(|(e, _)| !e.def().looped)
                .map(|(e, w)| (*e, Arc::new(w.clone())))
                .collect(),
            extra_playing: Vec::new(),
            playing: Vec::new(),
            fading: Vec::new(),
            speech: VecDeque::new(),
            speaking: None,
            intercom: None,
            speech_gap: 0.0,
            speech_wait: 0.0,
            distances: bank.distances,
            car_distance: 0.0,
            car_pan: 0.0,
            doppler: 1.0,
            since_ranged: f32::INFINITY,
            sounds: RACE_SOUNDS,
            tally: BTreeMap::new(),
            fmod_loops: Vec::new(),
            fmod_waves: Vec::new(),
            fmod_playing: Vec::new(),
            fmod_tree: Tree::default(),
            rng: Rng::new(0x9e37),
            variation: Rng::new(0x51ed),
            limiter: Limiter::new(rate),
            stage: None,
            cabin: None,
            around: None,
            open: None,
            cuts: None,
            echoes: None,
            k: 1.0 - (-1.0 / (GAIN_TIME * rate as f32)).exp(),
            tyre_k: 1.0 - (-1.0 / (TYRE_TIME * rate as f32)).exp(),
            scratch: Vec::new(),
            layer: Vec::new(),
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Plays the car's sounds at their places on it for `listening` ([`stage`]), or (`None`) all at the car's side.
    pub fn listen(&mut self, listening: Option<Listening>) {
        self.stage = listening.map(|l| Stage::new(l, self.rate));
    }

    /// Swaps `prepared` in for the stage ([`Mixer::listen`]), returning the one it replaces.
    pub(crate) fn swap_stage(&mut self, prepared: Option<Stage>) -> Option<Stage> {
        std::mem::replace(&mut self.stage, prepared)
    }

    /// The co-driver speaks over the helmets' intercom ([`intercom`]), or beside the driver.
    pub fn set_intercom(&mut self, on: bool) {
        self.intercom = on.then(|| Intercom::new(self.rate));
    }

    /// The engine's rpm after the slew.
    pub fn rpm(&self) -> u32 {
        self.engine.rpm
    }

    /// The in-car low-pass for a new voice that takes it ([`CABIN_CUTOFF`]).
    fn cabin(&self) -> Option<OnePole> {
        self.inside.then(|| OnePole::new(self.rate, CABIN_CUTOFF))
    }

    /// The low-pass of a blow-off or a dog ring in the rally cabin ([`THROUGH_FLOOR`]).
    fn through_floor(&self) -> Option<OnePole> {
        (self.inside && self.cabin.is_some()).then(|| OnePole::new(self.rate, THROUGH_FLOOR))
    }

    /// Whether `shot` is one the rally cabin makes itself instead of playing its sample, and then makes it.
    fn knock(&mut self, shot: Shot, gain: f32) -> bool {
        let (knock, place) = match shot {
            Shot::ExhaustPop(_) | Shot::Pop(_) | Shot::Bang(_) => (Knock::Bang, Place::ExhaustPop),
            Shot::GearChange => (Knock::Gear, Place::Flat),
            _ => return false,
        };
        let gain = gain * self.placed(place) * self.volumes.shot(shot);
        let cabin = self.cabin.as_mut().filter(|_| self.inside);
        cabin.map(|c| c.knock(knock, gain)).is_some()
    }

    /// The in-car filter and gain of a new hit `shot` ([`CABIN_CUTOFF`], [`STONE_CUTOFF`]); outside none.
    fn cabin_hit(&self, shot: Shot) -> (Option<OnePole>, f32) {
        match shot {
            _ if !self.inside => (None, 1.0),
            Shot::Grus(_) => (Some(OnePole::new(self.rate, STONE_CUTOFF)), STONE_GAIN),
            _ => (self.cabin(), 1.0),
        }
    }

    /// A car voice's gain at the car's distance from the camera.
    fn placed(&self, place: Place) -> f32 {
        self.placed_at(place, self.car_distance)
    }

    /// A car voice's gain `distance` m from the camera.
    fn placed_at(&self, place: Place, distance: f32) -> f32 {
        if self.open.is_none() || matches!(place, Place::Flat) {
            return self.ranged_at(place, distance);
        }
        self.ranged_at(place, distance.min(open::NEAR)) * open::gain(distance)
    }

    /// As [`Mixer::placed_at`], by 1.02's distances alone.
    fn ranged_at(&self, place: Place, distance: f32) -> f32 {
        let d = &self.distances;
        let range = match place {
            Place::Exhaust => d.exhaust,
            Place::Flat => return 1.0,
            Place::Tire => return SOFTWARE_TIRE_SCALE * software_gain(distance, TIRE_DISTANCES),
            Place::BlowOff => BLOW_OFF_DISTANCES,
            // `CCollisionSnd::Vf64` (0x4b2ed0) calls `+0x78` with the min (0x4b2f9c), then `+0x74` with the max (0x4b2fa7).
            Place::Ranged => d.ranged,
            Place::Offroad => OFFROAD_DISTANCES,
            // The pops and bangs (`Mf180` 0x4af22f, `Mf280` 0x4af396, `Mf3f0` 0x4af4a7) call `+0x74` with the max,
            // then `+0x78` with the min.
            Place::ExhaustPop => d.exhaust_pop,
            Place::Grus => GRUS_DISTANCES,
            Place::Fire => FIRE_DISTANCES,
            Place::Ignition => (IGNITION_MIN, DEFAULT_MAX_DISTANCE),
            Place::Cooler => (COOLER_MIN, DEFAULT_MAX_DISTANCE),
            Place::Turbo | Place::Default => DEFAULT_DISTANCES,
        };
        distance_gain(distance, range)
    }

    pub fn apply(&mut self, commands: &[Command]) {
        for command in commands {
            match *command {
                Command::Engine(noise) => self.engine.input(&noise),
                Command::Inside(inside) if inside != self.inside => {
                    self.inside = inside;
                    self.rain.set_inside(inside);
                    let cutoff = if inside { INSIDE_CUTOFF } else { self.low_shelf_frequency };
                    self.filter.retune(self.rate, cutoff);
                }
                Command::Inside(_) => {}
                Command::Listener { car_distance, car_pan, car_doppler } => {
                    self.car_distance = car_distance;
                    self.car_pan = car_pan;
                    self.doppler = car_doppler;
                    self.engine.doppler = car_doppler;
                }
                Command::Gain { voice: Loop::Engine, gain } | Command::Loop { voice: Loop::Engine, gain, .. } => {
                    self.engine_gain.target = gain * self.placed(Place::Exhaust) * self.volumes.engine;
                }
                Command::Gain { voice, gain } => self.set_loop(voice, gain, None),
                Command::Loop { voice, gain, pitch } => self.set_loop(voice, gain, Some(pitch)),
                Command::Pan { voice, pan } => {
                    if let Some(v) = self.loops.get_mut(&voice) {
                        v.pan = pan;
                    }
                }
                Command::FmodLoop { slot, gain, pitch, outside } => {
                    let (placed, pan) = if outside { (self.placed(Place::Exhaust), self.car_pan) } else { (1.0, 0.0) };
                    self.fmod_tree.pan = pan;
                    let pitch = if outside { pitch * self.doppler } else { pitch };
                    if let Some((v, _)) = self.fmod_loops.get_mut(usize::from(slot)) {
                        v.gain.target = gain * placed * self.volumes.engine;
                        v.pitch = pitch;
                    }
                }
                Command::FmodBus { bus, gain } => self.fmod_tree.set_gain(usize::from(bus), gain),
                Command::FmodEffect { bus, effect, param, value } => {
                    let (bus, effect, param) = (usize::from(bus), usize::from(effect), usize::from(param));
                    self.fmod_tree.set_param(bus, effect, param, value, self.rate);
                }
                Command::FmodShot { wave, gain, pitch, outside, bus, slot } => {
                    let (placed, pan) = if outside { (self.placed(Place::Exhaust), self.car_pan) } else { (1.0, 0.0) };
                    self.fmod_tree.pan = pan;
                    let pitch = if outside { pitch * self.doppler } else { pitch };
                    if let Some(wave) = self.fmod_waves.get(usize::from(wave)) {
                        let bus = bus.map_or(self.fmod_tree.master, usize::from);
                        let playing =
                            Playing { pitch, ..Playing::new(wave.clone(), gain * placed * self.volumes.engine) };
                        self.fmod_playing.push((playing, bus, slot));
                    }
                }
                Command::FmodTrack { slot, gain, pitch, outside } => {
                    let placed = if outside { self.placed(Place::Exhaust) } else { 1.0 };
                    let pitch = if outside { pitch * self.doppler } else { pitch };
                    for (p, _, _) in self.fmod_playing.iter_mut().filter(|(_, _, s)| *s == Some(slot)) {
                        (p.gain, p.pitch) = (gain * placed * self.volumes.engine, pitch);
                    }
                }
                Command::Extra { extra, gain, pitch, pan } => self.extra(extra, gain, pitch, pan),
                Command::Places(places) => {
                    if let Some(stage) = &mut self.stage {
                        stage.place(places);
                    }
                }
                Command::Shot { shot, gain } => self.shot(shot, gain, None, source(shot)),
                Command::ShotAt { shot, gain, pan } => self.shot(shot, gain, Some(pan), None),
                Command::Crash { layer, index, gain, pitch, pan } => {
                    let gain = gain * self.placed(Place::Ranged) * self.volumes.shot(Shot::Ranged(0));
                    if let Some(wave) = self.banks.crash[layer as usize].get(index).filter(|_| gain > 0.0) {
                        let (pitch, source) = (pitch * self.doppler, Some(Source::Impact));
                        self.playing.push(Playing { pan, source, pitch, ..Playing::new(wave.clone(), gain) });
                    }
                }
                Command::WheelShot { shot, gain, wheel } => self.shot(shot, gain, None, Some(Source::Wheel(wheel))),
                Command::Effect { shot, gain, pitch, repeat } => self.effect(shot, gain, pitch, repeat),
                Command::Hit { shot, gain, pitch, distance, wheel } => {
                    self.hit(shot, gain, pitch, distance, self.car_pan, Some(Source::Wheel(wheel)))
                }
                Command::HitAt { shot, gain, pitch, distance, pan } => self.hit(shot, gain, pitch, distance, pan, None),
                Command::WheelLoop { wheel, voice, gain, pitch } => {
                    // The rumble plays in the car, without a distance gain. The wetness is a 2D voice on the
                    // software path (`M6cb0`: flags 0x200); ours, as it carries the renderer's water (`tyre::Water`),
                    // it takes the tyres' distance gain and, in the car, the cabin low-pass.
                    let (k, placed, cabin) = match voice {
                        WheelLoop::Rumble => (usize::from(wheel) % 4, 1.0, None),
                        WheelLoop::Wetness => {
                            (4 + usize::from(wheel) % 4, self.placed(Place::Tire), Some(self.cabin()))
                        }
                    };
                    let v = &mut self.wheel_loops[k];
                    v.gain.target = gain * placed * self.volumes.tyres;
                    v.pitch = pitch * self.doppler;
                    v.pan = self.car_pan;
                    match cabin {
                        Some(None) => v.low_pass = None,
                        Some(cabin) if v.low_pass.is_none() => v.low_pass = cabin,
                        _ => {}
                    }
                }
                Command::Tyre { wheel, slot, material, skid, gain, pitch } => {
                    let pitch = pitch * self.doppler;
                    let placed = self.placed(Place::Tire);
                    let tyres = &mut self.tyres[usize::from(wheel) % 4];
                    // A step's commands come slot 0 first: the wheel's gains start again from 0, so a loop neither
                    // slot plays any more fades out.
                    if slot == 0 {
                        tyres.voices.iter_mut().for_each(|(_, v)| v.gain.target = 0.0);
                    }
                    let wave = self.banks.surfaces.get(&(material, skid));
                    let Some(v) = tyres.voice((material, skid), wave, wheel, pitch) else {
                        continue;
                    };
                    v.gain.target += gain.max(0.0).powf(TYRE_CURVE) * TYRE_TRIM * placed * self.volumes.tyres;
                    let cutoff = match self.open {
                        Some(_) => Some(open::TYRES),
                        None => (self.inside && !skid).then_some(CABIN_CUTOFF),
                    };
                    match cutoff {
                        Some(cutoff) => v.low_pass.get_or_insert_default().retune(self.rate, cutoff),
                        None => v.low_pass = None,
                    }
                    if gain > 0.0 {
                        v.pitch += (pitch - v.pitch) * TYRE_PITCH_STEP;
                    }
                    v.pan = self.car_pan;
                }
                Command::Cabin(step) => {
                    let volumes = [self.volumes.engine, self.volumes.tyres];
                    self.cuts.get_or_insert_with(|| Cuts::new(self.rate)).aim(step.firing);
                    self.echoes.get_or_insert_with(Reflections::default);
                    let cabin = self.cabin.get_or_insert_with(|| Box::new(Cabin::new(self.rate)));
                    cabin.step(self.inside.then_some(step), volumes);
                    let around = self.around.get_or_insert_with(|| Box::new(Around::new(self.rate)));
                    around.inside.target = f32::from(u8::from(self.inside));
                    if self.inside {
                        self.open = None;
                    } else {
                        let open = self.open.get_or_insert_with(|| Box::new(Open::new(self.rate)));
                        open.step(&step, self.car_distance, self.volumes.tyres);
                    }
                }
                Command::Speech(speech) => {
                    // A draw per entry, as 1.02's word takes had (the mixer's variations keep their numbers).
                    self.rng.rand();
                    let (pri, wave) = match speech {
                        Speech::Number(n) => {
                            (NOTE_PRIORITY, self.banks.numbers.get(n.wrapping_sub(1) as usize).cloned())
                        }
                        Speech::Damage(code) => (DAMAGE_PRIORITY, self.banks.damage.get(code as usize).cloned()),
                        Speech::Sample(k) => (NOTE_PRIORITY, self.banks.voice.get(k as usize).cloned()),
                        // The briefing and the end pages queue at 0, `Trigger`'s ids at 1. A missing id is
                        // silent (ours: the original's file open fails the voice).
                        Speech::School { id, priority } => (priority, self.banks.school.get(&id).cloned()),
                    };
                    // Ours: the queue never refuses an entry. `SpInsert` (0x4dd4d0) holds 10 and drops the rest.
                    if let Some(wave) = wave.filter(|w| !w.samples.is_empty()) {
                        let at = speech_slot(self.speech.iter().map(|(p, _)| *p), pri);
                        self.speech.insert(at, (pri, wave));
                    }
                }
                Command::Frame => self.sounds = RACE_SOUNDS + self.playing.len(),
                Command::StopSpeech => {
                    self.speech.clear();
                    if let Some(mut speaking) = self.speaking.take() {
                        speaking.stop(self.rate);
                        self.fading.push(speaking);
                    }
                }
                Command::FlushSpeech => self.speech.clear(),
                Command::SpeechGap(gap) => self.speech_gap = gap,
                Command::Reflections { gain, doors_off } => {
                    self.reflections_gain.target = gain * self.volumes.engine;
                    self.doors_off = doors_off;
                }
                Command::Roadside(roadside) => self.roadside = roadside,
                Command::Rain { gain, amount } => {
                    self.rain.gain.target = gain * self.volumes.effects;
                    self.rain.amount = amount;
                }
                Command::CabinRain { gains, pitch } => {
                    for (v, gain) in self.cabin_rain.iter_mut().zip(gains) {
                        v.gain.target = gain * self.volumes.effects;
                        v.pitch = pitch;
                    }
                }
            }
        }
    }

    /// An extra's command (`crate::extras`): where its row says it is heard from gives its distance gain, side and
    /// filter; a loop takes them, a one-shot plays with them. Without the recording (the install's bank) nothing
    /// plays.
    fn extra(&mut self, extra: Extra, gain: f32, pitch: f32, pan: f32) {
        let def = extra.def();
        let option = match def.bus {
            ExtraBus::Effects => self.volumes.effects,
            ExtraBus::Tyres => self.volumes.tyres,
        };
        let (placed, pan, pitch, cutoff) = match def.heard {
            Heard::Cabin => (f32::from(u8::from(self.inside)), 0.0, pitch, None),
            Heard::Car { range, shell } => {
                let cutoff = shell.filter(|_| self.inside);
                (distance_gain(self.car_distance, range), self.car_pan, pitch * self.doppler, cutoff)
            }
            Heard::World { inside } if self.inside => (inside, pan, pitch, Some(extras::SHELL)),
            Heard::World { .. } => (1.0, pan, pitch, None),
        };
        let gain = gain.max(0.0) * placed * option;
        let low_pass = |cutoff: f32| OnePole::new(self.rate, cutoff);
        if def.looped {
            let Some(v) = self.extra_loops.get_mut(&extra) else { return };
            (v.gain.target, v.pitch, v.pan) = (gain, pitch, pan);
            match cutoff {
                None => v.low_pass = None,
                Some(cutoff) if v.low_pass.is_none() => v.low_pass = Some(low_pass(cutoff)),
                Some(_) => {}
            }
        } else if let Some(wave) = self.extra_shots.get(&extra).filter(|_| gain > 0.0) {
            if self.extra_playing.len() < EXTRA_SHOTS {
                let low_pass = cutoff.map(low_pass);
                let source = extra_source(extra);
                self.extra_playing.push(Playing { pan, source, pitch, low_pass, ..Playing::new(wave.clone(), gain) });
            }
        }
    }

    /// Plays a one-shot: a car voice at the car's distance and side, or at side `at` with its distance gain in
    /// `gain`; on the stage at `source`.
    fn shot(&mut self, shot: Shot, gain: f32, at: Option<f32>, source: Option<Source>) {
        let pick = self.rng.rand() as usize;
        if self.knock(shot, gain) {
            return;
        }
        let (bank, index, place) = match shot {
            Shot::GearChange => (&self.banks.gear_changes, pick, None),
            Shot::Offroad(i) => (&self.banks.offroad, i, Some(Place::Offroad)),
            Shot::Ranged(i) => (&self.banks.ranged, i, Some(Place::Ranged)),
            Shot::Scream(i) => (&self.banks.screams, i, None),
            Shot::Go => (&self.banks.go, 0, None),
            Shot::Bird(i) => (&self.banks.birds, i, None),
            Shot::BirdHit => (&self.banks.bird_hit, 0, None),
            // 2D voices (`E31Transmission::M3510`, `Md490`: the master's `+0x50` with no position).
            Shot::DogRing(i) => (&self.banks.dog_rings, i, None),
            Shot::WiperEngine => (&self.banks.wiper, 0, None),
            Shot::WiperUp => (&self.banks.wiper, 1, None),
            Shot::WiperDown => (&self.banks.wiper, 2, None),
            Shot::WiperWet(i) => (&self.banks.wiper_wet, i, None),
            Shot::WiperDry(i) => (&self.banks.wiper_dry, i, None),
            Shot::BlowOff
            | Shot::Grus(_)
            | Shot::Squeak(_)
            | Shot::Bottoming(_)
            | Shot::DriveShaft(_)
            | Shot::ExhaustPop(_)
            | Shot::Pop(_)
            | Shot::Bang(_)
            | Shot::Fire
            | Shot::Ignition => return self.effect(shot, gain, 1.0, Repeat::Overlap),
        };
        let gain = gain * self.volumes.shot(shot);
        let ranged = matches!(shot, Shot::Ranged(_));
        let capped = ranged && !ranged_plays(self.since_ranged, self.playing.iter().filter(|p| p.ranged).count());
        let wave = (!bank.is_empty() && !capped).then(|| bank[index % bank.len()].clone());
        if let Some(wave) = wave.filter(|_| self.make(shot)) {
            let (gain, pan) = match (at, place) {
                (Some(pan), _) => (gain, pan),
                (None, Some(place)) => (gain * self.placed(place), self.car_pan),
                (None, None) => (gain, 0.0),
            };
            let [pitch, vary_gain] =
                if matches!(shot, Shot::Offroad(_) | Shot::Ranged(_)) { self.vary() } else { [1.0; 2] };
            let low_pass = matches!(shot, Shot::DogRing(_)).then(|| self.through_floor()).flatten();
            self.playing.push(Playing { pan, source, ranged, pitch, low_pass, ..Playing::new(wave, gain * vary_gain) });
            if ranged {
                self.since_ranged = 0.0;
            }
        }
    }

    /// The sample bank, index, distances and family of a hit or effect `shot` (`None`: a plain one-shot, which
    /// [`Mixer::shot`] plays).
    fn bank_of(&self, shot: Shot) -> Option<Bank<'_>> {
        Some(match shot {
            // Ours: in the car our set's own hits when it has them (still through the shell, `cabin_hit`).
            Shot::Grus(i) if self.inside && !self.banks.grus_inside.is_empty() => {
                (&self.banks.grus_inside, i, Place::Grus, None)
            }
            Shot::Grus(i) => (&self.banks.grus, i, Place::Grus, None),
            Shot::Squeak(i) => (&self.banks.squeaks, i, Place::Default, None),
            Shot::Bottoming(i) => (&self.banks.bottomings, i, Place::Default, None),
            Shot::DriveShaft(i) => (&self.banks.drive_shafts, i, Place::Default, None),
            Shot::ExhaustPop(i) => (&self.banks.exhaust_pops, i, Place::ExhaustPop, Some(Family::ExhaustPop)),
            Shot::Pop(i) => (&self.banks.pops, i, Place::ExhaustPop, Some(Family::Pop)),
            Shot::Bang(i) => (&self.banks.bangs, i, Place::ExhaustPop, Some(Family::Bang)),
            Shot::Fire => (&self.banks.fire, 0, Place::Fire, Some(Family::Fire)),
            Shot::BlowOff => (&self.banks.blow_off, 0, Place::BlowOff, Some(Family::BlowOff)),
            Shot::Ignition => (&self.banks.ignition, 0, Place::Ignition, Some(Family::Ignition)),
            _ => return None,
        })
    }

    /// Plays an effect at the car at `pitch`; a [`Repeat::Restart`] one stops the last of its kind, a
    /// [`Repeat::IfIdle`] one is skipped while the last plays.
    fn effect(&mut self, shot: Shot, gain: f32, pitch: f32, repeat: Repeat) {
        if self.knock(shot, gain) {
            return;
        }
        let Some((bank, index, place, family)) = self.bank_of(shot) else {
            return self.shot(shot, gain, None, source(shot));
        };
        if bank.is_empty() {
            return;
        }
        let wave = bank[index % bank.len()].clone();
        let last = self.playing.iter().rfind(|p| family.is_some() && p.family == family);
        let wait = repeat == Repeat::IfIdle && last.is_some();
        if wait || !self.make(shot) {
            return;
        }
        if repeat == Repeat::Restart && family.is_some() {
            let (rate, fading) = (self.rate, &mut self.fading);
            self.playing.retain_mut(|p| {
                let keep = p.family != family;
                if !keep {
                    p.stop(rate);
                    fading.push(p.clone());
                }
                keep
            });
        }
        let [vary_pitch, vary_gain] =
            if matches!(shot, Shot::Grus(_) | Shot::Squeak(_)) { self.vary() } else { [1.0; 2] };
        let (low_pass, cabin) = if family.is_none() { self.cabin_hit(shot) } else { (self.through_floor(), 1.0) };
        let gain = gain * vary_gain * cabin * self.placed(place) * self.volumes.shot(shot);
        let pitch = pitch * vary_pitch * self.doppler;
        let (pan, source) = (self.car_pan, source(shot));
        self.playing.push(Playing { pan, source, pitch, family, low_pass, ..Playing::new(wave, gain) });
    }

    /// Whether the original's mixer makes a one-shot now ([`SOUND_LIMIT`]), tallied by kind. A sound it makes takes
    /// a place even when silent. The ranged impacts and the `GO` (flag 0x400: 0x4b2f5f, 0x4ba5ea) are always made:
    /// `Vf48` (0x4cf98f) stops the newest sound without flag 0x80 or 0x10, here the newest one-shot. Ours: the bump
    /// stops' knocks too, which a shower of stones otherwise crowds out (the Hassi replay: 50 of 139 refused).
    fn make(&mut self, shot: Shot) -> bool {
        let full = self.sounds >= SOUND_LIMIT;
        let steals = matches!(shot, Shot::Ranged(_) | Shot::Go | Shot::Bottoming(_));
        if full && steals {
            if let Some(mut stolen) = self.playing.pop() {
                stolen.stop(self.rate);
                self.fading.push(stolen);
            }
        }
        let made = !full || steals;
        let kind = format!("{shot:?}");
        let kind = kind.split('(').next().unwrap_or_default();
        self.tally.entry(kind.to_string()).or_default()[usize::from(!made)] += 1;
        made
    }

    /// A hit's pitch and gain factors, each within [`VARIATION`] of 1.
    fn vary(&mut self) -> [f32; 2] {
        VARIATION.map(|v| 1.0 + v * (self.variation.rand() as f32 / 16384.0 - 1.0))
    }

    /// Each one-shot kind's made and refused requests ([`SOUND_LIMIT`]).
    pub fn tally(&self) -> &BTreeMap<String, [u32; 2]> {
        &self.tally
    }

    /// Gives an FMOD bank's slots their loops and buses, the mixer its recordings and the bank's mixing tree
    /// ([`Command::FmodLoop`], [`Command::FmodBus`], [`Command::FmodEffect`], [`Command::FmodShot`]).
    pub fn set_fmod(&mut self, loops: Vec<LoopWaves>, waves: Vec<Arc<Wave>>, buses: &[Bus]) {
        drop(self.swap_fmod(Self::prepare_fmod(loops, waves, buses, self.rate)));
    }

    /// Gives a co-driver mod's voice its samples ([`Speech::Sample`]).
    pub fn set_voice(&mut self, samples: &[Wave]) {
        self.banks.voice = shared(samples);
    }

    pub(crate) fn prepare_fmod(loops: Vec<LoopWaves>, waves: Vec<Arc<Wave>>, buses: &[Bus], rate: u32) -> PreparedFmod {
        let tree = Tree::new(buses, rate);
        let master = tree.master;
        let loops = loops
            .into_iter()
            .enumerate()
            .map(|(k, l)| {
                (LoopVoice { cycles: l.cycles, ..LoopVoice::playlist(l.list, k as u32) }, l.bus.unwrap_or(master))
            })
            .collect();
        PreparedFmod { loops, waves, tree }
    }

    /// Swaps in `prepared`, returning the old FMOD state to drop after releasing the lock.
    pub(crate) fn swap_fmod(&mut self, prepared: PreparedFmod) -> PreparedFmod {
        PreparedFmod {
            loops: std::mem::replace(&mut self.fmod_loops, prepared.loops),
            waves: std::mem::replace(&mut self.fmod_waves, prepared.waves),
            tree: std::mem::replace(&mut self.fmod_tree, prepared.tree),
        }
    }

    /// Swaps in a co-driver mod's prepared samples, returning the old voice to drop after releasing the lock.
    pub(crate) fn swap_voice(&mut self, prepared: Vec<Arc<Wave>>) -> Vec<Arc<Wave>> {
        std::mem::replace(&mut self.banks.voice, prepared)
    }

    /// Swaps in the rally school's prepared samples by id, returning the old ones to drop after releasing the lock.
    pub(crate) fn swap_school(&mut self, prepared: HashMap<u32, Arc<Wave>>) -> HashMap<u32, Arc<Wave>> {
        std::mem::replace(&mut self.banks.school, prepared)
    }

    /// A hit `distance` m from the camera on side `pan`: the body's knocks, the banks without a family; any other
    /// shot is not a hit. On the stage it is at `source`.
    fn hit(&mut self, shot: Shot, gain: f32, pitch: f32, distance: f32, pan: f32, source: Option<Source>) {
        let Some((bank, i, place, None)) = self.bank_of(shot) else { return };
        let wave = (!bank.is_empty()).then(|| bank[i % bank.len()].clone());
        if let Some(wave) = wave.filter(|_| self.make(shot)) {
            let [vary_pitch, vary_gain] = self.vary();
            let (low_pass, cabin) = self.cabin_hit(shot);
            let gain = gain * vary_gain * cabin * self.placed_at(place, distance) * self.volumes.shot(shot);
            let pitch = pitch * vary_pitch * self.doppler;
            self.playing.push(Playing { pan, source, pitch, low_pass, ..Playing::new(wave, gain) });
        }
    }

    /// Swaps in the grind loop's prepared sample, returning what it replaces to drop after releasing the lock.
    pub(crate) fn swap_grind(&mut self, prepared: Arc<Wave>) -> Option<LoopVoice> {
        self.loops.insert(Loop::Grind, LoopVoice { wave: prepared, pitch: 1.0, ..LoopVoice::default() })
    }

    /// A loop's gain and pitch; the car's loops take their distance gain and side.
    fn set_loop(&mut self, voice: Loop, gain: f32, pitch: Option<f32>) {
        let place = match voice {
            // 2D in the car; outside (ours) at the car, as the exhaust.
            Loop::Gearbox | Loop::Diff if self.inside => Some(Place::Flat),
            Loop::Gearbox | Loop::Diff => Some(Place::Exhaust),
            Loop::Turbo => Some(Place::Turbo),
            Loop::Cooler => Some(Place::Cooler),
            // Ours (`crate::verge`): at the car, as the tyres.
            Loop::Grass | Loop::Brush => Some(Place::Tire),
            // Ours (`crate::impact`): at the car, as the impacts.
            Loop::Slide => Some(Place::Ranged),
            Loop::Engine | Loop::Wind | Loop::Siren | Loop::Helicopter | Loop::Grind | Loop::WiperMotor => None,
        };
        let placed = place.map(|p| (self.placed(p), self.car_pan));
        // The wind heard in the car comes through the cabin, as the tyres' roar (ours); the body sliding rings the shell
        // as the stones do, the verge's loops duller ([`VERGE_CUTOFF`]).
        let cutoff = match voice {
            Loop::Wind => Some(CABIN_CUTOFF),
            Loop::Grass | Loop::Brush => Some(VERGE_CUTOFF),
            Loop::Slide => Some(STONE_CUTOFF),
            _ => None,
        };
        let cabin = cutoff.map(|c| self.inside.then(|| OnePole::new(self.rate, c)));
        let option = match voice {
            Loop::Engine | Loop::Gearbox | Loop::Diff => self.volumes.engine,
            _ => self.volumes.effects,
        };
        if let Some(v) = self.loops.get_mut(&voice) {
            let verge = if self.inside && matches!(voice, Loop::Grass | Loop::Brush) { VERGE_GAIN } else { 1.0 };
            v.gain.target = gain * placed.map_or(1.0, |(g, _)| g) * option * verge;
            if let Some((_, pan)) = placed {
                v.pan = pan;
            }
            match cabin {
                Some(None) => v.low_pass = None,
                Some(cabin) if v.low_pass.is_none() => v.low_pass = cabin,
                _ => {}
            }
            if let Some(pitch) = pitch {
                // The car's loops shift with its motion (ours); the world's (wind, siren, helicopter) are given theirs.
                v.pitch = if place.is_some() || voice == Loop::Engine { pitch * self.doppler } else { pitch };
            }
        }
    }

    /// Stereo frames (left, right), -1 to 1, into `out` (overwritten).
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        let play = |layer: usize| self.solo.is_none_or(|s| s == layer);
        let play: [bool; LAYERS.len()] = std::array::from_fn(play);
        let mut layer = std::mem::take(&mut self.layer);
        let mut stage = self.stage.take();
        layer.clear();
        layer.resize(out.len(), [0.0; 2]);
        self.scratch.resize(out.len(), 0.0);
        self.engine.render(&mut self.scratch);
        let gain = mix_gain(self.engine.rpm, self.engine.load);
        mix_scale(&mut self.scratch, self.mix_gain, gain);
        self.mix_gain = gain;
        // On the stage the engine is at its own place, not the car's side.
        let side = if stage.is_some() { [1.0; 2] } else { balance(self.car_pan) };
        let low = (self.engine.rpm as f32 - OUTSIDE_LOW_RPM) * OUTSIDE_LOW_PER_RPM;
        for (frame, &s) in out.iter_mut().zip(&self.scratch) {
            let s =
                engine_filter(&mut self.filter, &mut self.bright, s, self.inside, low) * self.engine_gain.next(self.k);
            *frame = if play[0] { [s * side[0], s * side[1]] } else { [0.0; 2] };
        }
        if let Some(stage) = &mut stage {
            stage.input(Source::Engine, play[0], out.len()).iter_mut().zip(out.iter_mut()).for_each(|(bus, frame)| {
                *bus += frame[0];
                *frame = [0.0; 2];
            });
        }
        let keep = |layer: &mut Vec<[f32; 2]>, out: &mut [[f32; 2]], on: bool| {
            if on {
                for (o, l) in out.iter_mut().zip(layer.iter()) {
                    o[0] += l[0];
                    o[1] += l[1];
                }
            }
            layer.fill([0.0; 2]);
        };
        let (gain, k) = (&mut self.reflections_gain, self.k);
        self.reflections.add(
            &self.scratch,
            self.rate,
            self.inside,
            self.car_distance,
            self.engine.rpm,
            self.doors_off,
            self.roadside.as_ref(),
            &mut layer,
            || gain.next(k),
        );
        keep(&mut layer, out, play[1]);
        let (len, rate) = (out.len(), self.rate);
        let loops = self.loops.iter_mut().map(|(k, v)| (loop_source(*k), v));
        for (source, voice) in loops.chain(self.extra_loops.iter_mut().map(|(k, v)| (extra_source(*k), v))) {
            match (&mut stage, source) {
                (Some(stage), Some(source)) => voice.add_mono(stage.input(source, play[2], len), rate, self.k, 1.0),
                _ => voice.add(&mut layer, rate, self.k),
            }
        }
        keep(&mut layer, out, play[2]);
        for (wheel, tyres) in (0..).zip(self.tyres.iter_mut()) {
            match &mut stage {
                Some(stage) => tyres.add_mono(stage.input(Source::Wheel(wheel), play[3], len), rate, self.tyre_k),
                None => tyres.add(&mut layer, rate, self.tyre_k),
            }
        }
        if let Some(open) = &mut self.open {
            open.air(0, &mut layer);
        }
        keep(&mut layer, out, play[3]);
        for (wheel, voice) in (0..).zip(self.wheel_loops.iter_mut()) {
            match &mut stage {
                Some(stage) => {
                    voice.add_mono(stage.input(Source::Wheel(wheel % 4), play[4], len), rate, self.tyre_k, 1.0)
                }
                None => voice.add(&mut layer, rate, self.tyre_k),
            }
        }
        keep(&mut layer, out, play[4]);
        let k = self.k;
        voices::in_step(&mut self.fmod_loops);
        for (voice, bus) in self.fmod_loops.iter_mut() {
            if voice.audible() {
                if let Some(input) = self.fmod_tree.input(*bus, len) {
                    voice.add_mono(input, rate, k, 1.0 / FULL_SCALE);
                }
            }
        }
        let tree = &mut self.fmod_tree;
        self.fmod_playing
            .retain_mut(|(p, bus, _)| tree.input(*bus, len).is_some_and(|i| p.add_mono(i, rate, 1.0 / FULL_SCALE)));
        if stage.is_some() {
            self.fmod_tree.pan = 0.0;
        }
        self.fmod_tree.render(&mut layer, k, FULL_SCALE);
        if let Some(cuts) = &mut self.cuts {
            cuts.run(&mut layer);
        }
        if let (Some(echoes), Some(roadside)) = (self.echoes.as_mut().filter(|_| play[1]), &self.roadside) {
            // The bank's mix is mono. Its engine's speed is not known here: the echo is a share of its level.
            self.scratch.clear();
            self.scratch.extend(layer.iter().map(|frame| frame[0]));
            let (far, rpm) = (self.car_distance.max(ECHO_FROM), u32::MAX);
            echoes.add(&self.scratch, rate, false, far, rpm, [false; 2], Some(roadside), out, || ECHO);
        }
        if let Some(open) = &mut self.open {
            open.bare(&mut layer);
            open.air(1, &mut layer);
        }
        if let Some(stage) = &mut stage {
            // The bank's mix is mono: both sides are the same.
            stage.input(Source::Engine, play[5], len).iter_mut().zip(&layer).for_each(|(s, l)| *s += l[0]);
            layer.fill([0.0; 2]);
        }
        keep(&mut layer, out, play[5]);
        if let Some(open) = self.open.as_mut().filter(|_| play[7]) {
            open.add(out);
        }
        // Ours: the cabin's gears, road, body and stones, soloed with the loops, tyres, wheel and shots they stand for.
        if let Some(cabin) = &mut self.cabin {
            if cabin.render(len, [play[2], play[3], play[4], play[7]]) {
                for (bus, source) in cabin.buses.iter().zip(cabin::PLACES) {
                    let side = balance(cabin::side(source));
                    match &mut stage {
                        Some(stage) => stage.input(source, true, len).iter_mut().zip(bus).for_each(|(o, s)| *o += s),
                        None => {
                            out.iter_mut().zip(bus).for_each(|(o, s)| *o = [o[0] + s * side[0], o[1] + s * side[1]])
                        }
                    }
                }
                out.iter_mut().zip(&cabin.air).for_each(|(o, s)| *o = o.map(|o| o + s));
            }
        }
        self.rain.add(&mut layer, self.k);
        for voice in self.cabin_rain.iter_mut() {
            match &mut stage {
                Some(stage) => voice.add_mono(stage.input(Source::Roof, play[6], len), rate, self.k, 1.0),
                None => voice.add(&mut layer, rate, self.k),
            }
        }
        keep(&mut layer, out, play[6]);
        self.since_ranged += out.len() as f32 / rate as f32;
        let mut add = |p: &mut Playing| match (&mut stage, p.source) {
            (Some(stage), Some(source)) => p.add_mono(stage.input(source, play[7], len), rate, 1.0),
            _ => p.add(&mut layer, rate),
        };
        self.playing.retain_mut(&mut add);
        self.extra_playing.retain_mut(&mut add);
        self.fading.retain_mut(&mut add);
        keep(&mut layer, out, play[7]);
        let head = stage.as_ref().is_some_and(Stage::on_head);
        if let Some(stage) = &mut stage {
            stage.render(out);
        }
        self.stage = stage;
        // The head's filters part the ears themselves, and the speech is in the crew's headsets.
        if let Some(around) = self.around.as_mut().filter(|_| !head) {
            around.run(out);
        }
        // The speech voice: the next queued sample once the last has ended and the pause after it has passed (a
        // sample that ends mid-block lets the next start at a following block).
        if self.speaking.is_none() {
            if self.speech_wait > 0.0 {
                self.speech_wait -= out.len() as f32 / rate as f32;
            } else if let Some((_, wave)) = self.speech.pop_front() {
                self.speaking = Some(Playing::new(wave, self.volumes.codriver));
                self.speech_wait = self.speech_gap;
            }
        }
        if let Some(speaking) = &mut self.speaking {
            let goes_on = speaking.add(&mut layer, rate);
            if let Some(line) = &mut self.intercom {
                line.run(&mut layer);
            }
            if !goes_on {
                self.speaking = None;
                self.intercom.iter_mut().for_each(Intercom::rest);
            }
        }
        keep(&mut layer, out, play[8]);
        self.layer = layer;
        let scale = self.volume * HEADROOM / FULL_SCALE;
        for frame in out.iter_mut() {
            *frame = frame.map(|s| s * scale);
        }
        self.limiter.run(out);
        for frame in out.iter_mut() {
            *frame = frame.map(soft_clip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_parse_four_gains() {
        assert_eq!(Volumes::parse("0.5,1,2,0"), Ok(Volumes { engine: 0.5, codriver: 1.0, effects: 2.0, tyres: 0.0 }));
        assert!(Volumes::parse("1,1,1").is_err());
        assert!(Volumes::parse("1,1,1,1,1").is_err());
        assert!(Volumes::parse("1,x,1,1").is_err());
        assert!(Volumes::parse("1,-1,1,1").is_err());
        assert!(Volumes::parse("1,1,NaN,1").is_err());
    }

    #[test]
    fn the_limiter_is_linear_below_its_knee_and_never_passes_one() {
        assert_eq!(soft_clip(0.5), 0.5);
        assert_eq!(soft_clip(-0.8), -0.8);
        assert!(soft_clip(3.0) <= 1.0 && soft_clip(1.2) > 0.99);
        assert!(soft_clip(-0.9) > -0.9 && soft_clip(-0.9) < -0.8);
    }

    #[test]
    fn ranged_impacts_are_spaced_and_capped() {
        assert!(ranged_plays(f32::INFINITY, 0));
        assert!(!ranged_plays(0.05, 0));
        assert!(ranged_plays(0.1, 2));
        assert!(!ranged_plays(0.1, MAX_RANGED));
    }

    #[test]
    fn damage_calls_go_first_and_notes_after_the_last_note() {
        assert_eq!(speech_slot([], 0), 0);
        assert_eq!(speech_slot([0, 0], 0), 2);
        assert_eq!(speech_slot([2, 0, 0], 0), 3);
        assert_eq!(speech_slot([0, 0], 2), 0);
        assert_eq!(speech_slot([2, 0], 2), 0);
        // A note behind only damage calls goes first (the signed read of priority 2 is -2).
        assert_eq!(speech_slot([2], 0), 0);
    }

    #[test]
    fn school_speech_slots_between_damage_and_notes() {
        // `Trigger`'s ids (1) go before damage (read back as -2) and notes (0), after a queued one; the
        // briefing and the end pages (0) go after the last queued note or trigger id.
        assert_eq!(speech_slot([2, 0], 1), 0);
        assert_eq!(speech_slot([1, 0], 1), 1);
        assert_eq!(speech_slot([1], 0), 1);
        assert_eq!(speech_slot([0, 0], 0), 2);
    }

    #[test]
    fn the_software_path_falls_linearly_from_min_to_max() {
        assert_eq!(software_gain(5.0, TIRE_DISTANCES), 1.0);
        assert_eq!(software_gain(25.0, TIRE_DISTANCES), 0.5);
        assert_eq!(software_gain(41.0, TIRE_DISTANCES), 0.0);
    }

    /// The extras play from our set only, each heard as its row says: the cabin's in the car only, the stage's on
    /// the cue's side and through the shell in the car, the one-shots under their own budget.
    #[test]
    fn extras_play_in_our_set_as_their_rows_say() {
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        let bank = CarBank::load_with(&data, 0, true).unwrap();
        let mut mixer = Mixer::new(&bank, 44_100, 1.0);
        let play = |extra| Command::Extra { extra, gain: 1.0, pitch: 1.0, pan: 0.5 };
        mixer.apply(&[Command::Inside(false), play(Extra::CabinWind), play(Extra::Spectators)]);
        assert_eq!(mixer.extra_loops[&Extra::CabinWind].gain.target, 0.0);
        let crowd = &mixer.extra_loops[&Extra::Spectators];
        assert_eq!((crowd.gain.target, crowd.pan, crowd.low_pass.is_some()), (1.0, 0.5, false));
        mixer.apply(&[Command::Inside(true), play(Extra::CabinWind), play(Extra::Spectators), play(Extra::Thunder)]);
        let wind = &mixer.extra_loops[&Extra::CabinWind];
        assert_eq!((wind.gain.target, wind.pan), (1.0, 0.0));
        let crowd = &mixer.extra_loops[&Extra::Spectators];
        assert_eq!((crowd.gain.target, crowd.pan, crowd.low_pass.is_some()), (0.5, 0.5, true));
        assert_eq!(mixer.extra_playing.len(), 1);
        (0..20).for_each(|_| mixer.apply(&[play(Extra::Whistle)]));
        assert_eq!(mixer.extra_playing.len(), EXTRA_SHOTS);
        assert!(mixer.playing.is_empty(), "the retail one-shots' count is left alone");
        let mut out = vec![[0.0; 2]; 4410];
        mixer.render(&mut out);
        assert!(out.iter().any(|s| s != &[0.0; 2]) && out.iter().flatten().all(|s| s.is_finite()));
        if data.audio_dat().is_some() {
            let mut retail = Mixer::new(&CarBank::install_only(&data, 0).unwrap(), 44_100, 1.0);
            retail.apply(&[Command::Inside(true), play(Extra::CabinWind), play(Extra::Thunder)]);
            assert!(retail.extra_loops.is_empty() && retail.extra_playing.is_empty());
        }
    }

    /// With the rally cabin's sound a wall on the left sends a bank's engine back on the left; open ground does not.
    #[test]
    fn a_wall_sends_the_banks_engine_back() {
        use crate::reflections::{Roadside, Side};
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        let bank = CarBank::load_with(&data, 0, true).unwrap();
        let samples = (0..44_100).map(|i| 8000.0 * (i as f32 * std::f32::consts::TAU / 100.0).sin()).collect();
        let engine = LoopWaves { list: vec![Arc::new(Wave { rate: 44_100, samples })], bus: Some(0), cycles: None };
        let (name, automations, pre, post) = <(String, Vec<_>, Vec<_>, Vec<_>)>::default();
        let master = Bus { name, parent: None, volume_db: 0.0, automations, pre, post };
        let heard = |layer: usize, rally: bool, size: f32| {
            let mut mixer = Mixer::new(&bank, 44_100, 1.0);
            mixer.solo = Some(layer);
            mixer.set_fmod(vec![engine.clone()], Vec::new(), std::slice::from_ref(&master));
            let wall = Side { distance: 3.0, size, hardness: 1.0 };
            let roadside = Roadside { sides: [wall, Side::default()], ..Roadside::default() };
            mixer.apply(&[
                Command::Inside(true),
                Command::FmodLoop { slot: 0, gain: 1.0, pitch: 1.0, outside: false },
                Command::Roadside(Some(roadside)),
            ]);
            if rally {
                mixer.apply(&[Command::Cabin(crate::cabin::Step::default())]);
            }
            let mut out = vec![[0.0; 2]; 44_100];
            mixer.render(&mut out);
            [0, 1].map(|side| (out[22_050..].iter().map(|f| f[side].powi(2)).sum::<f32>() / 22_050.0).sqrt())
        };
        let layer = |name: &str| LAYERS.iter().position(|l| *l == name).unwrap();
        let [engine, _] = heard(layer("fmod"), true, 1.0);
        let [left, right] = heard(layer("reflections"), true, 1.0);
        let down = 20.0 * (left / engine).log10();
        assert!((-13.0..-10.0).contains(&down) && right == 0.0, "{down} {right}");
        assert_eq!(heard(layer("reflections"), true, 0.0), [0.0; 2]);
        assert_eq!(heard(layer("reflections"), false, 1.0), [0.0; 2]);
    }

    /// Our set's stones play in the car and the retail ones outside; the rattle has a voice in our set only.
    #[test]
    fn our_set_has_its_own_stones_in_the_car_and_the_rattle() {
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        let bank = CarBank::load_with(&data, 0, true).unwrap();
        let mut mixer = Mixer::new(&bank, 44_100, 1.0);
        assert!(mixer.extra_loops.contains_key(&Extra::CabinRattle));
        let hit = Command::Hit { shot: Shot::Grus(3), gain: 1.0, pitch: 1.0, distance: 0.0, wheel: 0 };
        let played = |mixer: &mut Mixer| {
            mixer.playing.clear();
            mixer.apply(&[hit]);
            mixer.playing.last().map(|p| p.wave.clone()).unwrap()
        };
        assert!(Arc::ptr_eq(&played(&mut mixer), &mixer.banks.grus[3]));
        mixer.apply(&[Command::Inside(true)]);
        assert!(Arc::ptr_eq(&played(&mut mixer), &mixer.banks.grus_inside[3]));
        if data.audio_dat().is_some() {
            let retail = Mixer::new(&CarBank::install_only(&data, 0).unwrap(), 44_100, 1.0);
            assert!(retail.extra_loops.is_empty());
            assert!(retail.banks.grus_inside.is_empty());
        }
    }
}
