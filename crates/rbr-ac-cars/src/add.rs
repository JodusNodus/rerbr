//! An Assetto Corsa car added to the launcher as a spec car of its own, in the player's spec cars folder
//! (`<player folder>/vehicles/<id>/`, `rbr_btb::player::VEHICLES`, as the launcher lists spec cars). [`add`]
//! writes a self-contained folder, staged in the hidden sibling `.<id>.new` and renamed
//! into place only when every step succeeded (nothing is written on an error or a cancel):
//! - `car.json`: the v2 core ([`crate::spec::from_car_dir`]) filled by `rbr_ngp_car::fill_ngp` from the installed
//!   NGP pack nearest it, its `ngp` namespace included (the faithful physics runs the car from it), its `name`
//!   the car's display name, its `year` and `group` its `ui_car.json`'s (the group only when named outright);
//! - `Cars/AC_<car folder>/`: the model ([`model::convert`]) on a template (the first of [`templates`]);
//! - `AudioFMOD/<bank>.bank` and `.strings.bank`: the car's own sound ([`add_bank`]) when it has a bank the
//!   player reads, else the bank of the nearest added car that has one ([`copy_nearest_bank`]): the template's
//!   when it has one.
//!
//! The template is still read from the added cars (`<player folder>/cars/cars.ini`, their models under
//! `cars/Cars/`); no pack, section or model is written there any more. Adding again replaces the folder.
//!
//! The AC module maps AC to the core only; the NGP filling is `rbr-ngp-car`'s (`notes/car-model.md`, "Modules").
use crate::car::{AcCar, Drive};
use crate::model;
use crate::source::{CarData, Prefer};
use rbr_formats::ini::{self, Section};
use rbr_formats::sgc;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The suffix of an old added AC car's pack folder and name (the pack format this replaced; its folders are
/// left alone and still listed and removed as pack cars, and never learnt from as peers).
pub const SUFFIX: &str = " (Assetto Corsa)";
/// The prefix of an added AC car's model folder.
const PREFIX: &str = "AC_";
/// The prefix of an added AC car's id (its folder in `vehicles/`).
const ID_PREFIX: &str = "ac-";

/// The launcher's added cars' folder, `<player folder>/cars` (where the templates are read from).
pub fn cars_folder() -> Option<PathBuf> {
    rbr_btb::player::player_folder().map(|p| p.join("cars"))
}

/// The player's spec cars' folder, `<player folder>/vehicles` ([`rbr_btb::player::vehicles`]).
pub fn vehicles_folder() -> Option<PathBuf> {
    rbr_btb::player::vehicles()
}

/// The characters a folder name refuses, as a space (what [`display_name`] does).
fn clean(name: &str) -> String {
    name.chars().map(|c| if "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect::<String>().trim().to_owned()
}

/// The id of the AC car folder `folder`: `ac-` and the folder's name lower case, refused characters as spaces
/// (as [`display_name`]). Its folder in `vehicles/`; re-adding the same AC car replaces that folder.
pub fn vehicle_id(folder: &str) -> String {
    format!("{ID_PREFIX}{}", clean(folder).to_lowercase())
}

/// Whether the spec car's folder `id` in `vehicles/` is an AC car's (its [`vehicle_id`]).
pub fn is_vehicle_id(id: &str) -> bool {
    id.starts_with(ID_PREFIX)
}

/// What [`add`] did.
pub struct Added {
    /// The display name in `car.json`'s `name`.
    pub name: String,
    /// The car's folder in `vehicles/`.
    pub id: String,
    pub template: String,
    pub notes: Vec<String>,
}

/// The car's display name: `ui/ui_car.json`'s `name`, else the folder's, without characters a folder name refuses.
pub fn display_name(car_dir: &Path) -> String {
    let folder = car_dir
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let name = ui_car(car_dir)
        .and_then(|v| v["name"].as_str().map(|s| s.trim().to_owned()))
        .filter(|n| !n.is_empty())
        .unwrap_or(folder);
    clean(&name)
}

/// The car's `ui/ui_car.json`, when it reads.
fn ui_car(car_dir: &Path) -> Option<serde_json::Value> {
    fs::read(car_dir.join("ui/ui_car.json")).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

/// The car's year: `ui_car.json`'s `year`, a number or a string of one.
fn year(ui: &serde_json::Value) -> Option<u32> {
    ui["year"].as_u64().map(|y| y as u32).or_else(|| ui["year"].as_str()?.trim().parse().ok())
}

/// The car's group, when its `ui_car.json` `class` or a tag names one outright (`grA`, `R2`, `Rally1`, `#WRC`);
/// none otherwise, rather than a guess (the tags name the drive, the country and the surface far more often).
fn group(ui: &serde_json::Value) -> Option<String> {
    let names =
        ui["class"].as_str().into_iter().chain(ui["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str()));
    names.into_iter().find_map(|name| {
        let key: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        let digit = |prefix: &str| key.strip_prefix(prefix).filter(|d| matches!(*d, "1" | "2" | "3" | "4" | "5"));
        if let Some(d) = digit("rally") {
            return Some(format!("Rally {d}"));
        }
        if let Some(d) = digit("r") {
            return Some(format!("Group R{d}"));
        }
        Some(
            match key.as_str() {
                "gra" | "groupa" => "Group A",
                "grb" | "groupb" => "Group B",
                "grn" | "groupn" => "Group N",
                "gr2" | "group2" => "Group 2",
                "gr4" | "group4" => "Group 4",
                "wrc" => "WRC",
                "s2000" | "super2000" => "Super 2000",
                "s1600" | "super1600" => "Super 1600",
                _ => return None,
            }
            .to_owned(),
        )
    })
}

/// The added cars (not ours from AC or DiRT) that can be a template, nearest first: the AC car's drive layout first,
/// then the wheelbase nearest `wheelbase`, then by pack name. Each one's `cars.ini` section and model `.sgc`.
pub fn templates<'a>(
    sections: &'a [Section],
    cars: &Path,
    drive: Drive,
    wheelbase: f64,
) -> Vec<(&'a Section, PathBuf)> {
    let want: &[&str] = match drive {
        Drive::Fwd => &["FWD"],
        Drive::Rwd => &["RWD"],
        Drive::Awd => &["4WD", "AWD"],
    };
    let mut found: Vec<(bool, f64, &Section, PathBuf)> = Vec::new();
    for s in sections {
        let Some((folder, file)) = s.get("model").and_then(|m| m.split_once('/')) else { continue };
        if folder.starts_with(PREFIX) || folder.starts_with("DiRT_") {
            continue;
        }
        let path = cars.join("Cars").join(folder).join(format!("{file}.sgc"));
        // The files the model writer reads, by their exact names (some downloads' differ in case).
        if !["", "_settings"]
            .iter()
            .all(|end| cars.join("Cars").join(folder).join(format!("{file}{end}.ini")).is_file())
        {
            continue;
        }
        let Some(base) = fs::read(&path).ok().and_then(|b| template_wheelbase(&b)) else { continue };
        let same = s.get("drive").is_some_and(|d| want.contains(&d));
        found.push((!same, (base - wheelbase).abs(), s, path));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then_with(|| a.2.name.cmp(&b.2.name)));
    found.into_iter().map(|(_, _, s, p)| (s, p)).collect()
}

/// The wheelbase of a model: the z distance of its front and rear left wheels, of the first class that has them apart.
fn template_wheelbase(bytes: &[u8]) -> Option<f64> {
    let model = sgc::parse(bytes).ok()?;
    let worlds = sgc::chained_worlds(&model);
    let z = |name: String| {
        model.iter().find_map(|e| match e {
            sgc::Element::Mesh(m) if m.node.name == name => worlds.get(&m.node.id).map(|w| w[2][3] as f64),
            _ => None,
        })
    };
    ["tarmac", "gravel", "snow"].iter().find_map(|c| {
        let d = (z(format!("e_wheel_{c}_lf"))? - z(format!("e_wheel_{c}_lb"))?).abs();
        (d > 1.0).then_some(d)
    })
}

/// The car's own FMOD bank, copied into `audio` as `AC_<folder>.bank` with its `GUIDs.txt` as the strings bank
/// beside it (`rbr_formats::fmod::strings` reads either): the `sfx/` bank named as the car, when the player reads
/// it ([`rbr_formats::fmod::Bank::playable`]). The bank's name, or why not.
fn add_bank(car_dir: &Path, folder: &str, audio: &Path) -> Result<String, String> {
    let sfx = car_dir.join("sfx");
    let bank = fs::read_dir(&sfx)
        .map_err(|_| "no sfx folder".to_owned())?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().to_lowercase() == format!("{}.bank", folder.to_lowercase()))
        })
        .ok_or("no sfx/<car>.bank")?;
    let guids = fs::read(sfx.join("GUIDs.txt")).map_err(|e| format!("GUIDs.txt: {e}"))?;
    let bytes = fs::read(&bank).map_err(|e| format!("{}: {e}", bank.display()))?;
    let parsed = rbr_formats::fmod::parse(bytes.clone(), &guids).map_err(|e| e.to_string())?;
    parsed.playable()?;
    let name = format!("{PREFIX}{folder}");
    fs::create_dir_all(audio).map_err(|e| format!("{}: {e}", audio.display()))?;
    let write = |end: &str, data: &[u8]| fs::write(audio.join(format!("{name}{end}")), data).map_err(|e| e.to_string());
    write(".strings.bank", &guids)?;
    write(".bank", &bytes)?;
    Ok(name)
}

/// The bank of the first of `nearest` (the [`templates`], nearest first) whose bank is installed (`bank` in its
/// `cars.ini` section, resolved under `cars` as the launcher resolves an added car's bank: `AudioFMOD/<bank>.bank`),
/// copied into `audio` with its `.strings.bank` when it has one, under its own file name. The sound is chosen apart
/// from the model's template, which may have none. The file name and the car's name, or why not.
fn copy_nearest_bank(nearest: &[(&Section, PathBuf)], cars: &Path, audio: &Path) -> Result<(String, String), String> {
    let (car, bank, file) = nearest
        .iter()
        .find_map(|(s, _)| {
            let bank = s.get("bank").filter(|b| !b.trim().is_empty())?;
            let file = rbr_formats::cars::resolve(cars, &format!("AudioFMOD\\{bank}.bank"))?;
            Some((s.name.clone(), bank, file))
        })
        .ok_or("no added car with an installed bank")?;
    fs::create_dir_all(audio).map_err(|e| format!("{}: {e}", audio.display()))?;
    let strings = rbr_formats::cars::resolve(cars, &format!("AudioFMOD\\{bank}.strings.bank"));
    for path in std::iter::once(&file).chain(&strings) {
        let name = path.file_name().ok_or_else(|| format!("{}: no file name", path.display()))?;
        fs::copy(path, audio.join(name)).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok((file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), car))
}

fn remove(path: &Path) -> Result<(), String> {
    match path.exists() {
        true => fs::remove_dir_all(path).map_err(|e| format!("{}: {e}", path.display())),
        false => Ok(()),
    }
}

/// Adds the AC car in `car_dir` as a spec car in `vehicles`: its template and the added cars are read from
/// `cars`, the NGP packs under `corpus_dirs` are the population of the physics. `skin` is a folder under the
/// car's `skins/` (the first by name without it).
pub fn add(
    car_dir: &Path,
    cars: &Path,
    vehicles: &Path,
    corpus_dirs: &[PathBuf],
    skin: Option<&str>,
) -> Result<Added, String> {
    add_stoppable(car_dir, cars, vehicles, corpus_dirs, skin, None)
}

/// [`add`] that stops, writing nothing, with the error `cancelled` once `cancel` is set (checked between the steps and
/// the textures of the model).
pub fn add_stoppable(
    car_dir: &Path,
    cars: &Path,
    vehicles: &Path,
    corpus_dirs: &[PathBuf],
    skin: Option<&str>,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<Added, String> {
    let folder = car_dir
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .ok_or("the car folder has no name")?;
    let car = AcCar::read(&folder, &CarData::open(car_dir, Prefer::Archive)?)?;
    let id = vehicle_id(&folder);
    let model_name = format!("{PREFIX}{folder}");

    let (mut peers, _) = rbr_ngp_car::fill::load_peers(corpus_dirs);
    peers.retain(|p| !p.name.ends_with(SUFFIX) && !p.name.ends_with(" (DiRT Rally)"));
    let list_path = cars.join("cars.ini");
    let list = fs::read_to_string(&list_path).unwrap_or_default();
    let sections = ini::parse(&list).map_err(|e| format!("{}: line {}: {}", list_path.display(), e.line, e.message))?;
    let nearest = templates(&sections, cars, car.drive, car.wheelbase);
    let (source, template) = nearest.first().cloned().ok_or_else(|| {
        format!(
            "no added car with a model to use as the template in {}: add some (Settings, \"Download cars…\")",
            cars.display()
        )
    })?;

    // The physics first, into the staging folder: it refuses a car without peers before anything else is touched.
    let target = vehicles.join(&id);
    let staged = vehicles.join(format!(".{id}.new"));
    remove(&staged)?;
    fs::create_dir_all(&staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    let fail = |e: String| {
        drop(remove(&staged));
        e
    };
    let made = crate::spec::from_car_dir(car_dir, Prefer::Archive).map_err(fail)?;
    let mut core = made.car;
    core.name = display_name(car_dir);
    let ui = ui_car(car_dir).unwrap_or_default();
    (core.group, core.year) = (group(&ui), year(&ui));
    let report = rbr_ngp_car::fill::fill_ngp(&mut core, &peers).map_err(fail)?;
    core.write(&staged.join("car.json")).map_err(fail)?;
    let mut notes = made.notes;
    notes.extend(report.notes);

    let options = model::Options {
        car: car_dir.to_owned(),
        template,
        skin: skin.map(str::to_owned),
        name: Some(model_name.clone()),
        cancel: cancel.clone(),
    };
    if cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(fail("cancelled".into()));
    }
    // The converter writes `<out>/Cars/<name>/`: the staging folder is the out, as the added cars folder was.
    match model::convert(&car, &options, &staged) {
        Ok(r) => notes.extend(r.notes),
        Err(e) => return Err(fail(e)),
    }
    let audio = staged.join("AudioFMOD");
    match add_bank(car_dir, &folder, &audio) {
        Ok(name) => notes.push(format!("sound: the car's own, AudioFMOD/{name}.bank")),
        Err(e) => match copy_nearest_bank(&nearest, cars, &audio) {
            Ok((name, from)) => notes.push(format!("sound: {from}'s ({e}): AudioFMOD/{name}")),
            Err(why) => notes.push(format!("sound: none ({e}; {why})")),
        },
    }
    if cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(fail("cancelled".into()));
    }
    remove(&target)?;
    fs::rename(&staged, &target).map_err(|e| format!("{}: {e}", target.display()))?;
    Ok(Added { name: core.name, id, template: source.name.clone(), notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_the_folder_lowercased_under_ac() {
        assert_eq!(vehicle_id("R2_ford_fiesta_2020"), "ac-r2_ford_fiesta_2020");
        assert_eq!(vehicle_id("My Car: X"), "ac-my car  x");
        assert!(is_vehicle_id("ac-r2_ford_fiesta_2020"));
        assert!(!is_vehicle_id("delta"));
    }

    /// The sound comes from the nearest car whose bank is installed: past a template with no bank and one whose
    /// bank is missing, with the strings bank beside it.
    #[test]
    fn the_year_and_group_are_the_cars_own() {
        let ui = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        let e30 = ui(r##"{"year": 1987, "class": "race", "tags": ["#rally", "rwd", "grA"]}"##);
        assert_eq!((group(&e30), year(&e30)), (Some("Group A".into()), Some(1987)));
        let r2 = ui(r##"{"year": "2020", "class": "R2", "tags": ["fwd", "rally"]}"##);
        assert_eq!((group(&r2), year(&r2)), (Some("Group R2".into()), Some(2020)));
        assert_eq!(group(&ui(r##"{"tags": ["#Rally1", "awd"]}"##)), Some("Rally 1".into()));
        // Tags that name no group (the drive, the surface, a bare "rally", "race") give none.
        let celica = ui(r##"{"class": "race", "tags": ["#rally", "awd", "turbo", "gravel", "rwd", "r34"]}"##);
        assert_eq!((group(&celica), year(&celica)), (None, None));
    }

    #[test]
    fn the_bank_is_the_nearest_installed_one() {
        let dir = std::env::temp_dir().join(format!("rbr-ac-cars-bank-{}", std::process::id()));
        let (cars, audio) = (dir.join("cars"), dir.join("out"));
        fs::create_dir_all(cars.join("AudioFMOD")).unwrap();
        fs::write(cars.join("AudioFMOD/R2.bank"), b"bank").unwrap();
        fs::write(cars.join("AudioFMOD/R2.strings.bank"), b"strings").unwrap();
        let list = "[Fabia]\nmodel = f/f\n[Gone]\nbank = Gone\n[Fiesta R2]\nbank = R2\n";
        let sections = ini::parse(list).unwrap();
        let nearest: Vec<_> = sections.iter().map(|s| (s, PathBuf::new())).collect();
        assert_eq!(copy_nearest_bank(&nearest, &cars, &audio), Ok(("R2.bank".into(), "Fiesta R2".into())));
        assert_eq!(fs::read(audio.join("R2.strings.bank")).unwrap(), b"strings");
        assert!(copy_nearest_bank(&nearest[..2], &cars, &audio).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
