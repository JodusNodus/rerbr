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
pub mod keys;
mod library;
pub mod map;
pub mod map_draw;
pub mod nav;
pub mod objects;
pub mod osm;
pub mod preview;
mod state;
pub mod theme;
pub mod tiles;
pub mod transform;
mod ui;

use crate::args::Args;
use backdrop::{Backdrop, MapData};
use geo::Frame;
use glam::{Mat4, Vec2, Vec3};
use keys::{KeyAction, Mods};
use map::{Layer, MapLine, MapView};
use nav::{AxisView, OrbitState};
use objects::Objects;
use rbr_formats::data::Data;
use rbr_render::camera::{FreeFly, Lens};
use rbr_render::stage_probe::StageProbe;
use rbr_stage_edits::{polygon_contains, Class, CoverKind, Edits, Ground, Kind, Prop, Remove, TreeAdd, TreeKind};
use state::{position_of, Doc, Item, TURN};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use transform::{apply_snap, constrain_offset, parse_typed, snap_increment, Constraint, TransformMode};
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
    Tree,
}

/// What the middle mouse button is doing: plain MMB orbits around the pivot, Shift+MMB pans,
/// Ctrl+MMB zooms (Blender's `view3d.rotate/move/zoom`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum NavDrag {
    Orbit(OrbitState),
    /// Panning, with the metres each pixel moves at the target.
    Pan(OrbitState, f32),
    Zoom(OrbitState),
}

/// A modal Blender-like transform on the selection (G/R/S): applied from `base` on every motion,
/// confirmed with LMB/Enter, cancelled with RMB/Esc (an undo back to the checkpoint).
#[derive(Clone, Debug)]
struct ActiveTransform {
    mode: TransformMode,
    constraint: Option<Constraint>,
    /// The typed number, if any (offset metres, yaw degrees or scale factor).
    text: String,
    /// The edits the transform applies from, so motions never drift and typing is absolute.
    base: Edits,
    /// The cursor's ground and the pointer where the transform started.
    start_ground: (f64, f64),
    start_px: Vec2,
    /// The last pointer and its ground, for mode switches and re-applies.
    last_ground: Option<(f64, f64)>,
    last_px: Vec2,
}

/// A drag: moving the whole selection (`vertex` none) from its snapshot, or one polygon corner.
#[derive(Clone, Debug)]
struct DragState {
    item: Item,
    vertex: Option<usize>,
    /// The selection's map positions when the drag started.
    starts: Vec<(Item, (f64, f64))>,
    /// The cursor's ground when the drag started.
    origin: (f64, f64),
    from: Vec2,
    moving: bool,
}

/// A box selection being drawn (B, or a drag on empty ground): the pointer where it started and now.
#[derive(Clone, Copy, Debug)]
struct BoxSelect {
    start: Vec2,
    current: Vec2,
    /// Whether Shift extends the selection rather than replacing it.
    add: bool,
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
    /// The horizontal field of view, radians (for framing distances).
    fov: f32,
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
    /// The props-library thumbnails on the GPU by model id (`None` where the cache file is missing).
    thumbs: HashMap<String, Option<egui::TextureHandle>>,
    /// Whether a map pan drag holds the pointer, and the last press for a double-click.
    pan_hold: bool,
    last_press: Option<(Instant, Vec2)>,
    /// The selection, the last one the active item (Blender's active object).
    selected: Vec<Item>,
    /// Hidden items (H hides, Alt+H unhides): skipped by picking, the overlay and transforms.
    hidden: Vec<Item>,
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
    /// The kind, species and size of the next tree the Tree tool plants.
    tree_kind: TreeKind,
    tree_species: String,
    tree_height: Option<f64>,
    tree_crown: Option<f64>,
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
    preview: preview::Preview,
    /// The panel is folded away (Tab).
    folded: bool,
    /// The toolbar (T) and the sidebar (N) show; the outliner shows top right.
    show_toolbar: bool,
    show_sidebar: bool,
    show_outliner: bool,
    /// A delete with its confirm menu up (X/Delete): Enter or the button deletes, Esc cancels.
    delete_pending: bool,
    /// The modal G/R/S transform on the selection, if any.
    transform: Option<ActiveTransform>,
    /// A box selection being drawn, and whether B armed the next drag for one.
    box_select: Option<BoxSelect>,
    box_armed: bool,
    /// Blender's fly/walk navigation (Shift+Backquote): WASD and right-drag look work only then.
    fly_mode: bool,
    /// The Numpad 5 perspective/orthographic switch (a long lens standing in for true ortho).
    ortho: bool,
    /// The middle-mouse orbit, pan or zoom drag in progress.
    nav_drag: Option<NavDrag>,
    /// The modifier keys the window last reported (for Ctrl snapping and Shift toggles).
    held_mods: Mods,
    view: Option<View>,
    /// The pointer in points; whether the panel holds it; the panel's extent.
    pointer: Option<Vec2>,
    panel: egui::Rect,
    /// Every panel's rectangle this frame (their bounding box is the whole screen: no union).
    panel_rects: Vec<egui::Rect>,
    /// The ground under the pointer.
    hover: Option<Vec3>,
    /// An item held by the pointer, the vertex of a polygon it holds (whole without), and where the press began.
    drag: Option<DragState>,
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
        editor.library.load_trees(args.tree_set.as_deref());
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
            thumbs: HashMap::new(),
            pan_hold: false,
            last_press: None,
            selected: Vec::new(),
            hidden: Vec::new(),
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
            tree_kind: TreeKind::default(),
            tree_species: String::new(),
            tree_height: None,
            tree_crown: None,
            draft: None,
            field_active: false,
            ground: HashMap::new(),
            status: String::new(),
            saved: 0,
            seen: 0,
            changed_at: None,
            bake: bake::Bake::default(),
            library: library::Library::load(None),
            preview: preview::Preview::default(),
            folded: false,
            show_toolbar: true,
            show_sidebar: true,
            show_outliner: true,
            delete_pending: false,
            transform: None,
            box_select: None,
            box_armed: false,
            fly_mode: false,
            ortho: false,
            nav_drag: None,
            held_mods: Mods::none(),
            view: None,
            pointer: None,
            panel: egui::Rect::NOTHING,
            panel_rects: Vec::new(),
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
        self.view = Some(View { view_projection, eye: lens.eye, forward: lens.forward, size, fov: lens.fov });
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
        self.pointer.is_some_and(|p| {
            let at = egui::pos2(p.x, p.y);
            self.panel.contains(at) || self.panel_rects.iter().any(|r| r.contains(at))
        })
    }

    /// The pointer moved to the pixel `pixel`.
    pub fn pointer_moved(&mut self, pixel: Vec2) {
        let at = pixel / self.scale;
        // The middle-mouse navigation drag, if one holds the pointer.
        if let (Some(drag), Some(prev)) = (self.nav_drag, self.pointer) {
            if !self.over_panel() {
                self.nav_motion(drag, at.x - prev.x, at.y - prev.y);
            }
            self.pointer = Some(at);
            self.events.push(egui::Event::PointerMoved(egui::pos2(at.x, at.y)));
            return;
        }
        // A box selection follows the pointer.
        if let Some(box_select) = self.box_select.as_mut() {
            box_select.current = at;
            self.pointer = Some(at);
            self.events.push(egui::Event::PointerMoved(egui::pos2(at.x, at.y)));
            return;
        }
        let panning = self.pan_hold && self.map.is_some() && !self.over_panel();
        if panning {
            if let (Some(map), Some(prev)) = (self.map.as_mut(), self.pointer) {
                let s = f64::from(self.scale);
                map.pan_by(f64::from(at.x - prev.x) * s, f64::from(at.y - prev.y) * s);
            }
        }
        self.pointer = Some(at);
        self.events.push(egui::Event::PointerMoved(egui::pos2(at.x, at.y)));
        // A modal transform follows the pointer.
        if self.transform.is_some() {
            self.apply_transform_pointer(at);
        }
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
        } else if self.pointer.is_some_and(|_| !self.over_panel()) {
            // The wheel dollies towards the cursor's ground (up: closer).
            self.zoom_3d((-lines.y * 0.2).exp());
        }
    }

    /// The left button went down or up: the panel's, or the tool's on the stage.
    pub fn left_button(&mut self, pressed: bool) {
        let Some(at) = self.pointer else { return };
        // A modal transform confirms on LMB (like Blender's LMB/Enter confirm).
        if pressed && self.transform.is_some() {
            self.confirm_transform();
            return;
        }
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
            // Releasing over the stage finishes a box selection; otherwise it ends a drag.
            if self.box_select.is_some() && !over {
                self.finish_box();
            }
            self.drag = None;
            return;
        }
        if over {
            return;
        }
        // While the delete menu is up the world waits: Enter or the button deletes, Esc cancels.
        if self.delete_pending {
            return;
        }
        // B armed a box, and so does a drag on empty ground with the Select tool.
        if self.box_armed && self.tool == Tool::Select {
            self.box_armed = false;
            self.box_select = Some(BoxSelect { start: at, current: at, add: self.held_mods.shift });
            return;
        }
        match self.tool {
            Tool::Select => {
                if let Some((item, vertex)) = self.nearest_vertex(at) {
                    // A corner of a patch or a cover: the drag moves it.
                    self.select_one(item, self.held_mods.shift);
                    let starts = self.selection_starts();
                    let origin = self.cursor_map().or_else(|| self.doc.position(item)).unwrap_or((0.0, 0.0));
                    self.drag = Some(DragState { item, vertex: Some(vertex), starts, origin, from: at, moving: false });
                } else if let Some(item) =
                    self.nearest(at).or_else(|| self.cursor_map().and_then(|(e, n)| self.polygon_at(e, n)))
                {
                    // Shift toggles into the selection, else this item alone (Blender's toggle/extend).
                    self.select_one(item, self.held_mods.shift);
                    let starts = self.selection_starts();
                    let origin = self.cursor_map().or_else(|| self.doc.position(item)).unwrap_or((0.0, 0.0));
                    self.drag = Some(DragState { item, vertex: None, starts, origin, from: at, moving: false });
                } else {
                    // A drag on empty ground draws a box selection.
                    self.box_select = Some(BoxSelect { start: at, current: at, add: self.held_mods.shift });
                }
            }
            Tool::Prop => self.place_prop(),
            Tool::Disc => self.place_disc(),
            Tool::Patch | Tool::Cover | Tool::Trim => self.draw_click(at),
            Tool::Tree => self.place_tree(),
        }
    }

    /// The right button went down or up in the 3D view: cancels what is modal (a transform, the
    /// delete menu, a box, fly mode), like Blender's RMB cancel. The map's pan hold lives in
    /// [`Editor::map_pan_hold`]; right-drag look only works in fly mode (set by the window).
    pub fn right_button(&mut self, pressed: bool) {
        if !pressed || self.over_panel() {
            return;
        }
        if self.transform.is_some() {
            self.cancel_transform();
        } else if self.delete_pending {
            self.delete_pending = false;
        } else if self.box_select.take().is_some() {
            self.box_armed = false;
        } else if self.draft.is_some() {
            // RMB finishes a drawn line or polygon (M2 draws with click/RMB-finish).
            self.finish_draft();
        } else if self.fly_mode {
            self.fly_mode = false;
        }
    }

    /// Selects `item`: Shift toggles it in and out of the selection, else it alone.
    fn select_one(&mut self, item: Item, toggle: bool) {
        if toggle {
            if let Some(at) = self.selected.iter().position(|&i| i == item) {
                self.selected.remove(at);
            } else {
                self.selected.push(item);
            }
        } else if self.selected != [item] {
            self.selected = vec![item];
        }
    }

    /// The selection's map positions now (a drag or a transform moves them from here).
    fn selection_starts(&self) -> Vec<(Item, (f64, f64))> {
        self.selected.iter().filter_map(|&item| self.doc.position(item).map(|p| (item, p))).collect()
    }

    /// The active item: the last one selected (Blender's active object).
    pub fn active(&self) -> Option<Item> {
        self.selected.last().copied()
    }

    /// Whether `item` shows (not hidden).
    fn visible(&self, item: Item) -> bool {
        !self.hidden.contains(&item)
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
        self.selected = vec![self.doc.add_prop(prop)];
    }

    /// Plants the pending tree where the cursor's ground is (map and 3D alike): the kind, species and size the
    /// Tree tool holds (empty species and `None` sizes mean the kind's defaults).
    fn place_tree(&mut self) {
        let Some(hit) = self.hover else { return };
        let (e, n) = self.frame.map_of(hit);
        let species = (!self.tree_species.trim().is_empty()).then(|| self.tree_species.trim().to_owned());
        self.selected = vec![self.doc.add_tree_add(TreeAdd {
            e,
            n,
            kind: self.tree_kind,
            species,
            height: self.tree_height,
            crown: self.tree_crown,
        })];
    }

    fn place_disc(&mut self) {
        let Some(hit) = self.hover else { return };
        let (e, n) = self.frame.map_of(hit);
        let what = self.disc_classes.clone();
        self.selected = vec![self.doc.add_remove(Remove { e, n, r: self.disc_radius, what })];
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
        self.selected = vec![match draft.tool {
            Tool::Patch => self.doc.add_patch(draft.points, self.patch_ground),
            Tool::Cover => self.doc.add_cover(draft.points, self.cover_kind, self.cover_density, self.cover_height),
            Tool::Trim => self.doc.add_trim(draft.points, self.trim_max, self.trim_min, self.trim_trimmed),
            _ => return,
        }];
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

    /// A key went down with `mods` held; whether the editor took it: Blender's keymap (see [`keys`])
    /// plus the old editor's Q/E turn, Ctrl+D copy, Ctrl+S save, M map, Tab fold and Enter/Esc for
    /// drafts and confirms.
    pub fn key(&mut self, code: KeyCode, mods: Mods) -> bool {
        self.held_mods = mods;
        // A modal transform owns its keys first.
        if self.transform.is_some() {
            return self.transform_key(code, mods);
        }
        // The delete menu's confirm and cancel.
        if self.delete_pending {
            match code {
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    self.delete_selected();
                    return true;
                }
                KeyCode::Escape => {
                    self.delete_pending = false;
                    return true;
                }
                _ => return false,
            }
        }
        match keys::dispatch(code, mods) {
            Some(KeyAction::Grab) => return self.start_transform(TransformMode::Grab),
            Some(KeyAction::Rotate) => return self.start_transform(TransformMode::Rotate),
            Some(KeyAction::Scale) => return self.start_transform(TransformMode::Scale),
            // Plain X deletes (Blender's object delete); with a transform up it locks the axis.
            Some(KeyAction::ConstrainX) => {
                self.ask_delete();
                return true;
            }
            Some(KeyAction::ConstrainY | KeyAction::ConstrainZ) => return false,
            Some(KeyAction::Box) => {
                self.box_armed = true;
                self.status = "box select: drag a box (Shift extends)".to_owned();
                return true;
            }
            Some(KeyAction::SelectAll) => {
                self.select_all();
                return true;
            }
            Some(KeyAction::SelectNone) => {
                self.selected.clear();
                return true;
            }
            Some(KeyAction::SelectInvert) => {
                self.select_invert();
                return true;
            }
            Some(KeyAction::Delete) => {
                self.ask_delete();
                return true;
            }
            Some(KeyAction::DuplicateGrab) => return self.duplicate_grab(),
            Some(KeyAction::Hide) => {
                self.hide_selected();
                return true;
            }
            Some(KeyAction::Unhide) => {
                self.unhide_all();
                return true;
            }
            Some(KeyAction::Undo) => {
                self.undo();
                return true;
            }
            Some(KeyAction::Redo) => {
                self.redo();
                return true;
            }
            Some(KeyAction::Toolbar) => {
                self.show_toolbar = !self.show_toolbar;
                return true;
            }
            Some(KeyAction::Sidebar) => {
                self.show_sidebar = !self.show_sidebar;
                self.folded = !self.show_sidebar;
                return true;
            }
            Some(KeyAction::Fly) => {
                self.fly_mode = !self.fly_mode;
                self.status = if self.fly_mode {
                    "fly: WASD move, Space/C up/down, Shift fast, right-drag look, Esc leaves"
                } else {
                    "walk off"
                }
                .to_owned();
                return true;
            }
            Some(KeyAction::ViewFront) => {
                self.axis_view_3d(AxisView::Front);
                return true;
            }
            Some(KeyAction::ViewBack) => {
                self.axis_view_3d(AxisView::Back);
                return true;
            }
            Some(KeyAction::ViewRight) => {
                self.axis_view_3d(AxisView::Right);
                return true;
            }
            Some(KeyAction::ViewLeft) => {
                self.axis_view_3d(AxisView::Left);
                return true;
            }
            // Numpad 7 is the top orthographic view: the map mode, keeping its backdrops and layers.
            Some(KeyAction::ViewTop) => {
                self.toggle_map();
                return true;
            }
            Some(KeyAction::ViewBottom) => {
                self.axis_view_3d(AxisView::Bottom);
                return true;
            }
            Some(KeyAction::ToggleOrtho) => {
                self.ortho = !self.ortho;
                self.status = if self.ortho {
                    "orthographic (a long lens stands in for true ortho; top ortho is numpad 7)".to_owned()
                } else {
                    "perspective".to_owned()
                };
                return true;
            }
            Some(KeyAction::FrameSelected) => {
                self.frame_selected();
                return true;
            }
            Some(KeyAction::FrameAll) => {
                self.frame_all();
                return true;
            }
            None => {}
        }
        let plain = mods == Mods::none();
        let ctrl = mods.ctrl && !mods.shift && !mods.alt;
        match (code, plain, ctrl) {
            (KeyCode::KeyS, _, true) => self.save(),
            (KeyCode::KeyD, _, true) => self.duplicate(),
            (KeyCode::KeyM, true, _) => self.toggle_map(),
            // B armed the box above; Shift+B still cycles the map's backdrop.
            (KeyCode::KeyB, _, _) if mods.shift && !mods.ctrl && !mods.alt => self.cycle_backdrop(),
            (KeyCode::Tab, true, _) => {
                self.folded = !self.folded;
                self.show_sidebar = !self.folded;
            }
            (KeyCode::Enter | KeyCode::NumpadEnter, _, _) => {
                if self.draft.is_some() {
                    self.finish_draft();
                } else {
                    return false;
                }
            }
            (KeyCode::Escape, _, _) => {
                if self.box_select.take().is_some() {
                    self.box_armed = false;
                } else if self.draft.is_some() {
                    self.cancel_draft();
                } else if self.map.take().is_some() {
                    self.pan_hold = false;
                    self.status = "map off".to_owned();
                } else if self.fly_mode {
                    self.fly_mode = false;
                } else {
                    return false;
                }
            }
            (KeyCode::KeyQ | KeyCode::KeyE, true, _) => {
                let degrees = if code == KeyCode::KeyQ { -TURN } else { TURN };
                match self.tool {
                    Tool::Select => {
                        if !self.selected.is_empty() {
                            self.doc.checkpoint();
                            for &item in &self.selected.clone() {
                                self.doc.turn(item, degrees);
                            }
                        }
                    }
                    Tool::Prop => self.yaw_offset = (self.yaw_offset + degrees).rem_euclid(360.0),
                    _ => {}
                }
            }
            _ => return false,
        }
        true
    }

    /// Selects every visible item.
    fn select_all(&mut self) {
        self.selected = self.doc.items().filter(|&item| self.visible(item)).collect();
    }

    /// Selects every visible item not selected now.
    fn select_invert(&mut self) {
        let inverted: Vec<Item> =
            self.doc.items().filter(|&item| self.visible(item) && !self.selected.contains(&item)).collect();
        self.selected = inverted;
    }

    /// Hides the selection (H): skipped by picking, the overlay and transforms until Alt+H.
    fn hide_selected(&mut self) {
        for &item in &self.selected {
            if !self.hidden.contains(&item) {
                self.hidden.push(item);
            }
        }
        self.selected.clear();
        self.status = format!("{} hidden (Alt+H unhides)", self.hidden.len());
    }

    /// Unhides everything (Alt+H).
    fn unhide_all(&mut self) {
        self.hidden.clear();
        self.status = "unhidden".to_owned();
    }

    /// Opens the delete confirm (X/Delete): Enter or the menu's button deletes, Esc cancels.
    fn ask_delete(&mut self) {
        if self.selected.is_empty() {
            self.status = "nothing selected".to_owned();
            return;
        }
        self.delete_pending = true;
    }

    /// Deletes the selection in one undo step, through the confirm menu (indices shift, so the
    /// selection clears: undo brings the items back unselected).
    fn delete_selected(&mut self) {
        self.delete_pending = false;
        if self.selected.is_empty() {
            return;
        }
        self.doc.delete_many(&self.selected.clone());
        self.selected.clear();
        self.keep_hidden();
    }

    /// Copies the selection 2 m to the camera's right and selects the copies.
    fn duplicate(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        let offset = if self.map.is_some() {
            // In plan there is no camera: copy 2 m east.
            (2.0, 0.0)
        } else if let Some(view) = self.view {
            let right = Vec2::new(view.forward.z, -view.forward.x).try_normalize().unwrap_or(Vec2::X);
            (f64::from(right.x) * DUPLICATE, f64::from(right.y) * DUPLICATE)
        } else {
            return;
        };
        let copies = self.doc.duplicate_many(&self.selected.clone(), offset);
        if !copies.is_empty() {
            self.selected = copies;
        }
    }

    /// Duplicates the selection and grabs the copies (Shift+D): the copy and the grab are one undo step.
    fn duplicate_grab(&mut self) -> bool {
        if self.selected.is_empty() {
            self.status = "nothing selected".to_owned();
            return true;
        }
        let offset = if self.map.is_some() {
            (2.0, 0.0)
        } else if let Some(view) = self.view {
            let right = Vec2::new(view.forward.z, -view.forward.x).try_normalize().unwrap_or(Vec2::X);
            (f64::from(right.x) * DUPLICATE, f64::from(right.y) * DUPLICATE)
        } else {
            return true;
        };
        // One undo step for the copy and the grab: checkpoint, copy, then the modal without another.
        self.doc.checkpoint();
        let copies = self.doc.duplicate_unchecked(&self.selected.clone(), offset);
        if copies.is_empty() {
            self.doc.undo();
            return true;
        }
        self.selected = copies;
        self.begin_transform(TransformMode::Grab)
    }

    fn undo(&mut self) {
        self.doc.undo();
        self.drag = None;
        self.transform = None;
        self.keep_selection();
        self.keep_hidden();
    }

    fn redo(&mut self) {
        self.doc.redo();
        self.drag = None;
        self.transform = None;
        self.keep_selection();
        self.keep_hidden();
    }

    fn keep_selection(&mut self) {
        self.selected.retain(|&item| self.doc.has(item));
    }

    fn keep_hidden(&mut self) {
        self.hidden.retain(|&item| self.doc.has(item));
    }

    /// Starts a modal transform on the selection (G/R/S); with nothing visible selected it only says so.
    fn start_transform(&mut self, mode: TransformMode) -> bool {
        let hidden = self.hidden.clone();
        self.selected.retain(|item| !hidden.contains(item));
        if self.selected.is_empty() {
            self.status = "nothing selected".to_owned();
            return true;
        }
        self.doc.checkpoint();
        self.begin_transform(mode)
    }

    /// The modal transform past the checkpoint (the duplicate grab checkpoints before copying).
    fn begin_transform(&mut self, mode: TransformMode) -> bool {
        // A modal transform owns the pointer: no drag or box runs under it.
        self.drag = None;
        self.box_select = None;
        self.box_armed = false;
        let start_ground = self.cursor_map().unwrap_or_else(|| {
            let mut points: Vec<(f64, f64)> = self.selected.iter().filter_map(|&i| self.doc.position(i)).collect();
            if points.is_empty() {
                return (self.frame.origin[0], self.frame.origin[1]);
            }
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mid = points[points.len() / 2];
            (mid.0, mid.1)
        });
        let start_px = self.pointer.unwrap_or(Vec2::ZERO);
        self.transform = Some(ActiveTransform {
            mode,
            constraint: None,
            text: String::new(),
            base: self.doc.edits.clone(),
            start_ground,
            start_px,
            last_ground: None,
            last_px: start_px,
        });
        self.status = match mode {
            TransformMode::Grab => {
                "grab: move the pointer, X/Y/Z locks, type a number, LMB/Enter confirms, Esc cancels"
            }
            TransformMode::Rotate => {
                "rotate: move sideways or type degrees, X/Y/Z ignored (yaw only), LMB/Enter confirms"
            }
            TransformMode::Scale => "scale: move sideways or type a factor, sizes and heights only, LMB/Enter confirms",
        }
        .to_owned();
        true
    }

    /// A key during a modal transform: typing, axis locks, mode switches, confirm and cancel.
    fn transform_key(&mut self, code: KeyCode, mods: Mods) -> bool {
        // Typing first: the numpad digits double as views outside a transform.
        if let Some(c) = Self::typed_char(code) {
            if !mods.ctrl && !mods.alt {
                if let Some(transform) = self.transform.as_mut() {
                    if transform.text.len() < 12 {
                        transform.text.push(c);
                    }
                }
                self.apply_transform();
                return true;
            }
        }
        match code {
            KeyCode::Backspace if !mods.ctrl && !mods.alt => {
                if let Some(transform) = self.transform.as_mut() {
                    transform.text.pop();
                }
                self.apply_transform();
                return true;
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                self.confirm_transform();
                return true;
            }
            KeyCode::Escape => {
                self.cancel_transform();
                return true;
            }
            _ => {}
        }
        match keys::dispatch(code, mods) {
            Some(KeyAction::ConstrainX) => {
                self.toggle_constraint(Constraint::X);
                return true;
            }
            Some(KeyAction::ConstrainY) => {
                self.toggle_constraint(Constraint::Y);
                return true;
            }
            Some(KeyAction::ConstrainZ) => {
                self.toggle_constraint(Constraint::Z);
                return true;
            }
            Some(KeyAction::Grab) => {
                self.switch_transform(TransformMode::Grab);
                return true;
            }
            Some(KeyAction::Rotate) => {
                self.switch_transform(TransformMode::Rotate);
                return true;
            }
            Some(KeyAction::Scale) => {
                self.switch_transform(TransformMode::Scale);
                return true;
            }
            _ => {}
        }
        false
    }

    /// The character `code` types into a transform's number, if it is one.
    fn typed_char(code: KeyCode) -> Option<char> {
        match code {
            KeyCode::Digit0 | KeyCode::Numpad0 => Some('0'),
            KeyCode::Digit1 | KeyCode::Numpad1 => Some('1'),
            KeyCode::Digit2 | KeyCode::Numpad2 => Some('2'),
            KeyCode::Digit3 | KeyCode::Numpad3 => Some('3'),
            KeyCode::Digit4 | KeyCode::Numpad4 => Some('4'),
            KeyCode::Digit5 | KeyCode::Numpad5 => Some('5'),
            KeyCode::Digit6 | KeyCode::Numpad6 => Some('6'),
            KeyCode::Digit7 | KeyCode::Numpad7 => Some('7'),
            KeyCode::Digit8 | KeyCode::Numpad8 => Some('8'),
            KeyCode::Digit9 | KeyCode::Numpad9 => Some('9'),
            KeyCode::Period | KeyCode::NumpadDecimal => Some('.'),
            KeyCode::Minus | KeyCode::NumpadSubtract => Some('-'),
            _ => None,
        }
    }

    /// Toggles an axis lock, re-applying from the pointer.
    fn toggle_constraint(&mut self, constraint: Constraint) {
        let locked = self.transform.as_ref().is_some_and(|t| t.constraint == Some(constraint));
        if let Some(transform) = self.transform.as_mut() {
            transform.constraint = (!locked).then_some(constraint);
        }
        self.apply_transform();
    }

    /// Switches the modal transform's mode, keeping the snapshot so nothing drifts.
    fn switch_transform(&mut self, mode: TransformMode) {
        let (start_ground, start_px) = match self.transform.as_ref() {
            Some(t) => (t.last_ground.unwrap_or(t.start_ground), t.last_px),
            None => return,
        };
        if let Some(transform) = self.transform.as_mut() {
            transform.mode = mode;
            transform.constraint = None;
            transform.text.clear();
            transform.start_ground = start_ground;
            transform.start_px = start_px;
        }
        self.status = match mode {
            TransformMode::Grab => "grab",
            TransformMode::Rotate => "rotate",
            TransformMode::Scale => "scale",
        }
        .to_owned();
        self.apply_transform();
    }

    /// Confirms the modal transform (LMB/Enter).
    fn confirm_transform(&mut self) {
        self.transform = None;
        self.status = "done".to_owned();
    }

    /// Cancels the modal transform (RMB/Esc): one undo back to the checkpoint.
    fn cancel_transform(&mut self) {
        self.transform = None;
        self.doc.undo();
        self.keep_selection();
        self.status = "cancelled".to_owned();
    }

    /// The ground under the pointer now, in map metres (the modal transform reads this, not the
    /// last frame's hover).
    fn ground_of_pointer(&mut self, at: Vec2) -> Option<(f64, f64)> {
        if let Some(map) = &self.map {
            let s = f64::from(self.scale);
            let [e, n] = map.map(f64::from(at.x) * s, f64::from(at.y) * s);
            return Some((e, n));
        }
        let (view, probe) = (self.view?, self.probe.as_ref()?);
        geo::pick(probe, view.view_projection, geo::ndc(at, view.size)).map(|hit| self.frame.map_of(hit))
    }

    /// Applies the modal transform from the pointer's ground (grab) or pixels (rotate, scale).
    fn apply_transform_pointer(&mut self, at: Vec2) {
        let ground = self.ground_of_pointer(at);
        if let Some(transform) = self.transform.as_mut() {
            transform.last_px = at;
            transform.last_ground = ground;
        }
        self.apply_transform();
    }

    /// Re-applies the modal transform from its snapshot (a motion, a typed digit or a lock).
    fn apply_transform(&mut self) {
        let Some(transform) = self.transform.clone() else { return };
        let snap = self.held_mods.ctrl;
        match transform.mode {
            TransformMode::Grab => {
                let typed = parse_typed(&transform.text);
                if transform.constraint == Some(Constraint::Z) {
                    // Z moves heights, not the ground: typed sets them, the pointer's height follows.
                    let dz = typed.unwrap_or((transform.start_px.y - transform.last_px.y) as f64 * 0.05);
                    let dz = if snap { apply_snap(dz, snap_increment(TransformMode::Grab)) } else { dz };
                    self.apply_grab(0.0, 0.0, dz, &transform.base);
                    return;
                }
                let (mut de, mut dn) = match (transform.last_ground, typed) {
                    (_, Some(v)) => match transform.constraint {
                        Some(Constraint::X) => (v, 0.0),
                        Some(Constraint::Y) => (0.0, v),
                        Some(Constraint::Z) => (0.0, 0.0),
                        None => {
                            let last = transform.last_ground.unwrap_or(transform.start_ground);
                            let (dx, dy) = (last.0 - transform.start_ground.0, last.1 - transform.start_ground.1);
                            // Typed with no drag yet: straight east.
                            if dx.hypot(dy) < 1e-9 {
                                (v, 0.0)
                            } else {
                                let len = dx.hypot(dy).max(f64::EPSILON);
                                (dx / len * v, dy / len * v)
                            }
                        }
                    },
                    (Some(g), None) => constrain_offset(
                        (g.0 - transform.start_ground.0, g.1 - transform.start_ground.1),
                        transform.constraint,
                    ),
                    (None, None) => (0.0, 0.0),
                };
                if snap {
                    let step = snap_increment(TransformMode::Grab);
                    (de, dn) = (apply_snap(de, step), apply_snap(dn, step));
                }
                self.apply_grab(de, dn, 0.0, &transform.base);
            }
            TransformMode::Rotate => {
                let mut off =
                    parse_typed(&transform.text).unwrap_or(f64::from(transform.last_px.x - transform.start_px.x) * 0.5);
                if snap {
                    off = apply_snap(off, snap_increment(TransformMode::Rotate));
                }
                self.apply_rotate(off, &transform.base);
            }
            TransformMode::Scale => {
                let mut factor = parse_typed(&transform.text)
                    .unwrap_or(1.0 + f64::from(transform.last_px.x - transform.start_px.x) * 0.005);
                factor = factor.clamp(0.01, 100.0);
                if snap {
                    factor = apply_snap(factor, snap_increment(TransformMode::Scale)).max(0.1);
                }
                self.apply_scale(factor, &transform.base);
            }
        }
    }

    /// Moves the selection by `(de, dn)` from `base`, shifting heights by `dz` where the kinds have them.
    fn apply_grab(&mut self, de: f64, dn: f64, dz: f64, base: &Edits) {
        for &item in &self.selected.clone() {
            if let Some((se, sn)) = position_of(base, item) {
                self.doc.move_to(item, se + de, sn + dn);
            }
        }
        if dz != 0.0 {
            self.shift_heights(base, dz);
        }
    }

    /// Turns the selection's yaw by `off` degrees from `base` (props and buildings have one).
    fn apply_rotate(&mut self, off: f64, base: &Edits) {
        for &item in &self.selected.clone() {
            let yaw = match item {
                Item::Prop(i) => base.props.get(i).map(|p| p.yaw),
                Item::BuildingAdd(i) => base.building_adds.get(i).map(|b| b.yaw),
                Item::Building(i) => base.building_edits.get(i).map(|b| b.yaw.unwrap_or(0.0)),
                _ => None,
            };
            let Some(yaw) = yaw else { continue };
            let turned = (yaw + off).rem_euclid(360.0);
            match item {
                Item::Prop(i) => {
                    if let Some(p) = self.doc.edits.props.get_mut(i) {
                        p.yaw = turned;
                    }
                }
                Item::BuildingAdd(i) => {
                    if let Some(b) = self.doc.edits.building_adds.get_mut(i) {
                        b.yaw = turned;
                    }
                }
                Item::Building(i) => {
                    if let Some(b) = self.doc.edits.building_edits.get_mut(i) {
                        b.yaw = Some(turned);
                    }
                }
                _ => {}
            }
        }
        self.doc.revision += 1;
    }

    /// Scales the selection's sizes and heights by `factor` from `base` (S scales where the kind has them).
    fn apply_scale(&mut self, factor: f64, base: &Edits) {
        let round = |v: f64| (v * 100.0).round() / 100.0;
        for &item in &self.selected.clone() {
            match item {
                Item::BuildingAdd(i) => {
                    if let (Some(b), Some(s)) = (base.building_adds.get(i), self.doc.edits.building_adds.get_mut(i)) {
                        let size = b.size.unwrap_or([10.0, 8.0]);
                        s.size = Some([round(size[0] * factor).max(0.5), round(size[1] * factor).max(0.5)]);
                        Self::scale_style(&mut s.style, &b.style, factor, round);
                    }
                }
                Item::Building(i) => {
                    if let (Some(b), Some(s)) = (base.building_edits.get(i), self.doc.edits.building_edits.get_mut(i)) {
                        if let Some(size) = b.size {
                            s.size = Some([round(size[0] * factor).max(0.5), round(size[1] * factor).max(0.5)]);
                        }
                        Self::scale_style(&mut s.style, &b.style, factor, round);
                    }
                }
                Item::TreeAdd(i) => {
                    if let (Some(t), Some(s)) = (base.tree_adds.get(i), self.doc.edits.tree_adds.get_mut(i)) {
                        let (h, c) = (t.height.unwrap_or(t.size().0), t.crown.unwrap_or(t.size().1));
                        s.height = Some(round(h * factor).max(0.2));
                        s.crown = Some(round(c * factor).max(0.1));
                    }
                }
                Item::Tree(i) => {
                    if let (Some(t), Some(s)) = (base.tree_edits.get(i), self.doc.edits.tree_edits.get_mut(i)) {
                        if t.height.is_some() {
                            s.height = t.height.map(|h| round(h * factor).max(0.2));
                        }
                        if t.crown.is_some() {
                            s.crown = t.crown.map(|c| round(c * factor).max(0.1));
                        }
                    }
                }
                Item::Hedge(i) => {
                    if let (Some(h), Some(s)) = (base.hedges.get(i), self.doc.edits.hedges.get_mut(i)) {
                        s.height = round(h.height * factor).max(0.2);
                        s.width = round(h.width * factor).max(0.2);
                    }
                }
                Item::Fence(i) => {
                    if let (Some(f), Some(s)) = (base.fences.get(i), self.doc.edits.fences.get_mut(i)) {
                        s.height = round(f.height * factor).max(0.2);
                    }
                }
                Item::Wall(i) => {
                    if let (Some(w), Some(s)) = (base.walls.get(i), self.doc.edits.walls.get_mut(i)) {
                        s.height = round(w.height * factor).max(0.2);
                        s.thickness = round(w.thickness * factor).max(0.05);
                    }
                }
                Item::Cover(i) => {
                    if let (Some(c), Some(s)) = (base.covers.get(i), self.doc.edits.covers.get_mut(i)) {
                        if let Some([lo, hi]) = c.height {
                            s.height = Some([round(lo * factor).max(0.1), round(hi * factor).max(0.1)]);
                        }
                    }
                }
                Item::Trim(i) => {
                    if let (Some(t), Some(s)) = (base.trims.get(i), self.doc.edits.trims.get_mut(i)) {
                        s.max_height = round(t.max_height * factor).max(0.1);
                        s.min_height = t.min_height.map(|m| round(m * factor).max(0.0));
                    }
                }
                Item::Prop(i) => {
                    if let (Some(Kind::Model { scale, .. }), Some(Kind::Model { scale: out, .. })) =
                        (base.props.get(i).map(|p| &p.kind), self.doc.edits.props.get_mut(i).map(|p| &mut p.kind))
                    {
                        *out = round(scale * factor).clamp(0.1, 10.0);
                    }
                }
                Item::Remove(_) | Item::Patch(_) => {}
            }
        }
        self.doc.revision += 1;
    }

    /// Scales a building style's heights (`eave` in metres, `storeys` in 2.8 m floors).
    fn scale_style(
        out: &mut rbr_stage_edits::Style,
        base: &rbr_stage_edits::Style,
        factor: f64,
        round: impl Fn(f64) -> f64,
    ) {
        if base.eave.is_some() {
            out.eave = base.eave.map(|e| round(e * factor).max(1.0));
        } else if base.storeys.is_some() {
            out.storeys = base.storeys.map(|s| round(s * factor).max(0.5));
        }
        if base.pitch.is_some() {
            out.pitch = base.pitch;
        }
    }

    /// Shifts the selection's heights by `dz` metres from `base` (the grab's Z lock).
    fn shift_heights(&mut self, base: &Edits, dz: f64) {
        let round = |v: f64| (v * 100.0).round() / 100.0;
        for &item in &self.selected.clone() {
            match item {
                Item::BuildingAdd(i) => {
                    if let (Some(b), Some(s)) = (base.building_adds.get(i), self.doc.edits.building_adds.get_mut(i)) {
                        if let Some(eave) = b.style.eave {
                            s.style.eave = Some(round(eave + dz).max(1.0));
                        }
                    }
                }
                Item::Building(i) => {
                    if let (Some(b), Some(s)) = (base.building_edits.get(i), self.doc.edits.building_edits.get_mut(i)) {
                        if let Some(eave) = b.style.eave {
                            s.style.eave = Some(round(eave + dz).max(1.0));
                        }
                    }
                }
                Item::TreeAdd(i) => {
                    if let (Some(t), Some(s)) = (base.tree_adds.get(i), self.doc.edits.tree_adds.get_mut(i)) {
                        s.height = Some(round(t.height.unwrap_or(t.size().0) + dz).max(0.2));
                    }
                }
                Item::Tree(i) => {
                    if let (Some(t), Some(s)) = (base.tree_edits.get(i), self.doc.edits.tree_edits.get_mut(i)) {
                        if let Some(h) = t.height {
                            s.height = Some(round(h + dz).max(0.2));
                        }
                    }
                }
                Item::Hedge(i) => {
                    if let (Some(h), Some(s)) = (base.hedges.get(i), self.doc.edits.hedges.get_mut(i)) {
                        s.height = round(h.height + dz).max(0.2);
                    }
                }
                Item::Fence(i) => {
                    if let (Some(f), Some(s)) = (base.fences.get(i), self.doc.edits.fences.get_mut(i)) {
                        s.height = round(f.height + dz).max(0.2);
                    }
                }
                Item::Wall(i) => {
                    if let (Some(w), Some(s)) = (base.walls.get(i), self.doc.edits.walls.get_mut(i)) {
                        s.height = round(w.height + dz).max(0.2);
                    }
                }
                Item::Cover(i) => {
                    if let (Some(c), Some(s)) = (base.covers.get(i), self.doc.edits.covers.get_mut(i)) {
                        if let Some([lo, hi]) = c.height {
                            s.height = Some([round(lo + dz).max(0.1), round(hi + dz).max(0.1)]);
                        }
                    }
                }
                Item::Trim(i) => {
                    if let (Some(t), Some(s)) = (base.trims.get(i), self.doc.edits.trims.get_mut(i)) {
                        s.max_height = round(t.max_height + dz).max(0.1);
                        s.min_height = t.min_height.map(|m| round(m + dz).max(0.0));
                    }
                }
                Item::Prop(_) | Item::Remove(_) | Item::Patch(_) => {}
            }
        }
        self.doc.revision += 1;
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
                self.selected = vec![item];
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
                self.selected = vec![item];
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
                self.selected = vec![item];
                Ok(self.item_json(item))
            }
            "tool" => {
                self.tool = match op["tool"].as_str().unwrap_or("") {
                    "select" => Tool::Select,
                    "prop" => Tool::Prop,
                    "disc" => Tool::Disc,
                    "patch" => Tool::Patch,
                    "cover" => Tool::Cover,
                    "trim" => Tool::Trim,
                    "tree" => Tool::Tree,
                    other => return Err(format!("edit tool: unknown tool {other:?}")),
                };
                // With a model id the Prop tool opens the browser on it (scripted placement flows).
                if let Some(id) = op["model"].as_str() {
                    if self.tool != Tool::Prop {
                        return Err("edit tool: model goes with the prop tool".to_owned());
                    }
                    self.library.chosen = Some(id.to_owned());
                    self.kind = Kind::Model { id: id.to_owned(), scale: self.library.scale };
                }
                return Ok(serde_json::json!({"tool": op["tool"]}));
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
            other => Err(format!("unknown edit op {other:?} (add, move, set, remove, tool, undo, redo, save)")),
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

    /// The ground height (viewer y) under (e, n) right now, without the cache (the footing probes five points).
    fn ground_at(&self, e: f64, n: f64) -> Option<f32> {
        let probe = self.probe.as_ref()?;
        let hint = self.view.map_or(0.0, |v| v.eye.y);
        let (x, z) = self.frame.local(e, n);
        geo::ground(probe, x, z, hint)
    }

    /// Where a model of `size` at (e, n) stands (viewer y): the shared seating rule, or the single probe
    /// where the ground is missing under a corner.
    fn footing_y(&mut self, size: [f64; 3], e: f64, n: f64, yaw: f64, scale: f64) -> f32 {
        let ground = |e: f64, n: f64| self.ground_at(e, n).map(f64::from);
        rbr_stage_edits::seating::footing(size, e, n, yaw, scale, &ground)
            .map_or_else(|| self.ground_y(e, n), |z| z as f32)
    }

    /// The viewer-world point of an item's marker: models and new trees sit on their footing (what the bake
    /// gives them), everything else on the single probe.
    fn anchor(&mut self, item: Item) -> Option<Vec3> {
        let (e, n) = self.doc.position(item)?;
        let (x, z) = self.frame.local(e, n);
        let y = match item {
            Item::Prop(i) => match self.doc.edits.props.get(i) {
                Some(p) => match &p.kind {
                    Kind::Model { id, scale } => {
                        let (size, _) = self.library.size_of(id, *scale);
                        self.footing_y(size, e, n, p.yaw, *scale)
                    }
                    _ => self.ground_y(e, n),
                },
                None => self.ground_y(e, n),
            },
            Item::TreeAdd(i) => match self.doc.edits.tree_adds.get(i) {
                Some(t) => {
                    let (h, c) = t.size();
                    self.footing_y([2.0 * c, 2.0 * c, h], e, n, 0.0, 1.0)
                }
                None => self.ground_y(e, n),
            },
            _ => self.ground_y(e, n),
        };
        Some(Vec3::new(x, y, z))
    }

    /// Drops the thumbnail cache: texture handles belong to one egui context (the headless UI shots paint
    /// on a fresh one per shot).
    pub fn clear_thumbs(&mut self) {
        self.thumbs.clear();
    }

    /// The props-library thumbnail of model `id` on the GPU, loading and caching it (missing files cache as none).
    pub fn thumb_texture(&mut self, ctx: &egui::Context, id: &str) -> Option<egui::TextureHandle> {
        if let Some(hit) = self.thumbs.get(id) {
            return hit.clone();
        }
        let handle = self.library.path.as_deref().and_then(|index| {
            let file = std::fs::File::open(library::thumb_path(index, id)).ok()?;
            let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().ok()?;
            let info = reader.info();
            if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
                return None;
            }
            let (w, h) = (info.width as usize, info.height as usize);
            let mut bytes = vec![0u8; w * h * 4];
            reader.next_frame(&mut bytes).ok()?;
            Some(ctx.load_texture(
                format!("thumb {id}"),
                egui::ColorImage::from_rgba_unmultiplied([w, h], &bytes),
                egui::TextureOptions::LINEAR,
            ))
        });
        self.thumbs.insert(id.to_owned(), handle.clone());
        handle
    }

    /// Places a browser drag payload where the cursor's ground is: `model:<id>` chooses the model and places
    /// it, `tree:<kind>:<species>` plants it. False with no ground under the cursor or over a panel.
    pub fn drop_payload(&mut self, payload: &str) -> bool {
        if self.hover.is_none() || self.over_panel() {
            return false;
        }
        if let Some(id) = payload.strip_prefix("model:") {
            self.library.chosen = Some(id.to_owned());
            self.tool = Tool::Prop;
            self.kind = Kind::Model { id: id.to_owned(), scale: self.library.scale };
            self.place_prop();
            return true;
        }
        if let Some(rest) = payload.strip_prefix("tree:") {
            let mut parts = rest.splitn(2, ':');
            self.tree_kind = match parts.next().unwrap_or("") {
                "Conifer" => TreeKind::Conifer,
                "Shrub" => TreeKind::Shrub,
                _ => TreeKind::Broadleaf,
            };
            self.tree_species = parts.next().unwrap_or("").to_owned();
            self.tool = Tool::Tree;
            self.place_tree();
            return true;
        }
        false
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
        for item in self.doc.items().filter(|&item| self.visible(item)).collect::<Vec<_>>() {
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

    /// The topmost visible patch or cover holding the map position (e, n), if any.
    fn polygon_at(&self, e: f64, n: f64) -> Option<Item> {
        self.doc
            .items()
            .filter(|&item| self.visible(item))
            .filter(|&item| self.doc.polygon(item).is_some_and(|p| polygon_contains(p, e, n)))
            .last()
    }

    /// The nearest visible marker to the point `at` (points), within the picking radius.
    fn nearest(&mut self, at: Vec2) -> Option<Item> {
        let view = self.view?;
        let items: Vec<Item> = self.doc.items().filter(|&item| self.visible(item)).collect();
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
        if let (Some(drag), Some(at), Some(hit)) = (self.drag.as_mut(), self.pointer, self.hover) {
            if drag.moving || at.distance(drag.from) >= DRAG_START {
                if !drag.moving {
                    self.doc.checkpoint();
                    drag.moving = true;
                }
                let (e, n) = self.frame.map_of(hit);
                match drag.vertex {
                    Some(vi) => self.doc.move_vertex(drag.item, vi, e, n),
                    None if drag.starts.len() == 1 => {
                        // One item follows the cursor exactly.
                        self.doc.move_to(drag.starts[0].0, e, n);
                    }
                    None => {
                        // The whole selection follows, keeping its offsets from the drag's start.
                        let (de, dn) = (e - drag.origin.0, n - drag.origin.1);
                        for &(item, (se, sn)) in &drag.starts.clone() {
                            self.doc.move_to(item, se + de, sn + dn);
                        }
                    }
                }
            }
        }
        if self.doc.revision != self.seen {
            self.seen = self.doc.revision;
            self.changed_at = Some(now);
        }
        // A drag or a modal transform never autosaves mid-gesture.
        if self.changed_at.is_some_and(|t| now.duration_since(t) >= AUTOSAVE)
            && self.drag.is_none()
            && self.transform.is_none()
        {
            self.save();
        }
    }

    /// Whether fly/walk navigation is on (Shift+Backquote): WASD and right-drag look work only then.
    pub fn fly_mode(&self) -> bool {
        self.fly_mode
    }

    /// Whether the Numpad 5 orthographic switch is on (a long lens stands in for true ortho).
    pub fn ortho(&self) -> bool {
        self.ortho
    }

    /// Records the modifier keys the window last reported (for Ctrl snapping and Shift toggles).
    pub fn set_mods(&mut self, mods: Mods) {
        self.held_mods = mods;
    }

    /// The orbit's pivot: the selection's middle, else the point under the cursor, else ahead.
    fn pivot_point(&mut self) -> Vec3 {
        let mut points: Vec<Vec3> = Vec::new();
        for item in self.selected.clone() {
            if let Some(p) = self.anchor(item) {
                points.push(p);
            }
        }
        if !points.is_empty() {
            return points.iter().sum::<Vec3>() / points.len() as f32;
        }
        if let Some(hit) = self.hover {
            return hit;
        }
        if let Some(view) = self.view {
            return view.eye + view.forward * 30.0;
        }
        Vec3::ZERO
    }

    /// The orbit around the pivot from the current camera, if there is one.
    fn orbit_state(&mut self) -> Option<OrbitState> {
        let target = self.pivot_point();
        let view = self.view?;
        Some(OrbitState::from_view(view.eye, view.forward, target))
    }

    /// Starts a middle-mouse orbit around the pivot.
    pub fn start_orbit(&mut self) {
        if let Some(orbit) = self.orbit_state() {
            self.nav_drag = Some(NavDrag::Orbit(orbit));
        }
    }

    /// Starts a Shift+middle-mouse pan.
    pub fn start_pan(&mut self) {
        if let (Some(orbit), Some(view)) = (self.orbit_state(), self.view) {
            let mpp = orbit.dist * 2.0 * (view.fov * 0.5).tan() / view.size.x.max(1.0);
            self.nav_drag = Some(NavDrag::Pan(orbit, mpp));
        }
    }

    /// Starts a Ctrl+middle-mouse zoom.
    pub fn start_zoom(&mut self) {
        if let Some(orbit) = self.orbit_state() {
            self.nav_drag = Some(NavDrag::Zoom(orbit));
        }
    }

    /// Ends the middle-mouse drag.
    pub fn nav_end(&mut self) {
        self.nav_drag = None;
    }

    /// Whether a middle-mouse navigation drag holds the pointer.
    pub fn navigating(&self) -> bool {
        self.nav_drag.is_some()
    }

    /// Moves an ongoing navigation drag by mouse pixels (the window's device event).
    pub fn nav_delta(&mut self, dx: f32, dy: f32) {
        if let Some(drag) = self.nav_drag {
            self.nav_motion(drag, dx, dy);
        }
    }

    /// Moves the navigation drag by mouse pixels, handing the window the new camera.
    fn nav_motion(&mut self, drag: NavDrag, dx: f32, dy: f32) {
        let next = match drag {
            NavDrag::Orbit(mut orbit) => {
                orbit.orbit(dx, dy);
                NavDrag::Orbit(orbit)
            }
            NavDrag::Pan(mut orbit, mpp) => {
                if let Some(view) = self.view {
                    orbit.pan(view.forward.x.atan2(view.forward.z), dx, dy, mpp);
                }
                NavDrag::Pan(orbit, mpp)
            }
            NavDrag::Zoom(mut orbit) => {
                orbit.zoom((dy * 0.005).exp());
                NavDrag::Zoom(orbit)
            }
        };
        let orbit = match next {
            NavDrag::Orbit(orbit) => orbit,
            NavDrag::Pan(orbit, _) => orbit,
            NavDrag::Zoom(orbit) => orbit,
        };
        self.fly = Some(orbit.camera());
        self.nav_drag = Some(next);
    }

    /// Dollies the camera towards (`factor` under 1) the cursor's ground: the wheel zoom.
    pub fn zoom_3d(&mut self, factor: f32) {
        let Some(view) = self.view else { return };
        let towards = self.hover.unwrap_or(view.eye + view.forward * 20.0);
        self.fly = Some(FreeFly::looking_along(nav::zoom_towards(view.eye, towards, factor), view.forward));
    }

    /// Turns the camera to an axis view of the pivot (numpad 1/3, Ctrl for the opposite).
    pub fn axis_view_3d(&mut self, axis: AxisView) {
        if self.map.take().is_some() {
            self.pan_hold = false;
        }
        let Some(mut orbit) = self.orbit_state() else {
            self.status = "no camera yet".to_owned();
            return;
        };
        orbit.axis_view(axis);
        self.fly = Some(orbit.camera());
        self.status = match axis {
            AxisView::Front => "front (numpad 1)",
            AxisView::Back => "back (Ctrl+numpad 1)",
            AxisView::Right => "right (numpad 3)",
            AxisView::Left => "left (Ctrl+numpad 3)",
            AxisView::Bottom => "bottom (Ctrl+numpad 7)",
        }
        .to_owned();
    }

    /// Frames the selection (numpad `.`): in the map its centre and span, in 3D the camera's distance.
    pub fn frame_selected(&mut self) {
        if self.selected.is_empty() {
            self.status = "nothing selected".to_owned();
            return;
        }
        self.frame_items(&self.selected.clone());
    }

    /// Frames everything (Home): the edits' extent (or the map's stage when there is nothing).
    pub fn frame_all(&mut self) {
        let all: Vec<Item> = self.doc.items().filter(|&item| self.visible(item)).collect();
        if all.is_empty() {
            self.status = "nothing to frame".to_owned();
            return;
        }
        self.frame_items(&all);
    }

    /// Frames `items`: their middle and extent.
    fn frame_items(&mut self, items: &[Item]) {
        if self.map.is_some() {
            let points: Vec<(f64, f64)> = items.iter().filter_map(|&i| self.doc.position(i)).collect();
            if points.is_empty() {
                return;
            }
            let (mut lo_e, mut hi_e) = (points[0].0, points[0].0);
            let (mut lo_n, mut hi_n) = (points[0].1, points[0].1);
            for &(e, n) in &points {
                lo_e = lo_e.min(e);
                hi_e = hi_e.max(e);
                lo_n = lo_n.min(n);
                hi_n = hi_n.max(n);
            }
            if let Some(map) = self.map.as_mut() {
                map.centre = [(lo_e + hi_e) / 2.0, (lo_n + hi_n) / 2.0];
                map.span_m = ((hi_e - lo_e).max(hi_n - lo_n) * 1.4).clamp(10.0, 20_000.0);
            }
            return;
        }
        let mut points: Vec<Vec3> = Vec::new();
        for &item in items {
            if let Some(p) = self.anchor(item) {
                points.push(p);
            }
        }
        if points.is_empty() {
            return;
        }
        let centre = points.iter().sum::<Vec3>() / points.len() as f32;
        let radius = points.iter().map(|p| p.distance(centre)).fold(2.0, f32::max);
        let fov = self.view.map_or(1.0, |v| v.fov);
        let forward = self.view.map_or(Vec3::Z, |v| v.forward);
        self.fly = Some(FreeFly::looking_along(centre - forward * nav::frame_distance(radius, fov), forward));
    }

    /// Finishes the box selection: the items with a point on screen inside the box.
    fn finish_box(&mut self) {
        let Some(drawn) = self.box_select.take() else { return };
        let (lo_x, hi_x) = (drawn.start.x.min(drawn.current.x), drawn.start.x.max(drawn.current.x));
        let (lo_y, hi_y) = (drawn.start.y.min(drawn.current.y), drawn.start.y.max(drawn.current.y));
        if (hi_x - lo_x).max(hi_y - lo_y) < DRAG_START {
            // A click, not a box: Shift still toggles nothing alone, so only clear without Shift.
            if !drawn.add {
                self.selected.clear();
            }
            return;
        }
        let mut found: Vec<Item> = Vec::new();
        for item in self.doc.items().collect::<Vec<_>>() {
            if !self.visible(item) {
                continue;
            }
            let mut points: Vec<(f64, f64)> = Vec::new();
            if let Some(p) = self.doc.position(item) {
                points.push(p);
            }
            if let Some(polygon) = self.doc.polygon(item) {
                points.extend(polygon.iter().map(|p| (p[0], p[1])));
            }
            let inside = points.iter().any(|&(e, n)| {
                self.screen_of(e, n).is_some_and(|on| on.x >= lo_x && on.x <= hi_x && on.y >= lo_y && on.y <= hi_y)
            });
            if inside {
                found.push(item);
            }
        }
        if drawn.add {
            for item in found {
                if !self.selected.contains(&item) {
                    self.selected.push(item);
                }
            }
        } else {
            self.selected = found;
        }
        self.status = format!("{} selected", self.selected.len());
    }

    /// Flies the camera to `item` and selects it.
    fn show(&mut self, item: Item) {
        self.selected = vec![item];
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
            .active()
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
        self.status = "map: drag pans, wheel zooms, double-click flies the camera there (numpad 7, like M)".to_owned();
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
            format!("map backdrop: {} (Shift+B cycles)", self.backdrop.name())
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
        self.box_select = None;
        self.box_armed = false;
        self.drag = None;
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
