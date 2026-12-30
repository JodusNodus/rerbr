//! BTB (Bob's Track Builder) stages in the launcher (`notes/btb.md` "Playing"): the BTB folders of the RallySimFans
//! install and the player's `tracks` folder listed with its stages, and Start preparing the files the stage plays (`rbr_btb::stage`). A BTB stage is a
//! stage of its own number: its weathers are the rows of the sky map (`rbr_btb::stage::SKY_MAP`) under that number, and
//! its records and ghosts are kept under it as a community stage's are.

use std::path::{Path, PathBuf};

use rbr_btb::{ids, stage, track};

use crate::catalog::{Map, Origin, Stage};
use crate::Form;

/// A listed BTB stage. The map's number is its RSF id, else a synthetic one no other map has ([`synthetic`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Btb {
    /// The stage's directory: `RX_CONTENT/Tracks/<folder>/` of the RSF install or `tracks/<folder>/` of the player's.
    pub folder: PathBuf,
    /// `track.ini`'s name, else the folder's.
    pub name: String,
    pub author: Option<String>,
    /// The country's code, upper case: `track.ini`'s `countrycode`, else the RSF stage list's `short_country` under the stage's id.
    pub country: Option<String>,
    /// `track.ini`'s `latitude` and `longitude`, when it gives them (a converted stage whose source has geotags).
    pub place: Option<(f32, f32)>,
    pub km: Option<f32>,
    /// The `rbr-standalone --surface` word, from `track.ini` (the plugin plays gravel when it names none).
    pub surface: &'static str,
    /// A circuit by its own files (`track.ini` `circuit=1`): its line is a closed ring and it plays as laps or free roam
    /// (`rbr-standalone --laps`). A stage that merely looks like one ([`rbr_btb::circuit`]) plays both ways.
    pub circuit: bool,
    pub free_roam: bool,
    /// Why it cannot start.
    pub problem: Option<String>,
    /// The game it was converted from, when it was: the converter's provenance file in the stage's folder says so.
    pub import: Option<Import>,
    /// `track.ini`'s `weather_good` and `weather_bad`, when it names them (a converted DiRT Rally stage's own
    /// conditions): the `TrackSettings.ini` sections of map 41's rows the Good and Bad weathers take.
    pub weather: [Option<String>; 2],
}

/// A stage converted from another game's track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Import {
    /// `rbr_ac_tracks` writes `ac-conversion.json`.
    AssettoCorsa,
    /// `rbr_dirt_rally` writes `dr-conversion.json`.
    DirtRally,
    /// A stage converted by the Assetto Corsa Rally import ReRBR had (`notes/btb.md`): it left `acr-conversion.json`.
    AssettoCorsaRally,
}

impl Import {
    fn of(folder: &Path) -> Option<Import> {
        [
            (rbr_ac_tracks::assetto::stage::CONVERSION_FILE, Import::AssettoCorsa),
            (rbr_dirt_rally::stage::CONVERSION_FILE, Import::DirtRally),
            ("acr-conversion.json", Import::AssettoCorsaRally),
        ]
        .into_iter()
        .find_map(|(file, import)| folder.join(file).is_file().then_some(import))
    }
}

impl Btb {
    /// 0 gravel, 1 tarmac, 2 snow, as `Map::surface`.
    pub fn surface_kind(&self) -> u32 {
        ["gravel", "tarmac", "snow"].iter().position(|s| *s == self.surface).unwrap_or(0) as u32
    }

    /// Writes the stage `number`'s files into `home/btb/<folder>/`; the stage name that loads them. `as_circuit`
    /// closes a stage that is not a circuit by its files into a ring, in a folder of its own beside the stage's.
    /// The sky stage's retail files come from the install's `Maps` folder (else the base's).
    pub fn prepare(
        &self,
        number: u32,
        data: &rbr_formats::data::Data,
        home: &Path,
        as_circuit: bool,
    ) -> Result<String, String> {
        let mut track = track::Track::open(&self.folder)?;
        let mut folder = track.name.clone();
        if as_circuit && !track.info.circuit {
            track = track.into_auto_circuit();
            folder += " (circuit)";
        }
        stage::prepare(&track, number, data, &home.join("btb").join(folder))
    }
}

/// The BTB stages of the RSF install `root` as maps, the ones whose number `taken` not already.
pub fn maps(root: &Path, taken: impl Fn(u32) -> bool) -> Vec<Map> {
    let ids = ids::match_ids(root).0.into_iter().map(|(f, id, _)| (f, id)).collect();
    list(track::scan(root), &ids, &rbr_formats::rsf::stage_list(root), taken)
}

/// The BTB stages in the folder `dir` (`<dir>/<stage>/`) as maps, the ones whose number `taken` not already. They have
/// no RSF id: each gets a synthetic number.
pub fn folder_maps(dir: &Path, taken: impl Fn(u32) -> bool) -> Vec<Map> {
    list(track::scan_dir(dir), &Default::default(), &Default::default(), taken)
}

fn list(
    found: Vec<Result<track::Track, (PathBuf, String)>>,
    ids: &std::collections::HashMap<PathBuf, u32>,
    list: &std::collections::HashMap<u32, rbr_formats::rsf::ListEntry>,
    taken: impl Fn(u32) -> bool,
) -> Vec<Map> {
    let mut used = Vec::new();
    let mut maps = Vec::new();
    for found in found {
        let Ok(track) = found else { continue };
        let free = |n: u32| !taken(n) && !used.contains(&n);
        let number =
            ids.get(&track.folder).copied().filter(|&n| free(n)).unwrap_or_else(|| synthetic(&track.name, free));
        used.push(number);
        let name =
            if track.info.name.trim().is_empty() { track.name.clone() } else { track.info.name.trim().to_owned() };
        let country = track.info.country.as_ref().or_else(|| list.get(&number)?.get("short_country"));
        let btb = Btb {
            name,
            country: country.map(|c| c.trim().to_uppercase()).filter(|c| !c.is_empty()),
            place: track.info.place.map(|[lat, lon]| (lat as f32, lon as f32)),
            author: track.info.author.clone().filter(|a| !a.trim().is_empty()),
            km: track.info.length_km.map(|km| km as f32),
            surface: stage::surface(&track).unwrap_or("gravel"),
            circuit: track.info.circuit,
            free_roam: track.info.free_roam,
            problem: None,
            import: Import::of(&track.folder),
            weather: [track.info.weather_good.clone(), track.info.weather_bad.clone()],
            folder: track.folder.clone(),
        };
        let stage = Stage { name: stage::stage_name(&btb.folder, number), map: number, letter: stage::LETTER };
        maps.push(Map { number, stages: vec![stage], origin: Origin::Btb(btb) });
    }
    maps
}

/// The first of the numbers [`synthetic`] gives: above any RSF id.
pub const SYNTHETIC: u32 = 1_000_000;

/// A stable number for a BTB folder without an RSF id: from [`SYNTHETIC`] up, from the folder's name.
fn synthetic(name: &str, free: impl Fn(u32) -> bool) -> u32 {
    let hash = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    let mut number = SYNTHETIC + hash % SYNTHETIC;
    while !free(number) {
        number += 1;
    }
    number
}

impl Form {
    /// The launch of a BTB `stage`: its files prepared in the player's folder and named in place of the listed folder,
    /// and the BTB stage's arguments for `rbr-standalone`: the surface, and the retail map whose weather rows it
    /// plays. Other stages need a surface argument only for an explicit car spec override.
    /// Returns `None` with the status when the files cannot be built.
    pub fn btb_launch(&mut self, stage: Stage, extra: Vec<String>) -> Option<(Stage, Vec<String>)> {
        let Some(map) = self.catalog.map(stage.map) else { return Some((stage, extra)) };
        let surface = self.car_surface_for(map);
        self.btb_launch_on(stage, surface, extra)
    }

    /// [`Form::btb_launch`] with the car's setup surface given (a test drive's is the edited setup's).
    pub(crate) fn btb_launch_on(
        &mut self,
        mut stage: Stage,
        surface: u32,
        mut extra: Vec<String>,
    ) -> Option<(Stage, Vec<String>)> {
        let Some(map) = self.catalog.map(stage.map) else { return Some((stage, extra)) };
        if map.btb().is_some() || surface != map.surface() {
            extra.extend(["--surface".to_owned(), crate::setup_page::SURFACES[surface as usize].to_owned()]);
        }
        let Some(btb) = map.btb().cloned() else { return Some((stage, extra)) };
        match btb.prepare(stage.map, &self.data, &self.here(), self.page == crate::pages::Page::Circuit) {
            Ok(name) => stage.name = name,
            Err(e) => {
                self.status = format!("{}: {e}", btb.name);
                return None;
            }
        }
        extra.extend(["--btb".to_owned(), stage::SKY_MAP.to_string()]);
        Some((stage, extra))
    }
}
