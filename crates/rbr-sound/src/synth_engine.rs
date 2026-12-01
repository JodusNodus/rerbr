//! A procedurally synthesised engine sound (ours, phase 4a): an engine for cars without an FMOD bank (37 of RSF's
//! 102 cars) and for disc-less players with no retail `audio.dat`.
//!
//! Pure DSP behind one struct, driven per step by the car's own data (rpm, throttle/load, turbo boost): the mixer
//! renders it through the same engine bus, position, cabin filter and volumes as the retail engine voice
//! (`crate::mixer::Mixer::set_synth`, `crate::Player::use_synth`). The comparison renders, the level calibration
//! and the findings are in `notes/sound.md` ("Synthesised engine").
//!
//! # Model
//!
//! The source-filter family of Baldan, Lachambre, Delle Monache and Boussard, "Physically informed car engine
//! sound synthesis for virtual and augmented environments" (SIVE 2015): a firing-pulse harmonic stack (the
//! source) through a resonant exhaust (the filter), plus intake noise and, on turbo cars, a whistle and a
//! blow-off valve. Chosen over engine-sim's waveguide intake/exhaust (AngeTheGreat, MIT): the waveguide needs
//! per-engine pipe lengths and diameters the car files do not carry, and its calibration is a project of its own;
//! and over granular resynthesis of the retail `.eng` banks: those are retail assets, and they would not cover
//! engines the banks never recorded. The firing-pulse model needs only what the car files do carry
//! ([`EngineParams`]), runs far under budget, and is deterministic sample by sample.
//!
//! Per sample at the output rate, with `f = rpm / 60 * cylinders / 2` the four-stroke firing frequency:
//!
//! - the harmonic stack `k = 1..=8` of `f` (`sin(2 pi k theta)`, one phase accumulator so the harmonics never
//!   drift), amplitudes `k^-tilt` with the tilt from 1.7 (unloaded) to 1.05 (full load), which is the `.eng`
//!   banks' load 0/100 pair in continuous form; a half-order lope term at idle and a few percent of per-firing
//!   amplitude jitter (a hash of the firing index, so the same inputs give the same samples) and combustion
//!   hash (high-passed noise at the firing rate, filling the valleys between the harmonics as a real exhaust's
//!   roughness does) keep it from sounding like an organ;
//! - the exhaust: a low-pass whose cutoff follows the rpm (400 Hz + 0.55 Hz/rpm) and a +6 dB formant peak placed
//!   by the displacement (`1500 * (1.6 / V)^0.25` Hz, 600-2500 Hz), both biquads;
//! - the intake: white noise through a band-pass (900 Hz + 0.35 Hz/rpm), level by `load^1.5`;
//! - turbo cars only: a whistle sine at 2.2-6 kHz by the lagged spool from the boost ratio (a few percent
//!   of firing-rate FM so it is a whistle, not a test tone), and a blow-off burst (high-passed noise, 90 ms
//!   decay) when the boost falls with the throttle shut;
//! - past the rev limit the ignition cuts at 27 Hz (a sputter, not a clamp), then a soft clip.
//!
//! # Per-car data
//!
//! | [`EngineParams`] field | source (no retail assets) | fallback |
//! | --- | --- | --- |
//! | `cylinders` | `car_class::classify` (RSF group/year rules + folder facts, re-exported as `rbr_engine::class`; default 4) | 4; firing order/layout nowhere: even firing assumed |
//! | `idle_rpm` | `IdleRPM_NGP` in the car's `r_<surface>.lsp` | 1000 |
//! | `max_rpm` | `RPMLimit` in the car's `common.lsp` (rpm) | 7500 |
//! | `turbo` | `EngineType_NGP` bit 0 in `common.lsp` (odd = turbo) | false |
//! | `displacement_l` | 4 x `CylinderVolume_NGP` in `common.lsp` (m^3; a quarter of the displacement whatever the cylinder count) | 2.0 l |
//!
//! Nothing is read from FMOD banks or `audio.dat`. The torque curve (`Tq_NN_RPM_NGP` / `Tq_NN_NGP`,
//! `MaxTorque_NGP`) exists per car but is not used yet: the load response is the tilt above, not the curve.

use std::f32::consts::{PI, TAU};

use rbr_formats::{car_class, car_pack, lsp, rsf};

/// The output rate the prototype renders at.
pub const RATE: u32 = 44100;
/// The calibrated output gain (ours, phase 4a step 2): the mean RMS over the [`fmod`](crate::fmod) loudness
/// operating points (2000-6500 rpm at 0.2 and full load) is the in-car [`LOUDNESS`](crate::fmod::LOUDNESS) target
/// 0.255, so the synth sits where a trimmed bank sits in the mix (measured, `notes/sound.md`).
/// Kept beside the DSP so the unit tests pin the absolute level.
pub const CALIBRATION: f32 = 1.2;
/// Harmonic orders kept of the firing frequency.
const ORDERS: usize = 8;
/// The rev-limit sputter rate, Hz.
const LIMIT_HZ: f32 = 27.0;

/// One car's engine, as the car files describe it (sources in the module docs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineParams {
    /// Cylinder count (4-stroke assumed: every car file the rules cover is).
    pub cylinders: u32,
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
    /// with the game's own readers: cylinders from `car_class::classify` (the pack `folder`, its RSF group and
    /// year when known), the idle from `IdleRPM_NGP` (the richest surface file carrying it), `RPMLimit`, the
    /// `EngineType_NGP` turbo bit and `CylinderVolume_NGP`. Whatever a file lacks takes the documented fallback.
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
        let car = car_class::Car { folder: folder.to_owned(), group: group.map(str::to_owned), year };
        Ok(EngineParams {
            cylinders: car_class::classify(&car, turbo).cylinders,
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
                install.find_pack(pack_path).map(|car| (car.pack.clone(), car.group.clone(), car.year))
            })
            .unwrap_or((model_folder, None, None));
        EngineParams::for_pack(&pack, &folder, group.as_deref(), year)
    }

    /// The four-stroke firing frequency at `rpm`, Hz.
    pub fn firing_freq(&self, rpm: f32) -> f32 {
        rpm.max(0.0) / 60.0 * self.cylinders.max(1) as f32 / 2.0
    }

    fn sanitized(&self) -> EngineParams {
        let finite = |x: f32, d: f32| if x.is_finite() { x } else { d };
        EngineParams {
            cylinders: self.cylinders.clamp(1, 12),
            idle_rpm: finite(self.idle_rpm, 1000.0).clamp(400.0, 3000.0),
            max_rpm: finite(self.max_rpm, 7500.0).clamp(3000.0, 20_000.0),
            turbo: self.turbo,
            displacement_l: finite(self.displacement_l, 2.0).clamp(0.5, 8.0),
        }
    }
}

/// A second-order IIR section (transposed direct form II), RBJ cookbook coefficients.
#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn unity() -> Biquad {
        Biquad { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }

    /// Sets low-pass / high-pass / band-pass (constant 0 dB peak gain) / peaking coefficients at `freq` Hz.
    fn set(&mut self, kind: Kind, freq: f32, q: f32, gain_db: f32, rate: f32) {
        let freq = freq.clamp(20.0, rate * 0.45);
        let q = q.clamp(0.3, 6.0);
        let w0 = TAU * freq / rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            Kind::LowPass => {
                let c = (1.0 - cos) / 2.0;
                (c, 1.0 - cos, c, 1.0 + alpha, -2.0 * cos, 1.0 - alpha)
            }
            Kind::HighPass => {
                let c = (1.0 + cos) / 2.0;
                (c, -(1.0 + cos), c, 1.0 + alpha, -2.0 * cos, 1.0 - alpha)
            }
            Kind::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
            Kind::Peaking => {
                let a = 10.0f32.powf(gain_db / 40.0);
                (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a)
            }
        };
        (self.b0, self.b1, self.b2, self.a1, self.a2) = (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0);
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    LowPass,
    HighPass,
    BandPass,
    Peaking,
}

/// The synthesised engine: a pure struct holding the oscillators' and filters' state.
///
/// Deterministic: the same params, seed and input sequence render the same samples bit by bit (the intake noise
/// and the firing jitter come from seeded generators of their own, never the platform RNG).
#[derive(Debug, Clone)]
pub struct SynthEngine {
    params: EngineParams,
    rate: f32,
    seed: u64,
    /// Firing phase within the current firing, 0..1 (wrapped, so f32 keeps its precision over a whole stage).
    theta: f32,
    /// Firings so far: the jitter's hash index, and its parity the half-order lope's sign.
    firings: u64,
    /// The rev-limit sputter's phase, 0..1.
    limit_phase: f32,
    noise: u32,
    exhaust_lp: Biquad,
    exhaust_formant: Biquad,
    intake_bp: Biquad,
    hash_hp: Biquad,
    bov_hp: Biquad,
    whistle_phase: f32,
    spool: f32,
    bov_env: f32,
}

impl SynthEngine {
    /// The synth for `params` at `rate` Hz, noise seeded with `seed`.
    pub fn new(params: EngineParams, rate: u32, seed: u32) -> SynthEngine {
        let rate = rate.max(8000) as f32;
        let mut engine = SynthEngine {
            params: params.sanitized(),
            rate,
            seed: seed as u64 | 1,
            theta: 0.0,
            firings: 0,
            limit_phase: 0.0,
            noise: seed | 1,
            exhaust_lp: Biquad::unity(),
            exhaust_formant: Biquad::unity(),
            intake_bp: Biquad::unity(),
            hash_hp: Biquad::unity(),
            bov_hp: Biquad::unity(),
            whistle_phase: 0.0,
            spool: 0.0,
            bov_env: 0.0,
        };
        engine.retune(1000.0, 0.0);
        engine
    }

    /// This step's inputs: `rpm` (0..=25000), `load` the throttle 0..=1, `boost` the charge pressure ratio
    /// (SND1 `p[3]`, 1.0 without a turbo). Renders mono samples into `out`, overwriting it.
    pub fn render(&mut self, rpm: f32, load: f32, boost: f32, out: &mut [f32]) {
        let rpm = if rpm.is_finite() { rpm.clamp(0.0, 25_000.0) } else { 0.0 };
        let load = if load.is_finite() { load.clamp(0.0, 1.0) } else { 0.0 };
        let boost = if boost.is_finite() { boost.clamp(0.5, 3.0) } else { 1.0 };
        let params = self.params;
        let rpm_n = (rpm / params.max_rpm).clamp(0.0, 1.2);
        self.retune(rpm, load);
        let f_fire = params.firing_freq(rpm);
        let tilt = 1.7 - 0.65 * load;
        let mut amps = [0.0f32; ORDERS];
        let mut sum = 0.0;
        for (k, a) in amps.iter_mut().enumerate() {
            *a = ((k + 1) as f32).powf(-tilt);
            sum += *a;
        }
        // The level grows with the load; the stack is normalised so the tilt alone does not. The floor is low:
        // at (near-)closed throttle an engine pumps little air, so the idle stays under the banks' idle in the mix
        // (measured, `notes/sound.md`; the 0.25 floor left it up to 9 dB loud).
        let scale = 1.15 / sum * (0.12 + 0.88 * load);
        let lope = 0.3 * (1.0 - rpm_n.min(1.0)) * (1.0 - 0.6 * load);
        let dt = 1.0 / self.rate;
        let over = rpm > params.max_rpm;
        let duty = (1.0 - (rpm - params.max_rpm) / (0.03 * params.max_rpm)).clamp(0.15, 1.0);
        let spool_target = if params.turbo { ((boost - 1.0) / 1.2).clamp(0.0, 1.0) } else { 0.0 };
        let attack = 1.0 - (-dt / 0.25).exp();
        let release = 1.0 - (-dt / 0.5).exp();
        for sample in out.iter_mut() {
            self.limit_phase = (self.limit_phase + LIMIT_HZ * dt).fract();
            // The blow-off burst fires while the boost falls with the throttle shut.
            if spool_target < self.spool - 0.02 && load < 0.3 {
                self.bov_env = (self.bov_env + (self.spool - spool_target) * 4.0).min(1.0);
            }
            self.bov_env *= (-dt / 0.09).exp();
            self.spool += (spool_target - self.spool) * if spool_target > self.spool { attack } else { release };
            let mut harm = 0.0;
            if f_fire > 0.5 {
                self.theta += f_fire * dt;
                if self.theta >= 1.0 {
                    self.firings += self.theta as u64;
                    self.theta = self.theta.fract();
                }
                // A few percent of per-firing jitter, most at light load; a hash of the firing index.
                let jitter = 1.0 + 0.06 * (hash01(self.firings, self.seed) - 0.5) * 2.0 * (1.1 - load);
                for (k, a) in amps.iter().enumerate() {
                    harm += a * (TAU * (k + 1) as f32 * self.theta).sin();
                }
                // Half order: a sine over two firings, its sign flipping on odd firings.
                let half = (PI * self.theta).sin() * if self.firings.is_multiple_of(2) { 1.0 } else { -1.0 };
                harm = harm * scale * jitter + lope * half;
                if over && self.limit_phase >= duty {
                    harm *= 0.12;
                }
                harm = self.exhaust_formant.process(self.exhaust_lp.process(harm));
            }
            let breath = self.white();
            let intake = self.intake_bp.process(breath) * 0.10 * load.powf(1.5) * (0.25 + 0.75 * rpm_n.min(1.0));
            // Combustion hash: broadband roughness pulsing at the firing rate, filling the valleys.
            let rough = self.white();
            let hash = self.hash_hp.process(rough) * (0.5 + 0.5 * (TAU * self.theta).sin()) * 0.09 * (0.3 + 0.7 * load);
            let (whistle, bov) = if params.turbo {
                self.whistle_phase = (self.whistle_phase
                    + (2200.0 + 3800.0 * self.spool) * (1.0 + 0.03 * (TAU * self.theta * 2.0).sin()) * dt)
                    .fract();
                // The whistle stays clearly subordinate to the firing stack: a bank has no such narrow line
                // (measured, `notes/sound.md`; 0.03 drew one at 3.5-5.5 kHz).
                let whistle =
                    (TAU * self.whistle_phase).sin() * 0.01 * self.spool * (0.3 + 0.7 * load) * rpm_n.min(1.0);
                let hiss = self.white();
                let bov = self.bov_hp.process(hiss) * self.bov_env * 0.3;
                (whistle, bov)
            } else {
                (0.0, 0.0)
            };
            // Banks idle quietly, then rise steeply off idle: hold the low end down to idle plus a dead zone,
            // gone by a third of the rev range (measured against the M3's bank, `notes/sound.md`; shallower
            // trims left the idle up to 9 dB loud).
            let idle_trim = 0.18 + 0.82 * ((rpm_n - 0.09) / 0.21).clamp(0.0, 1.0);
            let y = (harm + intake + hash + whistle + bov) * idle_trim;
            // A soft clip past it, then a clamp: the rare peaks past 1 (the calibration's gain on extreme
            // corners) never leave the synth hot.
            *sample = (CALIBRATION * 0.85 * y / (1.0 + 0.3 * y.abs())).clamp(-1.0, 1.0);
        }
    }

    /// One filter refresh per block: the rpm-following cutoffs and the displacement's formant.
    fn retune(&mut self, rpm: f32, load: f32) {
        let rate = self.rate;
        self.exhaust_lp.set(Kind::LowPass, 400.0 + 0.55 * rpm, 0.7, 0.0, rate);
        let formant = (1500.0 * (1.6 / self.params.displacement_l).powf(0.25)).clamp(600.0, 2500.0);
        self.exhaust_formant.set(Kind::Peaking, formant, 1.2, 6.0 * (0.4 + 0.6 * load), rate);
        self.intake_bp.set(Kind::BandPass, 900.0 + 0.35 * rpm, 0.8, 0.0, rate);
        self.hash_hp.set(Kind::HighPass, 1200.0, 0.7, 0.0, rate);
        self.bov_hp.set(Kind::HighPass, 3000.0, 0.7, 0.0, rate);
    }

    /// White noise in -1..=1 from the synth's own LCG.
    fn white(&mut self) -> f32 {
        self.noise = self.noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.noise >> 8) as f32 / 8_388_608.0 - 1.0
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

/// A deterministic 0..1 hash of a firing index and the seed (splitmix64 of their mix).
fn hash01(n: u64, seed: u64) -> f32 {
    let mut z = n.wrapping_add(seed).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) as f32 / u64::MAX as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> EngineParams {
        EngineParams { cylinders: 4, idle_rpm: 1000.0, max_rpm: 7500.0, turbo: true, displacement_l: 1.6 }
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
    /// op-point mean is the in-car `LOUDNESS` target 0.255, its idle 14.6 dB under that.
    fn m3() -> EngineParams {
        EngineParams { cylinders: 4, idle_rpm: 1000.0, max_rpm: 8900.0, turbo: false, displacement_l: 2.3 }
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
        // The synth's op-point mean is the in-car LOUDNESS target 0.255, within half a dB (measured, `notes/sound.md`).
        let mean = op_mean(m3());
        assert!((0.24..=0.27).contains(&mean), "{mean}");
    }

    #[test]
    fn idle_sits_under_the_bank_idle() {
        // The bank's idle is 14.6 dB under its mean; the synth's within a few dB of that (measured, `notes/sound.md`).
        let mean = op_mean(m3());
        let mut engine = SynthEngine::new(m3(), RATE, 7);
        let mut out = vec![0.0; RATE as usize];
        engine.render(1000.0, 0.05, 1.0, &mut out);
        let steady = &out[RATE as usize / 2..];
        let idle = (steady.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>() / steady.len() as f64).sqrt();
        let under = 20.0 * (mean as f64 / idle).log10();
        assert!((11.0..=17.0).contains(&under), "{under}");
    }

    #[test]
    fn whistle_stays_subordinate() {
        // The whistle's own energy in 3.5-5.5 kHz is a small share of the full-spool energy (measured,
        // `notes/sound.md`): the turbo and non-turbo renders differ only in it, so their band difference is it.
        let band = |turbo: bool| {
            let mut engine = SynthEngine::new(EngineParams { turbo, ..params() }, RATE, 7);
            let mut out = vec![0.0; RATE as usize * 2];
            engine.render(6500.0, 1.0, 2.0, &mut out);
            let steady = &out[RATE as usize..];
            let mut hp = Biquad::unity();
            hp.set(Kind::HighPass, 3500.0, 0.7, 0.0, RATE as f32);
            let mut lp = Biquad::unity();
            lp.set(Kind::LowPass, 5500.0, 0.7, 0.0, RATE as f32);
            let (mut band, mut total) = (0.0f64, 0.0f64);
            for &s in steady {
                let y = f64::from(lp.process(hp.process(s)));
                band += y * y;
                total += f64::from(s) * f64::from(s);
            }
            (band, total)
        };
        let (on, total) = band(true);
        let (off, _) = band(false);
        let share = 10.0 * ((on - off) / total).log10();
        assert!(share < -33.0, "{share}");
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
        // The Fiesta R2: Group R2, NGP's turbo flag set, no FMOD bank.
        let params = EngineParams::for_rsf(root, "Ford_Fiesta_R2_ngp6").unwrap();
        assert_eq!(
            params,
            EngineParams {
                cylinders: 4,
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
    }

    /// Goertzel magnitude at `freq` over `samples`.
    fn goertzel(samples: &[f32], freq: f32) -> f32 {
        let w = TAU * freq / RATE as f32;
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
    fn the_fundamental_is_the_firing_frequency() {
        for cylinders in [3, 4, 5, 6] {
            let params = EngineParams { cylinders, ..params() };
            let mut engine = SynthEngine::new(params, RATE, 7);
            let mut out = vec![0.0; RATE as usize];
            engine.render(3000.0, 0.8, 1.5, &mut out);
            let steady = &out[RATE as usize / 2..];
            let f0 = params.firing_freq(3000.0);
            let fund = goertzel(steady, f0);
            // No strong half-order-plus neighbour: 1.5x the firing frequency stays well under it.
            assert!(fund > 3.0 * goertzel(steady, 1.5 * f0), "cyl {cylinders}: {fund}");
            // And the firing frequency moves with the cylinder count, not the filters.
            assert!((f0 - 3000.0 / 60.0 * cylinders as f32 / 2.0).abs() < 1e-3);
        }
    }

    #[test]
    fn load_brightens_and_loudens() {
        let mut engine = SynthEngine::new(params(), RATE, 7);
        let mut quiet = vec![0.0; RATE as usize];
        let mut loud = vec![0.0; RATE as usize];
        engine.render(4000.0, 0.1, 1.0, &mut quiet);
        engine.render(4000.0, 1.0, 2.0, &mut loud);
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        let (q, l) = (rms(&quiet[RATE as usize / 2..]), rms(&loud[RATE as usize / 2..]));
        // About 13 dB louder at full load (the tilt and the formant carry the rest of the difference).
        assert!(l > 1.8 * q, "{q} {l}");
        // Spectral centroid moves up with the load (the tilt flattens).
        let centroid = |s: &[f32]| {
            let mut num = 0.0;
            for k in 1..=8 {
                num += k as f32 * goertzel(s, params().firing_freq(4000.0) * k as f32);
            }
            num
        };
        assert!(centroid(&loud[RATE as usize / 2..]) > centroid(&quiet[RATE as usize / 2..]));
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
            EngineParams { cylinders: 0, idle_rpm: -1.0, max_rpm: f32::INFINITY, turbo: true, displacement_l: 0.0 },
            RATE,
            7,
        );
        cold.render(3000.0, 0.8, 1.5, &mut block);
        assert!(block.iter().all(|s| s.is_finite()));
    }

    /// An hour in, the phases stay wrapped: the same steady block sounds as it did at the start.
    #[test]
    fn an_hour_in_sounds_the_same() {
        let mut engine = SynthEngine::new(params(), RATE, 7);
        let mut first = vec![0.0; RATE as usize];
        engine.render(5000.0, 0.8, 1.6, &mut first);
        engine.firings += 3600 * 166;
        engine.theta = 0.999;
        let mut later = vec![0.0; RATE as usize];
        engine.render(5000.0, 0.8, 1.6, &mut later);
        let f0 = params().firing_freq(5000.0);
        for k in 1..=4 {
            let (a, b) = (
                goertzel(&first[RATE as usize / 2..], k as f32 * f0),
                goertzel(&later[RATE as usize / 2..], k as f32 * f0),
            );
            assert!((a - b).abs() < 0.1 * a, "order {k}: {a} {b}");
        }
    }

    #[test]
    fn cost_is_far_under_budget() {
        // The live budget is well under 1 ms per 7 ms step (308 samples at 44.1 kHz).
        let mut engine = SynthEngine::new(params(), RATE, 7);
        let mut block = vec![0.0; 308];
        engine.render(1000.0, 0.2, 1.0, &mut block); // warm the filters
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
