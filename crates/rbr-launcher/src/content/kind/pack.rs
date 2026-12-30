//! ReRBR's own packs (`crate::official`): each folder of the source with a manifest in it is installed whole into
//! `<player>/official/`. A version there already is replaced only when the new one is complete and opens; until then,
//! and on any failure, it stays.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use rbr_lang::t;

use super::{btb, wanted, Ctx, Found, Item, Kind, PROGRAMS};
use crate::catalog::Catalog;
use crate::content::source::Source;
use crate::content::{Goto, Outcome, Refresh};
use crate::job::{with_path, Counter, Report, Temp};
use crate::official::{self, Manifest, MANIFEST};

type Fail = String;

pub struct Pack;

/// An installed pack, with the version it replaced.
#[derive(Debug)]
pub struct Installed {
    pub now: Manifest,
    pub before: Option<Manifest>,
}

impl Kind for Pack {
    fn detect(&self, src: &dyn Source) -> Option<Found> {
        let at = folders(src);
        (!at.is_empty()).then(|| Found { at, only: true, ..Found::new(t!("content.kind.pack")) })
    }

    fn add(&self, item: &Item, ctx: &Ctx) -> Vec<Outcome> {
        ctx.step(t!("content.step.pack"));
        let name = item.src.name();
        let one = |dir: &Vec<String>| match install(item.src, dir, ctx.home, ctx.report, ctx.cancel) {
            Ok(done) => {
                let goto = match done.now.kind {
                    official::Kind::Car => Goto::Cars,
                    official::Kind::Stage => Goto::Stage(done.now.folder.clone()),
                };
                Outcome::said(&name, t!("content.kind.pack"), said(&done, ctx.home), goto).refreshing(Refresh::Packs)
            }
            Err(e) => Outcome::failed(&name, t!("content.kind.pack"), e),
        };
        item.found.at.iter().map(one).collect()
    }
}

/// The folders of `src` with a pack's manifest in them.
pub fn folders(src: &dyn Source) -> Vec<Vec<String>> {
    let manifests = src.entries().iter().filter(|e| e.file_lower() == MANIFEST);
    manifests.map(|e| e.path[..e.path.len() - 1].to_vec()).collect()
}

/// What the notice says of an installed pack.
pub fn said(done: &Installed, home: &Path) -> String {
    let Manifest { name, version, folder, kind, driving, .. } = &done.now;
    let (page, own) = match kind {
        official::Kind::Car => (t!("common.cars"), rbr_btb::player::VEHICLES),
        official::Kind::Stage => (t!("common.stages"), rbr_btb::player::TRACKS),
    };
    let mut text = match &done.before {
        Some(before) if before.version == *version => {
            t!("content.pack.again", name = name, version = version, page = page)
        }
        Some(before) => {
            t!("content.pack.replaced", name = name, before = before.version, version = version, page = page)
        }
        None => t!("content.pack.added", name = name, version = version, page = page),
    };
    if done.before.as_ref().is_some_and(|b| b.driving != *driving) {
        text += ". ";
        text += t!("content.pack.drives_differently");
    }
    let own_copy = home.join(own).join(folder);
    if own_copy.exists() && !official::is_copy(&own_copy) {
        text += ". ";
        text += &t!("content.pack.own_copy", folder = own);
    }
    text
}

/// Installs the pack in the folder `dir` of `src` into `home`.
pub fn install(
    src: &dyn Source,
    dir: &[String],
    home: &Path,
    report: Report<'_>,
    cancel: &AtomicBool,
) -> Result<Installed, Fail> {
    let root = home.join(official::DIR);
    fs::create_dir_all(&root).map_err(with_path(&root))?;
    let temp = Temp::create(&root, "adding")?;
    // The manifest alone first: a pack that cannot be used is refused before its files are copied.
    let files = wanted(src, dir, &PROGRAMS);
    let is_manifest = |path: &[String]| path.len() == dir.len() + 1 && path[dir.len()].eq_ignore_ascii_case(MANIFEST);
    let manifest =
        files.iter().find(|e| is_manifest(&e.path)).ok_or_else(|| t!("content.pack.no_manifest", file = MANIFEST))?;
    src.extract(&[(manifest.path.clone(), vec![MANIFEST.to_owned()])], &temp.0, &mut |_| Ok(()))?;
    let now = Manifest::read(&temp.0)?;
    let dest = now.kind.dir(home).join(&now.folder);
    let before = Manifest::read(&dest).ok();
    if let Some(other) = before.as_ref().filter(|b| b.id != now.id) {
        return Err(t!("content.pack.folder_taken", pack = other.id, folder = now.folder));
    }

    let new = temp.0.join("new");
    let staged = new.join(&now.folder);
    let below = |path: &[String]| match is_manifest(path) {
        true => vec![MANIFEST.to_owned()],
        false => path[dir.len()..].to_vec(),
    };
    let pairs: Vec<_> = files.iter().map(|e| (e.path.clone(), below(&e.path))).collect();
    let total = files.iter().map(|e| e.size).sum();
    let mut count = Counter { step: t!("content.step.pack"), done: 0, total, report, cancel };
    count.add(0)?;
    src.extract(&pairs, &staged, &mut |n| count.add(n))?;
    match now.kind {
        official::Kind::Car => car_opens(&new)?,
        official::Kind::Stage => _ = btb::opens(&new, &staged)?,
    }

    let (parent, old) = (now.kind.dir(home), temp.0.join("old"));
    fs::create_dir_all(&parent).map_err(with_path(&parent))?;
    if dest.exists() {
        fs::rename(&dest, &old).map_err(with_path(&dest))?;
    }
    if let Err(e) = fs::rename(&staged, &dest) {
        if old.exists() && fs::rename(&old, &dest).is_err() {
            // Not removed with the temp folder: it is the only copy left.
            std::mem::forget(temp);
            let (folder, old) = (dest.display(), old.display());
            return Err(t!("content.pack.old_kept", folder = folder, why = e, old = old));
        }
        return Err(format!("{}: {e}", dest.display()));
    }
    Ok(Installed { now, before })
}

/// Checks that the one car in `dir` can start with its own model.
fn car_opens(dir: &Path) -> Result<(), Fail> {
    let mut catalog = Catalog::default();
    // No game folder here: a model it lacks is not stood in for.
    catalog.add_vehicles(dir, dir);
    let car = catalog.all_cars.first().ok_or(t!("content.pack.no_car"))?;
    car.unavailable().map_or(Ok(()), |why| Err(t!("content.pack.cant_start", why = why)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::kind::btb::tests::{synthetic_stage, write};
    use crate::content::source;
    use crate::official::tests::manifest;

    fn add(pack: &Path, home: &Path, cancelled: bool) -> Result<Installed, Fail> {
        install(&*source::open(pack).unwrap(), &[], home, &|_| {}, &AtomicBool::new(cancelled))
    }

    /// Nothing but the installed packs is in `official/`: no staging folder is left.
    fn left(home: &Path) -> Vec<String> {
        let names = fs::read_dir(home.join(official::DIR)).unwrap();
        names.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with('.')).collect()
    }

    #[test]
    fn a_stage_pack_installs_updates_and_keeps_the_working_version_on_failure() {
        let dir = crate::test_dir("content-pack-stage");
        let (pack, home) = (dir.join("drop"), dir.join("home"));
        synthetic_stage(&pack, "The Yard");
        write(&pack.join(MANIFEST), manifest("1.0.0", 1).as_bytes());
        write(&pack.join("old.txt"), b"1");
        let src = source::open(&pack).unwrap();
        let found = crate::content::detect(&*src);
        assert_eq!(found.iter().map(|(_, f)| f.label).collect::<Vec<_>>(), ["ReRBR pack"], "no BTB stage beside it");

        assert!(add(&pack, &home, true).unwrap_err().ends_with("cancelled"));
        let stage = home.join("official/tracks/Yard");
        assert!(!stage.exists() && left(&home).is_empty());
        let done = add(&pack, &home, false).unwrap();
        assert!(done.before.is_none() && stage.join("old.txt").is_file() && !stage.join("tool.exe").exists());
        assert_eq!(said(&done, &home), "Added The Yard 1.0.0: it's in Stages");

        // The next version replaces the folder whole.
        fs::remove_file(pack.join("old.txt")).unwrap();
        write(&pack.join(MANIFEST), manifest("1.1.0", 2).as_bytes());
        let done = add(&pack, &home, false).unwrap();
        assert!(!stage.join("old.txt").exists() && left(&home).is_empty());
        let text = said(&done, &home);
        assert!(
            text.starts_with("Replaced The Yard 1.0.0 with 1.1.0") && text.contains("drives differently"),
            "{text}"
        );
        let text = said(&add(&pack, &home, false).unwrap(), &home);
        assert_eq!(text, "Installed The Yard 1.1.0 again: it's in Stages");

        // One that does not open, needs a newer ReRBR or is another pack leaves 1.1.0.
        fs::remove_file(pack.join("Textures.ZIP")).unwrap();
        write(&pack.join(MANIFEST), manifest("1.2.0", 2).as_bytes());
        assert!(add(&pack, &home, false).unwrap_err().starts_with("not a BTB stage"));
        write(&pack.join(MANIFEST), manifest("1.2.0", 2).replace("0.1.0-alpha.1", "99.0.0").as_bytes());
        assert!(add(&pack, &home, false).unwrap_err().contains("needs ReRBR 99.0.0"));
        write(&pack.join(MANIFEST), manifest("1.2.0", 2).replace("\"yard\"", "\"other\"").as_bytes());
        assert!(add(&pack, &home, false).unwrap_err().contains("yard has its folder"));
        assert_eq!(Manifest::read(&stage).unwrap().version, "1.1.0");
        assert!(stage.join("Textures.ZIP").is_file() && left(&home).is_empty());

        // The player's own copy is listed over the pack's, under one number; without it the pack's is.
        synthetic_stage(&home.join("tracks/Yard"), "Mine");
        assert!(said(&done, &home).contains("Your own copy in tracks"));
        let listed = || {
            let mut catalog = Catalog::default();
            catalog.add_tracks_folder(&official::Kind::Stage.dir(&home), official::SOURCE);
            catalog.add_tracks_folder(&home.join("tracks"), crate::sources::PLAYER);
            let [map] = &catalog.maps[..] else { panic!("{:?}", catalog.maps) };
            (map.number, map.btb().unwrap().folder.clone(), catalog.found_in[&map.number].clone())
        };
        let (number, folder, found_in) = listed();
        assert_eq!((folder, found_in), (home.join("tracks/Yard"), vec!["Your files".into(), "ReRBR pack".to_owned()]));
        fs::remove_dir_all(home.join("tracks")).unwrap();
        assert_eq!(listed(), (number, stage, vec!["ReRBR pack".to_owned()]));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The copy an earlier ReRBR left in `vehicles/` is version 0 of its pack: driven as it is and listed once, updated
    /// by the published pack, and removed at the load after that is installed. The player's own folders stay.
    #[test]
    fn a_car_pack_takes_the_place_of_an_earlier_versions_copy() {
        let dir = crate::test_dir("content-pack-car");
        let (pack, home) = (dir.join("drop"), dir.join("home"));
        let car = rbr_car_spec::car::Car::new("One").to_json();
        write(&pack.join("car.json"), car.as_bytes());
        let about =
            manifest("1.0.0", 1).replace("stage", "car").replace("\"yard\"", "\"one\"").replace("Yard\"", "one\"");
        write(&pack.join(MANIFEST), about.as_bytes());
        assert!(add(&pack, &home, false).unwrap_err().starts_with("the car can't start"));
        assert!(!home.join("official/vehicles").exists());
        write(&pack.join("Cars/one/one.sgc"), b"model");

        let vehicles = home.join("vehicles");
        for folder in ["one", "two", "mine"] {
            write(&vehicles.join(folder).join("car.json"), car.as_bytes());
            write(&vehicles.join(folder).join(format!("Cars/{folder}/{folder}.sgc")), b"model");
        }
        for copy in ["one", "two"] {
            write(&vehicles.join(copy).join("builtin-version"), b"0123456789abcdef");
        }
        let listed = || {
            let mut catalog = Catalog::default();
            catalog.add_vehicles(&vehicles, &home);
            catalog.add_pack_cars(&official::Kind::Car.dir(&home), &home);
            assert!(catalog.all_cars.iter().all(|c| c.unavailable().is_none()));
            let mut cars: Vec<_> = catalog.all_cars.iter().map(|c| (c.key.clone(), c.pack_version.clone())).collect();
            cars.sort();
            cars
        };
        let car = |folder: &str, version: Option<&str>| (crate::catalog::spec_key(folder), version.map(str::to_owned));
        let versions = || {
            let mut packs: Vec<_> = official::installed(&home).into_iter().map(|m| (m.id, m.version)).collect();
            packs.sort();
            packs
        };
        let packs = |one: &str| [("one".to_owned(), one.to_owned()), ("two".to_owned(), "0".to_owned())];
        assert_eq!(listed(), [car("mine", None), car("one", Some("0")), car("two", Some("0"))]);
        assert_eq!(versions(), packs("0"));
        assert!(official::Manifest::parse(&about).unwrap().newer_than(&official::installed(&home)[0]));
        official::drop_replaced_copies(&home);
        assert_eq!(fs::read_dir(&vehicles).unwrap().count(), 3, "no pack is installed");

        let done = add(&pack, &home, false).unwrap();
        assert!(!said(&done, &home).contains("Your own copy"));
        for _ in 0..2 {
            assert_eq!(listed(), [car("mine", None), car("one", Some("1.0.0")), car("two", Some("0"))]);
            assert_eq!(versions(), packs("1.0.0"));
            official::drop_replaced_copies(&home);
            assert!(!vehicles.join("one").exists() && vehicles.join("two").exists() && vehicles.join("mine").exists());
        }
        // The player's own car of the pack's name is listed for it, and stays.
        write(&vehicles.join("one/car.json"), b"{}");
        assert!(said(&done, &home).contains("Your own copy in vehicles"));
        official::drop_replaced_copies(&home);
        assert!(vehicles.join("one/car.json").is_file());
        fs::remove_dir_all(&dir).unwrap();
    }
}
