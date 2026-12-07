//! The stage's edits behind `--edit FILE` under `--serve`: the edits file (`rbr_stage_edits`) held as a [`state::Doc`]
//! with its undo, which the serve `edit` command changes and saves, and the library models drawn over `shot` frames.
//! Presentation only: it reads the stage's collision mesh for the models' footing and writes the edits file, never
//! the stage or the physics state.
//!
//! [`geo`] is the pure geometry (the map frame, the ground under a column), [`state`] the edits with their undo,
//! [`library`] the props index, [`preview`] the library models drawn in the 3D view. [`map`] (with [`map_draw`],
//! [`backdrop`], [`tiles`] and [`osm`]) is the top-down map and [`objects`] the stage's placement dump, for the serve
//! `map`, `objects` and `where` commands (`serve/edit.rs`).

pub mod backdrop;
pub mod geo;
mod library;
pub mod map;
pub mod map_draw;
pub mod objects;
pub mod osm;
pub mod preview;
mod state;
pub mod tiles;

use crate::args::Args;
use geo::Frame;
use glam::Vec3;
use rbr_formats::data::Data;
use rbr_render::stage_probe::StageProbe;
use rbr_stage_edits::Edits;
use state::{Doc, Item};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Editor {
    doc: Doc,
    path: PathBuf,
    frame: Frame,
    probe: Option<Arc<StageProbe>>,
    library: library::Library,
    preview: preview::Preview,
    /// Ground heights (viewer y) by map position in millimetres, in memory only.
    ground: HashMap<(i64, i64), Option<f32>>,
}

/// The origin (map e, n) a track-maker stage folder states in `tm-build.json`.
pub fn read_origin(folder: &Path) -> Result<[f64; 2], String> {
    let path = folder.join("tm-build.json");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!("--edit needs a track-maker stage: {}: {e} (rbr-track-maker writes it)", path.display())
    })?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let origin =
        json.get("origin").and_then(|o| o.as_array()).and_then(|o| Some([o.first()?.as_f64()?, o.get(1)?.as_f64()?]));
    origin.ok_or_else(|| format!("{}: no \"origin\": [e, n]", path.display()))
}

/// The collision of `stage` for the models' footing: a track-maker (BTB) stage's built from its folder, as the physics
/// program prepares it, else the `.col` of the stage's files.
fn load_probe(data: &Data, stage: &str) -> Option<StageProbe> {
    let Some(track) = rbr_render::stage::btb_track(stage) else { return StageProbe::load(data, stage) };
    let built = rbr_btb::col::build(&track).map_err(|e| eprintln!("viewer: --edit: collision: {e}")).ok()?;
    let col = rbr_formats::col::parse(&built).map_err(|e| eprintln!("viewer: --edit: collision: {e}")).ok()?;
    Some(StageProbe::new(&col))
}

/// The height the ground probes start from (the first face going down from here, else from high above): the shot's
/// camera is not known to the editor.
const HINT: f32 = 0.0;

impl Editor {
    /// The editor for the stage `args.stage` (a track-maker folder's `track-1_M`) and the edits file `args.edit`.
    pub fn open(args: &Args, data: &Data) -> Result<Option<Editor>, String> {
        let Some(file) = &args.edit else { return Ok(None) };
        let stage = args.stage.as_deref().ok_or("--edit needs a stage: viewer <track folder>/track-1_M --edit FILE")?;
        let folder = Path::new(stage)
            .parent()
            .filter(|p| p.is_dir())
            .ok_or_else(|| format!("--edit: {stage} is not inside a track folder (give <track folder>/track-1_M)"))?;
        let origin = read_origin(folder)?;
        let name = folder.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let edits = if file.exists() { Edits::load(file)? } else { Edits::new(&name) };
        let probe = load_probe(data, stage).map(Arc::new);
        if probe.is_none() {
            eprintln!("viewer: --edit: no collision for {stage}; models stand on a guessed ground");
        }
        let library = library::Library::load(args.props_index.as_deref());
        Ok(Some(Editor::new(file.clone(), Frame { origin }, edits, probe, library)))
    }

    fn new(
        path: PathBuf,
        frame: Frame,
        edits: Edits,
        probe: Option<Arc<StageProbe>>,
        library: library::Library,
    ) -> Editor {
        Editor {
            doc: Doc::new(edits),
            path,
            frame,
            probe,
            library,
            preview: preview::Preview::default(),
            ground: HashMap::new(),
        }
    }

    /// Saves the edits file now (the serve `edit` command's `save`).
    pub fn save_now(&self) -> Result<(), String> {
        self.doc.edits.save(&self.path).map_err(|e| e.to_string())
    }

    /// The item's entry as JSON, with its list and index (the serve `edit` command's reply, as written).
    pub fn item_json(&self, item: Item) -> serde_json::Value {
        let (list, index) = item.address();
        let entry: Option<serde_json::Value> = match item {
            Item::Prop(i) => self.doc.edits.props.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::Remove(i) => self.doc.edits.remove.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::Building(i) => self.doc.edits.building_edits.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::BuildingAdd(i) => self.doc.edits.building_adds.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::Tree(i) => self.doc.edits.tree_edits.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::TreeAdd(i) => self.doc.edits.tree_adds.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::Hedge(i) => self.doc.edits.hedges.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::Patch(i) => self.doc.edits.patches.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::Cover(i) => self.doc.edits.covers.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::Trim(i) => self.doc.edits.trims.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::Fence(i) => self.doc.edits.fences.get(i).and_then(|e| serde_json::to_value(e).ok()),
            Item::Wall(i) => self.doc.edits.walls.get(i).and_then(|e| serde_json::to_value(e).ok()),
        };
        serde_json::json!({"list": list, "index": index, "item": entry})
    }

    /// Runs one serve `edit` command's op through the [`Doc`]: `add` (a whole entry of `list`),
    /// `move` (to e, n), `set` (the whole entry), `remove`, `undo`, `redo`, `save`.
    pub fn serve_op(&mut self, op: &serde_json::Value) -> Result<serde_json::Value, String> {
        match op["op"].as_str().unwrap_or("") {
            "add" => {
                let list = op["list"].as_str().ok_or("edit add needs \"list\"")?;
                let item = self.doc.add_json(list, &op["item"])?;
                Ok(self.item_json(item))
            }
            "move" => {
                let (list, index) = (op["list"].as_str().unwrap_or(""), op["index"].as_u64());
                let item = index
                    .and_then(|i| Item::parse(list, i as usize))
                    .ok_or("edit move needs \"list\" and \"index\"")?;
                if !self.doc.has(item) {
                    return Err("edit move: nothing there (an undo or a remove took it)".to_owned());
                }
                let (e, n) = (op["e"].as_f64(), op["n"].as_f64());
                let (e, n) = match (e, n) {
                    (Some(e), Some(n)) => (e, n),
                    _ => return Err("edit move needs \"e\" and \"n\"".to_owned()),
                };
                self.doc.checkpoint();
                self.doc.move_to(item, e, n);
                Ok(self.item_json(item))
            }
            "set" => {
                let (list, index) = (op["list"].as_str().unwrap_or(""), op["index"].as_u64());
                let item =
                    index.and_then(|i| Item::parse(list, i as usize)).ok_or("edit set needs \"list\" and \"index\"")?;
                if !self.doc.has(item) {
                    return Err("edit set: nothing there (an undo or a remove took it)".to_owned());
                }
                self.doc.set_json(item, &op["item"])?;
                Ok(self.item_json(item))
            }
            "remove" => {
                let (list, index) = (op["list"].as_str().unwrap_or(""), op["index"].as_u64());
                let item = index
                    .and_then(|i| Item::parse(list, i as usize))
                    .ok_or("edit remove needs \"list\" and \"index\"")?;
                if !self.doc.has(item) {
                    return Err("edit remove: nothing there (an undo or a remove took it)".to_owned());
                }
                self.doc.delete(item);
                Ok(serde_json::json!({"removed": true}))
            }
            "undo" => Ok(serde_json::json!({"undone": self.doc.undo()})),
            "redo" => Ok(serde_json::json!({"redone": self.doc.redo()})),
            "save" => self.save_now().map(|()| serde_json::json!({"saved": true})),
            other => Err(format!("unknown edit op {other:?} (add, move, set, remove, undo, redo, save)")),
        }
    }

    /// The edits as they stand (the map's edits layer reads them).
    pub fn edits(&self) -> &Edits {
        &self.doc.edits
    }

    /// The ground height (viewer y) under the map position (e, n): probed once, then kept. Probed from `HINT`.
    fn ground_y(&mut self, e: f64, n: f64) -> f32 {
        let key = ((e * 1000.0).round() as i64, (n * 1000.0).round() as i64);
        let (x, z) = self.frame.local(e, n);
        let probe = &self.probe;
        let found = *self.ground.entry(key).or_insert_with(|| probe.as_ref().and_then(|p| geo::ground(p, x, z, HINT)));
        found.unwrap_or(HINT - 1.5)
    }

    /// The ground height (viewer y) under (e, n) right now, without the cache (the footing probes five points).
    fn ground_at(&self, e: f64, n: f64) -> Option<f32> {
        let probe = self.probe.as_ref()?;
        let (x, z) = self.frame.local(e, n);
        geo::ground(probe, x, z, HINT)
    }

    /// Where a model of `size` at (e, n) stands (viewer y): the shared seating rule, or the single probe
    /// where the ground is missing under a corner.
    fn footing_y(&mut self, size: [f64; 3], e: f64, n: f64, yaw: f64, scale: f64) -> f32 {
        let ground = |e: f64, n: f64| self.ground_at(e, n).map(f64::from);
        rbr_stage_edits::seating::footing(size, e, n, yaw, scale, &ground)
            .map_or_else(|| self.ground_y(e, n), |z| z as f32)
    }

    /// The viewer-world point a library model stands at (what the bake gives it): on its footing.
    fn model_base(&mut self, id: &str, e: f64, n: f64, yaw: f64, scale: f64) -> Vec3 {
        let (x, z) = self.frame.local(e, n);
        let size = self.library.size_of(id, scale);
        Vec3::new(x, self.footing_y(size, e, n, yaw, scale), z)
    }
}

#[cfg(test)]
mod tests;
