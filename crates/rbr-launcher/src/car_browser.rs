//! The car browser: the Cars page, or the picker the Drive, Circuit and Championship pages open. A page header, a filter
//! bar (search, the scopes all / favourites / recent / added / cannot start, class, drive and sort), the list with its
//! header row and key hints, and the highlighted car's inspector on the right (the car turning, its facts, its buttons).
//! A car RSF has not downloaded stays in its class, greyed with the reason, and cannot be chosen. [`lines`] makes the
//! list from the rows and what the player filtered, apart from any drawing; the keys and the list's plumbing are the
//! stage browser's (`browser`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use egui::{FontId, Pos2, Rect, RichText};

use crate::browser::{
    self, block, drive_button, favourite_button, header_line, items, key_action, list_rows, paint_cell,
    paint_selection, paint_star, random_row, row_slot, step_nav, Line, Nav,
};
use crate::car_skins::Skins;
use crate::catalog::{self, Car};
use crate::kit;
use crate::preview::Previews;
use crate::theme::{self, TEXT_2, TEXT_3, TEXT_DISABLED, TEXT_LIST};

/// The classes of the filter bar, newest to oldest, with the RSF base groups each takes in (RSF splits some finely).
const CLASSES: [(&str, &[&str]); 14] = [
    ("WRC 1.6", &["WRC 1.6"]),
    ("WRC 2.0", &["WRC 2.0"]),
    ("Rally 2 / R5", &["Rally 2", "Group R5"]),
    ("Rally 3 / R3", &["Rally 3", "Group R3"]),
    ("Rally 4 / R2", &["Rally 4", "Group R2"]),
    ("Rally 5 / R1", &["Rally 5", "Group R1"]),
    ("Group R4 / N4", &["Group R4", "Group N4"]),
    ("Super 2000", &["Super 2000"]),
    ("Super 1600", &["Super 1600"]),
    ("Group RGT", &["Group RGT"]),
    ("Group A", &["Group A5", "Group A6", "Group A7", "Group A8"]),
    ("Group B", &["Group B"]),
    ("Group 4", &["Group 4"]),
    ("Group 2", &["Group 2"]),
];

/// The 1.02 cars by their folder (`Cars.ini`): the name (`Root/audio.dat`'s car names; its slot 7 repeats the Corolla's,
/// so the Impreza's is the folder's), the RSF group it belongs to, and the drive. The classes are ours.
const RETAIL: [(&str, &str, &str, Drive); 8] = [
    ("XSARA", "Citroen Xsara 00", "WRC 2.0", Drive::Awd),
    ("ACCENT", "Hyundai Accent 00", "WRC 2.0", Drive::Awd),
    ("ZR", "MG ZR Super 1600", "Super 1600", Drive::Fwd),
    ("LANCER_EVO_VII", "Mitsubishi Lancer Evo VII", "Group N4", Drive::Awd),
    ("PEUGEOT_206", "Peugeot 206 99", "WRC 2.0", Drive::Awd),
    ("IMPREZA03", "Subaru Impreza 2001 A8", "Group A8", Drive::Awd),
    ("COROLLA", "Toyota Corolla 98", "WRC 2.0", Drive::Awd),
    ("IMPREZA00", "Subaru Impreza 2000", "WRC 2.0", Drive::Awd),
];

/// The class for cars without one: the added cars' packs have none.
const OTHER: &str = "Other";

/// Where a car comes from, as the Source dropdown and the inspector say it: one label in both places so the
/// words cannot drift. The inspector adds the detail (the slot, the RSF number) after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A car the game carries itself (`builtin_cars`): its folder in `vehicles/` follows the game's version.
    BuiltIn,
    Retail,
    RallySimFans,
    Added,
}

impl Source {
    const ALL: [Source; 4] = [Source::BuiltIn, Source::Retail, Source::RallySimFans, Source::Added];

    /// The word for the filter bar's dropdown and the inspector's Source.
    pub fn label(self) -> &'static str {
        match self {
            Source::BuiltIn => "Built in",
            Source::Retail => "RBR 1.02",
            Source::RallySimFans => "RallySimFans",
            Source::Added => "Added by you",
        }
    }

    fn from_label(label: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|s| s.label() == label)
    }

    /// The source of `car`: what [`source`] says before the detail.
    pub fn of(car: &Car) -> Source {
        match (&car.physics, car.rsf_id) {
            (catalog::Physics::Archive, _) => Source::Retail,
            (catalog::Physics::Spec(_), _) if crate::builtin_cars::is_builtin(&vehicle_name(car)) => Source::BuiltIn,
            (_, _) if car.added => Source::Added,
            _ => Source::RallySimFans,
        }
    }
}

/// The name of a spec car's folder in `vehicles/` (empty for any other car).
fn vehicle_name(car: &Car) -> String {
    car.vehicle_folder().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Where the car comes from, as the detail panel says it: the same car can be both RSF's and added (one key,
/// [`catalog::pack_key`]), listed twice.
pub fn source(car: &Car) -> String {
    match Source::of(car) {
        Source::BuiltIn => format!("{}, updated with the game", Source::BuiltIn.label()),
        Source::Retail => format!("{}, slot {}", Source::Retail.label(), car.slot),
        Source::Added if matches!(car.physics, catalog::Physics::Spec(_)) => {
            let folder = vehicle_name(car);
            if is_ac_import(car) {
                format!("{} · Assetto Corsa import, car spec in vehicles/{folder}", Source::Added.label())
            } else {
                format!("{}, car spec in vehicles/{folder}", Source::Added.label())
            }
        }
        Source::Added if is_ac_import(car) => format!("{} · Assetto Corsa import", Source::Added.label()),
        Source::Added => format!("{}, in your cars folder", Source::Added.label()),
        _ => match car.rsf_id {
            Some(id) => format!("{} install, car {id}", Source::RallySimFans.label()),
            None => format!("{} install", Source::RallySimFans.label()),
        },
    }
}

/// Whether `car` is an Assetto Corsa import: an old import's pack folder ends as `rbr_ac_cars::add` named it, a
/// new one's spec folder in `vehicles/` is an AC car's id.
fn is_ac_import(car: &Car) -> bool {
    match &car.physics {
        catalog::Physics::Pack(path) => {
            path.file_name().is_some_and(|n| crate::content::kind::ac_car::is_import(&n.to_string_lossy()))
        }
        catalog::Physics::Spec(path) => path
            .parent()
            .and_then(|p| p.file_name())
            .is_some_and(|n| crate::content::kind::ac_car::is_spec_import(&n.to_string_lossy())),
        catalog::Physics::Archive => false,
    }
}

/// Which wheels drive the car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drive {
    Awd,
    Fwd,
    Rwd,
}

impl Drive {
    pub const ALL: [Drive; 3] = [Drive::Awd, Drive::Fwd, Drive::Rwd];

    pub fn label(self) -> &'static str {
        match self {
            Drive::Awd => "4WD",
            Drive::Fwd => "FWD",
            Drive::Rwd => "RWD",
        }
    }

    /// RSF's words for the drive train (`AWD with torque split`, `FWD`).
    fn parse(words: &str) -> Option<Drive> {
        let words = words.trim().to_ascii_uppercase();
        match words.get(..3)? {
            "AWD" | "4WD" => Some(Drive::Awd),
            "FWD" => Some(Drive::Fwd),
            "RWD" => Some(Drive::Rwd),
            _ => None,
        }
    }
}

/// The model a car is drawn with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Model {
    Own,
    /// A retail car's model standing in for its own (why).
    StandIn(String),
    /// None: the car cannot be drawn.
    Missing,
}

/// The class of the filter bar's RSF base group `group` is in, and its place among them.
fn family(group: Option<&str>) -> (String, usize) {
    let Some(group) = group else { return (OTHER.to_owned(), CLASSES.len() + 1) };
    match CLASSES.iter().position(|(_, groups)| groups.contains(&group)) {
        Some(at) => (CLASSES[at].0.to_owned(), at),
        None => (group.to_owned(), CLASSES.len()),
    }
}

/// One car of the catalog as the browser lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct CarRow {
    /// Its position in the catalog's cars.
    pub index: usize,
    /// The catalog's name: what the favourites and the recent picks keep.
    pub name: String,
    /// The name shown: the 1.02 cars' are ours ([`RETAIL`]).
    pub title: String,
    /// Its group (`Group A7`) and the class of the filter bar it is in (`Group A`), which comes with its place.
    pub group: String,
    pub class: String,
    rank: usize,
    /// Where it comes from: `RBR 1.02`, `RSF 94`, `Added`.
    pub source: String,
    /// Its source for the filter bar: what [`source`] says before the detail.
    pub kind: Source,
    pub drive: Option<Drive>,
    pub model: Model,
    /// Why it cannot start.
    pub problem: Option<String>,
    /// A pack the launcher downloaded (`Car::added`).
    pub added: bool,
    /// What the search matches, lower case.
    haystack: String,
}

impl CarRow {
    pub fn new(index: usize, car: &Car) -> CarRow {
        let problem = car.unavailable();
        let (title, group, source, drive, model) = match &car.physics {
            catalog::Physics::Pack(_) | catalog::Physics::Spec(_) => {
                let source = match car.rsf_id {
                    Some(id) if !car.added => format!("RSF {id}"),
                    _ if is_ac_import(car) => "Added assetto corsa ac import".to_owned(),
                    _ => "Added".to_owned(),
                };
                let model = match &car.model {
                    Ok(m) if m.fallback.is_none() => Model::Own,
                    Ok(m) => Model::StandIn(m.fallback.clone().unwrap_or_default()),
                    Err(_) => Model::Missing,
                };
                let drive = car.drive_train.as_deref().and_then(Drive::parse);
                (car.name.clone(), car.group.clone(), source, drive, model)
            }
            catalog::Physics::Archive => match RETAIL.iter().find(|(folder, ..)| *folder == car.name) {
                Some((_, title, group, drive)) => {
                    (title.to_string(), Some(group.to_string()), "RBR 1.02".to_owned(), Some(*drive), Model::Own)
                }
                None => (car.name.clone(), None, "RBR 1.02".to_owned(), None, Model::Own),
            },
        };
        let (class, rank) = family(group.as_deref());
        let group = group.unwrap_or_else(|| OTHER.to_owned());
        let kind = Source::of(car);
        let haystack = format!("{title} {} {group} {class} {source}", car.name).to_lowercase();
        CarRow {
            index,
            name: car.name.clone(),
            title,
            group,
            class,
            rank,
            source,
            kind,
            drive,
            model,
            problem,
            added: car.added,
            haystack,
        }
    }

    pub fn startable(&self) -> bool {
        self.problem.is_none()
    }

    /// The line under the car's name on the Drive pages' card and favourites: its group.
    pub fn detail(&self) -> String {
        self.group.clone()
    }

    /// Why it cannot start, shortly.
    fn reason(&self) -> Option<&str> {
        self.problem.as_deref().map(|p| if p.starts_with("not downloaded") { "not downloaded" } else { p })
    }
}

/// What the player narrowed the list to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Filter {
    /// Words that must all be in the car's name, group, class, source or RSF number; they search every car.
    pub query: String,
    pub drive: Option<Drive>,
    /// A class of the filter bar, by name.
    pub class: Option<String>,
    /// A source picked (`None`: all sources).
    pub source: Option<Source>,
}

impl Filter {
    fn accepts(&self, row: &CarRow) -> bool {
        self.drive.is_none_or(|d| row.drive == Some(d))
            && self.class.as_ref().is_none_or(|c| row.class == *c)
            && self.source.is_none_or(|s| row.kind == s)
    }
}

/// The sources with at least one row, with how many of their cars can start: the Source dropdown's options
/// after "All sources".
fn sources(rows: &[CarRow]) -> Vec<(Source, usize)> {
    Source::ALL
        .into_iter()
        .filter(|s| rows.iter().any(|r| r.kind == *s))
        .map(|s| {
            let n = rows.iter().filter(|r| r.startable() && r.kind == s).count();
            (s, n)
        })
        .collect()
}

/// How a list is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    /// The ones driven most recently first.
    Recent,
}

impl Sort {
    const ALL: [Sort; 2] = [Sort::Name, Sort::Recent];

    fn label(self) -> &'static str {
        match self {
            Sort::Name => "Name A–Z",
            Sort::Recent => "Recently driven",
        }
    }
}

/// A set of cars the filter bar's scopes offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Collection {
    Favourites,
    Recent,
    All,
    CannotStart,
}

/// The list of `collection` for `filter` sorted by `sort`. `favourites` and `recent` are car names, in the order
/// starred and newest first. The library and the classes list the cars that can start; the favourites, the recent
/// picks and a search list the others last, and [`Collection::CannotStart`] lists only them. A search covers every
/// car whatever the collection: the favourites first, then each class.
pub fn lines(
    rows: &[CarRow],
    collection: &Collection,
    filter: &Filter,
    sort: Sort,
    favourites: &[String],
    recent: &[String],
) -> Vec<Line> {
    let words: Vec<String> = filter.query.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let accepted = |k: &usize| filter.accepts(&rows[*k]);
    // A search covers every car whatever the class: only the drive and the source narrow it.
    // The source is a plain filter like the drive, not a scope like the class, so a search keeps it.
    let searched = |k: &usize| Filter { class: None, ..filter.clone() }.accepts(&rows[*k]);
    let sorted = |mut members: Vec<usize>| {
        match sort {
            Sort::Name => members.sort_by_cached_key(|&k| (rows[k].title.to_lowercase(), rows[k].index)),
            Sort::Recent => members.sort_by_cached_key(|&k| {
                let at = recent.iter().position(|n| *n == rows[k].name);
                (at.unwrap_or(usize::MAX), rows[k].title.to_lowercase())
            }),
        }
        members
    };
    let split =
        |members: Vec<usize>| -> (Vec<usize>, Vec<usize>) { members.into_iter().partition(|&k| rows[k].startable()) };
    let named = |names: &[String]| -> Vec<usize> {
        names.iter().filter_map(|n| rows.iter().position(|r| r.name == *n)).filter(accepted).collect()
    };
    let mut out = Vec::new();
    if !words.is_empty() {
        let found = (0..rows.len()).filter(|&k| words.iter().all(|w| rows[k].haystack.contains(w.as_str())));
        let (ok, blocked) = split(found.filter(searched).collect());
        let (starred, rest): (Vec<usize>, Vec<usize>) =
            ok.into_iter().partition(|&k| favourites.contains(&rows[k].name));
        out.extend(block(Some("Favourites"), sorted(starred)));
        let mut classes: BTreeMap<(usize, &str), Vec<usize>> = BTreeMap::new();
        for k in rest {
            classes.entry((rows[k].rank, rows[k].class.as_str())).or_default().push(k);
        }
        for ((_, name), members) in classes {
            out.extend(block(Some(name), sorted(members)));
        }
        out.extend(block(Some("Cannot start"), sorted(blocked)));
        return out;
    }
    match collection {
        Collection::Favourites | Collection::Recent => {
            let starred = *collection == Collection::Favourites;
            let (ok, blocked) = split(named(if starred { favourites } else { recent }));
            // The recent picks keep their order of use whatever the sort says.
            let (ok, blocked) = if starred { (sorted(ok), sorted(blocked)) } else { (ok, blocked) };
            out.extend(block(None, ok));
            out.extend(block(Some("Cannot start"), blocked));
        }
        Collection::All => {
            let members = (0..rows.len()).filter(|&k| rows[k].startable()).filter(accepted);
            out.extend(block(None, sorted(members.collect())));
        }
        Collection::CannotStart => {
            let members = (0..rows.len()).filter(|&k| !rows[k].startable()).filter(accepted);
            out.extend(block(None, sorted(members.collect())));
        }
    }
    out
}

/// What the browser asks of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Choose the car at this position of the catalog and go back.
    Choose(usize),
    /// Star or unstar the car with this name.
    Favourite(String),
    /// Go back without choosing.
    Back,
    /// Open the Get more cars dialog (the Cars page).
    GetMore,
    /// Open the Get more skins dialog (the Cars page).
    GetMoreSkins,
    /// Open Car setup for the car at this position of the catalog (the Cars page).
    Setups(usize),
    /// Remove the car added by the launcher with this pack folder (the Cars page).
    Remove(RemovedCar),
}

/// A car the Cars page can remove: an added pack car (its pack folder) or a spec car (its `vehicles/` folder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovedCar {
    Pack(String),
    Spec(std::path::PathBuf),
}

impl RemovedCar {
    /// The browser's confirmation key for the car.
    fn confirm_key(&self) -> String {
        match self {
            RemovedCar::Pack(pack) => pack.clone(),
            RemovedCar::Spec(folder) => folder.display().to_string(),
        }
    }
}

/// What the page gives the browser to draw.
pub struct Env<'a> {
    /// The Cars page's line above the search: how many cars.
    pub heading: String,
    pub cars: &'a [Car],
    /// Car names: starred in that order, and recently chosen newest first.
    pub favourites: &'a [String],
    pub recent: &'a [String],
    pub previews: &'a mut Previews,
    /// The skin chosen for each car, and the import of one.
    pub skins: &'a mut Skins,
    /// The game folder the cars' models are read from.
    pub root: &'a str,
}

/// What a list was made for.
type Made = (Collection, Filter, Sort, Vec<String>, Vec<String>);

/// Whose car the browser chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    /// The Drive page's.
    #[default]
    Drive,
    /// The car the championship drives (`championship_page`).
    Championship,
    /// The Circuit page's.
    Circuit,
}

#[derive(Default)]
pub struct CarBrowser {
    pub open: bool,
    /// The Cars page's browser: no Back, no Esc, the added cars' scope and the removal of an added car.
    page: bool,
    /// Whether cars can be removed now (not while adding or driving): the page sets it.
    pub idle: bool,
    /// The pack folder of the added car whose removal waits for its confirmation.
    confirm: Option<String>,
    pub target: Target,
    rows: Vec<CarRow>,
    collection: Option<Collection>,
    filter: Filter,
    sort: Sort,
    lines: Vec<Line>,
    made: Option<Made>,
    /// The highlighted car (its position in the catalog) and the list's scrolling.
    nav: Nav,
    /// Focus the search box on the next draw.
    focus: bool,
    visited: bool,
}

impl CarBrowser {
    /// An added car was removed: its confirmation is done.
    pub fn removed(&mut self) {
        self.confirm = None;
    }

    /// The Content > Cars page's browser.
    pub fn for_page() -> CarBrowser {
        CarBrowser { page: true, ..CarBrowser::default() }
    }

    /// Lists the cars of the catalog.
    pub fn set_rows(&mut self, rows: Vec<CarRow>) {
        let state = self.state();
        self.rows = rows;
        self.made = None;
        self.restore(&state);
    }

    pub fn row(&self, index: usize) -> Option<&CarRow> {
        self.rows.get(index)
    }

    pub fn state(&self) -> crate::browser_state::State {
        if !self.visited {
            return Default::default();
        }
        let collection = match self.collection.as_ref().unwrap_or(&Collection::All) {
            Collection::Favourites => "favourites".into(),
            Collection::Recent => "recent".into(),
            Collection::All => "all".into(),
            Collection::CannotStart => "unavailable".into(),
        };
        crate::browser_state::State {
            collection: Some(collection),
            query: self.filter.query.clone(),
            sort: if self.sort == Sort::Recent { "recent" } else { "name" }.into(),
            filter: self.filter.drive.map(|d| d.label().to_owned()).unwrap_or_default(),
            length: String::new(),
            class: self.filter.class.clone().unwrap_or_default(),
            source: self.filter.source.map(|s| s.label().to_owned()).unwrap_or_default(),
            selected: self.rows.get(self.nav.cursor).map(|r| r.name.clone()),
            scroll: self.nav.offset(),
        }
    }

    pub fn restore(&mut self, state: &crate::browser_state::State) {
        let Some(collection) = state.collection.as_deref() else { return };
        // A class kept as the collection (an older save) is the class dropdown now.
        let old_class = collection.strip_prefix("class:").filter(|c| self.rows.iter().any(|r| r.class == *c));
        self.collection = Some(match collection {
            "favourites" => Collection::Favourites,
            "recent" => Collection::Recent,
            "unavailable" => Collection::CannotStart,
            _ => Collection::All,
        });
        let class = Some(state.class.as_str()).filter(|c| !c.is_empty()).or(old_class);
        let class = class.filter(|c| self.rows.iter().any(|r| r.class == *c)).map(str::to_owned);
        let source = state.source.as_str();
        let source = (!source.is_empty()).then(|| Source::from_label(source)).flatten();
        let source = source.filter(|s| self.rows.iter().any(|r| r.kind == *s));
        self.filter = Filter { query: state.query.clone(), drive: Drive::parse(&state.filter), class, source };
        self.sort = if state.sort == "recent" { Sort::Recent } else { Sort::Name };
        let cursor = self.rows.iter().position(|r| Some(&r.name) == state.selected.as_ref()).unwrap_or(0);
        self.nav.restore(cursor, state.scroll);
        self.visited = true;
        self.made = None;
    }

    /// Highlights the car at this position of the catalog (`--screenshot`).
    pub fn show(&mut self, index: usize) {
        self.nav.show(index);
    }

    /// The highlighted car's position in the catalog.
    pub fn highlighted(&self) -> Option<usize> {
        self.rows.get(self.nav.cursor).map(|r| r.index)
    }

    /// The row of the car named `name`.
    pub fn row_of(&self, name: &str) -> Option<&CarRow> {
        self.rows.iter().find(|r| r.name == name)
    }

    /// Opens the browser for `target` with `selected` (a catalog position) highlighted: on the favourites when it is
    /// one, else on all cars. `collection` opens it on that instead.
    pub fn open_on(&mut self, target: Target, selected: usize, favourites: &[String], collection: Option<Collection>) {
        let favourite = self.rows.get(selected).is_some_and(|r| favourites.contains(&r.name));
        if !self.visited || collection.is_some() {
            self.collection =
                Some(collection.unwrap_or(if favourite { Collection::Favourites } else { Collection::All }));
            self.filter.query.clear();
            self.filter.class = None;
            self.nav.show(selected);
        } else {
            self.nav.resume();
        }
        self.visited = true;
        self.target = target;
        self.open = true;
        self.focus = true;
    }

    /// The list, made again when what it depends on changed.
    fn refresh(&mut self, favourites: &[String], recent: &[String]) {
        let collection = self.collection.clone().unwrap_or(Collection::All);
        let made = (collection, self.filter.clone(), self.sort, favourites.to_vec(), recent.to_vec());
        if self.made.as_ref() == Some(&made) {
            return;
        }
        let changed = self.made.as_ref().is_none_or(|m| m.0 != made.0 || m.1 != made.1 || m.2 != made.2);
        self.lines = lines(&self.rows, &made.0, &made.1, made.2, favourites, recent);
        self.made = Some(made);
        if changed {
            self.nav.settle(&self.lines);
        }
    }

    /// Draws the browser in `ui`; what the player asked for.
    pub fn ui(&mut self, ui: &mut egui::Ui, mut env: Env) -> Option<Action> {
        self.refresh(env.favourites, env.recent);
        let keys = step_nav(ui, &mut self.nav, &self.lines);
        let mut action = key_action(
            &self.nav,
            &self.rows,
            &keys,
            |row| row.startable().then_some(Action::Choose(row.index)),
            |row| Action::Favourite(row.name.clone()),
            Action::Back,
        );
        if self.page {
            // A page has no Back, and Esc does nothing.
            action = action.filter(|a| *a != Action::Back);
        }
        let subtitle = Some(env.heading.as_str()).filter(|h| self.page && !h.is_empty());
        let (title, get_more): (_, &[_]) = if self.page {
            ("Cars", &[("Get more cars…", "gvrc.de's cars"), ("Get more skins…", "RBR Skins Center's skins")])
        } else {
            ("Choose a car", &[])
        };
        let clicks = browser::header(ui, title, subtitle, get_more);
        if clicks.back {
            action = Some(Action::Back);
        } else if let Some(k) = clicks.get_more {
            action = Some(if k == 0 { Action::GetMore } else { Action::GetMoreSkins });
        }
        if clicks.random {
            self.random();
        }
        self.filter_bar(ui, env.favourites, env.recent);
        let chosen = self.body(ui, &mut env);
        chosen.or(action)
    }

    /// A random car of the list as filtered becomes the highlighted one.
    fn random(&mut self) {
        if let Some(k) = random_row(&self.lines, |k| self.rows[k].startable()) {
            self.nav.show(k);
        }
    }

    /// The search, the scopes and the class, drive, source and sort dropdowns.
    fn filter_bar(&mut self, ui: &mut egui::Ui, favourites: &[String], recent: &[String]) {
        let scopes = self.scopes();
        let labels: Vec<&str> = scopes.iter().map(|(_, l)| *l).collect();
        let startable = |class: &str| self.rows.iter().filter(|r| r.startable() && r.class == class).count();
        let classes: Vec<(Option<String>, String)> = std::iter::once((None, "All classes".to_owned()))
            .chain(self.classes().into_iter().map(|c| (Some(c.clone()), format!("{c}  {}", startable(&c)))))
            .collect();
        let drives: Vec<(Option<Drive>, String)> = std::iter::once((None, "Any drive".to_owned()))
            .chain(Drive::ALL.map(|d| (Some(d), d.label().to_owned())))
            .collect();
        let sources: Vec<(Option<Source>, String)> = std::iter::once((None, browser::ALL_SOURCES.to_owned()))
            .chain(sources(&self.rows).into_iter().map(|(s, n)| (Some(s), format!("{}  {n}", s.label()))))
            .collect();
        let sorts: Vec<(Sort, String)> = Sort::ALL.map(|s| (s, s.label().to_owned())).to_vec();
        const DROPS: [f32; 4] = [112.0, 84.0, 118.0, 112.0];
        let sizes = (browser::segmented_width(ui, &labels), DROPS.iter().sum::<f32>() + 4.0 * 8.0, (180.0, 300.0));
        let before = (self.filter.clone(), self.sort, self.collection.clone());
        let counts = self.scope_counts(favourites, recent);
        browser::filter_bar(
            ui,
            self,
            sizes,
            |s, ui, width| {
                browser::search_box(ui, "Search name, class, number", &mut s.filter.query, &mut s.focus, width);
                let mut scope = s.collection.clone().unwrap_or(Collection::All);
                if kit::segmented(ui, "cars scope", &mut scope, &scopes).on_hover_text(counts).changed() {
                    s.collection = Some(scope);
                    s.filter.query.clear();
                }
            },
            |s, ui| s.dropdowns(ui, &classes, &drives, &sources, &sorts, DROPS),
        );
        if before != (self.filter.clone(), self.sort, self.collection.clone()) {
            // Back to the search box, where the arrows move through the list.
            self.focus = true;
        }
    }

    /// The class, drive, source and sort dropdowns.
    fn dropdowns(
        &mut self,
        ui: &mut egui::Ui,
        classes: &[(Option<String>, String)],
        drives: &[(Option<Drive>, String)],
        sources: &[(Option<Source>, String)],
        sorts: &[(Sort, String)],
        widths: [f32; 4],
    ) {
        let class_text = self.filter.class.clone().unwrap_or_else(|| "All classes".to_owned());
        let drive_text = self.filter.drive.map_or("Any drive", Drive::label).to_owned();
        let source_text = self.filter.source.map_or(browser::ALL_SOURCES, Source::label).to_owned();
        let sort_text = format!("Sort: {}", self.sort.label());
        let class = |s: &mut Self, ui: &mut egui::Ui| {
            browser::dropdown(ui, "cars class", widths[0], &class_text, &mut s.filter.class, classes)
        };
        let drive = |s: &mut Self, ui: &mut egui::Ui| {
            browser::dropdown(ui, "cars drive", widths[1], &drive_text, &mut s.filter.drive, drives)
        };
        let source = |s: &mut Self, ui: &mut egui::Ui| {
            browser::dropdown(ui, "cars source", widths[2], &source_text, &mut s.filter.source, sources)
        };
        let sort = |s: &mut Self, ui: &mut egui::Ui| {
            browser::dropdown(ui, "cars sort", widths[3], &sort_text, &mut s.sort, sorts)
        };
        browser::in_order(ui, self, &[&class, &drive, &source, &sort]);
    }

    /// The scopes of the filter bar: all cars, the favourites, the recent picks and the cars that cannot start (when
    /// there are some). Added by you is not one: the inspector's Source says it.
    fn scopes(&self) -> Vec<(Collection, &'static str)> {
        let mut out =
            vec![(Collection::All, "All"), (Collection::Favourites, "Favourites"), (Collection::Recent, "Recent")];
        if self.rows.iter().any(|r| !r.startable()) {
            out.push((Collection::CannotStart, "Cannot start"));
        }
        out
    }

    /// The scopes' counts for their hover text: the favourites and recent picks that are cars, the cars that can
    /// start and the ones that cannot start.
    fn scope_counts(&self, favourites: &[String], recent: &[String]) -> String {
        let known = |names: &[String]| names.iter().filter(|n| self.rows.iter().any(|r| r.name == **n)).count();
        let startable = self.rows.iter().filter(|r| r.startable()).count();
        let mut text = format!("All {startable} · Favourites {} · Recent {}", known(favourites), known(recent));
        if startable < self.rows.len() {
            text += &format!(" · Cannot start {}", self.rows.len() - startable);
        }
        text
    }

    /// The classes of the cars, newest to oldest.
    fn classes(&self) -> Vec<String> {
        let classes: BTreeSet<(usize, &str)> = self.rows.iter().map(|r| (r.rank, r.class.as_str())).collect();
        classes.into_iter().map(|(_, name)| name.to_owned()).collect()
    }

    /// The list and the inspector below the filter bar.
    fn body(&mut self, ui: &mut egui::Ui, env: &mut Env) -> Option<Action> {
        let (mut action, mut setups) = (None, None);
        let selected = self.rows.get(self.nav.cursor).and_then(|row| Some((row.clone(), env.cars.get(row.index)?)));
        let page = self.page;
        let (idle, confirm) = (self.idle, &mut self.confirm);
        let favourite = selected.as_ref().is_some_and(|(row, _)| env.favourites.contains(&row.name));
        let (previews, skins, root) = (&mut *env.previews, &mut *env.skins, env.root);
        // The inspector's content width: long values wrap to it instead of widening the inspector.
        let content = browser::inspector_content(ui.available_width());
        browser::inspector(
            ui,
            |ui| {
                if let Some((row, car)) = &selected {
                    if facts(ui, content, row, car, page, previews, skins, root) {
                        setups = Some(Action::Setups(row.index));
                    }
                }
            },
            |ui| {
                if let Some((row, car)) = &selected {
                    action = actions(ui, row, car, page, favourite, idle, confirm);
                }
            },
        );
        let chosen = self.list(ui, env.favourites, env.recent);
        chosen.or(action).or(setups)
    }

    /// The list with its header row and its hint bar; a car chosen or starred with the mouse.
    fn list(&mut self, ui: &mut egui::Ui, favourites: &[String], recent: &[String]) -> Option<Action> {
        let mut action = None;
        let collection = self.collection.clone().unwrap_or(Collection::All);
        let count = items(&self.lines).count();
        let searching = !self.filter.query.trim().is_empty();
        let shown = if searching { format!("{count} found in all cars") } else { format!("{count} shown") };
        // Inside a class every car has the class: the column tells where the car is from instead.
        let by_source = self.filter.class.is_some() && !searching;
        let keys = browser::hint_keys(self.page);
        browser::hint_bar(ui, &shown, &keys, |ui| {
            // A narrow list narrows the columns so the name keeps its room.
            let widths = if ui.available_width() < browser::NARROW { &COMPACT } else { &WIDTHS };
            browser::list_header(
                ui,
                "Name",
                widths,
                &[(if by_source { "From" } else { "Class" }, false), ("Model", false), ("Drive", false)],
            );
            if count == 0 {
                let empty = self.filter.query.trim().is_empty();
                let hint = match &collection {
                    Collection::Favourites if empty && favourites.is_empty() => {
                        "Click ☆ next to a car to keep it here."
                    }
                    Collection::Recent if empty && recent.is_empty() => "The cars you choose are listed here.",
                    _ => "Nothing matches.",
                };
                browser::empty_hint(ui, hint);
            }
            list_rows(ui, &mut self.nav, "cars", &self.lines, |ui, nav, range| {
                for at in range {
                    let k = match &self.lines[at] {
                        Line::Header(name) => {
                            header_line(ui, name);
                            continue;
                        }
                        Line::Row(k) => *k,
                    };
                    let row = &self.rows[k];
                    let (rect, response, star) = row_slot(ui, k);
                    let favourite = favourites.contains(&row.name);
                    draw_row(ui, rect, row, widths, by_source, k == nav.cursor, response.hovered(), favourite);
                    let response = match row.problem.as_deref() {
                        Some(problem) => response.on_hover_text(format!("cannot start: {problem}")),
                        None => response,
                    };
                    if star.clicked() {
                        action = Some(Action::Favourite(row.name.clone()));
                    } else if response.double_clicked() && row.startable() {
                        action = Some(Action::Choose(row.index));
                    } else if response.clicked() {
                        nav.point(k);
                    }
                }
            });
        });
        action
    }
}

/// The folder holding the car's files: its model's.
fn files_folder(car: &Car, root: &str) -> Option<PathBuf> {
    match &car.model_path {
        Some(path) => path.parent().map(PathBuf::from),
        None => rbr_formats::cars::resolve(std::path::Path::new(root.trim()), &format!("Cars\\{}", car.name)),
    }
}

/// What removing `car` from the player's files takes, when it is a car of the player's own (an added pack car
/// or a spec car; not a built-in car, which the next start would install again): the Cars page only.
fn removable(car: &Car) -> Option<RemovedCar> {
    match &car.physics {
        _ if Source::of(car) == Source::BuiltIn => None,
        catalog::Physics::Pack(path) if car.added => {
            path.file_name().map(|n| RemovedCar::Pack(n.to_string_lossy().into_owned()))
        }
        catalog::Physics::Spec(_) => car.vehicle_folder().map(|p| RemovedCar::Spec(p.to_path_buf())),
        _ => None,
    }
}

/// The inspector's scrolling part: the car turning, its name and class, and its facts in a panel, with (the page's) a
/// link to its setups. Whether that link was clicked.
#[allow(clippy::too_many_arguments)]
fn facts(
    ui: &mut egui::Ui,
    content: f32,
    row: &CarRow,
    car: &Car,
    page: bool,
    previews: &mut Previews,
    skins: &mut Skins,
    root: &str,
) -> bool {
    previews.car_ui(ui, car, skins.choice(car), root);
    browser::title(ui, &row.title, &row.group);
    let mut setups = false;
    kit::panel(ui, |rows| {
        skins.rows(rows, car);
        crate::car_sounds::row(rows, skins.home(), car);
        if page {
            rows.row("Setups", |ui| {
                let tip = "Use the Rally stage’s selected car spec. Your Rally car stays selected.";
                setups = kit::link(ui, "Manage…").on_hover_text(tip).clicked();
            });
        }
        rows.row("Drive", |ui| _ = ui.label(row.drive.map_or("unknown", Drive::label)));
        rows.row("Source", |ui| browser::fact_value(ui, content, &source(car)));
        if let Some(also) = car.found_in.get(1..).filter(|also| !also.is_empty()) {
            rows.row("Also in", |ui| browser::fact_value(ui, content, &also.join(", ")));
        }
        rows.row("Model", |ui| {
            match &row.model {
                Model::Own => ui.label("Own model"),
                Model::StandIn(why) => ui.label("Stand-in model").on_hover_text(why),
                Model::Missing => ui.label("None"),
            };
        });
        rows.row("Folder", |ui| match files_folder(car, root) {
            Some(path) => {
                if kit::link(ui, "Open").on_hover_text("Open the folder").clicked() {
                    crate::crash::open(path.as_os_str());
                }
                let font = theme::mono(11.0);
                let text =
                    browser::left_truncated(ui, &path.display().to_string(), &font, browser::folder_width(content));
                ui.label(RichText::new(text).font(font).color(TEXT_2)).on_hover_text(path.display().to_string());
            }
            None => _ = ui.label("not found"),
        });
    });
    setups
}

/// The inspector's pinned part: why the car cannot start, Favourite and the primary button, and the removal of an
/// added car (the page's) with its confirmation.
fn actions(
    ui: &mut egui::Ui,
    row: &CarRow,
    car: &Car,
    page: bool,
    favourite: bool,
    idle: bool,
    confirm: &mut Option<String>,
) -> Option<Action> {
    let mut action = None;
    if let Some(reason) = row.reason() {
        kit::status_dot(ui, theme::WARN, &format!("Cannot start: {reason}"));
        ui.add_space(8.0);
    }
    // The buttons wrap under each other when the inspector is narrow; one row when it fits.
    ui.horizontal_wrapped(|ui| {
        if favourite_button(ui, favourite).clicked() {
            action = Some(Action::Favourite(row.name.clone()));
        }
        let (label, tip) =
            if page { ("Drive this car", "Enter") } else { ("Choose car", "Enter, or a double click on the car") };
        if drive_button(ui, label, row.startable(), tip).clicked() {
            action = Some(Action::Choose(row.index));
        }
    });
    let Some(removable) = removable(car).filter(|_| page) else { return action };
    let pack = removable.confirm_key();
    ui.add_space(10.0);
    if confirm.as_deref() == Some(pack.as_str()) {
        let text = match &removable {
            RemovedCar::Spec(_) => {
                "Remove this car and its files from your vehicles folder? Nothing in the game folder is touched."
            }
            RemovedCar::Pack(_) => {
                "Remove this car and its model from your files? Nothing in the game folder is touched."
            }
        };
        ui.label(RichText::new(text).color(TEXT_2));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let remove = egui::Button::new(RichText::new("Remove").color(theme::ERROR));
            if ui.add_enabled(idle, remove).clicked() {
                action = Some(Action::Remove(removable.clone()));
            }
            if ui.button("Keep it").clicked() {
                *confirm = None;
            }
        });
    } else if ui.add_enabled(idle, egui::Button::new("Remove…")).on_hover_text("Added by you").clicked() {
        *confirm = Some(pack);
    }
    action
}

/// The right-aligned columns of the list, widths: class, model, drive.
const WIDTHS: [f32; 3] = [110.0, 92.0, 36.0];
/// The same columns for a narrow list: the name keeps the room.
const COMPACT: [f32; 3] = [84.0, 78.0, 32.0];

/// A car's row: its star, name, class, model and drive; the highlighted one filled.
#[allow(clippy::too_many_arguments)]
fn draw_row(
    ui: &egui::Ui,
    rect: Rect,
    row: &CarRow,
    widths: &[f32; 3],
    by_source: bool,
    cursor: bool,
    hovered: bool,
    favourite: bool,
) {
    let p = ui.painter();
    let (c, name_right) = browser::columns(rect, widths);
    let startable = row.startable();
    paint_selection(ui, rect, cursor, hovered);
    paint_star(p, Pos2::new(rect.left() + 14.0, rect.center().y), favourite, hovered || cursor);
    let (name_colour, dim) = if startable { (TEXT_LIST, TEXT_2) } else { (TEXT_DISABLED, TEXT_3) };
    let font = FontId::proportional(13.0);
    let title = browser::truncated(ui, &row.title, &font, name_right - browser::name_x(rect));
    paint_cell(p, rect, browser::name_x(rect), name_right, &title, font.clone(), name_colour);
    let third = if by_source { &row.source } else { &row.group };
    paint_cell(p, rect, c[0], c[1] - 8.0, third, font.clone(), dim);
    match (row.reason(), &row.model) {
        (Some(reason), _) => paint_cell(p, rect, c[1], c[2] - 8.0, reason, FontId::proportional(12.0), theme::WARN),
        (None, model) => {
            let (dot, word) = match model {
                Model::Own => (theme::GOOD, "Own"),
                Model::StandIn(_) => (theme::WARN, "Stand-in"),
                Model::Missing => (TEXT_3, "None"),
            };
            p.circle_filled(Pos2::new(c[1] + 3.0, rect.center().y), 3.0, dot);
            paint_cell(p, rect, c[1] + 14.0, c[2] - 8.0, word, font, dim);
        }
    }
    let drive = row.drive.map_or("—", Drive::label);
    paint_cell(p, rect, c[2], c[2] + widths[2], drive, theme::mono(11.0), dim);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(index: usize, name: &str, group: &str, kind: Source, problem: Option<&str>) -> CarRow {
        let (class, rank) = family(Some(group));
        CarRow {
            index,
            name: name.into(),
            title: name.into(),
            group: group.into(),
            class,
            rank,
            source: match kind {
                Source::Retail => "RBR 1.02".to_owned(),
                Source::Added => "Added".to_owned(),
                _ => format!("RSF {index}"),
            },
            kind,
            drive: Some(Drive::Awd),
            model: Model::Own,
            problem: problem.map(str::to_owned),
            added: kind == Source::Added,
            haystack: format!("{name} {group}").to_lowercase(),
        }
    }

    fn rows() -> Vec<CarRow> {
        vec![
            row(0, "Zeta", "Group A7", Source::RallySimFans, None),
            row(1, "Alpha", "Group A8", Source::RallySimFans, Some("not downloaded in RallySimFans")),
            row(2, "Beta", "WRC 2.0", Source::Retail, None),
            row(3, "Gamma", "Group A6", Source::RallySimFans, None),
            row(4, "Delta", "WRC 2.0", Source::Added, None),
        ]
    }

    #[test]
    fn each_car_maps_to_its_source_and_says_it() {
        let car =
            |physics, rsf_id, added| Car { physics, rsf_id, added, slot: 5, name: "Delta".into(), ..Car::default() };
        let pack = |rsf_id: Option<u32>, added: bool| car(catalog::Physics::Pack("/cars/delta".into()), rsf_id, added);
        assert_eq!(Source::of(&car(catalog::Physics::Archive, None, false)), Source::Retail);
        assert_eq!(source(&car(catalog::Physics::Archive, None, false)), "RBR 1.02, slot 5");
        assert_eq!(Source::of(&pack(Some(94), false)), Source::RallySimFans);
        assert_eq!(source(&pack(Some(94), false)), "RallySimFans install, car 94");
        assert_eq!(source(&pack(None, false)), "RallySimFans install");
        assert_eq!(Source::of(&pack(Some(94), true)), Source::Added);
        assert_eq!(source(&pack(None, true)), "Added by you, in your cars folder");
        let imported = car(catalog::Physics::Pack("/cars/R2 (Assetto Corsa)".into()), None, true);
        assert_eq!(source(&imported), "Added by you · Assetto Corsa import");
        let spec = car(catalog::Physics::Spec("/h/vehicles/delta/car.json".into()), None, true);
        assert_eq!(Source::of(&spec), Source::Added);
        assert_eq!(source(&spec), "Added by you, car spec in vehicles/delta");
        let row = CarRow::new(0, &spec);
        assert_eq!((row.kind, row.added, row.startable()), (Source::Added, true, false));
        // A spec car from Assetto Corsa (`vehicles/ac-<car>/`) says both.
        let ac_spec = car(catalog::Physics::Spec("/h/vehicles/ac-r2_ford_fiesta_2020/car.json".into()), None, true);
        assert_eq!(
            source(&ac_spec),
            "Added by you · Assetto Corsa import, car spec in vehicles/ac-r2_ford_fiesta_2020"
        );
        assert_eq!(CarRow::new(0, &ac_spec).source, "Added assetto corsa ac import");
        // A built-in car (its folder's name) is its own source, and not the player's to remove.
        let own = car(catalog::Physics::Spec("/h/vehicles/vw-golf-ii-gti-16v-gra/car.json".into()), None, true);
        assert_eq!(Source::of(&own), Source::BuiltIn);
        assert_eq!(source(&own), "Built in, updated with the game");
        assert_eq!(removable(&own), None);
        assert_eq!(removable(&spec), Some(RemovedCar::Spec("/h/vehicles/delta".into())));
    }

    #[test]
    fn the_source_filter_lists_each_source() {
        let rows = rows();
        assert_eq!(
            rows.iter().map(|r| r.kind).collect::<Vec<_>>(),
            [Source::RallySimFans, Source::RallySimFans, Source::Retail, Source::RallySimFans, Source::Added,]
        );
        // The options list only the sources with a row, each with its startable count.
        assert_eq!(sources(&rows), [(Source::Retail, 1), (Source::RallySimFans, 2), (Source::Added, 1)]);
        let list = |source| {
            let filter = Filter { source, ..Filter::default() };
            names(&rows, &lines(&rows, &Collection::All, &filter, Sort::Name, &[], &[]))
        };
        assert_eq!(list(None), ["Beta", "Delta", "Gamma", "Zeta"]);
        assert_eq!(list(Some(Source::Retail)), ["Beta"]);
        assert_eq!(list(Some(Source::RallySimFans)), ["Gamma", "Zeta"]);
        assert_eq!(list(Some(Source::Added)), ["Delta"]);
        // The blocked cars have their own collection, narrowed by source too.
        let blocked = |source| {
            let filter = Filter { source, ..Filter::default() };
            names(&rows, &lines(&rows, &Collection::CannotStart, &filter, Sort::Name, &[], &[]))
        };
        assert_eq!(blocked(None), ["Alpha"]);
        assert_eq!(blocked(Some(Source::RallySimFans)), ["Alpha"]);
        assert!(blocked(Some(Source::Retail)).is_empty());
        // A search keeps the source, like the drive: "a" matches every name.
        let found = |source| {
            let filter = Filter { query: "a".into(), source, ..Filter::default() };
            names(&rows, &lines(&rows, &Collection::All, &filter, Sort::Name, &[], &[]))
        };
        assert_eq!(found(Some(Source::Retail)), ["#WRC 2.0", "Beta"]);
        assert_eq!(found(Some(Source::RallySimFans)), ["#Group A", "Gamma", "Zeta", "#Cannot start", "Alpha"]);
        assert_eq!(found(Some(Source::Added)), ["#WRC 2.0", "Delta"]);
    }

    #[test]
    fn restoring_an_unknown_or_missing_source_picks_all_sources() {
        let mut browser = CarBrowser::default();
        browser.set_rows(rows());
        browser.open_on(Target::Drive, 0, &[], None);
        let mut state = browser.state();
        state.source = "No such source".into();
        browser.restore(&state);
        assert_eq!(browser.filter.source, None);
        state.source = Source::Added.label().into();
        browser.restore(&state);
        assert_eq!(browser.filter.source, Some(Source::Added));
        assert_eq!(browser.state().source, Source::Added.label());
    }

    #[test]
    fn reopening_and_restoring_keep_the_car_picker_state() {
        let mut browser = CarBrowser::default();
        browser.set_rows(rows());
        browser.open_on(Target::Drive, 0, &[], None);
        browser.collection = Some(Collection::Favourites);
        browser.filter = Filter {
            query: "gamma".into(),
            drive: Some(Drive::Awd),
            class: Some("Group A".into()),
            source: Some(Source::RallySimFans),
        };
        browser.sort = Sort::Recent;
        browser.nav.restore(3, 90.0);
        browser.refresh(&[], &[]);
        let state = browser.state();
        browser.open = false;
        browser.open_on(Target::Championship, 0, &["Zeta".into()], None);
        browser.refresh(&[], &[]);
        assert_eq!(browser.state(), state);
        assert_eq!(browser.target, Target::Championship);
        let mut restored = CarBrowser::default();
        let mut rows = rows();
        rows.swap(0, 3);
        restored.set_rows(rows);
        restored.restore(&state);
        restored.open_on(Target::Drive, 0, &[], None);
        restored.refresh(&[], &[]);
        assert_eq!(restored.state(), state, "highlight follows the car name across catalogue changes");
        restored.open_on(Target::Drive, 0, &[], Some(Collection::Favourites));
        assert_eq!(restored.collection, Some(Collection::Favourites));
        assert!(restored.filter.query.is_empty());
        assert_eq!(restored.sort, Sort::Recent);
    }

    fn names(rows: &[CarRow], lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| match l {
                Line::Header(h) => format!("#{h}"),
                Line::Row(k) => rows[*k].name.clone(),
            })
            .collect()
    }

    #[test]
    fn the_a_groups_share_a_class_of_the_cars_that_can_start() {
        let rows = rows();
        let class = Filter { class: Some("Group A".into()), ..Filter::default() };
        let found = lines(&rows, &Collection::All, &class, Sort::Name, &[], &[]);
        assert_eq!(names(&rows, &found), ["Gamma", "Zeta"]);
        let blocked = lines(&rows, &Collection::CannotStart, &Filter::default(), Sort::Name, &[], &[]);
        assert_eq!(names(&rows, &blocked), ["Alpha"]);
        let rwd = Filter { drive: Some(Drive::Rwd), ..Filter::default() };
        assert!(lines(&rows, &Collection::CannotStart, &rwd, Sort::Name, &[], &[]).is_empty());
    }

    #[test]
    fn a_search_covers_every_car_by_class() {
        let rows = rows();
        let filter = Filter { query: "group a".into(), ..Filter::default() };
        let found = lines(&rows, &Collection::Favourites, &filter, Sort::Name, &["Zeta".into()], &[]);
        assert_eq!(names(&rows, &found), ["#Favourites", "Zeta", "#Group A", "Gamma", "#Cannot start", "Alpha"]);
    }

    #[test]
    fn the_filter_bar_orders_classes_newest_first_and_offers_what_exists() {
        let mut browser = CarBrowser::for_page();
        browser.set_rows(rows());
        assert_eq!(browser.classes(), ["WRC 2.0", "Group A"]);
        let scopes: Vec<&str> = browser.scopes().iter().map(|(_, l)| *l).collect();
        assert_eq!(scopes, ["All", "Favourites", "Recent", "Cannot start"]);
        browser.rows[0].added = true;
        assert_eq!(browser.scopes().len(), 4, "added cars are no scope");
    }

    #[test]
    fn drive_words_of_rsf_parse() {
        assert_eq!(Drive::parse("AWD with torque split"), Some(Drive::Awd));
        assert_eq!(Drive::parse("fwd"), Some(Drive::Fwd));
        assert_eq!(Drive::parse("?"), None);
    }

    /// A retail car, an RSF one and an added one, each with its own model: what the Source screenshots draw.
    fn source_cars() -> (Vec<Car>, Vec<CarRow>) {
        let model =
            || rbr_formats::car_pack::Model { entry: rbr_formats::car_pack::model_entry("evo", "evo"), fallback: None };
        let cars = vec![
            Car {
                name: "XSARA".into(),
                physics: catalog::Physics::Archive,
                model: Ok(model()),
                group: Some("WRC 2.0".into()),
                drive_train: Some("AWD".into()),
                ..Car::default()
            },
            Car {
                name: "Fabia".into(),
                physics: catalog::Physics::Pack("/cars/fabia".into()),
                model: Ok(model()),
                rsf_id: Some(12),
                group: Some("Rally 2".into()),
                drive_train: Some("FWD".into()),
                ..Car::default()
            },
            Car {
                name: "Delta".into(),
                physics: catalog::Physics::Pack("/cars/delta".into()),
                model: Ok(model()),
                added: true,
                group: Some("Group B".into()),
                drive_train: Some("RWD".into()),
                ..Car::default()
            },
        ];
        let rows = cars.iter().enumerate().map(|(index, car)| CarRow::new(index, car)).collect();
        (cars, rows)
    }

    /// The Source dropdown closed on "All sources", on the longest label and open: `DIR/car-source-*.png`
    /// (`RBR_LAUNCHER_SOURCE_SHOTS=DIR`, needs a graphics adapter). Look at them: the dropdown fits its width
    /// next to the other dropdowns at the default window size.
    #[test]
    fn source_screenshots() {
        let Some(dir) = std::env::var_os("RBR_LAUNCHER_SOURCE_SHOTS").map(std::path::PathBuf::from) else {
            return;
        };
        let draw = |ctx: &egui::Context,
                    browser: &mut CarBrowser,
                    cars: &[Car],
                    previews: &mut Previews,
                    skins: &mut Skins| {
            ctx.root_ui(|root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let env = Env {
                        heading: format!("{} cars", cars.len()),
                        cars,
                        favourites: &[],
                        recent: &[],
                        previews: &mut *previews,
                        skins: &mut *skins,
                        root: "/nonexistent",
                    };
                    browser.ui(ui, env)
                })
            });
        };
        for (name, source) in [("all", None), ("selected", Some(Source::Added))] {
            let (cars, rows) = source_cars();
            let mut browser = CarBrowser::default();
            browser.set_rows(rows);
            browser.open_on(Target::Drive, 0, &[], Some(Collection::All));
            browser.filter.source = source;
            let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
            let mut skins = Skins::new(crate::test_dir("car-source"), Default::default());
            let rgba = crate::capture::draw(|ctx| draw(ctx, &mut browser, &cars, &mut previews, &mut skins)).unwrap();
            crate::capture::write_png(&dir.join(format!("car-source-{name}.png")), &rgba).unwrap();
        }
        // The open menu: a click on the Source dropdown, the filter bar's rightmost one.
        let click = crate::browser::find_popup_click(
            |ctx| {
                let (cars, rows) = source_cars();
                let mut browser = CarBrowser::default();
                browser.set_rows(rows);
                browser.open_on(Target::Drive, 0, &[], Some(Collection::All));
                let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
                let mut skins = Skins::new(crate::test_dir("car-source"), Default::default());
                draw(ctx, &mut browser, &cars, &mut previews, &mut skins)
            },
            1260.0 - 118.0 - 8.0 - 112.0 / 2.0,
        )
        .expect("the Source dropdown opens");
        let (cars, rows) = source_cars();
        let mut browser = CarBrowser::default();
        browser.set_rows(rows);
        browser.open_on(Target::Drive, 0, &[], Some(Collection::All));
        let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
        let mut skins = Skins::new(crate::test_dir("car-source"), Default::default());
        let rgba =
            crate::capture::draw_clicking(|ctx| draw(ctx, &mut browser, &cars, &mut previews, &mut skins), &[click])
                .unwrap();
        crate::capture::write_png(&dir.join("car-source-open.png"), &rgba).unwrap();
    }
}
