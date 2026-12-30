//! The stage browser: the Stages page, or the picker the Drive, Circuit and Championship pages open. A page header, a
//! filter bar (search, the scopes all / favourites / recent / added / circuits / cannot start, surface, country, length
//! and sort), the list with its header row and key hints, and the highlighted stage's inspector on the right (its
//! picture, facts and buttons).
//!
//! [`lines`] makes the list from the rows and what the player filtered, apart from any drawing. The list draws only its
//! visible rows, so a full RallySimFans install (about 450 stages) opens and filters at once. A click or the arrow keys
//! and Page Up/Down move the highlight, Enter or a double click chooses, Ctrl/Cmd+D
//! favourites, Escape goes back without choosing. A stage that cannot start is listed greyed with its reason, under
//! "Cannot start", and last in the favourites, the recent picks and a search.

use std::collections::BTreeMap;

use egui::{Color32, FontId, Pos2, Rect, RichText};
use rbr_lang::t;

use crate::browser::{
    self, block, drive_button, favourite_button, header_line, items, key_action, list_rows, paint_cell,
    paint_selection, paint_star, random_row, row_slot, step_nav, Line, Nav,
};
use crate::btb::Import;
use crate::catalog::{Map, Origin};
use crate::kit;
use crate::preview::{self, Previews};
use crate::theme::{self, TEXT_2, TEXT_3, TEXT_DISABLED, TEXT_LIST};

/// A surface's name: 0 gravel, 1 tarmac, 2 snow.
pub fn surface_label(surface: u32) -> &'static str {
    match surface {
        0 => t!("common.gravel"),
        1 => t!("common.tarmac"),
        _ => t!("common.snow"),
    }
}

const SURFACE_DOTS: [Color32; 3] =
    [Color32::from_rgb(190, 145, 95), Color32::from_rgb(150, 155, 170), Color32::from_rgb(185, 215, 250)];

/// A country's name by its ISO code, for the ones RallySimFans gives its stages; the code itself for another.
pub fn country_name(code: &str) -> &str {
    match code.to_ascii_uppercase().as_str() {
        "AR" => t!("stages.countries.ar"),
        "AT" => t!("stages.countries.at"),
        "AU" => t!("stages.countries.au"),
        "BE" => t!("stages.countries.be"),
        "BR" => t!("stages.countries.br"),
        "CA" => t!("stages.countries.ca"),
        "CH" => t!("stages.countries.ch"),
        "CN" => t!("stages.countries.cn"),
        "CY" => t!("stages.countries.cy"),
        "CZ" => t!("stages.countries.cz"),
        "DE" => t!("stages.countries.de"),
        "EE" => t!("stages.countries.ee"),
        "ES" => t!("stages.countries.es"),
        "FI" => t!("stages.countries.fi"),
        "FR" => t!("stages.countries.fr"),
        "GB" => t!("stages.countries.gb"),
        "GR" => t!("stages.countries.gr"),
        "HU" => t!("stages.countries.hu"),
        "IE" => t!("stages.countries.ie"),
        "IT" => t!("stages.countries.it"),
        "JP" => t!("stages.countries.jp"),
        "KE" => t!("stages.countries.ke"),
        "LB" => t!("stages.countries.lb"),
        "LT" => t!("stages.countries.lt"),
        "LV" => t!("stages.countries.lv"),
        "MC" => t!("stages.countries.mc"),
        "MG" => t!("stages.countries.mg"),
        "MX" => t!("stages.countries.mx"),
        "NL" => t!("stages.countries.nl"),
        "NZ" => t!("stages.countries.nz"),
        "PL" => t!("stages.countries.pl"),
        "PT" => t!("stages.countries.pt"),
        "RO" => t!("stages.countries.ro"),
        "SE" => t!("stages.countries.se"),
        "SI" => t!("stages.countries.si"),
        "SK" => t!("stages.countries.sk"),
        "SM" => t!("stages.countries.sm"),
        "UA" => t!("stages.countries.ua"),
        "US" => t!("stages.countries.us"),
        _ => code,
    }
}

/// The country of a retail map, by its base map (the game's menus group them by rally).
fn retail_country(map: u32) -> Option<&'static str> {
    Some(match rbr_render::stage_picture::base_map(map) {
        10..=15 => "FI",
        20..=25 => "GB",
        31..=36 => "AU",
        41..=46 => "FR",
        51..=56 => "JP",
        61..=66 => "US",
        _ => return None,
    })
}

/// One stage of the catalog as the browser lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct StageRow {
    /// Its position in the catalog's maps.
    pub index: usize,
    pub number: u32,
    pub name: String,
    /// The country's code, upper case.
    pub country: Option<String>,
    pub author: Option<String>,
    /// A 1.02 stage, not a RallySimFans one.
    pub retail: bool,
    /// A BTB stage (`crate::btb`).
    pub btb: bool,
    /// The game a BTB stage was converted from (`Btb::import`).
    pub import: Option<Import>,
    pub km: Option<f32>,
    /// 0 gravel, 1 tarmac, 2 snow.
    pub surface: u32,
    /// Why it cannot start.
    pub problem: Option<String>,
    /// A BTB stage that looks like a circuit and is not marked as one (`rbr_btb::circuit`): the circuit browser's.
    pub candidate: bool,
    /// The stage's folder, when it has one of its own (not a retail stage).
    pub folder: Option<std::path::PathBuf>,
    /// Added by the player to `<files>/tracks/` and a circuit by its files: set by the Stages page, which has
    /// collections for them.
    pub added: bool,
    /// Of the added ones, a ReRBR pack's (`official`).
    pub pack: bool,
    pub circuit: bool,
    /// What the search matches, lower case.
    haystack: String,
}

impl StageRow {
    /// The row of map `index`, `problem` its reason not to start ([`catalog::Catalog::availability`]).
    pub fn new(index: usize, map: &Map, problem: Option<String>) -> StageRow {
        let (country, author, km) = match &map.origin {
            Origin::Community(stage) => {
                (stage.country.as_ref().map(|c| c.to_uppercase()), stage.author.clone(), stage.length)
            }
            Origin::Btb(btb) => (btb.country.clone(), btb.author.clone(), btb.km),
            Origin::Retail => (
                retail_country(map.number).map(str::to_owned),
                Some("Warthog Games".to_owned()),
                preview::game_length(map.number).map(|m| m / 1000.0),
            ),
        };
        let name = map.name();
        let folder = match &map.origin {
            Origin::Community(stage) => Some(stage.folder.clone()),
            Origin::Btb(btb) => Some(btb.folder.clone()),
            Origin::Retail => None,
        };
        let origin = match &map.origin {
            Origin::Community(_) => "rsf rallysimfans",
            Origin::Btb(btb) if btb.import == Some(Import::AssettoCorsa) => "assetto corsa ac import",
            Origin::Btb(btb) if btb.import == Some(Import::DirtRally) => "dirt rally dr import",
            Origin::Btb(btb) if btb.import == Some(Import::AssettoCorsaRally) => "assetto corsa rally acr import",
            Origin::Btb(_) => "rsf btb",
            Origin::Retail => "retail 1.02",
        };
        let place = country.as_deref().map(|c| format!("{c} {}", country_name(c))).unwrap_or_default();
        let mut haystack =
            format!("{name} {} {place} {} {origin}", map.number, author.as_deref().unwrap_or("")).to_lowercase();
        if map.free_roam() {
            haystack.push_str(&format!(" {} freeroam", t!("stages.free_roam").to_lowercase()));
        }
        StageRow {
            index,
            number: map.number,
            name,
            country,
            author,
            retail: matches!(map.origin, Origin::Retail),
            btb: matches!(map.origin, Origin::Btb(_)),
            import: map.btb().and_then(|btb| btb.import),
            km,
            surface: map.surface().min(2),
            problem: problem.map(plain_problem),
            candidate: false,
            folder,
            added: false,
            pack: false,
            circuit: false,
            haystack,
        }
    }

    /// The country's name, or "No country".
    pub fn country_name(&self) -> &str {
        self.country.as_deref().map_or(t!("stages.no_country"), country_name)
    }

    pub fn startable(&self) -> bool {
        self.problem.is_none()
    }
}

/// A stage's reason not to start in the player's words (`--list` prints it as it is).
fn plain_problem(problem: String) -> String {
    if problem.contains("textures are in") && problem.contains("encrypted by RallySimFans") {
        t!("stages.encrypted_textures").into()
    } else if problem.contains("encrypted by RallySimFans") {
        t!("stages.encrypted").into()
    } else if problem.contains("weather row") {
        t!("stages.no_weather_row").into()
    } else {
        problem
    }
}

/// The stage length filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Length {
    #[default]
    Any,
    Short,
    Medium,
    Long,
    Longest,
}

impl Length {
    /// The word for the filter bar's dropdown.
    pub fn long_label(self) -> &'static str {
        match self {
            Length::Any => t!("stages.any_length"),
            other => other.label(),
        }
    }

    pub const ALL: [Length; 5] = [Length::Any, Length::Short, Length::Medium, Length::Long, Length::Longest];

    pub fn label(self) -> &'static str {
        match self {
            Length::Any => t!("stages.length_any"),
            Length::Short => "< 5 km",
            Length::Medium => "5-10 km",
            Length::Long => "10-15 km",
            Length::Longest => "> 15 km",
        }
    }

    /// Whether a stage of `km` passes; one of unknown length passes only `Any`.
    pub fn contains(self, km: Option<f32>) -> bool {
        let range = match self {
            Length::Any => return true,
            Length::Short => 0.0..5.0,
            Length::Medium => 5.0..10.0,
            Length::Long => 10.0..15.0,
            Length::Longest => 15.0..f32::INFINITY,
        };
        km.is_some_and(|km| range.contains(&km))
    }
}

/// Where a stage comes from, as the Source dropdown and the inspector say it: one label in both places so the
/// words cannot drift. A BTB stage of the player's folder is "Added by you", whether or not it looks like a
/// BTB stage; an import keeps whose game it was converted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Retail,
    RallySimFans,
    RallySimFansBtb,
    Added,
    /// A ReRBR pack's (`official`).
    Pack,
    AssettoCorsa,
    DirtRally,
    AssettoCorsaRally,
}

impl Source {
    const ALL: [Source; 8] = [
        Source::Pack,
        Source::Retail,
        Source::RallySimFans,
        Source::RallySimFansBtb,
        Source::Added,
        Source::AssettoCorsa,
        Source::DirtRally,
        Source::AssettoCorsaRally,
    ];

    /// The word for the filter bar's dropdown and the inspector's Source.
    pub fn label(self) -> &'static str {
        match self {
            Source::Added => t!("browser.added_by_you"),
            Source::AssettoCorsa => t!("stages.assetto_corsa_import"),
            Source::DirtRally => t!("stages.dirt_rally_import"),
            Source::AssettoCorsaRally => t!("stages.assetto_corsa_rally_import"),
            // The others are names.
            named => named.word(),
        }
    }

    /// The word the filter is saved with.
    fn word(self) -> &'static str {
        match self {
            Source::Retail => "RBR 1.02",
            Source::RallySimFans => "RallySimFans",
            Source::RallySimFansBtb => "RallySimFans · BTB",
            Source::Pack => crate::official::SOURCE,
            Source::Added => "Added by you",
            Source::AssettoCorsa => "Assetto Corsa import",
            Source::DirtRally => "DiRT Rally import",
            Source::AssettoCorsaRally => "Assetto Corsa Rally import",
        }
    }

    fn from_word(word: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|s| s.word() == word)
    }

    /// The source of `row`.
    pub fn of(row: &StageRow) -> Source {
        match (row.retail, row.btb, row.added) {
            (true, ..) => Source::Retail,
            _ if row.pack => Source::Pack,
            _ if row.import == Some(Import::AssettoCorsa) => Source::AssettoCorsa,
            _ if row.import == Some(Import::DirtRally) => Source::DirtRally,
            _ if row.import == Some(Import::AssettoCorsaRally) => Source::AssettoCorsaRally,
            (_, _, true) => Source::Added,
            (_, true, false) => Source::RallySimFansBtb,
            _ => Source::RallySimFans,
        }
    }
}

/// What the player narrowed the list to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Filter {
    /// Words that must all be in the stage's name, number, country, author or origin; they search every stage.
    pub query: String,
    pub surface: Option<u32>,
    pub length: Length,
    /// A country by its code (`Some(None)`: the stages without one).
    pub country: Option<Option<String>>,
    /// A source picked (`None`: all sources).
    pub source: Option<Source>,
}

impl Filter {
    fn accepts(&self, row: &StageRow) -> bool {
        self.surface.is_none_or(|s| row.surface == s)
            && self.length.contains(row.km)
            && self.country.as_ref().is_none_or(|c| row.country == *c)
            && self.source.is_none_or(|s| Source::of(row) == s)
    }
}

/// How a list is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    /// The shortest first, those of unknown length last.
    Length,
    /// The ones driven most recently first.
    Recent,
    /// The highest map number first: RSF numbers its maps as it adds them.
    Newest,
}

impl Sort {
    fn word(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Length => "length",
            Self::Recent => "recent",
            Self::Newest => "newest",
        }
    }
    fn from_word(word: &str) -> Self {
        match word {
            "length" => Self::Length,
            "recent" => Self::Recent,
            "newest" => Self::Newest,
            _ => Self::Name,
        }
    }

    const ALL: [Sort; 4] = [Sort::Name, Sort::Length, Sort::Recent, Sort::Newest];

    fn label(self) -> &'static str {
        match self {
            Sort::Name => t!("browser.sort_name"),
            Sort::Length => t!("common.length"),
            Sort::Recent => t!("browser.sort_recent"),
            Sort::Newest => t!("stages.sort_newest"),
        }
    }
}

/// A set of stages the filter bar's scopes offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Collection {
    Favourites,
    Recent,
    All,
    /// A country, by its code (`None`: the stages without one).
    Country(Option<String>),
    CannotStart,
    /// The circuits by their files (the Stages page's).
    Circuits,
}

/// The list of `collection` for `filter` sorted by `sort`. `favourites` and `recent` are map numbers, in the order
/// starred and newest first. A search covers every stage whatever the collection: the favourites first, then each
/// country, then the ones that cannot start.
pub fn lines(
    rows: &[StageRow],
    collection: &Collection,
    filter: &Filter,
    sort: Sort,
    favourites: &[u32],
    recent: &[u32],
) -> Vec<Line> {
    let words: Vec<String> = filter.query.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let accepted = |k: &usize| filter.accepts(&rows[*k]);
    // A search covers every stage whatever the country: only the surface, the length and the source narrow it.
    // The source is a plain filter like the surface, not a scope like the country, so a search keeps it.
    let searched = |k: &usize| Filter { country: None, ..filter.clone() }.accepts(&rows[*k]);
    let sorted = |mut members: Vec<usize>| {
        match sort {
            Sort::Name => members.sort_by_cached_key(|&k| (rows[k].name.to_lowercase(), rows[k].number)),
            Sort::Length => members.sort_by(|&a, &b| {
                let km = |k: usize| rows[k].km.unwrap_or(f32::INFINITY);
                km(a).total_cmp(&km(b)).then_with(|| rows[a].name.cmp(&rows[b].name))
            }),
            Sort::Newest => members.sort_by_key(|&k| std::cmp::Reverse(rows[k].number)),
            Sort::Recent => members.sort_by_cached_key(|&k| {
                (recent.iter().position(|&n| n == rows[k].number).unwrap_or(usize::MAX), rows[k].name.to_lowercase())
            }),
        }
        members
    };
    let split =
        |members: Vec<usize>| -> (Vec<usize>, Vec<usize>) { members.into_iter().partition(|&k| rows[k].startable()) };
    let mut out = Vec::new();
    if !words.is_empty() {
        let found = (0..rows.len()).filter(|&k| words.iter().all(|w| rows[k].haystack.contains(w.as_str())));
        let (ok, blocked) = split(found.filter(searched).collect());
        if sort == Sort::Newest {
            out.extend(block(None, sorted(ok)));
            out.extend(block(Some(t!("browser.cannot_start")), sorted(blocked)));
            return out;
        }
        let (starred, rest): (Vec<usize>, Vec<usize>) =
            ok.into_iter().partition(|&k| favourites.contains(&rows[k].number));
        out.extend(block(Some(t!("browser.favourites")), sorted(starred)));
        let mut countries: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for k in rest {
            countries.entry(rows[k].country_name()).or_default().push(k);
        }
        for (name, members) in countries {
            out.extend(block(Some(name), sorted(members)));
        }
        out.extend(block(Some(t!("browser.cannot_start")), sorted(blocked)));
        return out;
    }
    match collection {
        Collection::Favourites | Collection::Recent => {
            let starred = *collection == Collection::Favourites;
            let numbers = if starred { favourites } else { recent };
            let found = numbers.iter().filter_map(|n| rows.iter().position(|r| r.number == *n)).filter(accepted);
            let (ok, blocked) = split(found.collect());
            // The recent picks keep their order of use whatever the sort says.
            let (ok, blocked) = if starred { (sorted(ok), sorted(blocked)) } else { (ok, blocked) };
            out.extend(block(None, ok));
            out.extend(block(Some(t!("browser.cannot_start")), blocked));
        }
        Collection::Circuits => {
            let (ok, blocked) = split((0..rows.len()).filter(|&k| rows[k].circuit).filter(accepted).collect());
            out.extend(block(None, sorted(ok)));
            out.extend(block(Some(t!("browser.cannot_start")), sorted(blocked)));
        }
        Collection::All | Collection::Country(_) => {
            let wanted = |r: &StageRow| match collection {
                Collection::Country(code) => r.country == *code,
                _ => true,
            };
            let members = (0..rows.len()).filter(|&k| rows[k].startable() && wanted(&rows[k])).filter(accepted);
            out.extend(block(None, sorted(members.collect())));
        }
        Collection::CannotStart => {
            let members = (0..rows.len()).filter(|&k| !rows[k].startable()).filter(accepted);
            out.extend(block(None, sorted(members.collect())));
        }
    }
    out
}

/// What the browser asks of the Drive page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Choose the map at this position of the catalog and go back.
    Choose(usize),
    /// Star or unstar the map with this number.
    Favourite(u32),
    /// Go back without choosing.
    Back,
}

/// What the page gives the browser to draw.
pub struct Env<'a> {
    pub maps: &'a [Map],
    /// Map numbers: starred in that order, and recently chosen newest first.
    pub favourites: &'a [u32],
    pub recent: &'a [u32],
    pub previews: &'a mut Previews,
    /// The detail panel's rows under the picture for a stage (its weathers, whether it was driven).
    pub facts: &'a dyn Fn(&StageRow) -> Vec<(&'static str, String)>,
}

/// What a list was made for.
type Made = (Collection, Filter, Sort, Vec<u32>, Vec<u32>);

pub struct StageBrowser {
    pub open: bool,
    /// Whose stage it chooses: the Drive page's, or one of the championship's itinerary.
    pub target: crate::car_browser::Target,
    rows: Vec<StageRow>,
    collection: Collection,
    filter: Filter,
    sort: Sort,
    lines: Vec<Line>,
    made: Option<Made>,
    /// The highlighted stage (its position in the catalog) and the list's scrolling.
    nav: Nav,
    /// Focus the search box on the next draw.
    focus: bool,
    visited: bool,
    /// The Stages page's browser: a page, not a picker (no Back, no Random), with the stage's facts and its removal.
    page: bool,
    /// The added stage (its map number) whose removal is being confirmed.
    confirm: Option<u32>,
    /// The added stage (its position in the catalog) the player confirmed removing: the page takes it.
    pub removal: Option<usize>,
    /// The Stages page's subtitle: how many stages, how many added.
    pub heading: String,
    /// "Get more stages…" was pressed: the page takes it.
    pub get_more: bool,
}

impl Default for StageBrowser {
    fn default() -> Self {
        StageBrowser {
            open: false,
            target: crate::car_browser::Target::Drive,
            rows: Vec::new(),
            collection: Collection::All,
            filter: Filter::default(),
            sort: Sort::Name,
            lines: Vec::new(),
            made: None,
            nav: Nav::default(),
            focus: false,
            visited: false,
            page: false,
            confirm: None,
            removal: None,
            heading: String::new(),
            get_more: false,
        }
    }
}

impl StageBrowser {
    /// Lists the stages: each map of the catalog with its reason not to start.
    pub fn set_rows(&mut self, rows: Vec<StageRow>) {
        let state = self.state();
        self.rows = rows;
        self.made = None;
        self.restore(&state);
    }

    pub fn row(&self, index: usize) -> Option<&StageRow> {
        self.rows.get(index)
    }

    /// The position of the stage with `number` in the list (the catalog's position, in the Drive page's browser).
    pub fn position(&self, number: u32) -> Option<usize> {
        self.rows.iter().position(|r| r.number == number)
    }

    /// Whether the browser picks a circuit, which its texts then say in place of a stage.
    fn circuits(&self) -> bool {
        self.target == crate::car_browser::Target::Circuit
    }

    pub fn state(&self) -> crate::browser_state::State {
        if !self.visited {
            return Default::default();
        }
        use crate::browser_state::State;
        let collection = match &self.collection {
            Collection::Favourites => "favourites".into(),
            Collection::Recent => "recent".into(),
            Collection::All => "all".into(),
            Collection::CannotStart => "unavailable".into(),
            Collection::Circuits => "circuits".into(),
            Collection::Country(code) => format!("country:{}", code.as_deref().unwrap_or("")),
        };
        State {
            collection: Some(collection),
            query: self.filter.query.clone(),
            sort: self.sort.word().into(),
            filter: self.filter.surface.map(|n| n.to_string()).unwrap_or_default(),
            length: (self.filter.length as usize).to_string(),
            class: match &self.filter.country {
                None => String::new(),
                Some(code) => code.clone().unwrap_or_else(|| "-".to_owned()),
            },
            source: self.filter.source.map(|s| s.word().to_owned()).unwrap_or_default(),
            selected: self.rows.get(self.nav.cursor).map(|r| r.number.to_string()),
            scroll: self.nav.offset(),
        }
    }

    pub fn restore(&mut self, state: &crate::browser_state::State) {
        let Some(collection) = state.collection.as_deref() else { return };
        // A country kept as the collection (an older save) is the country dropdown now.
        let old_country = collection.strip_prefix("country:").map(|c| (!c.is_empty()).then(|| c.to_owned()));
        self.collection = match collection {
            "favourites" => Collection::Favourites,
            "recent" => Collection::Recent,
            "unavailable" => Collection::CannotStart,
            "circuits" => Collection::Circuits,
            _ => Collection::All,
        };
        let country = match state.class.as_str() {
            "" => old_country,
            "-" => Some(None),
            code => Some(Some(code.to_owned())),
        };
        let country = country.filter(|c| self.rows.iter().any(|r| r.country == *c));
        let source = state.source.as_str();
        let source = (!source.is_empty()).then(|| Source::from_word(source)).flatten();
        let source = source.filter(|s| self.rows.iter().any(|r| Source::of(r) == *s));
        self.filter = Filter {
            query: state.query.clone(),
            surface: state.filter.parse().ok().filter(|n| *n < 3),
            length: state.length.parse::<usize>().ok().and_then(|n| Length::ALL.get(n)).copied().unwrap_or_default(),
            country,
            source,
        };
        self.sort = Sort::from_word(&state.sort);
        let number = state.selected.as_deref().and_then(|s| s.parse::<u32>().ok());
        let cursor = self.rows.iter().position(|r| Some(r.number) == number).unwrap_or(0);
        self.nav.restore(cursor, state.scroll);
        self.visited = true;
        self.made = None;
    }

    /// The row of the stage with `number`.
    pub fn row_of(&self, number: u32) -> Option<&StageRow> {
        self.rows.iter().find(|r| r.number == number)
    }

    /// Opens the browser with `selected` (a catalog position) highlighted: on the favourites when it is one, else
    /// on all stages. `collection` opens it on that instead.
    pub fn open_on(&mut self, selected: usize, favourites: &[u32], collection: Option<Collection>) {
        self.target = crate::car_browser::Target::Drive;
        let favourite = self.rows.get(selected).is_some_and(|r| favourites.contains(&r.number));
        if !self.visited || collection.is_some() {
            self.filter.country = None;
            self.collection =
                match collection.unwrap_or(if favourite { Collection::Favourites } else { Collection::All }) {
                    Collection::Country(code) => {
                        self.filter.country = Some(code);
                        Collection::All
                    }
                    other => other,
                };
            self.filter.query.clear();
            self.nav.show(selected);
        } else {
            self.nav.resume();
        }
        self.visited = true;
        self.open = true;
        self.focus = true;
    }

    /// Shows stage `index` (a catalog position) in the list of all stages, with no search.
    pub fn show_stage(&mut self, index: usize) {
        self.collection = Collection::All;
        self.filter.query.clear();
        self.filter.country = None;
        self.nav.show(index);
        self.visited = true;
    }

    /// Makes this the Stages page's browser, on all stages with `selected` (a catalog position) highlighted the first
    /// time.
    pub fn start_page(&mut self, selected: usize) {
        self.page = true;
        if !self.visited {
            self.nav.show(selected);
            self.visited = true;
        }
    }

    /// Opens the browser for `target`, as [`StageBrowser::open_on`].
    pub fn open_for(&mut self, target: crate::car_browser::Target, selected: usize, favourites: &[u32]) {
        self.open_on(selected, favourites, None);
        self.target = target;
    }

    /// The list, made again when what it depends on changed; the cursor moves to a stage in it when it is not.
    fn refresh(&mut self, favourites: &[u32], recent: &[u32]) {
        let made = (self.collection.clone(), self.filter.clone(), self.sort, favourites.to_vec(), recent.to_vec());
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
            |row| Action::Favourite(row.number),
            Action::Back,
        );
        if self.page && action == Some(Action::Back) {
            // A page: Esc does nothing.
            action = None;
        }
        let circuits = self.circuits();
        let title = match (self.page, circuits) {
            (true, _) => t!("common.stages"),
            (false, true) => t!("stages.choose_a_circuit"),
            (false, false) => t!("stages.choose_a_stage"),
        };
        let subtitle = Some(self.heading.as_str()).filter(|h| self.page && !h.is_empty());
        let get_more: &[_] = if self.page { &[(t!("stages.get_more"), t!("stages.get_more_tip"))] } else { &[] };
        let clicks = browser::header(ui, title, subtitle, get_more);
        if clicks.back {
            action = Some(Action::Back);
        }
        self.get_more |= clicks.get_more.is_some();
        if clicks.random {
            self.random();
        }
        self.filter_bar(ui, circuits, env.favourites, env.recent);
        let chosen = self.body(ui, &mut env);
        chosen.or(action)
    }

    /// A random stage of the list as filtered becomes the highlighted one.
    fn random(&mut self) {
        if let Some(k) = random_row(&self.lines, |k| self.rows[k].startable()) {
            self.nav.show(k);
        }
    }

    /// The scopes of the filter bar: all stages, the favourites, the recent picks, the circuits (the Stages page's, when
    /// there are some) and the stages that cannot start (when there are some). Added by you is not one: the
    /// inspector's Source says it.
    fn scopes(&self) -> Vec<(Collection, &'static str)> {
        let mut out = vec![
            (Collection::All, t!("browser.all")),
            (Collection::Favourites, t!("browser.favourites")),
            (Collection::Recent, t!("browser.recent")),
        ];
        for (collection, name, any) in [
            (Collection::Circuits, t!("stages.circuits"), self.rows.iter().any(|r| r.circuit)),
            (Collection::CannotStart, t!("browser.cannot_start"), self.rows.iter().any(|r| !r.startable())),
        ] {
            if any {
                out.push((collection, name));
            }
        }
        out
    }

    /// The scopes' counts for their hover text: the favourites and recent picks that are stages, the stages that can
    /// start, the circuits and the blocked ones.
    fn scope_counts(&self, favourites: &[u32], recent: &[u32]) -> String {
        let known = |numbers: &[u32]| numbers.iter().filter(|n| self.rows.iter().any(|r| r.number == **n)).count();
        let startable = self.rows.iter().filter(|r| r.startable()).count();
        let mut counts = vec![
            (t!("browser.all"), startable),
            (t!("browser.favourites"), known(favourites)),
            (t!("browser.recent"), known(recent)),
        ];
        let some = [
            (t!("stages.circuits"), self.rows.iter().filter(|r| r.circuit).count()),
            (t!("browser.cannot_start"), self.rows.len() - startable),
        ];
        counts.extend(some.into_iter().filter(|(_, n)| *n > 0));
        counts.iter().map(|(name, n)| format!("{name} {n}")).collect::<Vec<_>>().join(" · ")
    }

    /// The countries of the stages by name, and whether some have none.
    fn countries(&self) -> Vec<(Option<String>, String)> {
        let named: BTreeMap<&str, &str> =
            self.rows.iter().filter_map(|r| Some((r.country_name(), r.country.as_deref()?))).collect();
        let mut out: Vec<(Option<String>, String)> =
            named.into_iter().map(|(name, code)| (Some(code.to_owned()), name.to_owned())).collect();
        if self.rows.iter().any(|r| r.country.is_none()) {
            out.push((None, t!("stages.no_country").to_owned()));
        }
        out
    }

    /// The search, the scopes and the surface, country, length, source and sort dropdowns.
    fn filter_bar(&mut self, ui: &mut egui::Ui, circuits: bool, favourites: &[u32], recent: &[u32]) {
        let scopes = self.scopes();
        let labels: Vec<&str> = scopes.iter().map(|(_, l)| *l).collect();
        let scope_options: Vec<(Collection, &str)> = scopes.iter().map(|(c, l)| (c.clone(), *l)).collect();
        let surfaces: Vec<(Option<u32>, String)> = std::iter::once((None, t!("stages.any_surface").to_owned()))
            .chain((0..3).map(|n| (Some(n), surface_label(n).to_owned())))
            .collect();
        let countries: Vec<(Option<Option<String>>, String)> =
            std::iter::once((None, t!("stages.all_countries").to_owned()))
                .chain(self.countries().into_iter().map(|(code, name)| {
                    let n = self.rows.iter().filter(|r| r.startable() && r.country == code).count();
                    (Some(code), format!("{name}  {n}"))
                }))
                .collect();
        let lengths: Vec<(Length, String)> = Length::ALL.map(|l| (l, l.long_label().to_owned())).to_vec();
        let sources: Vec<(Option<Source>, String)> = std::iter::once((None, t!("browser.all_sources").to_owned()))
            .chain(sources(&self.rows).into_iter().map(|(s, n)| (Some(s), format!("{}  {n}", s.label()))))
            .collect();
        let sorts: Vec<(Sort, String)> = Sort::ALL.map(|s| (s, s.label().to_owned())).to_vec();
        const DROPS: [f32; 5] = [104.0, 124.0, 100.0, 176.0, 128.0];
        let sizes = (browser::segmented_width(ui, &labels), DROPS.iter().sum::<f32>() + 5.0 * 8.0, (150.0, 320.0));
        let before = (self.filter.clone(), self.sort, self.collection.clone());
        let hint = if circuits { t!("stages.search_circuits") } else { t!("stages.search_stages") };
        let counts = self.scope_counts(favourites, recent);
        browser::filter_bar(
            ui,
            self,
            sizes,
            |s, ui, width| {
                browser::search_box(ui, hint, &mut s.filter.query, &mut s.focus, width);
                let mut scope = s.collection.clone();
                if kit::segmented(ui, "stages scope", &mut scope, &scope_options).on_hover_text(counts).changed() {
                    s.collection = scope;
                    s.filter.query.clear();
                }
            },
            |s, ui| s.dropdowns(ui, (&surfaces, &countries, &lengths, &sources, &sorts), DROPS),
        );
        if before != (self.filter.clone(), self.sort, self.collection.clone()) {
            // Back to the search box, where the arrows move through the list.
            self.focus = true;
        }
    }

    /// The surface, country, length, source and sort dropdowns.
    fn dropdowns(&mut self, ui: &mut egui::Ui, options: Options, widths: [f32; 5]) {
        let (surfaces, countries, lengths, sources, sorts) = options;
        let surface_text = self.filter.surface.map_or(t!("stages.any_surface"), surface_label).to_owned();
        let country_text = match &self.filter.country {
            None => t!("stages.all_countries").to_owned(),
            Some(code) => code.as_deref().map_or(t!("stages.no_country"), country_name).to_owned(),
        };
        let length_text = self.filter.length.long_label().to_owned();
        let source_text = self.filter.source.map_or(t!("browser.all_sources"), Source::label).to_owned();
        let sort_text = t!("browser.sort", order = self.sort.label());
        let surface = |s: &mut Self, ui: &mut egui::Ui| {
            browser::dropdown(ui, "stages surface", widths[0], &surface_text, &mut s.filter.surface, surfaces)
        };
        let country = |s: &mut Self, ui: &mut egui::Ui| {
            browser::dropdown(ui, "stages country", widths[1], &country_text, &mut s.filter.country, countries)
        };
        let length = |s: &mut Self, ui: &mut egui::Ui| {
            browser::dropdown(ui, "stages length", widths[2], &length_text, &mut s.filter.length, lengths)
        };
        let source = |s: &mut Self, ui: &mut egui::Ui| {
            browser::dropdown(ui, "stages source", widths[3], &source_text, &mut s.filter.source, sources)
        };
        let sort = |s: &mut Self, ui: &mut egui::Ui| {
            browser::dropdown(ui, "stages sort", widths[4], &sort_text, &mut s.sort, sorts)
        };
        browser::in_order(ui, self, &[&surface, &country, &length, &source, &sort]);
    }

    /// The list and the inspector below the filter bar.
    fn body(&mut self, ui: &mut egui::Ui, env: &mut Env) -> Option<Action> {
        let mut action = None;
        let circuits = self.circuits();
        let page = self.page;
        let selected = self.rows.get(self.nav.cursor).and_then(|row| Some((row.clone(), env.maps.get(row.index)?)));
        let favourite = selected.as_ref().is_some_and(|(row, _)| env.favourites.contains(&row.number));
        let confirm = &mut self.confirm;
        let mut removal = None;
        let (previews, facts) = (&mut *env.previews, env.facts);
        // The inspector's content width: long values wrap to it instead of widening the inspector.
        let content = browser::inspector_content(ui.available_width());
        browser::inspector(
            ui,
            |ui| {
                if let Some((row, map)) = &selected {
                    inspect(ui, content, row, map, previews, facts);
                }
            },
            |ui| {
                if let Some((row, _)) = &selected {
                    let (chosen, remove) = actions(ui, row, circuits, page, favourite, confirm);
                    action = chosen;
                    removal = remove.then_some(row.index);
                }
            },
        );
        self.removal = removal.or(self.removal);
        let chosen = self.list(ui, env.favourites, env.recent);
        chosen.or(action)
    }

    /// The list with its header row and its hint bar; a stage chosen or starred with the mouse.
    fn list(&mut self, ui: &mut egui::Ui, favourites: &[u32], recent: &[u32]) -> Option<Action> {
        let mut action = None;
        let circuits = self.circuits();
        let count = items(&self.lines).count();
        let shown = if self.filter.query.trim().is_empty() {
            t!("browser.shown", count = count)
        } else if circuits {
            t!("stages.found_circuits", count = count)
        } else {
            t!("stages.found_stages", count = count)
        };
        let keys = browser::hint_keys(self.page);
        // The author in place of the country within a country.
        let third = if self.filter.country.is_some() { Column::Author } else { Column::Country };
        let (collection, empty) = (self.collection.clone(), self.filter.query.trim().is_empty());
        browser::hint_bar(ui, &shown, &keys, |ui| {
            // A narrow list narrows the columns so the name keeps its room.
            let widths = if ui.available_width() < browser::NARROW { &COMPACT } else { &WIDTHS };
            let titles = [(third.label(), false), (t!("common.length"), true), (t!("common.surface"), false)];
            browser::list_header(ui, t!("browser.name"), widths, &titles);
            if count == 0 {
                let hint = match (&collection, empty) {
                    (Collection::Favourites, true) if favourites.is_empty() && circuits => t!("stages.star_circuit"),
                    (Collection::Favourites, true) if favourites.is_empty() => t!("stages.star_stage"),
                    (Collection::Recent, true) if recent.is_empty() && circuits => t!("stages.recent_circuits"),
                    (Collection::Recent, true) if recent.is_empty() => t!("stages.recent_stages"),
                    _ => t!("browser.nothing_matches"),
                };
                browser::empty_hint(ui, hint);
            }
            list_rows(ui, &mut self.nav, "stages", &self.lines, |ui, nav, range| {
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
                    let favourite = favourites.contains(&row.number);
                    draw_row(ui, rect, row, widths, third, k == nav.cursor, response.hovered(), favourite);
                    let response = match &row.problem {
                        Some(problem) => response.on_hover_text(t!("browser.cannot_start_tip", problem = problem)),
                        None => response,
                    };
                    if star.clicked() {
                        action = Some(Action::Favourite(row.number));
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

/// The dropdowns' options: surface, country, length, source, sort.
type Options<'a> = (
    &'a [(Option<u32>, String)],
    &'a [(Option<Option<String>>, String)],
    &'a [(Length, String)],
    &'a [(Option<Source>, String)],
    &'a [(Sort, String)],
);

/// The sources with at least one row, with how many of their stages can start: the Source dropdown's options
/// after "All sources".
fn sources(rows: &[StageRow]) -> Vec<(Source, usize)> {
    Source::ALL
        .into_iter()
        .filter(|s| rows.iter().any(|r| Source::of(r) == *s))
        .map(|s| {
            let n = rows.iter().filter(|r| r.startable() && Source::of(r) == s).count();
            (s, n)
        })
        .collect()
}

/// What kind of stage it is, as the inspector says it: the source's label, with whose game an import was converted
/// from after it (imports are the player's own stages).
fn kind(row: &StageRow) -> String {
    let source = Source::of(row);
    match source {
        Source::AssettoCorsa | Source::DirtRally | Source::AssettoCorsaRally => {
            format!("{} · {}", t!("browser.added_by_you"), source.label())
        }
        _ => source.label().to_owned(),
    }
}

/// The inspector's scrolling part: the picture, the name with its length and surface, and the facts in a panel.
fn inspect(
    ui: &mut egui::Ui,
    content: f32,
    row: &StageRow,
    map: &Map,
    previews: &mut Previews,
    facts: &dyn Fn(&StageRow) -> Vec<(&'static str, String)>,
) {
    previews.stage_ui(ui, map);
    let length = row.km.map_or(t!("stages.unknown_length").to_owned(), |km| format!("{km:.1} km"));
    let detail = if map.free_roam() {
        t!("stages.free_roam").to_owned()
    } else {
        format!("{length} · {}", surface_label(row.surface))
    };
    browser::title(ui, &row.name, &detail);
    kit::panel(ui, |rows| {
        // A BTB stage's number is ours, made up from its folder: not shown.
        if !row.btb {
            rows.row(t!("stages.number"), |ui| _ = ui.label(row.number.to_string()));
        }
        rows.row(t!("stages.country"), |ui| browser::fact_value(ui, content, row.country_name()));
        rows.row(t!("stages.author"), |ui| {
            browser::fact_value(ui, content, row.author.as_deref().unwrap_or(t!("browser.unknown")));
        });
        rows.row(t!("browser.source"), |ui| browser::fact_value(ui, content, &kind(row)));
        for (label, value) in facts(row) {
            rows.row(label, |ui| browser::fact_value(ui, content, &value));
        }
        if let Some(folder) = &row.folder {
            rows.row(t!("browser.folder"), |ui| {
                if kit::link(ui, t!("browser.open")).on_hover_text(t!("browser.open_folder")).clicked() {
                    crate::crash::open(folder.as_os_str());
                }
                let name = folder.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let font = theme::mono(11.0);
                let text = browser::left_truncated(ui, &name, &font, browser::folder_width(content));
                ui.label(RichText::new(text).font(font).color(TEXT_2)).on_hover_text(folder.display().to_string());
            });
        }
    });
}

/// The inspector's pinned part: why the stage cannot start, Favourite and the primary button, and the removal of an added
/// stage (the page's) with its confirmation; what was chosen, and whether the removal was confirmed.
fn actions(
    ui: &mut egui::Ui,
    row: &StageRow,
    circuits: bool,
    page: bool,
    favourite: bool,
    confirm: &mut Option<u32>,
) -> (Option<Action>, bool) {
    let mut action = None;
    if let Some(problem) = &row.problem {
        kit::status_dot(ui, theme::WARN, &t!("browser.cannot_start_why", problem = problem));
        ui.add_space(8.0);
    }
    // The buttons wrap under each other when the inspector is narrow; one row when it fits.
    ui.horizontal_wrapped(|ui| {
        if favourite_button(ui, favourite).clicked() {
            action = Some(Action::Favourite(row.number));
        }
        let label = match (page, row.circuit) {
            (true, true) => t!("stages.drive_circuit"),
            (true, false) => t!("stages.drive_stage"),
            (false, _) if circuits => t!("stages.choose_circuit"),
            (false, _) => t!("stages.choose_stage"),
        };
        let tip = if page { t!("browser.enter") } else { t!("stages.choose_tip") };
        if drive_button(ui, label, row.startable(), tip).clicked() {
            action = Some(Action::Choose(row.index));
        }
    });
    let mut removal = false;
    if page && row.added {
        ui.add_space(10.0);
        if *confirm == Some(row.number) {
            ui.label(RichText::new(t!("stages.delete_question")).color(TEXT_2));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new(t!("common.remove")).color(theme::ERROR))).clicked() {
                    removal = true;
                    *confirm = None;
                }
                if ui.button(t!("common.cancel")).clicked() {
                    *confirm = None;
                }
            });
        } else if ui.button(t!("browser.remove")).on_hover_text(t!("stages.remove_tip")).clicked() {
            *confirm = Some(row.number);
        }
    } else {
        *confirm = None;
    }
    (action, removal)
}

/// The right-aligned columns of the list, widths: country or author, length, surface.
const WIDTHS: [f32; 3] = [130.0, 64.0, 84.0];
/// The same columns for a narrow list: the name keeps the room.
const COMPACT: [f32; 3] = [96.0, 54.0, 68.0];

#[derive(Clone, Copy)]
enum Column {
    Country,
    Author,
}
impl Column {
    fn label(self) -> &'static str {
        match self {
            Self::Country => t!("stages.country"),
            Self::Author => t!("stages.author"),
        }
    }
    fn text(self, row: &StageRow) -> &str {
        match self {
            Self::Country => row.country.as_deref().map_or("—", country_name),
            Self::Author => row.author.as_deref().unwrap_or(""),
        }
    }
}

/// A stage's row: its star, name, country or author, length and surface; the highlighted one filled.
#[allow(clippy::too_many_arguments)]
fn draw_row(
    ui: &egui::Ui,
    rect: Rect,
    row: &StageRow,
    widths: &[f32; 3],
    column: Column,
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
    let name = browser::truncated(ui, &row.name, &font, name_right - browser::name_x(rect));
    paint_cell(p, rect, browser::name_x(rect), name_right, &name, font.clone(), name_colour);
    paint_cell(p, rect, c[0], c[1] - 8.0, column.text(row), font.clone(), dim);
    let km = row.km.map_or(String::new(), |km| format!("{km:.1} km"));
    let km = p.layout_no_wrap(km, theme::mono(11.0), dim);
    p.galley(Pos2::new(c[1] + widths[1] - km.size().x, rect.center().y - km.size().y / 2.0), km, dim);
    match &row.problem {
        Some(problem) => paint_cell(p, rect, c[2], rect.right(), problem, FontId::proportional(12.0), theme::WARN),
        None => {
            p.circle_filled(Pos2::new(c[2] + 3.0, rect.center().y), 3.0, SURFACE_DOTS[row.surface as usize]);
            paint_cell(p, rect, c[2] + 13.0, rect.right(), surface_label(row.surface), font, dim);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Stage;
    use egui::{Key, Modifiers};
    use rbr_formats::rsf;
    use std::time::Duration;

    const COUNTRIES: [&str; 8] = ["FI", "CZ", "FR", "PL", "SK", "ES", "GB", "DE"];

    /// A made-up RallySimFans stage, encrypted 4 in 11 (as about 160 of a full install's 450); no third-party data.
    fn rsf_map(k: u32) -> Map {
        let id = 100 + k;
        let surface = [rsf::Surface::Gravel, rsf::Surface::Tarmac, rsf::Surface::Snow][k as usize % 3];
        let stage = rsf::Stage {
            id,
            name: format!("Synthetic {k} {}", ["Forest", "Hills", "Pass", "Valley"][k as usize % 4]),
            folder: format!("/synthetic/Maps/{id}-x").into(),
            track: format!("track-{id}"),
            variants: vec!['M'],
            broken: Vec::new(),
            surface: Some(surface),
            length: Some(2.0 + (k % 25) as f32),
            author: Some(format!("author{}", k % 17)),
            country: Some(COUNTRIES[k as usize % COUNTRIES.len()].into()),
            reference_time: None,
            default_wetness: None,
            animation_path: None,
            weathers: Vec::new(),
            problem: (k % 11 < 4).then(|| format!("track-{id}_M.lbs is encrypted by RallySimFans")),
        };
        Map {
            number: id,
            stages: vec![Stage { name: stage.stage('M'), map: id, letter: 'M' }],
            origin: Origin::Community(stage),
        }
    }

    fn rows_of(maps: &[Map]) -> Vec<StageRow> {
        let problem = |m: &Map| m.problem().cloned();
        maps.iter().enumerate().map(|(i, m)| StageRow::new(i, m, problem(m))).collect()
    }

    /// The names of `lines`, headers in brackets.
    fn names(rows: &[StageRow], lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| match l {
                Line::Header(h) => format!("[{h}]"),
                Line::Row(k) => rows[*k].name.clone(),
            })
            .collect()
    }

    fn count(lines: &[Line]) -> usize {
        lines.iter().filter(|l| matches!(l, Line::Row(_))).count()
    }

    /// Tanner (retail 54, Japan, gravel, 3.9 km) among the synthetic stages 1 (Czechia, tarmac, blocked), 3 (Poland,
    /// gravel, blocked), 5 (Spain, snow, 7 km), 8 (Finland, snow, 10 km) and 10 (France, tarmac, 12 km).
    fn some() -> Vec<StageRow> {
        let retail = Map { number: 54, stages: Vec::new(), origin: Origin::Retail };
        rows_of(&[retail, rsf_map(5), rsf_map(1), rsf_map(8), rsf_map(3), rsf_map(10)])
    }

    #[test]
    fn a_btb_stage_has_its_country() {
        let btb = crate::btb::Btb {
            folder: "/rsf/RX_CONTENT/Tracks/Hokkara".into(),
            name: "Hokkara".into(),
            author: None,
            country: Some("FI".into()),
            place: None,
            km: None,
            surface: "gravel",
            circuit: false,
            free_roam: false,
            problem: None,
            import: None,
            weather: Default::default(),
        };
        let rows = rows_of(&[Map { number: 1040, stages: Vec::new(), origin: Origin::Btb(btb) }]);
        assert_eq!(rows[0].country.as_deref(), Some("FI"));
        assert_eq!(rows[0].country_name(), "Finland");
    }

    #[test]
    fn a_retail_stage_has_its_rallys_country_and_the_game_length() {
        let rows = some();
        assert_eq!(rows[0].country.as_deref(), Some("JP"));
        assert_eq!((rows[0].number, rows[0].km), (54, Some(3.9)));
        assert_eq!(rows[0].country_name(), "Japan");
        assert!(rows[0].retail && rows[0].startable());
        assert_eq!(rows[1].country_name(), "Spain");
        assert_eq!(country_name("ZZ"), "ZZ");
    }

    #[test]
    fn all_stages_lists_the_startable_ones_and_the_blocked_ones_have_their_own_collection() {
        let rows = some();
        let all = lines(&rows, &Collection::All, &Filter::default(), Sort::Name, &[], &[]);
        assert_eq!(names(&rows, &all), ["Synthetic 10 Pass", "Synthetic 5 Hills", "Synthetic 8 Forest", "Tanner"]);
        let blocked = lines(&rows, &Collection::CannotStart, &Filter::default(), Sort::Name, &[], &[]);
        assert_eq!(names(&rows, &blocked), ["Synthetic 1 Hills", "Synthetic 3 Valley"]);
        let reasons: Vec<_> = rows.iter().filter_map(|r| r.problem.clone()).collect();
        assert!(reasons.iter().all(|r| r == "encrypted by RallySimFans: ReRBR can't read it"));
        let by_length = lines(&rows, &Collection::All, &Filter::default(), Sort::Length, &[], &[]);
        assert_eq!(
            names(&rows, &by_length),
            ["Tanner", "Synthetic 5 Hills", "Synthetic 8 Forest", "Synthetic 10 Pass"]
        );
    }

    #[test]
    fn a_country_has_the_retail_and_the_rallysimfans_stages_together() {
        let mut maps = vec![Map { number: 54, stages: Vec::new(), origin: Origin::Retail }, rsf_map(5)];
        let Origin::Community(stage) = &mut maps[1].origin else { panic!("synthetic RSF map") };
        stage.country = Some("jp".into());
        let rows = rows_of(&maps);
        let filter = Filter { country: Some(Some("JP".into())), ..Filter::default() };
        let japan = lines(&rows, &Collection::All, &filter, Sort::Name, &[], &[]);
        assert_eq!(names(&rows, &japan), ["Synthetic 5 Hills", "Tanner"]);
        let mut browser = StageBrowser::default();
        browser.set_rows(rows);
        let japan = browser.countries().into_iter().find(|(code, _)| *code == Some("JP".to_owned()));
        assert_eq!(japan, Some((Some("JP".to_owned()), "Japan".to_owned())));
    }

    #[test]
    fn favourites_sort_like_any_list_and_keep_the_ones_that_cannot_start_last() {
        let rows = some();
        // Starred in the order 3 (blocked), 8, 54, and 999 (not in the catalog).
        let starred = [103, 108, 54, 999];
        let by_name = lines(&rows, &Collection::Favourites, &Filter::default(), Sort::Name, &starred, &[]);
        assert_eq!(names(&rows, &by_name), ["Synthetic 8 Forest", "Tanner", "[Cannot start]", "Synthetic 3 Valley"]);
        let snow = Filter { surface: Some(2), ..Filter::default() };
        let snowy = lines(&rows, &Collection::Favourites, &snow, Sort::Name, &starred, &[]);
        assert_eq!(names(&rows, &snowy), ["Synthetic 8 Forest"]);
        // No favourites: an empty list.
        assert!(lines(&rows, &Collection::Favourites, &Filter::default(), Sort::Name, &[], &[]).is_empty());
    }

    #[test]
    fn the_recent_picks_keep_their_order_of_use() {
        let rows = some();
        let recent = [108, 54, 105];
        let list = lines(&rows, &Collection::Recent, &Filter::default(), Sort::Name, &[], &recent);
        assert_eq!(names(&rows, &list), ["Synthetic 8 Forest", "Tanner", "Synthetic 5 Hills"]);
        // Sorting by recently driven puts the others after them.
        let all = lines(&rows, &Collection::All, &Filter::default(), Sort::Recent, &[], &recent);
        assert_eq!(names(&rows, &all), ["Synthetic 8 Forest", "Tanner", "Synthetic 5 Hills", "Synthetic 10 Pass"]);
    }

    #[test]
    fn rally_finds_free_roam_by_session_type() {
        let mut map = btb_map(1040, "Playground", None);
        let Origin::Btb(track) = &mut map.origin else { unreachable!() };
        track.circuit = true;
        track.free_roam = true;
        let rows = rows_of(&[map, btb_map(1041, "Other", None)]);
        for query in ["free roam", "freeroam", "playground"] {
            let filter = Filter { query: query.into(), ..Filter::default() };
            let found = lines(&rows, &Collection::All, &filter, Sort::Name, &[], &[]);
            assert_eq!(names(&rows, &found), ["[Finland]", "Playground"]);
        }
    }

    #[test]
    fn a_search_covers_every_stage_grouped_by_country_with_the_favourites_first() {
        let rows = some();
        let find = |query: &str, collection: Collection, favourites: &[u32]| {
            let filter = Filter { query: query.into(), ..Filter::default() };
            names(&rows, &lines(&rows, &collection, &filter, Sort::Name, favourites, &[]))
        };
        // Whatever the collection is: the country's name and code, the author, the number, retail.
        assert_eq!(find("japan", Collection::CannotStart, &[]), ["[Japan]", "Tanner"]);
        assert_eq!(find("jp", Collection::Favourites, &[]), ["[Japan]", "Tanner"]);
        assert_eq!(find("author5", Collection::All, &[]), ["[Spain]", "Synthetic 5 Hills"]);
        assert_eq!(find("108", Collection::All, &[]), ["[Finland]", "Synthetic 8 Forest"]);
        assert_eq!(find("retail", Collection::All, &[]), ["[Japan]", "Tanner"]);
        assert_eq!(
            find("SYNTHETIC hills", Collection::All, &[]),
            ["[Spain]", "Synthetic 5 Hills", "[Cannot start]", "Synthetic 1 Hills"]
        );
        assert_eq!(
            find("synthetic", Collection::All, &[108]),
            [
                "[Favourites]",
                "Synthetic 8 Forest",
                "[France]",
                "Synthetic 10 Pass",
                "[Spain]",
                "Synthetic 5 Hills",
                "[Cannot start]",
                "Synthetic 1 Hills",
                "Synthetic 3 Valley"
            ]
        );
        assert!(find("nothing", Collection::All, &[]).is_empty());
    }

    #[test]
    fn the_surface_and_length_filters_narrow_every_list() {
        let rows = some();
        let list = |filter: Filter| count(&lines(&rows, &Collection::All, &filter, Sort::Name, &[], &[]));
        for (surface, length, n) in [
            (Some(1), Length::Any, 1),
            (Some(2), Length::Any, 2),
            (None, Length::Short, 1),
            (None, Length::Medium, 1),
            (None, Length::Long, 2),
            (None, Length::Longest, 0),
        ] {
            assert_eq!(list(Filter { surface, length, ..Filter::default() }), n, "{surface:?} {length:?}");
        }
        assert!(Length::Short.contains(Some(3.9)) && !Length::Short.contains(None) && Length::Any.contains(None));
    }

    #[test]
    fn newest_sort_puts_the_highest_numbers_first() {
        let rows = some();
        let newest = lines(&rows, &Collection::All, &Filter::default(), Sort::Newest, &[], &[]);
        assert_eq!(items(&newest).collect::<Vec<_>>(), [5, 3, 1, 0]);
        let filter = Filter { query: "synthetic".into(), ..Default::default() };
        let found = lines(&rows, &Collection::All, &filter, Sort::Newest, &[110], &[]);
        assert_eq!(items(&found).take(3).collect::<Vec<_>>(), [5, 3, 1], "search also sorts globally by number");
        let favourite = lines(&rows, &Collection::Favourites, &Filter::default(), Sort::Newest, &[54, 110, 105], &[]);
        assert_eq!(items(&favourite).collect::<Vec<_>>(), [5, 1, 0]);
    }

    /// A BTB stage: RallySimFans' when it is not added, the player's own (or an import) when it is.
    fn btb_map(number: u32, name: &str, import: Option<Import>) -> Map {
        Map {
            number,
            stages: vec![Stage { name: name.to_owned(), map: number, letter: 'M' }],
            origin: Origin::Btb(crate::btb::Btb {
                folder: format!("/tracks/{name}").into(),
                name: name.to_owned(),
                author: Some("author".to_owned()),
                country: Some("FI".to_owned()),
                place: None,
                km: Some(7.0),
                surface: "gravel",
                circuit: false,
                free_roam: false,
                problem: None,
                import,
                weather: [None, None],
            }),
        }
    }

    #[test]
    fn the_source_filter_lists_each_source() {
        // One of every source: retail, RallySimFans, RallySimFans BTB, an added classic stage, an added BTB
        // stage (no "Added by you · BTB": it is "Added by you"), and the three imports.
        let maps = vec![
            Map { number: 54, stages: Vec::new(), origin: Origin::Retail },
            rsf_map(5),
            btb_map(1040, "Hokkara", None),
            rsf_map(6),
            btb_map(1041, "Mine", None),
            btb_map(1042, "Lake", Some(Import::AssettoCorsa)),
            btb_map(1043, "Hill", Some(Import::DirtRally)),
            btb_map(1044, "Pass", Some(Import::AssettoCorsaRally)),
            rsf_map(1),
        ];
        let mut rows = rows_of(&maps);
        for k in [3, 4, 5, 6, 7] {
            rows[k].added = true;
        }
        let of: Vec<Source> = rows.iter().map(Source::of).collect();
        assert_eq!(
            of,
            [
                Source::Retail,
                Source::RallySimFans,
                Source::RallySimFansBtb,
                Source::Added,
                Source::Added,
                Source::AssettoCorsa,
                Source::DirtRally,
                Source::AssettoCorsaRally,
                Source::RallySimFans,
            ]
        );
        for (row, source) in rows.iter().zip(of) {
            let said = kind(row);
            assert!(said.contains(source.label()), "{said} says {source:?}");
        }
        assert_eq!(
            [0, 2, 3, 5, 6, 7].map(|k| kind(&rows[k])),
            [
                "RBR 1.02",
                "RallySimFans · BTB",
                "Added by you",
                "Added by you · Assetto Corsa import",
                "Added by you · DiRT Rally import",
                "Added by you · Assetto Corsa Rally import",
            ]
            .map(str::to_owned)
        );
        // The options list only the sources with a row, each with its startable count.
        assert_eq!(
            sources(&rows),
            [
                (Source::Retail, 1),
                (Source::RallySimFans, 1),
                (Source::RallySimFansBtb, 1),
                (Source::Added, 2),
                (Source::AssettoCorsa, 1),
                (Source::DirtRally, 1),
                (Source::AssettoCorsaRally, 1),
            ]
        );
        let without_imports: Vec<StageRow> = rows.iter().filter(|r| r.import.is_none()).cloned().collect();
        assert_eq!(sources(&without_imports).len(), 4);
        // Each source lists its own stages; all sources list everything.
        let list = |source| {
            let filter = Filter { source, ..Filter::default() };
            items(&lines(&rows, &Collection::All, &filter, Sort::Name, &[], &[])).collect::<Vec<_>>()
        };
        assert_eq!(list(None), [6, 2, 5, 4, 7, 1, 3, 0]);
        assert_eq!(list(Some(Source::Retail)), [0]);
        assert_eq!(list(Some(Source::RallySimFans)), [1]);
        assert_eq!(list(Some(Source::RallySimFansBtb)), [2]);
        assert_eq!(list(Some(Source::Added)), [4, 3]);
        assert_eq!(list(Some(Source::AssettoCorsa)), [5]);
        assert_eq!(list(Some(Source::DirtRally)), [6]);
        assert_eq!(list(Some(Source::AssettoCorsaRally)), [7]);
        // The blocked stages have their own collection, narrowed by source too.
        let blocked = |source| {
            let filter = Filter { source, ..Filter::default() };
            items(&lines(&rows, &Collection::CannotStart, &filter, Sort::Name, &[], &[])).collect::<Vec<_>>()
        };
        assert_eq!(blocked(None), [8]);
        assert_eq!(blocked(Some(Source::RallySimFans)), [8]);
        assert!(blocked(Some(Source::Retail)).is_empty());
        // A search keeps the source, like the surface and the length: "synthetic" matches the RallySimFans
        // stages and the added classic one.
        let found = |source| {
            let filter = Filter { query: "synthetic".into(), source, ..Filter::default() };
            items(&lines(&rows, &Collection::All, &filter, Sort::Name, &[], &[])).collect::<Vec<_>>()
        };
        assert_eq!(found(None), [3, 1, 8]);
        assert_eq!(found(Some(Source::Added)), [3]);
        assert_eq!(found(Some(Source::RallySimFans)), [1, 8]);
        assert!(found(Some(Source::Retail)).is_empty());
    }

    #[test]
    fn restoring_an_unknown_or_missing_source_picks_all_sources() {
        let mut browser = StageBrowser::default();
        browser.set_rows(some());
        browser.open_on(0, &[], None);
        let mut state = browser.state();
        state.source = "No such source".into();
        browser.restore(&state);
        assert_eq!(browser.filter.source, None);
        // A known source with no row in this catalogue.
        state.source = Source::RallySimFansBtb.label().into();
        browser.restore(&state);
        assert_eq!(browser.filter.source, None);
        state.source = Source::RallySimFans.label().into();
        browser.restore(&state);
        assert_eq!(browser.filter.source, Some(Source::RallySimFans));
        assert_eq!(browser.state().source, Source::RallySimFans.label());
    }

    #[test]
    fn reopening_and_restoring_keep_the_stage_picker_state() {
        let mut browser = StageBrowser::default();
        browser.set_rows(some());
        browser.open_on(1, &[], None);
        browser.collection = Collection::Recent;
        browser.filter = Filter {
            query: "synthetic".into(),
            surface: Some(2),
            length: Length::Medium,
            country: Some(Some("ES".into())),
            source: Some(Source::RallySimFans),
        };
        browser.sort = Sort::Newest;
        browser.nav.restore(1, 140.0);
        browser.refresh(&[], &[]);
        let state = browser.state();
        browser.open = false;
        browser.open_on(0, &[54], None);
        browser.refresh(&[], &[]);
        assert_eq!(browser.state(), state, "reopening must not replace browsing state with the chosen stage");
        let mut restored = StageBrowser::default();
        let mut rows = some();
        rows.swap(0, 1);
        restored.set_rows(rows);
        restored.restore(&state);
        restored.open_on(0, &[], None);
        restored.refresh(&[], &[]);
        assert_eq!(restored.state(), state, "selection uses stage number, not a stale catalogue position");
        restored.open_on(0, &[54], Some(Collection::Favourites));
        assert_eq!(restored.collection, Collection::Favourites);
        assert!(restored.filter.query.is_empty());
        assert_eq!(restored.sort, Sort::Newest);
    }

    /// What `work` gives and the time it took this thread: its CPU time where the system tells it, so its waits on a
    /// busy machine do not count.
    fn timed<T>(work: impl FnOnce() -> T) -> (T, Duration) {
        #[cfg(unix)]
        let now = || {
            let time = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
            Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
        };
        #[cfg(not(unix))]
        let now = {
            let start = std::time::Instant::now();
            move || start.elapsed()
        };
        let start = now();
        let made = work();
        (made, now() - start)
    }

    /// Draws the browser open in a window-sized frame, without a GPU; the time it took.
    fn frame(ctx: &egui::Context, browser: &mut StageBrowser, maps: &[Map], previews: &mut Previews) -> Duration {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0))),
            ..Default::default()
        };
        let facts = |_: &StageRow| vec![("Weather", "dry".to_owned())];
        timed(|| {
            ctx.run_pass(input, |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let env = Env {
                            maps,
                            favourites: &[105, 110],
                            recent: &[120],
                            previews: &mut *previews,
                            facts: &facts,
                        };
                        browser.ui(ui, env)
                    })
                });
            })
            .textures_delta
            .clear()
        })
        .1
    }

    #[test]
    fn a_scrolled_picker_keeps_its_viewport_on_reopen_and_after_restart() {
        let maps: Vec<Map> = (0..500).map(rsf_map).collect();
        let mut browser = StageBrowser::default();
        browser.set_rows(rows_of(&maps));
        browser.open_on(250, &[], None);
        browser.nav.restore(250, 2000.0);
        let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
        let ctx = egui::Context::default();
        frame(&ctx, &mut browser, &maps, &mut previews);
        assert_eq!(browser.nav.offset(), 2000.0);
        let state = browser.state();
        browser.open = false;
        browser.open_on(5, &[], None);
        frame(&ctx, &mut browser, &maps, &mut previews);
        assert_eq!(browser.state(), state);
        let mut restarted = StageBrowser::default();
        restarted.set_rows(rows_of(&maps));
        restarted.restore(&state);
        restarted.open_on(5, &[], None);
        frame(&egui::Context::default(), &mut restarted, &maps, &mut previews);
        assert_eq!(restarted.state(), state);
    }

    /// The scale of a full RallySimFans install, and more: 500 stages open, list and filter within a frame. The
    /// fastest of a few runs is timed, in CPU time ([`timed`]), so a busy machine does not fail it and a slowdown still does.
    #[test]
    fn a_big_catalog_opens_and_filters_at_once() {
        let maps: Vec<Map> = (0..500).map(rsf_map).collect();
        let (mut built, mut slowest) = (Duration::MAX, Duration::MAX);
        let mut browser = StageBrowser::default();
        for _ in 0..3 {
            let (rows, took) = timed(|| rows_of(&maps));
            built = built.min(took);
            browser = StageBrowser::default();
            browser.set_rows(rows);
            let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
            let ctx = egui::Context::default();
            browser.open_on(250, &[105, 110], None);
            let mut run = Duration::ZERO;
            for query in ["", "s", "sy", "syn", "synthetic 4", "synthetic 4 cz", "zzz", ""] {
                browser.filter.query = query.into();
                run = run.max(frame(&ctx, &mut browser, &maps, &mut previews));
            }
            browser.filter = Filter { surface: Some(2), length: Length::Long, ..Filter::default() };
            slowest = slowest.min(run.max(frame(&ctx, &mut browser, &maps, &mut previews)));
        }
        eprintln!("stage browser: rows built in {built:?}, slowest frame {slowest:?}");
        // The snowy 10-15 km stages that start.
        let snowy = (0..500).filter(|k| k % 3 == 2 && (8..13).contains(&(k % 25)) && k % 11 >= 4).count();
        assert_eq!(count(&browser.lines), snowy);
        assert!(browser.open);
        // Debug builds too: well within one 60 Hz frame for the rows and a 20 fps frame for a draw.
        assert!(built < Duration::from_millis(16), "{built:?}");
        assert!(slowest < Duration::from_millis(50), "{slowest:?}");
    }

    #[test]
    fn it_opens_on_the_favourites_with_the_selection_and_moves_over_the_stages_only() {
        let mut browser = StageBrowser::default();
        browser.set_rows(some());
        browser.open_on(0, &[54], None);
        assert_eq!(browser.collection, Collection::Favourites);
        browser.open_on(3, &[54], Some(Collection::All));
        assert_eq!(browser.collection, Collection::All);
        assert_eq!(browser.nav.cursor, 3);
        // All: Synthetic 10 (position 5 in the rows), Synthetic 5 (1), Synthetic 8 (3), Tanner (0).
        browser.refresh(&[54], &[]);
        browser.nav.step(&browser.lines, 1);
        assert_eq!(browser.nav.cursor, 0);
        browser.nav.step(&browser.lines, 1);
        assert_eq!(browser.nav.cursor, 0, "stays on the last one");
        browser.nav.step(&browser.lines, -10);
        assert_eq!(browser.nav.cursor, 5);
        // A collection without the cursor's stage moves it to the first stage of the list.
        browser.collection = Collection::CannotStart;
        browser.refresh(&[54], &[]);
        assert_eq!(browser.nav.cursor, 2);
    }

    /// One frame with `key` pressed (with `modifiers`); what the browser asked for.
    fn press(browser: &mut StageBrowser, maps: &[Map], key: Key, modifiers: Modifiers) -> Option<Action> {
        let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
        let event = egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0))),
            events: vec![egui::Event::ModifiersChanged(modifiers), event],
            ..Default::default()
        };
        let facts = |_: &StageRow| Vec::new();
        let mut asked = None;
        egui::Context::default()
            .run_pass(input, |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let env = Env { maps, favourites: &[], recent: &[], previews: &mut previews, facts: &facts };
                        // A second pass of the frame (egui's layout) has the key consumed already.
                        asked = browser.ui(ui, env).or(asked);
                    })
                });
            })
            .textures_delta
            .clear();
        asked
    }

    #[test]
    fn the_keys_choose_favourite_and_go_back() {
        let maps = [
            Map { number: 54, stages: Vec::new(), origin: Origin::Retail },
            rsf_map(5),
            rsf_map(1), // cannot start
        ];
        let mut browser = StageBrowser::default();
        browser.set_rows(rows_of(&maps));
        browser.open_on(1, &[], None);
        assert_eq!(press(&mut browser, &maps, Key::Enter, Modifiers::NONE), Some(Action::Choose(1)));
        assert_eq!(press(&mut browser, &maps, Key::D, Modifiers::COMMAND), Some(Action::Favourite(105)));
        assert_eq!(press(&mut browser, &maps, Key::Escape, Modifiers::NONE), Some(Action::Back));
        // The arrow moves the highlight to the next stage of the list (Tanner after Synthetic 5), which Enter chooses.
        assert_eq!(press(&mut browser, &maps, Key::ArrowDown, Modifiers::NONE), None);
        assert_eq!(press(&mut browser, &maps, Key::Enter, Modifiers::NONE), Some(Action::Choose(0)));
        // A stage that cannot start is not chosen.
        browser.collection = Collection::CannotStart;
        assert_eq!(press(&mut browser, &maps, Key::Enter, Modifiers::NONE), None);
        assert_eq!(browser.nav.cursor, 2);
    }

    #[test]
    fn the_stages_page_has_a_circuit_collection_and_ignores_escape() {
        let maps = [Map { number: 54, stages: Vec::new(), origin: Origin::Retail }, rsf_map(5), rsf_map(1)];
        let mut rows = rows_of(&maps);
        rows[1].added = true;
        rows[0].circuit = true;
        let circuits = lines(&rows, &Collection::Circuits, &Filter::default(), Sort::Name, &[], &[]);
        assert_eq!(names(&rows, &circuits), ["Tanner"]);
        let mut browser = StageBrowser::default();
        browser.set_rows(rows);
        let scopes: Vec<&str> = browser.scopes().iter().map(|(_, l)| *l).collect();
        assert_eq!(scopes, ["All", "Favourites", "Recent", "Circuits", "Cannot start"]);
        browser.start_page(1);
        assert_eq!(press(&mut browser, &maps, Key::Escape, Modifiers::NONE), None);
        assert_eq!(press(&mut browser, &maps, Key::Enter, Modifiers::NONE), Some(Action::Choose(1)));
    }

    /// `RBR_LAUNCHER_SHOTS=DIR`: the big catalog's browser drawn to `DIR/stage-browser-*.png`.
    #[test]
    fn big_catalog_screenshots() {
        let Some(dir) = std::env::var_os("RBR_LAUNCHER_SHOTS").map(std::path::PathBuf::from) else {
            return;
        };
        let mut maps: Vec<Map> = (0..500).map(rsf_map).collect();
        maps.insert(0, Map { number: 54, stages: Vec::new(), origin: Origin::Retail });
        let favourites = [54, 105, 110, 128];
        let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
        for (name, collection) in [("favourites", Collection::Favourites), ("all", Collection::All)] {
            let mut browser = StageBrowser::default();
            browser.set_rows(rows_of(&maps));
            browser.open_on(1, &favourites, Some(collection));
            let facts = |_: &StageRow| vec![("Weather", "good dry · bad wet".to_owned()), ("Ghost", "none yet".into())];
            let rgba = crate::capture::draw(|ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let env = Env {
                            maps: &maps,
                            favourites: &favourites,
                            recent: &[110],
                            previews: &mut previews,
                            facts: &facts,
                        };
                        browser.ui(ui, env)
                    })
                });
            })
            .unwrap();
            crate::capture::write_png(&dir.join(format!("stage-browser-{name}.png")), &rgba).unwrap();
        }
    }

    /// At the window's smallest size the inspector's long facts wrap instead of widening the inspector past
    /// its panel (which used to slide the list underneath it): nothing overflows.
    #[test]
    fn a_narrow_inspector_fits_long_facts() {
        let maps = vec![
            Map { number: 54, stages: Vec::new(), origin: Origin::Retail },
            btb_map(1042, "Les noirs - Thizy", Some(Import::AssettoCorsa)),
        ];
        let mut rows = rows_of(&maps);
        rows[1].added = true;
        let mut browser = StageBrowser::default();
        browser.set_rows(rows);
        browser.start_page(1);
        let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 640.0))),
                ..Default::default()
            };
            ctx.run_pass(input, |ctx| {
                ctx.root_ui(|root| {
                    egui::Panel::left("narrow sidebar").exact_size(220.0).show(root, |_| {});
                    egui::CentralPanel::default().show(root, |ui| {
                        let facts = |row: &StageRow| {
                            vec![
                                ("Weather", "good dry · bad wet".to_owned()),
                                ("Country", row.country_name().to_owned()),
                                ("Author", "JCRR and co (boblebric, touno71,wimdes,dude350z)".to_owned()),
                                ("Source", "Added by you · Assetto Corsa import".to_owned()),
                            ]
                        };
                        let env =
                            Env { maps: &maps, favourites: &[], recent: &[], previews: &mut previews, facts: &facts };
                        browser.ui(ui, env);
                    });
                });
            })
            .textures_delta
            .clear();
        }
        assert!(crate::responsive::scan(&ctx).is_empty());
    }

    /// One of every source, the added ones the player's own: what the Source screenshots draw.
    fn source_maps() -> (Vec<Map>, Vec<StageRow>) {
        let maps = vec![
            Map { number: 54, stages: Vec::new(), origin: Origin::Retail },
            rsf_map(5),
            btb_map(1040, "Hokkara", None),
            rsf_map(6),
            btb_map(1041, "Mine", None),
            btb_map(1042, "Lake", Some(Import::AssettoCorsa)),
            btb_map(1043, "Hill", Some(Import::DirtRally)),
        ];
        let mut rows = rows_of(&maps);
        for k in [3, 4, 5, 6] {
            rows[k].added = true;
        }
        (maps, rows)
    }

    /// Draws `browser` with `maps` to an image: the Source screenshots' frame.
    fn shot_browser(browser: &mut StageBrowser, maps: &[Map], previews: &mut Previews) -> Result<Vec<u8>, String> {
        let facts = |_: &StageRow| vec![("Weather", "good dry · bad wet".to_owned()), ("Ghost", "none yet".into())];
        crate::capture::draw(|ctx| {
            ctx.root_ui(|root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let env = Env { maps, favourites: &[54], recent: &[], previews: &mut *previews, facts: &facts };
                    browser.ui(ui, env)
                })
            });
        })
    }

    /// The Source dropdown closed on "All sources", on the longest label and open: `DIR/stage-source-*.png`
    /// (`RBR_LAUNCHER_SOURCE_SHOTS=DIR`, needs a graphics adapter). Look at them: the dropdown fits its width
    /// next to the other dropdowns at the default window size.
    #[test]
    fn source_screenshots() {
        let Some(dir) = std::env::var_os("RBR_LAUNCHER_SOURCE_SHOTS").map(std::path::PathBuf::from) else {
            return;
        };
        let (maps, rows) = source_maps();
        let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
        for (name, source) in [("all", None), ("selected", Some(Source::AssettoCorsa))] {
            let mut browser = StageBrowser::default();
            browser.set_rows(rows.clone());
            browser.open_on(1, &[54], Some(Collection::All));
            browser.filter.source = source;
            let rgba = shot_browser(&mut browser, &maps, &mut previews).unwrap();
            crate::capture::write_png(&dir.join(format!("stage-source-{name}.png")), &rgba).unwrap();
        }
        // The open menu: a click on the Source dropdown, the filter bar's rightmost one.
        let click = crate::browser::find_popup_click(
            |ctx| {
                let (maps, rows) = source_maps();
                let mut browser = StageBrowser::default();
                browser.set_rows(rows);
                browser.open_on(1, &[54], Some(Collection::All));
                let mut previews = Previews::new(rbr_formats::data::Data::new("/nonexistent", None));
                ctx.root_ui(|root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let facts = |_: &StageRow| vec![("Weather", "good dry · bad wet".to_owned())];
                        let env =
                            Env { maps: &maps, favourites: &[54], recent: &[], previews: &mut previews, facts: &facts };
                        browser.ui(ui, env)
                    })
                });
            },
            1260.0 - 128.0 - 8.0 - 176.0 / 2.0,
        )
        .expect("the Source dropdown opens");
        let mut browser = StageBrowser::default();
        browser.set_rows(rows);
        browser.open_on(1, &[54], Some(Collection::All));
        let facts = |_: &StageRow| vec![("Weather", "good dry · bad wet".to_owned()), ("Ghost", "none yet".into())];
        let rgba = crate::capture::draw_clicking(
            |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let env =
                            Env { maps: &maps, favourites: &[54], recent: &[], previews: &mut previews, facts: &facts };
                        browser.ui(ui, env)
                    })
                });
            },
            &[click],
        )
        .unwrap();
        crate::capture::write_png(&dir.join("stage-source-open.png"), &rgba).unwrap();
    }
}
