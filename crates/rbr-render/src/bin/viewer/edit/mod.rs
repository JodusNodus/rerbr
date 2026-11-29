//! The edit mode (`viewer STAGE --edit FILE`): a free camera over a track-maker stage, with props, removal discs and
//! ground polygons (patches, covers) placed on the ground under the cursor into an edits file (`rbr_stage_edits`),
//! which `rbr-track-maker build --edits` applies. Presentation only: it reads the stage's collision mesh and writes the
//! edits file, never the stage or the physics state.
//!
//! [`geo`] is the pure geometry (frames, rays, pixels), [`state`] the edits with their undo, [`bake`] the Bake button's
//! background run, [`ui`] the side panel and the overlay. This module holds the editor: the tools' state, the pointer
//! and key handling the window forwards, the ground heights, and the autosave. The window's side of it is
//! `window/edit.rs`.

mod bake;
pub mod geo;
mod library;
mod state;
mod ui;

use crate::args::Args;
use geo::Frame;
use glam::{Mat4, Vec2, Vec3};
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

pub struct Editor {
    doc: Doc,
    path: PathBuf,
    stage: String,
    frame: Frame,
    probe: Option<Arc<StageProbe>>,
    tool: Tool,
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
        let mut editor = Editor::new(file.clone(), name, Frame { origin }, edits, probe);
        editor.library = library::Library::load(args.props_index.as_deref());
        editor.status = format!("{} edits loaded from {}", editor.doc.items().count(), file.display());
        Ok(Some(editor))
    }

    pub fn new(path: PathBuf, stage: String, frame: Frame, edits: Edits, probe: Option<Arc<StageProbe>>) -> Editor {
        Editor {
            doc: Doc::new(edits),
            path,
            stage,
            frame,
            probe,
            tool: Tool::Select,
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
        let prop = new_prop(&kind, hit, view.eye, &self.frame, self.yaw_offset);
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
        let (Some(item), Some(view)) = (self.selected, self.view) else { return };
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
                let (x, z) = self.frame.local(p[0], p[1]);
                let y = self.ground_y(p[0], p[1]);
                if let Some((on, _)) = geo::project(view.view_projection, view.size, Vec3::new(x, y + 0.3, z)) {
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
        if let (Some(view), Some(at), Some(probe)) = (self.view, self.pointer, &self.probe) {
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
}

#[cfg(test)]
mod tests;
