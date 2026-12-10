//! An Assetto Corsa car added to the launcher as a car of its own, in the player's added cars folder
//! (`<player folder>/cars`, as `rbr-launcher`'s `car_packs` and DiRT's `add-car` lay it out). [`add`] writes:
//! - `rsfdata/cars/<name> (Assetto Corsa)/`: the physics pack (the core filled from the installed NGP pack nearest it);
//! - `Cars/AC_<car folder>/`: the model ([`model::convert`]) on a template ([`pick_template`]);
//! - the car's `cars.ini` section: the template car's (group, drive, year, revision, bank) with the AC car's name, a new
//!   id (kept on a re-add), the model and `model_name`. Adding again replaces the car; the launcher's removal drops the
//!   section and the pack folder (the model folder stays, as DiRT's does);
//! - `AudioFMOD/AC_<car folder>.bank` and `.strings.bank`: the car's own sound ([`add_bank`]) when it has a bank the
//!   player reads, which the section's `bank` names in place of the template's (the launcher's removal drops both).
use crate::car::{AcCar, Drive};
use crate::model;
use crate::source::{CarData, Prefer};
use rbr_formats::ini::{self, Section};
use rbr_formats::sgc;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The suffix of an added AC car's pack folder and name.
const SUFFIX: &str = " (Assetto Corsa)";
/// The prefix of an added AC car's model folder.
const PREFIX: &str = "AC_";

/// The launcher's added cars' folder, `<player folder>/cars`.
pub fn cars_folder() -> Option<PathBuf> {
    rbr_btb::player::player_folder().map(|p| p.join("cars"))
}

/// What [`add`] did.
pub struct Added {
    pub name: String,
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
    let name = fs::read(car_dir.join("ui/ui_car.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["name"].as_str().map(|s| s.trim().to_owned()))
        .filter(|n| !n.is_empty())
        .unwrap_or(folder);
    name.chars().map(|c| if "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect::<String>().trim().to_owned()
}

/// The template: the added car (not one of ours from AC or DiRT) with the AC car's drive layout and the wheelbase nearest
/// `wheelbase`, the first by pack name on a tie; the nearest of any drive layout when none has it. Its `cars.ini`
/// section and model `.sgc`.
pub fn pick_template<'a>(
    sections: &'a [Section],
    cars: &Path,
    drive: Drive,
    wheelbase: f64,
) -> Result<(&'a Section, PathBuf), String> {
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
    found.into_iter().next().map(|(_, _, s, p)| (s, p)).ok_or_else(|| {
        format!(
            "no added car with a model to use as the template in {}: add some (Settings, \"Download cars…\")",
            cars.display()
        )
    })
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

/// A `cars.ini` section's id, 0 without one.
fn id_of(section: &Section) -> u32 {
    section.get("id").and_then(|id| id.parse().ok()).unwrap_or(0)
}

/// The car's own FMOD bank, copied into `cars`' `AudioFMOD/` as `AC_<folder>.bank` with its `GUIDs.txt` as the strings
/// bank beside it (`rbr_formats::fmod::strings` reads either): the `sfx/` bank named as the car, when the player reads
/// it ([`rbr_formats::fmod::Bank::playable`]). Its name for the section's `bank`, or why not.
fn add_bank(car_dir: &Path, folder: &str, cars: &Path) -> Result<String, String> {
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
    let (dir, name) = (cars.join("AudioFMOD"), format!("{PREFIX}{folder}"));
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let write = |end: &str, data: &[u8]| fs::write(dir.join(format!("{name}{end}")), data).map_err(|e| e.to_string());
    write(".strings.bank", &guids)?;
    write(".bank", &bytes)?;
    Ok(name)
}

/// The added car's section: `template`'s under `pack`, with its own name, id and model, and `bank` (its own sound) in
/// place of the template's.
fn section(template: &Section, pack: &str, id: u32, model: &str, bank: Option<&str>) -> String {
    let mut own = vec!["name", "id", "model", "model_name", "standin"];
    own.extend(bank.map(|_| "bank"));
    let kept = template.entries.iter().filter(|(key, _)| !own.contains(&key.as_str()));
    let rows = [("name", pack.to_owned()), ("id", id.to_string())]
        .into_iter()
        .chain(kept.map(|(key, value)| (key.as_str(), value.clone())))
        .chain(bank.map(|b| ("bank", b.to_owned())))
        .chain([("model", model.to_owned()), ("model_name", pack.to_owned())]);
    rows.fold(format!("[{pack}]\n"), |text, (key, value)| text + &format!("{key} = {value}\n"))
}

fn remove(path: &Path) -> Result<(), String> {
    match path.exists() {
        true => fs::remove_dir_all(path).map_err(|e| format!("{}: {e}", path.display())),
        false => Ok(()),
    }
}

/// Adds the AC car in `car_dir` to the added cars in `cars`; the NGP packs under `corpus_dirs` are the population of
/// the physics. `skin` is a folder under the car's `skins/` (the first by name without it).
pub fn add(car_dir: &Path, cars: &Path, corpus_dirs: &[PathBuf], skin: Option<&str>) -> Result<Added, String> {
    add_stoppable(car_dir, cars, corpus_dirs, skin, None)
}

/// [`add`] that stops, writing nothing, with the error `cancelled` once `cancel` is set (checked between the steps and
/// the textures of the model).
pub fn add_stoppable(
    car_dir: &Path,
    cars: &Path,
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
    let pack = format!("{}{SUFFIX}", display_name(car_dir));
    let model_name = format!("{PREFIX}{folder}");

    let (mut peers, _) = rbr_ngp_car::fill::load_peers(corpus_dirs);
    peers.retain(|p| !p.name.ends_with(SUFFIX) && !p.name.ends_with(" (DiRT Rally)"));
    let list_path = cars.join("cars.ini");
    let list = fs::read_to_string(&list_path).unwrap_or_default();
    let sections = ini::parse(&list).map_err(|e| format!("{}: line {}: {}", list_path.display(), e.line, e.message))?;
    let (source, template) = pick_template(&sections, cars, car.drive, car.wheelbase)?;

    // The physics first, into a staging folder: it refuses a car without peers before anything else is touched.
    let packs = cars.join("rsfdata").join("cars");
    let (physics, staged) = (packs.join(&pack), packs.join(format!(".{pack}.new")));
    remove(&staged)?;
    let made = crate::spec::from_car_dir(car_dir, Prefer::Archive).inspect_err(|_| drop(remove(&staged)))?;
    let mut core = made.car;
    let report = rbr_ngp_car::fill::fill_ngp(&mut core, &peers).inspect_err(|_| drop(remove(&staged)))?;
    let files = rbr_ngp_car::export(&core).inspect_err(|_| drop(remove(&staged)))?;
    rbr_ngp_car::write_dir(&files, &staged).inspect_err(|_| drop(remove(&staged)))?;
    let mut notes = made.notes;
    notes.extend(report.notes);

    let ours = cars.join("Cars").join(&model_name);
    let options = model::Options {
        car: car_dir.to_owned(),
        template,
        skin: skin.map(str::to_owned),
        name: Some(model_name.clone()),
        cancel: cancel.clone(),
    };
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        remove(&staged)?;
        return Err("cancelled".into());
    }
    remove(&ours)?;
    match model::convert(&car, &options, cars) {
        Ok(r) => notes.extend(r.notes),
        Err(e) => {
            remove(&staged)?;
            remove(&ours)?;
            return Err(e);
        }
    }
    let bank = match add_bank(car_dir, &folder, cars) {
        Ok(name) => {
            notes.push(format!("sound: the car's own, AudioFMOD/{name}.bank"));
            Some(name)
        }
        Err(e) => {
            notes.push(format!("sound: the template's ({e})"));
            None
        }
    };
    remove(&physics)?;
    fs::rename(&staged, &physics).map_err(|e| format!("{}: {e}", physics.display()))?;

    let id = match sections.iter().find(|s| s.name == pack) {
        Some(known) => id_of(known),
        None => sections.iter().map(id_of).max().unwrap_or(0) + 1,
    };
    let text = ini::replace_section(
        &list,
        &pack,
        &section(source, &pack, id, &format!("{model_name}/{model_name}"), bank.as_deref()),
    );
    let temp = cars.join(".cars.ini.new");
    fs::write(&temp, text)
        .and_then(|()| fs::rename(&temp, &list_path))
        .map_err(|e| format!("{}: {e}", list_path.display()))?;
    Ok(Added { name: pack, template: source.name.clone(), notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_is_the_templates_with_its_own_name_id_and_model() {
        let list = "[Fiesta R2]\nname = Fiesta R2\nid = 7\ngroup = Group R2\ndrive = FWD\nbank = R2\nmodel = R2/R2\nmodel_name = Fiesta R2\n";
        let source = &ini::parse(list).unwrap()[0];
        assert_eq!(
            section(source, "R2 (Assetto Corsa)", 9, "AC_r2/AC_r2", None),
            "[R2 (Assetto Corsa)]\nname = R2 (Assetto Corsa)\nid = 9\ngroup = Group R2\ndrive = FWD\nbank = R2\n\
             model = AC_r2/AC_r2\nmodel_name = R2 (Assetto Corsa)\n"
        );
    }
}
