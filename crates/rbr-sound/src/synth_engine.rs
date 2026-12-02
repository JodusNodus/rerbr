//! A default engine bank for cars without an FMOD bank (ours): steady-rpm loops rendered offline with
//! DasEtwas/enginesound (MIT), played back pitched by the rpm and crossfaded between the loops bracketing it,
//! like a bank (`scripts/engine-banks/render.py` builds the loops from the configs in `scripts/engine-banks/`,
//! `notes/sound.md` compares them with a bank).
//!
//! Behind the same struct and integration the synthesis used to be (`SynthEngine::render(rpm, load, boost, out)`,
//! the mixer's `Mixer::set_synth`, `Player::use_synth`, `--engine-synth`): per sample the two loops bracketing
//! the rpm play pitched by `rpm / loop_rpm` (resampling, a continuous phase per loop), equal-power crossfaded by
//! the rpm. enginesound has no load axis, so off the throttle the same mix plays through a low-pass with a gain
//! drop, blended by the throttle; the loops carry no turbo either, so the turbo stays the retail voice's. Past
//! the rev limit the ignition cuts at 27 Hz (a sputter on the loops, not a clamp).
//!
//! # Per-car data
//!
//! | [`EngineParams`] field | source (no retail assets) | fallback |
//! | --- | --- | --- |
//! | `cylinders` | `rbr_engine::class::classify` (RSF group/year rules + folder facts; default 4) | 4; firing order/layout nowhere: even firing assumed |
//! | `boxer` | `rbr_engine::class::classify` (a Subaru folder) | false |
//! | `idle_rpm` | `IdleRPM_NGP` in the car's `r_<surface>.lsp` | 1000 |
//! | `max_rpm` | `RPMLimit` in the car's `common.lsp` (rpm) | 7500 |
//! | `turbo` | `EngineType_NGP` bit 0 in `common.lsp` (odd = turbo) | false |
//! | `displacement_l` | 4 x `CylinderVolume_NGP` in `common.lsp` (m^3; a quarter of the displacement whatever the cylinder count) | 2.0 l |
//!
//! The displacement only stays for the params' shape (and the torque curve, bore/stroke, pipes, muffler: not
//! carried, guessed or used). Nothing is read from FMOD banks or `audio.dat`.

use std::f32::consts::PI;
use std::sync::{Arc, OnceLock};

use rbr_engine::{class, Car};
use rbr_formats::{car_pack, lsp, rsf};

use crate::data::Wave;
use crate::mixer::voices::{interpolate, OnePole};
use crate::mixer::FULL_SCALE;

/// The output rate the banks are rendered at (every loop is 44.1 kHz mono).
pub const RATE: u32 = 44100;
/// The calibrated output gain (ours): the mean RMS over the [`fmod`](crate::fmod) loudness operating points
/// (2000-6500 rpm at 0.2 and full load) is the in-car [`LOUDNESS`](crate::fmod::LOUDNESS) target 0.255, so the bank
/// sits where a trimmed bank sits in the mix (measured, `notes/sound.md`).
/// Kept beside the player so the unit tests pin the absolute level.
pub const CALIBRATION: f32 = 1.93;
/// The loops per bank, 1000-9000 rpm in 500 rpm steps.
const N_LOOPS: usize = 17;
/// The rev-limit sputter rate, Hz.
const LIMIT_HZ: f32 = 27.0;
/// The off-throttle voice: the on-throttle mix through a low-pass at this cutoff, Hz, with this gain (the Fiesta
/// Rally2 FMOD bank's off-throttle spectra at the same rpm sit about 5 dB under the on-throttle, `notes/sound.md`).
const OFF_CUTOFF: f32 = 3000.0;
const OFF_GAIN: f32 = 0.56;

/// One car's engine, as the car files describe it (sources in the module docs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineParams {
    /// Cylinder count (4-stroke assumed: every car file the rules cover is).
    pub cylinders: u32,
    /// A flat (boxer) engine: the Subaru cars (`rbr_engine::class`).
    pub boxer: bool,
    /// `IdleRPM_NGP`, rpm.
    pub idle_rpm: f32,
    /// `RPMLimit`, rpm.
    pub max_rpm: f32,
    /// `EngineType_NGP` bit 0.
    pub turbo: bool,
    /// 4 x `CylinderVolume_NGP`, litres.
    pub displacement_l: f32,
}

impl EngineParams {
    /// One car's engine from its physics pack's `common.lsp` and first-found surface's `r_<surface>.lsp`, read
    /// with the game's own readers: cylinders and the boxer flag from `rbr_engine::class::classify` (the pack
    /// `folder`, its RSF group and year when known; default 4 cylinders, not a boxer), `IdleRPM_NGP`,
    /// `RPMLimit`, the `EngineType_NGP` turbo bit and `CylinderVolume_NGP`. Whatever a file lacks takes the
    /// documented fallback.
    pub fn for_pack(
        pack: &car_pack::Pack,
        folder: &str,
        group: Option<&str>,
        year: Option<u32>,
    ) -> Result<EngineParams, String> {
        let read = |name: &str| {
            let bytes = pack.read(name).map_err(|e| format!("{name}: {e}"))?;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            lsp::parse(&text).map_err(|e| format!("{name}: {e:?}"))
        };
        let common = read("common.lsp")?;
        let idle = ["r_tarmac.lsp", "r_gravel.lsp", "r_snow.lsp"]
            .iter()
            .filter_map(|surface| read(surface).ok())
            .filter_map(|surface| deep_value(&surface, "IdleRPM_NGP"))
            .fold(0.0f32, f32::max);
        let turbo = deep_value(&common, "EngineType_NGP").unwrap_or(10.0) as u32 & 1 == 1;
        let car = Car { folder: folder.to_owned(), group: group.map(str::to_owned), year };
        let class = class::classify(&car, turbo);
        Ok(EngineParams {
            cylinders: class.cylinders,
            boxer: class.boxer,
            idle_rpm: if idle > 0.0 { idle } else { 1000.0 },
            max_rpm: deep_value(&common, "RPMLimit").unwrap_or(7500.0),
            turbo,
            displacement_l: 4.0 * deep_value(&common, "CylinderVolume_NGP").unwrap_or(0.0005) * 1000.0,
        })
    }

    /// An RSF car's params: the install at `root`'s pack, folder, group and year for `key` (an id or pack name).
    pub fn for_rsf(root: &std::path::Path, key: &str) -> Result<EngineParams, String> {
        let install = rsf::Install::open(root)?;
        let car = install.find(key).ok_or(format!("{key}: not an RSF car"))?.clone();
        EngineParams::for_pack(&install.pack(&car)?, &car.pack, car.group.as_deref(), car.year)
    }

    /// A `--car-pack` car's params: the pack at `pack_path` (a folder or `.zip`), the model at `model_path`'s
    /// folder, and the group/year when the RSF install holding the pack names them (as `rbr-standalone`'s car
    /// identity does; added packs carry none).
    pub fn for_pack_model(pack_path: &std::path::Path, model_path: &std::path::Path) -> Result<EngineParams, String> {
        let pack = car_pack::Pack::open(pack_path)?;
        let model_folder = model_path
            .parent()
            .and_then(|parent| parent.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or(format!("{}: no model folder", model_path.display()))?;
        // An RSF pack's own name classifies (the folder facts key on it); an added pack's model folder stands in.
        let (folder, group, year) = rsf_root(pack_path)
            .and_then(|root| rsf::Install::open(root).ok())
            .and_then(|install| {
                rsf::Install::find_pack(&install, pack_path).map(|car| (car.pack.clone(), car.group.clone(), car.year))
            })
            .unwrap_or((model_folder, None, None));
        EngineParams::for_pack(&pack, &folder, group.as_deref(), year)
    }

    /// The four-stroke firing frequency at `rpm`, Hz.
    pub fn firing_freq(&self, rpm: f32) -> f32 {
        rpm.max(0.0) / 60.0 * self.cylinders.max(1) as f32 / 2.0
    }

    /// The default bank for these params (cylinders and the boxer flag; `notes/sound.md`).
    pub fn bank(&self) -> EngineType {
        EngineType::of(self.cylinders, self.boxer)
    }

    fn sanitized(&self) -> EngineParams {
        let finite = |x: f32, d: f32| if x.is_finite() { x } else { d };
        EngineParams {
            cylinders: self.cylinders.clamp(1, 12),
            boxer: self.boxer,
            idle_rpm: finite(self.idle_rpm, 1000.0).clamp(400.0, 3000.0),
            max_rpm: finite(self.max_rpm, 7500.0).clamp(3000.0, 20_000.0),
            turbo: self.turbo,
            displacement_l: finite(self.displacement_l, 2.0).clamp(0.5, 8.0),
        }
    }
}

/// A default engine bank: which rendered loops play for a car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineType {
    I4,
    Boxer4,
    I5,
    I6,
    V6,
    V8,
}

impl EngineType {
    /// The bank for `cylinders` cylinders with the `boxer` flag: the boxer bank for a flat-four, the i5 for five,
    /// the i6 for six (every 6-cylinder RSF car is a flat-six Porsche, even-firing as an inline-6; the v6 bank
    /// stands ready for a V6 once the class carries a V fact), the v8 for seven and up (10/12 round to it), the i4
    /// for the rest (1-4, so 3 cylinders play the i4 bank).
    pub fn of(cylinders: u32, boxer: bool) -> EngineType {
        match (cylinders, boxer) {
            (4, true) => EngineType::Boxer4,
            (5, _) => EngineType::I5,
            (6, _) => EngineType::I6,
            (7..=12, _) => EngineType::V8,
            _ => EngineType::I4,
        }
    }
}

/// The loops' rpm, 1000-9000 in 500 rpm steps.
const RPMS: [f32; N_LOOPS] = {
    let mut rpms = [0.0; N_LOOPS];
    let mut i = 0;
    while i < N_LOOPS {
        rpms[i] = (1000 + 500 * i) as f32;
        i += 1;
    }
    rpms
};

/// The i4 steady-rpm loops, 1000-9000 rpm in 500 rpm steps (`sounds/engines/i4/`, OGG Vorbis).
const I4: [&[u8]; N_LOOPS] = [
    include_bytes!("../sounds/engines/i4/1000.ogg"),
    include_bytes!("../sounds/engines/i4/1500.ogg"),
    include_bytes!("../sounds/engines/i4/2000.ogg"),
    include_bytes!("../sounds/engines/i4/2500.ogg"),
    include_bytes!("../sounds/engines/i4/3000.ogg"),
    include_bytes!("../sounds/engines/i4/3500.ogg"),
    include_bytes!("../sounds/engines/i4/4000.ogg"),
    include_bytes!("../sounds/engines/i4/4500.ogg"),
    include_bytes!("../sounds/engines/i4/5000.ogg"),
    include_bytes!("../sounds/engines/i4/5500.ogg"),
    include_bytes!("../sounds/engines/i4/6000.ogg"),
    include_bytes!("../sounds/engines/i4/6500.ogg"),
    include_bytes!("../sounds/engines/i4/7000.ogg"),
    include_bytes!("../sounds/engines/i4/7500.ogg"),
    include_bytes!("../sounds/engines/i4/8000.ogg"),
    include_bytes!("../sounds/engines/i4/8500.ogg"),
    include_bytes!("../sounds/engines/i4/9000.ogg"),
];
/// The boxer4 steady-rpm loops, 1000-9000 rpm in 500 rpm steps (`sounds/engines/boxer4/`, OGG Vorbis).
const BOXER4: [&[u8]; N_LOOPS] = [
    include_bytes!("../sounds/engines/boxer4/1000.ogg"),
    include_bytes!("../sounds/engines/boxer4/1500.ogg"),
    include_bytes!("../sounds/engines/boxer4/2000.ogg"),
    include_bytes!("../sounds/engines/boxer4/2500.ogg"),
    include_bytes!("../sounds/engines/boxer4/3000.ogg"),
    include_bytes!("../sounds/engines/boxer4/3500.ogg"),
    include_bytes!("../sounds/engines/boxer4/4000.ogg"),
    include_bytes!("../sounds/engines/boxer4/4500.ogg"),
    include_bytes!("../sounds/engines/boxer4/5000.ogg"),
    include_bytes!("../sounds/engines/boxer4/5500.ogg"),
    include_bytes!("../sounds/engines/boxer4/6000.ogg"),
    include_bytes!("../sounds/engines/boxer4/6500.ogg"),
    include_bytes!("../sounds/engines/boxer4/7000.ogg"),
    include_bytes!("../sounds/engines/boxer4/7500.ogg"),
    include_bytes!("../sounds/engines/boxer4/8000.ogg"),
    include_bytes!("../sounds/engines/boxer4/8500.ogg"),
    include_bytes!("../sounds/engines/boxer4/9000.ogg"),
];
/// The i5 steady-rpm loops, 1000-9000 rpm in 500 rpm steps (`sounds/engines/i5/`, OGG Vorbis).
const I5: [&[u8]; N_LOOPS] = [
    include_bytes!("../sounds/engines/i5/1000.ogg"),
    include_bytes!("../sounds/engines/i5/1500.ogg"),
    include_bytes!("../sounds/engines/i5/2000.ogg"),
    include_bytes!("../sounds/engines/i5/2500.ogg"),
    include_bytes!("../sounds/engines/i5/3000.ogg"),
    include_bytes!("../sounds/engines/i5/3500.ogg"),
    include_bytes!("../sounds/engines/i5/4000.ogg"),
    include_bytes!("../sounds/engines/i5/4500.ogg"),
    include_bytes!("../sounds/engines/i5/5000.ogg"),
    include_bytes!("../sounds/engines/i5/5500.ogg"),
    include_bytes!("../sounds/engines/i5/6000.ogg"),
    include_bytes!("../sounds/engines/i5/6500.ogg"),
    include_bytes!("../sounds/engines/i5/7000.ogg"),
    include_bytes!("../sounds/engines/i5/7500.ogg"),
    include_bytes!("../sounds/engines/i5/8000.ogg"),
    include_bytes!("../sounds/engines/i5/8500.ogg"),
    include_bytes!("../sounds/engines/i5/9000.ogg"),
];
/// The i6 steady-rpm loops, 1000-9000 rpm in 500 rpm steps (`sounds/engines/i6/`, OGG Vorbis).
const I6: [&[u8]; N_LOOPS] = [
    include_bytes!("../sounds/engines/i6/1000.ogg"),
    include_bytes!("../sounds/engines/i6/1500.ogg"),
    include_bytes!("../sounds/engines/i6/2000.ogg"),
    include_bytes!("../sounds/engines/i6/2500.ogg"),
    include_bytes!("../sounds/engines/i6/3000.ogg"),
    include_bytes!("../sounds/engines/i6/3500.ogg"),
    include_bytes!("../sounds/engines/i6/4000.ogg"),
    include_bytes!("../sounds/engines/i6/4500.ogg"),
    include_bytes!("../sounds/engines/i6/5000.ogg"),
    include_bytes!("../sounds/engines/i6/5500.ogg"),
    include_bytes!("../sounds/engines/i6/6000.ogg"),
    include_bytes!("../sounds/engines/i6/6500.ogg"),
    include_bytes!("../sounds/engines/i6/7000.ogg"),
    include_bytes!("../sounds/engines/i6/7500.ogg"),
    include_bytes!("../sounds/engines/i6/8000.ogg"),
    include_bytes!("../sounds/engines/i6/8500.ogg"),
    include_bytes!("../sounds/engines/i6/9000.ogg"),
];
/// The v6 steady-rpm loops, 1000-9000 rpm in 500 rpm steps (`sounds/engines/v6/`, OGG Vorbis).
const V6: [&[u8]; N_LOOPS] = [
    include_bytes!("../sounds/engines/v6/1000.ogg"),
    include_bytes!("../sounds/engines/v6/1500.ogg"),
    include_bytes!("../sounds/engines/v6/2000.ogg"),
    include_bytes!("../sounds/engines/v6/2500.ogg"),
    include_bytes!("../sounds/engines/v6/3000.ogg"),
    include_bytes!("../sounds/engines/v6/3500.ogg"),
    include_bytes!("../sounds/engines/v6/4000.ogg"),
    include_bytes!("../sounds/engines/v6/4500.ogg"),
    include_bytes!("../sounds/engines/v6/5000.ogg"),
    include_bytes!("../sounds/engines/v6/5500.ogg"),
    include_bytes!("../sounds/engines/v6/6000.ogg"),
    include_bytes!("../sounds/engines/v6/6500.ogg"),
    include_bytes!("../sounds/engines/v6/7000.ogg"),
    include_bytes!("../sounds/engines/v6/7500.ogg"),
    include_bytes!("../sounds/engines/v6/8000.ogg"),
    include_bytes!("../sounds/engines/v6/8500.ogg"),
    include_bytes!("../sounds/engines/v6/9000.ogg"),
];
/// The v8 steady-rpm loops, 1000-9000 rpm in 500 rpm steps (`sounds/engines/v8/`, OGG Vorbis).
const V8: [&[u8]; N_LOOPS] = [
    include_bytes!("../sounds/engines/v8/1000.ogg"),
    include_bytes!("../sounds/engines/v8/1500.ogg"),
    include_bytes!("../sounds/engines/v8/2000.ogg"),
    include_bytes!("../sounds/engines/v8/2500.ogg"),
    include_bytes!("../sounds/engines/v8/3000.ogg"),
    include_bytes!("../sounds/engines/v8/3500.ogg"),
    include_bytes!("../sounds/engines/v8/4000.ogg"),
    include_bytes!("../sounds/engines/v8/4500.ogg"),
    include_bytes!("../sounds/engines/v8/5000.ogg"),
    include_bytes!("../sounds/engines/v8/5500.ogg"),
    include_bytes!("../sounds/engines/v8/6000.ogg"),
    include_bytes!("../sounds/engines/v8/6500.ogg"),
    include_bytes!("../sounds/engines/v8/7000.ogg"),
    include_bytes!("../sounds/engines/v8/7500.ogg"),
    include_bytes!("../sounds/engines/v8/8000.ogg"),
    include_bytes!("../sounds/engines/v8/8500.ogg"),
    include_bytes!("../sounds/engines/v8/9000.ogg"),
];

/// The loops' rate, Hz (every bank is 44.1 kHz mono).
const WAVE_RATE: f64 = RATE as f64;

/// One decoded bank: its loops' samples at [`WAVE_RATE`], shared by every voice of the type (decoded once; the
/// mixer then sets the voice without allocating).
fn decode(bytes: &[u8]) -> Arc<Wave> {
    let mut wave = Wave::decode_ogg(bytes).expect("an engine loop is valid OGG Vorbis");
    // The mixer voices run in the 16-bit range; the bank player renders ±1, so scale the normalised
    // recordings down, dropping any DC on the way (a slowed loop must have no thump).
    let mean = wave.samples.iter().sum::<f32>() / wave.samples.len().max(1) as f32;
    for s in wave.samples.iter_mut() {
        *s = (*s - mean) / FULL_SCALE;
    }
    Arc::new(wave)
}

fn decoded(bank: &[&[u8]; N_LOOPS]) -> Vec<Arc<Wave>> {
    bank.iter().map(|bytes| decode(bytes)).collect()
}

/// The six banks' loops by [`EngineType`] order, each decoded once.
static BANKS: [OnceLock<Vec<Arc<Wave>>>; 6] =
    [OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new()];

/// The decoded loops of `kind`'s bank (in [`RPMS`] order).
fn bank_waves(kind: EngineType) -> &'static [Arc<Wave>] {
    let (slot, bank) = match kind {
        EngineType::I4 => (&BANKS[0], &I4),
        EngineType::Boxer4 => (&BANKS[1], &BOXER4),
        EngineType::I5 => (&BANKS[2], &I5),
        EngineType::I6 => (&BANKS[3], &I6),
        EngineType::V6 => (&BANKS[4], &V6),
        EngineType::V8 => (&BANKS[5], &V8),
    };
    slot.get_or_init(|| decoded(bank))
}

/// The default engine bank's voice: a loop-bank player over one decoded bank.
///
/// Deterministic: the same params and input sequence render the same samples bit by bit (the loops start at their
/// first sample, the resampling and the filter are fixed; the seed only keeps the constructor's shape).
#[derive(Debug, Clone)]
pub struct SynthEngine {
    params: EngineParams,
    waves: &'static [Arc<Wave>],
    rate: f64,
    /// Each loop's playback position, samples: only the bracketing loops advance, from where they left off.
    pos: [f64; N_LOOPS],
    /// The off-throttle low-pass's state.
    off_lp: OnePole,
    /// The rev-limit sputter's phase, 0..1.
    limit_phase: f64,
}

impl SynthEngine {
    /// The loops bracketing `rpm` and its place between them: each alone at and past the edges.
    fn bracket(rpm: f32) -> (usize, usize, f32) {
        let sel = rpm.clamp(RPMS[0], RPMS[N_LOOPS - 1]);
        if sel <= RPMS[0] {
            (0, 0, 0.0)
        } else if sel >= RPMS[N_LOOPS - 1] {
            (N_LOOPS - 1, N_LOOPS - 1, 0.0)
        } else {
            let hi = RPMS.iter().position(|&r| r >= sel).unwrap_or(N_LOOPS - 1);
            ((hi - 1), hi, (sel - RPMS[hi - 1]) / (RPMS[hi] - RPMS[hi - 1]))
        }
    }
    /// The playback pitches at `rpm` for the `lo`/`hi` loops: rpm over each loop's rpm.
    fn pitches(rpm: f32, lo: usize, hi: usize) -> (f64, f64) {
        (f64::from(rpm / RPMS[lo]), f64::from(rpm / RPMS[hi]))
    }

    /// The voice for `params` at `rate` Hz output, noise seeded with `seed` (kept for the constructor's shape;
    /// the loops start at their first sample).
    pub fn new(params: EngineParams, rate: u32, seed: u32) -> SynthEngine {
        let _ = seed;
        let rate = rate.max(8000);
        SynthEngine {
            params: params.sanitized(),
            waves: bank_waves(params.sanitized().bank()),
            rate: rate as f64,
            pos: [0.0; N_LOOPS],
            off_lp: OnePole::new(rate, OFF_CUTOFF),
            limit_phase: 0.0,
        }
    }

    /// This step's inputs: `rpm` (0..=25000), `load` the throttle 0..=1, `boost` the charge pressure ratio (ignored:
    /// the loops carry no turbo, the retail turbo voice plays). Renders mono samples into `out`, overwriting it.
    pub fn render(&mut self, rpm: f32, load: f32, boost: f32, out: &mut [f32]) {
        let _ = boost;
        let rpm = if rpm.is_finite() { rpm.clamp(0.0, 25_000.0) } else { 0.0 };
        let load = if load.is_finite() { load.clamp(0.0, 1.0) } else { 0.0 };
        let params = self.params;
        // The loops bracketing the rpm (each alone at and past the edges), and the rpm's place between them.
        let (lo, hi, t) = Self::bracket(rpm);
        // Equal-power crossfade: full level whatever the rpm, no dip halfway.
        let (g_lo, g_hi) = ((t * PI / 2.0).cos(), (t * PI / 2.0).sin());
        let conv = WAVE_RATE / self.rate;
        let (pitch_lo, pitch_hi) = Self::pitches(rpm, lo, hi);
        let step_lo = pitch_lo * conv;
        let step_hi = pitch_hi * conv;
        let over = rpm > params.max_rpm;
        let duty = (1.0 - (rpm - params.max_rpm) / (0.03 * params.max_rpm)).clamp(0.15, 1.0);
        let dt = 1.0 / self.rate;
        for sample in out.iter_mut() {
            self.limit_phase = (self.limit_phase + f64::from(LIMIT_HZ) * dt).fract();
            let a = interpolate(&self.waves[lo].samples, true, self.pos[lo], step_lo);
            self.pos[lo] += step_lo;
            let b = if hi == lo {
                0.0
            } else {
                let b = interpolate(&self.waves[hi].samples, true, self.pos[hi], step_hi);
                self.pos[hi] += step_hi;
                b
            };
            let on = g_lo * a + g_hi * b;
            let off = self.off_lp.run(on) * OFF_GAIN;
            let mut y = load * on + (1.0 - load) * off;
            if over && self.limit_phase as f32 >= duty {
                y *= 0.12;
            }
            *sample = (CALIBRATION * y).clamp(-1.0, 1.0);
        }
    }

    /// The bank this voice plays.
    pub fn bank(&self) -> EngineType {
        self.params.bank()
    }
}

/// The number after the atom `key` in `items` or any sublist, the first found (the `.lsp` readers' shape).
fn deep_value(items: &[lsp::Node], key: &str) -> Option<f32> {
    items
        .windows(2)
        .find_map(|w| match w {
            [lsp::Node::Atom(k), lsp::Node::Atom(v)] if k == key => v.parse().ok(),
            _ => None,
        })
        .or_else(|| {
            items.iter().find_map(|n| match n {
                lsp::Node::List(sub) => deep_value(sub, key),
                _ => None,
            })
        })
}

/// The RSF install holding the pack at `path`: `<root>` of `<root>/rsfdata/cars/<pack>` (as `rbr-standalone`'s
/// car identity finds it).
fn rsf_root(path: &std::path::Path) -> Option<&std::path::Path> {
    let cars = path.parent()?;
    let rsfdata = cars.parent()?;
    let named = |p: &std::path::Path, name: &str| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name));
    (named(cars, "cars") && named(rsfdata, "rsfdata")).then(|| rsfdata.parent()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> EngineParams {
        EngineParams { cylinders: 4, boxer: false, idle_rpm: 1000.0, max_rpm: 7500.0, turbo: true, displacement_l: 1.6 }
    }

    fn render_all(params: EngineParams, points: &[(f32, f32, f32)], secs: f32) -> Vec<f32> {
        let mut engine = SynthEngine::new(params, RATE, 7);
        let n = (secs * RATE as f32) as usize;
        let mut out = vec![0.0; n];
        let per = n / points.len().max(1);
        for (i, &(rpm, load, boost)) in points.iter().enumerate() {
            let end = (n - i * per).min(per);
            engine.render(rpm, load, boost, &mut out[i * per..i * per + end]);
        }
        out
    }

    #[test]
    fn firing_frequency_is_rpm_times_cylinders_over_120() {
        assert_eq!(params().firing_freq(6000.0), 200.0);
        assert_eq!(EngineParams { cylinders: 3, ..params() }.firing_freq(6000.0), 150.0);
        assert_eq!(EngineParams { cylinders: 6, ..params() }.firing_freq(6000.0), 300.0);
    }

    #[test]
    fn banks_cover_the_cylinder_counts() {
        assert_eq!(EngineType::of(4, false), EngineType::I4);
        assert_eq!(EngineType::of(4, true), EngineType::Boxer4);
        assert_eq!(EngineType::of(5, false), EngineType::I5);
        assert_eq!(EngineType::of(6, false), EngineType::I6);
        assert_eq!(EngineType::of(8, false), EngineType::V8);
        // 3 cylinders play the i4 bank, 2/1 the i4, 10/12 the v8.
        assert_eq!(EngineType::of(3, false), EngineType::I4);
        assert_eq!(EngineType::of(2, false), EngineType::I4);
        assert_eq!(EngineType::of(1, false), EngineType::I4);
        assert_eq!(EngineType::of(10, false), EngineType::V8);
        assert_eq!(EngineType::of(12, false), EngineType::V8);
        assert_eq!(params().bank(), EngineType::I4);
        assert_eq!(EngineParams { boxer: true, ..params() }.bank(), EngineType::Boxer4);
    }

    #[test]
    fn every_bank_decodes_to_its_loops() {
        for kind in [EngineType::I4, EngineType::Boxer4, EngineType::I5, EngineType::I6, EngineType::V6, EngineType::V8]
        {
            let waves = bank_waves(kind);
            assert_eq!(waves.len(), N_LOOPS, "{kind:?}");
            for (i, wave) in waves.iter().enumerate() {
                assert_eq!(wave.rate, RATE, "{kind:?} loop {i}");
                // About 2 s each, none silent.
                assert!((wave.samples.len() as f32 / RATE as f32 - 2.0).abs() < 0.1, "{kind:?} loop {i}");
                let rms = (wave.samples.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>()
                    / wave.samples.len() as f64)
                    .sqrt();
                assert!((0.1..=0.2).contains(&rms), "{kind:?} loop {i}: {rms}");
            }
        }
    }

    #[test]
    fn render_is_deterministic() {
        let points = [(1000.0, 0.2, 1.0), (4500.0, 0.8, 1.6), (7500.0, 1.0, 2.0), (2000.0, 0.0, 1.1)];
        let (a, b) = (render_all(params(), &points, 2.0), render_all(params(), &points, 2.0));
        assert_eq!(a, b);
        // A fresh engine from the same seed matches bit by bit too.
        let mut engine = SynthEngine::new(params(), RATE, 7);
        let mut out = vec![0.0; a.len()];
        let per = a.len() / points.len();
        for (i, &(rpm, load, boost)) in points.iter().enumerate() {
            engine.render(rpm, load, boost, &mut out[i * per..i * per + per.min(a.len() - i * per)]);
        }
        assert_eq!(out, a);
    }

    /// The NA 4-cyl the calibration measured against (the M3 E30 GrpA's data, `notes/sound.md`): its bank's
    /// op-point mean is the in-car `LOUDNESS` target 0.255.
    fn m3() -> EngineParams {
        EngineParams {
            cylinders: 4,
            boxer: false,
            idle_rpm: 1000.0,
            max_rpm: 8900.0,
            turbo: false,
            displacement_l: 2.3,
        }
    }

    /// The mean RMS over the loudness operating points (2000-6500 rpm at 0.2 and full load), each settled 1 s.
    fn op_mean(params: EngineParams) -> f32 {
        let points = [
            (2000.0, 0.2),
            (2000.0, 1.0),
            (3500.0, 0.2),
            (3500.0, 1.0),
            (5000.0, 0.2),
            (5000.0, 1.0),
            (6500.0, 0.2),
            (6500.0, 1.0),
        ];
        let mut energy = 0.0f64;
        for &(rpm, load) in &points {
            let mut engine = SynthEngine::new(params, RATE, 7);
            let mut out = vec![0.0; RATE as usize];
            engine.render(rpm, load, 1.0, &mut out);
            let steady = &out[RATE as usize / 2..];
            energy += steady.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>() / steady.len() as f64;
        }
        (energy / points.len() as f64).sqrt() as f32
    }

    #[test]
    fn calibrated_to_the_bank_loudness() {
        // The bank's op-point mean is the in-car LOUDNESS target 0.255, within half a dB (measured,
        // `notes/sound.md`).
        let mean = op_mean(m3());
        assert!((0.24..=0.27).contains(&mean), "{mean}");
    }

    #[test]
    fn idle_sits_near_the_mean_like_a_bank() {
        // The measured Fiesta Rally2 FMOD bank's idle sits within a few dB of its mean (limited banks run hot
        // everywhere); the loop bank's, within a few dB more (measured, `notes/sound.md`).
        let mean = op_mean(m3());
        let mut engine = SynthEngine::new(m3(), RATE, 7);
        let mut out = vec![0.0; RATE as usize];
        engine.render(1000.0, 0.05, 1.0, &mut out);
        let steady = &out[RATE as usize / 2..];
        let idle = (steady.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>() / steady.len() as f64).sqrt();
        let under = 20.0 * (mean as f64 / idle).log10();
        assert!((1.0..=8.0).contains(&under), "{under}");
    }

    /// The pack's own data reads through the game's readers: an RSF car and its unpacked folder agree, and the
    /// values are the car's (needs `RBR_RSF`).
    #[test]
    fn params_come_from_the_car_s_own_files() {
        let Some(root) = std::env::var_os("RBR_RSF") else {
            eprintln!("skipping: RBR_RSF not set");
            return;
        };
        let root = std::path::Path::new(&root);
        // The Fiesta R2: Group R2, NGP's turbo flag set, no FMOD bank, not a boxer.
        let params = EngineParams::for_rsf(root, "Ford_Fiesta_R2_ngp6").unwrap();
        assert_eq!(
            params,
            EngineParams {
                cylinders: 4,
                boxer: false,
                idle_rpm: 1000.0,
                max_rpm: 7000.0,
                turbo: true,
                displacement_l: 4.0 * 0.0002498 * 1000.0,
            }
        );
        let dir = root.join("rsfdata/cars/Ford_Fiesta_R2_ngp6");
        let model = dir.join("Cars/x/x.sgc");
        let via_model = EngineParams::for_pack_model(&dir, &model).unwrap();
        assert_eq!(via_model, params, "an RSF pack's own name classifies");
        // A Subaru is a boxer (the default bank for it is the boxer4).
        let subaru = EngineParams::for_rsf(root, "Subaru_Impreza_N14_N4_ngp6").unwrap();
        assert!(subaru.boxer);
        assert_eq!(subaru.bank(), EngineType::Boxer4);
    }

    #[test]
    fn the_bracket_pins_the_loops_and_the_place_between() {
        assert_eq!(SynthEngine::bracket(0.0), (0, 0, 0.0));
        assert_eq!(SynthEngine::bracket(1000.0), (0, 0, 0.0));
        assert_eq!(SynthEngine::bracket(9000.0), (16, 16, 0.0));
        assert_eq!(SynthEngine::bracket(25_000.0), (16, 16, 0.0));
        assert_eq!(SynthEngine::bracket(3000.0), (3, 4, 1.0));
        let (lo, hi, t) = SynthEngine::bracket(4250.0);
        assert_eq!((lo, hi), (6, 7));
        assert!((t - 0.5).abs() < 1e-6, "{t}");
        // Equal power at the midpoint: no dip halfway.
        let (g_lo, g_hi) = ((t * PI / 2.0).cos(), (t * PI / 2.0).sin());
        assert!((g_lo * g_lo + g_hi * g_hi - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_pitch_is_rpm_over_loop_rpm() {
        // The resampling pitch, exactly: each loop plays pitched by rpm over its own rpm.
        let (lo, hi) = (6, 7);
        assert_eq!((RPMS[lo], RPMS[hi]), (4000.0, 4500.0));
        let (p_lo, p_hi) = SynthEngine::pitches(4100.0, lo, hi);
        assert!((p_lo - 1.025).abs() < 1e-6, "{p_lo}");
        assert!((p_hi - 4100.0 / 4500.0).abs() < 1e-6, "{p_hi}");
        // Past the top the last loop keeps rising with the rpm.
        let (_, p_hi) = SynthEngine::pitches(9500.0, 16, 16);
        assert!((p_hi - 9500.0 / 9000.0).abs() < 1e-6, "{p_hi}");
    }

    #[test]
    fn the_spectrum_moves_up_with_the_rpm() {
        // Renders a semitone-ish apart, the lower on its loop alone: the whole spectrum moves with the pitch.
        let centroid = |rpm: f32| {
            let mut engine = SynthEngine::new(params(), RATE, 7);
            let mut out = vec![0.0; RATE as usize];
            engine.render(rpm, 1.0, 1.5, &mut out);
            let steady = &out[RATE as usize / 2..];
            let n = 8192.min(steady.len());
            let mut num = 0.0f64;
            let mut den = 0.0f64;
            let mut f = 50.0f32;
            while f <= 8000.0 {
                let w = std::f32::consts::TAU * f / RATE as f32;
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (i, &x) in steady[..n].iter().enumerate() {
                    let (s, c) = (w * i as f32).sin_cos();
                    re += f64::from(x) * f64::from(c);
                    im += f64::from(x) * f64::from(s);
                }
                let m = re * re + im * im;
                num += f64::from(f) * m;
                den += m;
                f += 10.0;
            }
            num / den
        };
        let (a, b) = (centroid(2500.0), centroid(7500.0));
        let ratio = b / a;
        eprintln!("centroid 2500->7500: {a} {b}");
        assert!(ratio > 1.5, "{a} {b}");
    }

    /// Goertzel magnitude at `freq` over `samples`.
    fn goertzel(samples: &[f32], freq: f32) -> f32 {
        let w = std::f32::consts::TAU * freq / RATE as f32;
        let (sin, cos) = w.sin_cos();
        let (mut s_prev, mut s_prev2) = (0.0f32, 0.0f32);
        for &x in samples {
            let s = x + 2.0 * cos * s_prev - s_prev2;
            s_prev2 = s_prev;
            s_prev = s;
        }
        (s_prev * s_prev + s_prev2 * s_prev2 - 2.0 * cos * s_prev * s_prev2).sqrt() * sin.abs().max(1e-6)
    }

    #[test]
    fn load_loudens_and_opens_up() {
        let mut engine = SynthEngine::new(params(), RATE, 7);
        let mut shut = vec![0.0; RATE as usize];
        let mut open = vec![0.0; RATE as usize];
        engine.render(4000.0, 0.1, 1.0, &mut shut);
        engine.render(4000.0, 1.0, 2.0, &mut open);
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        let (q, l) = (rms(&shut[RATE as usize / 2..]), rms(&open[RATE as usize / 2..]));
        // About 5 dB louder at full load (the off-throttle gain drop).
        assert!(l > 1.5 * q && l < 2.2 * q, "{q} {l}");
        // Spectral centroid moves up with the load (the low-pass lifts off it).
        let centroid = |s: &[f32]| {
            let mut num = 0.0;
            for k in 1..=8 {
                num += k as f32 * goertzel(s, params().firing_freq(4000.0) * k as f32);
            }
            num
        };
        assert!(centroid(&open[RATE as usize / 2..]) > centroid(&shut[RATE as usize / 2..]));
    }

    #[test]
    fn no_nan_no_clip_across_the_rpm_range() {
        let mut engine = SynthEngine::new(params(), RATE, 7);
        let mut block = vec![0.0; 308];
        let mut peak = 0.0f32;
        for rpm in (0..=20000).step_by(250) {
            for &(load, boost) in &[(0.0, 1.0), (0.5, 1.4), (1.0, 2.2)] {
                engine.render(rpm as f32, load, boost, &mut block);
                for &s in &block {
                    assert!(s.is_finite(), "rpm {rpm} load {load}");
                    peak = peak.max(s.abs());
                }
            }
        }
        assert!(peak <= 1.0, "{peak}");
        // Degenerate inputs degrade to silence, never NaN.
        engine.render(f32::NAN, f32::NAN, f32::NAN, &mut block);
        assert!(block.iter().all(|s| s.is_finite()));
        let mut cold = SynthEngine::new(
            EngineParams {
                cylinders: 0,
                boxer: false,
                idle_rpm: -1.0,
                max_rpm: f32::INFINITY,
                turbo: true,
                displacement_l: 0.0,
            },
            RATE,
            7,
        );
        cold.render(3000.0, 0.8, 1.5, &mut block);
        assert!(block.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn an_hour_in_stays_clean() {
        // f64 positions cannot lose precision over a stage; an hour in, the same steady rpm still renders finite,
        // unclipped and at much the same level.
        let mut engine = SynthEngine::new(params(), RATE, 7);
        let mut first = vec![0.0; RATE as usize];
        engine.render(5000.0, 0.8, 1.6, &mut first);
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        let before = rms(&first);
        for pos in engine.pos.iter_mut() {
            *pos += 3600.0 * RATE as f64;
        }
        let mut later = vec![0.0; RATE as usize];
        engine.render(5000.0, 0.8, 1.6, &mut later);
        assert!(later.iter().all(|s| s.is_finite()));
        assert!(later.iter().map(|s| s.abs()).fold(0.0f32, f32::max) <= 1.0);
        assert!((rms(&later) / before - 1.0).abs() < 0.3, "{before} {}", rms(&later));
    }

    #[test]
    fn cost_is_far_under_budget() {
        // The live budget is well under 1 ms per 7 ms step (308 samples at 44.1 kHz).
        let mut engine = SynthEngine::new(params(), RATE, 7);
        let mut block = vec![0.0; 308];
        engine.render(1000.0, 0.2, 1.0, &mut block); // warm the tables and the filter
        let start = std::time::Instant::now();
        let mut blocks = 0;
        for rpm in (800..=8000).step_by(100) {
            engine.render(rpm as f32, 0.7, 1.6, &mut block);
            blocks += 1;
        }
        let per = start.elapsed() / blocks;
        eprintln!("synth_engine: {per:?} per 308-sample block");
        assert!(per.as_micros() < 1000, "{per:?}");
    }
}
