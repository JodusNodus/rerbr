//! Imported car sounds: an FMOD bank (`<name>.bank` with its `<name>.strings.bank`) downloaded on its own, played in
//! place of the car's. A car has one, in the player's `sounds/<car key>/`; importing another replaces it and removing
//! it leaves the car its own, which is never touched. The Add imports them (`content::kind::car`): for the car whose
//! name the download has ([`fits`]), else for the one the player picks.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use rbr_formats::fmod;

use crate::car_packs::{strip_end, BANKS};
use crate::catalog::{Car, Physics};
use crate::content::source::{self, Source};
use crate::content::{Goto, Outcome};
use crate::job::{with_path, Counter, Report, Temp};
use crate::kit;

/// The folder in the player's folder with the imported sounds, `sounds/<car key>/<name>.bank`.
pub const DIR: &str = "sounds";
pub const KIND: &str = "car sound";
const BANK: &str = ".bank";
const STRINGS: &str = ".strings.bank";

type Fail = String;

/// A bank in a download: the download, and the bank's and its strings bank's paths in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundFile {
    source: PathBuf,
    bank: Vec<String>,
    strings: Vec<String>,
}

/// A car a sound can be for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Target {
    pub key: String,
    pub title: String,
    /// Its pack or vehicle folder, another name for it.
    folder: String,
    /// The name of the bank it came with.
    bank: Option<String>,
}

impl Target {
    /// The target of `car`; none for an archive car, which has no FMOD sound.
    pub fn of(car: &Car) -> Option<Target> {
        let folder = match &car.physics {
            Physics::Pack(path) => path.as_path(),
            Physics::Spec(_) => car.vehicle_folder()?,
            Physics::Archive => return None,
        };
        let named = car.bank.as_ref().filter(|b| b.extension().is_some_and(|x| x.eq_ignore_ascii_case("bank")));
        let bank = named.and_then(|b| Some(b.file_stem()?.to_string_lossy().into_owned()));
        Some(Target {
            key: car.key.clone(),
            title: car.name.clone(),
            folder: folder.file_name()?.to_string_lossy().trim_end_matches(".zip").to_owned(),
            bank: bank.or_else(|| car.missing_bank.clone()),
        })
    }
}

impl SoundFile {
    /// The bank's name.
    pub fn name(&self) -> &str {
        let file = self.bank.last().map(String::as_str).unwrap_or_default();
        strip_end(file, BANK).unwrap_or(file)
    }

    /// The download's name without its archive end.
    fn download(&self) -> String {
        let name = self.source.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let ends = [BANKS, ".zip", ".7z", ".rar"];
        ends.iter().find_map(|e| strip_end(&name, e)).unwrap_or(&name).to_owned()
    }
}

/// The banks of `src`: each `.bank` with its strings bank beside it (an Assetto Corsa car's has none).
pub fn banks(src: &dyn Source) -> Vec<SoundFile> {
    let entries = src.entries();
    let banks = entries.iter().filter_map(|e| {
        let (file, folder) = e.path.split_last()?;
        let name = strip_end(file, BANK).filter(|_| strip_end(file, STRINGS).is_none())?;
        let strings = entries.iter().map(|s| &s.path).find(|s| {
            s.split_last().is_some_and(|(f, dir)| {
                dir == folder && strip_end(f, STRINGS).is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
        })?;
        Some(SoundFile { source: src.path().to_owned(), bank: e.path.clone(), strings: strings.clone() })
    });
    banks.collect()
}

/// A name's words, lower case, without RSF's `ngp<N>` end.
fn words(text: &str) -> Vec<String> {
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase);
    let mut words: Vec<String> = words.collect();
    let ngp = |w: &String| w.strip_prefix("ngp").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
    if words.last().is_some_and(ngp) {
        words.pop();
    }
    words
}

/// The one car `sound` is clearly for: the only one that came with a bank of its name, or the only one whose whole
/// name the bank or its download has, with at most a version (`v1.0`) and what follows it after. Anything less (a
/// "Yaris Rally2", a "Fiesta R5 mk2") could be another car's: the player picks.
pub fn fits<'a>(sound: &SoundFile, targets: &'a [Target]) -> Option<&'a Target> {
    let only = |test: &dyn Fn(&Target) -> bool| {
        let mut found = targets.iter().filter(|t| test(t));
        found.next().filter(|_| found.next().is_none())
    };
    let version = |w: &String| w.strip_prefix('v').is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
    let names = [words(sound.name()), words(&sound.download())];
    let named = |car: &str| {
        let car = words(car);
        !car.is_empty() && names.iter().any(|n| n.strip_prefix(&car[..]).is_some_and(|r| r.first().is_none_or(version)))
    };
    only(&|t| t.bank.as_deref().is_some_and(|b| b.eq_ignore_ascii_case(sound.name())))
        .or_else(|| only(&|t| named(&t.title) || named(&t.folder)))
}

/// `targets` for the player to pick `sound`'s car from: the ones whose names share the most with it first, a word
/// counting by its length squared (a "106" says more than "Gr" and "A").
pub fn likeliest(sound: &SoundFile, targets: &mut [Target]) {
    let own: BTreeSet<String> = words(sound.name()).into_iter().chain(words(&sound.download())).collect();
    let shared = |t: &Target| {
        let car: BTreeSet<String> = words(&t.title).into_iter().chain(words(&t.folder)).collect();
        own.intersection(&car).map(|w| w.len().pow(2)).sum::<usize>()
    };
    targets.sort_by_cached_key(|t| (Reverse(shared(t)), t.title.to_lowercase()));
}

/// The sound imported for the car `key` into the player's folder `home`.
pub fn imported(home: &Path, key: &str) -> Option<PathBuf> {
    let files = fs::read_dir(home.join(DIR).join(key)).ok()?.flatten().map(|e| e.path());
    let mut banks = files.filter(|p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        strip_end(&name, BANK).is_some() && strip_end(&name, STRINGS).is_none()
    });
    banks.next()
}

/// Copies `sound` out of `src` into a folder of its own under `home` and checks that the game can play it.
fn unpack(home: &Path, src: &dyn Source, sound: &SoundFile, count: &mut Counter) -> Result<Temp, Fail> {
    let dir = home.join(DIR);
    fs::create_dir_all(&dir).map_err(with_path(&dir))?;
    let temp = Temp::create(&dir, "importing")?;
    let name = |end| format!("{}{end}", sound.name());
    let wanted = [(sound.bank.clone(), vec![name(BANK)]), (sound.strings.clone(), vec![name(STRINGS)])];
    src.extract(&wanted, &temp.0, &mut |n| count.add(n))?;
    let read = |end| fs::read(temp.0.join(name(end))).map_err(|e| format!("{}: {e}", name(end)));
    let bank = fmod::parse(read(BANK)?, &read(STRINGS)?).map_err(|e| e.to_string());
    bank.and_then(|b| b.playable()).map_err(|e| format!("{}: this sound can't be played: {e}", name(BANK)))?;
    Ok(temp)
}

fn counter<'a>(report: Report<'a>, cancel: &'a AtomicBool) -> Counter<'a> {
    Counter { step: "Adding car sound", done: 0, total: 0, report, cancel }
}

/// Makes `sound` the sound of `target`, replacing the one imported before.
fn import(
    home: &Path,
    src: &dyn Source,
    sound: &SoundFile,
    target: &Target,
    count: &mut Counter,
) -> Result<Outcome, Fail> {
    let temp = unpack(home, src, sound, count)?;
    let dest = home.join(DIR).join(&target.key);
    if dest.exists() {
        fs::remove_dir_all(&dest).map_err(with_path(&dest))?;
    }
    fs::rename(&temp.0, &dest).map_err(with_path(&dest))?;
    let place = format!("the {} plays it now", target.title);
    Ok(Outcome::added(&src.name(), KIND, sound.name(), &place, Goto::Cars))
}

/// Adds the banks of `src`: each to the car it is clearly for among `targets`, else (when it can be played) with an
/// outcome that asks the player for its car ([`Goto::Sound`]).
pub fn add(home: &Path, src: &dyn Source, targets: &[Target], report: Report, cancel: &AtomicBool) -> Vec<Outcome> {
    let one = |sound: SoundFile| {
        let mut count = counter(report, cancel);
        let result = match fits(&sound, targets) {
            Some(target) => import(home, src, &sound, target, &mut count),
            None => unpack(home, src, &sound, &mut count).map(|_| {
                let ask = format!("Choose the car that {} is for", sound.name());
                Outcome::warning(&ask).going(Goto::Sound(sound))
            }),
        };
        result.unwrap_or_else(|e| Outcome::failed(&src.name(), KIND, e))
    };
    banks(src).into_iter().map(one).collect()
}

/// Imports each sound for the car the player picked for it.
pub fn import_picked(home: &Path, picked: &[(SoundFile, Target)], report: Report, cancel: &AtomicBool) -> Vec<Outcome> {
    let one = |(sound, target): &(SoundFile, Target)| {
        source::open(&sound.source)
            .and_then(|src| import(home, &*src, sound, target, &mut counter(report, cancel)))
            .unwrap_or_else(|e| Outcome::failed(sound.name(), KIND, e))
    };
    picked.iter().map(one).collect()
}

/// The car browser's row for `car`'s imported sound, with the way back to its own; nothing without one.
pub fn row(rows: &mut kit::Rows, home: &Path, car: &Car) {
    let Some(bank) = Target::of(car).and_then(|t| imported(home, &t.key)) else { return };
    rows.row("Sound", |ui| {
        let tip = "Delete the imported sound: the car plays its own again";
        if kit::link(ui, "Remove").on_hover_text(tip).clicked() {
            let dir = home.join(DIR).join(&car.key);
            if let Err(e) = fs::remove_dir_all(&dir) {
                eprintln!("launcher: {}: {e}", dir.display());
            }
        }
        let name = bank.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        ui.add(egui::Label::new(&name).truncate()).on_hover_text(&name);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::source::Fake;

    fn target(title: &str, folder: &str, bank: Option<&str>) -> Target {
        let key = crate::catalog::pack_key(folder);
        Target { key, title: title.into(), folder: folder.into(), bank: bank.map(str::to_owned) }
    }

    /// The bank of the download `name` holding `folder/bank`.
    fn sound(name: &str, bank: &str) -> SoundFile {
        let files = [format!("x/{bank}.bank"), format!("x/{bank}.strings.bank"), "x/readme.txt".into()];
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let found = banks(&Fake::new(name, false, &files));
        assert_eq!(found.len(), 1);
        found.into_iter().next().unwrap()
    }

    #[test]
    fn a_bank_needs_its_strings_bank_beside_it() {
        let found = |files: &[&str]| banks(&Fake::new("a.rar", false, files)).len();
        assert_eq!(found(&["a/x.bank", "a/X.Strings.bank", "a/y.BANK", "a/y.strings.bank"]), 2);
        assert_eq!(found(&["a/x.bank", "b/x.strings.bank"]), 0);
        assert_eq!(found(&["sfx/car.bank", "sfx/GUIDs.txt"]), 0, "an Assetto Corsa car's");
    }

    /// Real download names (Bitto69's) against car names: only a whole car name, or its own bank's, is clear.
    #[test]
    fn a_sound_goes_to_a_car_only_when_its_name_is_clear() {
        let cars = [
            target("Ford Fiesta R5", "Ford_Fiesta_R5_ngp6", Some("Fiesta_R5")),
            target("Peugeot 208 Rally4", "Peugeot_208_Rally4_ngp6", Some("Peugeot_208_Rally4")),
            target("Mitsubishi Lancer Evo IX N4", "Lancer Evo IX N4", Some("Lancer_Evo_IX_X")),
            target("Mitsubishi Lancer Evo X R4", "Lancer Evo X R4", Some("Lancer_Evo_IX_X")),
            target("Toyota GR Yaris Rally2", "Toyota GR Yaris Rally2", None),
        ];
        let car = |name: &str, bank: &str| fits(&sound(name, bank), &cars).map(|t| t.title.as_str());
        assert_eq!(car("Peugeot_208_Rally4_v1.0_bitto69.rar", "208_Rally4_B"), Some("Peugeot 208 Rally4"));
        assert_eq!(car("sounds.7z", "Fiesta_R5"), Some("Ford Fiesta R5"), "its own bank's name");
        assert_eq!(car("Ford Fiesta R5 - banks.7z", "x"), Some("Ford Fiesta R5"));
        assert_eq!(car("sounds.7z", "Lancer_Evo_IX_X"), None, "two cars' bank");
        assert_eq!(car("Ford_Fiesta_R5_mk2_v1.0.rar", "x"), None, "perhaps another car");
        assert_eq!(car("Yaris _Rally2_v.1.0_bitto69.7z", "x"), None);
        // The likeliest are offered first.
        let mut list = cars.to_vec();
        likeliest(&sound("Yaris _Rally2_v.1.0_bitto69.7z", "x"), &mut list);
        assert_eq!(list[0].title, "Toyota GR Yaris Rally2");
        list.extend([target("BMW M3 GR A", "m3", None), target("Peugeot 106 GrpA", "106", None)]);
        likeliest(&sound("106_GR_A_Bitto69_v1.0.rar", "106_GR_A_BITTO"), &mut list);
        assert_eq!(list[0].title, "Peugeot 106 GrpA");
    }

    /// The downloads of `RBR_FMOD_BANKS` (folders holding a bank each) through the Add: a clear one plays in its car, the
    /// others ask, the pick imports, another import replaces it, and a damaged bank is refused.
    #[test]
    fn community_banks_are_imported_for_their_cars() {
        let Some(root) = std::env::var_os("RBR_FMOD_BANKS") else {
            eprintln!("skipping: RBR_FMOD_BANKS not set");
            return;
        };
        let home = crate::test_dir("car-sounds");
        let cancel = AtomicBool::new(false);
        let cars = [target("Test Car", "Test Car", None)];
        let mut asked = Vec::new();
        for item in fs::read_dir(root).unwrap().flatten() {
            let outcomes = add(&home, &*source::open(&item.path()).unwrap(), &cars, &|_| {}, &cancel);
            for o in outcomes {
                let Some(Goto::Sound(sound)) = o.goto else { panic!("{}", o.line()) };
                asked.push(sound);
            }
        }
        assert!(asked.len() >= 2 && imported(&home, &cars[0].key).is_none());
        for sound in &asked[..2] {
            let outcomes = import_picked(&home, &[(sound.clone(), cars[0].clone())], &|_| {}, &cancel);
            assert!(outcomes[0].ok(), "{}", outcomes[0].line());
            let bank = imported(&home, &cars[0].key).unwrap();
            assert_eq!(bank.file_stem().unwrap().to_str(), Some(sound.name()));
            assert_eq!(fs::read_dir(bank.parent().unwrap()).unwrap().count(), 2);
        }
        // A clear name needs no pick.
        let bank = imported(&home, &cars[0].key).unwrap();
        let named = home.join("drop/Test_Car_v1.0");
        fs::create_dir_all(&named).unwrap();
        fs::copy(&bank, named.join("t.bank")).unwrap();
        fs::copy(bank.with_extension("strings.bank"), named.join("t.strings.bank")).unwrap();
        let add_named = || add(&home, &*source::open(&named).unwrap(), &cars, &|_| {}, &cancel);
        assert!(add_named()[0].ok());
        assert!(imported(&home, &cars[0].key).unwrap().ends_with("t.bank"));
        // A damaged one is refused, and the sound before stays.
        fs::write(named.join("t.bank"), b"RIFF").unwrap();
        assert!(add_named()[0].line().contains("can't be played"));
        assert!(imported(&home, &cars[0].key).is_some_and(|b| fs::metadata(b).unwrap().len() > 1000));
        // Nothing of the runs is left.
        assert_eq!(fs::read_dir(home.join(DIR)).unwrap().count(), 1);
        fs::remove_dir_all(&home).unwrap();
    }
}
