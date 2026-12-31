//! The launcher's cars and maps. A map's good or bad quick-race weather, from the 1.02 exe's season table, chooses
//! its stage variant and the wetness used by the viewer. Maps without a good or bad row cannot start.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use rbr_car_spec::car::{GearEngagement, GearboxKind};
use rbr_formats::{car_pack, cars, fmod_ini, rbz, rsf, stage_files};
use rbr_gameplay::weather::{self, Preset, Season, Weather};
use rbr_input::shifter::{CarBox, Engagement};
use rbr_lang::t;

use crate::car_packs::{self, StoredModel};
use crate::settings::TyreSet;

/// Each car number's folder in `physics.rbz` (the exe's table at 0x7c18d4).
pub(crate) const PHYSICS_DIRS: [&str; 8] =
    ["c_xsara", "h_accent", "mg_zr", "m_lancer", "p_206", "s_i2003", "t_coroll", "s_i2000"];

/// The car numbers NGP's `physics.rbz` at `archive` has NGP cars in: the slots whose `common.lsp` sets NGP's keys
/// (`*_NGP`); the others keep the stock data, which NGP's physics does not drive. NGP 7.4.778's own package has none
/// (its stock car files are retail's); RallySimFans' archive and our test archive (`ngp-data/physics.rbz`, NGP cars
/// installed into slots 2, 4, 5 and 6) have the slots an NGP car was installed into.
pub fn ngp_cars(archive: &Path) -> Vec<u32> {
    let Ok(mut zip) = rbz::open(archive) else { return Vec::new() };
    (0..8u32)
        .filter(|&car| {
            let mut text = String::new();
            let name = format!("Physics/{}/common.lsp", PHYSICS_DIRS[car as usize]);
            rbz::by_name_in(archive, &mut zip, &name).is_ok_and(|mut file| file.read_to_string(&mut text).is_ok())
                && is_ngp_car(&text)
        })
        .collect()
}

/// Whether a car's `common.lsp` is NGP's: it sets NGP's keys.
fn is_ngp_car(common: &str) -> bool {
    common.contains("_NGP")
}

/// The cars the launcher offers, of `cars` (the archive ones, the RSF ones and the added ones): the archive slots
/// `ngp_cars` has NGP data for, and every pack car. With RSF's cars, the archive slot 5 is left out: in RallySimFans' archive it
/// is the RSF car last picked, which the list already has. Spec cars without NGP data are listed for Physical.
/// The selected profile checks compatibility before starting (`PhysicsProfile::refusal`).
pub fn ngp_offered(cars: &[Car], ngp_cars: &[u32]) -> Vec<Car> {
    let rsf = cars.iter().any(|c| matches!(c.physics, Physics::Pack(_)) && !c.added);
    let offered = |c: &&Car| {
        matches!(c.physics, Physics::Pack(_) | Physics::Spec(_))
            || ngp_cars.contains(&c.slot) && !(rsf && c.slot == car_pack::SLOT)
    };
    cars.iter().filter(offered).cloned().collect()
}

/// Where NGP reads a car's physics: the game's archive slot, a pack folder raced in slot 5, or a spec car
/// (`vehicles/<id>/car.json`, [`Catalog::add_vehicles`]) raced in slot 5 from its spec.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Physics {
    #[default]
    Archive,
    Pack(PathBuf),
    /// The car's `car.json` (its folder's): the folder holds its model and bank too.
    Spec(PathBuf),
}

/// The folder in the player's folder with the spec cars, one folder per car ([`Catalog::add_vehicles`]):
/// [`rbr_btb::player::VEHICLES`], named once there so the importers writing the folder share it.
pub const VEHICLES: &str = rbr_btb::player::VEHICLES;

/// A car NGP drives: an archive slot's, or a pack car's raced in slot 5. The only real difference is where NGP reads
/// its physics; the game-side differences of slot 5 (NGP's `_Car5` keys, Pirelli tyres, the slot 5 repair rules, the
/// shared ghosts) ride along as data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Car {
    /// Its name: an archive car's folder, upper case (`viewer --car`); a pack car's name.
    pub name: String,
    /// Its game's car number (`rbr-standalone --car`): an archive car's slot, a pack car's slot 5.
    pub slot: u32,
    pub physics: Physics,
    /// The model it is drawn and collided with: its `Cars.ini` entry, a retail stand-in applied with the reason when
    /// its own folder is not installed; or why there is none. An archive car's is its own entry.
    pub model: Result<car_pack::Model, String>,
    /// Its model's `.sgc` path (absolute): the folder holding its `Cars\` folder is the root it resolves
    /// under. None for an archive car, and when there is no model.
    pub model_path: Option<PathBuf>,
    /// The key its camera nudges, FFB sensitivities and championship entries are saved under: an archive car's
    /// folder, upper case; a pack car's [`pack_key`], the same whether RSF's cache or the added cars have it.
    pub key: String,
    /// Its RSF car number, for an RSF cache car (the source shown, RSF's own per-car settings).
    pub rsf_id: Option<u32>,
    pub group: Option<String>,
    /// Its year (RSF's `cars_data.json`), when the source has it: none for an archive or added car.
    pub year: Option<u32>,
    /// The words for its drive train (`FWD`, `AWD with torque split`), when the source names them.
    pub drive_train: Option<String>,
    /// Its FMOD bank, when it has one and it is installed. None for an archive car.
    pub bank: Option<PathBuf>,
    /// The name of the bank its entry names (`cars.ini`, RSF) when that is not installed: the default bank plays.
    pub missing_bank: Option<String>,
    /// An added pack, not RSF's cache (display only).
    pub added: bool,
    /// The sources that have it, the one it is from first (`crate::sources`; display only, empty when unknown).
    pub found_in: Vec<String>,
    /// A spec car whose `car.json` has no `ngp` namespace: it has no NGP data, so only the physical car
    /// ([`crate::physics::PhysicsProfile::Physical`]) drives it.
    pub no_ngp: bool,
    /// Its pack's version, when it is a ReRBR pack's or an earlier ReRBR's copy of it ([`crate::official`]).
    pub pack_version: Option<String>,
    /// The gearbox its `car.json` states ([`spec_gearbox`]); without one the player picks it on the Drive page.
    pub gearbox: Option<CarBox>,
    /// The physical car's tyres until the player picks others (`crate::settings::CarTyres`): its `car.json`'s, else Pro.
    pub tyre_set: TyreSet,
}

impl Default for Car {
    fn default() -> Car {
        Car {
            name: String::new(),
            slot: 0,
            physics: Physics::Archive,
            model: Err(String::new()),
            model_path: None,
            key: String::new(),
            rsf_id: None,
            group: None,
            year: None,
            drive_train: None,
            bank: None,
            missing_bank: None,
            added: false,
            found_in: Vec::new(),
            no_ngp: false,
            pack_version: None,
            gearbox: None,
            tyre_set: TyreSet::Pro,
        }
    }
}

impl Car {
    /// The keys its setups are saved under (the game's slot files and the `Physics/<key>/Setups` folder), its own
    /// first. An archive car's is its number; a pack car's is its own key, an RSF car's `rsf-<number>` (its key
    /// before [`pack_key`]), then `5`: the setups saved before pack cars had keys of their own, offered to every pack
    /// car.
    pub fn setup_keys(&self) -> Vec<String> {
        match &self.physics {
            Physics::Pack(_) => {
                let rsf = self.rsf_id.map(|id| format!("rsf-{id}"));
                [Some(self.key.clone()), rsf, Some(car_pack::SLOT.to_string())].into_iter().flatten().collect()
            }
            Physics::Spec(_) => vec![self.key.clone()],
            Physics::Archive => vec![self.slot.to_string()],
        }
    }

    /// Why the car can't start (a pack car needs its pack and a model), or `None`. An archive car's model is
    /// always its own entry.
    pub fn unavailable(&self) -> Option<String> {
        self.model.as_ref().err().cloned()
    }

    /// Its pack folder, when it is a pack car.
    pub fn pack(&self) -> Option<&Path> {
        match &self.physics {
            Physics::Pack(path) => Some(path),
            _ => None,
        }
    }

    /// Its spec file (`vehicles/<id>/car.json`), when it is a spec car.
    pub fn spec(&self) -> Option<&Path> {
        match &self.physics {
            Physics::Spec(path) => Some(path),
            _ => None,
        }
    }

    /// Its folder in `vehicles/` (`<player>/vehicles/<id>`), when it is a spec car.
    pub fn vehicle_folder(&self) -> Option<&Path> {
        self.spec().and_then(|p| p.parent())
    }

    /// The viewer, `rbr-standalone` and `rbr-sound` flags resolving this car ([`car_pack::Flags`]): its pack or
    /// spec, its model's `.sgc` path, its bank and its saved key, and the `skin` chosen for any car. An archive
    /// car has only the skin. The one place a launch turns a car into those flags.
    pub fn flags(&self, skin: Option<&car_pack::Skin>) -> car_pack::Flags {
        let skin = skin.cloned();
        let mut flags = car_pack::Flags { skin, ..Default::default() };
        match &self.physics {
            Physics::Pack(pack) => flags.pack = Some(pack.clone()),
            Physics::Spec(spec) => flags.spec = Some(spec.clone()),
            Physics::Archive => {}
        }
        if !matches!(self.physics, Physics::Archive) {
            flags.model = self.model_path.clone();
            flags.bank = self.bank.clone();
            flags.key = Some(self.key.clone());
        }
        flags
    }
}

/// What a launch plays for a car: the car with the bank to play, the volumes to play it at and why it plays another
/// sound than the player or its entry asked for ([`with_player_sound`]).
#[derive(Debug, PartialEq)]
pub struct Sound {
    pub car: Car,
    pub volumes: Option<fmod_ini::Volumes>,
    pub problem: Option<String>,
}

/// `car` with the sound the player gave it: the one imported for it into the player's folder `home`
/// ([`crate::car_sounds`]), else what the player's `AudioFMOD.ini` says (`cars/AudioFMOD/AudioFMOD.ini`; NGP's file,
/// `rbr_formats::fmod_ini`): its `[Car05]`, the slot every pack car races in, names a bank that
/// plays in place of the car's own, found in `AudioFMOD/` of `cars/`, else of the game folder `game`, and it sets the
/// volumes (none when it changes none), an imported sound's too. An archive car has no FMOD sound.
/// The problem is a bank the file names that is in neither (the car's own plays), or the one its entry names that is not installed (the default bank plays).
pub fn with_player_sound(car: Car, home: &Path, game: &Path) -> Sound {
    if matches!(car.physics, Physics::Archive) {
        return Sound { car, volumes: None, problem: None };
    }
    let cars = &home.join(car_packs::DIR);
    let slot = cars::resolve(cars, "AudioFMOD\\AudioFMOD.ini")
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|text| fmod_ini::slot(&String::from_utf8_lossy(&text), car_pack::SLOT));
    let asked = slot.as_ref().and_then(|s| s.bank.as_deref());
    let installed = |name: &str| {
        [cars.as_path(), game]
            .into_iter()
            .filter(|root| !root.as_os_str().is_empty())
            .find_map(|root| cars::resolve(root, &format!("AudioFMOD\\{name}.bank")))
    };
    let found = asked.and_then(installed);
    let problem = match (asked, &found) {
        (Some(name), None) => Some(t!("catalog.named_bank_missing", bank = name)),
        (None, _) => car.missing_bank.as_ref().map(|name| t!("catalog.bank_not_installed", bank = name)),
        _ => None,
    };
    let volumes = slot.map(|s| s.volumes).filter(|v| *v != fmod_ini::Volumes::default());
    if let Some(bank) = crate::car_sounds::imported(home, &car.key) {
        return Sound { car: Car { bank: Some(bank), ..car }, volumes, problem: None };
    }
    let bank = found.or_else(|| car.bank.clone());
    Sound { car: Car { bank, ..car }, volumes, problem }
}

/// Why a car cannot start (`unavailable`) in the few words a list has room for.
pub fn short_reason(reason: &str) -> &str {
    if reason == t!("catalog.not_downloaded_in_rsf") {
        t!("catalog.not_downloaded")
    } else {
        reason
    }
}

/// Why a model-less added car cannot start without the retail install (D3): it borrows the retail Car05 model
/// as a stand-in, which a disc-less setup has none of.
pub(crate) fn no_install_model_reason() -> &'static str {
    t!("catalog.needs_install")
}

/// The retail entries of the install at `install` (`Cars/Cars.ini`), for the models' retail stand-ins.
fn retail_entries(install: &Path) -> Result<Vec<cars::CarEntry>, String> {
    let cars_ini = install.join("Cars").join("Cars.ini");
    let text = std::fs::read(&cars_ini).map_err(|e| format!("{}: {e}", cars_ini.display()))?;
    cars::parse(&String::from_utf8_lossy(&text)).map_err(|e| e.to_string())
}

/// A model lookup's failure when there is no retail install: the stand-in needs `Cars.ini`, which a disc-less
/// setup has none of. Other failures (encrypted files, unknown models) stay as they are.
fn no_install_model(error: String, no_retail: bool) -> String {
    if no_retail && error.starts_with("Cars.ini:") {
        no_install_model_reason().into()
    } else {
        error
    }
}

/// The pack cars of RSF's cache at `root` (an RSF install), raced in slot 5, their models checked against the
/// install's `Cars.ini` (`install`) for the retail stand-ins. Without a retail install the stand-in lookup is
/// per car (a model-less car is unavailable with [`no_install_model_reason`]) instead of dropping every car.
fn rsf_cars(install: &Path, root: &Path) -> Result<Vec<Car>, String> {
    let rsf = rsf::Install::open(root)?;
    let (retail, no_retail) = match retail_entries(install) {
        Ok(retail) => (retail, false),
        Err(_) => (Vec::new(), true),
    };
    Ok(rsf
        .cars
        .iter()
        .map(|car| {
            let bank = rsf.audio_bank(car);
            // The pack's files must be plain: `common.lsp` stands for them (we never decrypt RSF-protected files).
            let (path, model) = match rsf.pack(car) {
                Ok(pack) => {
                    let path = pack.path().to_owned();
                    let model = pack
                        .read("common.lsp")
                        .and_then(|_| rsf.model_entry(car, &retail).map_err(|e| no_install_model(e, no_retail)));
                    (path, model)
                }
                Err(_) => {
                    (root.join("rsfdata").join("cars").join(&car.pack), Err(t!("catalog.not_downloaded_in_rsf").into()))
                }
            };
            let model_path = model.as_ref().ok().map(|m| car_pack::file_under(root, &m.entry.file_name));
            Car {
                name: car.name.clone(),
                slot: car_pack::SLOT,
                physics: Physics::Pack(path),
                model,
                model_path,
                key: pack_key(&car.pack),
                rsf_id: Some(car.id),
                group: car.group.clone(),
                year: car.year,
                drive_train: car.drive_train.clone(),
                missing_bank: car.audio.clone().filter(|_| bank.is_none()),
                bank,
                added: false,
                found_in: Vec::new(),
                no_ngp: false,
                pack_version: None,
                gearbox: None,
                tyre_set: TyreSet::Pro,
            }
        })
        .collect())
}

/// A pack car's key: `pack-` and its pack folder's letters and digits, lower case, without RSF's `_ngp<N>` end, so
/// RSF's `Audi_quattro_A2_GrpB_ngp6` and gvrc.de's `Audi quattro A2 GrpB` are one car (`pack-audiquattroa2grpb`).
/// Keys before were `rsf-<number>`, RSF's car number or the added cars' own count ([`Catalog::renamed`]).
pub fn pack_key(pack: &str) -> String {
    let words: String = pack.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    let end = words.rfind("ngp").filter(|&at| words[at + 3..].bytes().all(|b| b.is_ascii_digit()));
    format!("pack-{}", &words[..end.unwrap_or(words.len())])
}

/// A spec car's key: `spec-` and its folder's letters and digits, lower case, so it never collides with a pack
/// car's [`pack_key`] (a spec imported from a pack shares its name but not its key). The key its setups, skins,
/// FFB sensitivities and times are saved under.
pub fn spec_key(folder: &str) -> String {
    let words: String = folder.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    format!("spec-{words}")
}

/// The files in `dir` (non-recursive), sorted by name; empty when it does not read.
fn sorted_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.filter_map(|e| e.ok()).filter(|e| e.path().is_file()).map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    files
}

/// The gearbox a spec states whole: a sequential one, or an H-pattern one with how its gears go in (an Assetto Corsa
/// import knows the pattern alone).
pub(crate) fn spec_gearbox(driveline: &rbr_car_spec::car::Driveline) -> Option<CarBox> {
    let engagement = driveline.gear_engagement.map(|e| match e {
        GearEngagement::Synchro => Engagement::Synchro,
        GearEngagement::Dog => Engagement::Dog,
    });
    match driveline.gearbox_kind? {
        GearboxKind::HPattern => engagement.map(|engagement| CarBox { engagement, sequential: false }),
        GearboxKind::SequentialManual | GearboxKind::SequentialPaddle => Some(crate::settings::SEQUENTIAL),
    }
}

/// The spec car of the folder `folder` (`<player>/vehicles/<id>/`): `car.json` beside its one model
/// (`Cars/<model>/<file>.sgc`) and its sound, one bank (`AudioFMOD/<bank>.bank`) or its engine loops (`Engine/`,
/// `rbr_sound::loop_bank`), raced in slot 5. A folder
/// without a readable `car.json`, more than one model or bank, or no model and no retail stand-in (D3,
/// `no_retail`) lists as unavailable with the reason, like a broken stage. A spec with no `ngp` namespace lists
/// ([`Car::no_ngp`]): the physical car drives it, NGP's physics refuse it ([`crate::physics::PhysicsProfile::refusal`]). Its
/// name, group, year and drive train come from `car.json` (its drive from the core's driveline layout).
fn spec_car(folder: &Path, retail: &[cars::CarEntry], no_retail: bool) -> Car {
    let id = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let spec_path = folder.join("car.json");
    let base = Car {
        name: id.clone(),
        slot: car_pack::SLOT,
        physics: Physics::Spec(spec_path.clone()),
        key: spec_key(&id),
        added: true,
        found_in: vec![crate::sources::PLAYER.to_owned()],
        ..Car::default()
    };
    let text = std::fs::read_to_string(&spec_path).map_err(|e| format!("{}: {e}", spec_path.display()));
    let spec = match text.and_then(|t| rbr_car_spec::car::Car::from_json(&t)) {
        Ok(spec) => spec,
        Err(e) => return Car { model: Err(format!("car.json: {e}")), ..base },
    };
    let name = if spec.name.trim().is_empty() { id.clone() } else { spec.name.clone() };
    let drive_train = spec.driveline.layout.map(|l| {
        match l {
            rbr_car_spec::Layout::Fwd => "FWD",
            rbr_car_spec::Layout::Rwd => "RWD",
            rbr_car_spec::Layout::Awd => "4WD",
        }
        .to_owned()
    });
    let no_ngp = !spec.namespaces.contains_key("ngp");
    let gearbox = spec_gearbox(&spec.driveline);
    let tyre_set = match spec.tyre_set {
        Some(rbr_car_spec::car::TyreSet::Classic) => TyreSet::Classic,
        Some(rbr_car_spec::car::TyreSet::Pro) | None => TyreSet::Pro,
    };
    let (group, year) = (spec.group.clone(), spec.year);
    let car = Car { name, group, year, drive_train, no_ngp, gearbox, tyre_set, ..base };
    // Exactly one model: `Cars/<model>/<file>.sgc`.
    let mut models: Vec<(String, String)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(folder.join("Cars")) {
        let mut dirs: Vec<PathBuf> =
            entries.filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let Some(model_folder) = dir.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            for file in sorted_files(&dir) {
                if file.extension().is_some_and(|x| x.eq_ignore_ascii_case("sgc")) {
                    let stem = file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    models.push((model_folder.clone(), stem));
                }
            }
        }
    }
    let model = match models.len() {
        1 => {
            let (model_folder, file) = &models[0];
            let entry = car_pack::model_entry(model_folder, file);
            match rbr_formats::cars::resolve(folder, &entry.file_name) {
                Some(_) => Ok(car_pack::Model { entry, fallback: None }),
                None => Err(t!("catalog.model_missing", folder = model_folder, file = file)),
            }
        }
        0 if no_retail => Err(no_install_model_reason().into()),
        0 => car_pack::stand_in(retail, car_pack::SLOT as usize, t!("catalog.no_own_model", slot = car_pack::SLOT))
            .map_err(|e| no_install_model(e, no_retail)),
        _ => Err(t!("catalog.many_models").into()),
    };
    // Exactly one sound bank, when it has one.
    let banks: Vec<PathBuf> = sorted_files(&folder.join("AudioFMOD"))
        .into_iter()
        .filter(|p| {
            p.extension().is_some_and(|x| x.eq_ignore_ascii_case("bank"))
                && !p.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().ends_with(".strings.bank"))
        })
        .collect();
    let (bank, bank_problem) = match banks.len() {
        0 => (Some(folder.join("Engine")).filter(|p| p.is_dir()), None),
        1 => (Some(banks[0].clone()), None),
        _ => (None, Some(t!("catalog.many_banks").to_owned())),
    };
    let model_path = model.as_ref().ok().map(|m| car_pack::file_under(folder, &m.entry.file_name));
    let model = match (model, bank_problem) {
        (Err(e), _) => Err(e),
        (_, Some(problem)) => Err(problem),
        (model, None) => model,
    };
    let bank = if model.is_ok() { bank } else { None };
    Car { model_path, model, bank, ..car }
}

/// The spec cars in `dir`, by folder name.
fn spec_cars(dir: &Path, install: &Path) -> Vec<Car> {
    let (retail, no_retail) = match retail_entries(install) {
        Ok(retail) => (retail, false),
        Err(e) => {
            if install.join("Cars").join("Cars.ini").exists() {
                eprintln!("launcher: spec cars: {e}");
            }
            (Vec::new(), true)
        }
    };
    let mut folders: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).map(|e| e.path()).collect())
        .unwrap_or_default();
    folders.sort();
    folders.iter().map(|f| spec_car(f, &retail, no_retail)).collect()
}

/// Removes the spec car's folder `folder` from `vehicles` (its `car.json`, model and bank with it): only a
/// folder directly in `vehicles` goes, as a stage folder in `tracks/` does.
pub fn remove_spec(vehicles: &Path, folder: &Path) -> Result<(), String> {
    if folder.parent() != Some(vehicles) {
        return Err(t!("catalog.not_in_folder", folder = folder.display(), parent = vehicles.display()));
    }
    let id = folder.file_name().ok_or_else(|| t!("catalog.no_folder_name", folder = folder.display()))?;
    crate::archive::safe_folder(id.to_str().ok_or_else(|| t!("catalog.bad_folder_name", folder = folder.display()))?)
        .ok_or_else(|| t!("catalog.bad_folder_name", folder = folder.display()))?;
    std::fs::remove_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))
}

/// The pack car the added row `stored` names, raced in slot 5, its model checked against the added cars' folder
/// (`cars`) for its own model and the install's `Cars.ini` (`retail`) for the retail stand-in. Without a retail
/// install (`no_retail`) a model-less car is unavailable with [`no_install_model_reason`] instead of failing.
fn added_car(cars: &Path, retail: &[cars::CarEntry], no_retail: bool, stored: &car_packs::StoredCar) -> Car {
    let root = cars.join("rsfdata").join("cars");
    let found = rbr_formats::cars::resolve(&root, &stored.pack)
        .or_else(|| rbr_formats::cars::resolve(&root, &format!("{}.zip", stored.pack)));
    let (path, model) = match found {
        Some(path) => {
            let model = car_pack::Pack::open(&path)
                .and_then(|pack| pack.read("common.lsp").map(|_| ()))
                .and_then(|_| added_model(cars, retail, no_retail, stored));
            (path, model)
        }
        None => (root.join(&stored.pack), Err(t!("catalog.not_downloaded").into())),
    };
    let model_path = model.as_ref().ok().map(|m| car_pack::file_under(cars, &m.entry.file_name));
    let bank = stored.audio.as_deref().and_then(|a| cars::resolve(cars, &format!("AudioFMOD\\{a}.bank")));
    Car {
        name: stored.name.clone(),
        slot: car_pack::SLOT,
        physics: Physics::Pack(path),
        model,
        model_path,
        key: pack_key(&stored.pack),
        rsf_id: None,
        group: stored.group.clone(),
        year: stored.year,
        drive_train: stored.drive_train.clone(),
        missing_bank: stored.audio.clone().filter(|_| bank.is_none()),
        bank,
        added: true,
        found_in: vec![crate::sources::PLAYER.to_owned()],
        no_ngp: false,
        pack_version: None,
        gearbox: None,
        tyre_set: TyreSet::Pro,
    }
}

/// The model an added car is drawn and collided with: its own folder's entry, or the retail stand-in's with the
/// reason when its own folder is not installed. Without a retail install (`no_retail`) the stand-in is
/// unavailable with [`no_install_model_reason`] (D3).
fn added_model(
    cars: &Path,
    retail: &[cars::CarEntry],
    no_retail: bool,
    stored: &car_packs::StoredCar,
) -> Result<car_pack::Model, String> {
    if no_retail && matches!(stored.model, StoredModel::StandIn { .. }) {
        return Err(no_install_model_reason().into());
    }
    let (folder, file) = match &stored.model {
        StoredModel::Files { folder, file, .. } => (folder.clone(), file.clone()),
        StoredModel::StandIn { slot } => {
            return car_pack::stand_in(retail, *slot as usize, t!("catalog.retail_car", slot = slot))
                .map_err(|e| no_install_model(e, no_retail));
        }
    };
    let entry = car_pack::model_entry(&folder, &file);
    match rbr_formats::cars::resolve(cars, &entry.file_name) {
        Some(_) => Ok(car_pack::Model { entry, fallback: None }),
        None if no_retail => Err(no_install_model_reason().into()),
        None => car_pack::stand_in(
            retail,
            car_pack::SLOT as usize,
            t!("catalog.model_not_installed", folder = folder, slot = car_pack::SLOT),
        ),
    }
}

/// A stage variant, `track-NN_X` (a community stage's: the path of its files, `rbr_formats::stage_files`), loaded for
/// the weather selected by the game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stage {
    pub name: String,
    pub map: u32,
    pub letter: char,
}

/// Where a selectable map comes from: the game, a RallySimFans stage folder
/// ([`Catalog::set_community_stages`]), or a BTB stage ([`crate::btb`], a stage of its own number).
#[derive(Debug, Clone, PartialEq)]
pub enum Origin {
    Retail,
    Community(rsf::Stage),
    Btb(crate::btb::Btb),
}

/// One selectable map and the stage variants installed for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Map {
    pub number: u32,
    pub stages: Vec<Stage>,
    pub origin: Origin,
}

impl Map {
    /// The map of a RallySimFans stage folder: its variants as the stages.
    fn community_stage(stage: rsf::Stage) -> Map {
        let stages = stage.variants.iter().map(|&l| Stage { name: stage.stage(l), map: stage.id, letter: l }).collect();
        Map { number: stage.id, stages, origin: Origin::Community(stage) }
    }

    /// The community stage, when the map is one's.
    pub fn community(&self) -> Option<&rsf::Stage> {
        match &self.origin {
            Origin::Community(stage) => Some(stage),
            _ => None,
        }
    }

    /// The BTB stage, when the map is one's.
    pub fn btb(&self) -> Option<&crate::btb::Btb> {
        match &self.origin {
            Origin::Btb(btb) => Some(btb),
            _ => None,
        }
    }

    pub fn free_roam(&self) -> bool {
        self.btb().is_some_and(|track| track.free_roam)
    }

    /// The retail map whose presentation the map takes (its weathers): a BTB stage's is `rbr_btb::stage::SKY_MAP`, any
    /// other map's its own number.
    pub fn sky_map(&self) -> u32 {
        match self.origin {
            Origin::Btb(_) => rbr_btb::stage::SKY_MAP,
            _ => self.number,
        }
    }

    /// Why the community or BTB stage cannot start.
    pub fn problem(&self) -> Option<&String> {
        match &self.origin {
            Origin::Community(stage) => stage.problem.as_ref(),
            Origin::Btb(btb) => btb.problem.as_ref(),
            Origin::Retail => None,
        }
    }

    /// The name the menus show: the game's, or the community stage's.
    pub fn name(&self) -> String {
        match &self.origin {
            Origin::Community(stage) => stage.name.clone(),
            Origin::Btb(btb) => btb.name.clone(),
            Origin::Retail => title(self.number).map_or_else(|| format!("Map {}", self.number), str::to_owned),
        }
    }

    /// The season that gives the map's weathers: the game's, a community stage's own (`Season::of_rsf`), or a BTB
    /// stage's (`Season::of_btb`: the rows of its sky map).
    pub fn season<'a>(&self, season: &'a Season) -> Cow<'a, Season> {
        match &self.origin {
            Origin::Community(stage) => Cow::Owned(Season::of_rsf(stage, None)),
            Origin::Btb(btb) => {
                let [good, bad] = btb.weather.each_ref().map(Option::as_deref);
                Cow::Owned(Season::of_btb(season, self.number, self.sky_map()).with_own(self.number, good, bad))
            }
            Origin::Retail => Cow::Borrowed(season),
        }
    }

    /// The game's surface number of the map (0 gravel, 1 tarmac, 2 snow): [`surface_kind`], or the community stage's.
    pub fn surface(&self) -> u32 {
        match &self.origin {
            Origin::Btb(btb) => btb.surface_kind(),
            Origin::Community(stage) => match stage.surface {
                Some(rsf::Surface::Gravel) => 0,
                Some(rsf::Surface::Tarmac) => 1,
                Some(rsf::Surface::Snow) => 2,
                None => surface_kind(self.number),
            },
            Origin::Retail => surface_kind(self.number),
        }
    }
}

/// The tyre wear's names, new to worn (the settings file, `rbr-standalone --wear`, the Drive page).
pub const WEARS: [&str; 3] = ["new", "normal", "worn"];

/// The wear `word` ([`WEARS`]) as a choice.
pub fn wear_label(word: &str) -> &'static str {
    match word {
        "worn" => t!("conditions.wear.worn"),
        "normal" => t!("conditions.wear.normal"),
        _ => t!("conditions.wear.new"),
    }
}

/// The wear `word` ([`WEARS`]) after a label.
pub fn wear_word(word: &str) -> &'static str {
    match word {
        "worn" => t!("conditions.wear_word.worn"),
        "normal" => t!("conditions.wear_word.normal"),
        _ => t!("conditions.wear_word.new"),
    }
}

/// The wear `word` ([`WEARS`]) among other facts, which do not say it is the wear.
pub fn wear_in_line(word: &str) -> &'static str {
    match word {
        "worn" => t!("conditions.wear_in_line.worn"),
        "normal" => t!("conditions.wear_in_line.normal"),
        _ => t!("conditions.wear_in_line.new"),
    }
}

/// The sources of [`Catalog::found_in`] as the player reads them.
pub fn source_names(sources: &[String]) -> String {
    let shown = |name: &String| match name.as_str() {
        crate::sources::PLAYER => t!("sources.yours").to_owned(),
        _ => name.clone(),
    };
    sources.iter().map(shown).collect::<Vec<_>>().join(", ")
}

/// The road wetness `word` (`Weather::mat_words`) as a choice.
pub fn wetness_label(word: &str) -> &'static str {
    match word {
        "wet" => t!("conditions.wetness.wet"),
        "damp" => t!("conditions.wetness.damp"),
        _ => t!("conditions.wetness.dry"),
    }
}

/// The road wetness `word` (`Weather::mat_words`) after a label or among other facts.
pub fn wetness_word(word: &str) -> &'static str {
    match word {
        "wet" => t!("conditions.wetness_word.wet"),
        "damp" => t!("conditions.wetness_word.damp"),
        _ => t!("conditions.wetness_word.dry"),
    }
}

/// Whether to use the game's computed tyre, or a tyre selected by the player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TyreChoice {
    #[default]
    Auto,
    Fixed(u32),
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    /// The cars offered: those of `all_cars` NGP drives ([`Catalog::offer`]).
    pub cars: Vec<Car>,
    /// The retail cars and the RSF ones.
    pub all_cars: Vec<Car>,
    pub maps: Vec<Map>,
    /// The retail maps the launcher does not list ([`Catalog::hide_unlisted`]): the rally school's, which the School
    /// page starts, and the test maps.
    pub unlisted: Vec<Map>,
    /// The pack cars' keys before [`pack_key`] (`rsf-<number>`) and theirs now, for the saved settings and
    /// championships: RSF's numbers first; an added car's own count only where no RSF car has that number.
    pub renamed: Vec<(String, String)>,
    /// The sources that have each map (by number), the one it is from first (`crate::sources`): where two sources
    /// have the same stage it is listed once, from the first, and is "also in" the others.
    pub found_in: BTreeMap<u32, Vec<String>>,
}

impl Catalog {
    /// Reads the install's `Cars/Cars.ini` and groups its `Maps/track-NN_X.lbs` files by map number. Without
    /// `Cars.ini` (a disc-less player folder) the retail slots are simply none, not an error: the embedded
    /// `[Car05]` is never listed as a retail car.
    pub fn scan(install: &Path) -> Result<Catalog, String> {
        let cars_ini = install.join("Cars").join("Cars.ini");
        let cars = match std::fs::read(&cars_ini) {
            Ok(text) => cars::parse(&String::from_utf8_lossy(&text))
                .map_err(|e| e.to_string())?
                .iter()
                .filter_map(|e| {
                    Some(Car {
                        name: car_folder(&e.file_name)?.to_uppercase(),
                        slot: e.index as u32,
                        model: Ok(car_pack::Model { entry: e.clone(), fallback: None }),
                        key: car_folder(&e.file_name)?.to_uppercase(),
                        ..Car::default()
                    })
                })
                .collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(format!("{}: {e}", cars_ini.display())),
        };

        let maps_dir = install.join("Maps");
        let mut maps: BTreeMap<u32, Vec<Stage>> = BTreeMap::new();
        for file in file_names(&maps_dir) {
            let Some(name) = file.strip_suffix(".lbs") else {
                continue;
            };
            let Some((number, letter)) = stage_parts(name) else {
                continue;
            };
            maps.entry(number).or_default().push(Stage { name: name.to_owned(), map: number, letter });
        }
        let maps = maps
            .into_iter()
            .map(|(number, mut stages)| {
                stages.sort_by_key(|s| s.letter);
                Map { number, stages, origin: Origin::Retail }
            })
            .collect();
        Ok(Catalog { all_cars: cars, maps, ..Catalog::default() })
    }

    /// [`Catalog::scan`] of each game folder `(name, folder)` in turn: a retail map or car comes from the first
    /// that has it, and is also in the others ([`Catalog::found_in`], [`Car::found_in`]).
    pub fn scan_sources(folders: &[(String, PathBuf)]) -> Result<Catalog, String> {
        let mut catalog = Catalog::default();
        for (k, (name, folder)) in folders.iter().enumerate() {
            // A later folder that does not read is left out; the first decides as one folder did.
            let found = match Catalog::scan(folder) {
                Ok(found) => found,
                Err(e) if k > 0 => {
                    eprintln!("launcher: {name}: {e}");
                    continue;
                }
                Err(e) => return Err(e),
            };
            for map in found.maps {
                catalog.found_in.entry(map.number).or_default().push(name.clone());
                if catalog.maps.iter().all(|m| m.number != map.number) {
                    catalog.maps.push(map);
                }
            }
            for mut car in found.all_cars {
                match catalog.all_cars.iter_mut().find(|c| c.key == car.key) {
                    Some(have) => have.found_in.push(name.clone()),
                    None => {
                        car.found_in = vec![name.clone()];
                        catalog.all_cars.push(car);
                    }
                }
            }
        }
        catalog.maps.sort_by_key(|m| m.number);
        Ok(catalog)
    }

    /// The sources other than the one it is from that have map `number` too.
    fn also_in(&self, number: u32) -> &[String] {
        self.found_in.get(&number).map_or(&[], |all| all.get(1..).unwrap_or_default())
    }

    /// The stage browser's "Also in" fact for map `number`, when other sources have it too.
    pub fn also_in_fact(&self, number: u32) -> Option<(&'static str, String)> {
        let also = self.also_in(number);
        (!also.is_empty()).then(|| (t!("catalog.also_in"), source_names(also)))
    }

    /// Moves the maps the launcher does not list ([`is_listed`]) out of `maps` into `unlisted`.
    pub fn hide_unlisted(&mut self) {
        let (listed, unlisted) = std::mem::take(&mut self.maps).into_iter().partition(is_listed);
        (self.maps, self.unlisted) = (listed, unlisted);
    }

    /// Replaces the RSF stages by the RallySimFans stage folders of each game folder `(name, root)` in turn
    /// (`<root>/Maps/<id>-<name>/`, `rbr_formats::rsf`, and its BTB stages), after the retail maps; one that does not
    /// load stays listed with its reason ([`Catalog::availability`]). A folder whose `Tracks<id>.ini` does not read, or
    /// whose id a retail map has, is reported and left out. A stage an earlier folder has (an RSF stage by its id, a
    /// BTB stage by its folder's name) is listed once, from the first, and is also in the later.
    pub fn set_community_stages(&mut self, roots: &[(String, PathBuf)]) {
        self.maps.retain(|m| matches!(m.origin, Origin::Retail));
        let retail: Vec<u32> = self.maps.iter().chain(&self.unlisted).map(|m| m.number).collect();
        self.found_in.retain(|number, _| retail.contains(number));
        for (name, root) in roots.iter().filter(|(_, root)| !root.as_os_str().is_empty()) {
            for stage in rsf::scan(root) {
                let stage = match stage {
                    Ok(stage) => stage,
                    Err((folder, e)) => {
                        eprintln!("launcher: RSF {}: {e}", folder.display());
                        continue;
                    }
                };
                if retail.contains(&stage.id) {
                    eprintln!("launcher: RSF stage {} has a retail map's number; left out", stage.id);
                    continue;
                }
                let found = self.found_in.entry(stage.id).or_default();
                found.push(name.clone());
                if found.len() == 1 {
                    self.maps.push(Map::community_stage(stage));
                }
            }
            let taken = self.taken();
            for map in crate::btb::maps(root, |n| taken.contains(&n)) {
                self.add_btb(map, name);
            }
        }
    }

    /// Adds the BTB stage `map` of the source `name`, or notes it in the listed one with its folder's name.
    fn add_btb(&mut self, map: Map, name: &str) {
        let folder_name = |m: &Map| m.btb().and_then(|b| b.folder.file_name()).map(|n| n.to_ascii_lowercase());
        let same = self.maps.iter().find(|m| m.btb().is_some() && folder_name(m) == folder_name(&map));
        match same.map(|m| m.number) {
            Some(number) => self.found_in.entry(number).or_default().push(name.to_owned()),
            None => {
                self.found_in.insert(map.number, vec![name.to_owned()]);
                self.maps.push(map);
            }
        }
    }

    /// Adds the BTB stages in `dir` (`<dir>/<stage>/`) as `source`'s, over the ones listed: first the installed packs'
    /// ([`crate::official`]), then the player's own ([`rbr_btb::player::TRACKS`]). A stage listed already is this
    /// folder's from here on, under the number it is listed with.
    pub fn add_tracks_folder(&mut self, dir: &Path, source: &str) {
        let taken = self.taken();
        for map in crate::btb::folder_maps(dir, |n| taken.contains(&n)) {
            let folder_name = |m: &Map| m.btb().and_then(|b| b.folder.file_name()).map(|n| n.to_ascii_lowercase());
            let same = self.maps.iter_mut().find(|m| m.btb().is_some() && folder_name(m) == folder_name(&map));
            match same {
                Some(listed) => {
                    let number = listed.number;
                    let folder = map.btb().map(|b| b.folder.clone()).unwrap_or_default();
                    let name = rbr_btb::stage::stage_name(&folder, number);
                    listed.stages = vec![Stage { name, map: number, letter: rbr_btb::stage::LETTER }];
                    listed.origin = map.origin;
                    self.found_in.entry(number).or_default().insert(0, source.to_owned());
                }
                None => {
                    self.found_in.insert(map.number, vec![source.to_owned()]);
                    self.maps.push(map);
                }
            }
        }
    }

    /// Adds the BTB stages of `dir` not listed yet (a stage just added), after the maps listed: every position stays.
    pub fn add_new_tracks(&mut self, dir: &Path) {
        let taken = self.taken();
        let listed = |folder: &Path| self.maps.iter().any(|m| m.btb().is_some_and(|b| b.folder == folder));
        let new: Vec<Map> = crate::btb::folder_maps(dir, |n| taken.contains(&n))
            .into_iter()
            .filter(|m| m.btb().is_some_and(|b| !listed(&b.folder)))
            .collect();
        self.maps.extend(new);
    }

    /// Adds the classic stages the player added, from `dir` (`<player>/tracks/<number>-<name>/`, `rbr_formats::rsf`;
    /// the BTB stages beside them are [`Catalog::add_tracks_folder`]'s), after the maps listed; one already listed
    /// stays, and one whose number a listed map has is reported and left out.
    pub fn add_classic_stages(&mut self, dir: &Path) {
        for stage in rsf::scan_maps(dir, &Default::default()) {
            let stage = match stage {
                Ok(stage) => stage,
                Err((folder, _)) if rbr_btb::track::is_track_folder(&folder) => continue,
                Err((folder, e)) => {
                    eprintln!("launcher: added stage {}: {e}", folder.display());
                    continue;
                }
            };
            let listed = |m: &Map| matches!(&m.origin, Origin::Community(s) if s.folder == stage.folder);
            if self.maps.iter().any(listed) {
                continue;
            }
            if self.maps.iter().chain(&self.unlisted).any(|m| m.number == stage.id) {
                eprintln!("launcher: added stage {} has a listed map's number; left out", stage.id);
                continue;
            }
            self.maps.push(Map::community_stage(stage));
        }
    }

    /// Adds the spec cars in `dir` (`<player>/vehicles/<id>/`, one folder per car holding its `car.json`, model
    /// and bank), replacing the ones listed from there: a rescan sees a folder edited or removed since. A car
    /// with no folder of its own takes the retail stand-in from `install`'s `Cars.ini` as an added pack car
    /// does (D3 without one). No index file: a folder there is listed, readable `car.json` or not. A spec car
    /// is never matched against a pack car of the same name: both list. A copy an earlier ReRBR left there
    /// ([`crate::official::is_copy`]) is its pack's version 0, not the player's own.
    pub fn add_vehicles(&mut self, dir: &Path, install: &Path) {
        self.all_cars.retain(|c| !matches!(c.physics, Physics::Spec(_)));
        self.all_cars.extend(spec_cars(dir, install).into_iter().map(|car| {
            match car.vehicle_folder().is_some_and(crate::official::is_copy) {
                true => Car { pack_version: Some(crate::official::COPY_VERSION.to_owned()), ..car },
                false => car,
            }
        }));
    }

    /// Adds the cars of the installed packs in `dir` ([`crate::official`]), after [`Catalog::add_vehicles`]: a pack's
    /// car stands for an earlier ReRBR's copy of its folder's name, and the player's own car of that name for the pack's.
    pub fn add_pack_cars(&mut self, dir: &Path, install: &Path) {
        for car in spec_cars(dir, install) {
            let version = car.vehicle_folder().and_then(|f| crate::official::Manifest::read(f).ok()).map(|m| m.version);
            let car = Car { pack_version: version, found_in: vec![crate::official::SOURCE.to_owned()], ..car };
            match self.all_cars.iter_mut().find(|c| c.key == car.key) {
                Some(listed) if listed.pack_version.is_some() => *listed = car,
                Some(listed) => listed.found_in.push(crate::official::SOURCE.to_owned()),
                None => self.all_cars.push(car),
            }
        }
    }

    /// Replaces the pack cars by those of RSF's cache in the game folder `dir` (none without one; none, with the
    /// reason on stderr, when it doesn't read), then the added cars of `added` (`car_packs::DIR`). A car both have (by pack
    /// folder or name) is the added one: the player downloaded it over RSF's, which is back once it is removed.
    /// Spec cars ([`Catalog::add_vehicles`]) are kept: they are no pack car's copy.
    pub fn set_community_cars(&mut self, install: &Path, dir: &str, added: &Path) {
        self.all_cars.retain(|c| matches!(c.physics, Physics::Archive | Physics::Spec(_)));
        let dir = Path::new(dir.trim());
        let rsf_name = crate::sources::Source::folder(dir.to_owned()).label();
        if dir.join("rsfdata").join("cache").is_dir() {
            match rsf_cars(install, dir) {
                Ok(cars) => {
                    self.all_cars.extend(cars.into_iter().map(|c| Car { found_in: vec![rsf_name.clone()], ..c }))
                }
                Err(e) => eprintln!("launcher: RSF cars: {e}"),
            }
        }
        let pack_name = |c: &Car| -> Option<String> {
            Some(c.pack()?.file_name()?.to_string_lossy().trim_end_matches(".zip").to_lowercase())
        };
        let rsf = self.all_cars.iter().filter_map(|c| Some((c.rsf_id?, c.key.clone())));
        self.renamed = rsf.map(|(id, key)| (format!("rsf-{id}"), key)).collect();
        let stored = car_packs::list(added);
        for car in &stored {
            let old = format!("rsf-{}", car.id);
            if !self.renamed.iter().any(|(k, _)| *k == old) {
                self.renamed.push((old, pack_key(&car.pack)));
            }
        }
        // Without a retail install the stand-in lookup is per car (D3): a model-less added car is
        // unavailable, the others still list. A missing `Cars.ini` is expected disc-less, not an error.
        let (retail, no_retail) = match retail_entries(install) {
            Ok(retail) => (retail, false),
            Err(e) => {
                if install.join("Cars").join("Cars.ini").exists() {
                    eprintln!("launcher: added cars: {e}");
                }
                (Vec::new(), true)
            }
        };
        {
            let mut cars: Vec<Car> = stored.iter().map(|s| added_car(added, &retail, no_retail, s)).collect();
            let same = |a: &Car, b: &Car| {
                let pack = pack_name(a);
                (pack.is_some() && pack == pack_name(b)) || a.name.eq_ignore_ascii_case(&b.name)
            };
            // The player's folder is the first source: RSF's copy is "also in". An added car with no bank of its
            // own plays the bank RSF gives the car it replaces.
            for car in &mut cars {
                if let Some(rsf) = self.all_cars.iter().find(|c| c.rsf_id.is_some() && same(c, car)) {
                    car.found_in.push(rsf_name.clone());
                    if car.bank.is_none() && car.missing_bank.is_none() {
                        (car.bank, car.missing_bank) = (rsf.bank.clone(), rsf.missing_bank.clone());
                    }
                }
            }
            self.all_cars.retain(|c| {
                matches!(c.physics, Physics::Archive | Physics::Spec(_)) || !cars.iter().any(|a| same(c, a))
            });
            self.all_cars.extend(cars);
        }
    }

    /// Offers pack and spec cars, with the archive's NGP slots `ngp_cars` ([`ngp_offered`]).
    pub fn offer(&mut self, ngp_cars: &[u32]) {
        self.cars = ngp_offered(&self.all_cars, ngp_cars);
    }

    /// The numbers of the maps, listed or not.
    fn taken(&self) -> Vec<u32> {
        self.maps.iter().chain(&self.unlisted).map(|m| m.number).collect()
    }

    /// The installed map with `number`, listed or not.
    pub fn map(&self, number: u32) -> Option<&Map> {
        self.maps.iter().chain(&self.unlisted).find(|m| m.number == number)
    }

    /// The maps list's row of `number`.
    pub fn map_index(&self, number: u32) -> Option<usize> {
        self.maps.iter().position(|m| m.number == number)
    }

    /// Resolves the game's selected row (the random weather's from `draws`) to the installed stage variant and its
    /// wetness.
    pub fn stage_weather(
        &self,
        season: &Season,
        map: u32,
        preset: Preset,
        draws: weather::Draws,
    ) -> Result<(Stage, Weather), String> {
        let entry = self.map(map);
        if let Some(problem) = entry.and_then(Map::problem) {
            return Err(problem.clone());
        }
        let season = entry.map_or(Cow::Borrowed(season), |m| m.season(season));
        let weather = weather::quick_race(&season, map, preset, draws)?;
        let stage = self.stage_of(map, &weather).ok_or_else(|| {
            let stage = weather.stage();
            match preset {
                Preset::Good => t!("catalog.no_stage_file.good", stage = stage),
                Preset::Random => t!("catalog.no_stage_file.random", stage = stage),
                Preset::Bad => t!("catalog.no_stage_file.bad", stage = stage),
            }
        })?;
        Ok((stage, weather))
    }

    /// The stage and weather a saved ghost's weather `words` bring on `map` (`E18_ConnGhostMemory::Dispatch` sets the
    /// weather from the file; `Season::ghost_weather`), or `None` when the map's season has no row for them or the
    /// stage is not installed.
    pub fn ghost_stage_weather(
        &self,
        season: &Season,
        map: u32,
        words: &rbr_formats::ghost::Weather,
    ) -> Option<(Stage, Weather)> {
        let entry = self.map(map)?;
        if entry.community().is_some_and(|r| r.problem.is_some()) {
            return None;
        }
        let weather = entry.season(season).ghost_weather(map, words)?;
        Some((self.stage_of(map, &weather)?, weather))
    }

    /// The installed stage of `map` that `weather` loads (its letter).
    pub fn stage_of(&self, map: u32, weather: &Weather) -> Option<Stage> {
        let entry = self.map(map);
        let name = weather.stage();
        entry
            .and_then(|m| {
                m.stages
                    .iter()
                    .find(|s| s.map == map && s.letter == weather.letter_char() && stage_files::name(&s.name) == name)
            })
            .cloned()
    }

    /// The map is startable only if both original presets select installed stage variants.
    pub fn availability(&self, season: &Season, map: &Map) -> Result<(), String> {
        let mut reasons = Vec::new();
        for preset in [Preset::Good, Preset::Bad] {
            if let Err(reason) = self.stage_weather(season, map.number, preset, weather::Draws::default()) {
                reasons.push(reason);
            }
        }
        reasons.dedup();
        if reasons.is_empty() {
            Ok(())
        } else {
            Err(reasons.join("; "))
        }
    }

    pub fn startable_maps<'a>(&'a self, season: &Season) -> Vec<&'a Map> {
        self.maps.iter().filter(|map| self.availability(season, map).is_ok()).collect()
    }
}

/// The file names in `dir`, empty when it does not read.
fn file_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|entries| entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect())
        .unwrap_or_default()
}

/// The folder of a `Cars.ini` model path (`Cars\\xsara\\xsara.sgc` gives `xsara`).
fn car_folder(dos_path: &str) -> Option<&str> {
    dos_path.split(['\\', '/']).rev().nth(1)
}

/// `track-54_E` gives map 54, variant `E`.
pub fn stage_parts(name: &str) -> Option<(u32, char)> {
    let (number, letter) = name.strip_prefix("track-")?.split_once('_')?;
    let mut letters = letter.chars();
    match (number.parse().ok(), letters.next(), letters.next()) {
        (Some(map), Some(l), None) if l.is_ascii_uppercase() => Some((map, l)),
        _ => None,
    }
}

/// The game's surface number (`E14_4a1330`): 0 gravel, 1 tarmac, 2 snow.
pub fn surface_kind(map: u32) -> u32 {
    match map {
        10..=18 => 2,
        0x29..=0x31 | 0x49 | 0x55 | 0x56 | 0x5e => 1,
        _ => 0,
    }
}

/// The letter of a variant or cloud number (M, N, E, O, S), `?` past them.
fn variant_letter(n: u32) -> char {
    ['M', 'N', 'E', 'O', 'S'].get(n as usize).copied().unwrap_or('?')
}

/// A season row's weather word, as the Drive page labels it.
fn preset_word(preset: u32) -> &'static str {
    match preset {
        0 => t!("conditions.row.crisp"),
        1 => t!("conditions.row.hazy"),
        2 => t!("conditions.row.no_rain"),
        3 => t!("conditions.row.light_rain"),
        4 => t!("conditions.row.heavy_rain"),
        5 => t!("conditions.row.no_snow"),
        6 => t!("conditions.row.light_snow"),
        7 => t!("conditions.row.heavy_snow"),
        8 => t!("conditions.row.light_fog"),
        9 => t!("conditions.row.heavy_fog"),
        _ => "?",
    }
}

/// A season row's cloud word, as the Drive page labels it.
fn cloud_word(cloud: u32) -> &'static str {
    match cloud {
        0 => t!("conditions.row.clear"),
        1 => t!("conditions.row.part_cloud"),
        2 => t!("conditions.row.light_cloud"),
        3 => t!("conditions.row.heavy_cloud"),
        _ => "?",
    }
}

/// The time of day a cloud letter starts at, as the Drive page labels it (M morning, N noon, E evening,
/// `rbr_gameplay::weather::start_clock`); another letter shows as itself.
fn time_word(cloud_letter: u32) -> String {
    match cloud_letter {
        0 => t!("conditions.row.morning").to_owned(),
        1 => t!("conditions.row.noon").to_owned(),
        2 => t!("conditions.row.evening").to_owned(),
        letter => variant_letter(letter).to_string(),
    }
}

/// A season row's Drive page label from its words, e.g. "Heavy fog, heavy cloud, morning (O)": the weather word,
/// the cloud, the time of day from the cloud letter and the track variant letter.
pub fn row_label(row: &weather::Row) -> String {
    let variant = variant_letter(row.letter);
    format!("{}, {}, {} ({variant})", preset_word(row.preset), cloud_word(row.cloud), time_word(row.cloud_letter))
}

/// The map's season rows with their Drive page labels: the game's own weathers for the stage, exactly as authored
/// (`Map::season`: retail `Season::load`, a community stage's own). Rows with identical words show once (the first
/// is kept). Each entry is the row's season-table index, its `TrackSettings.ini` section and its label.
pub fn environment_rows(season: &weather::Season, map: u32) -> Vec<(usize, String, String)> {
    let mut seen = std::collections::HashSet::new();
    let sky = season.sky.unwrap_or(map);
    season
        .rows_of(map)
        .filter(|&k| {
            let row = &season.rows[k];
            seen.insert((row.letter, row.cloud, row.cloud_letter, row.preset))
        })
        .filter_map(|k| {
            let row = &season.rows[k];
            let section = rsf::WeatherRow::section_name(sky, row.letter, row.cloud_letter, row.preset, row.cloud)?;
            Some((k, section, row_label(row)))
        })
        .collect()
}

/// The map's season row with the `TrackSettings.ini` section `section`, if it is the map's.
pub fn row_by_section(season: &weather::Season, map: u32, section: &str) -> Option<usize> {
    let sky = season.sky.unwrap_or(map);
    season.rows_of(map).find(|&k| {
        let row = &season.rows[k];
        rsf::WeatherRow::section_name(sky, row.letter, row.cloud_letter, row.preset, row.cloud).as_deref()
            == Some(section)
    })
}

pub fn tyre_label(tyre: u32) -> &'static str {
    match tyre {
        0 => t!("conditions.tyre.tarmac_dry"),
        1 => t!("conditions.tyre.tarmac_damp"),
        2 => t!("conditions.tyre.tarmac_wet"),
        3 => t!("conditions.tyre.gravel_dry"),
        4 => t!("conditions.tyre.gravel_damp"),
        5 => t!("conditions.tyre.gravel_wet"),
        6 => t!("common.snow"),
        _ => t!("conditions.tyre.unknown"),
    }
}

pub fn map_label(map: &Map) -> String {
    match &map.origin {
        Origin::Community(stage) => format!("{} {}", map.number, stage.name),
        Origin::Btb(btb) => format!("{} {} (BTB)", map.number, btb.name),
        Origin::Retail => match title(map.number) {
            Some(name) => format!("{} {name}", map.number),
            None => map.number.to_string(),
        },
    }
}

/// Whether the launcher lists `map`: an RSF stage or one of the 36 retail rally stages, not the rally school's and test
/// maps (`[HOMEBASE]`, `[RSSTAGE]`, `[RALLYYARD]` and the unnamed ones), whose lessons are the School page's. They
/// still start from the viewer's and `rbr-standalone`'s command lines.
pub fn is_listed(map: &Map) -> bool {
    !matches!(map.origin, Origin::Retail) || title(map.number).is_some_and(|name| !name.starts_with('['))
}

/// The stage's name in the game: `E52ModeHost::M4a1020` (0x4a1020), queried by map number.
pub fn title(map: u32) -> Option<&'static str> {
    Some(match map {
        10 => "Kaihuavaara",
        11 => "Mustaselka",
        12 => "Sikakama",
        13 => "Autiovaara",
        14 => "Kaihuavaara II",
        15 => "Mustaselka II",
        20 => "Harwood Forest",
        21 => "Falstone",
        22 => "Chirdonhead",
        23 => "Shepherds Shield",
        24 => "Harwood Forest II",
        25 => "Chirdonhead II",
        31 => "NewBobs",
        32 => "Greenhills",
        33 => "Mineshaft",
        34 => "East-West",
        35 => "NewBobs II",
        36 => "East-West II",
        41 => "Cote D'Arbroz",
        42 => "Joux Verte",
        43 => "Bisanne",
        44 => "Joux Plane",
        45 => "Joux Verte II",
        46 => "Cote D'Arbroz II",
        51 => "Noiker",
        52 => "Sipirkakim",
        53 => "Pirka Menoko",
        54 => "Tanner",
        55 => "Noiker II",
        56 => "Tanner II",
        61 => "Fraizer Wells",
        62 => "Prospect Ridge",
        63 => "Diamond Creek",
        64 => "Hualapai Nation",
        65 => "Prospect Ridge II",
        66 => "Diamond Creek II",
        71 | 74..=77 | 79 | 80 | 82 | 87 => "[RSSTAGE]",
        72 | 73 | 78 | 81 | 83..=86 | 88 | 89 => "[RALLYYARD]",
        18 | 28 | 39 | 49 | 59 | 69 => return None,
        _ => "[HOMEBASE]",
    })
}

/// The car's name with its group, as the times log keeps it and the command line prints it ([`shown_car_label`] for the
/// player).
pub fn car_label(car: &Car) -> String {
    label_with(car, ["no group", "added", "spec"])
}

/// [`car_label`] in the player's language.
pub fn shown_car_label(car: &Car) -> String {
    label_with(car, [t!("catalog.no_group"), t!("catalog.added"), t!("catalog.spec")])
}

fn label_with(car: &Car, [no_group, added, spec]: [&str; 3]) -> String {
    let group = car.group.as_deref().unwrap_or(no_group);
    match &car.physics {
        Physics::Pack(_) if car.added => format!("{} ({group}, {added})", car.name),
        Physics::Pack(_) => format!("{} ({group})", car.name),
        Physics::Spec(_) => format!("{} ({group}, {spec})", car.name),
        Physics::Archive => format!("{} ({})", car.name, car.slot),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_gameplay::weather::Row;

    /// NGP cars: none in the retail archive (`RBR_DATA`), 2, 4, 5 and 6 in our test archive (`RBR_NGP_PHYSICS`, NGP
    /// cars installed into those slots).
    #[test]
    fn ngp_cars_come_from_the_archive() {
        let Some(data) = rbr_formats::data::Data::from_env() else {
            eprintln!("skipping: RBR_DATA not set");
            return;
        };
        assert_eq!(ngp_cars(&data.resolve("Root/physics.rbz").expect("retail physics.rbz")), Vec::<u32>::new());
        if let Some(ngp) = std::env::var_os("RBR_NGP_PHYSICS") {
            assert_eq!(ngp_cars(Path::new(&ngp)), [2, 4, 5, 6]);
        }
    }

    /// An archive car's setups are its number's; a pack car's has its own key, then the old slot 5's.
    #[test]
    fn setup_keys_are_the_cars_own_with_slot_5_behind_a_pack_car() {
        let pack = |key: &str| Car {
            name: "Evo".into(),
            slot: car_pack::SLOT,
            physics: Physics::Pack("/p".into()),
            key: key.into(),
            ..Car::default()
        };
        let car = |slot| Car { slot, name: "Evo".into(), ..Car::default() };
        assert_eq!(car(6).setup_keys(), ["6"]);
        assert_eq!(pack("pack-evo").setup_keys(), ["pack-evo", "5"]);
        assert_eq!(Car { rsf_id: Some(24), ..pack("pack-evo") }.setup_keys(), ["pack-evo", "rsf-24", "5"]);
        // A spec car's setups are only its own key's, never a pack car's slot-5 files.
        let spec = Car {
            name: "Evo".into(),
            slot: car_pack::SLOT,
            physics: Physics::Spec("/vehicles/evo/car.json".into()),
            key: "spec-evo".into(),
            ..Car::default()
        };
        assert_eq!(spec.setup_keys(), ["spec-evo"]);
        assert_eq!(spec_key("Evo_NGP7"), "spec-evongp7");
        assert_ne!(spec_key("Evo_NGP7"), pack_key("Evo_NGP7"));
    }

    /// A sequential box or an H-pattern with its engagement is the car's; a pattern alone leaves the pick to the player.
    #[test]
    fn a_spec_s_gearbox_is_the_car_s_when_it_is_stated_whole() {
        let of = |kind, engagement| {
            let driveline =
                rbr_car_spec::car::Driveline { gearbox_kind: kind, gear_engagement: engagement, ..Default::default() };
            spec_gearbox(&driveline).map(CarBox::arg)
        };
        assert_eq!(of(Some(GearboxKind::HPattern), Some(GearEngagement::Synchro)), Some("synchro"));
        assert_eq!(of(Some(GearboxKind::HPattern), Some(GearEngagement::Dog)), Some("dog"));
        assert_eq!(of(Some(GearboxKind::SequentialPaddle), None), Some("sequential"));
        assert_eq!(of(Some(GearboxKind::SequentialManual), Some(GearEngagement::Dog)), Some("sequential"));
        assert_eq!(of(Some(GearboxKind::HPattern), None), None);
        assert_eq!(of(None, None), None);
    }

    /// The spec cars of `vehicles/<id>/`: one folder per car, listed from its `car.json` with its one model
    /// and bank; a broken folder lists unavailable with the reason. No install needed (its model is its own).
    #[test]
    fn spec_cars_are_scanned_from_their_folders() {
        let dir = crate::test_dir("catalog-spec-cars");
        let vehicles = dir.join("vehicles");
        let install = dir.join("empty");
        std::fs::create_dir_all(&install).unwrap();
        let write_spec = |folder: &Path, name: &str, ngp: bool| {
            let mut spec = rbr_car_spec::car::Car::new(name);
            spec.group = Some("Rally 2".into());
            spec.year = Some(2019);
            spec.driveline.layout = Some(rbr_car_spec::Layout::Fwd);
            spec.tyre_set = (!ngp).then_some(rbr_car_spec::car::TyreSet::Classic);
            if ngp {
                spec.namespaces.insert("ngp".into(), rbr_car_spec::car::Namespace { files: vec![] });
            }
            spec.write(&folder.join("car.json")).unwrap();
        };
        let model = |folder: &Path, model_folder: &str, file: &str| {
            let sgc = folder.join("Cars").join(model_folder).join(format!("{file}.sgc"));
            std::fs::create_dir_all(sgc.parent().unwrap()).unwrap();
            std::fs::write(sgc, b"sgc").unwrap();
        };
        // One good spec car with its bank.
        let good = vehicles.join("Evo_NGP7");
        std::fs::create_dir_all(good.join("AudioFMOD")).unwrap();
        std::fs::write(good.join("AudioFMOD/evo.bank"), b"bank").unwrap();
        std::fs::write(good.join("AudioFMOD/evo.strings.bank"), b"strings").unwrap();
        write_spec(&good, "Mitsubishi Lancer Evo X", true);
        model(&good, "evo", "evo");
        // One folder with no car.json, one with two models, one with no ngp namespace (it lists).
        std::fs::create_dir_all(vehicles.join("NoSpec")).unwrap();
        let two = vehicles.join("TwoModels");
        std::fs::create_dir_all(&two).unwrap();
        write_spec(&two, "Two Models", true);
        model(&two, "a", "a");
        model(&two, "b", "b");
        let bare = vehicles.join("Bare");
        std::fs::create_dir_all(&bare).unwrap();
        write_spec(&bare, "Bare Spec", false);
        model(&bare, "bare", "bare");
        // One with engine loops of its own.
        let folder_engine = bare.join("Engine");
        std::fs::create_dir_all(&folder_engine).unwrap();
        // One with two banks.
        let loud = vehicles.join("Loud");
        std::fs::create_dir_all(loud.join("AudioFMOD")).unwrap();
        std::fs::write(loud.join("AudioFMOD/a.bank"), b"a").unwrap();
        std::fs::write(loud.join("AudioFMOD/b.bank"), b"b").unwrap();
        write_spec(&loud, "Loud Spec", true);
        model(&loud, "loud", "loud");

        let mut catalog = Catalog::default();
        catalog.add_vehicles(&vehicles, &install);
        let by_name = |name: &str| catalog.all_cars.iter().find(|c| c.name == name).unwrap();
        assert_eq!(catalog.all_cars.len(), 5);
        let car = by_name("Mitsubishi Lancer Evo X");
        assert_eq!(car.key, "spec-evongp7");
        assert_eq!(
            (car.group.as_deref(), car.year, car.drive_train.as_deref()),
            (Some("Rally 2"), Some(2019), Some("FWD"))
        );
        assert_eq!(car.unavailable(), None);
        assert_eq!(car.model.as_ref().unwrap().fallback, None);
        assert_eq!(car.model_path, Some(good.join("Cars/evo/evo.sgc")));
        assert_eq!(car.bank, Some(good.join("AudioFMOD/evo.bank")));
        assert_eq!(car.spec(), Some(good.join("car.json").as_path()));
        assert_eq!(car.vehicle_folder(), Some(good.as_path()));
        assert_eq!(car_label(car), "Mitsubishi Lancer Evo X (Rally 2, spec)");
        let argv = car.flags(None).argv();
        let at = argv.iter().position(|a| a == "--car-spec").unwrap();
        assert_eq!(argv[at + 1], good.join("car.json").display().to_string());
        assert!(!argv.contains(&"--car-pack".to_owned()));
        // The broken folders list with their reasons.
        let failed = |name: &str| {
            catalog.all_cars.iter().find(|c| c.name == name || c.key == spec_key(name)).unwrap().unavailable().unwrap()
        };
        assert!(failed("NoSpec").contains("car.json"), "{}", failed("NoSpec"));
        assert!(failed("Two Models").contains("more than one model"), "{}", failed("Two Models"));
        assert!(failed("Loud Spec").contains("more than one sound bank"), "{}", failed("Loud Spec"));
        // A spec with no `ngp` namespace lists as available, marked as having no NGP data (the physical car drives it).
        let bare = by_name("Bare Spec");
        assert_eq!((bare.unavailable(), bare.no_ngp), (None, true));
        assert_eq!(bare.bank, Some(folder_engine), "its own loops are its sound");
        assert!(!car.no_ngp);
        assert_eq!([car.tyre_set, bare.tyre_set], [TyreSet::Pro, TyreSet::Classic]);
        // A rescan replaces them (a removed folder goes), and set_community_cars keeps them.
        std::fs::remove_dir_all(&loud).unwrap();
        catalog.set_community_cars(&install, " ", &dir.join("cars"));
        catalog.add_vehicles(&vehicles, &install);
        assert_eq!(catalog.all_cars.len(), 4);
        assert!(catalog.all_cars.iter().any(|c| c.key == "spec-evongp7"));
        // Removal takes the folder, and only a folder in vehicles/.
        assert!(remove_spec(&vehicles, &good).is_ok());
        assert!(!good.exists());
        assert!(remove_spec(&vehicles, &dir.join("outside")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The player's `AudioFMOD.ini` `[Car05]` swaps a pack car's bank (from the player's folder or the game's) and
    /// sets its volumes; a bank that is nowhere, another slot, no file and an archive car leave the car alone, and
    /// the problems say what the player asked for in vain.
    #[test]
    fn audio_fmod_ini_gives_a_pack_car_its_bank_and_volumes() {
        let dir = crate::test_dir("catalog-audio-ini");
        let (cars, game) = (dir.join("cars"), dir.join("game"));
        for (root, bank) in [(&cars, "Clio_Williams_B"), (&game, "Escort")] {
            std::fs::create_dir_all(root.join("AudioFMOD")).unwrap();
            std::fs::write(root.join(format!("AudioFMOD/{bank}.bank")), b"bank").unwrap();
        }
        let own = cars.join("AudioFMOD/own.bank");
        let pack =
            Car { name: "P".into(), physics: Physics::Pack("/p".into()), bank: Some(own.clone()), ..Car::default() };
        let sound = |car: &Car| with_player_sound(car.clone(), &dir, &game);
        let unchanged = |car: &Car, problem: Option<&str>| Sound {
            car: car.clone(),
            volumes: None,
            problem: problem.map(str::to_owned),
        };
        // No file: nothing changes.
        assert_eq!(sound(&pack), unchanged(&pack, None));
        let ini = |text: &str| std::fs::write(cars.join("AudioFMOD/audiofmod.ini"), text).unwrap();
        ini("[Car05]\nbankName = clio_williams_b\nmasterVolume = 0.58\ngearVolume=2\n");
        let Sound { car, volumes, problem } = sound(&pack);
        assert_eq!(car.bank, Some(cars.join("AudioFMOD/Clio_Williams_B.bank")), "the name resolves without case");
        let volumes = volumes.unwrap();
        assert_eq!((volumes.master, volumes.gear, volumes.engine, problem), (0.58, 2.0, 1.0, None));
        // The game folder's banks (an RSF install's) are named too.
        ini("[Car05]\nbankName=Escort\n");
        assert_eq!(sound(&pack).car.bank, Some(game.join("AudioFMOD/Escort.bank")));
        // An empty `bankName` keeps the car's own bank; the volumes still apply.
        ini("[Car05]\nbankName=\nwindVolume=0.2\n");
        let kept = sound(&pack);
        assert_eq!((kept.car.bank, kept.volumes.map(|v| v.wind), kept.problem), (Some(own.clone()), Some(0.2), None));
        // A bank that is nowhere keeps it too, and is the problem.
        ini("[Car05]\nbankName=Nowhere\n");
        let lost = sound(&pack);
        assert_eq!(lost.car, pack);
        assert!(lost.problem.is_some_and(|p| p.contains("Nowhere.bank")));
        // A sound imported for the car comes first, at the ini's volumes, and nothing is asked for in vain.
        let keyed = Car { key: "pack-p".into(), ..pack.clone() };
        let imported = dir.join("sounds/pack-p");
        std::fs::create_dir_all(&imported).unwrap();
        std::fs::write(imported.join("Better.v1.0.strings.bank"), b"strings").unwrap();
        std::fs::write(imported.join("Better.v1.0.bank"), b"bank").unwrap();
        ini("[Car05]\nbankName=Nowhere\nwindVolume=0.2\n");
        let better = sound(&keyed);
        assert_eq!(better.car.bank, Some(imported.join("Better.v1.0.bank")));
        assert_eq!((better.volumes.map(|v| v.wind), better.problem), (Some(0.2), None));
        assert_eq!(sound(&pack).car.bank, Some(own.clone()), "only that car");
        // Other slots are not the pack cars'; an archive car has no FMOD sound.
        ini("[Car00]\nbankName=Clio_Williams_B\n");
        assert_eq!(sound(&pack), unchanged(&pack, None));
        ini("[Car05]\nbankName=Clio_Williams_B\n");
        let retail = Car { slot: 5, ..Car::default() };
        assert_eq!(sound(&retail), unchanged(&retail, None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A spec car plays its own engine loops whatever banks are installed; only a bank the player asks for replaces
    /// them.
    #[test]
    fn a_spec_car_plays_its_own_loops() {
        let dir = crate::test_dir("catalog-own-loops");
        let (cars, game) = (dir.join("cars"), dir.join("game"));
        let folder = dir.join("vehicles/vw-golf-ii-gti-16v-gra");
        let own = folder.join("Engine");
        let golf = Car { physics: Physics::Spec(folder.join("car.json")), bank: Some(own.clone()), ..Car::default() };
        let bank = || with_player_sound(golf.clone(), &dir, &game).car.bank;
        for root in [&cars, &game] {
            std::fs::create_dir_all(root.join("AudioFMOD")).unwrap();
            std::fs::write(root.join("AudioFMOD/Golf_mk2_GrpA.bank"), b"bank").unwrap();
        }
        assert_eq!(bank(), Some(own));
        std::fs::write(cars.join("AudioFMOD/AudioFMOD.ini"), "[Car05]\nbankName=Golf_mk2_GrpA\n").unwrap();
        assert_eq!(bank(), Some(cars.join("AudioFMOD/Golf_mk2_GrpA.bank")), "the player's choice");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An added car that replaces an RSF car and has no bank of its own plays RSF's bank for it; one with its own
    /// keeps it. No retail install needed.
    #[test]
    fn an_added_car_takes_the_bank_of_the_rsf_car_it_replaces() {
        let dir = crate::test_dir("catalog-added-bank");
        let (rsf_root, added) = (dir.join("rsf"), dir.join("cars"));
        let cache = rsf_root.join("rsfdata").join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::create_dir_all(rsf_root.join("AudioFMOD")).unwrap();
        for bank in ["Escort_Mk2_Grp4", "Rsf_Other"] {
            std::fs::write(rsf_root.join(format!("AudioFMOD/{bank}.bank")), b"bank").unwrap();
        }
        for pack in ["Fiat_131_ngp7", "Other_ngp7", "Gone_ngp7"] {
            let folder = rsf_root.join("rsfdata/cars").join(pack);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("common.lsp"), "x").unwrap();
        }
        let json = |rows: &[&str]| format!("[\n{}\n]\n", rows.join(",\n"));
        std::fs::write(cache.join("cargroups.json"), "[]").unwrap();
        std::fs::write(
            cache.join("carmodels.json"),
            json(&["{\"id\":1,\"name\":\"m\",\"path\":\"m\",\"filename\":\"m\",\"fallback\":5}"]),
        )
        .unwrap();
        let row = |id: u32, name: &str, pack: &str, audio: &str| {
            format!("{{\"id\":{id},\"name\":\"{name}\",\"path\":\"{pack}\",\"carmodel_id\":1,\"audio\":\"{audio}\"}}")
        };
        std::fs::write(
            cache.join("cars.json"),
            json(&[
                &row(1, "Fiat 131", "Fiat_131_ngp7", "Escort_Mk2_Grp4"),
                &row(2, "Other", "Other_ngp7", "Rsf_Other"),
                &row(3, "Gone", "Gone_ngp7", "Not_Installed"),
            ]),
        )
        .unwrap();
        std::fs::write(cache.join("cars_data.json"), "[]").unwrap();
        std::fs::create_dir_all(added.join("AudioFMOD")).unwrap();
        std::fs::write(added.join("AudioFMOD/Mine.bank"), b"bank").unwrap();
        let stored = |id, name: &str, pack: &str, audio: Option<&str>| crate::car_packs::StoredCar {
            id,
            name: name.into(),
            pack: pack.into(),
            group: None,
            drive_train: None,
            year: None,
            revision: String::new(),
            audio: audio.map(str::to_owned),
            model: crate::car_packs::StoredModel::Files { folder: "m".into(), file: "m".into(), name: "m".into() },
        };
        crate::car_packs::write_cars(
            &added,
            &[
                stored(1, "Fiat 131 (added)", "Fiat_131_ngp7", None),
                stored(2, "Other (added)", "Other_ngp7", Some("Mine")),
                stored(3, "Gone (added)", "Gone_ngp7", None),
            ],
        )
        .unwrap();
        let mut catalog = Catalog::default();
        catalog.set_community_cars(&dir.join("no-install"), &rsf_root.display().to_string(), &added);
        let car = |name: &str| catalog.all_cars.iter().find(|c| c.name == name).unwrap();
        assert!(car("Fiat 131 (added)").added);
        assert_eq!(car("Fiat 131 (added)").bank, Some(rsf_root.join("AudioFMOD/Escort_Mk2_Grp4.bank")));
        assert_eq!(car("Other (added)").bank, Some(added.join("AudioFMOD/Mine.bank")));
        let gone = car("Gone (added)");
        assert_eq!((gone.bank.clone(), gone.missing_bank.as_deref()), (None, Some("Not_Installed")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A car whose entry names a bank that is not installed says so, unless the file names another that is.
    #[test]
    fn a_car_with_a_missing_bank_says_so() {
        let dir = crate::test_dir("catalog-missing-bank");
        let pack = Car { physics: Physics::Pack("/p".into()), missing_bank: Some("Gone".into()), ..Car::default() };
        let sound = with_player_sound(pack.clone(), &dir, Path::new(""));
        assert_eq!(sound.problem.as_deref(), Some("Gone.bank is not installed"));
        assert_eq!(sound.car, pack);
        std::fs::create_dir_all(dir.join("cars/AudioFMOD")).unwrap();
        std::fs::write(dir.join("cars/AudioFMOD/Here.bank"), b"bank").unwrap();
        std::fs::write(dir.join("cars/AudioFMOD/AudioFMOD.ini"), "[Car05]\nbankName=Here\n").unwrap();
        assert_eq!(with_player_sound(pack, &dir, Path::new("")).problem, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// NGP's archive slots are offered, the others hidden; with RSF cars the archive slot 5 is too.
    #[test]
    fn the_offered_cars_are_the_ones_ngp_drives() {
        let retail = |slot| Car { slot, name: format!("RETAIL{slot}"), ..Car::default() };
        let rsf = Car {
            slot: car_pack::SLOT,
            name: "RSF".into(),
            physics: Physics::Pack("/p".into()),
            key: "rsf-24".into(),
            ..Car::default()
        };
        let cars: Vec<Car> = (0..8).map(retail).collect();
        let names = |cars: Vec<Car>| cars.into_iter().map(|c| c.name).collect::<Vec<_>>();
        assert_eq!(names(ngp_offered(&cars, &[2, 4, 5, 6])), ["RETAIL2", "RETAIL4", "RETAIL5", "RETAIL6"]);
        assert!(ngp_offered(&cars, &[]).is_empty());
        let with_rsf: Vec<Car> = cars.into_iter().chain([rsf]).collect();
        assert_eq!(names(ngp_offered(&with_rsf, &[2, 4, 5, 6])), ["RETAIL2", "RETAIL4", "RETAIL6", "RSF"]);
    }

    #[test]
    fn a_spec_car_without_ngp_data_is_listed_for_physical() {
        let spec = |name: &str, no_ngp| Car {
            name: name.into(),
            slot: car_pack::SLOT,
            physics: Physics::Spec(format!("/v/{name}/car.json").into()),
            key: spec_key(name),
            no_ngp,
            ..Car::default()
        };
        let cars = [spec("Bare", true), spec("Filled", false)];
        let names = |cars: Vec<Car>| cars.into_iter().map(|c| c.name).collect::<Vec<_>>();
        let mut catalog = Catalog { all_cars: cars.to_vec(), ..Catalog::default() };
        catalog.offer(&[]);
        assert_eq!(names(catalog.cars.clone()), ["Bare", "Filled"]);
    }

    /// A car both RSF and the added cars have (by pack folder or by name) is listed once, the added one; the others
    /// are listed with their source. Needs `RBR_DATA` (its `Cars.ini`).
    #[test]
    fn an_added_car_rsf_has_is_listed_once() {
        let Some(install) = std::env::var_os("RBR_DATA").map(PathBuf::from) else {
            eprintln!("skipping: RBR_DATA not set");
            return;
        };
        let dir = crate::test_dir("catalog-added");
        let (rsf_root, added) = (dir.join("rsf"), dir.join("cars"));
        let cache = rsf_root.join("rsfdata").join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        for pack in ["Evo_IX_N4_ngp6", "F"] {
            let folder = rsf_root.join("rsfdata/cars").join(pack);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("common.lsp"), "x").unwrap();
        }
        let json = |rows: &[&str]| format!("[\n{}\n]\n", rows.join(",\n"));
        std::fs::write(cache.join("cargroups.json"), "[]").unwrap();
        std::fs::write(
            cache.join("carmodels.json"),
            json(&["{\"id\":1,\"name\":\"m\",\"path\":\"m\",\"filename\":\"m\",\"fallback\":5}"]),
        )
        .unwrap();
        std::fs::write(
            cache.join("cars.json"),
            json(&[
                "{\"id\":24,\"name\":\"Mitsubishi Lancer Evo IX N4\",\"path\":\"Evo_IX_N4_ngp6\",\"carmodel_id\":1}",
                "{\"id\":81,\"name\":\"Ford Fiesta Rally2\",\"path\":\"F\",\"carmodel_id\":1}",
            ]),
        )
        .unwrap();
        std::fs::write(cache.join("cars_data.json"), "[]").unwrap();
        let stored = |id, name: &str, pack: &str| crate::car_packs::StoredCar {
            id,
            name: name.into(),
            pack: pack.into(),
            group: None,
            drive_train: None,
            year: None,
            revision: String::new(),
            audio: None,
            model: crate::car_packs::StoredModel::Files { folder: "m".into(), file: "m".into(), name: "m".into() },
        };
        crate::car_packs::write_cars(
            &added,
            &[
                stored(1, "Evo IX N4 (gvrc)", "evo_ix_n4_NGP6"),
                stored(2, "Ford Fiesta Rally2", "Ford_Fiesta_Rally2_ngp7"),
                stored(3, "Alpine A110", "Alpine"),
            ],
        )
        .unwrap();
        let mut catalog = Catalog::default();
        catalog.set_community_cars(&install, &rsf_root.display().to_string(), &added);
        let listed: Vec<(String, bool)> = catalog.all_cars.iter().map(|c| (c.name.clone(), c.added)).collect();
        let want = [("Evo IX N4 (gvrc)", true), ("Ford Fiesta Rally2", true), ("Alpine A110", true)];
        assert_eq!(listed, want.map(|(n, a)| (n.to_owned(), a)));
        assert_eq!(car_label(&catalog.all_cars[2]), "Alpine A110 (no group, added)");
        // Keys are the packs', RSF's car and the added one alike; the old `rsf-<n>` keys go to them, RSF's numbers
        // first and an added car's count only where RSF has no such number.
        let keys: Vec<&str> = catalog.all_cars.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["pack-evoixn4", "pack-fordfiestarally2", "pack-alpine"]);
        let renamed = [
            ("rsf-24", "pack-evoixn4"),
            ("rsf-81", "pack-f"),
            ("rsf-1", "pack-evoixn4"),
            ("rsf-2", "pack-fordfiestarally2"),
            ("rsf-3", "pack-alpine"),
        ];
        assert_eq!(catalog.renamed, renamed.map(|(a, b)| (a.to_owned(), b.to_owned())));
        // Without RSF the added ones; the retail slot 5 stays offered (it is not RSF's last pick).
        catalog.set_community_cars(&install, " ", &added);
        assert_eq!(catalog.all_cars.len(), 3);
        let retail = Car { slot: 5, name: "RETAIL5".into(), ..Car::default() };
        catalog.all_cars.insert(0, retail);
        catalog.offer(&[5]);
        assert_eq!(catalog.cars.len(), 4);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Without `Cars/Cars.ini` the retail slots are none (not an error), and an added car without a model of
    /// its own is unavailable with the no-install reason while a car with its own model still lists.
    #[test]
    fn without_cars_ini_added_cars_keep_their_models() {
        let dir = crate::test_dir("catalog-no-install");
        let (install, added) = (dir.join("empty"), dir.join("cars"));
        std::fs::create_dir_all(&install).unwrap();
        // A minimal retail install with slot 5, for the with-install comparison.
        let with_retail = dir.join("retail");
        std::fs::create_dir_all(with_retail.join("Cars")).unwrap();
        std::fs::write(
            with_retail.join("Cars").join("Cars.ini"),
            "[Car05]\r\nFileName = \"Cars\\xsara\\xsara.sgc\"\r\nIniFile = \"Cars\\xsara\\xsara.ini\"\r\n\
             ShaderFile = \"Cars\\xsara\\xsara_shaders.ini\"\r\nShaderSettings = \"Cars\\xsara\\xsara_shader_settings\"\r\n\
             TexturePath = \"Cars\\xsara\\Textures\\\"\r\n",
        )
        .unwrap();
        // Two added packs: one with its own model folder, one standing in the retail slot.
        for pack in ["Own_Model_ngp6", "Standin_Car_ngp6"] {
            let folder = added.join("rsfdata").join("cars").join(pack);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("common.lsp"), "x").unwrap();
        }
        std::fs::create_dir_all(added.join("Cars").join("own")).unwrap();
        std::fs::write(added.join("Cars").join("own").join("own.sgc"), b"model").unwrap();
        crate::car_packs::write_cars(
            &added,
            &[
                crate::car_packs::StoredCar {
                    id: 1,
                    name: "Own Model".into(),
                    pack: "Own_Model_ngp6".into(),
                    group: None,
                    drive_train: None,
                    year: None,
                    revision: String::new(),
                    audio: None,
                    model: crate::car_packs::StoredModel::Files {
                        folder: "own".into(),
                        file: "own".into(),
                        name: "Own".into(),
                    },
                },
                crate::car_packs::StoredCar {
                    id: 2,
                    name: "Standin Car".into(),
                    pack: "Standin_Car_ngp6".into(),
                    group: None,
                    drive_train: None,
                    year: None,
                    revision: String::new(),
                    audio: None,
                    model: crate::car_packs::StoredModel::StandIn { slot: 5 },
                },
            ],
        )
        .unwrap();
        // No `Cars.ini`: the retail slots are none, not an error.
        let catalog = Catalog::scan(&install).unwrap();
        assert!(catalog.all_cars.is_empty());
        assert!(catalog.maps.is_empty());
        let mut catalog = Catalog::default();
        catalog.set_community_cars(&install, " ", &added);
        assert_eq!(catalog.all_cars.len(), 2);
        let own = catalog.all_cars.iter().find(|c| c.name == "Own Model").unwrap();
        assert!(own.unavailable().is_none(), "own model drives disc-less");
        let standin = catalog.all_cars.iter().find(|c| c.name == "Standin Car").unwrap();
        assert_eq!(standin.unavailable().as_deref(), Some(no_install_model_reason()));
        // With the install the stand-in drives on the retail model.
        let mut catalog = Catalog::default();
        catalog.set_community_cars(&with_retail, " ", &added);
        let standin = catalog.all_cars.iter().find(|c| c.name == "Standin Car").unwrap();
        assert!(standin.unavailable().is_none());
        assert!(standin.model.as_ref().is_ok_and(|m| m.fallback.is_some()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// RSF's and gvrc.de's packs of one car are one key; `ngp` stays inside a name.
    #[test]
    fn pack_keys_drop_rsf_s_ngp_end() {
        assert_eq!(pack_key("Audi_quattro_A2_GrpB_ngp6"), "pack-audiquattroa2grpb");
        assert_eq!(pack_key("Audi quattro A2 GrpB"), "pack-audiquattroa2grpb");
        assert_eq!(pack_key("Mitsubishi Lancer Evo X R4 (V1.2)"), "pack-mitsubishilancerevoxr4v12");
        assert_eq!(pack_key("Ngp_Car_ngp"), "pack-ngpcar");
        assert_eq!(pack_key("ngp6"), "pack-");
    }

    /// A BTB stage offers the rows of map 41 (every variant, good and bad) under its own number, one stage file (M)
    /// for all of them, and a saved ghost finds its row again.
    #[test]
    fn a_btb_map_plays_map_41s_rows_under_its_own_number() {
        let retail = Season {
            rows: vec![
                Row { map: 41, letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0 },
                Row { map: 41, letter: 3, cloud: 3, cloud_letter: 2, preset: 4, wetness: 2 },
                Row { map: 54, letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0 },
            ],
            nice: vec![0],
            bad: vec![1],
            sky: None,
        };
        let number = 1_234_567;
        let btb = crate::btb::Btb {
            folder: "/rsf/Tracks/Hokkara".into(),
            name: "Hokkara".into(),
            author: None,
            country: None,
            place: None,
            km: None,
            surface: "gravel",
            circuit: false,
            free_roam: false,
            problem: None,
            import: None,
            weather: Default::default(),
        };
        let stage = Stage { name: format!("/rsf/Tracks/Hokkara/track-{number}_M"), map: number, letter: 'M' };
        let map = Map { number, stages: vec![stage.clone()], origin: Origin::Btb(btb) };
        let catalog = Catalog { maps: vec![map], ..Catalog::default() };
        for (preset, row, wetness) in [(Preset::Good, 0, 0), (Preset::Bad, 1, 2)] {
            let (found, weather) = catalog.stage_weather(&retail, number, preset, weather::Draws::default()).unwrap();
            assert_eq!((found, weather.row, weather.wetness), (stage.clone(), Some(row), wetness));
        }
        let season = catalog.maps[0].season(&retail);
        let rows = environment_rows(&season, number);
        let sections: Vec<&str> = rows.iter().map(|(_, section, _)| section.as_str()).collect();
        assert_eq!(sections, ["41M_crisp_clear", "41O_E_heavyrain_heavycloud"]);
        let (_, weather) = catalog.stage_weather(&retail, number, Preset::Bad, weather::Draws::default()).unwrap();
        let words = weather.ghost_words(&season);
        assert_eq!(catalog.ghost_stage_weather(&retail, number, &words), Some((stage, weather)));
    }

    /// The Environment rows are the map's season rows with readable labels, deduped by words.
    #[test]
    fn environment_rows_label_and_dedupe() {
        let season = Season {
            rows: vec![
                Row { map: 54, letter: 3, cloud: 3, cloud_letter: 2, preset: 9, wetness: 2 },
                Row { map: 54, letter: 0, cloud: 1, cloud_letter: 0, preset: 2, wetness: 0 },
                // The same words as the first row (another wetness): shown once.
                Row { map: 54, letter: 3, cloud: 3, cloud_letter: 2, preset: 9, wetness: 0 },
                Row { map: 33, letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0 },
            ],
            nice: vec![1],
            bad: vec![0],
            sky: None,
        };
        assert_eq!(row_label(&season.rows[0]), "Heavy fog, heavy cloud, evening (O)");
        assert_eq!(row_label(&season.rows[1]), "No rain, part cloud, morning (M)");
        assert_eq!(row_label(&season.rows[3]), "Crisp, clear, morning (M)");
        let rows = environment_rows(&season, 54);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].0, rows[0].1.as_str()), (0, "54O_E_heavyfog_heavycloud"));
        assert_eq!((rows[1].0, rows[1].1.as_str()), (1, "54M_norain_partcloud"));
        assert_eq!(rows[0].2, "Heavy fog, heavy cloud, evening (O)");
        assert_eq!(row_by_section(&season, 54, &rows[0].1), Some(0));
        assert_eq!(row_by_section(&season, 54, "54O_E_heavyfog_heavycloud"), Some(0));
        // Another map's section is not this map's, and map 4 has no rows.
        assert_eq!(row_by_section(&season, 33, &rows[0].1), None);
        assert_eq!(row_by_section(&season, 54, "nope"), None);
        assert!(environment_rows(&season, 4).is_empty());
    }

    #[test]
    fn names_parse() {
        assert_eq!(car_folder("Cars\\Lancer_EVO_VII\\lancer_evo_vII.sgc"), Some("Lancer_EVO_VII"));
        assert_eq!(stage_parts("track-54_E"), Some((54, 'E')));
        assert_eq!(stage_parts("track-4_O"), Some((4, 'O')));
        assert_eq!(stage_parts("track-54_E_textures"), None);
        assert_eq!(stage_parts("Clouds"), None);
    }

    #[test]
    fn every_retail_map_starts_with_good_and_bad_or_has_a_reason() {
        let Some(install) = std::env::var_os("RBR_DATA").map(PathBuf::from) else {
            eprintln!("skipping: RBR_DATA not set");
            return;
        };
        let season = Season::load();
        let catalog = Catalog::scan(&install).unwrap();
        let startable = catalog.startable_maps(&season);
        let unavailable: Vec<(u32, String)> = catalog
            .maps
            .iter()
            .filter_map(|map| catalog.availability(&season, map).err().map(|why| (map.number, why)))
            .collect();
        println!("launcher: {}/{} retail maps startable", startable.len(), catalog.maps.len());
        for (map, reason) in &unavailable {
            println!("launcher: map {map}: {reason}");
        }
        assert_eq!(catalog.maps.len(), 58, "retail maps changed");
        assert_eq!(startable.len(), 58);
        assert_eq!(unavailable, []);
    }

    #[test]
    fn every_random_row_of_a_startable_map_has_its_stage_installed() {
        let Some(install) = std::env::var_os("RBR_DATA").map(PathBuf::from) else {
            eprintln!("skipping: RBR_DATA not set");
            return;
        };
        let season = Season::load();
        let catalog = Catalog::scan(&install).unwrap();
        let missing: Vec<String> = catalog
            .startable_maps(&season)
            .iter()
            .flat_map(|map| season.rows_of(map.number).map(move |row| (map.number, row)))
            .filter_map(|(map, row)| {
                let draws = weather::Draws { row: Some(row), wear: 1 };
                catalog.stage_weather(&season, map, Preset::Random, draws).err()
            })
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// A fresh RSF game folder `name` with one community stage in it, 777 "Test Stage" in two variants (`O` and `M`);
    /// its stage folder.
    fn rsf_folder_with_stage_777(name: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("rbr-catalog-{name}-{}", std::process::id()));
        let folder = root.join("Maps").join("777-Test Stage");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Tracks777.ini"), "[Map777]\r\nTrackName=\"Maps\\777-Test Stage\\track-777\"\r\n")
            .unwrap();
        std::fs::write(
            folder.join("TrackSettings777.ini"),
            "[777O_E_crisp_clear]\r\nFogEnd = 5\r\n[777M_E_crisp_clear]\r\nFogEnd = 5\r\n",
        )
        .unwrap();
        for letter in ['O', 'M'] {
            for ext in ["lbs", "col", "trk", "dls", "mat", "ini"] {
                std::fs::write(folder.join(format!("track-777_{letter}.{ext}")), b"plain").unwrap();
            }
        }
        (root, folder)
    }

    /// Setting the RSF folder again leaves the same stages; clearing it leaves the retail ones.
    #[test]
    fn set_community_stages_replaces_the_community_stages() {
        let (root, _) = rsf_folder_with_stage_777("replace");
        let mut catalog = Catalog::default();
        catalog.maps.push(Map { number: 54, stages: Vec::new(), origin: Origin::Retail });
        let numbers = |catalog: &Catalog| catalog.maps.iter().map(|m| m.number).collect::<Vec<_>>();
        let rsf = [("RSF".to_owned(), root.clone())];
        catalog.set_community_stages(&rsf);
        assert_eq!(numbers(&catalog), [54, 777]);
        catalog.set_community_stages(&rsf);
        assert_eq!(numbers(&catalog), [54, 777]);
        catalog.set_community_stages(&[]);
        assert_eq!(numbers(&catalog), [54]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A community stage with one broken variant offers the others' weathers, and is unavailable only when none work.
    #[test]
    fn a_broken_variant_hides_only_its_own_weathers() {
        let (root, folder) = rsf_folder_with_stage_777("broken");
        let mut catalog = Catalog::default();
        let base = Season { rows: Vec::new(), nice: Vec::new(), bad: Vec::new(), sky: None };
        let check = |catalog: &mut Catalog| {
            catalog.set_community_stages(&[("RSF".into(), root.clone())]);
            let map = catalog.map(777).unwrap().clone();
            let rows = environment_rows(&map.season(&base), 777);
            let picks: Vec<_> = [Preset::Good, Preset::Bad, Preset::Random]
                .map(|p| {
                    catalog
                        .stage_weather(&base, 777, p, weather::Draws { row: Some(0), wear: 1 })
                        .map(|(s, _)| s.letter)
                })
                .into();
            (catalog.availability(&base, &map), rows.len(), picks)
        };
        let (available, rows, picks) = check(&mut catalog);
        assert_eq!((available, rows), (Ok(()), 2));
        assert!(picks.iter().all(Result::is_ok));
        std::fs::write(folder.join("track-777_O.col"), [1u8, 0xa0, 0, 0, 9]).unwrap();
        let (available, rows, picks) = check(&mut catalog);
        assert_eq!((available, rows), (Ok(()), 1));
        assert!(picks.iter().all(|p| *p == Ok('M')));
        std::fs::write(folder.join("track-777_M.col"), [1u8, 0xa0, 0, 0, 9]).unwrap();
        assert!(check(&mut catalog).0.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
