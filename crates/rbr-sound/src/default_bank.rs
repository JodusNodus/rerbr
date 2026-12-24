//! A default engine bank for cars without an FMOD bank (ours): offline-rendered steady-rpm loops of the car's kind of
//! engine (`scripts/engine-loops`), laid out as an in-memory FMOD bank ([`crate::loop_bank`]), so a bankless car plays
//! exactly like an FMOD-bank car (`notes/sound.md`). The bank has no turbo event, so the retail turbo loop and blow-off
//! valve keep playing: the one turbo source.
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

use rbr_engine::{class, Car};
use rbr_formats::{car_pack, lsp, rsf};

use crate::fmod::FmodCar;
use crate::loop_bank;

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

    /// The kind of engine these params are, for its default bank.
    pub fn kind(&self) -> EngineType {
        EngineType::of(self.cylinders, self.boxer, self.turbo)
    }
}

/// The kinds of engine with a default bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineType {
    I3,
    I4,
    I4Turbo,
    Boxer4,
    I5,
    I6,
    V8,
}

impl EngineType {
    pub const ALL: [EngineType; 7] = [Self::I3, Self::I4, Self::I4Turbo, Self::Boxer4, Self::I5, Self::I6, Self::V8];

    /// The bank for `cylinders` cylinders with the `boxer` flag and a `turbo` or none. The three and the flat four are
    /// turbos, as the rally cars with one are, and so is the five (Audi's); the six has none (Porsche, BMW). Two
    /// cylinders and fewer play the four's, ten and twelve the V8's.
    pub fn of(cylinders: u32, boxer: bool, turbo: bool) -> EngineType {
        match (cylinders, boxer) {
            (3, _) => EngineType::I3,
            (4, true) => EngineType::Boxer4,
            (5, _) => EngineType::I5,
            (6, _) => EngineType::I6,
            (7..=12, _) => EngineType::V8,
            _ if turbo => EngineType::I4Turbo,
            _ => EngineType::I4,
        }
    }

    /// Its loops (`sounds/engines/<kind>/`).
    fn loops(self) -> &'static [(&'static str, &'static [u8])] {
        match self {
            EngineType::I3 => loops!("i3t"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
            EngineType::I4 => loops!("i4"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000 9000),
            EngineType::I4Turbo => loops!("i4t"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
            EngineType::Boxer4 => loops!("boxer4t"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
            EngineType::I5 => loops!("i5t"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
            EngineType::I6 => loops!("i6"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
            EngineType::V8 => loops!("v8"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
        }
    }
}

/// The loops of `sounds/engines/<kind>/` at each rpm, both views and loads, by name.
macro_rules! loops {
    ($kind:literal; $($rpm:literal)*) => {
        &[$(
            loops!(@ $kind, "ext_on_", $rpm),
            loops!(@ $kind, "ext_off_", $rpm),
            loops!(@ $kind, "int_on_", $rpm),
            loops!(@ $kind, "int_off_", $rpm),
        )*]
    };
    (@ $kind:literal, $what:literal, $rpm:literal) => {
        (concat!($what, $rpm), include_bytes!(concat!("../sounds/engines/", $kind, "/", $what, $rpm, ".ogg")))
    };
}
use loops;

/// The default bank for `params` as a car's.
pub fn car(params: &EngineParams) -> Result<FmodCar, String> {
    of_kind(params.kind())
}

/// The default bank of `kind` as a car's.
pub fn of_kind(kind: EngineType) -> Result<FmodCar, String> {
    FmodCar::of_loops(&loop_bank::bank(kind.loops())?)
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
    use crate::fmod;

    #[test]
    fn a_spec_car_takes_its_engine_from_the_core() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json");
        let params = EngineParams::for_spec_file(&path).unwrap();
        assert_eq!(
            params,
            EngineParams { cylinders: 4, boxer: false, idle_rpm: 1100.0, max_rpm: 8000.0, turbo: false }
        );
        assert_eq!(params.kind(), EngineType::I4);
        // The 037 has no loops of its own: its compressor is no turbo, so it plays the race four's.
        let lancia = path.with_file_name("").join("../lancia-rally-037-grb/car.json");
        assert_eq!(EngineParams::for_spec_file(&lancia).unwrap().kind(), EngineType::I4);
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
    fn banks_cover_the_engines() {
        let of = EngineType::of;
        assert_eq!((of(4, false, false), of(4, false, true)), (EngineType::I4, EngineType::I4Turbo));
        assert_eq!((of(3, false, true), of(5, false, true)), (EngineType::I3, EngineType::I5));
        assert_eq!((of(4, true, true), of(6, false, false)), (EngineType::Boxer4, EngineType::I6));
        assert_eq!([8, 10, 12].map(|n| of(n, false, false)), [EngineType::V8; 3]);
        assert_eq!([1, 2].map(|n| of(n, false, false)), [EngineType::I4; 2]);
        assert_eq!(params().kind(), EngineType::I4Turbo);
    }

    /// Every kind plays both views over its revs like a bank, its loops in step, and leaves the turbo to 1.02's.
    #[test]
    fn every_default_bank_drives_like_a_bank() {
        std::thread::scope(|scope| {
            for kind in EngineType::ALL {
                scope.spawn(move || {
                    let car = of_kind(kind).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
                    assert!(!car.slots.iter().any(|s| s.role == fmod::Role::Turbo));
                    assert!(car.trims().iter().all(|t| t.is_finite() && *t > 0.0), "{kind:?}");
                    for (l, slot) in car.loop_waves().iter().zip(&car.slots) {
                        let rpm = slot.layer.auto_pitch.unwrap().reference;
                        let cycles = l.list[0].samples.len() as f32 / l.list[0].rate as f32 * rpm / 120.0;
                        assert!((cycles - l.cycles.unwrap()).abs() < 1e-3, "{kind:?} {rpm}: {cycles} engine cycles");
                    }
                    for outside in [false, true] {
                        for rpm in [900.0, 2250.0, 4500.0, 7500.0, 9500.0] {
                            for throttle in [0.0, 0.3, 1.0] {
                                let params = fmod::Params { rpm, throttle, distance: 6.0, ..fmod::Params::default() };
                                let gains = car.engine_at(&params, outside).into_iter().filter_map(|c| match c {
                                    crate::voice::Command::FmodLoop { gain, .. } => Some(gain),
                                    _ => None,
                                });
                                let sum: f32 = gains.sum();
                                assert!((0.9..2.1).contains(&sum), "{kind:?} {rpm} {throttle} {outside}: {sum}");
                            }
                        }
                    }
                });
            }
        });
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
        assert_eq!(subaru.kind(), EngineType::Boxer4);
    }
}
