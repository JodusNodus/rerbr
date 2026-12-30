//! Car skins: the ones installed for a car, the one the player chose, and importing a downloaded skin (a `.zip`, `.7z`
//! or folder from RBR Skins Center and the like) by the car's Import skin…, or by the Add for the car it fits
//! (`content::kind::skin`).
//!
//! A skin is a folder of files that replace the model folder's by path: `textures/<name>.dds` and, for some, shader
//! settings (`rbr_formats::data::Data::with_skin`). A car's skins are the ones imported into the player's folder
//! (`skins/<car key>/<skin>/`) and, for a community car with its own model, the ones in the model's `skins` folder
//! (RSF's). Choosing one is ours and saved per car key (`car_skins` in the settings); RSF's `.rsfconfig` selection
//! (`car_pack::selected_skin`) stays the default until one is chosen, and is never written. A car whose model has a
//! `stock` skin calls its own textures Heritage (`paints`). Under the skin, when the cars wear their lamp pods: one
//! choice for all of them ([`Skins::pod_row`]).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rbr_formats::{car_pack, cars, rsf};
use rbr_lang::t;
use rbr_render::car::LightPod;

use crate::archive;
use crate::catalog::{Car, Physics};
use crate::content::source::{self, Source};
use crate::job::with_path;
use crate::job::{self, Counter, Job, Report, Temp};
use crate::kit;
use crate::pages::{combo, Choice, GOOD, WARN};

/// The folder in the player's folder with the imported skins, `skins/<car key>/<skin>/`.
pub const DIR: &str = "skins";
/// The choice that draws the model's own textures.
pub const ORIGINAL: &str = "none";
/// The skin that is the maker's plain colour, in the model of a car whose own textures are its heritage paint
/// (`docs/cars.md`).
const STOCK: &str = "stock";

type Fail = String;

/// An installed skin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skin {
    pub name: String,
    pub dir: PathBuf,
}

/// The model folder a skin dresses (`Cars\\<model>`): a pack car's model's, an archive car's own; none for a stand-in.
pub fn model_folder(car: &Car) -> Option<String> {
    let model = car.model.as_ref().ok().filter(|m| m.fallback.is_none())?;
    match &car.physics {
        Physics::Pack(_) | Physics::Spec(_) => Some(model.folder().to_owned()).filter(|f| !f.is_empty()),
        Physics::Archive => Some(car.name.clone()),
    }
}

/// The folder in the model's own folder with RSF's skins for a community car with its own model.
fn model_skins(car: &Car) -> Option<PathBuf> {
    if matches!(car.physics, Physics::Archive) {
        return None;
    }
    let root = car_pack::root_of(car.model_path.as_deref()?).ok()?;
    cars::resolve(&root, &format!("Cars\\{}\\skins", model_folder(car)?))
}

/// The model's own `Textures` folder, whose files a skin's replace by name: a pack car's under its model's root, an
/// archive car's under the game folder `game`.
pub fn textures_dir(car: &Car, game: &Path) -> Option<PathBuf> {
    let root = match &car.physics {
        Physics::Pack(_) | Physics::Spec(_) => car_pack::root_of(car.model_path.as_deref()?).ok()?,
        Physics::Archive => game.to_owned(),
    };
    cars::resolve(&root, &format!("Cars\\{}\\Textures", model_folder(car)?))
}

/// The folders in `dir`, by name.
fn skins_in(dir: &Path) -> Vec<Skin> {
    let Ok(read) = fs::read_dir(dir) else { return Vec::new() };
    read.flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Some(Skin { name: archive::safe_folder(e.file_name().to_str()?)?, dir: e.path() }))
        .collect()
}

/// Whether skins can dress the car: a stand-in model is another car's, so its skins are not offered.
pub fn dressable(car: &Car) -> bool {
    car.model.as_ref().is_ok_and(|model| model.fallback.is_none())
}

/// The skins installed for `car` under the player's folder `home`, by name: its imported ones, then the model's own
/// folder's, which a name already imported hides.
pub fn installed(home: &Path, car: &Car) -> Vec<Skin> {
    if !dressable(car) {
        return Vec::new();
    }
    let mut skins = skins_in(&home.join(DIR).join(&car.key));
    for skin in model_skins(car).map(|dir| skins_in(&dir)).unwrap_or_default() {
        if !skins.iter().any(|s| s.name.eq_ignore_ascii_case(&skin.name)) {
            skins.push(skin);
        }
    }
    skins.retain(|s| !s.name.eq_ignore_ascii_case(ORIGINAL));
    skins.sort_by_key(|s| s.name.to_lowercase());
    skins
}

/// Whether the model's own textures are a heritage paint: its `skins` hold [`STOCK`]. Not where RSF selects a skin.
fn heritage(car: &Car) -> bool {
    let Some(skins) = model_skins(car) else { return false };
    let selected = |root: PathBuf| car_pack::selected_skin(&root, &model_folder(car)?);
    skins_in(&skins).iter().any(|s| s.name.eq_ignore_ascii_case(STOCK))
        && car.model_path.as_deref().and_then(|path| car_pack::root_of(path).ok()).and_then(selected).is_none()
}

/// What the Skin row offers for `car` with `skins` installed: each choice as saved, and its name.
fn paints(car: &Car, skins: &[Skin]) -> Vec<(Option<String>, String)> {
    let heritage = heritage(car);
    let mut paints = match car.physics {
        _ if heritage => vec![(None, t!("cars.skin.heritage"))],
        Physics::Archive => vec![(None, t!("cars.skin.original"))],
        Physics::Pack(_) | Physics::Spec(_) => {
            vec![(None, t!("cars.skin.default")), (Some(ORIGINAL), t!("cars.skin.original_textures"))]
        }
    };
    let is_stock = |s: &&Skin| heritage && s.name.eq_ignore_ascii_case(STOCK);
    paints.extend(skins.iter().filter(is_stock).map(|s| (Some(s.name.as_str()), t!("cars.skin.stock"))));
    paints.extend(skins.iter().filter(|s| !is_stock(s)).map(|s| (Some(s.name.as_str()), s.name.as_str())));
    paints.into_iter().map(|(choice, name)| (choice.map(str::to_owned), name.to_owned())).collect()
}

/// The skin `chosen` (a saved choice) is for `car`, as the viewer's `--car-skin`: none when nothing is chosen or the
/// chosen skin is gone, which leaves RSF's selection.
pub fn choice(home: &Path, car: &Car, chosen: Option<&str>) -> Option<car_pack::Skin> {
    match chosen? {
        ORIGINAL => Some(car_pack::Skin::Original),
        name => installed(home, car).into_iter().find(|s| s.name == name).map(|s| car_pack::Skin::Dir(s.dir)),
    }
}

impl Choice for LightPod {
    const ALL: &[Self] = &LightPod::ALL;
    fn name(self) -> &'static str {
        LightPod::name(self)
    }
    fn label(self) -> &'static str {
        match self {
            LightPod::Auto => t!("cars.lamp_pod.dusk"),
            LightPod::On => t!("cars.lamp_pod.always"),
            LightPod::Off => t!("cars.lamp_pod.never"),
        }
    }
}

/// Whether `car`'s model has lamps to mount: an option of extra lamps or a pod with its lamps on (`rsf::night_options`).
fn has_pod(car: &Car) -> bool {
    car.model_path.as_deref().and_then(Path::parent).is_some_and(|model| !rsf::night_options(model).extras.is_empty())
}

/// The skins the player chose, the player's folder they are imported into, and the import running or its result.
#[derive(Default)]
pub struct Skins {
    /// The player's folder.
    home: PathBuf,
    /// The skin chosen for each car by its key (`ORIGINAL` is the model's own textures).
    pub chosen: BTreeMap<String, String>,
    /// When the cars wear their lamp pods (`viewer --light-pod`).
    pub light_pod: LightPod,
    /// The car the row was last asked for, by its key, and whether it has a pod.
    pod: Option<(String, bool)>,
    /// The import running: the car it is for and its skins' names.
    job: Option<(String, Job<Vec<String>>)>,
    status: Option<Result<String, String>>,
}

impl Skins {
    pub fn new(home: PathBuf, chosen: BTreeMap<String, String>) -> Skins {
        Skins { home, chosen, ..Skins::default() }
    }

    pub fn with_light_pod(self, light_pod: LightPod) -> Skins {
        Skins { light_pod, ..self }
    }

    /// The player's folder.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The skin `car` is drawn with, as the viewer's `--car-skin`: none leaves RSF's selection.
    pub fn choice(&self, car: &Car) -> Option<car_pack::Skin> {
        choice(&self.home, car, self.chosen.get(&car.key).map(String::as_str))
    }

    /// The choice saved for `car` when it is among `options`. One that is gone is the first, as are the original
    /// textures of a car whose first choice they are.
    fn offered(&self, car: &Car, options: &[Option<String>]) -> Option<String> {
        self.chosen.get(&car.key).filter(|name| options.iter().flatten().any(|o| o == *name)).cloned()
    }

    /// The skin rows of the car browser's facts panel: the skin of `car` with an Import button for a skin archive, and
    /// the import's progress or result. Nothing for a car without its own model.
    pub fn rows(&mut self, rows: &mut kit::Rows, car: &Car) {
        if !dressable(car) {
            return;
        }
        let (options, names): (Vec<_>, Vec<_>) = paints(car, &installed(&self.home, car)).into_iter().unzip();
        let mut picked = self.offered(car, &options);
        let label = |value| options.iter().position(|o| *o == value).map(|k| names[k].clone()).unwrap_or_default();
        rows.row(t!("cars.skin.label"), |ui| {
            let idle = self.job.is_none();
            let import = ui.add_enabled(idle, egui::Button::new(t!("cars.skin.import")));
            if import.on_hover_text(t!("cars.skin.import_tip")).clicked() {
                if let Some(path) = job::pick_file(t!("cars.skin.choose_archive")) {
                    self.start(PathBuf::from(path), &car.key);
                }
            }
            combo(ui, "car-skin", (ui.available_width() - 50.0).clamp(80.0, 120.0), &mut picked, &options, label);
        });
        match picked {
            Some(name) => self.chosen.insert(car.key.clone(), name),
            None => self.chosen.remove(&car.key),
        };
        let finished = self.job.as_mut().and_then(|(key, job)| Some((key.clone(), rows.full(|ui| job.ui(ui))?)));
        if let Some((key, result)) = finished {
            self.job = None;
            self.status = Some(result.map(|names| {
                let text = t!("cars.skin.imported", names = names.join(", "));
                self.chosen.extend(names.into_iter().next().map(|first| (key, first)));
                text
            }));
        }
        match &self.status {
            Some(Ok(text)) => rows.full(|ui| _ = ui.colored_label(GOOD, format!("✔ {text}"))),
            Some(Err(text)) => rows
                .full(|ui| _ = ui.add(egui::Label::new(egui::RichText::new(format!("⚠ {text}")).color(WARN)).wrap())),
            None => {}
        }
    }

    /// The Lamp pod row, for a car that has one.
    pub fn pod_row(&mut self, rows: &mut kit::Rows, car: &Car) {
        if self.pod.as_ref().is_none_or(|(key, _)| *key != car.key) {
            self.pod = Some((car.key.clone(), has_pod(car)));
        }
        if self.pod.as_ref().is_some_and(|(_, has)| *has) {
            let options = LightPod::ALL.map(|pod| (pod, pod.label()));
            rows.row(t!("cars.lamp_pod.label"), |ui| kit::segmented(ui, "light-pod", &mut self.light_pod, &options))
                .on_hover_text(t!("cars.lamp_pod.tip"));
        }
    }

    /// Imports `archive` (an archive or a folder) into the car `key`'s skins on a thread of its own.
    fn start(&mut self, archive: PathBuf, key: &str) {
        let dest = self.home.join(DIR).join(key);
        self.status = None;
        let job = move |report: Report<'_>, cancel: &_| import(&*source::open(&archive)?, &dest, report, cancel);
        self.job = Some((key.to_owned(), Job::start(job)));
    }
}

/// `chosen`'s skin saved by key: `key:skin|key:skin`'s pairs.
pub fn parse(names: Vec<String>) -> BTreeMap<String, String> {
    names.iter().filter_map(|n| n.split_once(':')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
}

/// The saved choices as the settings' `|` list, when any.
pub fn join(chosen: &BTreeMap<String, String>) -> Option<String> {
    (!chosen.is_empty()).then(|| chosen.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join("|"))
}

/// A skin's folder name from text that is not ours: no separators or the characters the settings and the platforms
/// keep for themselves.
pub fn clean(name: &str) -> String {
    let name: String = name.chars().map(|c| if "|:*?\"<>\\/".contains(c) { '_' } else { c }).collect();
    match archive::safe_folder(&name) {
        Some(name) if !name.eq_ignore_ascii_case(ORIGINAL) => name,
        _ => "skin".into(),
    }
}

/// The folders of an archive's file paths that hold a `textures` folder with files, the shallowest only: the folder
/// of a skin, whether the archive is the skin's own (`textures/`), a folder with it (`Skin/Textures/`) or a car's
/// (`Cars/<car>/Textures/`). Each is its path parts below the top.
fn skin_roots(files: &[&[String]]) -> Vec<Vec<String>> {
    let mut roots: Vec<Vec<String>> = files
        .iter()
        .filter_map(|parts| {
            let at = parts.iter().position(|p| p.eq_ignore_ascii_case("textures"))?;
            (at + 1 < parts.len()).then(|| parts[..at].to_vec())
        })
        .collect();
    let shallowest = roots.iter().map(Vec::len).min().unwrap_or(0);
    roots.retain(|r| r.len() == shallowest);
    roots.sort();
    roots.dedup();
    roots
}

/// The skins in `src` (an archive or a folder), as [`skin_roots`] finds them.
pub fn roots(src: &dyn Source) -> Vec<Vec<String>> {
    let parts: Vec<&[String]> = src.entries().iter().map(|e| e.path.as_slice()).collect();
    skin_roots(&parts)
}

/// Imports the skins of `src` (an archive or a folder) into `dest` (a car's folder in the skins folder): their names.
/// One skin takes the source's name; a source of several takes each folder's.
pub fn import(
    src: &dyn Source,
    dest: &Path,
    report: Report<'_>,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<Vec<String>, Fail> {
    let roots = roots(src);
    if roots.is_empty() {
        return Err(t!("cars.skin.no_textures", name = src.name()));
    }
    let stem = crate::content::stem(&src.name()).to_owned();
    let name_of = |root: &[String]| match (roots.len(), root.last()) {
        (1, _) | (_, None) => clean(&stem),
        (_, Some(last)) => clean(last),
    };
    let mut names: Vec<String> = roots.iter().map(|r| name_of(r)).collect();
    let entries = src.entries();
    let total = entries.iter().filter(|e| roots.iter().any(|r| e.path.starts_with(r))).map(|e| e.size).sum();
    let mut count = Counter { step: t!("cars.skin.importing"), done: 0, total, report, cancel };
    count.add(0)?;
    fs::create_dir_all(dest).map_err(with_path(dest))?;
    for (root, name) in roots.iter().zip(&names) {
        let wanted: Vec<(Vec<String>, Vec<String>)> = entries
            .iter()
            .filter(|e| e.path.starts_with(root))
            .map(|e| (e.path.clone(), e.path[root.len()..].to_vec()))
            .collect();
        let temp = Temp::create(dest, "importing")?;
        src.extract(&wanted, &temp.0, &mut |n| count.add(n))?;
        let skin = dest.join(name);
        if skin.exists() {
            fs::remove_dir_all(&skin).map_err(with_path(&skin))?;
        }
        fs::rename(&temp.0, &skin).map_err(with_path(&skin))?;
        // Renamed away: the temp folder's drop finds nothing to remove.
        drop(temp);
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::AtomicBool;

    fn zip(path: &Path, names: &[&str]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for name in names {
            zip.start_file(*name, options).unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn import_into(item: &Path, dest: &Path) -> Result<Vec<String>, Fail> {
        import(&*source::open(item)?, dest, &|_| {}, &AtomicBool::new(false))
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = skins_in(dir).into_iter().map(|s| s.name).collect();
        names.sort();
        names
    }

    #[test]
    fn a_skin_archive_takes_the_archives_name_in_any_layout() {
        let root = crate::test_dir("skin-import");
        let dest = root.join("skins").join("IMPREZA03");
        for (file, inside) in [
            ("Red Bull.zip", ["Textures/body.dds", "Textures/glass.dds", "readme.txt"]),
            ("Folder.zip", ["Folder/textures/body.dds", "Folder/textures/glass.dds", "Folder/readme.txt"]),
            ("Car.zip", ["Cars/IMPREZA03/Textures/body.dds", "Cars/IMPREZA03/Textures/glass.dds", "x/y.txt"]),
        ] {
            zip(&root.join(file), &inside);
            let skin = file.trim_end_matches(".zip");
            assert_eq!(import_into(&root.join(file), &dest).unwrap(), [skin]);
            assert!(
                dest.join(skin).join("Textures").join("body.dds").is_file()
                    || dest.join(skin).join("textures").join("body.dds").is_file()
            );
        }
        // An extracted skin's folder too.
        fs::create_dir_all(root.join("Loose/textures")).unwrap();
        fs::write(root.join("Loose/textures/body.dds"), "dds").unwrap();
        assert_eq!(import_into(&root.join("Loose"), &dest).unwrap(), ["Loose"]);
        assert_eq!(fs::read(dest.join("Loose/textures/body.dds")).unwrap(), b"dds");
        assert_eq!(names(&dest), ["Car", "Folder", "Loose", "Red Bull"]);
        // Importing again replaces the skin.
        zip(&root.join("Red Bull.zip"), &["textures/new.dds"]);
        import_into(&root.join("Red Bull.zip"), &dest).unwrap();
        assert_eq!(fs::read_dir(dest.join("Red Bull")).unwrap().count(), 1);
        assert_eq!(names(&dest).len(), 4);
        assert!(fs::read_dir(&dest).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with('.')));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_archive_of_several_skins_takes_each_folders_name() {
        let root = crate::test_dir("skin-several");
        zip(&root.join("Pack.zip"), &["Pack/Blue/textures/a.dds", "Pack/Red/Textures/a.dds", "Pack/readme.txt"]);
        assert_eq!(import_into(&root.join("Pack.zip"), &root.join("out")).unwrap(), ["Blue", "Red"]);
        let mut seven = sevenz_rust2::ArchiveWriter::create(root.join("Seven.7z")).unwrap();
        seven
            .push_archive_entry(sevenz_rust2::ArchiveEntry::new_file("textures/a.dds"), Some(b"dds".as_slice()))
            .unwrap();
        seven.finish().unwrap();
        assert_eq!(import_into(&root.join("Seven.7z"), &root.join("out")).unwrap(), ["Seven"]);
        assert_eq!(fs::read(root.join("out/Seven/textures/a.dds")).unwrap(), b"dds");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn what_is_not_a_skin_is_refused_and_leaves_nothing() {
        let root = crate::test_dir("skin-refused");
        zip(&root.join("None.zip"), &["readme.txt", "../textures/a.dds"]);
        let dest = root.join("out");
        assert!(import_into(&root.join("None.zip"), &dest).unwrap_err().contains("no textures folder"));
        fs::write(root.join("a.rar"), "Rar!").unwrap();
        assert!(import_into(&root.join("a.rar"), &dest).unwrap_err().contains("can't read it"));
        assert!(!dest.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn names_are_clean_and_the_choice_saves() {
        assert_eq!(clean("a|b:c"), "a_b_c");
        assert_eq!(clean(".."), "skin");
        assert_eq!(clean("None"), "skin");
        let chosen = parse(vec!["pack-evo:Red".into(), "IMPREZA03:none".into(), "bad".into()]);
        assert_eq!(join(&chosen).as_deref(), Some("IMPREZA03:none|pack-evo:Red"));
        assert_eq!(join(&BTreeMap::new()), None);
    }

    #[test]
    fn a_community_models_own_skins_are_offered_after_the_imported_ones() {
        let home = crate::test_dir("skin-model");
        let root = crate::test_dir("skin-model-root");
        for dir in
            [home.join(DIR).join("pack-x").join("Red"), root.join("Cars/x/skins/red"), root.join("Cars/x/skins/Blue")]
        {
            fs::create_dir_all(dir).unwrap();
        }
        let car = Car {
            key: "pack-x".into(),
            physics: Physics::Pack(PathBuf::from("/pack")),
            model: Ok(car_pack::Model { entry: car_pack::model_entry("x", "x"), fallback: None }),
            model_path: Some(root.join("Cars/x/x.sgc")),
            ..Car::default()
        };
        let skins = installed(&home, &car);
        assert_eq!(skins.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Blue", "Red"]);
        assert_eq!(skins[1].dir, home.join(DIR).join("pack-x").join("Red"));
        fs::remove_dir_all(&home).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_car_with_a_stock_skin_wears_heritage_paint_of_its_own() {
        let home = crate::test_dir("skin-paints");
        let root = crate::test_dir("skin-paints-root");
        let skins = root.join("Cars/x/skins");
        fs::create_dir_all(skins.join("Blue")).unwrap();
        let car = Car {
            key: "x".into(),
            physics: Physics::Spec(PathBuf::from("/car.json")),
            model: Ok(car_pack::Model { entry: car_pack::model_entry("x", "x"), fallback: None }),
            model_path: Some(root.join("Cars/x/x.sgc")),
            ..Car::default()
        };
        // What the row shows for each saved choice, and all it offers.
        let shown = |saved: Option<&str>| {
            let chosen = saved.map(|s| ("x".to_owned(), s.to_owned())).into_iter().collect();
            let (options, names): (Vec<_>, Vec<_>) = paints(&car, &installed(&home, &car)).into_iter().unzip();
            let picked = Skins::new(home.clone(), chosen).offered(&car, &options);
            (names[options.iter().position(|o| *o == picked).unwrap()].clone(), names.join(", "))
        };
        let offered = "Default, Original textures, Blue";
        assert_eq!(shown(None), ("Default".into(), offered.into()));
        assert_eq!(shown(Some(ORIGINAL)), ("Original textures".into(), offered.into()));
        assert_eq!(shown(Some("Blue")), ("Blue".into(), offered.into()));

        fs::create_dir_all(skins.join("stock")).unwrap();
        let offered = "Heritage, Stock, Blue";
        assert_eq!(shown(None), ("Heritage".into(), offered.into()));
        assert_eq!(shown(Some(ORIGINAL)), ("Heritage".into(), offered.into()));
        // The skin earlier models had their heritage paint in.
        assert_eq!(shown(Some("heritage")), ("Heritage".into(), offered.into()));
        assert_eq!(shown(Some("stock")), ("Stock".into(), offered.into()));
        assert_eq!(shown(Some("Blue")), ("Blue".into(), offered.into()));

        fs::write(root.join("Cars/x/.rsfconfig"), "[skin]\nfolder=Blue\n").unwrap();
        assert_eq!(shown(None), ("Default".into(), "Default, Original textures, Blue, stock".into()));
        fs::remove_dir_all(&home).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_car_has_a_lamp_pod_when_its_model_has_an_option_that_mounts_lamps() {
        let root = crate::test_dir("skin-pod");
        let car = Car { model_path: Some(root.join("x.sgc")), ..Car::default() };
        let option = |folder: &str, name: &str, state: &str| {
            let dir = root.join("carparts").join(folder);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("metadata.ini"), format!("[rsf_info]\nname={name}\nstate={state}\n")).unwrap();
        };
        option("headlights_on", "Headlights", "On");
        assert!(!has_pod(&car));
        option("extralights_no", "Extralights", "Not mounted");
        assert!(!has_pod(&car));
        option("extralights_on", "Extralights", "Mounted, on");
        assert!(has_pod(&car));
        assert!(!has_pod(&Car::default()));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_stand_in_model_offers_no_skins() {
        let home = crate::test_dir("skin-stand-in");
        fs::create_dir_all(home.join(DIR).join("pack-x").join("Red")).unwrap();
        let mut car = Car { key: "pack-x".into(), ..Car::default() };
        assert!(installed(&home, &car).is_empty());
        car.model = Ok(car_pack::Model { entry: car_pack::model_entry("x", "x"), fallback: None });
        assert_eq!(installed(&home, &car).len(), 1);
        assert_eq!(
            choice(&home, &car, Some("Red")),
            Some(car_pack::Skin::Dir(home.join(DIR).join("pack-x").join("Red")))
        );
        assert_eq!(choice(&home, &car, Some(ORIGINAL)), Some(car_pack::Skin::Original));
        assert_eq!(choice(&home, &car, Some("Gone")), None);
        assert_eq!(choice(&home, &car, None), None);
        car.model = Ok(car_pack::Model { entry: car_pack::model_entry("x", "x"), fallback: Some("why".into()) });
        assert!(installed(&home, &car).is_empty());
        fs::remove_dir_all(&home).unwrap();
    }
}
