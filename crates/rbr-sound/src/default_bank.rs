//! A default engine bank for cars without an FMOD bank (ours): the offline-rendered steady-rpm loops
//! (`scripts/engine-banks/`), laid out as an in-memory FMOD bank, so a bankless car plays exactly like an FMOD-bank
//! car (`crate::fmod::FmodCar::new`, `notes/sound.md`).
//!
//! The bank holds the picked type's 17 loops as PCM16 samples: an `engine_int` and an `engine_ext` event of one
//! looping layer per loop (an rpm region each, auto-pitch from the loop's rpm, an equal-power crossfade over the
//! rpm), on buses that dull and quieten off the throttle; the int bus adds the cabin low-pass (the mixer filters
//! no FMOD voice for the cabin). The level comes from `fmod`'s trims like any bank (no separate calibration).
//! The loops carry no turbo, and the bank has no turbo event, so the retail turbo loop and blow-off valve keep
//! playing: the one turbo source.
//!
//! # Per-car data
//!
//! | [`EngineParams`] field | source (no retail assets) | fallback |
//! | --- | --- | --- |
//! | `cylinders` | `rbr_engine::class::classify` (RSF group/year rules + folder facts; default 4) | 4 |
//! | `boxer` | `rbr_engine::class::classify` (a Subaru folder) | false |
//! | `idle_rpm` | `IdleRPM_NGP` in the car's `r_<surface>.lsp` (a spec car: `engine.idle_rpm`) | 1000 |
//! | `max_rpm` | `RPMLimit` in the car's `common.lsp` (rpm) (a spec car: `engine.rev_limit_rpm`) | 7500 |
//! | `turbo` | `EngineType_NGP` bit 0 in `common.lsp` (odd = turbo) (a spec car: `engine.turbo`) | false |
//!
//! Nothing is read from FMOD banks or `audio.dat`.

use std::f32::consts::PI;

use rbr_engine::{class, Car};
use rbr_formats::{car_pack, fmod, lsp, rsf};

use crate::data::Wave;
use crate::mixer::FULL_SCALE;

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
}

impl EngineParams {
    /// One car's engine from its physics pack's `common.lsp` and first-found surface's `r_<surface>.lsp`, read
    /// with the game's own readers: cylinders and the boxer flag from `rbr_engine::class::classify` (the pack
    /// `folder`, its RSF group and year when known; default 4 cylinders, not a boxer), `IdleRPM_NGP`,
    /// `RPMLimit` and the `EngineType_NGP` turbo bit. Whatever a file lacks takes the documented fallback.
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
        })
    }

    /// A spec car's params from its core ([`rbr_car_spec::car::Car`]): `engine.idle_rpm`, `engine.rev_limit_rpm`
    /// and `engine.turbo`, and cylinders and the boxer flag from `rbr_engine::class::classify` (the spec's name as
    /// the folder, its `group` and `year`), as [`EngineParams::for_pack`] does; whatever the spec lacks takes the
    /// same fallback.
    pub fn for_spec(spec: &rbr_car_spec::car::Car) -> EngineParams {
        let turbo = spec.engine.turbo.unwrap_or(false);
        let car = Car { folder: spec.name.clone(), group: spec.group.clone(), year: spec.year };
        let class = class::classify(&car, turbo);
        EngineParams {
            cylinders: class.cylinders,
            boxer: class.boxer,
            idle_rpm: spec.engine.idle_rpm.filter(|rpm| *rpm > 0.0).map_or(1000.0, |rpm| rpm as f32),
            max_rpm: spec.engine.rev_limit_rpm.filter(|rpm| *rpm > 0.0).map_or(7500.0, |rpm| rpm as f32),
            turbo,
        }
    }

    /// A `--car-spec` car's params: [`EngineParams::for_spec`] of the file at `spec_path`.
    pub fn for_spec_file(spec_path: &std::path::Path) -> Result<EngineParams, String> {
        rbr_car_spec::car::Car::read(spec_path).map(|spec| EngineParams::for_spec(&spec))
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

    /// The default bank for these params (cylinders and the boxer flag; `notes/sound.md`).
    pub fn bank(&self) -> EngineType {
        EngineType::of(self.cylinders, self.boxer)
    }
}

/// A default engine bank: which rendered loops play for a car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineType {
    I4,
    Boxer4,
    I5,
    I6,
    V8,
}

impl EngineType {
    /// The bank for `cylinders` cylinders with the `boxer` flag: the boxer bank for a flat-four, the i5 for five,
    /// the i6 for six (every 6-cylinder RSF car is a flat-six Porsche, even-firing as an inline-6), the v8 for seven and up (10/12 round to it), the i4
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

/// The loops' rate, Hz (every bank is 44.1 kHz mono).
pub const RATE: u32 = 44100;
/// The loops per bank, 1000-9000 rpm in 500 rpm steps.
const N_LOOPS: usize = 17;
/// Past the top loop the last one keeps playing, pitched up (no car revs near here).
const TOP_RPM: f32 = 25_000.0;
/// The off-throttle bus: the loops through a low-pass at this cutoff, Hz, down this many dB (the Fiesta Rally2
/// FMOD bank's off-throttle spectra at the same rpm sit about 5 dB under the on-throttle, `notes/sound.md`).
const OFF_CUTOFF: f32 = 3000.0;
const OFF_DB: f32 = -5.0;
/// The int bus's cabin low-pass, Hz (the mixer's cabin cutoff, which filters no FMOD voice itself).
const CABIN_CUTOFF: f32 = 1000.0;

/// A bank's 17 steady-rpm loops, 1000-9000 rpm in 500 rpm steps (`sounds/engines/<type>/`, OGG Vorbis).
macro_rules! loops {
    ($kind:literal) => {
        loops!($kind; 1000 1500 2000 2500 3000 3500 4000 4500 5000 5500 6000 6500 7000 7500 8000 8500 9000)
    };
    ($kind:literal; $($rpm:literal)*) => {
        [$(include_bytes!(concat!("../sounds/engines/", $kind, "/", stringify!($rpm), ".ogg")) as &[u8]),*]
    };
}
const I4: [&[u8]; N_LOOPS] = loops!("i4");
const BOXER4: [&[u8]; N_LOOPS] = loops!("boxer4");
const I5: [&[u8]; N_LOOPS] = loops!("i5");
const I6: [&[u8]; N_LOOPS] = loops!("i6");
const V8: [&[u8]; N_LOOPS] = loops!("v8");

/// The default bank for `params`: `params.bank()`'s loops as PCM16 samples, an `engine_int` and an `engine_ext`
/// event of one looping layer per loop (an rpm region each, auto-pitch from the loop's rpm, an equal-power
/// crossfade over the rpm), on buses that dull and quieten off the throttle; the int bus adds the cabin low-pass.
pub fn bank(params: &EngineParams) -> fmod::Bank {
    bank_of(params.bank())
}

/// The default bank for `kind`'s loops.
fn bank_of(kind: EngineType) -> fmod::Bank {
    let embedded: &[&[u8]; N_LOOPS] = match kind {
        EngineType::I4 => &I4,
        EngineType::Boxer4 => &BOXER4,
        EngineType::I5 => &I5,
        EngineType::I6 => &I6,
        EngineType::V8 => &V8,
    };
    let mut bytes = Vec::new();
    let mut samples = Vec::new();
    for (i, data) in embedded.iter().enumerate() {
        let wave = Wave::decode_ogg(data).expect("an engine loop is valid OGG Vorbis");
        // The loops are normalised recordings carrying no DC after this; the mixer voices run in the 16-bit range.
        let mean = wave.samples.iter().sum::<f32>() / wave.samples.len().max(1) as f32;
        let start = bytes.len();
        for s in &wave.samples {
            let pcm = (s - mean).clamp(-FULL_SCALE, FULL_SCALE - 1.0).round() as i16;
            bytes.extend_from_slice(&pcm.to_le_bytes());
        }
        samples.push(fmod::Sample {
            name: format!("{kind:?}/{}", RPMS[i] as u32),
            rate: RATE,
            channels: 1,
            frames: wave.samples.len() as u32,
            vorbis_crc: None,
            codec: fmod::PCM16,
            data: start..bytes.len(),
        });
    }
    // The throttle dulls and quiets on both events' buses; the int bus adds the cabin low-pass.
    let dull = fmod::Effect {
        kind: fmod::DSP_LOWPASS_SIMPLE,
        params: vec![22_000.0],
        automations: vec![fmod::Automation {
            param: 1,
            property: fmod::Property::Effect(0),
            points: vec![[0.0, OFF_CUTOFF], [1.0, 22_000.0]],
        }],
        target: None,
    };
    let buses = vec![
        fmod::Bus {
            name: "bus:/".into(),
            parent: None,
            volume_db: 0.0,
            automations: Vec::new(),
            pre: Vec::new(),
            post: Vec::new(),
        },
        fmod::Bus {
            name: String::new(),
            parent: Some(0),
            volume_db: 0.0,
            automations: vec![fmod::Automation {
                param: 1,
                property: fmod::Property::VolumeDb,
                points: vec![[0.0, OFF_DB], [1.0, 0.0]],
            }],
            pre: vec![dull.clone()],
            post: Vec::new(),
        },
        fmod::Bus {
            name: String::new(),
            parent: Some(0),
            volume_db: 0.0,
            automations: vec![fmod::Automation {
                param: 1,
                property: fmod::Property::VolumeDb,
                points: vec![[0.0, OFF_DB], [1.0, 0.0]],
            }],
            pre: vec![
                dull,
                fmod::Effect {
                    kind: fmod::DSP_LOWPASS_SIMPLE,
                    params: vec![CABIN_CUTOFF],
                    automations: Vec::new(),
                    target: None,
                },
            ],
            post: Vec::new(),
        },
    ];
    let layers = |bus: usize| {
        RPMS.iter()
            .enumerate()
            .map(|(i, &r)| {
                // Each loop owns its neighbours' centres: full level at its own rpm, silent at theirs, equal-power
                // between (the regions overlap, the gains complement).
                let lo = if i == 0 { 0.0 } else { RPMS[i - 1] };
                let hi = if i + 1 == N_LOOPS { TOP_RPM } else { RPMS[i + 1] };
                fmod::Layer {
                    samples: vec![i],
                    regions: vec![fmod::Region { param: 0, start: lo, end: hi }],
                    auto_pitch: Some(fmod::AutoPitch { param: 0, reference: r, min: 0.0 }),
                    volume_db: 0.0,
                    semitones: 0.0,
                    loop_count: -1,
                    probability: 100.0,
                    automations: vec![fmod::Automation {
                        param: 0,
                        property: fmod::Property::Gain,
                        points: xfade(lo, r, hi),
                    }],
                    bus: Some(bus),
                }
            })
            .collect()
    };
    fmod::Bank {
        bytes,
        samples,
        params: vec![
            fmod::Param { name: "rpms".into(), min: 0.0, max: TOP_RPM },
            fmod::Param { name: "throttle".into(), min: 0.0, max: 1.0 },
        ],
        events: vec![
            fmod::Event { name: "event:/engine_ext".into(), layers: layers(1), fluctuation_length: None },
            fmod::Event { name: "event:/engine_int".into(), layers: layers(2), fluctuation_length: None },
        ],
        buses,
    }
}

/// The equal-power crossfade over `lo..=hi`, full level at `r`: (rpm, gain) points every 100 rpm.
pub(crate) fn xfade(lo: f32, r: f32, hi: f32) -> Vec<[f32; 2]> {
    let mut points = Vec::new();
    let mut x = lo;
    while x < hi {
        let g = if x <= r {
            ((x - lo) / (r - lo).max(1.0) * PI / 2.0).sin()
        } else {
            ((x - r) / (hi - r).max(1.0) * PI / 2.0).cos()
        };
        points.push([x, g]);
        x += 100.0;
    }
    points.push([hi, 0.0]);
    points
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
    use crate::fmod::{self, FmodCar};

    #[test]
    fn a_spec_car_takes_its_engine_from_the_core() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json");
        let params = EngineParams::for_spec_file(&path).unwrap();
        assert_eq!(
            params,
            EngineParams { cylinders: 4, boxer: false, idle_rpm: 1100.0, max_rpm: 8000.0, turbo: false }
        );
        assert_eq!(params.bank(), EngineType::I4);
        // A spec without an engine takes the fallbacks.
        let mut spec = rbr_car_spec::car::Car::read(&path).unwrap();
        spec.engine = Default::default();
        let bare = EngineParams::for_spec(&spec);
        assert_eq!((bare.idle_rpm, bare.max_rpm, bare.turbo), (1000.0, 7500.0, false));
    }

    fn params() -> EngineParams {
        EngineParams { cylinders: 4, boxer: false, idle_rpm: 1000.0, max_rpm: 7500.0, turbo: true }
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
    fn every_bank_builds_its_events_and_loops() {
        for kind in [EngineType::I4, EngineType::Boxer4, EngineType::I5, EngineType::I6, EngineType::V8] {
            let bank = super::bank_of(kind);
            assert_eq!(bank.samples.len(), N_LOOPS, "{kind:?}");
            for (i, sample) in bank.samples.iter().enumerate() {
                assert_eq!(sample.rate, RATE, "{kind:?} loop {i}");
                assert_eq!(sample.codec, rbr_formats::fmod::PCM16);
                // About 2 s each.
                assert!((sample.frames as f32 / RATE as f32 - 2.0).abs() < 0.1, "{kind:?} loop {i}");
            }
            for name in ["event:/engine_int", "event:/engine_ext"] {
                let event = bank.event(name).unwrap_or_else(|| panic!("{kind:?} has no {name}"));
                assert_eq!(event.layers.len(), N_LOOPS, "{kind:?} {name}");
                for layer in &event.layers {
                    assert_eq!(layer.loop_count, -1, "{kind:?} {name}: loops for ever");
                    assert_eq!(layer.probability, 100.0);
                }
            }
        }
    }

    #[test]
    fn the_regions_cover_the_rev_range_and_alone_means_full_level() {
        let bank = bank(&params());
        for event in &bank.events {
            for (i, layer) in event.layers.iter().enumerate() {
                assert_eq!(layer.regions.len(), 1);
                let region = layer.regions[0];
                assert_eq!(region.param, 0);
                let lo = if i == 0 { 0.0 } else { RPMS[i - 1] };
                let hi = if i + 1 == N_LOOPS { TOP_RPM } else { RPMS[i + 1] };
                assert_eq!((region.start, region.end), (lo, hi));
                // Below the first and above the top loop the edge loop plays alone, pitched with the rpm.
                let pitch = |rpm: f32| fmod::play(layer, |k| if k == 0 { Some(rpm) } else { None }).map(|(_, p)| p);
                let rpm = if i == 0 { 500.0 } else { lo };
                assert_eq!(pitch(rpm), Some(rpm / RPMS[i]));
            }
        }
    }

    #[test]
    fn the_crossfade_is_equal_power() {
        let bank = bank(&params());
        // At each midpoint the neighbours complement to full level; at each loop the loop plays alone.
        for event in &bank.events {
            for rpm in (1000..9000).step_by(100).map(|r| r as f32) {
                let mut energy = 0.0;
                for layer in &event.layers {
                    let gain =
                        fmod::play(layer, |k| if k == 0 { Some(rpm) } else { Some(1.0) }).map_or(0.0, |(g, _)| g);
                    energy += gain * gain;
                }
                assert!((energy - 1.0).abs() < 0.02, "rpm {rpm}: {energy}");
            }
            let alone = |rpm: f32| {
                event
                    .layers
                    .iter()
                    .map(|layer| {
                        fmod::play(layer, |k| if k == 0 { Some(rpm) } else { Some(1.0) }).map_or(0.0, |(g, _)| g)
                    })
                    .fold(0.0f32, f32::max)
            };
            for &rpm in &RPMS {
                assert!((alone(rpm) - 1.0).abs() < 1e-6, "rpm {rpm}");
            }
        }
    }

    #[test]
    fn the_default_bank_drives_like_a_bank() {
        let car = FmodCar::new(&bank(&params())).unwrap();
        // Both engine events, no turbo event: the retail turbo stays the one turbo source.
        assert!(car.slots.iter().any(|s| s.role == fmod::Role::Engine(false)));
        assert!(car.slots.iter().any(|s| s.role == fmod::Role::Engine(true)));
        assert!(!car.slots.iter().any(|s| s.role == fmod::Role::Turbo));
        // The trims bring the bank to the loudness targets like any bank.
        for trim in car.trims() {
            assert!(trim.is_finite() && trim > 0.0);
        }
        // Audible at the loudness operating points, in the car and outside.
        for outside in [false, true] {
            for rpm in [2000.0, 3500.0, 5000.0, 6500.0] {
                for throttle in [0.2, 1.0] {
                    let params =
                        fmod::Params { rpm, throttle, distance: 6.0, cone_angle: 0.0, ..fmod::Params::default() };
                    let commands = car.engine_at(&params, outside);
                    let gain: f32 = commands
                        .iter()
                        .filter_map(|c| match c {
                            crate::voice::Command::FmodLoop { gain, .. } => Some(*gain),
                            _ => None,
                        })
                        .sum();
                    assert!(gain > 0.01, "rpm {rpm} throttle {throttle} outside {outside}");
                }
            }
        }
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
        assert_eq!(params, EngineParams { cylinders: 4, boxer: false, idle_rpm: 1000.0, max_rpm: 7000.0, turbo: true });
        let install = rsf::Install::open(root).unwrap();
        let pack = install.pack(install.find("Ford_Fiesta_R2_ngp6").unwrap()).unwrap();
        let model = root.join("Cars/x/x.sgc");
        let via_model = EngineParams::for_pack_model(pack.path(), &model).unwrap();
        assert_eq!(via_model, params, "an RSF pack's own name classifies");
        // A Subaru is a boxer (the default bank for it is the boxer4).
        let subaru = EngineParams::for_rsf(root, "Subaru_Impreza_N14_N4_ngp6").unwrap();
        assert!(subaru.boxer);
        assert_eq!(subaru.bank(), EngineType::Boxer4);
    }
}
