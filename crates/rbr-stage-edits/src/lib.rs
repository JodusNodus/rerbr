//! Hand edits of a built stage: props placed and generated objects removed, kept in a JSON file beside the stage's
//! sources (never in the stage folder, which a rebuild replaces). The viewer's edit mode writes it; `rbr-track-maker build
//! --edits FILE` applies it, so the build stays the only way into the stage.
//!
//! Positions are map metres (`e`, `n`) in the stage's projected frame (EPSG:3812 for the Belgian stages), not route
//! distances or stage-local metres, so an edit stays where it was put when the route, the origin or the generated objects
//! change. Heights are not stored: the build settles every prop on its ground.
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The file's format version.
pub const VERSION: u32 = 1;

/// A stage's edits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Edits {
    pub version: u32,
    /// The stage these edits were made on (the track folder's name), for display only.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stage: String,
    /// The command that rebuilds the stage with these edits (program and arguments), run by the editor's Bake.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bake: Vec<String>,
    #[serde(default)]
    pub props: Vec<Prop>,
    #[serde(default)]
    pub remove: Vec<Remove>,
}

/// A placed prop: what, where, and the compass heading its front faces (degrees clockwise from north; a sign's plate
/// faces that way, a stack's long side runs across it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prop {
    pub e: f64,
    pub n: f64,
    #[serde(default)]
    pub yaw: f64,
    #[serde(flatten)]
    pub kind: Kind,
}

/// What a prop is. The words match the `--props` hand list's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// A plate on a post.
    Sign {
        #[serde(default)]
        shape: Shape,
        #[serde(default)]
        plate: Plate,
        #[serde(default)]
        symbol: Symbol,
    },
    /// A red and white chevron board; `right`: the arrow points to the right.
    Chevron {
        #[serde(default)]
        right: bool,
    },
    /// A white marker post with a black band.
    Marker,
    /// A slim lamp post with a head over the road.
    Lamp,
    /// A log stack `len` metres long.
    Logs {
        #[serde(default = "default_logs")]
        len: u8,
    },
    /// Round bales.
    Bales {
        #[serde(default = "default_count")]
        count: u8,
        #[serde(default)]
        pyramid: bool,
        #[serde(default)]
        wrap: Wrap,
    },
    Bench,
    Bollard,
    PostBox,
    WasteBasket,
}

fn default_logs() -> u8 {
    4
}

fn default_count() -> u8 {
    1
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Warning,
    Diamond,
    Round,
    Rect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Plate {
    #[default]
    White,
    Blue,
    Yellow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Symbol {
    #[default]
    Bar,
    Bend,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wrap {
    #[default]
    White,
    Green,
    Black,
    Straw,
}

/// A disc on the ground within which the build drops the generated objects of the listed classes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Remove {
    pub e: f64,
    pub n: f64,
    /// Radius, metres.
    pub r: f64,
    #[serde(default = "Class::all")]
    pub what: Vec<Class>,
}

/// The generated objects a [`Remove`] disc can drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// Trees (conifers, broadleaves).
    Trees,
    /// Shrubs, hedges' shrubs and the understorey.
    Shrubs,
    /// Verge grass strips and tufts.
    Grass,
    /// Generated props (OSM furniture, listed signs, poles' lamps), not the ones these edits place.
    Props,
}

impl Class {
    pub fn all() -> Vec<Class> {
        vec![Class::Trees, Class::Shrubs, Class::Grass, Class::Props]
    }
}

impl Remove {
    /// Whether the disc drops an object of `class` at `(e, n)`.
    pub fn drops(&self, class: Class, e: f64, n: f64) -> bool {
        self.what.contains(&class) && (e - self.e).hypot(n - self.n) <= self.r
    }
}

impl Edits {
    pub fn new(stage: &str) -> Edits {
        Edits { version: VERSION, stage: stage.to_owned(), ..Edits::default() }
    }

    /// Whether any disc drops an object of `class` at `(e, n)`.
    pub fn drops(&self, class: Class, e: f64, n: f64) -> bool {
        self.remove.iter().any(|r| r.drops(class, e, n))
    }

    pub fn from_json(text: &str) -> Result<Edits, String> {
        let edits: Edits = serde_json::from_str(text).map_err(|e| format!("edits: {e}"))?;
        if edits.version != VERSION {
            return Err(format!("edits: version {} (this build reads {VERSION})", edits.version));
        }
        Ok(edits)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("edits serialise")
    }

    pub fn load(path: &Path) -> Result<Edits, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Edits::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Writes the file through a temporary one beside it, so a crash never leaves it half written.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json() + "\n").map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_round_trips_and_defaults_fill_in() {
        let text = r#"{
            "version": 1,
            "props": [
                {"kind": "sign", "e": 748900.5, "n": 621700.25, "yaw": 90, "shape": "round", "plate": "blue"},
                {"kind": "bales", "e": 1, "n": 2, "count": 6, "wrap": "green"},
                {"kind": "marker", "e": 3, "n": 4}
            ],
            "remove": [{"e": 10, "n": 20, "r": 3}, {"e": 0, "n": 0, "r": 1, "what": ["trees"]}]
        }"#;
        let edits = Edits::from_json(text).unwrap();
        assert_eq!(
            edits.props[0].kind,
            Kind::Sign { shape: Shape::Round, plate: Plate::Blue, symbol: Symbol::Bar }
        );
        assert_eq!(edits.props[1].kind, Kind::Bales { count: 6, pyramid: false, wrap: Wrap::Green });
        assert_eq!(edits.props[2].yaw, 0.);
        assert_eq!(edits.remove[0].what, Class::all());
        assert_eq!(Edits::from_json(&edits.to_json()).unwrap(), edits);
    }

    #[test]
    fn a_disc_drops_only_its_classes_within_its_radius() {
        let mut edits = Edits::new("TM_test");
        edits.remove.push(Remove { e: 0., n: 0., r: 2., what: vec![Class::Trees] });
        assert!(edits.drops(Class::Trees, 1., 1.));
        assert!(!edits.drops(Class::Trees, 2., 1.));
        assert!(!edits.drops(Class::Shrubs, 0., 0.));
    }

    #[test]
    fn another_version_is_refused() {
        assert!(Edits::from_json(r#"{"version": 2}"#).is_err());
        assert!(Edits::from_json(r#"{"version": 1, "props": [{"kind": "rocket", "e": 0, "n": 0}]}"#).is_err());
    }
}
