//! Assetto Corsa cars: each car folder of a dropped folder or archive (a `.kn5` model and its data, `data.acd` or
//! `data/car.ini`, and no `data/surfaces.ini`, which makes it a track: `kind::ac`) is unpacked, only what the conversion
//! reads, into a hidden folder in the player's `cars/` and added by `rbr_ac_cars::add` (`notes/ac-cars.md`) as a spec
//! car in `vehicles/<id>/` (`catalog::VEHICLES`): its filled `car.json` physics, its model and first skin on an added
//! car as the template, its sound bank (or the template's). A car appears whole or not at all, and a cancel leaves
//! nothing behind. One that cannot be taken says why and writes nothing. Adding again replaces its spec folder; an
//! old pack-format import of the same car (`<name> (Assetto Corsa)` in `cars.ini`) is removed once the new one is in,
//! so it is not listed twice (old imports otherwise stay, listed and removable as pack cars).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::ac::track_dirs;
use super::{Ctx, Found, Item, Kind};
use crate::archive::{safe_folder, within};
use crate::car_packs;
use crate::content::source::{Entry, Source};
use crate::content::{stem, Goto, Outcome, Refresh};
use crate::job::{Counter, Temp};

const KIND: &str = "Assetto Corsa car";

/// The suffix of an old added AC car's pack folder (`rbr_ac_cars::add`): the pack format's imports, removed when
/// the same car is added again as a spec car ([`remove_old_import`]).
pub const SUFFIX: &str = rbr_ac_cars::add::SUFFIX;

pub struct AcCar;

/// Whether the Assetto Corsa car import is offered: not released yet, so it stays behind `RBR_AC_CARS=1`.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| cfg!(test) || std::env::var("RBR_AC_CARS").is_ok_and(|v| !matches!(v.as_str(), "" | "0")))
}

fn lower(entry: &Entry) -> String {
    entry.file_lower()
}

/// The car folders among `entries`: each folder with a `.kn5` and a `data.acd` or `data/car.ini` of its own that is
/// not (in) a track, the outermost of nested ones.
pub fn car_dirs(entries: &[Entry]) -> Vec<Vec<String>> {
    let tracks = track_dirs(entries);
    let mut dirs: Vec<&[String]> = entries
        .iter()
        .filter(|e| lower(e).ends_with(".kn5"))
        .map(|e| &e.path[..e.path.len() - 1])
        .filter(|d| !tracks.iter().any(|t| t.as_slice() == *d || within(d, t)))
        .collect();
    dirs.sort_by_key(|d| d.len());
    let mut found: Vec<Vec<String>> = Vec::new();
    for dir in dirs {
        let data = entries.iter().filter(|e| within(&e.path, dir)).any(|e| {
            let rest: Vec<String> = e.path[dir.len()..].iter().map(|p| p.to_ascii_lowercase()).collect();
            rest == ["data.acd"] || rest == ["data", "car.ini"]
        });
        if data && !found.iter().any(|f| f.as_slice() == dir || within(dir, f)) {
            found.push(dir.to_vec());
        }
    }
    found
}

/// What of the car folder `dir` the conversion reads, as (path in the source, path below the unpacked folder): the
/// data, the model (`rbr_ac_cars::model::kn5_path`'s choice), the first skin, `ui/ui_car.json` and the sound bank with its `GUIDs.txt` (the event names).
/// The folders `data`, `skins`, `ui` and `sfx` are spelled in lower case, as the converter looks for them.
fn needed(entries: &[Entry], dir: &[String]) -> Vec<(Vec<String>, Vec<String>)> {
    let below: Vec<(&Entry, Vec<String>)> =
        entries.iter().filter(|e| within(&e.path, dir)).map(|e| (e, e.path[dir.len()..].to_vec())).collect();
    let low = |rel: &[String]| rel.iter().map(|p| p.to_ascii_lowercase()).collect::<Vec<_>>();
    let kn5 = below
        .iter()
        .filter(|(_, rel)| rel.len() == 1)
        .map(|(e, rel)| (e.size, rel[0].to_ascii_lowercase(), rel[0].clone()))
        .filter(|(_, n, _)| {
            n.ends_with(".kn5") && !(n.starts_with("collider") || n.starts_with("codriver") || n.contains("_lod_"))
        })
        .max()
        .map(|(_, _, name)| name);
    let skin = below
        .iter()
        .filter(|(_, rel)| rel.len() >= 3 && rel[0].eq_ignore_ascii_case("skins"))
        .map(|(_, r)| &r[1])
        .min();
    let mut wanted = Vec::new();
    for (entry, rel) in &below {
        let l = low(rel);
        let keep = match l.first().map(String::as_str) {
            Some("data") => rel.len() > 1,
            Some("data.acd") => rel.len() == 1,
            Some("skins") => rel.len() >= 3 && skin == Some(&rel[1]),
            Some("ui") => l == ["ui", "ui_car.json"],
            Some("sfx") => {
                rel.len() == 2 && (l[1] == "guids.txt" || l[1].ends_with(".bank") && !l[1].ends_with(".strings.bank"))
            }
            _ => rel.len() == 1 && kn5.as_ref() == Some(&rel[0]),
        };
        if keep {
            let mut to = rel.clone();
            if ["data", "skins", "ui", "sfx", "data.acd"].contains(&l[0].as_str()) {
                to[0] = l[0].clone();
            }
            if l[0] == "ui" {
                to[1] = l[1].clone();
            }
            wanted.push((entry.path.clone(), to));
        }
    }
    wanted
}

/// Adds the car in `unpacked` (its folder name is its key to `data.acd`) to `cars`' templates' cars as a spec car
/// in `vehicles`, stopping when `cancel` is set: the conversion runs on a thread of its own while this one watches
/// the flag.
fn convert(
    unpacked: &Path,
    cars: &Path,
    vehicles: &Path,
    packs: &[PathBuf],
    cancel: &AtomicBool,
) -> Result<rbr_ac_cars::add::Added, String> {
    let stop = Arc::new(AtomicBool::new(false));
    std::thread::scope(|scope| {
        let work =
            scope.spawn(|| rbr_ac_cars::add::add_stoppable(unpacked, cars, vehicles, packs, None, Some(stop.clone())));
        while !work.is_finished() {
            if cancel.load(Ordering::Relaxed) {
                stop.store(true, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        work.join().unwrap_or_else(|_| Err("it stopped unexpectedly".into()))
    })
}

impl Kind for AcCar {
    fn detect(&self, src: &dyn Source) -> Option<Found> {
        if !enabled() {
            return None;
        }
        let at = car_dirs(src.entries());
        let label = if at.len() == 1 { KIND } else { "Assetto Corsa cars" };
        // A car's own folders (`data`, `sfx`, `skins`, `ui`) look like other kinds' to them: it is all the source is.
        (!at.is_empty()).then(|| Found { at, only: true, ..Found::new(label) })
    }

    fn add(&self, item: &Item, ctx: &Ctx) -> Vec<Outcome> {
        let cars = ctx.home.join(car_packs::DIR);
        let vehicles = ctx.home.join(crate::catalog::VEHICLES);
        let mut packs: Vec<PathBuf> = ctx.known.packs.clone();
        packs.push(cars.join("rsfdata").join("cars"));
        item.found
            .at
            .iter()
            .map(|dir| {
                let car = dir.last().cloned().unwrap_or_else(|| stem(&item.src.name()).to_owned());
                add_car(item.src, dir, &car, &cars, &vehicles, &packs, ctx)
                    .unwrap_or_else(|e| Outcome::failed(&car, KIND, e))
            })
            .map(|outcome| outcome.refreshing(Refresh::Cars))
            .collect()
    }
}

/// Unpacks the car folder `dir` of `src` and adds it to `cars`' templates' cars as a spec car in `vehicles`.
fn add_car(
    src: &dyn Source,
    dir: &[String],
    car: &str,
    cars: &Path,
    vehicles: &Path,
    packs: &[PathBuf],
    ctx: &Ctx,
) -> Result<Outcome, String> {
    let folder = safe_folder(car).ok_or_else(|| format!("a bad car folder name {car}"))?;
    let wanted = needed(src.entries(), dir);
    let temp = Temp::create(cars, "ac-adding")?;
    let unpacked = temp.0.join(&folder);
    let size = |path: &Vec<String>| src.entries().iter().find(|e| &e.path == path).map_or(0, |e| e.size);
    let total = wanted.iter().map(|(from, _)| size(from)).sum();
    let mut count =
        Counter { step: "Unpacking Assetto Corsa car", done: 0, total, report: ctx.report, cancel: ctx.cancel };
    count.add(0)?;
    src.extract(&wanted, &unpacked, &mut |n| count.add(n))?;
    fs::create_dir_all(&unpacked).map_err(|e| format!("{}: {e}", unpacked.display()))?;
    let shown = rbr_ac_cars::add::display_name(&unpacked);
    ctx.step("Converting Assetto Corsa car");
    match convert(&unpacked, cars, vehicles, packs, ctx.cancel) {
        Ok(added) => {
            // Only now, with the spec car in place, does its old pack-format import go (nothing on a cancel or a
            // failure above): the pack, its `cars.ini` section, its model and its bank, through the pack removal.
            remove_old_import(cars, &shown)
                .map_err(|e| format!("added as {} but its old import could not be removed: {e}", added.id))?;
            let detail = format!("it's in Cars, as vehicles/{}", added.id);
            Ok(Outcome::added(&shown, KIND, &shown, &detail, Goto::Cars))
        }
        Err(e) if e.ends_with("cancelled") => Err("cancelled".into()),
        Err(e) => Err(format!("can't be converted: {e}")),
    }
}

/// Removes the old pack-format import of the car named `shown` (`<shown> (Assetto Corsa)` in `cars.ini`, its pack
/// folder, model and bank) from the added cars in `cars`, through [`car_packs::remove`]; nothing when it has none.
fn remove_old_import(cars: &Path, shown: &str) -> Result<(), String> {
    let pack = format!("{shown}{SUFFIX}");
    if car_packs::list(cars).iter().any(|c| c.pack == pack) {
        car_packs::remove(cars, &pack)?;
    }
    Ok(())
}

/// Whether the added car's pack folder is an old pack-format Assetto Corsa import.
pub fn is_import(pack_folder: &str) -> bool {
    pack_folder.ends_with(SUFFIX)
}

/// Whether the spec car's folder in `vehicles/` is an Assetto Corsa import (`rbr_ac_cars::add::vehicle_id`).
pub fn is_spec_import(folder: &str) -> bool {
    rbr_ac_cars::add::is_vehicle_id(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::kind::Known;

    fn entries(files: &[&str]) -> Vec<Entry> {
        files.iter().map(|f| Entry { path: f.split('/').map(str::to_owned).collect(), size: 1 }).collect()
    }

    fn dirs(files: &[&str]) -> Vec<String> {
        car_dirs(&entries(files)).iter().map(|d| d.join("/")).collect()
    }

    #[test]
    fn cars_are_found_in_a_content_tree_and_a_track_is_not_one() {
        let car = ["x/x.kn5", "x/data.acd", "x/ui/ui_car.json", "x/skins/a/body.dds"];
        assert_eq!(dirs(&car), ["x"]);
        assert_eq!(dirs(&["content/cars/x/x.kn5", "content/cars/x/Data/Car.ini"]), ["content/cars/x"]);
        assert_eq!(dirs(&["x.kn5", "data.acd"]), [""]);
        // Two cars in one archive, a model alone and a car without data are not cars.
        assert_eq!(dirs(&["p/a/a.kn5", "p/a/data.acd", "p/b/b.kn5", "p/b/data.acd", "p/c/c.kn5"]), ["p/a", "p/b"]);
        assert!(dirs(&["t/t.kn5", "t/ai/fast_lane.ai"]).is_empty());
        // A track, with its layouts, is not a car, and a car is not a track.
        let track = ["t/t.kn5", "t/ai/fast_lane.ai", "t/data/surfaces.ini", "t/data/car.ini"];
        assert!(dirs(&track).is_empty());
        let layouts = ["f/f.kn5", "f/a/ai/fast_lane.ai", "f/a/data/surfaces.ini"];
        assert!(dirs(&layouts).is_empty());
        assert!(track_dirs(&entries(&car)).is_empty());
    }

    #[test]
    fn only_what_the_conversion_reads_is_unpacked() {
        let mut files = entries(&[
            "x/X.kn5",
            "x/x_lod_b.kn5",
            "x/collider.kn5",
            "x/Data.acd",
            "x/data/car.ini",
            "x/UI/ui_car.json",
            "x/ui/badge.png",
            "x/Skins/red/body.dds",
            "x/Skins/blue/body.dds",
            "x/sfx/x.bank",
            "x/sfx/x.strings.bank",
            "x/sfx/GUIDs.txt",
            "x/readme.txt",
        ]);
        // The largest model that is neither a collider nor a level of detail.
        files[0].size = 5;
        files[1].size = 9;
        let got: Vec<String> = needed(&files, &["x".to_owned()]).iter().map(|(_, to)| to.join("/")).collect();
        assert_eq!(
            got,
            [
                "X.kn5",
                "data.acd",
                "data/car.ini",
                "ui/ui_car.json",
                "skins/blue/body.dds",
                "sfx/x.bank",
                "sfx/GUIDs.txt"
            ]
        );
    }

    fn zipped(files: &[(&str, &[u8])], archive: &Path) {
        let mut writer = zip::ZipWriter::new(fs::File::create(archive).unwrap());
        for (name, bytes) in files {
            writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut writer, bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    fn lines(done: &[Outcome]) -> Vec<String> {
        done.iter().map(|o| o.line()).collect()
    }

    #[test]
    fn a_car_goes_to_this_kind_and_a_track_to_the_other() {
        use crate::content::{detect, kind::ac, source::Fake};
        let labels = |files: &[&str]| -> Vec<&'static str> {
            detect(&Fake::new("m.zip", false, files)).into_iter().map(|(_, f)| f.label).collect()
        };
        assert_eq!(labels(&["c/c.kn5", "c/data.acd", "c/skins/a/x.dds"]), ["Assetto Corsa car"]);
        assert_eq!(labels(&["a/a.kn5", "a/data.acd", "b/b.kn5", "b/data/car.ini"]), ["Assetto Corsa cars"]);
        assert_eq!(labels(&["t/t.kn5", "t/ai/fast_lane.ai", "t/data/surfaces.ini"]), ["Assetto Corsa track"]);
        assert!(ac::track_dirs(&entries(&["c/c.kn5", "c/data.acd"])).is_empty());
    }

    #[test]
    fn a_car_that_cannot_be_converted_says_why_and_writes_nothing() {
        let dir = crate::test_dir("content-ac-car-bad");
        let archive = dir.join("junk.zip");
        zipped(&[("junk/junk.kn5", b"KN5"), ("junk/data.acd", b"not an acd at all")], &archive);
        let home = dir.join("home");
        let run = |stop| {
            crate::content::run(
                &home,
                &Default::default(),
                std::slice::from_ref(&archive),
                &|_| {},
                &AtomicBool::new(stop),
            )
        };
        let done = run(false);
        assert_eq!(done.len(), 1, "{done:?}");
        assert!(
            !done[0].ok() && done[0].line().starts_with("Couldn't add junk: can't be converted: "),
            "{:?}",
            lines(&done)
        );
        let left: Vec<_> = fs::read_dir(home.join("cars")).map(|r| r.count()).into_iter().collect();
        assert_eq!(left, [0], "the unpacked files are gone, nothing is added");
        // A cancelled run says so and leaves the same.
        assert_eq!(lines(&run(true)), ["Couldn't add junk.zip: cancelled"]);
        assert_eq!(fs::read_dir(home.join("cars")).unwrap().count(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// An old pack-format import of the same car goes when it is added again as a spec car, through the pack
    /// removal (its section, pack folder, model and bank); another added car stays, and a second call does nothing.
    #[test]
    fn an_old_import_is_removed_for_the_same_car() {
        let dir = crate::test_dir("content-ac-car-old");
        let cars = dir.join("cars");
        let stored = |id, pack: &str, folder: &str, audio: Option<&str>| crate::car_packs::StoredCar {
            id,
            name: pack.into(),
            pack: pack.into(),
            group: None,
            drive_train: None,
            year: None,
            revision: String::new(),
            audio: audio.map(str::to_owned),
            model: crate::car_packs::StoredModel::Files {
                folder: folder.into(),
                file: folder.into(),
                name: pack.into(),
            },
        };
        let old = format!("R2{SUFFIX}");
        crate::car_packs::write_cars(&cars, &[stored(1, &old, "AC_r2", Some("AC_r2")), stored(2, "Other", "m", None)])
            .unwrap();
        let pack_dir = cars.join("rsfdata/cars").join(&old);
        fs::create_dir_all(&pack_dir).unwrap();
        fs::write(pack_dir.join("common.lsp"), "x").unwrap();
        let model_dir = cars.join("Cars/AC_r2");
        fs::create_dir_all(&model_dir).unwrap();
        fs::write(model_dir.join("AC_r2.sgc"), b"sgc").unwrap();
        fs::create_dir_all(cars.join("AudioFMOD")).unwrap();
        fs::write(cars.join("AudioFMOD/AC_r2.bank"), b"bank").unwrap();
        fs::write(cars.join("AudioFMOD/AC_r2.strings.bank"), b"strings").unwrap();

        remove_old_import(&cars, "R2").unwrap();
        assert_eq!(car_packs::list(&cars).iter().map(|c| c.pack.as_str()).collect::<Vec<_>>(), ["Other"]);
        assert!(!pack_dir.exists() && !model_dir.exists());
        assert!(!cars.join("AudioFMOD/AC_r2.bank").exists());
        // Nothing to remove any more: still all right.
        remove_old_import(&cars, "R2").unwrap();
        assert_eq!(car_packs::list(&cars).len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// With `AC_ROOT` (an Assetto Corsa install), `RBR_RSF` (the NGP packs it learns from) and added cars in the
    /// player's folder to use as the template: the R2 is zipped into a temp folder and added into a temp home (the
    /// player's list and models linked in, never written); it lists as a spec car with its model and bank, a second
    /// add replaces it, and a cancel mid-way leaves nothing behind.
    #[test]
    fn a_real_car_adds_and_lists() {
        let (Some(root), Some(rsf)) = (std::env::var_os("AC_ROOT"), std::env::var_os("RBR_RSF")) else {
            eprintln!("skipping: AC_ROOT or RBR_RSF not set");
            return;
        };
        let car = PathBuf::from(root).join("content/cars/R2_ford_fiesta_2020");
        let player = rbr_btb::player::player_folder().map(|p| p.join("cars")).filter(|p| p.join("cars.ini").is_file());
        let (true, Some(player)) = (car.is_dir(), player) else {
            eprintln!("skipping: no R2 or no added cars with a model to use as the template");
            return;
        };
        let dir = crate::test_dir("content-ac-car-real");
        let home = dir.join("home");
        let cars = home.join("cars");
        let vehicles = home.join(crate::catalog::VEHICLES);
        let vehicle = vehicles.join("ac-r2_ford_fiesta_2020");
        fs::create_dir_all(cars.join("Cars")).unwrap();
        fs::copy(player.join("cars.ini"), cars.join("cars.ini")).unwrap();
        for e in fs::read_dir(player.join("Cars")).unwrap().flatten() {
            std::os::unix::fs::symlink(e.path(), cars.join("Cars").join(e.file_name())).unwrap();
        }
        let mut writer = zip::ZipWriter::new(fs::File::create(dir.join("r2.zip")).unwrap());
        for (rel, path) in crate::codriver_packs::walk(&car) {
            writer
                .start_file(format!("content/cars/R2_ford_fiesta_2020/{rel}"), zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut writer, &fs::read(path).unwrap()).unwrap();
        }
        writer.finish().unwrap();
        let known = Known { packs: vec![PathBuf::from(rsf).join("rsfdata/cars")], ..Known::default() };
        let run = |stop| crate::content::run(&home, &known, &[dir.join("r2.zip")], &|_| {}, &AtomicBool::new(stop));
        let before = fs::read_to_string(cars.join("cars.ini")).unwrap();
        // Cancelled as the conversion starts: nothing is left.
        let flag = AtomicBool::new(false);
        let report = |p: &crate::job::Progress| {
            if p.step.starts_with("Converting") {
                flag.store(true, Ordering::Relaxed);
            }
        };
        let stopped = crate::content::run(&home, &known, &[dir.join("r2.zip")], &report, &flag);
        eprintln!("{:?}", lines(&stopped));
        assert_eq!(fs::read_to_string(cars.join("cars.ini")).unwrap(), before);
        assert!(!vehicle.exists(), "a cancelled add writes no spec car");
        assert!(!cars.join("Cars/AC_R2_ford_fiesta_2020").exists());
        assert!(
            !cars.join("rsfdata").exists() || fs::read_dir(cars.join("rsfdata/cars")).map_or(true, |r| r.count() == 0)
        );
        let done = run(false);
        done.iter().for_each(|o| eprintln!("Last import: {}", o.line()));
        assert!(done.iter().all(Outcome::ok), "{done:?}");
        assert_eq!(done[0].goto, Some(Goto::Cars));
        // No pack, section, model or bank in the added cars: the cars.ini is untouched.
        assert_eq!(fs::read_to_string(cars.join("cars.ini")).unwrap(), before);
        assert!(!car_packs::list(&cars).iter().any(|c| c.pack == format!("R2 Ford Fiesta '20{SUFFIX}")));
        assert!(!cars.join("Cars/AC_R2_ford_fiesta_2020").exists());
        // It lists through the catalog as an available spec car, with its model and its own bank (which came
        // through the unpack: the car plays its own sound).
        let install = dir.join("empty-install");
        fs::create_dir_all(&install).unwrap();
        let mut catalog = crate::catalog::Catalog::default();
        catalog.add_vehicles(&vehicles, &install);
        assert_eq!(catalog.all_cars.len(), 1, "{:?}", catalog.all_cars);
        let listed = &catalog.all_cars[0];
        assert_eq!(listed.unavailable(), None, "{:?}", listed.model);
        assert_eq!(listed.spec(), Some(vehicle.join("car.json").as_path()));
        assert_eq!(listed.model_path, Some(vehicle.join("Cars/AC_R2_ford_fiesta_2020/AC_R2_ford_fiesta_2020.sgc")));
        assert_eq!(listed.bank, Some(vehicle.join("AudioFMOD/AC_R2_ford_fiesta_2020.bank")));
        assert!(vehicle.join("AudioFMOD/AC_R2_ford_fiesta_2020.strings.bank").is_file());
        assert!(is_spec_import("ac-r2_ford_fiesta_2020"));
        // Adding again replaces the spec folder: still one car, in the same folder.
        let again = run(false);
        assert!(again.iter().all(Outcome::ok), "{again:?}");
        catalog.add_vehicles(&vehicles, &install);
        assert_eq!(catalog.all_cars.len(), 1);
        assert_eq!(fs::read_dir(&vehicles).unwrap().count(), 1);
        let hidden: Vec<_> = fs::read_dir(&cars)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(hidden.is_empty(), "{hidden:?}");
        let hidden: Vec<_> = fs::read_dir(&vehicles)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(hidden.is_empty(), "{hidden:?}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_added_cars_are_told_by_their_folder() {
        assert!(is_import("Ford Fiesta R2 (Assetto Corsa)"));
        assert!(!is_import("Ford Fiesta R2"));
        assert!(is_spec_import("ac-r2_ford_fiesta_2020"));
        assert!(!is_spec_import("delta"));
    }
}
