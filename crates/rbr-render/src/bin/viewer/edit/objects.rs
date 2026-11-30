//! The stage editor map's placement data: the build's objects dump (`rbr-track-maker build --objects FILE`,
//! `authoring::Dump`), read from the stage folder's `objects.json` when it is there.
//!
//! Generated objects are addressed the way the edits format addresses them (class plus e, n), so an agent can feed a
//! query's result straight into an edit: a tree or shrub is `tree_edits`/`tree_adds` at (e, n), a building
//! `building_edits` at (e, n), a fence, wall or rail a removal disc of its class over its line.

use std::path::Path;

/// A generated building: its OSM way id (negative: LiDAR-only or added), its footprint and its drawn heights.
#[derive(Clone, Debug)]
pub struct Building {
    pub id: i64,
    pub ring: Vec<[f64; 2]>,
    pub z0: Option<f64>,
    pub z1: Option<f64>,
}

/// A placed tree or shrub.
#[derive(Clone, Debug)]
pub struct Plant {
    pub e: f64,
    pub n: f64,
    pub z: f64,
    pub height: f64,
    pub crown: f64,
    pub kind: String,
    pub source: String,
    pub cover: String,
    pub fill: bool,
}

/// A drawn barrier way, a hand list's line, or the edits' own fence or wall: a polyline with its kind words.
#[derive(Clone, Debug)]
pub struct Way {
    pub id: Option<i64>,
    pub kind: String,
    pub line: Vec<[f64; 2]>,
    pub detail: String,
}

/// A placed prop.
#[derive(Clone, Debug)]
pub struct Prop {
    pub kind: String,
    pub e: f64,
    pub n: f64,
    pub yaw: f64,
    pub exact: bool,
    pub detail: String,
}

/// A pole or a pylon.
#[derive(Clone, Debug)]
pub struct Pole {
    pub e: f64,
    pub n: f64,
    pub height: f64,
    pub pylon: bool,
}

/// A verge tuft or strip.
#[derive(Clone, Debug)]
pub struct Grass {
    pub model: String,
    pub at: [f64; 3],
    pub height: f64,
    pub width: f64,
}

/// The dump: every layer the map draws.
#[derive(Clone, Debug, Default)]
pub struct Objects {
    pub buildings: Vec<Building>,
    pub plants: Vec<Plant>,
    pub barriers: Vec<Way>,
    pub rails: Vec<Way>,
    pub fences: Vec<Way>,
    pub edit_lines: Vec<Way>,
    pub props: Vec<Prop>,
    pub models: Vec<Prop>,
    pub lamps: Vec<[f64; 2]>,
    pub poles: Vec<Pole>,
    pub wires: Vec<Vec<[f64; 3]>>,
    pub tufts: Vec<Grass>,
    pub strips: Vec<Grass>,
}

fn point(row: &serde_json::Value) -> Option<[f64; 2]> {
    Some([row[0].as_f64()?, row[1].as_f64()?])
}

fn line(rows: &serde_json::Value) -> Vec<[f64; 2]> {
    rows.as_array().into_iter().flatten().filter_map(point).collect()
}

impl Objects {
    /// Reads the dump at `path` (missing keys read as empty, so an old `labels`-era file still loads).
    pub fn load(path: &Path) -> Result<Objects, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let num = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0);
        let str = |v: &serde_json::Value| v.as_str().unwrap_or("").to_owned();
        let buildings = v["buildings"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|b| Building {
                id: b["id"].as_i64().unwrap_or(0),
                ring: line(&b["ring"]),
                z0: b["z0"].as_f64(),
                z1: b["z1"].as_f64(),
            })
            .collect();
        let plants = v["trees"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                Some(Plant {
                    e: t[0].as_f64()?,
                    n: t[1].as_f64()?,
                    z: t[2].as_f64()?,
                    height: t[3].as_f64()?,
                    crown: t[4].as_f64()?,
                    kind: t[5].as_str().unwrap_or("").to_owned(),
                    source: t[6].as_str().unwrap_or("").to_owned(),
                    cover: t[7].as_str().unwrap_or("").to_owned(),
                    fill: t[8].as_bool().unwrap_or(false),
                })
            })
            .collect();
        let ways = |key: &str| {
            v[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|w| Way {
                    id: w["id"].as_i64(),
                    kind: str(&w["kind"]),
                    line: if w["line"].is_array() { line(&w["line"]) } else { Vec::new() },
                    detail: str(&w["detail"]),
                })
                .collect()
        };
        let props = |key: &str| {
            v[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| Prop {
                    kind: str(&p["kind"]),
                    e: num(&p["e"]),
                    n: num(&p["n"]),
                    yaw: num(&p["yaw"]),
                    exact: p["exact"].as_bool().unwrap_or(false),
                    detail: str(&p["detail"]),
                })
                .collect()
        };
        let poles = v["poles"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| Pole { e: num(&p["e"]), n: num(&p["n"]), height: num(&p["height"]), pylon: false })
            .chain(v["pylons"].as_array().into_iter().flatten().map(|p| Pole {
                e: num(&p["e"]),
                n: num(&p["n"]),
                height: num(&p["height"]),
                pylon: true,
            }))
            .collect();
        let grass = |key: &str| {
            v[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|g| Grass {
                    model: str(&g["model"]),
                    at: [num(&g["at"][0]), num(&g["at"][1]), num(&g["at"][2])],
                    height: num(&g["height"]),
                    width: num(&g["width"]),
                })
                .collect()
        };
        Ok(Objects {
            buildings,
            plants,
            barriers: ways("barriers"),
            rails: ways("rails"),
            fences: ways("fences"),
            edit_lines: ways("edit_lines"),
            props: props("props"),
            models: v["models"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| Prop {
                    kind: format!("model {}", str(&p["id"])),
                    e: num(&p["e"]),
                    n: num(&p["n"]),
                    yaw: num(&p["yaw"]),
                    exact: true,
                    detail: str(&p["id"]),
                })
                .collect(),
            lamps: v["lamps"].as_array().into_iter().flatten().filter_map(point).collect(),
            poles,
            wires: v["wires"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|w| {
                    w.as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|p| Some([p[0].as_f64()?, p[1].as_f64()?, p[2].as_f64()?]))
                        .collect()
                })
                .collect(),
            tufts: grass("tufts"),
            strips: grass("strips"),
        })
    }

    /// Whether the dump holds anything at all (an old labels-era file has buildings and trees only).
    pub fn is_empty(&self) -> bool {
        self.buildings.is_empty()
            && self.plants.is_empty()
            && self.barriers.is_empty()
            && self.props.is_empty()
            && self.poles.is_empty()
    }

    /// The label of a building: its OSM way id, or `lidar` and the cluster's number (as `labels` names it).
    pub fn building_name(id: i64) -> String {
        if id > 0 {
            format!("osm {id}")
        } else {
            format!("lidar {}", -id)
        }
    }

    /// Counts per layer (the map reply's `drawn`).
    pub fn counts(&self) -> Vec<(&'static str, usize)> {
        vec![
            ("buildings", self.buildings.len()),
            ("trees", self.plants.len()),
            ("barriers", self.barriers.len()),
            ("rails", self.rails.len()),
            ("fences", self.fences.len()),
            ("edit_lines", self.edit_lines.len()),
            ("props", self.props.len()),
            ("models", self.models.len()),
            ("lamps", self.lamps.len()),
            ("poles", self.poles.len()),
            ("wires", self.wires.len()),
            ("tufts", self.tufts.len()),
            ("strips", self.strips.len()),
        ]
    }
}

/// Whether an object's haystack (`layer kind source detail`, lowercased) passes the serve `objects` command's
/// kind filter (`all`, a layer name, or a word the haystack contains: `tree`, `shrub`, `hedge`, `fence`, ...).
pub fn kind_matches(hay: &str, kind: &str) -> bool {
    let kind = kind.to_lowercase();
    match kind.as_str() {
        "all" | "" => true,
        "tree" | "trees" => hay.contains("tree") || hay.contains("conifer") || hay.contains("broadleaf"),
        "shrub" | "shrubs" => hay.contains("shrub"),
        "hedge" | "hedges" => hay.contains("hedge"),
        "building" | "buildings" => hay.contains("building"),
        "fence" | "fences" => hay.contains("fence"),
        "wall" | "walls" => hay.contains("wall"),
        "rail" | "rails" | "guardrail" | "guardrails" => hay.contains("rail"),
        "prop" | "props" => hay.contains("prop") || hay.contains("model"),
        "pole" | "poles" | "pylon" | "lamp" => hay.contains("pole") || hay.contains("pylon") || hay.contains("lamp"),
        "tuft" | "tufts" | "strip" | "strips" | "verge" | "grass" => {
            hay.contains("tuft") || hay.contains("strip") || hay.contains("verge") || hay.contains("grass")
        }
        _ => hay.contains(kind.as_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dump() -> serde_json::Value {
        serde_json::json!({
            "version": 1,
            "buildings": [{"id": 4242, "ring": [[0., 0.], [5., 0.], [5., 4.], [0., 4.]], "z0": 100., "z1": 106.}],
            "trees": [[10., 20., 5., 12., 3., "broadleaf", "lidar", "", false],
                      [11., 21., 5., 1., 1., "shrub", "hedge", "", false]],
            "props": [{"kind": "marker post", "e": 12., "n": 22., "yaw": 90., "exact": false, "detail": "marker post"}],
            "poles": [{"e": 30., "n": 40., "height": 8.}],
            "tufts": [{"model": "grass", "at": [50., 60., 5.], "height": 0.4, "width": 0.5}],
        })
    }

    fn load_dump() -> Objects {
        let dir = std::env::temp_dir().join(format!("rbr-map-objects-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("objects.json");
        std::fs::write(&path, serde_json::to_string(&dump()).unwrap()).unwrap();
        let objects = Objects::load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        objects
    }

    #[test]
    fn the_dump_loads_each_layer_by_position() {
        let o = load_dump();
        assert_eq!(o.buildings.len(), 1);
        assert_eq!(o.buildings[0].ring.len(), 4);
        assert_eq!(o.plants.len(), 2);
        assert_eq!((o.plants[1].source.as_str(), o.plants[1].e), ("hedge", 11.));
        assert_eq!((o.props[0].kind.as_str(), o.props[0].yaw), ("marker post", 90.));
        assert_eq!((o.poles[0].e, o.poles[0].pylon), (30., false));
        assert_eq!(o.tufts[0].model.as_str(), "grass");
        assert!(o.rails.is_empty() && o.wires.is_empty());
        assert!(!o.is_empty());
    }

    #[test]
    fn an_old_labels_file_loads_its_buildings_and_trees() {
        let dir = std::env::temp_dir().join(format!("rbr-map-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("objects.json");
        std::fs::write(
            &path,
            r#"{"version": 1, "buildings": [], "trees_columns": ["e","n","z","height","crown","kind"],
            "trees": [[1.0, 2.0, 3.0, 12.0, 3.0, "conifer"]]}"#,
        )
        .unwrap();
        let o = Objects::load(&path).unwrap();
        assert_eq!(o.plants.len(), 1);
        assert_eq!(o.plants[0].kind.as_str(), "conifer");
        assert!(o.props.is_empty() && o.poles.is_empty());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn the_kind_filter_matches_each_layer() {
        assert!(kind_matches("trees conifer lidar", "tree"));
        assert!(kind_matches("trees shrub hedge", "shrub"));
        assert!(kind_matches("trees shrub hedge", "hedge"));
        assert!(kind_matches("buildings osm 4242", "building"));
        assert!(kind_matches("fences wood posts, wire", "fence"));
        assert!(kind_matches("props marker post", "prop"));
        assert!(!kind_matches("props marker post", "pole"));
        assert!(kind_matches("verge tuft grass", "grass"));
        assert!(kind_matches("poles lamp", "lamp"));
        assert!(kind_matches("anything", "all"));
        assert!(kind_matches("props chevron right", "chevron"));
    }
}
