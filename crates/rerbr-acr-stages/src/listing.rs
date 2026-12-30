//! The stages the containers bring, from the game's own lists: every mod carries its copy of them with its rows added.
use crate::content::Content;
use crate::kit::Kit;
use crate::package::Package;
use crate::props::Props;
use crate::table::rows;
use std::collections::BTreeMap;
use std::path::PathBuf;

const LISTS: &str = "/Game/Data/Database/Main/TrackSelection";
const COMMON: &str = "/Game/Data/Database/Main/Common";
/// The unit of `GeoCoordinates`: a hundredth of an arc second (Hafren's 18883245 is 52.4535 degrees north).
const DEGREE: f64 = 360_000.;

/// One way of driving a stage.
#[derive(Clone, Debug)]
pub struct Variant {
    /// Its row in the list of variants.
    pub id: String,
    pub title: String,
    /// The stage it drives: its row in the list of tracks.
    pub track: String,
    /// The location it belongs to and the country's row (`Austria`).
    pub location: String,
    pub country: String,
    /// The level's package.
    pub level: String,
    /// The data layers the game turns on for it, by their assets' packages.
    pub layers: Vec<String>,
    /// The sectors' lengths, km.
    pub sectors: Vec<f64>,
    /// Latitude and longitude of the start, degrees, where they are its own.
    pub place: Option<[f64; 2]>,
    pub circuit: bool,
    /// The texture the game's menu shows of it, by its package. A mod's stage that shows one of the game's own pictures
    /// has none: that is another stage.
    pub picture: Option<String>,
    /// What its level is built from, where the level itself is not installed.
    pub kit: Option<Kit>,
    /// The container its list is in.
    pub list: PathBuf,
}

/// The row a reference to another list names.
fn row(props: Option<&Props>) -> String {
    props.map(|p| p.text("Row").to_owned()).unwrap_or_default()
}

/// The mapping of row to asset in a list of assets (levels, data layers, textures).
fn assets(content: &Content, path: &str, class: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for entry in content.versions(path) {
        rows(&Package::version(content, path, *entry)?, class, |name, props| {
            out.insert(name.to_string(), props.text("Value").to_owned());
            Ok(())
        })?;
    }
    Ok(out)
}

/// A name the mod wrote; the game's own are keys of its translations (`TRACK_HAFRENSOUTH_...`).
fn written(name: &str) -> Option<&str> {
    let key = name.contains('_') && !name.contains(|c: char| c.is_whitespace() || c.is_lowercase());
    (!key && !name.is_empty()).then_some(name)
}

/// The title of one of the game's own variants, from its id: `GreeceS3ElatiaCut1Forward` is `Elatia Cut 1 Forward`. Their
/// names are in the game's translations, which are not read.
fn title(id: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let kind = |c: char| if c.is_ascii_digit() { 0 } else { 1 + u8::from(c.is_uppercase()) };
    let mut before = None;
    for c in id.chars() {
        // A word starts at a capital and at either end of a number.
        let new = kind(c) == 2 || before.is_none_or(|b| (b == 0) != (kind(c) == 0));
        match words.last_mut() {
            Some(word) if !new => word.push(c),
            _ => words.push(c.into()),
        }
        before = Some(kind(c));
    }
    // The country and the stage's number come first: `Greece S 3`.
    let stage = words.windows(2).position(|w| w[0] == "S" && w[1].starts_with(|c: char| c.is_ascii_digit()));
    words.split_off(stage.map_or(0, |at| at + 2)).join(" ")
}

impl Variant {
    /// Its length, km.
    pub fn length(&self) -> f64 {
        self.sectors.iter().sum()
    }
}

/// Every variant of every stage whose level, or what it is built from, is installed, by title.
pub fn variants(content: &Content) -> Result<Vec<Variant>, String> {
    let levels = assets(content, &format!("{COMMON}/DT_Levels"), "DBLevel")?;
    let layers = assets(content, &format!("{COMMON}/DT_DataLayers"), "DBDataLayer")?;
    let textures = assets(content, &format!("{LISTS}/DT_TracksTextures"), "DBTexture")?;
    let mut locations = BTreeMap::new();
    let path = format!("{LISTS}/DT_TracksLocations");
    for entry in content.versions(&path) {
        rows(&Package::version(content, &path, *entry)?, "DBTrackLocation", |name, p| {
            let title = written(p.text("Name")).map_or_else(|| title(&name), str::to_owned);
            locations.insert(name.to_string(), (title, row(p.structure("Country"))));
            Ok(())
        })?;
    }
    let mut tracks = BTreeMap::new();
    let path = format!("{LISTS}/DT_Tracks");
    for entry in content.versions(&path) {
        rows(&Package::version(content, &path, *entry)?, "DBTrack", |name, p| {
            let title = written(p.text("Name")).unwrap_or(&name).to_owned();
            tracks.insert(name.to_string(), (title, row(p.structure("Location")), row(p.structure("Asset"))));
            Ok(())
        })?;
    }
    let mut out = BTreeMap::new();
    let path = format!("{LISTS}/DT_TracksVariants");
    for entry in content.versions(&path) {
        let package = Package::version(content, &path, *entry)?;
        rows(&package, "DBTrackVariant", |name, p| {
            let track = row(p.structure("Track"));
            let Some((stage, location, asset)) = tracks.get(&track) else { return Ok(()) };
            let Some(level) = levels.get(asset) else { return Ok(()) };
            let kit = content.kits.iter().find(|k| k.level.eq_ignore_ascii_case(level) && !content.has(level));
            if kit.is_none() && !content.has(level) {
                return Ok(());
            }
            let (place, country) = locations.get(location).cloned().unwrap_or_default();
            let on = p.structure("DataLayers").and_then(|d| d.structure("Common"));
            let start = p.structure("StartLocation");
            let variant = Variant {
                id: name.to_string(),
                title: match (written(p.text("StageName")), written(p.text("Name"))) {
                    (Some(full), _) => full.to_owned(),
                    (None, Some(short)) => format!("{stage} {short}"),
                    (None, None) => title(&name),
                },
                track,
                location: place,
                country,
                level: level.clone(),
                layers: on
                    .map(|o| o.items("Value").iter().filter_map(|v| layers.get(&row(v.structure())).cloned()).collect())
                    .unwrap_or_default(),
                sectors: p
                    .items("Sectors")
                    .iter()
                    .filter_map(|s| s.structure())
                    .map(|s| s.number("Length", 0.))
                    .collect(),
                // A kit's row is a copy of one of the game's, with that stage's place.
                place: start
                    .filter(|_| kit.is_none())
                    .map(|s| ["Latitude", "Longitude"].map(|k| s.number(k, 0.) / DEGREE))
                    .filter(|p| *p != [0., 0.]),
                circuit: p.bool("bIsCircuit", false),
                picture: textures
                    .get(&row(p.structure("VariantImage")))
                    .filter(|t| content.has(t) && (content.is_mods(t) || !content.is_mods(level)))
                    .cloned(),
                kit: kit.cloned(),
                list: content.container(*entry).to_owned(),
            };
            // A mod's copy of the list repeats the game's rows: the first container to bring a row names it.
            out.entry(variant.id.clone()).or_insert(variant);
            Ok(())
        })?;
    }
    let mut out: Vec<Variant> = out.into_values().collect();
    out.sort_by(|a, b| (&a.location, &a.title).cmp(&(&b.location, &b.title)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_own_stages_are_named_by_their_ids() {
        assert_eq!(title("GreeceS3ElatiaCut1Forward"), "Elatia Cut 1 Forward");
        assert_eq!(title("WelesS4HafrenSouthFullReverse"), "Hafren South Full Reverse");
        assert_eq!(title("LivignoTestTrack01FullForward"), "Livigno Test Track 01 Full Forward");
    }

    #[test]
    fn a_translation_key_is_no_name() {
        assert_eq!(written("TRACK_HAFRENSOUTH_FULL_FORWARD"), None);
        assert_eq!(written("Gösselsberg Half 1"), Some("Gösselsberg Half 1"));
        assert_eq!(written("TOSSA"), Some("TOSSA"));
    }
}
