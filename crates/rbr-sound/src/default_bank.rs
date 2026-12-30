//! A default engine bank for cars without an FMOD bank (ours): offline-rendered steady-rpm loops of the car's kind of
//! engine (`scripts/engine-loops`), laid out as an in-memory FMOD bank ([`crate::loop_bank`]), so a bankless car plays
//! exactly like an FMOD-bank car (`notes/sound.md`). The bank has no turbo event, so the embedded turbo loop and blow-off
//! valve keep playing: the one turbo source.
//!
//! # Per-car data
//!
//! | [`EngineParams`] field | source (no retail assets) | fallback |
//! | --- | --- | --- |
//! | `cylinders` | `rbr_engine::class::classify` (RSF group/year rules + folder facts; default 4) | 4 |
//! | `turbo` | `EngineType_NGP` bit 0 in `common.lsp` (odd = turbo), but [`NO_TURBO`] (a spec car: `engine.turbo`) | false |
//! | `kind` | its cylinders, a Subaru folder (`rbr_engine::class`), `turbo`, its group and year ([`EngineType::of`]) | a race four |
//! | `idle_rpm` | `IdleRPM_NGP` in the car's `r_<surface>.lsp` (a spec car: `engine.idle_rpm`) | 1000 |
//! | `max_rpm` | `RPMLimit` in the car's `common.lsp` (rpm) (a spec car: `engine.rev_limit_rpm`) | 7500 |
//!
//! Engine classification needs no sound files.

use rbr_engine::class::{self, Class};
use rbr_engine::Car;
use rbr_formats::{car_pack, lsp, rsf};

use crate::fmod::FmodCar;
use crate::loop_bank;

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
    /// Its kind of engine, for its default bank.
    pub kind: EngineType,
}

impl EngineParams {
    /// One car's engine from its physics pack's `common.lsp` and first-found surface's `r_<surface>.lsp`, read
    /// with the game's own readers: cylinders and the kind from `rbr_engine::class::classify` (the pack `folder`, its
    /// RSF group and year when known; default 4 cylinders), `IdleRPM_NGP`, `RPMLimit` and the `EngineType_NGP` turbo bit.
    /// Whatever a file lacks takes the documented fallback.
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
        let turbo =
            deep_value(&common, "EngineType_NGP").unwrap_or(10.0) as u32 & 1 == 1 && !folder.starts_with(NO_TURBO);
        let car = Car { folder: folder.to_owned(), group: group.map(str::to_owned), year, ..Car::default() };
        let class = class::classify(&car, turbo);
        Ok(EngineParams {
            cylinders: class.cylinders,
            idle_rpm: if idle > 0.0 { idle } else { 1000.0 },
            max_rpm: deep_value(&common, "RPMLimit").unwrap_or(7500.0),
            turbo,
            kind: EngineType::of(&class, turbo, group, year),
        })
    }

    /// A spec car's params from its core ([`rbr_car_spec::car::Car`]): `engine.idle_rpm`, `engine.rev_limit_rpm`
    /// and `engine.turbo`, and cylinders and the kind from `rbr_engine::class::classify` (the spec's `engine.cylinders`,
    /// its name as the folder, its `group` and `year`), as [`EngineParams::for_pack`] does; whatever the spec lacks
    /// takes the same fallback.
    pub fn for_spec(spec: &rbr_car_spec::car::Car) -> EngineParams {
        let turbo = spec.engine.turbo.unwrap_or(false);
        let car = Car {
            folder: spec.name.clone(),
            group: spec.group.clone(),
            year: spec.year,
            cylinders: spec.engine.cylinders,
            ..Car::default()
        };
        let class = class::classify(&car, turbo);
        EngineParams {
            cylinders: class.cylinders,
            idle_rpm: spec.engine.idle_rpm.filter(|rpm| *rpm > 0.0).map_or(1000.0, |rpm| rpm as f32),
            max_rpm: spec.engine.rev_limit_rpm.filter(|rpm| *rpm > 0.0).map_or(7500.0, |rpm| rpm as f32),
            turbo,
            kind: EngineType::of(&class, turbo, spec.group.as_deref(), spec.year),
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
}

/// The naturally aspirated R2 whose NGP data says turbo (`rbr_engine::class`'s facts).
const NO_TURBO: &str = "Ford_Fiesta_R2";

/// The kinds of engine with a default bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineType {
    I3,
    /// A race four, a throttle a cylinder: Super 2000, Super 1600, the kit cars, Group A's M3.
    I4,
    /// A road car's four, tuned: R1 to R3, Group N and the small Group A classes.
    I4Road,
    /// A four of the seventies and eighties on carburettors: Groups 1 to 4 and B.
    I4Classic,
    /// A two-litre turbo: Groups A, B, N and R4, the World Rally Cars to 2010.
    I4Turbo,
    /// A 1.6 turbo built to race: the World Rally Cars from 2011, R5 and Rally2.
    I4TurboModern,
    /// A road car's small turbo: R3T, Rally4 and 5, R-GT.
    I4TurboRoad,
    Boxer4,
    I5,
    I6,
    V8,
}

impl EngineType {
    pub const ALL: [EngineType; 11] = [
        Self::I3,
        Self::I4,
        Self::I4Road,
        Self::I4Classic,
        Self::I4Turbo,
        Self::I4TurboModern,
        Self::I4TurboRoad,
        Self::Boxer4,
        Self::I5,
        Self::I6,
        Self::V8,
    ];

    /// The bank for a car of the `class`, `turbo` or not, by its cylinders and a four's RSF `group`; a four of no known
    /// group is a two-litre turbo's, or by its `year` a classic or a race four. The three and the flat four are turbos, as
    /// the rally cars with one are, and so is the five (Audi's); the six has none (Porsche, BMW). Two cylinders and fewer
    /// play a four's, ten and twelve the V8's.
    pub fn of(class: &Class, turbo: bool, group: Option<&str>, year: Option<u32>) -> EngineType {
        match (class.cylinders, class.boxer) {
            (3, _) => EngineType::I3,
            (4, true) => EngineType::Boxer4,
            (5, _) => EngineType::I5,
            (6, _) => EngineType::I6,
            (7..=12, _) => EngineType::V8,
            _ if turbo => match group.unwrap_or("") {
                "WRC 1.6" | "Group R5" | "Rally 1" | "Rally 2" => EngineType::I4TurboModern,
                "Group R1" | "Group R2" | "Group R3" | "Group RGT" | "Rally 3" | "Rally 4" | "Rally 5" => {
                    EngineType::I4TurboRoad
                }
                _ => EngineType::I4Turbo,
            },
            _ => match group.unwrap_or("") {
                "Group R1" | "Group R2" | "Group R3" | "Group A5" | "Group A6" | "Rally 4" | "Rally 5" => {
                    EngineType::I4Road
                }
                n if n.starts_with("Group N") => EngineType::I4Road,
                "Group 1" | "Group 2" | "Group 3" | "Group 4" | "Group B" => EngineType::I4Classic,
                "" if year.is_some_and(|y| y < 1987) => EngineType::I4Classic,
                _ => EngineType::I4,
            },
        }
    }

    /// Its loops (`sounds/engines/<kind>/`).
    fn loops(self) -> &'static [(&'static str, &'static [u8])] {
        match self {
            EngineType::I3 => loops!("i3t"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
            EngineType::I4 => loops!("i4"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000 9000),
            EngineType::I4Road => loops!("i4_road"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000 9000),
            EngineType::I4Classic => loops!("i4_classic"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000 9000),
            EngineType::I4Turbo => loops!("i4t"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
            EngineType::I4TurboModern => loops!("i4t_modern"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
            EngineType::I4TurboRoad => loops!("i4t_road"; 1000 1500 2000 2500 3000 3500 4000 5000 6000 7000 8000),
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

/// Use the same car identity and optional bank for a directly selected RSF car as for a launcher pack.
pub fn select_rsf(flags: &mut car_pack::Flags, selected: &rsf::Selected) {
    flags.pack = Some(selected.pack.path().to_owned());
    flags.model = Some(car_pack::file_under(&selected.root, &selected.model.entry.file_name));
    if flags.bank.is_none() {
        flags.bank.clone_from(&selected.audio_bank);
    }
}

/// The car's own loops or optional FMOD bank, with a built-in engine even when the bank is unreadable.
pub fn for_car(flags: &car_pack::Flags, slot: u32) -> Result<FmodCar, String> {
    let own = flags.bank.as_deref().and_then(|path| match FmodCar::load(path) {
        Ok(car) => {
            eprintln!("sound: {} ({} recordings)", path.display(), car.waves.len());
            Some(car)
        }
        Err(e) => {
            eprintln!("sound: {e}, using the default engine");
            None
        }
    });
    let mut engine = match own {
        Some(car) => car,
        None => {
            let kind = default_kind(flags, slot);
            eprintln!("sound: default engine bank ({kind:?})");
            of_kind(kind)?
        }
    };
    engine.set_volumes(flags.volumes.unwrap_or_default());
    Ok(engine)
}

/// The car's metadata wins over its slot. All pack cars share one slot.
fn default_kind(flags: &car_pack::Flags, slot: u32) -> EngineType {
    let params = match (&flags.spec, &flags.pack, &flags.model) {
        (Some(spec), _, _) => Some(EngineParams::for_spec_file(spec)),
        (_, Some(pack), Some(model)) => Some(EngineParams::for_pack_model(pack, model)),
        _ => None,
    };
    if let Some(result) = params {
        match result {
            Ok(params) => return params.kind,
            Err(e) => eprintln!("sound: {e}, using slot {slot}'s engine"),
        }
    }
    // Stock Cars.ini has the MG ZR, two Imprezas and five two-litre turbo fours.
    // This is a guess for a replaced slot without car metadata.
    match slot {
        2 => EngineType::I4,
        5 | 7 => EngineType::Boxer4,
        _ => EngineType::I4Turbo,
    }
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
        let mut spec = rbr_car_spec::car::Car::new("t");
        // A spec without an engine takes the fallbacks.
        let bare = EngineParams::for_spec(&spec);
        assert_eq!((bare.idle_rpm, bare.max_rpm, bare.kind), (1000.0, 7500.0, EngineType::I4));
        (spec.engine.idle_rpm, spec.engine.rev_limit_rpm) = (Some(1100.0), Some(8000.0));
        let params = EngineParams::for_spec(&spec);
        assert_eq!(
            params,
            EngineParams { cylinders: 4, idle_rpm: 1100.0, max_rpm: 8000.0, turbo: false, kind: EngineType::I4 }
        );
        (spec.year, spec.engine.turbo) = (Some(1978), None);
        assert_eq!(EngineParams::for_spec(&spec).kind, EngineType::I4Classic);
        spec.engine.turbo = Some(true);
        assert_eq!(EngineParams::for_spec(&spec).kind, EngineType::I4Turbo);
    }

    #[test]
    fn banks_cover_the_engines() {
        let class = class::classify(&Car { folder: "x".into(), ..Car::default() }, false);
        let of = |cylinders, boxer, turbo| EngineType::of(&Class { cylinders, boxer, ..class }, turbo, None, None);
        assert_eq!((of(4, false, false), of(4, false, true)), (EngineType::I4, EngineType::I4Turbo));
        assert_eq!((of(3, false, true), of(5, false, true)), (EngineType::I3, EngineType::I5));
        assert_eq!((of(4, true, true), of(6, false, false)), (EngineType::Boxer4, EngineType::I6));
        assert_eq!([8, 10, 12].map(|n| of(n, false, false)), [EngineType::V8; 3]);
        assert_eq!([1, 2].map(|n| of(n, false, false)), [EngineType::I4; 2]);
        // A four by its group.
        let four = |turbo, group| EngineType::of(&class, turbo, Some(group), Some(2010));
        assert_eq!(["WRC 1.6", "Group R5", "Rally 2"].map(|g| four(true, g)), [EngineType::I4TurboModern; 3]);
        assert_eq!(["Group R3", "Group RGT", "Rally 5"].map(|g| four(true, g)), [EngineType::I4TurboRoad; 3]);
        assert_eq!(["Group A8", "Group N4", "WRC 2.0"].map(|g| four(true, g)), [EngineType::I4Turbo; 3]);
        assert_eq!(["Super 2000", "Super 1600", "Group A7"].map(|g| four(false, g)), [EngineType::I4; 3]);
        assert_eq!(["Group R2", "Group N3", "Group A6"].map(|g| four(false, g)), [EngineType::I4Road; 3]);
        assert_eq!(["Group 2", "Group 4", "Group B"].map(|g| four(false, g)), [EngineType::I4Classic; 3]);
    }

    /// Every kind plays both views over its revs like a bank, its loops in step, and leaves the turbo to the effects bank.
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
        // The Fiesta R2: Group R2, no FMOD bank, no turbo though NGP's flag is set.
        let params = EngineParams::for_rsf(root, "Ford_Fiesta_R2_ngp6").unwrap();
        let own =
            EngineParams { cylinders: 4, idle_rpm: 1000.0, max_rpm: 7000.0, turbo: false, kind: EngineType::I4Road };
        assert_eq!(params, own);
        let install = rsf::Install::open(root).unwrap();
        let pack = install.pack(install.find("Ford_Fiesta_R2_ngp6").unwrap()).unwrap();
        let model = root.join("Cars/x/x.sgc");
        let via_model = EngineParams::for_pack_model(pack.path(), &model).unwrap();
        assert_eq!(via_model, params, "an RSF pack's own name classifies");
        // A Subaru is a boxer (the default bank for it is the boxer4).
        let subaru = EngineParams::for_rsf(root, "Subaru_Impreza_N14_N4_ngp6").unwrap();
        assert_eq!(subaru.kind, EngineType::Boxer4);
        let polo = EngineParams::for_rsf(root, "VW_Polo_R_WRC_2016_ngp6").unwrap();
        assert_eq!(polo.kind, EngineType::I4TurboModern);
    }
}
