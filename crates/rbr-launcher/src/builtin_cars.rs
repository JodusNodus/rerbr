//! The built-in cars: each folder `data/cars/<id>/` with a `Cars/` subfolder in the repository (its `car.json` and
//! everything under `Cars/` and `Engine/`, nothing else) is embedded in the launcher binary (`rerbr-builtin-cars`
//! deflates them under `<id>/` and writes each car's version, a hash of its embedded files) and installed into the
//! player's `vehicles/<id>/` as a spec car on the form's load ([`sync`]).
//!
//! The folder is the game's, a copy of what this binary embeds: it carries the version it was written from
//! ([`STAMP`]), and a load installs the car again whenever that is not this binary's (a new build of the game with
//! another model or core, a removed or edited-away folder). The embedded `car.json` is our core alone, so a car
//! without an `ngp` namespace is filled from the player's NGP packs ([`fill_missing`]) when they have some.

use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use rbr_ngp_car::fill::{self, Peer};
use rerbr_builtin_cars::archive as embedded_archive;

use crate::catalog::VEHICLES;
use crate::official;

/// The reference pack a built-in car's `ngp` namespace is filled from when the player has it, by car id: the pack
/// the car's own physics was tuned on (`scripts/build-golf-car.sh` forces the same). Without it, the nearest pack.
const REFERENCE_PACKS: &[(&str, &str)] = &[("vw-golf-ii-gti-16v-gra", "VW Golf II GTI 16V GrpA")];

/// The built-in cars with their versions, as `(id, version)`.
pub fn embedded() -> Vec<(String, String)> {
    versions(rerbr_builtin_cars::VERSIONS)
}

fn versions(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|l| l.split_once(' ')).map(|(id, v)| (id.to_owned(), v.to_owned())).collect()
}

/// Whether the folder `name` in `vehicles/` is a built-in car's.
pub fn is_builtin(name: &str) -> bool {
    embedded().iter().any(|(id, _)| id == name)
}

/// The file in an installed car's folder holding the version it was written from.
const STAMP: &str = "builtin-version";

/// Installs the car `id` of `archive` into `<home>/vehicles/<id>/` with `version` as its [`STAMP`], replacing a
/// folder there: staged in the hidden sibling `.<id>.new` and renamed in only when every file is written, so a
/// failure leaves the old folder.
pub fn install(home: &Path, archive: &[u8], id: &str, version: &str) -> Result<(), String> {
    let vehicles = home.join(VEHICLES);
    let (target, staged) = (vehicles.join(id), vehicles.join(format!(".{id}.new")));
    remove(&staged)?;
    std::fs::create_dir_all(&staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    let done = extract(archive, id, &staged).and_then(|()| {
        std::fs::write(staged.join(STAMP), version).map_err(|e| format!("{}: {e}", staged.display()))?;
        remove(&target)?;
        std::fs::rename(&staged, &target).map_err(|e| format!("{}: {e}", target.display()))
    });
    if done.is_err() {
        drop(remove(&staged));
    }
    done
}

fn remove(path: &Path) -> Result<(), String> {
    let done = match path.is_dir() {
        true => std::fs::remove_dir_all(path),
        false if path.exists() => std::fs::remove_file(path),
        false => return Ok(()),
    };
    done.map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes the files of `archive` under `<id>/` into `to`.
fn extract(archive: &[u8], id: &str, to: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|e| format!("the built-in cars: {e}"))?;
    let mut found = false;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("the built-in cars: {e}"))?;
        let Some(rel) = entry.enclosed_name().and_then(|n| n.strip_prefix(id).ok().map(Path::to_path_buf)) else {
            continue;
        };
        if entry.is_dir() || rel.as_os_str().is_empty() {
            continue;
        }
        found = true;
        let path = to.join(&rel);
        let parent = path.parent().unwrap_or(to);
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut bytes).map_err(|e| format!("{}: {e}", rel.display()))?;
        let mut file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        file.write_all(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    found.then_some(()).ok_or_else(|| format!("{id} is not in the built-in cars"))
}

/// Installs each of `cars` (`(id, version)`, of `archive`) whose folder is not of that version; the installs'
/// errors (the folder is left as it was, so the next load tries again).
pub fn sync(home: &Path, archive: &[u8], cars: &[(String, String)]) -> Vec<String> {
    let stale = |(id, version): &&(String, String)| {
        std::fs::read_to_string(home.join(VEHICLES).join(id).join(STAMP)).ok().as_deref() != Some(version.as_str())
    };
    let failed =
        |(id, version): &(String, String)| install(home, archive, id, version).err().map(|e| format!("{id}: {e}"));
    cars.iter().filter(stale).filter_map(failed).collect()
}

/// The built-in cars brought to this binary's versions ([`sync`] with the embedded archive), then their `ngp`
/// namespaces filled where missing from the NGP packs in `corpus` ([`fill_missing`]), and the installed packs' cars'
/// too. A built-in car whose pack is installed ([`official`]) is left alone: the pack's is listed. The errors.
pub fn update(home: &Path, corpus: &[PathBuf]) -> Vec<String> {
    let packs = official::Kind::Car.dir(home);
    let mut cars = embedded();
    cars.retain(|(id, _)| !packs.join(id).is_dir());
    let mut errors = sync(home, embedded_archive(), &cars);
    let ids: Vec<String> = cars.into_iter().map(|(id, _)| id).collect();
    errors.extend(fill_missing(&home.join(VEHICLES), &ids, corpus));
    let folders = std::fs::read_dir(&packs).into_iter().flatten().filter_map(Result::ok);
    let ids: Vec<String> = folders.map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    errors.extend(fill_missing(&packs, &ids, corpus));
    errors
}

/// Whether the installed car `id` has a `car.json` without an `ngp` namespace (one that does not read does not).
fn lacks_ngp(vehicles: &Path, id: &str) -> bool {
    rbr_ngp_car::read_car(&vehicles.join(id).join("car.json"))
        .is_ok_and(|c| !c.namespaces.contains_key(rbr_ngp_car::NAMESPACE))
}

/// Fills the `ngp` namespace of each car of `ids` in the folder `vehicles` that lacks one, from the NGP packs in
/// `corpus` (the peers are loaded only when a car needs it; none, nothing changes). The errors, one per car.
pub fn fill_missing(vehicles: &Path, ids: &[String], corpus: &[PathBuf]) -> Vec<String> {
    let needing: Vec<&String> = ids.iter().filter(|id| lacks_ngp(vehicles, id)).collect();
    if needing.is_empty() {
        return Vec::new();
    }
    let (mut peers, _) = fill::load_peers(corpus);
    // Packs converted from other games are no NGP car's data.
    peers.retain(|p| !p.name.ends_with(" (Assetto Corsa)") && !p.name.ends_with(" (DiRT Rally)"));
    if peers.is_empty() {
        return Vec::new();
    }
    needing.iter().filter_map(|id| fill_installed(vehicles, id, &peers).err().map(|e| format!("{id}: {e}"))).collect()
}

/// Fills the installed car `id`'s `car.json` from `peers`: its reference pack when they hold it, else the nearest,
/// the car's own core kept exactly (`rbr_ngp_car::fill_keeping_core`). A file that has an `ngp` namespace stays.
pub fn fill_installed(vehicles: &Path, id: &str, peers: &[Peer]) -> Result<(), String> {
    let path = vehicles.join(id).join("car.json");
    let car = rbr_ngp_car::read_car(&path)?;
    if car.namespaces.contains_key(rbr_ngp_car::NAMESPACE) {
        return Ok(());
    }
    let reference = REFERENCE_PACKS.iter().find(|(car_id, _)| *car_id == id).map(|(_, pack)| *pack);
    let chosen = reference.and_then(|name| peers.iter().position(|p| p.name == name));
    let (kept, _) = match chosen {
        Some(at) => rbr_ngp_car::fill_keeping_core(&car, std::slice::from_ref(&peers[at])),
        None => rbr_ngp_car::fill_keeping_core(&car, peers),
    }?;
    let staged = path.with_file_name("car.json.new");
    kept.write(&staged)?;
    std::fs::rename(&staged, &path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;

    /// An archive of `files` (path, bytes) as `build.rs` makes them: deflated.
    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, text) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    /// A car whose `car.json` is the committed Golf's with `name` (so it lists, its `ngp` namespace aside).
    fn golf_json() -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json"),
        )
        .unwrap()
    }

    /// [`golf_json`] with an empty `ngp` namespace: a spec car the catalog lists as available.
    fn golf_with_ngp() -> String {
        let mut car = rbr_car_spec::car::Car::from_json(&golf_json()).unwrap();
        car.namespaces.insert("ngp".into(), Default::default());
        car.to_json()
    }

    fn cars(ids: &[(&str, &str)]) -> Vec<(String, String)> {
        ids.iter().map(|(i, v)| ((*i).to_owned(), (*v).to_owned())).collect()
    }

    /// The embedded archive builds and holds only the built-in cars: none until `data/cars/<id>/Cars` exists.
    #[test]
    fn the_embedded_archive_matches_its_versions() {
        let zip = zip::ZipArchive::new(Cursor::new(embedded_archive())).unwrap();
        let ids = embedded();
        for name in zip.file_names().flatten() {
            assert!(ids.iter().any(|(id, _)| name.starts_with(&format!("{id}/"))), "{name}");
        }
        assert!(ids.iter().all(|(_, v)| v.len() == 16), "{ids:?}");
        assert_eq!(versions("a 1\nb 2\n"), cars(&[("a", "1"), ("b", "2")]));
    }

    /// Every embedded car installs as a spec car folder: a core `car.json` (no `ngp` namespace: the fill gives it) and
    /// exactly one model, `Cars/<name>/<name>.sgc`.
    #[test]
    fn every_embedded_car_installs_with_its_one_model() {
        let home = crate::test_dir("builtin-cars-embedded");
        for (id, version) in embedded() {
            install(&home, embedded_archive(), &id, &version).unwrap();
            let folder = home.join(VEHICLES).join(&id);
            let car = rbr_ngp_car::read_car(&folder.join("car.json")).unwrap();
            assert!(car.namespaces.is_empty(), "{id}: {:?}", car.namespaces.keys());
            let models: Vec<PathBuf> =
                std::fs::read_dir(folder.join("Cars")).unwrap().map(|e| e.unwrap().path()).collect();
            let [model] = &models[..] else { panic!("{id}: {models:?}") };
            assert!(model.join(model.file_name().unwrap()).with_extension("sgc").is_file(), "{id}: {model:?}");
        }
        drop(std::fs::remove_dir_all(&home));
    }

    /// Every built-in car follows `docs/cars.md` (the rules it marks "checked"), read from its source folder.
    #[test]
    fn the_built_in_cars_follow_the_car_definition() {
        use rbr_formats::sgc::Element;
        let names = |dir: &Path| -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        fn size(dir: &Path) -> u64 {
            let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
            entries.map(|p| if p.is_dir() { size(&p) } else { p.metadata().unwrap().len() }).sum()
        }
        for (id, _) in embedded() {
            let car = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars").join(&id);
            // One name: the id (lowercase letters, digits, hyphens) names the one model's folder and its files.
            let word = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
            assert!(id.split('-').all(word), "{id}");
            assert_eq!(names(&car.join("Cars")), std::slice::from_ref(&id), "{id}: one model, named as the car");
            let model = car.join("Cars").join(&id);
            let file = |suffix: &str| model.join(format!("{id}{suffix}"));
            for suffix in [".sgc", ".ini", "_shaders.ini", "_settings.ini", "_shader_settings_clear.ini"] {
                assert!(file(suffix).is_file(), "{id}: no {id}{suffix}");
            }
            // car.json: the core alone, with what the car browser lists.
            let spec = rbr_ngp_car::read_car(&car.join("car.json")).unwrap();
            assert!(spec.namespaces.is_empty(), "{id}: {:?}", spec.namespaces.keys());
            assert!(!spec.name.trim().is_empty() && spec.group.is_some() && spec.year.is_some(), "{id}");
            assert!(spec.driveline.layout.is_some(), "{id}: no drive layout");
            assert!(crate::catalog::spec_gearbox(&spec.driveline).is_some(), "{id}: no gearbox kind and engagement");
            // Its engine's sound, its own or the default bank's.
            let engine = car.join("Engine");
            if engine.exists() {
                rbr_sound::fmod::FmodCar::load(&engine).unwrap_or_else(|e| panic!("{id}: {e}"));
            }
            // Provenance and licence.
            assert!(car.join("sources.md").is_file(), "{id}: no sources.md");
            let about = std::fs::read_to_string(car.join("MODEL.md")).unwrap();
            assert!(about.lines().any(|l| l.starts_with("Licence:")), "{id}: MODEL.md states no licence");
            // Textures: the shader file's are the model's own and there; each a DDS with mips, sides a power of two
            // and at most 4096.
            let shaders = std::fs::read_to_string(file("_shaders.ini")).unwrap();
            let prefix = format!("cars\\{id}\\textures\\");
            let paths: Vec<&str> = shaders
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(_, v)| v.trim())
                .filter(|v| v.contains('\\'))
                .collect();
            assert!(!paths.is_empty(), "{id}: the shader file names no texture");
            for path in paths {
                let name = path.strip_prefix(&prefix).unwrap_or_else(|| panic!("{id}: {path} is not under {prefix}"));
                assert!(model.join("textures").join(name).is_file(), "{id}: {path} is not there");
            }
            let check = |dir: &Path, name: &str| {
                let bytes = std::fs::read(dir.join(name)).unwrap();
                let header = rbr_formats::dds::header(&bytes).unwrap_or_else(|e| panic!("{id}: {name}: {e}"));
                let (w, h) = (header.width, header.height);
                assert!(w.is_power_of_two() && h.is_power_of_two() && w.max(h) <= 4096, "{id}: {name} is {w}x{h}");
                assert!(header.mip_count > 1 || w.max(h) == 1, "{id}: {name} has no mips");
            };
            let own = names(&model.join("textures"));
            own.iter().for_each(|name| check(&model.join("textures"), name));
            // A livery holds textures only, each replacing one of the model's by name.
            let skins = model.join("skins");
            for livery in if skins.is_dir() { names(&skins) } else { Vec::new() } {
                let dir = skins.join(&livery);
                assert_eq!(names(&dir), ["textures"], "{id}: livery {livery}");
                let textures = names(&dir.join("textures"));
                assert!(!textures.is_empty(), "{id}: livery {livery} is empty");
                for name in &textures {
                    assert!(own.contains(name), "{id}: livery {livery}'s {name} replaces nothing");
                    check(&dir.join("textures"), name);
                }
            }
            assert!(size(&car) <= 300 << 20, "{id}: {} MB, over the 300 MB budget", size(&car) >> 20);
            // The model: wheels, cameras, the collision bodies within the physics' grid, the nodes of the parts.
            let elements = rbr_formats::sgc::parse(&std::fs::read(file(".sgc")).unwrap()).unwrap();
            let (mut drawn, mut nodes, mut bodies) = (Vec::new(), Vec::new(), Vec::new());
            for element in &elements {
                match element {
                    Element::Mesh(mesh) => drawn.push(mesh.node.name.as_str()),
                    Element::Node(node) => nodes.push(node.name.as_str()),
                    Element::Collision(body) => bodies.push(body),
                    _ => {}
                }
            }
            for wheel in ["lf", "rf", "lb", "rb"] {
                assert!(drawn.contains(&format!("e_wheel_tarmac_{wheel}").as_str()), "{id}: no tarmac wheel {wheel}");
            }
            for part in ["body", "door_l", "door_r", "bonnet", "exhaust", "bumper_f", "bumper_b", "wing"] {
                let name = format!("c_e_{part}");
                let body = bodies.iter().find(|b| b.node.name == name).unwrap_or_else(|| panic!("{id}: no {name}"));
                let (vertices, faces) = (body.vertices.len(), body.faces.len());
                assert!(vertices <= 30 && faces <= 56, "{id}: {name} has {vertices} vertices and {faces} faces");
                let node = format!("e_{part}");
                assert!(part == "body" || nodes.contains(&node.as_str()), "{id}: no node {node}");
            }
            assert!(nodes.contains(&"parent"), "{id}: no root node `parent`");
            let ini = rbr_formats::ini::parse(&std::fs::read_to_string(file(".ini")).unwrap()).unwrap();
            for camera in ["Cam_internal", "Cam_bonnet"] {
                let section = ini.iter().find(|s| s.name == camera).unwrap_or_else(|| panic!("{id}: no [{camera}]"));
                assert!(section.get("Pos").is_some() && section.get("Target").is_some(), "{id}: [{camera}]");
            }
        }
    }

    /// The launcher offers an installed built-in car's liveries (`Cars/<id>/skins/<livery>/`) once the car can start.
    #[test]
    fn an_installed_cars_liveries_are_offered() {
        let home = crate::test_dir("builtin-cars-liveries");
        for (id, version) in embedded() {
            install(&home, embedded_archive(), &id, &version).unwrap();
            let folder = home.join(VEHICLES).join(&id);
            let mut spec = rbr_ngp_car::read_car(&folder.join("car.json")).unwrap();
            spec.namespaces.insert("ngp".into(), Default::default());
            spec.write(&folder.join("car.json")).unwrap();
            let mut catalog = Catalog::default();
            catalog.add_vehicles(&home.join(VEHICLES), Path::new("/nonexistent"));
            let car = catalog.all_cars.iter().find(|c| c.key == crate::catalog::spec_key(&id)).unwrap();
            let mut shipped: Vec<String> = std::fs::read_dir(folder.join("Cars").join(&id).join("skins"))
                .map(|dir| dir.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect())
                .unwrap_or_default();
            shipped.sort();
            let offered: Vec<String> = crate::car_skins::installed(&home, car).into_iter().map(|s| s.name).collect();
            assert_eq!(offered, shipped, "{id}");
        }
        drop(std::fs::remove_dir_all(&home));
    }

    /// An installed car lists through the catalog's scan of `vehicles/`, with no staging folder left.
    #[test]
    fn an_installed_car_lists_in_the_catalog() {
        let home = crate::test_dir("builtin-cars-install");
        let zip = archive(&[
            ("golf/car.json", &golf_with_ngp()),
            ("golf/Cars/golf/golf.sgc", "model"),
            ("golf/Cars/golf/textures/a.dds", "texture"),
            ("other/car.json", "{}"),
        ]);
        install(&home, &zip, "golf", "1").unwrap();
        let folder = home.join(VEHICLES).join("golf");
        assert_eq!(std::fs::read_to_string(folder.join("Cars/golf/textures/a.dds")).unwrap(), "texture");
        assert_eq!(std::fs::read_to_string(folder.join("Cars/golf/golf.sgc")).unwrap(), "model");
        assert!(!home.join(VEHICLES).join("other").exists());
        assert!(!home.join(VEHICLES).join(".golf.new").exists());
        let mut catalog = Catalog::default();
        catalog.add_vehicles(&home.join(VEHICLES), Path::new("/nonexistent"));
        let car = catalog.all_cars.iter().find(|c| c.key == crate::catalog::spec_key("golf")).unwrap();
        assert_eq!(car.model_path, Some(folder.join("Cars/golf/golf.sgc")));
        assert_eq!(car.name, "VW Golf II GTI 16V Group A (rerbr)");
        // An id the archive lacks installs nothing and leaves the folder alone.
        assert!(install(&home, &zip, "missing", "1").unwrap_err().contains("not in the built-in cars"));
        assert!(!home.join(VEHICLES).join("missing").exists() && !home.join(VEHICLES).join(".missing.new").exists());
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// The folder follows the binary: a car installs when its folder is missing, has no stamp or another version's,
    /// replacing the folder whole; one of this version is left alone.
    #[test]
    fn a_folder_of_another_version_is_installed_again() {
        let home = crate::test_dir("builtin-cars-sync");
        let folder = home.join(VEHICLES).join("a");
        let v1 = archive(&[("a/car.json", "one"), ("a/Cars/a.sgc", "one")]);
        let v2 = archive(&[("a/car.json", "two"), ("a/Cars/a.sgc", "two")]);
        let text = || std::fs::read_to_string(folder.join("car.json")).ok();
        let run = |archive: &[u8], version: &str| {
            assert_eq!(sync(&home, archive, &cars(&[("a", version)])), Vec::<String>::new());
        };
        // No folder: installed.
        run(&v1, "1");
        assert_eq!(text().as_deref(), Some("one"));
        // This version: left alone (the filled `car.json` stays).
        std::fs::write(folder.join("car.json"), "filled").unwrap();
        run(&v1, "1");
        assert_eq!(text().as_deref(), Some("filled"));
        // Another version: replaced whole (a file the new one lacks goes).
        std::fs::write(folder.join("extra"), "x").unwrap();
        run(&v2, "2");
        assert_eq!(text().as_deref(), Some("two"));
        assert!(!folder.join("extra").exists());
        // Removed, or a folder without the stamp: installed again.
        std::fs::remove_dir_all(&folder).unwrap();
        run(&v2, "2");
        assert_eq!(text().as_deref(), Some("two"));
        std::fs::remove_file(folder.join(STAMP)).unwrap();
        std::fs::write(folder.join("car.json"), "theirs").unwrap();
        run(&v2, "2");
        assert_eq!(text().as_deref(), Some("two"));
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// An install that fails is reported and leaves no folder.
    #[test]
    fn a_failed_install_is_reported() {
        let home = crate::test_dir("builtin-cars-failed");
        let errors = sync(&home, &archive(&[]), &cars(&[("a", "1")]));
        assert!(errors.len() == 1 && errors[0].starts_with("a: "), "{errors:?}");
        assert!(!home.join(VEHICLES).join("a").exists());
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// The Golf's core filled from RSF's packs (`RBR_RSF`, skipped without it): the file keeps the core exactly and
    /// gains the `ngp` namespace; a second fill changes nothing.
    #[test]
    fn the_fill_keeps_the_core_and_adds_ngp() {
        let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
        let corpus = fill::default_dirs(Some(&rsf));
        let home = crate::test_dir("builtin-cars-fill");
        let id = "vw-golf-ii-gti-16v-gra";
        let zip = archive(&[(&format!("{id}/car.json"), &golf_json()), (&format!("{id}/Cars/golf/golf.sgc"), "model")]);
        install(&home, &zip, id, "1").unwrap();
        let path = home.join(VEHICLES).join(id).join("car.json");
        let before = rbr_ngp_car::read_car(&path).unwrap();
        assert!(before.namespaces.is_empty());
        assert_eq!(fill_missing(&home.join(VEHICLES), &[id.into()], &corpus), Vec::<String>::new());
        let after = rbr_ngp_car::read_car(&path).unwrap();
        // Packs there (the Golf's own or the nearest): the fill happened; none: the file stayed.
        let (peers, _) = fill::load_peers(&corpus);
        if peers.is_empty() {
            assert!(after.namespaces.is_empty());
            return;
        }
        assert!(after.namespaces.contains_key(rbr_ngp_car::NAMESPACE));
        let mut core = after.clone();
        core.namespaces.clear();
        assert_eq!(core, before, "the core stays exactly");
        // The model beside it is untouched, and it lists as a car with physics now.
        assert!(home.join(VEHICLES).join(id).join("Cars/golf/golf.sgc").is_file());
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(fill_missing(&home.join(VEHICLES), &[id.into()], &corpus), Vec::<String>::new());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        let mut catalog = Catalog::default();
        catalog.add_vehicles(&home.join(VEHICLES), Path::new("/nonexistent"));
        let car = catalog.all_cars.iter().find(|c| c.key == crate::catalog::spec_key(id)).unwrap();
        assert!(!car.unavailable().unwrap_or_default().contains("ngp"), "{:?}", car.unavailable());
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// Without NGP packs the file stays as it is.
    #[test]
    fn without_packs_the_file_is_left_alone() {
        let home = crate::test_dir("builtin-cars-nopacks");
        let zip = archive(&[("golf/car.json", &golf_json())]);
        install(&home, &zip, "golf", "1").unwrap();
        let path = home.join(VEHICLES).join("golf/car.json");
        let bytes = std::fs::read(&path).unwrap();
        assert!(fill_missing(&home.join(VEHICLES), &["golf".into()], &[home.join("no-packs")]).is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
