//! The mixer's voices and filters: the looping and one-shot sample voices, the gains that move toward their target,
//! the plain balance, the band-limited interpolation, the loop seams and the one-shots' edges (ours) and the one-pole
//! low-pass of `E32Flt`.

use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

use crate::data::Wave;
use crate::places::Source;
use crate::voice::Material;

/// The interpolation's taps per output sample and its table's phases (fractions of a sample).
const TAPS: usize = 16;
const PHASES: usize = 256;
/// The cutoffs of the tables, as fractions of the source's Nyquist: a voice read `step` samples apart takes the
/// first at or below `1 / step`, so a raised pitch drops what would fold back. Below a quarter (pitch above 4)
/// some aliasing is left.
const BANDS: [f64; 5] = [1.0, 0.75, 0.5, 0.35, 0.25];

/// Each band's polyphase table: for each phase `p` the [`TAPS`] weights of the samples from 7 before to 8 after,
/// read at `p / PHASES` past a sample: a sinc at the band's cutoff under a Blackman window 8 samples wide on each
/// side, each phase scaled to a DC gain of 1.
type Table = [[f32; TAPS]; PHASES + 1];

fn tables() -> &'static [Table; BANDS.len()] {
    static TABLES: std::sync::OnceLock<Box<[Table; BANDS.len()]>> = std::sync::OnceLock::new();
    TABLES.get_or_init(|| {
        let half = (TAPS / 2) as f64;
        Box::new(BANDS.map(|band| {
            std::array::from_fn(|p| {
                let weight = |k: usize| {
                    let x = k as f64 - (half - 1.0) - p as f64 / PHASES as f64;
                    let a = std::f64::consts::PI * x / half;
                    let window = if x.abs() < half { 0.42 + 0.5 * a.cos() + 0.08 * (2.0 * a).cos() } else { 0.0 };
                    let y = std::f64::consts::PI * band * x;
                    let sinc = if y == 0.0 { 1.0 } else { y.sin() / y };
                    sinc * window
                };
                let sum: f64 = (0..TAPS).map(weight).sum();
                std::array::from_fn(|k| (weight(k) / sum) as f32)
            })
        }))
    })
}

/// The sample at `pos` of `samples` (looping, or silent past either end) read `step` samples apart: band-limited
/// interpolation (ours, standing for DirectSound's resampler, which Wine and Windows since Vista run as a FIR), a
/// 16-tap windowed sinc from a precomputed polyphase table whose cutoff is the source's Nyquist, or below the
/// output's when `step` is above 1 (a raised pitch, [`BANDS`]). On a whole sample at `step` 1 or less it is the
/// sample itself.
pub(crate) fn interpolate(samples: &[f32], looping: bool, pos: f64, step: f64) -> f32 {
    let base = pos.floor();
    let phase = ((pos - base) * PHASES as f64).round() as usize;
    let base = base as i64;
    let n = samples.len() as i64;
    if phase == 0 && step <= 1.0 {
        return match base {
            i if looping => samples[i.rem_euclid(n) as usize],
            i => usize::try_from(i).ok().and_then(|i| samples.get(i)).copied().unwrap_or(0.0),
        };
    }
    let band = BANDS.iter().position(|&b| b * step <= 1.0).unwrap_or(BANDS.len() - 1);
    let row = &tables()[band][phase];
    let first = base - (TAPS as i64 / 2 - 1);
    if first >= 0 && first + TAPS as i64 <= n {
        let window = &samples[first as usize..first as usize + TAPS];
        return window.iter().zip(row).map(|(x, h)| x * h).sum();
    }
    let at = |i: i64| match i {
        i if looping => samples[i.rem_euclid(n) as usize],
        i => usize::try_from(i).ok().and_then(|i| samples.get(i)).copied().unwrap_or(0.0),
    };
    row.iter().enumerate().map(|(k, h)| at(first + k as i64) * h).sum()
}

/// The fade over a one-shot's first and last samples, and over a stopped one-shot's rest, seconds (ours: many retail
/// samples start or end far from zero, and a stopped voice would end mid-wave; either clicks).
const EDGE_IN: f32 = 0.001;
const EDGE_OUT: f32 = 0.004;
const RELEASE: f32 = 0.006;
/// The crossfade over a loop's seam, seconds, at most a quarter of the loop (ours).
const SEAM: f32 = 0.02;

/// `wave` scaled to RMS `rms` (silence stays as it is).
pub(crate) fn at_rms(wave: &Wave, rms: f32) -> Wave {
    let x = &wave.samples;
    let now = (x.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32;
    let scale = if now > 0.0 { rms / now } else { 1.0 };
    Wave { rate: wave.rate, samples: x.iter().map(|s| s * scale).collect() }
}

/// `wave` as a loop without a step at its seam (ours): its last samples fade into its first, which are then left out,
/// so the loop is shorter by the fade and the samples on either side of the seam are the recording's own neighbours.
pub(crate) fn seamless(wave: &Wave) -> Wave {
    let x = &wave.samples;
    let fade = ((SEAM * wave.rate as f32) as usize).min(x.len() / 4);
    if fade == 0 {
        return wave.clone();
    }
    let start = x.len() - fade;
    let samples = (fade..x.len())
        .map(|i| match i.checked_sub(start) {
            Some(k) => {
                let w = 0.5 - 0.5 * (PI * (k as f32 + 0.5) / fade as f32).cos();
                x[i] * (1.0 - w) + x[k] * w
            }
            None => x[i],
        })
        .collect();
    Wave { rate: wave.rate, samples }
}

/// A gain that moves toward its target.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Gain {
    pub now: f32,
    pub target: f32,
}

impl Gain {
    pub(crate) fn next(&mut self, k: f32) -> f32 {
        self.now += (self.target - self.now) * k;
        self.now
    }
}

/// The left and right gains of a voice on side `pan` (-1 left to 1 right): a plain balance, both 1 in the middle
/// (ours).
pub(crate) fn balance(pan: f32) -> [f32; 2] {
    [(1.0 - pan).min(1.0), (1.0 + pan).min(1.0)]
}

/// A looping sample voice.
#[derive(Debug, Clone, Default)]
pub(crate) struct LoopVoice {
    pub wave: Arc<Wave>,
    pub pos: f64,
    pub pitch: f32,
    pub gain: Gain,
    pub pan: f32,
    /// The in-car low-pass, when it takes one.
    pub low_pass: Option<OnePole>,
    /// An FMOD multi instrument's recordings ([`LoopVoice::playlist`]): at each wrap the next is one of the others.
    pub playlist: Vec<Arc<Wave>>,
    /// The playlist's entry playing, and the state that picks the next (xorshift).
    pub entry: usize,
    pub pick: u32,
    /// The engine cycles in the loop, for one that starts where the others' crank stands ([`in_step`]; `None`: at its
    /// own place).
    pub cycles: Option<f32>,
    /// A bed of the place it is heard at ([`LoopVoice::bed`]).
    pub wander: Option<Wander>,
}

/// A bed's stretches: the samples left of this one, and while it fades in the last one's place and how far the fade is.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Wander {
    left: f64,
    last: Option<(f64, f32)>,
}

/// How long a bed plays on from one place, and how far on the next is, in lengths of its loop: far enough that the two
/// are different sounds. The seconds one fades into the other.
const STRETCH: [f64; 2] = [0.25, 0.6];
const LEAP: [f64; 2] = [0.2, 0.8];
const LEAP_FADE: f32 = 0.4;

/// Puts each of `loops` that starts sounding where the crank stands in the loudest one that sounds already (ours): loops
/// of whole engine cycles that begin at the same crank angle and play at the same engine speed then cross over in step,
/// not at whatever phase each was left at, which dips the level as they cancel.
pub(crate) fn in_step(loops: &mut [(LoopVoice, usize)]) {
    // The place in a loop, in engine cycles.
    let at = |v: &LoopVoice| Some(v.pos / v.wave.samples.len() as f64 * f64::from(v.cycles?));
    let sounding = loops.iter().filter(|(v, _)| v.gain.now >= 1e-5).filter_map(|(v, _)| Some((v.gain.now, at(v)?)));
    let Some((_, crank)) = sounding.max_by(|a, b| a.0.total_cmp(&b.0)) else { return };
    for (v, _) in loops.iter_mut().filter(|(v, _)| v.gain.now < 1e-5 && v.gain.target > 0.0) {
        if let (Some(cycles), Some(old)) = (v.cycles, at(v)) {
            let n = v.wave.samples.len() as f64;
            v.pos = (old.floor() + crank.fract()) / f64::from(cycles) * n % n;
        }
    }
}

impl LoopVoice {
    /// A loop over an FMOD multi instrument's playlist, from its first entry; each time an entry ends another is
    /// picked at random, never the one that ended (ours: FMOD's random and shuffle modes are not told apart).
    /// `seed` keeps the picks of different voices apart.
    pub(crate) fn playlist(waves: Vec<Arc<Wave>>, seed: u32) -> LoopVoice {
        let wave = waves.first().cloned().unwrap_or_default();
        let playlist = if waves.len() > 1 && waves.iter().all(|w| !w.samples.is_empty()) { waves } else { Vec::new() };
        LoopVoice { wave, pitch: 1.0, playlist, pick: seed.wrapping_mul(0x9e37_79b9) | 1, ..LoopVoice::default() }
    }

    /// A loop of birds or people (ours): it plays in stretches from here and there in the recording, each faded into the
    /// next, as a song or a shout that comes back in the same order every few seconds is soon known by heart.
    pub(crate) fn bed(wave: Arc<Wave>, seed: u32) -> LoopVoice {
        let left = wave.samples.len() as f64 * STRETCH[1];
        LoopVoice { wander: Some(Wander { left, last: None }), ..LoopVoice::playlist(vec![wave], seed) }
    }

    /// The next pick (xorshift).
    fn roll(&mut self) -> u32 {
        self.pick ^= self.pick << 13;
        self.pick ^= self.pick >> 17;
        self.pick ^= self.pick << 5;
        self.pick
    }

    /// The playlist's next entry, at a wrap.
    fn next_entry(&mut self) {
        let n = self.playlist.len();
        if n < 2 {
            return;
        }
        self.entry = (self.entry + 1 + self.roll() as usize % (n - 1)) % n;
        self.wave = self.playlist[self.entry].clone();
    }

    /// A bed's sample `s` with what is left of its last stretch, `step` samples on; at a stretch's end, the leap to the
    /// next. The two are different sounds, so they cross over by equal power.
    fn wander(&mut self, s: f32, step: f64, rate: u32) -> f32 {
        let Some(mut w) = self.wander else { return s };
        let n = self.wave.samples.len() as f64;
        let s = match w.last {
            Some((at, x)) => {
                let (new, old) = (x * FRAC_PI_2).sin_cos();
                let x = x + 1.0 / (LEAP_FADE * rate as f32);
                w.last = (x < 1.0).then_some(((at + step) % n, x));
                s * new + interpolate(&self.wave.samples, true, at, step) * old
            }
            None => s,
        };
        w.left -= step;
        if w.left <= 0.0 && w.last.is_none() {
            let [stretch, leap] =
                [STRETCH, LEAP].map(|[a, b]| (a + (b - a) * f64::from(self.roll()) / f64::from(u32::MAX)) * n);
            (w.left, w.last) = (stretch, Some((self.pos, 0.0)));
            self.pos = (self.pos + leap) % n;
        }
        self.wander = Some(w);
        s
    }

    /// Whether it sounds (or is fading in or out).
    pub(crate) fn audible(&mut self) -> bool {
        if self.wave.samples.is_empty() || (self.gain.target == 0.0 && self.gain.now.abs() < 1e-5) {
            self.gain.now = 0.0;
            return false;
        }
        true
    }

    pub(crate) fn add(&mut self, out: &mut [[f32; 2]], rate: u32, k: f32) {
        let side = balance(self.pan);
        self.each(out.len(), rate, k, |i, s| {
            out[i][0] += s * side[0];
            out[i][1] += s * side[1];
        });
    }

    /// Adds it to the mono `out` at `scale` (an FMOD bus).
    pub(crate) fn add_mono(&mut self, out: &mut [f32], rate: u32, k: f32, scale: f32) {
        self.each(out.len(), rate, k, |i, s| out[i] += s * scale);
    }

    fn each(&mut self, len: usize, rate: u32, k: f32, mut f: impl FnMut(usize, f32)) {
        if !self.audible() {
            return;
        }
        let mut n = self.wave.samples.len() as f64;
        let mut step = f64::from(self.pitch) * f64::from(self.wave.rate) / f64::from(rate);
        for i in 0..len {
            let s = interpolate(&self.wave.samples, true, self.pos, step);
            let s = self.wander(s, step, rate);
            let s = self.low_pass.as_mut().map_or(s, |f| f.run(s));
            f(i, s * self.gain.next(k));
            self.pos += step;
            if self.pos >= n {
                self.pos %= n;
                if !self.playlist.is_empty() {
                    self.next_entry();
                    n = self.wave.samples.len() as f64;
                    step = f64::from(self.pitch) * f64::from(self.wave.rate) / f64::from(rate);
                    self.pos %= n;
                }
            }
        }
    }
}

/// A one-shot playing.
#[derive(Debug, Clone)]
pub(crate) struct Playing {
    pub wave: Arc<Wave>,
    pub pos: f64,
    pub gain: f32,
    pub pan: f32,
    /// Where on the car it plays, for the [`super::stage`]; `None` plays on side `pan` there too.
    pub source: Option<Source>,
    /// One of the ranged impacts (they are capped, [`MAX_RANGED`](super::MAX_RANGED)).
    pub ranged: bool,
    /// The playback rate (1 = the recorded rate).
    pub pitch: f32,
    /// The one voice it plays on, for the shots that have one ([`Repeat`](crate::voice::Repeat)).
    pub family: Option<Family>,
    /// Once stopped, the output samples left of its fade ([`Playing::stop`]).
    pub release: Option<f32>,
    /// The in-car low-pass, when it takes one.
    pub low_pass: Option<OnePole>,
}

/// The one-shots that each have one voice (`CCarSound +0x41700`, `+0x41704`, `+0x41708`, `+0x108c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    ExhaustPop,
    Pop,
    Bang,
    Fire,
    /// `+0x1084`.
    Ignition,
    /// `E31Turbo +0x7c`.
    BlowOff,
}

impl Playing {
    pub(crate) fn new(wave: Arc<Wave>, gain: f32) -> Playing {
        Playing {
            wave,
            pos: 0.0,
            gain,
            pan: 0.0,
            source: None,
            ranged: false,
            pitch: 1.0,
            family: None,
            release: None,
            low_pass: None,
        }
    }

    /// Fades it out over [`RELEASE`] instead of ending at once.
    pub(crate) fn stop(&mut self, rate: u32) {
        self.release.get_or_insert(RELEASE * rate as f32);
    }

    /// Adds the sample to `out`; false once it has ended.
    pub(crate) fn add(&mut self, out: &mut [[f32; 2]], rate: u32) -> bool {
        let side = balance(self.pan).map(|g| g * self.gain);
        self.each(out.len(), rate, |i, s| {
            out[i][0] += s * side[0];
            out[i][1] += s * side[1];
        })
    }

    /// Adds the sample to the mono `out` at `scale` (an FMOD bus); false once it has ended.
    pub(crate) fn add_mono(&mut self, out: &mut [f32], rate: u32, scale: f32) -> bool {
        let g = self.gain * scale;
        self.each(out.len(), rate, |i, s| out[i] += s * g)
    }

    fn each(&mut self, len: usize, rate: u32, mut f: impl FnMut(usize, f32)) -> bool {
        let step = f64::from(self.wave.rate) * f64::from(self.pitch) / f64::from(rate);
        let samples = &self.wave.samples;
        let end = samples.len() as f64;
        let (fade_in, fade_out) =
            (f64::from(EDGE_IN * self.wave.rate as f32), f64::from(EDGE_OUT * self.wave.rate as f32));
        let full = RELEASE * rate as f32;
        for i in 0..len {
            if self.pos >= end || self.release.is_some_and(|r| r <= 0.0) {
                return false;
            }
            let edge = (self.pos / fade_in).min((end - self.pos) / fade_out).min(1.0) as f32;
            let release = self.release.as_mut().map_or(1.0, |r| {
                *r -= 1.0;
                *r / full
            });
            let s = interpolate(samples, false, self.pos, step);
            let s = self.low_pass.as_mut().map_or(s, |f| f.run(s));
            f(i, s * edge * release);
            self.pos += step;
        }
        self.pos < end && self.release.is_none_or(|r| r > 0.0)
    }
}

/// A wheel's surface loops (ours): a voice per material and skid state, each at the summed gain of the wheel's two
/// slots that play it, so a change of surface or skid state crossfades from one loop to the next at the gains' pace
/// instead of swapping the slots' samples at once as 1.02 does. A voice no slot asks for fades out and goes.
#[derive(Debug, Clone, Default)]
pub(crate) struct WheelTyres {
    pub voices: Vec<((Material, bool), LoopVoice)>,
}

impl WheelTyres {
    /// The voice of `key`, made from `wave` (a quarter of its length per `wheel` in, as `WaveParse` and `SetScaled`
    /// start it) at `pitch` when the wheel has none.
    pub(crate) fn voice(
        &mut self,
        key: (Material, bool),
        wave: Option<&Arc<Wave>>,
        wheel: u8,
        pitch: f32,
    ) -> Option<&mut LoopVoice> {
        let at = match self.voices.iter().position(|(k, _)| *k == key) {
            Some(at) => at,
            None => {
                let wave = wave?.clone();
                let pos = wave.samples.len() as f64 * 0.25 * f64::from(wheel);
                self.voices.push((key, LoopVoice { wave, pos, pitch, ..LoopVoice::default() }));
                self.voices.len() - 1
            }
        };
        Some(&mut self.voices[at].1)
    }

    pub(crate) fn add(&mut self, out: &mut [[f32; 2]], rate: u32, k: f32) {
        self.each(|v| v.add(out, rate, k));
    }

    /// Adds them to the mono `out` (a place's bus, [`super::stage`]).
    pub(crate) fn add_mono(&mut self, out: &mut [f32], rate: u32, k: f32) {
        self.each(|v| v.add_mono(out, rate, k, 1.0));
    }

    fn each(&mut self, mut add: impl FnMut(&mut LoopVoice)) {
        self.voices.retain_mut(|(_, v)| {
            add(v);
            v.audible()
        });
    }
}

/// A one-pole low-pass, the bilinear form of `E32Flt` (`E32Flt::Filter` 0x4da1e0) and `E25Engine::Filter80`
/// (0x4b8780): with `p = 2 pi cutoff`, `y = (2r - p) / (2r + p) * y + p / (2r + p) * (x + x')`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct OnePole {
    g1: f32,
    g2: f32,
    y: f32,
    x: f32,
}

impl OnePole {
    pub(crate) fn new(rate: u32, cutoff: f32) -> OnePole {
        let mut f = OnePole::default();
        f.retune(rate, cutoff);
        f
    }

    /// New coefficients, keeping the state.
    pub(crate) fn retune(&mut self, rate: u32, cutoff: f32) {
        let (p, two_rate) = (cutoff * 2.0 * PI, 2.0 * rate as f32);
        (self.g1, self.g2) = ((two_rate - p) / (two_rate + p), p / (two_rate + p));
    }

    pub(crate) fn run(&mut self, x: f32) -> f32 {
        self.y = self.g1 * self.y + self.g2 * self.x + self.g2 * x;
        self.x = x;
        self.y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loop of engine cycles that starts takes its place in the turn from the loudest one playing; one that plays, and
    /// a bank's that has no cycles, stay where they are.
    #[test]
    fn a_starting_loop_joins_the_crank() {
        let voice = |cycles: Option<f32>, samples: usize, pos: f64, now: f32| {
            let wave = Arc::new(Wave { rate: 44_100, samples: vec![0.0; samples] });
            (LoopVoice { wave, pos, cycles, gain: Gain { now, target: 1.0 }, ..LoopVoice::default() }, 0)
        };
        let mut loops = vec![
            // 10 cycles of 100 samples, a quarter into its fourth; then a quieter one.
            voice(Some(10.0), 1000, 325.0, 0.8),
            voice(Some(10.0), 1000, 390.0, 0.2),
            // 20 cycles of 80 samples, left half through its sixth.
            voice(Some(20.0), 1600, 440.0, 0.0),
            voice(None, 1600, 440.0, 0.0),
        ];
        in_step(&mut loops);
        let at: Vec<f64> = loops.iter().map(|(v, _)| v.pos).collect();
        assert!(at.iter().zip([325.0, 390.0, 420.0, 440.0]).all(|(a, b)| (a - b).abs() < 1e-6), "{at:?}");
    }

    /// The amplitude of the `freq` Hz component of `x` at `rate`.
    fn level(x: &[f32], rate: f32, freq: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, &v) in x.iter().enumerate() {
            let a = 2.0 * std::f64::consts::PI * f64::from(freq) * i as f64 / f64::from(rate);
            re += f64::from(v) * a.cos();
            im += f64::from(v) * a.sin();
        }
        ((re * re + im * im).sqrt() * 2.0 / x.len() as f64) as f32
    }

    /// `n` output samples of a `freq` Hz sine at `rate` read `step` samples apart.
    fn resampled(rate: f32, freq: f32, step: f64, n: usize) -> Vec<f32> {
        let x: Vec<f32> =
            (0..(n as f64 * step) as usize + 64).map(|i| (2.0 * PI * freq * i as f32 / rate).sin()).collect();
        (0..n).map(|k| interpolate(&x, false, 32.0 + k as f64 * step, step)).collect()
    }

    #[test]
    fn a_wheels_loops_crossfade_and_the_silent_one_goes() {
        let wave = |v: f32| Arc::new(Wave { rate: 44100, samples: vec![v; 1000] });
        let (gravel, tarmac) = ((Material::Gravel, false), (Material::Tarmac, false));
        let mut wheel = WheelTyres::default();
        let v = wheel.voice(gravel, Some(&wave(1000.0)), 0, 1.0).unwrap();
        v.gain = Gain { now: 1.0, target: 1.0 };
        // The next step asks for tarmac: gravel fades out, tarmac in.
        wheel.voices[0].1.gain.target = 0.0;
        wheel.voice(tarmac, Some(&wave(-1000.0)), 0, 1.0).unwrap().gain.target = 1.0;
        let k = 1.0 - (-1.0 / (44100.0 * 0.05f32)).exp();
        let mut out = vec![[0.0; 2]; 44100];
        wheel.add(&mut out, 44100, k);
        assert!((out[0][0] - 1000.0).abs() < 50.0, "{}", out[0][0]);
        assert!(out.windows(2).all(|w| (w[1][0] - w[0][0]).abs() < 50.0));
        assert!((out[44099][0] + 1000.0).abs() < 1.0);
        assert_eq!(wheel.voices.len(), 1);
        // Without a sample a key makes no voice.
        assert!(wheel.voice((Material::Snow, true), None, 0, 1.0).is_none());
    }

    #[test]
    fn interpolation_keeps_the_tone_and_leaves_no_images() {
        // An 11025 Hz voice's 1 kHz tone at 44100: the tone stays, its images (10025, 12025 Hz) do not.
        let y = resampled(11025.0, 1000.0, 0.25, 44100);
        assert!((level(&y, 44100.0, 1000.0) - 1.0).abs() < 0.01);
        assert!(level(&y, 44100.0, 10025.0) < 1e-3);
        assert!(level(&y, 44100.0, 12025.0) < 1e-3);
    }

    #[test]
    fn a_raised_pitch_drops_what_would_alias() {
        // Played at 3x, 15 kHz becomes 45 kHz, above the output's Nyquist: linear interpolation folds it to 900 Hz.
        let y = resampled(44100.0, 15000.0, 3.0, 44100);
        assert!(level(&y, 44100.0, 900.0) < 1e-3, "{}", level(&y, 44100.0, 900.0));
        // 1.5 kHz at 3x is 4.5 kHz and stays, a little softer (the band's 16 taps).
        let y = resampled(44100.0, 1500.0, 3.0, 44100);
        assert!((0.9..1.0).contains(&level(&y, 44100.0, 4500.0)), "{}", level(&y, 44100.0, 4500.0));
    }

    #[test]
    fn whole_samples_at_the_recorded_rate_are_the_samples() {
        let x = [1.0, -2.0, 3.0];
        assert_eq!(interpolate(&x, true, 4.0, 1.0), -2.0);
        assert_eq!(interpolate(&x, false, 4.0, 1.0), 0.0);
    }

    #[test]
    fn a_playlist_loop_plays_another_entry_at_each_wrap() {
        let waves: Vec<_> = (0..3).map(|k| Arc::new(Wave { rate: 100, samples: vec![k as f32 + 1.0; 4] })).collect();
        let mut voice = LoopVoice { gain: Gain { now: 1.0, target: 1.0 }, ..LoopVoice::playlist(waves, 7) };
        let mut out = vec![0.0; 40];
        voice.add_mono(&mut out, 100, 1.0, 1.0);
        let entries: Vec<f32> = out.chunks(4).map(|c| c[1]).collect();
        assert_eq!(entries[0], 1.0, "{entries:?}");
        assert!(entries.windows(2).all(|w| w[0] != w[1]), "{entries:?}");
        assert!((1..=3).all(|k| entries.contains(&(k as f32))), "{entries:?}");
    }

    #[test]
    fn loops_play_at_their_pitch_and_side() {
        // A 200 Hz sample at half pitch into 100 Hz: one sample a frame, wrapping at the end.
        let wave = Wave { rate: 200, samples: (0..100).map(|i| i as f32).collect() };
        let mut voice = LoopVoice {
            wave: Arc::new(wave),
            pitch: 0.5,
            gain: Gain { now: 1.0, target: 1.0 },
            pos: 0.0,
            pan: 0.5,
            ..LoopVoice::default()
        };
        let mut out = vec![[0.0; 2]; 110];
        voice.add(&mut out, 100, 1.0);
        assert_eq!(out[..3], [[0.0, 0.0], [0.5, 1.0], [1.0, 2.0]]);
        assert_eq!(out[100], [0.0, 0.0]);
    }

    #[test]
    fn a_bed_never_plays_in_the_same_order() {
        // A loop of noise ten seconds long, played for a minute: it keeps its level through every leap, and the second
        // ten seconds are not the first again.
        let mut seed = 1u32;
        let mut noise = || {
            seed = seed.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
            (seed >> 16) as f32 / 32768.0 - 1.0
        };
        let wave = Arc::new(Wave { rate: 1000, samples: (0..10_000).map(|_| noise()).collect() });
        let play = |mut voice: LoopVoice| {
            voice.gain = Gain { now: 1.0, target: 1.0 };
            let mut out = vec![0.0; 60_000];
            voice.add_mono(&mut out, 1000, 1.0, 1.0);
            out
        };
        let power = |x: &[f32]| x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32;
        let again = |x: &[f32]| (0..10_000).map(|i| x[i] * x[10_000 + i]).sum::<f32>() / 10_000.0 / power(x);
        let looped = play(LoopVoice { wave: wave.clone(), pitch: 1.0, ..LoopVoice::default() });
        let bed = play(LoopVoice::bed(wave.clone(), 3));
        assert!(again(&looped) > 0.99, "{}", again(&looped));
        assert!(again(&bed) < 0.5, "{}", again(&bed));
        let whole = power(&bed);
        assert!(bed.chunks(200).all(|x| (0.6..1.6).contains(&(power(x) / whole))));
        assert_eq!(bed, play(LoopVoice::bed(wave, 3)), "the same every drive");
    }

    #[test]
    fn a_seamless_loop_wraps_onto_its_own_neighbours() {
        // A ramp jumps from 999 back to 0 at its seam; the seamless loop ends next to where it starts.
        let wave = Wave { rate: 1000, samples: (0..1000).map(|i| i as f32).collect() };
        let fade = (SEAM * 1000.0) as usize;
        let looped = seamless(&wave);
        assert_eq!(looped.samples.len(), 1000 - fade);
        assert_eq!(looped.samples[0], fade as f32);
        let last = *looped.samples.last().unwrap();
        assert!((last - (fade - 1) as f32).abs() < 10.0, "{last}");
    }

    #[test]
    fn one_shots_fade_at_their_edges_and_when_stopped() {
        let wave = Arc::new(Wave { rate: 1000, samples: vec![1.0; 100] });
        let mut out = vec![[0.0; 2]; 100];
        assert!(!Playing::new(wave.clone(), 1.0).add(&mut out, 1000));
        assert_eq!((out[0][0], out[50][0]), (0.0, 1.0));
        assert!(out[99][0] < 0.5);
        let mut playing = Playing::new(wave, 1.0);
        let mut out = vec![[0.0; 2]; 10];
        assert!(playing.add(&mut out, 1000));
        playing.stop(1000);
        let mut out = vec![[0.0; 2]; 10];
        assert!(!playing.add(&mut out, 1000));
        assert!(out[0][0] > out[3][0] && out[6][0] == 0.0);
    }

    #[test]
    fn the_one_pole_passes_the_lows_and_halves_at_its_cutoff() {
        let mut f = OnePole::new(44100, 300.0);
        assert!((0..2000).map(|_| f.run(1.0)).last().unwrap() > 0.999);
        let mut f = OnePole::new(44100, 300.0);
        let n = 44100;
        let y: Vec<f32> = (0..n).map(|i| f.run((2.0 * PI * 300.0 * i as f32 / 44100.0).sin())).collect();
        let rms = (y[n / 2..].iter().map(|v| v * v).sum::<f32>() / (n / 2) as f32).sqrt() * 2f32.sqrt();
        assert!((rms - 0.707).abs() < 0.02, "{rms}");
    }
}
