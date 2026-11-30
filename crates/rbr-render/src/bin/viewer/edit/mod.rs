//! The edit mode (`viewer STAGE --edit FILE`): a free camera over a track-maker stage, with props, removal discs and
//! ground polygons (patches, covers) placed on the ground under the cursor into an edits file (`rbr_stage_edits`),
//! which `rbr-track-maker build --edits` applies. Presentation only: it reads the stage's collision mesh and writes the
//! edits file, never the stage or the physics state.
//!
//! [`geo`] is the pure geometry (frames, rays, pixels), [`state`] the edits with their undo, [`bake`] the Bake button's
//! background run, [`ui`] the side panel and the overlay. This module holds the editor: the tools' state, the pointer
//! and key handling the window forwards, the ground heights, and the autosave. The window's side of it is
//! `window/edit.rs`.

pub mod backdrop;
mod bake;
pub mod geo;
pub mod lambert;
mod library;
pub mod map;
pub mod map_draw;
pub mod objects;
pub mod osm;
mod state;
pub mod tiles;
mod ui;

use crate::args::Args;
use backdrop::{Backdrop, MapData};
use geo::Frame;
use glam::{Mat4, Vec2, Vec3};
use map::{Layer, MapLine, MapView};
use objects::Objects;
use rbr_formats::data::Data;
use rbr_render::camera::{FreeFly, Lens};
use rbr_render::stage_probe::StageProbe;
use rbr_stage_edits::{polygon_contains, Class, CoverKind, Edits, Ground, Kind, Prop, Remove};
use state::{Doc, Item, TURN};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

/// How long after the last change the file is written.
const AUTOSAVE: Duration = Duration::from_millis(800);
/// How near, in points, a click must be to a marker to pick it.
const PICK_RADIUS: f32 = 18.0;
/// Points the pointer moves before a press on a marker becomes a drag.
const DRAG_START: f32 = 3.0;
/// How far Ctrl+D puts the copy, metres.
const DUPLICATE: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Prop,
    Disc,
    Patch,
    Cover,
    Trim,
}

/// A polygon being drawn: the tool it is for and its corners so far (map metres).
#[derive(Clone, Debug)]
struct Draft {
    tool: Tool,
    points: Vec<[f64; 2]>,
}

/// The camera of the frame last drawn, for picking and the overlay.
#[derive(Clone, Copy, Debug)]
struct View {
    view_projection: Mat4,
    eye: Vec3,
    forward: Vec3,
    /// The image's size in the overlay's points.
    size: Vec2,
}

/// What the map cursor reads: the map position, the s and lateral offset on the driveline, and the nearest
/// placed object with its label and metres.
pub struct MapCursor {
    pub e: f64,
    pub n: f64,
    pub road: Option<(f64, f64)>,
    pub near: Option<(String, f64)>,
}

pub struct Editor {
    doc: Doc,
    path: PathBuf,
    stage: String,
    frame: Frame,
    probe: Option<Arc<StageProbe>>,
    tool: Tool,
    /// The top-down map's view when map mode is on (M toggles): the window shows the serve `map` render and the
    /// tools work in plan on the same `Doc`.
    map: Option<MapView>,
    /// The vector layers the map mode draws (the edits are always on, as in the serve `map`).
    map_layers: Vec<Layer>,
    /// The map's backdrop (B cycles) and the project folder its imagery comes from (`--map-data`, else the
    /// installed stage's `tm-build.json` `source`).
    backdrop: Backdrop,
    map_data: Option<MapData>,
    /// The last map render's corner note (tiles used, blank share, missing OSM squares).
    map_note: String,
    /// The stage's driveline (road headings, the cursor's s) and the placement dump, for the map mode.
    line: Option<MapLine>,
    objects: Objects,
    /// The map image's cache key and RGBA bytes, and its texture once painted.
    map_cache: Option<(String, Vec<u8>, u32, u32)>,
    map_tex: Option<egui::TextureHandle>,
    /// The cache key the map texture holds (the upload follows the image).
    map_uploaded: Option<String>,
    /// Whether a map pan drag holds the pointer, and the last press for a double-click.
    pan_hold: bool,
    last_press: Option<(Instant, Vec2)>,
    selected: Option<Item>,
    /// The prop the Place prop tool places, with its parameters.
    kind: Kind,
    /// Degrees added to the facing-the-camera heading of the next prop (Q and E).
    yaw_offset: f64,
    disc_radius: f64,
    disc_classes: Vec<Class>,
    /// The ground of the next patch the Patch tool draws.
    patch_ground: Ground,
    /// The kind, density and height of the next cover the Cover tool draws.
    cover_kind: CoverKind,
    cover_density: f64,
    cover_height: Option<[f64; 2]>,
    /// The maximum and minimum height and the trimmed look of the next trim the Trim tool draws.
    trim_max: f64,
    trim_min: Option<f64>,
    trim_trimmed: bool,
    /// The polygon being drawn, if any.
    draft: Option<Draft>,
    /// Whether a panel field changed last frame (a slider drag is one undo step).
    field_active: bool,
    /// Ground heights (viewer y) by map position in millimetres, in memory only.
    ground: HashMap<(i64, i64), Option<f32>>,
    status: String,
    /// The revision the file holds, the last one seen, and when it changed.
    saved: u64,
    seen: u64,
    changed_at: Option<Instant>,
    bake: bake::Bake,
    library: library::Library,
    /// The panel is folded away (Tab).
    folded: bool,
    view: Option<View>,
    /// The pointer in points; whether the panel holds it; the panel's extent.
    pointer: Option<Vec2>,
    panel: egui::Rect,
    /// The ground under the pointer.
    hover: Option<Vec3>,
    /// An item held by the pointer, the vertex of a polygon it holds (whole without), and where the press began.
    drag: Option<(Item, Option<usize>, Vec2, bool)>,
    events: Vec<egui::Event>,
    fly: Option<FreeFly>,
    scale: f32,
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

/// A prop at `hit` (a viewer-world ground point), its front towards `eye`, turned by `offset` degrees.
pub fn new_prop(kind: &Kind, hit: Vec3, eye: Vec3, frame: &Frame, offset: f64) -> Prop {
    let (e, n) = frame.map_of(hit);
    let yaw = (geo::heading(hit, eye) + offset).rem_euclid(360.0);
    Prop { e, n, yaw: (yaw * 10.0).round() / 10.0 % 360.0, kind: kind.clone() }
}

/// The camera that looks at `target` from behind and above, along the heading of `forward`.
pub fn fly_to(target: Vec3, forward: Vec3) -> FreeFly {
    let flat = Vec3::new(forward.x, 0.0, forward.z).try_normalize().unwrap_or(Vec3::Z);
    let eye = target - flat * 18.0 + Vec3::Y * 9.0;
    FreeFly::looking_along(eye, target - eye)
}

/// The collision of `stage` for picking: a track-maker (BTB) stage's built from its folder, as the physics program
/// prepares it, else the `.col` of the stage's files.
pub fn load_probe(data: &Data, stage: &str) -> Option<StageProbe> {
    let Some(track) = rbr_render::stage::btb_track(stage) else { return StageProbe::load(data, stage) };
    let built = rbr_btb::col::build(&track).map_err(|e| eprintln!("viewer: --edit: collision: {e}")).ok()?;
    let col = rbr_formats::col::parse(&built).map_err(|e| eprintln!("viewer: --edit: collision: {e}")).ok()?;
    Some(StageProbe::new(&col))
}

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
            eprintln!("viewer: --edit: no collision for {stage}; nothing can be picked");
        }
        // The map mode's driveline and placement dump; without them it shows only the backdrop and the edits.
        let line = MapLine::load(folder).ok();
        if line.is_none() {
            eprintln!("viewer: --edit: no driveline for {stage}; the map has no s readout");
        }
        let objects = std::fs::read_to_string(folder.join("objects.json"))
            .ok()
            .and_then(|_| Objects::load(&folder.join("objects.json")).ok())
            .unwrap_or_default();
        let mut editor = Editor::new(file.clone(), name, Frame { origin }, edits, probe, line, objects);
        editor.map_data = backdrop::resolve(args.map_data.as_deref(), folder);
        if editor.map_data.is_none() {
            eprintln!("viewer: --edit: no map data (give --map-data DIR): only the stage and plain backdrops");
        }
        editor.library = library::Library::load(args.props_index.as_deref());
        editor.status = format!("{} edits loaded from {}", editor.doc.items().count(), file.display());
        Ok(Some(editor))
    }

    pub fn new(
        path: PathBuf,
        stage: String,
        frame: Frame,
        edits: Edits,
        probe: Option<Arc<StageProbe>>,
        line: Option<MapLine>,
        objects: Objects,
    ) -> Editor {
        Editor {
            doc: Doc::new(edits),
            path,
            stage,
            frame,
            probe,
            tool: Tool::Select,
            map: None,
            map_layers: Layer::defaults(),
            backdrop: Backdrop::Stage,
            map_data: None,
            map_note: String::new(),
            line,
            objects,
            map_cache: None,
            map_tex: None,
            map_uploaded: None,
            pan_hold: false,
            last_press: None,
            selected: None,
            kind: Kind::Sign { shape: Default::default(), plate: Default::default(), symbol: Default::default() },
            yaw_offset: 0.0,
            disc_radius: 3.0,
            disc_classes: Class::all(),
            patch_ground: Ground::default(),
            cover_kind: CoverKind::Bracken,
            cover_density: 1.0,
            cover_height: None,
            trim_max: 1.5,
            trim_min: None,
            trim_trimmed: false,
            draft: None,
            field_active: false,
            ground: HashMap::new(),
            status: String::new(),
            saved: 0,
            seen: 0,
            changed_at: None,
            bake: bake::Bake::default(),
            library: library::Library::load(None),
            folded: false,
            view: None,
            pointer: None,
            panel: egui::Rect::NOTHING,
            hover: None,
            drag: None,
            events: Vec::new(),
            fly: None,
            scale: 1.0,
        }
    }

    /// The frame's camera, then the pointer's pick, a drag's move and the autosave.
    pub fn frame(&mut self, view_projection: Mat4, lens: &Lens, size: Vec2, now: Instant) {
        self.set_view(view_projection, lens, size);
        self.update(now);
    }

    /// The frame's camera: its view-projection, eye and heading, and the image's size in points.
    pub fn set_view(&mut self, view_projection: Mat4, lens: &Lens, size: Vec2) {
        self.view = Some(View { view_projection, eye: lens.eye, forward: lens.forward, size });
    }

    /// The camera the window starts in: `given` (`--camera`), else the stage start's, raised and tilted down to see
    /// the ground around it.
    pub fn start(given: Option<FreeFly>, at_start: FreeFly) -> FreeFly {
        given.unwrap_or(FreeFly { position: at_start.position + Vec3::Y * 40.0, pitch: -0.5, ..at_start })
    }

    /// The camera a list click or a jump asks for, once.
    pub fn take_fly(&mut self) -> Option<FreeFly> {
        self.fly.take()
    }

    /// The map position under the pointer, if it is on the stage.
    fn cursor_map(&self) -> Option<(f64, f64)> {
        self.hover.map(|h| self.frame.map_of(h))
    }

    /// The events for egui (the panel's pointer), once.
    pub fn take_events(&mut self) -> Vec<egui::Event> {
        std::mem::take(&mut self.events)
    }

    fn over_panel(&self) -> bool {
        self.pointer.is_some_and(|p| self.panel.contains(egui::pos2(p.x, p.y)))
    }

    /// The pointer moved to the pixel `pixel`.
    pub fn pointer_moved(&mut self, pixel: Vec2) {
        let at = pixel / self.scale;
        let panning = self.pan_hold && self.map.is_some() && !self.over_panel();
        if panning {
            if let (Some(map), Some(prev)) = (self.map.as_mut(), self.pointer) {
                let s = f64::from(self.scale);
                map.pan_by(f64::from(at.x - prev.x) * s, f64::from(at.y - prev.y) * s);
            }
        }
        self.pointer = Some(at);
        self.events.push(egui::Event::PointerMoved(egui::pos2(at.x, at.y)));
    }

    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.hover = None;
        self.events.push(egui::Event::PointerGone);
    }

    pub fn scrolled(&mut self, lines: Vec2) {
        if self.over_panel() {
            let (unit, modifiers) = (egui::MouseWheelUnit::Line, egui::Modifiers::NONE);
            let (phase, source) = (egui::TouchPhase::Move, egui::MouseWheelSource::Unknown);
            let delta = egui::vec2(lines.x, lines.y);
            self.events.push(egui::Event::MouseWheel { unit, delta, phase, source, modifiers });
        } else if self.map.is_some() && self.pointer.is_some() {
            // The wheel zooms the map about the cursor (up: closer).
            self.map_zoom((-lines.y * 0.2).exp());
        }
    }

    /// The left button went down or up: the panel's, or the tool's on the stage.
    pub fn left_button(&mut self, pressed: bool) {
        let Some(at) = self.pointer else { return };
        let over = self.over_panel();
        if over || !pressed {
            let button = egui::PointerButton::Primary;
            let event = egui::Event::PointerButton {
                pos: egui::pos2(at.x, at.y),
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.events.push(event);
        }
        if !pressed {
            self.drag = None;
            return;
        }
        if over {
            return;
        }
        match self.tool {
            Tool::Select => {
                if let Some((item, vertex)) = self.nearest_vertex(at) {
                    // A corner of a patch or a cover: the drag moves it.
                    self.selected = Some(item);
                    self.drag = Some((item, Some(vertex), at, false));
                } else {
                    self.selected =
                        self.nearest(at).or_else(|| self.cursor_map().and_then(|(e, n)| self.polygon_at(e, n)));
                    self.drag = self.selected.map(|item| (item, None, at, false));
                }
            }
            Tool::Prop => self.place_prop(),
            Tool::Disc => self.place_disc(),
            Tool::Patch | Tool::Cover | Tool::Trim => self.draw_click(at),
        }
    }

    /// What a click places: the kind, a library model as the palette has it chosen (nothing until one is).
    fn pending(&self) -> Option<Kind> {
        match &self.kind {
            Kind::Model { .. } => Some(Kind::Model { id: self.library.chosen.clone()?, scale: self.library.scale }),
            kind => Some(kind.clone()),
        }
    }

    fn place_prop(&mut self) {
        let (Some(hit), Some(view), Some(kind)) = (self.hover, self.view, self.pending()) else { return };
        let prop = if self.map.is_some() {
            // In plan there is no camera to face: face along the road, turned by Q and E.
            let (e, n) = self.frame.map_of(hit);
            let along = self.line.as_ref().map(|line| line.pose(line.project(e, n).0)[3]).unwrap_or(0.0);
            let yaw = (along + self.yaw_offset).rem_euclid(360.0);
            Prop { e, n, yaw: (yaw * 10.0).round() / 10.0, kind: kind.clone() }
        } else {
            new_prop(&kind, hit, view.eye, &self.frame, self.yaw_offset)
        };
        self.yaw_offset = 0.0;
        self.selected = Some(self.doc.add_prop(prop));
    }

    fn place_disc(&mut self) {
        let Some(hit) = self.hover else { return };
        let (e, n) = self.frame.map_of(hit);
        let what = self.disc_classes.clone();
        self.selected = Some(self.doc.add_remove(Remove { e, n, r: self.disc_radius, what }));
    }

    /// Switches tool, dropping the polygon being drawn.
    fn set_tool(&mut self, tool: Tool) {
        if self.tool != tool {
            self.tool = tool;
            self.draft = None;
        }
    }

    /// A click of the Patch, Cover or Trim tool: a corner of the polygon being drawn, or its close on the first corner.
    fn draw_click(&mut self, at: Vec2) {
        let Some(hit) = self.hover else { return };
        let (e, n) = self.frame.map_of(hit);
        let first = self.draft.as_ref().filter(|d| d.points.len() >= 3).map(|d| d.points[0]);
        let close = first.is_some_and(|p| self.screen_of(p[0], p[1]).is_some_and(|s| s.distance(at) <= PICK_RADIUS));
        if self.draft.is_none() {
            self.draft = Some(Draft { tool: self.tool, points: vec![[e, n]] });
        } else if close {
            self.finish_draft();
        } else if self.draft.as_ref().is_some_and(|d| d.points.len() < 256) {
            self.draft.as_mut().unwrap().points.push([e, n]);
        }
    }

    /// Closes the polygon being drawn (three corners at least) into a patch, a cover or a trim, and selects it.
    fn finish_draft(&mut self) {
        let Some(draft) = self.draft.take() else { return };
        if draft.points.len() < 3 {
            self.draft = Some(draft);
            return;
        }
        self.selected = Some(match draft.tool {
            Tool::Patch => self.doc.add_patch(draft.points, self.patch_ground),
            Tool::Cover => self.doc.add_cover(draft.points, self.cover_kind, self.cover_density, self.cover_height),
            Tool::Trim => self.doc.add_trim(draft.points, self.trim_max, self.trim_min, self.trim_trimmed),
            _ => return,
        });
    }

    /// Drops the polygon being drawn.
    fn cancel_draft(&mut self) {
        self.draft = None;
    }

    /// Notes a panel field's frame (`prior` is the edits before the widgets ran): the first changed frame of a press
    /// checkpoints, the rest of the drag only moves the revision, so a slider drag is one undo step.
    fn field_changed(&mut self, changed: bool, prior: Edits) {
        if changed {
            if !self.field_active {
                self.doc.checkpoint_prior(prior);
            }
            self.field_active = true;
        } else {
            self.field_active = false;
        }
    }

    /// A key went down; whether the editor took it (Ctrl+Z, Ctrl+Y, Ctrl+S, Ctrl+D, Delete, Q, E, Enter and Esc).
    pub fn key(&mut self, code: KeyCode, ctrl: bool) -> bool {
        match (code, ctrl) {
            (KeyCode::KeyZ, true) => self.undo(),
            (KeyCode::KeyY, true) => self.redo(),
            (KeyCode::KeyS, true) => self.save(),
            (KeyCode::KeyD, true) => self.duplicate(),
            (KeyCode::KeyM, false) => self.toggle_map(),
            (KeyCode::KeyB, false) => self.cycle_backdrop(),
            (KeyCode::Tab, false) => self.folded = !self.folded,
            (KeyCode::Enter, _) => {
                if self.draft.is_some() {
                    self.finish_draft();
                } else {
                    return false;
                }
            }
            (KeyCode::Escape, false) => {
                if self.draft.is_some() {
                    self.cancel_draft();
                } else if self.map.take().is_some() {
                    self.pan_hold = false;
                    self.status = "map off".to_owned();
                } else {
                    return false;
                }
            }
            (KeyCode::Delete | KeyCode::Backspace, false) => {
                if let Some(item) = self.selected.take() {
                    self.doc.delete(item);
                }
            }
            (KeyCode::KeyQ | KeyCode::KeyE, false) => {
                let degrees = if code == KeyCode::KeyQ { -TURN } else { TURN };
                match (self.tool, self.selected) {
                    (Tool::Select, Some(item)) => self.doc.turn(item, degrees),
                    (Tool::Prop, _) => self.yaw_offset = (self.yaw_offset + degrees).rem_euclid(360.0),
                    _ => {}
                }
            }
            _ => return false,
        }
        true
    }

    /// Copies the selected item 2 m to the camera's right and selects the copy.
    fn duplicate(&mut self) {
        let Some(item) = self.selected else { return };
        if self.map.is_some() {
            // In plan there is no camera: copy 2 m east.
            self.selected = self.doc.duplicate(item, (2.0, 0.0)).or(self.selected);
            return;
        }
        let Some(view) = self.view else { return };
        let right = Vec2::new(view.forward.z, -view.forward.x).try_normalize().unwrap_or(Vec2::X);
        let offset = (f64::from(right.x) * DUPLICATE, f64::from(right.y) * DUPLICATE);
        self.selected = self.doc.duplicate(item, offset).or(self.selected);
    }

    fn undo(&mut self) {
        self.doc.undo();
        self.drag = None;
        self.keep_selection();
    }

    fn redo(&mut self) {
        self.doc.redo();
        self.drag = None;
        self.keep_selection();
    }

    fn keep_selection(&mut self) {
        self.selected = self.selected.filter(|&item| self.doc.has(item));
    }

    fn save(&mut self) {
        match self.doc.edits.save(&self.path) {
            Ok(()) => {
                self.saved = self.doc.revision;
                self.status = format!("saved {}", self.path.display());
            }
            Err(e) => self.status = format!("not saved: {e}"),
        }
        self.changed_at = None;
        self.seen = self.doc.revision;
    }

    /// Saves the edits file now (the serve `edit` command's `save`; the window autosaves the rest).
    pub fn save_now(&mut self) -> Result<(), String> {
        self.doc.edits.save(&self.path).map_err(|e| e.to_string())?;
        self.saved = self.doc.revision;
        self.seen = self.doc.revision;
        self.changed_at = None;
        self.status = format!("saved {}", self.path.display());
        Ok(())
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

    /// The edits as they stand (the map's edits layer reads them).
    pub fn edits(&self) -> &Edits {
        &self.doc.edits
    }

    /// Runs one serve `edit` command's op through the same [`Doc`] as the panel: `add` (a whole entry of `list`),
    /// `move` (to e, n), `set` (the whole entry), `remove`, `undo`, `redo`, `save`. Headless there is no autosave:
    /// use `save`.
    pub fn serve_op(&mut self, op: &serde_json::Value) -> Result<serde_json::Value, String> {
        match op["op"].as_str().unwrap_or("") {
            "add" => {
                let list = op["list"].as_str().ok_or("edit add needs \"list\"")?;
                let item = self.doc.add_json(list, &op["item"])?;
                self.selected = Some(item);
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
                self.selected = Some(item);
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
                self.selected = Some(item);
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
                self.keep_selection();
                Ok(serde_json::json!({"removed": true}))
            }
            "undo" => Ok(serde_json::json!({"undone": self.doc.undo()})),
            "redo" => Ok(serde_json::json!({"redone": self.doc.redo()})),
            "save" => self.save_now().map(|()| serde_json::json!({"saved": true})),
            other => Err(format!("unknown edit op {other:?} (add, move, set, remove, undo, redo, save)")),
        }
    }

    fn dirty(&self) -> bool {
        self.doc.revision != self.saved
    }

    /// The ground height (viewer y) under the map position (e, n): probed once, then kept.
    fn ground_y(&mut self, e: f64, n: f64) -> f32 {
        let hint = self.view.map_or(0.0, |v| v.eye.y);
        let key = ((e * 1000.0).round() as i64, (n * 1000.0).round() as i64);
        let (x, z) = self.frame.local(e, n);
        let probe = &self.probe;
        let found = *self.ground.entry(key).or_insert_with(|| probe.as_ref().and_then(|p| geo::ground(p, x, z, hint)));
        found.unwrap_or(hint - 1.5)
    }

    /// The viewer-world point of an item's marker (on its ground).
    fn anchor(&mut self, item: Item) -> Option<Vec3> {
        let (e, n) = self.doc.position(item)?;
        let (x, z) = self.frame.local(e, n);
        Some(Vec3::new(x, self.ground_y(e, n), z))
    }

    /// The overlay point of the map position (e, n) on its ground, if on screen.
    fn screen_of(&mut self, e: f64, n: f64) -> Option<Vec2> {
        if let Some(map) = &self.map {
            let [x, y] = map.pixel(e, n);
            let s = self.scale.max(f32::EPSILON);
            return Some(Vec2::new(x as f32 / s, y as f32 / s));
        }
        let view = self.view?;
        let (x, z) = self.frame.local(e, n);
        let y = self.ground_y(e, n);
        geo::project(view.view_projection, view.size, Vec3::new(x, y + 0.3, z)).map(|(at, _)| at)
    }

    /// The corner of a patch or a cover nearest the point `at` (points), within the picking radius.
    fn nearest_vertex(&mut self, at: Vec2) -> Option<(Item, usize)> {
        let view = self.view?;
        let mut best: Option<(Item, usize, f32)> = None;
        for item in self.doc.items().collect::<Vec<_>>() {
            let Some(points) = self.doc.polygon(item).map(|p| p.to_vec()) else { continue };
            for (vertex, p) in points.iter().enumerate() {
                let on = if self.map.is_some() {
                    self.screen_of(p[0], p[1])
                } else {
                    let (x, z) = self.frame.local(p[0], p[1]);
                    let y = self.ground_y(p[0], p[1]);
                    geo::project(view.view_projection, view.size, Vec3::new(x, y + 0.3, z)).map(|(on, _)| on)
                };
                if let Some(on) = on {
                    let d = on.distance(at);
                    if d <= PICK_RADIUS && best.is_none_or(|(_, _, b)| d < b) {
                        best = Some((item, vertex, d));
                    }
                }
            }
        }
        best.map(|(item, vertex, _)| (item, vertex))
    }

    /// The topmost patch or cover holding the map position (e, n), if any.
    fn polygon_at(&self, e: f64, n: f64) -> Option<Item> {
        self.doc.items().filter(|&item| self.doc.polygon(item).is_some_and(|p| polygon_contains(p, e, n))).last()
    }

    /// The marker nearest the point `at` (points), within the picking radius.
    fn nearest(&mut self, at: Vec2) -> Option<Item> {
        let view = self.view?;
        let items: Vec<Item> = self.doc.items().collect();
        if self.map.is_some() {
            // In plan the markers sit on their map pixels.
            return items
                .into_iter()
                .filter_map(|item| {
                    let (e, n) = self.doc.position(item)?;
                    let on = self.screen_of(e, n)?;
                    let d = on.distance(at);
                    (d <= PICK_RADIUS).then_some((item, d))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(item, _)| item);
        }
        items
            .into_iter()
            .filter_map(|item| {
                let p = self.anchor(item)? + Vec3::Y * 0.8;
                let on = geo::project(view.view_projection, view.size, p)?.0;
                let d = on.distance(at);
                (d <= PICK_RADIUS).then_some((item, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(item, _)| item)
    }

    /// Each frame, after the view is set: the ground under the pointer, a drag's move, the autosave.
    pub fn update(&mut self, now: Instant) {
        self.hover = None;
        if self.map.is_some() {
            // In plan the cursor's ground comes straight from the map, with the probed height.
            let cursor = self.pointer.filter(|_| !self.over_panel()).and_then(|at| {
                let map = self.map.as_ref()?;
                let s = f64::from(self.scale);
                Some(map.map(f64::from(at.x) * s, f64::from(at.y) * s))
            });
            if let Some([e, n]) = cursor {
                let (x, z) = self.frame.local(e, n);
                self.hover = Some(Vec3::new(x, self.ground_y(e, n), z));
            }
        } else if let (Some(view), Some(at), Some(probe)) = (self.view, self.pointer, &self.probe) {
            if !self.over_panel() {
                self.hover = geo::pick(probe, view.view_projection, geo::ndc(at, view.size));
            }
        }
        if let (Some((item, vertex, from, moving)), Some(at), Some(hit)) = (self.drag, self.pointer, self.hover) {
            if moving || at.distance(from) >= DRAG_START {
                if !moving {
                    self.doc.checkpoint();
                    self.drag = Some((item, vertex, from, true));
                }
                let (e, n) = self.frame.map_of(hit);
                match vertex {
                    Some(vi) => self.doc.move_vertex(item, vi, e, n),
                    None => self.doc.move_to(item, e, n),
                }
            }
        }
        if self.doc.revision != self.seen {
            self.seen = self.doc.revision;
            self.changed_at = Some(now);
        }
        if self.changed_at.is_some_and(|t| now.duration_since(t) >= AUTOSAVE) && self.drag.is_none() {
            self.save();
        }
    }

    /// Flies the camera to `item` and selects it.
    fn show(&mut self, item: Item) {
        self.selected = Some(item);
        if let (Some(p), Some(view)) = (self.anchor(item), self.view) {
            self.fly = Some(fly_to(p, view.forward));
        }
    }

    fn start_bake(&mut self) {
        if self.dirty() {
            self.save();
        }
        self.status = match self.bake.start(&self.doc.edits.bake) {
            Ok(()) => "baking".to_owned(),
            Err(e) => format!("bake: {e}"),
        };
    }

    /// Whether the window shows the top-down map rather than the 3D scene.
    pub fn map_mode(&self) -> bool {
        self.map.is_some()
    }

    /// Toggles the top-down map (M, and the panel's button).
    pub fn toggle_map(&mut self) {
        if self.map.take().is_some() {
            self.pan_hold = false;
            self.status = "map off".to_owned();
            return;
        }
        let centre = self
            .selected
            .and_then(|item| self.doc.position(item))
            .or_else(|| self.cursor_map())
            .or_else(|| {
                self.line.as_ref().map(|line| {
                    let (lo, hi) = line.range();
                    let [e, n, _, _] = line.pose((lo + hi) / 2.0);
                    (e, n)
                })
            })
            .map(|(e, n)| [e, n])
            .unwrap_or(self.frame.origin);
        let size = self.view.map_or([1280, 720], |v| [(v.size.x * self.scale) as u32, (v.size.y * self.scale) as u32]);
        self.map = Some(MapView { centre, span_m: 400.0, size: [size[0].max(16), size[1].max(16)] });
        self.status = "map: drag pans, wheel zooms, double-click flies the camera there".to_owned();
    }

    /// The map's backdrop (B cycles it through what the cache holds).
    pub fn backdrop(&self) -> Backdrop {
        self.backdrop
    }

    /// The project folder the map's imagery comes from, if any.
    pub fn map_data(&self) -> Option<&MapData> {
        self.map_data.as_ref()
    }

    /// The last map render's corner note (tiles used, blank share, missing OSM squares).
    pub fn map_note(&self) -> &str {
        &self.map_note
    }

    /// Cycles the map's backdrop (B) through what the cache holds.
    pub fn cycle_backdrop(&mut self) {
        self.backdrop = backdrop::next(self.backdrop, self.map_data.as_ref());
        let credit = self.backdrop.credit();
        self.status = if credit.is_empty() {
            format!("map backdrop: {} (B cycles)", self.backdrop.name())
        } else {
            format!("map backdrop: {}: {} (B cycles)", self.backdrop.name(), credit)
        };
    }

    /// The map's pixel size on screen (points), for the backdrop's texture.
    fn map_pixels(&self) -> Option<[u32; 2]> {
        let view = self.view?;
        Some([((view.size.x * self.scale) as u32).max(16), ((view.size.y * self.scale) as u32).max(16)])
    }

    /// Zooms the map about the pointer (points) by `factor` (under 1: closer).
    pub fn map_zoom(&mut self, factor: f32) {
        let (Some(map), Some(at)) = (self.map.as_mut(), self.pointer) else { return };
        let [x, y] = [f64::from(at.x) * f64::from(self.scale), f64::from(at.y) * f64::from(self.scale)];
        map.zoom_about(x, y, f64::from(factor));
    }

    /// Whether a pan drag holds the pointer (the right or middle button in map mode).
    pub fn map_pan_hold(&mut self, held: bool) {
        self.pan_hold = held && self.map.is_some();
    }

    /// A left press in map mode: the panel's, a double-click's flight, or the tool's.
    pub fn map_click(&mut self) {
        if self.over_panel() {
            return self.left_button(true);
        }
        let now = Instant::now();
        let double = self.last_press.is_some_and(|(at, p)| {
            now.duration_since(at).as_secs_f32() < 0.4 && self.pointer.is_some_and(|q| q.distance(p) < 6.0)
        });
        self.last_press = self.pointer.map(|p| (now, p));
        if double {
            self.map_double_click()
        } else {
            self.left_button(true)
        }
    }

    /// Flies the 3D camera to the pointer's ground, looking along the road, and leaves the map.
    fn map_double_click(&mut self) {
        let target = self.hover.or_else(|| {
            let (map, at) = (self.map.as_ref()?, self.pointer?);
            let [e, n] = map.map(f64::from(at.x) * f64::from(self.scale), f64::from(at.y) * f64::from(self.scale));
            let (x, z) = self.frame.local(e, n);
            Some(Vec3::new(x, self.ground_y(e, n), z))
        });
        if let Some(p) = target {
            let forward = self
                .line
                .as_ref()
                .map(|line| {
                    let (x, z) = (f64::from(p.x) + self.frame.origin[0], f64::from(p.z) + self.frame.origin[1]);
                    let h = line.pose(line.project(x, z).0)[3].to_radians() as f32;
                    Vec3::new(h.sin(), 0.0, h.cos())
                })
                .unwrap_or(Vec3::Z);
            self.fly = Some(fly_to(p, forward));
        }
        self.map = None;
        self.pan_hold = false;
    }

    /// Renders the map mode's image when the view, the layers or the edits changed: whether it drew new bytes.
    pub fn render_map_image(
        &mut self,
        renderer: &mut rbr_render::renderer::Renderer,
        format: wgpu::TextureFormat,
    ) -> bool {
        let (Some(map), Some(line), Some(size)) = (self.map.as_ref(), self.line.as_ref(), self.map_pixels()) else {
            return false;
        };
        let key = format!(
            "{:?}|{:?}|{}|{:?}|{}",
            map.centre,
            map.span_m,
            self.doc.revision,
            self.map_layers.iter().map(|layer| layer.name()).collect::<Vec<_>>(),
            self.backdrop.name()
        );
        if self.map_cache.as_ref().is_some_and(|(k, _, w, h)| *k == key && (*w, *h) == (size[0], size[1])) {
            return false;
        }
        let view = MapView { size, ..*map };
        let layers = self.map_layers.clone();
        let rendered = match map::render_map(
            renderer,
            format,
            line,
            &self.objects,
            &self.doc.edits,
            &view,
            &layers,
            0,
            self.backdrop,
            self.map_data.as_ref(),
        ) {
            Ok(rendered) => rendered,
            Err(e) => {
                self.status = format!("map: {e}");
                return false;
            }
        };
        self.map_note = rendered.note.clone();
        self.map = Some(view);
        self.map_cache = Some((key, rendered.rgba, size[0], size[1]));
        true
    }

    /// The map image's bytes for the panel to paint, if map mode has any.
    pub fn map_image(&self) -> Option<(&[u8], u32, u32)> {
        self.map_cache.as_ref().map(|(_, bytes, w, h)| (bytes.as_slice(), *w, *h))
    }

    /// The texture handle the map image paints through, made on first paint.
    pub fn map_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        let (bytes, w, h) = self.map_image()?;
        let key = self.map_cache.as_ref().map(|(k, _, _, _)| k.clone())?;
        if self.map_uploaded.as_ref() != Some(&key) {
            let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], bytes);
            match self.map_tex.as_mut() {
                Some(handle) => handle.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.map_tex = Some(ctx.load_texture("edit map", image, egui::TextureOptions::LINEAR));
                }
            }
            self.map_uploaded = Some(key);
        }
        self.map_tex.clone()
    }

    pub fn map_readout(&self) -> Option<MapCursor> {
        let (map, at) = (self.map.as_ref()?, self.pointer?);
        if self.over_panel() {
            return None;
        }
        let [e, n] = map.map(f64::from(at.x) * f64::from(self.scale), f64::from(at.y) * f64::from(self.scale));
        let sl = self.line.as_ref().map(|line| line.project(e, n));
        Some(MapCursor { e, n, road: sl, near: self.nearest_object(e, n) })
    }

    /// The nearest placed object to the map cursor (e, n): its label and metres.
    fn nearest_object(&self, e: f64, n: f64) -> Option<(String, f64)> {
        let mut items: Vec<([f64; 2], String)> = Vec::new();
        for t in &self.objects.plants {
            items.push(([t.e, t.n], format!("{} {}", t.source, t.kind)));
        }
        for b in &self.objects.buildings {
            let k = b.ring.len().max(1) as f64;
            let (ce, cn) = b.ring.iter().fold((0.0, 0.0), |(x, y), p| (x + p[0] / k, y + p[1] / k));
            items.push(([ce, cn], format!("building {}", Objects::building_name(b.id))));
        }
        for p in self.objects.props.iter().chain(&self.objects.models) {
            items.push(([p.e, p.n], format!("prop {}", p.kind)));
        }
        for p in &self.objects.poles {
            items.push(([p.e, p.n], if p.pylon { "pylon".to_owned() } else { "pole".to_owned() }));
        }
        for item in self.doc.items().collect::<Vec<_>>() {
            if let Some((ie, r#in)) = self.doc.position(item) {
                items.push(([ie, r#in], format!("edit {:?}", item.address().0)));
            }
        }
        map::nearest_within(items, e, n, f64::INFINITY)
    }
}

#[cfg(test)]
mod tests;
