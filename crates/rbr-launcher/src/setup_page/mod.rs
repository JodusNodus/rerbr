//! Car setup uses the selected car spec and model. Both editors share the picker and actions in [`header`].
//! Each physics has its own setups: Physical edits core values in JSON ([`physical`]). NGP opens a setup (or the default),
//! edits its values grouped by area, within the car options' ranges and by the game's steps (`rbr_gameplay::setup`),
//! and saves them in the game's `Setups/*.lsp` format. The areas are picked on a map of the car (`board`), each
//! value is drawn against a comparison the player picks (`values`, `editor`), and the areas' diagrams (`charts`)
//! show what the values do. The Drive page picks the one to drive with
//! ([`SetupPage::choice_ui`]), kept per car, surface and physics model ([`SetupChoices`]).
//!
//! Ours are `setups/<car>/<surface>_<name>.lsp` in the player's folder for every car (`<car>`: a pack car's
//! pack, a spec car's `vehicles/` folder, an archive car's physics folder), named as RSF names its own. A spec car's
//! defaults and ranges are the files of its `ngp` namespace ([`spec_setup`]), so it has this page and these setups as a pack car
//! does; one with no namespace has the error instead. Listed beside them, read only: a pack car's
//! setups of the RSF install (its `SavedGames/<pack>/` and the ones it ships in `rsfdata/setups/<pack>/`) and ours of
//! earlier versions ([`Folders`]); the 1.02 install's `Physics/<car>/Setups/` are not read (made for 1.02's car
//! ranges, not NGP's). Start
//! writes the chosen values to `setup-current.lsp` in the player's folder and passes it to `rbr-standalone --setup`,
//! unless they are the default; the drive's replay keeps its own copy (`rbr_recording::replay::setup_path`).
//!
//! The game's three save slots per car (`CSetupSaveSlotButtonUI`, `SavedGames/<car>slot<n>_<name>.lsp`,
//! `rbr_formats::saves::setup_slots`) are not offered; earlier versions' slot files are among the read-only ones. The
//! championship offers the stage's default, the current setup or a saved one before each stage
//! (`CSeasonChooseSetupUI`, [`SetupPage::choose`]).

mod board;
mod charts;
mod editor;
mod figures;
mod header;
mod physical;
mod values;

use std::path::{Path, PathBuf};

use charts::DIFF;
use egui::{vec2, Align, ComboBox, Frame, Layout, Margin, RichText, Ui};
use rbr_formats::saves::{is_file_name_part, setup_slots, write_atomic, DIR as SAVES};
use rbr_gameplay::setup::{Area, Bounds, CarSetup, SeasonSetup, Setup, Spec, CAR_FOLDERS};
use rbr_input::ffb::surface_label;
use rbr_lang::t;

use crate::catalog::{self, Car};
use crate::pages::WARN;
use crate::settings::SetupChoices;
use crate::{kit, theme};

/// The widths of the categories and of the changes beside the editor.
const LEFT: f32 = 240.0;
const RIGHT: f32 = 260.0;

/// Below this page width the categories, the editor and the changes stack, each full width, instead of standing
/// side by side: the panes beside an editor the area's rows still fit in.
const STACKED_AT: f32 = LEFT + RIGHT + 500.0;

/// The defaults and ranges of the NGP car pack at `path` on `surface`.
fn pack_setup(path: &Path, surface: &str) -> Result<CarSetup, String> {
    let pack = rbr_formats::car_pack::Pack::open(path)?;
    let text = |name: String| pack.read(&name).map(|b| String::from_utf8_lossy(&b).into_owned());
    CarSetup::parse(&text(format!("setups/d_{surface}.lsp"))?, &text(format!("r_{surface}.lsp"))?)
}

/// The defaults and ranges of the NGP setup of the spec car at `path` on `surface` (a car with no `ngp` namespace has
/// none, and only the Physical page, which needs none, lists it): the files of its `ngp` namespace, filled from the
/// core and read as a pack's are (`setups/d_<surface>.lsp`, `r_<surface>.lsp`).
fn spec_setup(path: &Path, surface: &str) -> Result<CarSetup, String> {
    let car = rbr_ngp_car::read_car(path)?;
    if !car.namespaces.contains_key(rbr_ngp_car::NAMESPACE) {
        return Err(t!("setup.no_ngp").into());
    }
    let files = rbr_ngp_car::export(&car)?;
    let text = |name: String| {
        let file = files
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(&name))
            .ok_or_else(|| t!("setup.car_lacks", file = name))?;
        Ok::<_, String>(String::from_utf8_lossy(&file.bytes).into_owned())
    };
    CarSetup::parse(&text(format!("setups/d_{surface}.lsp"))?, &text(format!("r_{surface}.lsp"))?)
}

/// The spec of the car pack at `path`, as the physical car reads it (`rbr_ngp_car::import`).
fn pack_spec(path: &Path) -> Result<rbr_car_spec::car::Car, String> {
    let pack = rbr_formats::car_pack::Pack::open(path)?;
    let name = pack.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let files: Vec<rbr_ngp_car::PackFile> =
        pack.files()?.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect();
    Ok(rbr_ngp_car::import(&name, &files).map_err(|e| format!("{}: {e}", path.display()))?.car)
}

/// The setups' surfaces by the map's surface (`catalog::Map::surface`), as the files name them.
pub const SURFACES: [&str; 3] = ["gravel", "tarmac", "snow"];

/// Where a listed setup is from. Ours are saved and deleted here; the others are only read: the ones the car itself brings
/// (a spec's setups beside its defaults, on the Physical page; they have no file), ours from earlier versions
/// (see [`Folders`]), the game's save slots, and the RSF install's (its players' `SavedGames/<pack>/` and the ones it
/// ships in `rsfdata/setups/<pack>/`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Own,
    Car,
    Earlier,
    Slot,
    Rsf,
    RsfShipped,
}

impl Source {
    /// How a list names the source after the setup's name; ours have none.
    pub fn tag(self) -> &'static str {
        match self {
            Source::Own => "",
            Source::Car => t!("setup.source.built_in"),
            Source::Earlier => t!("setup.source.earlier"),
            Source::Slot => t!("setup.source.game_slot"),
            Source::Rsf => "RSF",
            Source::RsfShipped => t!("setup.source.rsf_shipped"),
        }
    }
}

/// A saved setup of the car, listed for a stage's surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    /// The surface it was saved for when that is not the stage's; `None` for the stage's or an unknown one.
    pub away: Option<&'static str>,
    /// The name, with `<surface>/` when away.
    pub id: String,
    pub source: Source,
    path: PathBuf,
}

impl Profile {
    pub fn label(&self) -> String {
        let source = Some(self.source.tag()).filter(|t| !t.is_empty());
        let tags: Vec<&str> = self.away.map(surface_label).into_iter().chain(source).collect();
        if tags.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, tags.join(", "))
        }
    }

    fn editable(&self) -> bool {
        self.source == Source::Own && self.away.is_none()
    }

    /// The setup file's text (a slot file's, `setup_slots::text`).
    fn text(&self) -> Result<String, String> {
        let bytes = std::fs::read(&self.path).map_err(|e| format!("{}: {e}", self.path.display()))?;
        Ok(match self.source {
            Source::Slot => setup_slots::text(&bytes),
            _ => String::from_utf8_lossy(&bytes).into_owned(),
        })
    }
}

/// Our setups' folder in the player's folder: `setups/<car>/<surface>_<name>.lsp` for every car, named as RSF names
/// them (so a file copies into the install's `SavedGames/<pack>/` as it is); Physical's are `.json`.
const SETUPS: &str = "setups";

/// A folder of setup files, and whether their names start with the surface (`<surface>_<name>.lsp`, RSF's and ours;
/// RSF's `<id>_d_<surface>.lsp` copies of the defaults don't match).
#[derive(Debug)]
struct Dir {
    source: Source,
    path: PathBuf,
    by_surface: bool,
}

/// The folders a car's setups are in: ours in [`SETUPS`], then the read-only ones. A pack car's: the install's
/// `SavedGames/<pack>/` and `rsfdata/setups/<pack>/`. Then ours of earlier versions, named as the player typed: a
/// archive car's `Physics/<car>/Setups/`, a pack car's
/// `SavedGames/<pack>/` and `Physics/<key>/Setups/` under its setup keys (`Car::setup_keys`: its own, then slot 5's),
/// and last the game's save slots of the keys in our `SavedGames/` (`<key>slot<n>_<name>.lsp`). Physical's are in ours
/// alone.
#[derive(Debug, Default)]
struct Folders {
    dirs: Vec<Dir>,
    keys: Vec<String>,
    /// The physics' setup files: `.lsp` for NGP, `.json` for Physical.
    extension: &'static str,
}

impl Folders {
    fn of(here: &Path, rsf: &Path, car: &Car, physical: bool) -> Folders {
        let Some(folder) = car_folder(car) else {
            return Folders::default();
        };
        let keys = car.setup_keys();
        let dir = |source, path, by_surface| Dir { source, path, by_surface };
        // Our earlier `Physics/<car>/Setups/` of a setup key.
        let physics = |key: &String| {
            let folder = match key.parse::<usize>() {
                Ok(n) => CAR_FOLDERS.get(n)?.to_string(),
                Err(_) => format!("Physics/{key}/"),
            };
            Some(here.join(folder).join("Setups"))
        };
        let mut dirs = vec![dir(Source::Own, here.join(SETUPS).join(&folder), true)];
        if physical {
            return Folders { dirs, keys, extension: ".json" };
        }
        if matches!(car.physics, catalog::Physics::Pack(_)) {
            dirs.push(dir(Source::Rsf, rsf.join(SAVES).join(&folder), true));
            dirs.push(dir(Source::RsfShipped, rsf.join("rsfdata/setups").join(&folder), true));
            dirs.push(dir(Source::Earlier, here.join(SAVES).join(&folder), true));
        }
        dirs.extend(keys.iter().filter_map(physics).map(|p| dir(Source::Earlier, p, false)));
        dirs.push(dir(Source::Slot, here.join(SAVES), false));
        Folders { dirs, keys, extension: ".lsp" }
    }

    /// Our file of setup `name` on `surface`.
    fn file(&self, surface: &str, name: &str) -> Option<PathBuf> {
        Some(self.dirs.first()?.path.join(format!("{surface}_{name}{}", self.extension)))
    }

    /// The surface (`None` when its name has none) and the name of the setup a file named `file` in `dir` is.
    fn name_of(&self, dir: &Dir, file: &str) -> Option<(Option<&'static str>, String)> {
        if dir.source == Source::Slot {
            let (key, _, name) = setup_slots::parse_name(file)?;
            return self.keys.contains(&key).then_some((None, name));
        }
        let stem = strip_suffix_ignore_case(file, self.extension)?;
        if !dir.by_surface {
            return Some((None, stem.to_owned()));
        }
        SURFACES.into_iter().find_map(|s| Some((Some(s), strip_prefix_ignore_case(stem, &format!("{s}_"))?.to_owned())))
    }

    /// Every setup of the car, listed for a stage on `surface`: the surface's first, then the other surfaces', then
    /// those of no known surface; within each, ours first, then each other folder's, by name. A setup is listed once,
    /// from the first folder that has it.
    fn scan(&self, surface: &str) -> Vec<Profile> {
        // Each setup with its group: 0 the surface's, 1 another surface's (by `SURFACES`), 2 of no known surface.
        let group = |on: Option<&str>| match on {
            Some(s) if s == surface => 0,
            Some(s) => 1 + SURFACES.iter().position(|x| *x == s).unwrap_or(0),
            None => SURFACES.len() + 1,
        };
        let mut found: Vec<(usize, Profile)> = Vec::new();
        for dir in &self.dirs {
            let Ok(entries) = std::fs::read_dir(&dir.path) else { continue };
            let mut here: Vec<(usize, Profile)> = entries
                .filter_map(|e| {
                    let path = e.ok()?.path();
                    let (on, name) = self.name_of(dir, path.file_name()?.to_str()?)?;
                    let away = on.filter(|s| *s != surface);
                    let id = away.map_or_else(|| name.clone(), |s| format!("{s}/{name}"));
                    let profile = Profile { name, away, id, source: dir.source, path };
                    (!profile.name.is_empty() && profile.path.is_file()).then_some((group(on), profile))
                })
                .filter(|(_, p)| !found.iter().any(|(_, q)| q.id.eq_ignore_ascii_case(&p.id)))
                .collect();
            here.sort_by_key(|(group, p)| (*group, p.name.to_lowercase()));
            here.dedup_by(|b, a| a.1.id.eq_ignore_ascii_case(&b.1.id));
            found.extend(here);
        }
        found.sort_by_key(|(group, _)| *group);
        found.into_iter().map(|(_, p)| p).collect()
    }
}

/// The folder a car's setups are kept under: a pack car's pack name, as RSF's own folders name it; a spec
/// car's `vehicles/` folder name (`setups/<id>/`); an archive car's physics folder (`c_xsara`).
fn car_folder(car: &Car) -> Option<String> {
    match &car.physics {
        catalog::Physics::Pack(pack) => pack_folder(pack),
        catalog::Physics::Spec(spec) => spec.parent()?.file_name()?.to_str().map(str::to_owned),
        catalog::Physics::Archive => {
            let folder = CAR_FOLDERS.get(car.slot as usize)?.trim_end_matches('/');
            Some(folder.rsplit('/').next()?.to_owned())
        }
    }
}

/// RSF's folder for a setup of the car pack at `pack` (`rsfdata/cars/<pack>` or `<pack>.zip`): the pack's name.
fn pack_folder(pack: &Path) -> Option<String> {
    let name = pack.file_name()?.to_str()?;
    Some(strip_suffix_ignore_case(name, ".zip").unwrap_or(name).to_owned())
}

fn strip_suffix_ignore_case<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    let at = s.len().checked_sub(suffix.len())?;
    (s.is_char_boundary(at) && s[at..].eq_ignore_ascii_case(suffix)).then(|| &s[..at])
}

fn strip_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let at = prefix.len();
    (s.len() >= at && s.is_char_boundary(at) && s[..at].eq_ignore_ascii_case(prefix)).then(|| &s[at..])
}

/// In-session edits belong to one car, spec and editor. Only Save writes them to disk.
struct Draft {
    opened: Option<String>,
    values: Edits,
}

enum Edits {
    Ngp(Box<Setup>),
    Physical(rbr_car_spec::car::Setup),
}

/// The page's state for one car and surface.
pub struct SetupPage {
    /// The car (`[CarNN]`) and surface the setup is for, and the car's name.
    key: Option<(String, &'static str)>,
    car_name: String,
    drafts: std::collections::HashMap<(String, &'static str, bool), Draft>,
    car: Result<CarSetup, String>,
    /// The car's values: their specs and ranges (`values::fields`).
    fields: Vec<values::Field>,
    folders: Folders,
    profiles: Vec<Profile>,
    /// The setup each car drives with on each surface, the Drive page's choice.
    pub choices: SetupChoices,
    /// The remembered file failed to load. Keep the choice for retry and show the actual default.
    load_error: Option<String>,
    /// The values Start drives with: the chosen setup's, or a championship's (`choose`, `season`).
    pub setup: Setup,
    season: bool,
    /// The editor: the setup it opened (`None` the default), its values as opened and as edited, and the name it
    /// saves under.
    opened: Option<String>,
    opened_values: Setup,
    draft: Setup,
    /// The name field of Save as…, shown while `naming`.
    name: String,
    naming: bool,
    confirm_delete: bool,
    /// What the editor's values are compared with, and its values.
    compare: Compare,
    base: Setup,
    /// By `values::WHEEL_AREAS`, front and rear: whether the left and right wheels are set together.
    linked: [[bool; 2]; 4],
    area: Area,
    map: usize,
    status: String,
    /// The status tells of a save, which the next change makes old.
    status_saved: bool,
    /// The Physical profile's page (`physical`): the car's values by core path; none on the NGP profiles.
    phys: Option<physical::Page>,
    /// Why Test drive cannot start, set by the launcher each frame, and whether it was clicked.
    pub test_blocker: Option<String>,
    pub test_clicked: bool,
}

/// The values Start drives with, kept while a test drive takes the editor's ([`SetupPage::drive_draft`]).
pub struct Driven {
    setup: Setup,
    physical: Option<rbr_car_spec::car::Setup>,
}

impl SetupPage {
    pub fn new(choices: SetupChoices) -> SetupPage {
        SetupPage {
            key: None,
            car_name: String::new(),
            drafts: Default::default(),
            car: Err(String::new()),
            fields: Vec::new(),
            folders: Folders::default(),
            profiles: Vec::new(),
            choices,
            load_error: None,
            setup: Setup::default(),
            season: false,
            opened: None,
            opened_values: Setup::default(),
            draft: Setup::default(),
            name: String::new(),
            naming: false,
            confirm_delete: false,
            compare: Compare::Default,
            base: Setup::default(),
            linked: [[true; 2]; 4],
            area: Area::Tyres,
            map: 0,
            status: String::new(),
            status_saved: false,
            phys: None,
            test_blocker: None,
            test_clicked: false,
        }
    }

    /// Loads the car's defaults and ranges when the car or surface changes, then the setup chosen for them, which
    /// the editor opens. A pack car's come from its pack (`setups/d_<surface>.lsp`, `r_<surface>.lsp`), as the game
    /// reads them once RSF has copied the pack into the slot; its saved setups are RSF's per pack and its game slots
    /// the slot's. A spec car's come from the files of its `ngp` namespace ([`spec_setup`]), its saved setups
    /// are in its `vehicles/` folder's name. An archive slot's come from NGP's `physics.rbz` (`archive`), which has the NGP car installed in it.
    pub fn select(
        &mut self,
        here: &Path,
        rsf: &Path,
        car: &Car,
        archive: &Path,
        surface: &'static str,
        physical: bool,
    ) {
        if self.key == Some((car.key.clone(), surface)) && self.car_name == car.name && self.phys.is_some() == physical
        {
            return;
        }
        if let Some((key, old_surface)) = self.key.as_ref().filter(|_| self.changed()) {
            let values = match &self.phys {
                Some(page) => Edits::Physical(page.draft.clone()),
                None => Edits::Ngp(Box::new(self.draft)),
            };
            let draft = Draft { opened: self.opened.clone(), values };
            self.drafts.insert((key.clone(), old_surface, self.phys.is_some()), draft);
        }
        self.key = Some((car.key.clone(), surface));
        self.car_name = car.name.clone();
        self.car = match &car.physics {
            catalog::Physics::Pack(pack) => match &car.model {
                Ok(_) => pack_setup(pack, surface),
                Err(e) => Err(e.clone()),
            },
            catalog::Physics::Spec(spec) => spec_setup(spec, surface),
            catalog::Physics::Archive => CarSetup::load_in(archive, car.slot as usize, surface),
        };
        self.fields = values::fields(self.car.as_ref().map_or(&[][..], |c| &c.ranges));
        self.folders = Folders::of(here, rsf, car, physical);
        self.phys = physical.then(|| physical::Page::new(car, archive, surface));
        if matches!(self.compare, Compare::Saved(_)) {
            self.compare = Compare::Default;
        }
        // The first diff map of a diff the car has (its torque not fixed at 0).
        let torques = ["CenterDiffMaxTorque", "CenterDiffMaxTorque", "FrontDiffMaxTorque", "RearDiffMaxTorque"];
        let fitted = |key: &str| values::find(&self.fields, key).is_some_and(|i| self.fields[i].range.max > 0.0);
        self.map = torques.iter().position(|k| fitted(k)).unwrap_or(0);
        self.profiles = self.listed(surface);
        self.say(String::new());
        self.drive_chosen();
        let chosen = self.chosen().map(str::to_owned);
        self.open(chosen.as_deref());
        if self.unavailable().is_none() {
            if let Some(draft) = self.drafts.remove(&(car.key.clone(), surface, physical)) {
                if draft.opened != self.opened {
                    // A missing file leaves a recoverable draft on the default, with Save as… only.
                    self.open(None);
                    self.open(draft.opened.as_deref());
                }
                match (draft.values, &mut self.phys) {
                    (Edits::Ngp(values), None) => {
                        self.draft = *values;
                        self.linked = editor::linked_for(&self.draft, &self.fields);
                    }
                    (Edits::Physical(values), Some(page)) => page.draft = values,
                    _ => unreachable!("drafts are keyed by editor"),
                }
            }
        }
    }

    fn say(&mut self, status: String) {
        (self.status, self.status_saved) = (status, false);
    }

    /// Shows `area` (`--screenshot`).
    pub fn show_area(&mut self, area: Area) {
        self.area = area;
    }

    /// Steps some values away from the opened setup's (`--screenshot`), so the captures show differences.
    pub fn screenshot_changes(&mut self) {
        let fields = &self.fields;
        values::edit(&mut self.draft, &self.base, |now, _| {
            for (i, field) in fields.iter().enumerate() {
                let (key, index) = (field.spec.key.as_str(), field.spec.index);
                let knot = key.strip_prefix("FrontDiffThrottle_").and_then(|n| n.parse::<usize>().ok());
                let steps = match key {
                    "SpringStiffness" | "DampingBump" | "DampingRebound" | "WheelAxisInclination"
                        if index < Some(2) =>
                    {
                        3
                    }
                    "Pressure" if index == Some(2) => 2,
                    "FrontRollBarStiffness" | "MaxBrakePressureFront" => 1,
                    _ if knot.is_some_and(|n| n >= 4) => 25,
                    _ => 0,
                };
                now[i] = (0..steps).fold(now[i], |v, _| field.range.up(v));
            }
        });
        self.map = 2;
    }

    fn surface(&self) -> &'static str {
        self.key.as_ref().map_or("", |(_, s)| s)
    }

    fn default_values(&self) -> Setup {
        self.car.as_ref().map_or_else(|_| Setup::default(), |c| c.default)
    }

    fn remembered(&self) -> Option<&str> {
        let picks = if self.phys.is_some() { &self.choices.physical } else { &self.choices.ngp };
        picks.of(&self.car_name, self.surface())
    }

    /// The effective choice. A failed read must never leave the old car's draft in the editor.
    pub fn chosen(&self) -> Option<&str> {
        if self.load_error.is_some() {
            None
        } else {
            self.remembered()
        }
    }

    fn remember(&mut self, name: Option<&str>) {
        let surface = self.surface();
        let picks = if self.phys.is_some() { &mut self.choices.physical } else { &mut self.choices.ngp };
        picks.set(&self.car_name, surface, name);
    }

    /// Reads the saved setup `name` over the car's defaults.
    fn read(&self, name: &str) -> Result<Setup, String> {
        let car = self.car.as_ref().map_err(|e| e.clone())?;
        Setup::from_text(&car.default, &self.text(name)?)
    }

    fn text(&self, name: &str) -> Result<String, String> {
        self.profiles.iter().find(|p| p.id == name).ok_or_else(|| t!("setup.not_found", name = name))?.text()
    }

    /// The setups listed for a stage on `surface`: the car's own on the Physical page, then the saved ones
    /// ([`Folders::scan`]). A saved one takes the place of the car's of its name.
    fn listed(&self, surface: &str) -> Vec<Profile> {
        let saved = self.folders.scan(surface);
        let model = self.phys.as_ref().and_then(|page| page.model.as_ref().ok());
        let built_in = model.into_iter().flat_map(|m| m.built_in(surface)).map(|name| Profile {
            name: name.clone(),
            away: None,
            id: name.clone(),
            source: Source::Car,
            path: PathBuf::new(),
        });
        let mut all: Vec<Profile> =
            built_in.filter(|p| !saved.iter().any(|s| s.id.eq_ignore_ascii_case(&p.id))).collect();
        all.extend(saved);
        all
    }

    /// The names of the car's setups on the map surface `surface` (`catalog::Map::surface`).
    pub fn saved_names(&self, surface: u32) -> Vec<(String, String)> {
        let surface = SURFACES.get(surface as usize).copied().unwrap_or(SURFACES[0]);
        self.listed(surface).into_iter().map(|p| (p.id.clone(), p.label())).collect()
    }

    /// Makes the values Start drives with the chosen setup's (the default when it is gone).
    pub fn drive_chosen(&mut self) {
        self.season = false;
        self.load_error = None;
        let Some(name) = self.remembered() else {
            self.use_default();
            return;
        };
        let result = if self.phys.is_some() {
            self.read_physical(name).map(|values| {
                if let Some(page) = &mut self.phys {
                    page.drive = Some(values);
                }
            })
        } else {
            self.read(name).map(|values| self.setup = values)
        };
        if let Err(e) = result {
            self.use_default();
            self.load_error = Some(e);
        }
    }

    fn use_default(&mut self) {
        if let Some(page) = &mut self.phys {
            page.drive = None;
        } else {
            self.setup = self.default_values();
        }
    }

    /// Makes `name` (`None` the default) the setup the car drives with on the surface.
    pub fn drive_with(&mut self, name: Option<&str>) {
        self.say(String::new());
        self.remember(name);
        self.drive_chosen();
    }

    /// Makes the editor's values, saved or not, the ones a launch takes; what they were, for
    /// [`SetupPage::restore_driven`].
    pub fn drive_draft(&mut self) -> Driven {
        let setup = std::mem::replace(&mut self.setup, self.draft);
        let physical = self.phys.as_mut().and_then(|page| page.drive.replace(page.draft.clone()));
        Driven { setup, physical }
    }

    pub fn restore_driven(&mut self, driven: Driven) {
        self.setup = driven.setup;
        if let Some(page) = &mut self.phys {
            page.drive = driven.physical;
        }
    }

    /// Re-read before starting. If the file disappeared since the player chose it, let them
    /// see the warning and the switch to default before they start.
    pub fn prepare_start(&mut self) -> Result<(), String> {
        let warned = self.load_error.is_some();
        if warned {
            self.profiles = self.listed(self.surface());
        }
        self.drive_chosen();
        if let Some(e) = self.load_error.as_ref().filter(|_| !warned) {
            return Err(t!("setup.start_unavailable", error = e));
        }
        Ok(())
    }

    /// Opens saved setup `name` (`None` the default) in the editor.
    fn open(&mut self, name: Option<&str>) {
        if self.phys.is_some() {
            return self.open_physical(name);
        }
        let values = match name {
            Some(n) => match self.read(n) {
                Ok(values) => values,
                Err(e) => {
                    self.say(e);
                    return;
                }
            },
            None => self.default_values(),
        };
        self.name.clear();
        self.naming = false;
        self.opened = name.map(str::to_owned);
        self.opened_values = values;
        self.draft = values;
        self.confirm_delete = false;
        self.linked = editor::linked_for(&values, &self.fields);
        self.rebase();
    }

    /// The setup file to start with: the values Start drives with, unless they are the default (none then).
    pub fn current_file(&self, here: &Path) -> Result<Option<PathBuf>, String> {
        if let Some(page) = &self.phys {
            return page.current_file(here);
        }
        let car = self.car.as_ref().map_err(|e| e.clone())?;
        if self.setup == car.default {
            return Ok(None);
        }
        let path = here.join("setup-current.lsp");
        write_atomic(&path, self.setup.to_text().as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Some(path))
    }

    /// The current setup's `MaxSteeringLock`, when the car's setups loaded; on the Physical page the lock of the spec
    /// setup Start drives with (the NGP setup is not loaded there).
    pub fn steering_lock(&self) -> Option<f32> {
        if self.phys.is_some() {
            return self.physical_steering_lock();
        }
        self.car.as_ref().ok().map(|_| self.setup.steering_lock)
    }

    /// Makes the setup of `CSeasonChooseSetupUI`'s row `choice` the one Start drives with.
    pub fn choose(&mut self, choice: &SeasonSetup) -> Result<(), String> {
        if self.phys.is_some() {
            return self.choose_physical(choice);
        }
        let car = self.car.as_ref().map_err(|_| "no setup for this car".to_owned())?;
        let text = match choice {
            SeasonSetup::Saved(name) => Some(self.text(name)?),
            _ => None,
        };
        self.setup = choice.setup(&car.default, &self.setup, text.as_deref())?;
        self.season = true;
        Ok(())
    }

    fn unavailable(&self) -> Option<&String> {
        match &self.phys {
            Some(page) => page.model.as_ref().err(),
            None => self.car.as_ref().err(),
        }
    }

    /// The Drive page's Setup field: the default or a saved setup of the car on the surface, and Edit…. Whether
    /// Edit… was pressed.
    pub fn choice_ui(&mut self, ui: &mut Ui, width: f32) -> bool {
        if let Some(e) = self.unavailable() {
            // Truncated to the field (the whole reason on hover): a long reason must not run into the next column.
            ui.add(egui::Label::new(RichText::new(t!("setup.unavailable_short", error = e)).color(WARN)).truncate());
            return false;
        }
        let mut pick = None;
        let edit = ui
            .horizontal(|ui| {
                pick = self.pick_ui(ui, "drive-setup", width - 62.0);
                if self.changed() {
                    ui.button(RichText::new(t!("setup.edit_changed")).color(WARN))
                        .on_hover_text(t!("setup.edit_changed_tip"))
                        .clicked()
                } else {
                    ui.button(t!("setup.edit")).on_hover_text(t!("setup.edit_tip")).clicked()
                }
            })
            .inner;
        if let Some(name) = pick {
            // The Car setup page's editor follows (`controls`), asking first when it holds unsaved changes.
            self.drive_with(name.as_deref());
        }
        edit
    }

    /// Saves the editor's values as our setup `name`, and drives with it. A new name (`!overwrite`) never replaces one.
    fn save(&mut self, name: &str, overwrite: bool) {
        if overwrite && !self.open_profile().is_some_and(|p| p.editable() && p.name == name) {
            return;
        }
        if !overwrite && self.profiles.iter().any(|p| p.id.eq_ignore_ascii_case(name) && p.editable()) {
            self.say(t!("setup.already_yours", name = name));
            return;
        }
        let file = self.folders.file(self.surface(), name);
        let text = self.phys.as_ref().map_or_else(|| self.draft.to_text(), |page| page.draft.to_json());
        let Some(path) = self.open_profile().filter(|_| overwrite).map(|p| p.path.clone()).or(file) else {
            self.say(t!("setup.no_folder").into());
            return;
        };
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| {
            use std::io::Write;
            if overwrite {
                return write_atomic(&path, text.as_bytes());
            }
            std::fs::File::create_new(&path)?.write_all(text.as_bytes())
        });
        if let Err(e) = written {
            self.say(format!("{}: {e}", path.display()));
            return;
        }
        self.profiles = self.listed(self.surface());
        self.drive_with(Some(name));
        if self.load_error.is_none() {
            self.open(Some(name));
            (self.status, self.status_saved) = (t!("setup.saved", name = name), true);
        }
    }

    fn open_profile(&self) -> Option<&Profile> {
        self.opened.as_ref().and_then(|n| self.profiles.iter().find(|p| p.id == *n))
    }

    /// Only this editor's own setup on this surface can be removed.
    fn delete(&mut self) {
        let Some(profile) = self.open_profile().filter(|p| p.editable()).cloned() else {
            return;
        };
        if let Err(e) = std::fs::remove_file(&profile.path) {
            self.say(format!("{}: {e}", profile.path.display()));
            return;
        }
        self.profiles = self.listed(self.surface());
        if self.chosen() == Some(profile.id.as_str()) {
            self.drive_with(None);
        }
        self.open(None);
        self.say(t!("setup.deleted", name = profile.name));
    }

    /// The page: the title with the way back, the setup's header, then the categories (left), the selected one's
    /// editor and the changes against the compared setup (right); below [`STACKED_AT`] the three stack, each
    /// full width. Whether the way back was clicked.
    pub fn ui(&mut self, ui: &mut Ui, back: &str, subtitle: &str) -> bool {
        let narrow = ui.available_width() < STACKED_AT;
        let went = self.header(ui, back, subtitle);
        if self.unavailable().is_some() {
            return went;
        }
        let rect = ui.cursor();
        ui.painter().hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0, theme::LINE_BUTTON));
        if self.phys.is_some() {
            self.physical_ui(ui, narrow);
            return went;
        }
        let (now, base) = (values::values(&self.draft), values::values(&self.base));
        let lines = values::changes(&self.fields, &base, &now, |i, v| self.show(&self.fields[i].spec, v));
        let differs = board::Differs::of(&self.fields, &base, &now);
        let gear = values::find(&self.fields, "DropGearId").map(|i| self.show(&self.fields[i].spec, now[i]));
        let view = board::View::of(&self.fields, &self.draft, &lines, differs, gear);
        if narrow {
            egui::ScrollArea::vertical().id_salt("setup-stacked").auto_shrink([false, false]).show(ui, |ui| {
                Frame::new().inner_margin(Margin { left: 12, right: 12, top: 12, bottom: 8 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(area) = board::overview(ui, self.area, &view) {
                        self.area = area;
                    }
                    ui.add_space(6.0);
                    if let Some(area) = board::list(ui, self.area, &view) {
                        self.area = area;
                    }
                    ui.add_space(14.0);
                    self.area_ui(ui);
                    ui.add_space(14.0);
                    self.changes_ui(ui, &lines);
                });
            });
            crate::responsive::check(ui);
            return went;
        }
        let side = |left: i8, right: i8| Frame::new().inner_margin(Margin { left, right, top: 12, bottom: 8 });
        egui::Panel::left("setup-categories").exact_size(LEFT).frame(side(12, 8)).show_separator_line(true).show(
            ui,
            |ui| {
                egui::ScrollArea::vertical().id_salt("setup-categories").auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(area) = board::overview(ui, self.area, &view) {
                        self.area = area;
                    }
                    ui.add_space(6.0);
                    if let Some(area) = board::list(ui, self.area, &view) {
                        self.area = area;
                    }
                });
            },
        );
        egui::Panel::right("setup-changes")
            .exact_size(RIGHT)
            .frame(side(14, 12))
            .show_separator_line(true)
            .show(ui, |ui| self.changes_ui(ui, &lines));
        egui::CentralPanel::default().frame(side(20, 4)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("setup-area").auto_shrink([false, false]).show(ui, |ui| {
                ui.vertical(|ui| self.area_ui(ui));
            });
        });
        went
    }

    /// The comparison's values: the default's, the opened setup's as opened, or a saved setup's.
    fn rebase(&mut self) {
        self.base = match &self.compare {
            Compare::Default => self.default_values(),
            Compare::Opened => self.opened_values,
            Compare::Saved(id) => match self.read(id) {
                Ok(values) => values,
                Err(e) => {
                    self.say(t!("setup.compare_failed", error = e));
                    self.compare = Compare::Default;
                    self.default_values()
                }
            },
        };
    }

    /// The comparison's picker and the lines that differ from it, each with its way back.
    fn changes_ui(&mut self, ui: &mut Ui, lines: &[values::Change]) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("setup.compared_with")).color(theme::TEXT_2))
                .on_hover_text(t!("setup.compared_with_tip"));
            let selected = match &self.compare {
                Compare::Default => t!("setup.default_setup").to_owned(),
                Compare::Opened => t!("setup.as_opened").to_owned(),
                Compare::Saved(id) => self.profiles.iter().find(|p| p.id == *id).map_or(id.clone(), Profile::label),
            };
            let mut pick = None;
            ComboBox::from_id_salt("setup-compare").width(ui.available_width() - 8.0).selected_text(selected).show_ui(
                ui,
                |ui| {
                    if ui.selectable_label(self.compare == Compare::Default, t!("setup.default_setup")).clicked() {
                        pick = Some(Compare::Default);
                    }
                    let opened = ui.selectable_label(self.compare == Compare::Opened, t!("setup.as_opened"));
                    if opened.on_hover_text(t!("setup.as_opened_tip")).clicked() {
                        pick = Some(Compare::Opened);
                    }
                    for p in &self.profiles {
                        let on = self.compare == Compare::Saved(p.id.clone());
                        if ui.selectable_label(on, p.label()).clicked() {
                            pick = Some(Compare::Saved(p.id.clone()));
                        }
                    }
                },
            );
            if let Some(compare) = pick {
                self.compare = compare;
                self.rebase();
            }
        });
        ui.add_space(6.0);
        if lines.is_empty() {
            ui.label(RichText::new(t!("setup.no_differences")).color(theme::TEXT_2));
            return;
        }
        let count = t!("setup.differences", count = lines.len());
        ui.label(RichText::new(count).color(DIFF));
        ui.add_space(4.0);
        let mut back = None;
        egui::ScrollArea::vertical().id_salt("setup-changes").auto_shrink([false, true]).show(ui, |ui| {
            kit::panel(ui, |rows| {
                for (n, line) in lines.iter().enumerate() {
                    rows.full(|ui| {
                        let width = ui.available_width();
                        ui.allocate_ui(vec2(width - 42.0, 0.0), |ui| {
                            ui.set_width(width - 42.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.add_space(4.0);
                                let what = egui::Label::new(RichText::new(&line.what).color(theme::TEXT_LIST));
                                let what = ui.add(what.sense(egui::Sense::click()));
                                if what.on_hover_text(t!("setup.show_area", area = line.area.name())).clicked() {
                                    self.area = line.area;
                                }
                                let text = if line.from.is_empty() {
                                    line.to.clone()
                                } else {
                                    format!("{} → {}", line.from, line.to)
                                };
                                ui.label(RichText::new(text).font(theme::mono(11.0)).color(DIFF));
                                ui.add_space(4.0);
                            });
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("↺").on_hover_text(t!("setup.back_to_compared_tip")).clicked() {
                                back = Some(n);
                            }
                        });
                    });
                }
            });
        });
        if let Some(n) = back {
            values::edit(&mut self.draft, &self.base, |now, base| {
                lines[n].indices.iter().for_each(|&i| now[i] = base[i])
            });
        }
    }

    /// A value as the page shows it: the drop gear by its teeth.
    fn show(&self, spec: &Spec, value: f32) -> String {
        if spec.bounds == Bounds::DropGear {
            let gears = self.car.as_ref().map_or(&[][..], |c| &c.gears[..]);
            let id = value as u32;
            return gears.iter().find(|g| g.0 == id).map_or(format!("{id}"), |&(_, p, g)| format!("{p}:{g}"));
        }
        spec.unit.show(value)
    }
}

/// What the page compares the editor's values with.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Compare {
    Default,
    Opened,
    Saved(String),
}

/// The longest setup name in bytes: the file name (`<surface>_<name>.lsp`) stays well inside a file system's 255.
const MAX_NAME: usize = 100;

/// A setup name the page saves under: trimmed, 1 to [`MAX_NAME`] bytes, usable in a file name.
fn valid_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if !is_file_name_part(name) || name.len() > MAX_NAME {
        return Err(t!("setup.name_invalid", most = MAX_NAME));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::physical::tests::small_car;
    use super::*;

    fn write(path: PathBuf) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    fn names(profiles: &[Profile]) -> Vec<(String, Source)> {
        profiles.iter().map(|p| (p.id.clone(), p.source)).collect()
    }

    /// A pack car's setups are ours, then the install's saved ones, then its shipped ones, on the surface only: the install's
    /// `<surface>_<name>.lsp`, without its copies of the defaults, a name once from the first folder with it. Then
    /// ours of earlier versions under its own key and slot 5's.
    #[test]
    fn a_pack_cars_setups_are_by_pack_and_surface() {
        let root = crate::test_dir("setup-rsf");
        let (here, rsf) = (root.join("here"), root.join("rsf"));
        let pack = "Ford_Fiesta_R5_ngp6";
        write(here.join("setups").join(pack).join("gravel_Mine.lsp"));
        write(here.join("SavedGames").join(pack).join("gravel_Today.lsp"));
        write(here.join("SavedGames").join(pack).join("gravel_mine.lsp"));
        write(rsf.join("SavedGames").join(pack).join("gravel_Vasgabi.lsp"));
        write(rsf.join("SavedGames").join(pack).join("gravel_mine.lsp"));
        write(rsf.join("SavedGames").join(pack).join("tarmac_Vasgabi.lsp"));
        write(rsf.join("SavedGames").join(pack).join("37_d_gravel.lsp"));
        write(rsf.join("rsfdata/setups").join(pack).join("GRAVEL_Vasgabi.LSP"));
        write(rsf.join("rsfdata/setups").join(pack).join("gravel_Asphalt Kid.lsp"));
        write(here.join("Physics/rsf-37/Setups/before.lsp"));
        write(here.join("Physics/s_i2003/Setups/slot five.lsp"));
        write(here.join("SavedGames/rsf-37slot0_own slot.lsp"));
        write(here.join("SavedGames/5slot1_old slot.lsp"));
        write(here.join("SavedGames/rsf-38slot0_other car.lsp"));
        let car = Car {
            name: "Ford Fiesta R5".into(),
            slot: rbr_formats::car_pack::SLOT,
            physics: catalog::Physics::Pack(rsf.join("rsfdata/cars").join(format!("{pack}.zip"))),
            model: Ok(rbr_formats::car_pack::Model {
                entry: rbr_formats::car_pack::model_entry("Fiesta_R5", "Fiesta_R5"),
                fallback: None,
            }),
            key: "rsf-37".into(),
            ..Car::default()
        };
        let folders = Folders::of(&here, &rsf, &car, false);
        assert_eq!(
            names(&folders.scan("gravel")),
            [
                ("Mine".to_owned(), Source::Own),
                ("Vasgabi".to_owned(), Source::Rsf),
                ("Asphalt Kid".to_owned(), Source::RsfShipped),
                ("Today".to_owned(), Source::Earlier),
                ("tarmac/Vasgabi".to_owned(), Source::Rsf),
                ("before".to_owned(), Source::Earlier),
                ("slot five".to_owned(), Source::Earlier),
                ("old slot".to_owned(), Source::Slot),
                ("own slot".to_owned(), Source::Slot),
            ]
        );
        // On tarmac every setup is still there, the tarmac one first and the gravel ones told by their surface.
        let tarmac = folders.scan("tarmac");
        assert_eq!(
            names(&tarmac[..5]),
            [
                ("Vasgabi".to_owned(), Source::Rsf),
                ("gravel/Mine".to_owned(), Source::Own),
                ("gravel/Vasgabi".to_owned(), Source::Rsf),
                ("gravel/Asphalt Kid".to_owned(), Source::RsfShipped),
                ("gravel/Today".to_owned(), Source::Earlier),
            ]
        );
        assert_eq!(tarmac.len(), 9);
        assert_eq!((tarmac[0].label(), tarmac[1].label()), ("Vasgabi (RSF)".to_owned(), "Mine (gravel)".to_owned()));
        assert_eq!(tarmac[2].label(), "Vasgabi (gravel, RSF)");
        assert_eq!(folders.file("gravel", "fast"), Some(here.join("setups").join(pack).join("gravel_fast.lsp")));
    }

    /// An archive car's setups are ours on the surface, then on the others, then ours of earlier versions under the
    /// slot's physics folder, by any name, then the car's game slots; the 1.02 install's are not read.
    #[test]
    fn a_retail_cars_setups_are_ours() {
        let root = crate::test_dir("setup-retail");
        let (here, install) = (root.join("here"), root.join("install"));
        write(here.join("setups/c_xsara/tarmac_b fast.lsp"));
        write(here.join("setups/c_xsara/gravel_loose.lsp"));
        write(here.join("Physics/c_xsara/Setups/old.lsp"));
        write(install.join("Physics/c_xsara/Setups/a safe.lsp"));
        write(install.join("Physics/c_xsara/Setups/notes.txt"));
        write(here.join("SavedGames/0slot2_rally.lsp"));
        write(here.join("SavedGames/3slot0_lancer.lsp"));
        write(here.join("SavedGames/pfplayer.rbr"));
        let car = Car { slot: 0, name: "XSARA".into(), key: "XSARA".into(), ..Car::default() };
        let folders = Folders::of(&here, &root.join("rsf"), &car, false);
        assert_eq!(
            names(&folders.scan("tarmac")),
            [
                ("b fast".to_owned(), Source::Own),
                ("gravel/loose".to_owned(), Source::Own),
                ("old".to_owned(), Source::Earlier),
                ("rally".to_owned(), Source::Slot)
            ]
        );
        assert_eq!(folders.file("tarmac", "x"), Some(here.join("setups/c_xsara/tarmac_x.lsp")));
    }

    #[test]
    fn setup_names_take_a_long_name_but_nothing_that_leaves_the_folder() {
        assert_eq!(
            valid_name("  fast gravel, wet, soft tyres, long final drive  "),
            Ok("fast gravel, wet, soft tyres, long final drive")
        );
        assert!(valid_name(&"a".repeat(MAX_NAME)).is_ok());
        for bad in ["", "  ", "../x", "a\\b", "c:x", &"a".repeat(MAX_NAME + 1)] {
            assert!(valid_name(bad).is_err(), "{bad:?}");
        }
    }

    /// A spec car whose `car.json` is at `at`, in the page's catalogue.
    fn spec_car(at: &Path) -> Car {
        let folder = at.parent().unwrap().file_name().unwrap().to_str().unwrap();
        Car {
            name: "Golf Spec".into(),
            slot: rbr_formats::car_pack::SLOT,
            physics: catalog::Physics::Spec(at.to_owned()),
            key: format!("spec-{folder}"),
            ..Car::default()
        }
    }

    /// A spec car without an `ngp` namespace has no defaults and ranges to edit and says why; Start is refused with it,
    /// as a pack car with unreadable files is.
    #[test]
    fn a_spec_car_without_the_namespace_has_a_clear_error() {
        let root = crate::test_dir("setup-spec");
        let here = root.join("here");
        let at = root.join("vehicles/golf/car.json");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        small_car().write(&at).unwrap();
        let car = spec_car(&at);
        let mut page = SetupPage::new(SetupChoices::default());
        page.select(&here, &root.join("rsf"), &car, &root.join("archive.rbz"), "gravel", false);
        assert!(page.car.as_ref().unwrap_err().contains("no ngp namespace"), "{:?}", page.car.as_ref().err());
        assert!(page.current_file(&here).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The same car on the Physical page needs no NGP data: its values are the spec's own, its defaults and ranges load
    /// on every surface, the setup Start drives with is the default (no file) and an edit goes to `--setup` as JSON.
    #[test]
    fn a_spec_car_without_the_namespace_has_a_physical_page() {
        let root = crate::test_dir("setup-spec-physical");
        let here = root.join("here");
        let at = root.join("vehicles/golf/car.json");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&here).unwrap();
        let mut spec = small_car();
        spec.steering.steering_wheel_lock_rad = Some(12.0);
        spec.write(&at).unwrap();
        let car = Car { no_ngp: true, ..spec_car(&at) };
        let mut page = SetupPage::new(SetupChoices::default());
        for surface in SURFACES {
            page.key = None;
            page.select(&here, &root.join("rsf"), &car, &root.join("archive.rbz"), surface, true);
            // NGP's setup is not there, the Physical page is.
            assert!(page.car.is_err());
            let phys = page.phys.as_ref().unwrap();
            let model = phys.model.as_ref().unwrap_or_else(|e| panic!("{surface}: {e}"));
            assert!(!model.rows.is_empty(), "{surface}");
            assert!(page.steering_lock().is_some_and(|turns| turns > 1.5), "{surface}");
            assert_eq!(page.current_file(&here), Ok(None), "{surface}");
            // A step on a spring is a setup file with that path.
            page.physical_step("corners.LF.spring_rate", 1).unwrap();
            let file = page.current_file(&here).unwrap().expect("an edited setup is a file");
            assert!(std::fs::read_to_string(file).unwrap().contains("corners.LF.spring_rate"), "{surface}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_old_pressure_edit_keeps_its_offset_when_opened_and_migrates_only_once_on_save() {
        use rbr_car_spec::car::Setup as PhysicalSetup;

        let root = crate::test_dir("setup-start-pressure");
        let here = root.join("here");
        let at = root.join("vehicles/golf/car.json");
        let old = here.join("setups/golf/tarmac_Old.json");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        let mut spec = small_car();
        let mut legacy = PhysicalSetup::default();
        for w in rbr_car_spec::car::WHEELS {
            legacy.patch.insert(format!("corners.{w}.tyre_pressure"), 200_000.into());
        }
        let mut default = legacy.clone();
        for w in rbr_car_spec::car::WHEELS {
            default.patch.insert(format!("corners.{w}.tyre_start_pressure"), 185_000.into());
        }
        // A native starting range takes precedence over the old pressure range on that wheel alone.
        let mut range = spec.setup["corners.RF.tyre_pressure"].clone();
        range.step = Some(2_000.0);
        range.max = Some(250_000.0);
        spec.setup.insert("corners.RF.tyre_start_pressure".into(), range);
        spec.setups.insert("default-tarmac".into(), default);
        spec.write(&at).unwrap();
        legacy.patch.insert("corners.LF.tyre_pressure".into(), 210_000.into());
        legacy.patch.insert("corners.RR.spring_rate".into(), 44_000.into());
        std::fs::write(&old, legacy.to_json()).unwrap();

        let mut page = SetupPage::new(SetupChoices::default());
        page.select(&here, &root, &spec_car(&at), &root.join("archive.rbz"), "tarmac", true);
        page.drive_with(Some("Old"));
        page.open(Some("Old"));
        let current = |page: &SetupPage| {
            let file = page.current_file(&here).unwrap().unwrap();
            PhysicalSetup::from_json(&std::fs::read_to_string(file).unwrap()).unwrap()
        };
        let first = current(&page);
        assert_eq!(first.patch["corners.LF.tyre_start_pressure"].as_f64(), Some(195_000.0));
        assert_eq!(first.patch["corners.RF.tyre_start_pressure"].as_f64(), Some(185_000.0));
        assert_eq!(first.patch["corners.RR.spring_rate"], 44_000);
        assert_eq!(page.phys.as_ref().unwrap().draft, first);
        assert!(!page.changed());
        assert_eq!(std::fs::read_to_string(&old).unwrap(), legacy.to_json());
        // Resetting each visible edit reaches the default despite the preserved legacy key.
        let phys = page.phys.as_ref().unwrap();
        let model = phys.model.as_ref().unwrap();
        let mut reset = first.clone();
        reset.patch.insert("corners.RF.tyre_start_pressure".into(), 290_000.into());
        let limited = model.read_json(&reset.to_json()).unwrap();
        assert_eq!(limited.patch["corners.RF.tyre_start_pressure"].as_f64(), Some(250_000.0));
        model.reset(&mut reset, model.row("corners.RF.tyre_start_pressure").unwrap());
        for path in ["corners.RR.spring_rate", "corners.LF.tyre_start_pressure"] {
            model.reset(&mut reset, model.row(path).unwrap());
        }
        assert!(model.is_default(&reset));
        page.physical_step("corners.RF.tyre_start_pressure", 1).unwrap();
        page.save("New", false);
        let saved = current(&page);
        assert_eq!(saved.patch["corners.RF.tyre_start_pressure"].as_f64(), Some(187_000.0));
        assert_eq!(saved.patch["corners.LF.tyre_start_pressure"], first.patch["corners.LF.tyre_start_pressure"]);
        assert_eq!(saved.patch["corners.LF.tyre_pressure"], first.patch["corners.LF.tyre_pressure"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The checks' car filled from an installed pack (`RBR_RSF`, skipped without either) gets its defaults and ranges from the
    /// namespace on every surface, as a pack car does; an edited setup goes to `--setup` as `setup-current.lsp`, a saved
    /// one as its file, the default as none.
    #[test]
    fn a_filled_spec_car_has_a_setup_as_a_pack_car_does() {
        let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
        let (mut peers, _) = rbr_ngp_car::fill::load_peers(&rbr_ngp_car::fill::default_dirs(Some(&rsf)));
        peers.retain(|p| p.name.replace('_', " ").starts_with("VW Golf II GTI 16V GrpA"));
        if peers.is_empty() {
            return;
        }
        let root = crate::test_dir("setup-spec-filled");
        let here = root.join("here");
        let at = root.join("vehicles/golf/car.json");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        let Some(mut golf) = rbr_car_spec::fixture::checks_spec() else { return };
        rbr_ngp_car::fill::fill_ngp(&mut golf, &peers).unwrap();
        golf.write(&at).unwrap();
        std::fs::create_dir_all(&here).unwrap();
        let car = spec_car(&at);
        let mut page = SetupPage::new(SetupChoices::default());
        for surface in SURFACES {
            page.key = None;
            page.select(&here, &rsf, &car, &root.join("archive.rbz"), surface, false);
            let setup = page.car.as_ref().unwrap();
            assert!(!page.fields.is_empty() && setup.default.corners[0].spring_stiffness > 0.0, "{surface}");
        }
        page.select(&here, &rsf, &car, &root.join("archive.rbz"), "gravel", false);
        assert_eq!(page.current_file(&here).unwrap(), None);
        page.setup.corners[0].spring_stiffness += 1000.0;
        let file = page.current_file(&here).unwrap().expect("an edited setup has a file");
        assert_eq!(file, here.join("setup-current.lsp"));
        let mut saved = page.default_values();
        saved.corners[1].spring_stiffness += 2000.0;
        let setup_file = here.join("setups/golf/gravel_Mine.lsp");
        std::fs::create_dir_all(setup_file.parent().unwrap()).unwrap();
        std::fs::write(&setup_file, saved.to_text()).unwrap();
        page.key = None;
        page.select(&here, &rsf, &car, &root.join("archive.rbz"), "gravel", false);
        page.choices.ngp.set("Golf Spec", "gravel", Some("Mine"));
        page.drive_chosen();
        assert_eq!(page.setup, saved);
        let file = page.current_file(&here).unwrap().expect("a saved setup that is not the default has a file");
        assert_eq!(std::fs::read_to_string(file).unwrap(), saved.to_text());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn switching_models_keeps_two_files_and_two_drafts_for_the_same_car() {
        let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
        let pack = rsf.join("rsfdata/cars/Ford_Fiesta_Rally2_ngp7.zip");
        if pack_setup(&pack, "gravel").is_err() {
            return;
        }
        let car = Car {
            name: "Fiesta".into(),
            slot: rbr_formats::car_pack::SLOT,
            physics: catalog::Physics::Pack(pack),
            model: Ok(rbr_formats::car_pack::Model {
                entry: rbr_formats::car_pack::model_entry("Fiesta", "Fiesta"),
                fallback: None,
            }),
            key: "rsf-fiesta".into(),
            ..Car::default()
        };
        let root = crate::test_dir("split-setups");
        let here = root.join("here");
        let folder = here.join("setups/Ford_Fiesta_Rally2_ngp7");
        let select = |page: &mut SetupPage, surface, physical| {
            page.select(&here, &rsf, &car, &root.join("archive.rbz"), surface, physical);
        };
        let mut page = SetupPage::new(SetupChoices::default());
        select(&mut page, "gravel", false);
        page.draft.front_brake_pressure -= 100_000.0;
        page.save("Stage", false);
        let lsp = folder.join("gravel_Stage.lsp");
        let original = std::fs::read(&lsp).unwrap();
        page.draft.rear_brake_pressure -= 50_000.0;
        let ngp_draft = page.draft;
        // Physical lists its own setups only.
        select(&mut page, "gravel", true);
        assert_eq!(page.chosen(), None);
        assert!(page.profiles.is_empty(), "{:?}", page.profiles);
        let json = folder.join("gravel_Stage.json");
        page.physical_step("corners.LF.spring_rate", 1).unwrap();
        page.save("Stage", false);
        assert_eq!(page.chosen(), Some("Stage"));
        assert_eq!(names(&page.profiles), [("Stage".to_owned(), Source::Own)]);
        let copy = std::fs::read(&json).unwrap();
        page.physical_step("corners.RF.spring_rate", 1).unwrap();
        let physical_draft = page.phys.as_ref().unwrap().draft.clone();
        select(&mut page, "tarmac", true);
        assert_eq!(page.chosen(), None);
        assert!(!page.changed());
        page.open(Some("gravel/Stage"));
        page.delete();
        assert_eq!(std::fs::read(&json).unwrap(), copy);

        select(&mut page, "gravel", false);
        assert_eq!(page.draft, ngp_draft);
        assert_eq!(page.chosen(), Some("Stage"));
        assert_eq!(std::fs::read(page.current_file(&here).unwrap().unwrap()).unwrap(), original);
        page.drive_with(None);
        select(&mut page, "gravel", true);
        assert_eq!(page.chosen(), Some("Stage"));
        assert_eq!(page.phys.as_ref().unwrap().draft, physical_draft);
        assert_eq!(std::fs::read(page.current_file(&here).unwrap().unwrap()).unwrap(), copy);
        page.delete();
        assert!(!json.exists());
        assert_eq!(page.chosen(), None);
        assert_eq!(std::fs::read(&lsp).unwrap(), original);
        select(&mut page, "gravel", false);
        assert_eq!(page.chosen(), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_failed_file_load_shows_the_default_and_never_opens_the_previous_spec() {
        let root = crate::test_dir("missing-setup");
        let here = root.join("here");
        let at = root.join("vehicles/golf/car.json");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        small_car().write(&at).unwrap();
        let car = spec_car(&at);
        let select = |page: &mut SetupPage, surface| {
            page.select(&here, &root, &car, &root.join("archive.rbz"), surface, true);
        };
        let mut page = SetupPage::new(SetupChoices::default());
        select(&mut page, "gravel");
        page.physical_step("corners.LF.spring_rate", 1).unwrap();
        page.save("Test", false);
        let file = here.join("setups/golf/gravel_Test.json");
        let original = std::fs::read(&file).unwrap();
        std::fs::write(&file, "invalid").unwrap();
        assert!(page.prepare_start().is_err());
        assert!(page.load_error.is_some());
        assert_eq!(page.chosen(), None);
        assert_eq!(page.current_file(&here).unwrap(), None);
        std::fs::write(&file, original).unwrap();
        page.prepare_start().unwrap();
        assert_eq!(page.chosen(), Some("Test"));
        page.choices.physical.set("Golf Spec", "tarmac", Some("Gone"));
        select(&mut page, "tarmac");
        assert!(page.load_error.is_some());
        assert!(page.opened.is_none());
        assert!(!page.changed());
        page.drive_with(None);
        assert!(page.load_error.is_none());
        assert!(page.remembered().is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Every NGP car pack of the RSF install (`RBR_RSF`) with plain setup files gives the page its defaults and ranges
    /// on each surface.
    #[test]
    fn every_rsf_pack_has_its_setup() {
        let Some(rsf) = std::env::var_os("RBR_RSF") else { return };
        let packs = std::fs::read_dir(Path::new(&rsf).join("rsfdata/cars")).unwrap();
        let mut checked = 0;
        for pack in packs.filter_map(|e| Some(e.ok()?.path())) {
            for surface in ["gravel", "tarmac", "snow"] {
                match pack_setup(&pack, surface) {
                    Ok(car) => assert!(!car.ranges.is_empty(), "{}: {surface}: no ranges", pack.display()),
                    Err(e) if e.contains("RSF-encrypted") => continue,
                    Err(e) => panic!("{}: {surface}: {e}", pack.display()),
                }
                checked += 1;
            }
        }
        eprintln!("{checked} pack setups");
        assert!(checked > 0);
    }
}
