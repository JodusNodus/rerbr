//! The edit mode's Blender-like interface and its overlay over the 3D view, painted with egui:
//! a header bar with View/Select/Add menus, a toolbar on the left (T), a sidebar on the right (N)
//! with an Item tab of every field of the selection, an outliner of all edits by kind, and a status
//! bar with the mode's key hints and the cursor's e, n, s and lateral readout.

use super::geo::{self, along};
use super::library::corners;
use super::map::Layer;
use super::nav::AxisView;
use super::state::{classes, name, Item};
use super::theme;
use super::{bake, Editor, Tool};
use egui::{Align2, Color32, FontId, Painter, Pos2, Shape, Stroke};
use glam::Vec3;
use rbr_stage_edits::{
    Class, CoverKind, FenceType, Ground, Kind, Plate, Roof, Shape as SignShape, Symbol, TreeClass, TreeKind, WallType,
    Walls, Wrap,
};

/// The sidebar's width, points.
const PANEL: f32 = 260.0;
/// The toolbar's width, points.
/// The toolbar's width: the widest tool label fits on one line.
const TOOLBAR: f32 = 84.0;
/// Edits farther than this are not drawn, metres.
pub(super) const FAR: f32 = 400.0;
/// Edits nearer than this get their name, metres.
const LABELLED: f32 = 60.0;
/// Points on a removal disc's ring.
const RING: usize = 32;
/// Blender's selected and active oranges (the 3D view's `object_selected` and `object_active`).
const SELECTED: Color32 = theme::SELECT_ORANGE;
const ACTIVE: Color32 = theme::ACTIVE_ORANGE;
const DRAFT: Color32 = Color32::from_rgb(255, 255, 255);
const REMOVE: Color32 = Color32::from_rgb(230, 40, 40);
const TRIM: Color32 = Color32::from_rgb(190, 220, 90);
const FRONT: Color32 = Color32::from_rgb(60, 200, 255);
const MISSING: Color32 = Color32::from_rgb(150, 150, 150);
/// The controls, one line for the sidebar.
const HELP: &str = "LMB select, Shift+LMB toggle, B/drag box, A all, Alt+A none, Ctrl+I invert. MMB orbit, Shift+MMB pan, wheel zoom to cursor, Ctrl+MMB zoom. Numpad 1/3/7 views (Ctrl opposite), 5 persp/ortho, . frames, Home all. G/R/S transform, X/Y/Z lock, type a value, Ctrl snaps, LMB/Enter confirms, Esc cancels. X/Delete deletes, Shift+D duplicates, H hides. Q/E turn 15°, Ctrl+Z/Y undo/redo, Ctrl+S save, Tab folds. M map, Shift+B backdrop, Shift+` fly.";

fn plate_colour(plate: Plate) -> Color32 {
    match plate {
        Plate::White => Color32::from_rgb(245, 245, 245),
        Plate::Blue => Color32::from_rgb(40, 90, 200),
        Plate::Yellow => Color32::from_rgb(250, 205, 30),
    }
}

fn wrap_colour(wrap: Wrap) -> Color32 {
    match wrap {
        Wrap::White => Color32::from_rgb(235, 235, 235),
        Wrap::Green => Color32::from_rgb(60, 140, 70),
        Wrap::Black => Color32::from_rgb(35, 35, 35),
        Wrap::Straw => Color32::from_rgb(214, 180, 90),
    }
}

/// The kinds the Place prop tool offers, with the parameters each starts with.
pub(super) fn kinds() -> Vec<Kind> {
    vec![
        Kind::Sign { shape: Default::default(), plate: Default::default(), symbol: Default::default() },
        Kind::Chevron { right: true },
        Kind::Logs { len: 4 },
        Kind::Bales { count: 1, pyramid: false, wrap: Default::default() },
        Kind::Marker,
        Kind::Lamp,
        Kind::Bench,
        Kind::Bollard,
        Kind::PostBox,
        Kind::WasteBasket,
        Kind::Model { id: String::new(), scale: 1.0 },
    ]
}

/// A combo box for `value` over `all`; whether the choice changed.
fn pick<T: Copy + PartialEq + std::fmt::Debug>(ui: &mut egui::Ui, label: &str, value: &mut T, all: &[T]) -> bool {
    let mut changed = false;
    egui::ComboBox::from_label(label).selected_text(format!("{value:?}")).show_ui(ui, |ui| {
        all.iter().for_each(|&v| changed |= ui.selectable_value(value, v, format!("{v:?}")).changed());
    });
    changed
}

/// The height range a new custom height starts from: the kind's own seeding range (`cover::seed`).
fn default_height(kind: CoverKind) -> [f64; 2] {
    match kind {
        CoverKind::Bracken => [0.5, 0.95],
        CoverKind::Bramble => [0.7, 1.3],
        CoverKind::Scrub => [1.0, 2.0],
    }
}

/// The outline tint of a cover kind: dead bracken brown, bare bramble mauve, leaf-off scrub olive.
fn cover_colour(kind: CoverKind) -> Color32 {
    match kind {
        CoverKind::Bracken => Color32::from_rgb(200, 140, 60),
        CoverKind::Bramble => Color32::from_rgb(170, 130, 170),
        CoverKind::Scrub => Color32::from_rgb(120, 170, 70),
    }
}

/// One edit's line in the list.
fn describe(editor: &Editor, item: Item) -> String {
    let edits = &editor.doc.edits;
    match item {
        Item::Prop(i) => {
            let p = &edits.props[i];
            let what = match &p.kind {
                Kind::Model { id, .. } => id.as_str(),
                kind => name(kind),
            };
            format!("{what} {:.1}, {:.1}  {:.0}°", p.e, p.n, p.yaw)
        }
        Item::Remove(i) => {
            let r = &edits.remove[i];
            format!("remove {} r{:.1}  {:.1}, {:.1}", classes(&r.what), r.r, r.e, r.n)
        }
        Item::Building(i) => {
            let b = &edits.building_edits[i];
            format!("building {}  {:.1}, {:.1}", if b.remove { "removal" } else { "edit" }, b.e, b.n)
        }
        Item::BuildingAdd(i) => {
            let b = &edits.building_adds[i];
            format!("new building {:.1}, {:.1}  {:.0}°", b.e, b.n, b.yaw)
        }
        Item::Tree(i) => {
            let t = &edits.tree_edits[i];
            format!("tree {}  {:.1}, {:.1}", if t.remove { "removal" } else { "edit" }, t.e, t.n)
        }
        Item::TreeAdd(i) => {
            let t = &edits.tree_adds[i];
            format!("new {:?} {:.1}, {:.1}", t.kind, t.e, t.n).to_lowercase()
        }
        Item::Hedge(i) => {
            let h = &edits.hedges[i];
            format!("hedge {} {} points", if h.kind.is_empty() { "-" } else { h.kind.as_str() }, h.line.len())
        }
        Item::Patch(i) => {
            let p = &edits.patches[i];
            format!("patch {:?} {} points", p.ground, p.polygon.len()).to_lowercase()
        }
        Item::Cover(i) => {
            let c = &edits.covers[i];
            let mut text = format!("cover {:?} d{:.2} {} points", c.kind, c.density, c.polygon.len()).to_lowercase();
            if let Some([lo, hi]) = c.height {
                text += &format!(" h{lo:.1}-{hi:.1}");
            }
            text
        }
        Item::Trim(i) => {
            let t = &edits.trims[i];
            let mut text = format!("trim max{:.1}", t.max_height);
            if let Some(lo) = t.min_height {
                text += &format!(" min{lo:.1}");
            }
            if t.trimmed {
                text += " trimmed";
            }
            text + &format!(" {} points", t.polygon.len())
        }
        Item::Fence(i) => {
            let f = &edits.fences[i];
            format!("fence {:?} {:.1} m {} points", f.kind, f.height, f.line.len()).to_lowercase()
        }
        Item::Wall(i) => {
            let w = &edits.walls[i];
            format!("wall {:?} {:.1} m {} points", w.kind, w.height, w.line.len()).to_lowercase()
        }
    }
}

impl Editor {
    /// Paints the panel and the overlay for the frame (the window's and the screenshot's `--edit`).
    pub fn paint(&mut self, ctx: &egui::Context) {
        self.scale = ctx.pixels_per_point();
        // The map mode's render under everything (the panel and the overlay go over it).
        if self.map_mode() {
            if let Some(handle) = self.map_texture(ctx) {
                let painter =
                    ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("edit map")));
                let rect = ctx.content_rect();
                painter.image(
                    handle.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
        }
        theme::apply(ctx);
        // The panels sit on the context in the middle layer, over the overlay's background layer.
        // (An area of its own would hide itself for its first sizing pass, and a screenshot draws
        // one pass only.)
        // What the pointer hits: each panel's own rectangle (their bounding box is the whole
        // screen, so a union would swallow every click).
        self.panel = egui::Rect::NOTHING;
        self.panel_rects.clear();
        if !self.folded {
            let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::unique("edit panel layer"));
            let root = egui::UiBuilder::new().layer_id(layer).max_rect(ctx.content_rect());
            let mut ui = egui::Ui::new(ctx.clone(), egui::Id::unique("edit root"), root);
            let header = egui::Panel::top(egui::IdSalt::new("edit header"))
                .frame(egui::Frame::new().fill(theme::HEADER))
                .show(&mut ui, |ui| self.header(ui));
            self.panel_rects.push(header.response.rect);
            self.panel = header.response.rect;
            let status = egui::Panel::bottom(egui::IdSalt::new("edit status"))
                .frame(egui::Frame::new().fill(theme::STATUS))
                .show(&mut ui, |ui| self.status_bar(ui));
            self.panel_rects.push(status.response.rect);
            if self.show_toolbar {
                let toolbar = egui::Panel::left(egui::IdSalt::new("edit toolbar"))
                    .exact_size(TOOLBAR)
                    .resizable(false)
                    .show(&mut ui, |ui| self.toolbar(ui));
                self.panel_rects.push(toolbar.response.rect);
                self.panel = toolbar.response.rect;
            }
            if self.show_sidebar {
                let sidebar = egui::Panel::right(egui::IdSalt::new("edit sidebar"))
                    .exact_size(PANEL)
                    .resizable(false)
                    .show(&mut ui, |ui| self.sidebar(ui));
                self.panel_rects.push(sidebar.response.rect);
                self.panel = sidebar.response.rect;
            }
            if self.show_outliner {
                let outliner = egui::Window::new("Outliner")
                    .anchor(Align2::RIGHT_TOP, egui::vec2(-8.0, 30.0))
                    .default_width(250.0)
                    .show(ctx, |ui| self.outliner(ui));
                if let Some(outliner) = outliner {
                    self.panel_rects.push(outliner.response.rect);
                }
            }
            if self.delete_pending {
                let modal = egui::Window::new("Delete?").collapsible(false).show(ctx, |ui| {
                    ui.label(format!("Delete {} selected?", self.selected.len()));
                    ui.horizontal(|ui| {
                        if ui.button("Delete").clicked() {
                            self.delete_selected();
                        }
                        if ui.button("Cancel").clicked() {
                            self.delete_pending = false;
                        }
                    });
                });
                if let Some(modal) = modal {
                    self.panel_rects.push(modal.response.rect);
                }
            }
        }
        // A browser drag released over the viewport places its model or tree where the cursor's ground is.
        if ctx.input(|i| i.pointer.any_released())
            && !self.over_panel()
            && egui::DragAndDrop::has_payload_of_type::<String>(ctx)
        {
            if let Some(payload) = egui::DragAndDrop::take_payload::<String>(ctx) {
                self.drop_payload(&payload);
            }
        }
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("edit overlay")));
        self.overlay(&painter);
    }

    /// The header bar: View, Select and Add menus, the tool and the panel toggles.
    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.menu_button("View", |ui| {
                if ui.button("Front (numpad 1)").clicked() {
                    self.axis_view_3d(AxisView::Front);
                }
                if ui.button("Back (Ctrl+numpad 1)").clicked() {
                    self.axis_view_3d(AxisView::Back);
                }
                if ui.button("Right (numpad 3)").clicked() {
                    self.axis_view_3d(AxisView::Right);
                }
                if ui.button("Left (Ctrl+numpad 3)").clicked() {
                    self.axis_view_3d(AxisView::Left);
                }
                if ui.button("Top ortho map (numpad 7)").clicked() {
                    self.toggle_map();
                }
                if ui.button("Bottom (Ctrl+numpad 7)").clicked() {
                    self.axis_view_3d(AxisView::Bottom);
                }
                ui.separator();
                if ui.button("Frame selected (numpad .)").clicked() {
                    self.frame_selected();
                }
                if ui.button("Frame all (Home)").clicked() {
                    self.frame_all();
                }
                ui.separator();
                if ui.button(if self.ortho { "Perspective (numpad 5)" } else { "Orthographic (numpad 5)" }).clicked() {
                    self.ortho = !self.ortho;
                }
                if ui.button(if self.fly_mode { "Leave fly (Shift+`)" } else { "Fly (Shift+`)" }).clicked() {
                    self.fly_mode = !self.fly_mode;
                }
                if ui.button("Map (M)").clicked() {
                    self.toggle_map();
                }
            });
            ui.menu_button("Select", |ui| {
                if ui.button("All (A)").clicked() {
                    self.select_all();
                }
                if ui.button("None (Alt+A)").clicked() {
                    self.selected.clear();
                }
                if ui.button("Invert (Ctrl+I)").clicked() {
                    self.select_invert();
                }
                if ui.button("Box (B)").clicked() {
                    self.box_armed = true;
                }
            });
            ui.menu_button("Add", |ui| {
                if ui.button("Prop (tool)").clicked() {
                    self.set_tool(Tool::Prop);
                }
                if ui.button("Removal disc (tool)").clicked() {
                    self.set_tool(Tool::Disc);
                }
                if ui.button("Patch (tool)").clicked() {
                    self.set_tool(Tool::Patch);
                }
                if ui.button("Cover (tool)").clicked() {
                    self.set_tool(Tool::Cover);
                }
                if ui.button("Trim (tool)").clicked() {
                    self.set_tool(Tool::Trim);
                }
                if ui.button("Tree (tool)").clicked() {
                    self.set_tool(Tool::Tree);
                }
                ui.separator();
                // Drawn line and polygon kinds arrive later; the Add menu already lists them.
                for (label, hint) in [
                    ("Hedge", "a line kind"),
                    ("Wall", "a line kind"),
                    ("Fence", "a line kind"),
                    ("Building", "a drawn kind"),
                ] {
                    ui.add_enabled(false, egui::Button::new(format!("{label} ({hint})")));
                }
            });
            ui.separator();
            ui.label(format!(
                "{}  {} selected",
                match self.tool {
                    Tool::Select => "Select",
                    Tool::Prop => "Place prop",
                    Tool::Disc => "Remove disc",
                    Tool::Patch => "Patch",
                    Tool::Cover => "Cover",
                    Tool::Trim => "Trim",
                    Tool::Tree => "Plant tree",
                },
                self.selected.len()
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.show_outliner, "Outliner");
                ui.checkbox(&mut self.show_sidebar, "Sidebar (N)");
                ui.checkbox(&mut self.show_toolbar, "Toolbar (T)");
            });
        });
    }

    /// The toolbar on the left (T toggles): one button per tool.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui| {
            for (tool, label, hint) in [
                (Tool::Select, "Sel", "Select: click, Shift+click, B box"),
                (Tool::Prop, "Prop", "Place prop: click places"),
                (Tool::Disc, "Disc", "Remove disc: click places"),
                (Tool::Patch, "Patch", "Patch: click corners, Enter finishes"),
                (Tool::Cover, "Cover", "Cover: click corners, Enter finishes"),
                (Tool::Trim, "Trim", "Trim: click corners, Enter finishes"),
                (Tool::Tree, "Tree", "Plant tree: click plants"),
            ] {
                if ui.selectable_label(self.tool == tool, label).on_hover_text(hint).clicked() {
                    self.set_tool(tool);
                }
            }
        });
    }

    /// The cursor's readout for the status bar: e, n, s and lateral (map: e, n, s, lateral, near).
    fn cursor_readout(&self) -> String {
        if let Some(map) = &self.map {
            let Some(at) = self.pointer.filter(|_| !self.over_panel()) else { return "map cursor -".to_owned() };
            let [e, n] = map.map(f64::from(at.x) * f64::from(self.scale), f64::from(at.y) * f64::from(self.scale));
            let (s, lateral) = self.line.as_ref().map(|line| line.project(e, n)).unwrap_or((f64::NAN, f64::NAN));
            if s.is_nan() {
                return format!("map e {e:.1}  n {n:.1}");
            }
            return format!("map e {e:.1}  n {n:.1}  s {s:.0}  lat {lateral:+.1}");
        }
        match self.cursor_map() {
            Some((e, n)) => match self.line.as_ref().map(|line| line.project(e, n)) {
                Some((s, lateral)) => format!("e {e:.1}  n {n:.1}  s {s:.0}  lat {lateral:+.1}"),
                None => format!("e {e:.1}  n {n:.1}"),
            },
            None => "cursor -".to_owned(),
        }
    }

    /// The key hints of the current mode for the status bar.
    fn mode_hints(&self) -> &'static str {
        if let Some(transform) = &self.transform {
            return match transform.mode {
                super::transform::TransformMode::Grab => {
                    "G grab: move, X/Y/Z lock, type m, Ctrl 0.5 m snap, LMB/Enter ok, Esc cancel"
                }
                super::transform::TransformMode::Rotate => {
                    "R rotate: move or type degrees, Ctrl 15 deg snap, LMB/Enter ok, Esc cancel"
                }
                super::transform::TransformMode::Scale => {
                    "S scale: move or type factor, sizes and heights, Ctrl 0.1 snap, LMB/Enter ok, Esc cancel"
                }
            };
        }
        if self.delete_pending {
            return "delete: Enter deletes, Esc cancels";
        }
        if self.box_select.is_some() || self.box_armed {
            return "box select: drag a box (Shift extends), Esc cancels";
        }
        if self.fly_mode {
            return "fly: WASD move, Space/C up/down, Shift fast, right-drag look, Esc leaves";
        }
        if self.draft.is_some() {
            return "draw: click corners, Enter finishes (3+), RMB finishes line/polygon, Esc cancels";
        }
        match self.tool {
            Tool::Select => "select: click, Shift+click, B/drag box, A all, G/R/S, X del, H hide",
            Tool::Prop => "place prop: click places, Q/E turns 15 deg",
            Tool::Tree => "plant tree: click plants, panel sets kind and size",
            Tool::Disc => "remove disc: click places, panel sets radius and classes",
            Tool::Patch | Tool::Cover | Tool::Trim => "draw: click corners, first corner or Enter finishes",
        }
    }

    /// The status bar: the mode's key hints, the cursor readout and the last status.
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.monospace(self.mode_hints());
            ui.separator();
            ui.monospace(self.cursor_readout());
            ui.separator();
            ui.label(&self.status);
        });
    }

    /// The outliner (top right): all edits by kind, with select (Shift toggles) and hide.
    fn outliner(&mut self, ui: &mut egui::Ui) {
        let groups: Vec<(&str, Vec<Item>)> = [
            ("props", (0..self.doc.edits.props.len()).map(Item::Prop).collect::<Vec<Item>>()),
            ("remove", (0..self.doc.edits.remove.len()).map(Item::Remove).collect::<Vec<Item>>()),
            ("buildings", (0..self.doc.edits.building_edits.len()).map(Item::Building).collect::<Vec<Item>>()),
            ("new buildings", (0..self.doc.edits.building_adds.len()).map(Item::BuildingAdd).collect::<Vec<Item>>()),
            ("trees", (0..self.doc.edits.tree_edits.len()).map(Item::Tree).collect::<Vec<Item>>()),
            ("new trees", (0..self.doc.edits.tree_adds.len()).map(Item::TreeAdd).collect::<Vec<Item>>()),
            ("hedges", (0..self.doc.edits.hedges.len()).map(Item::Hedge).collect::<Vec<Item>>()),
            ("patches", (0..self.doc.edits.patches.len()).map(Item::Patch).collect::<Vec<Item>>()),
            ("covers", (0..self.doc.edits.covers.len()).map(Item::Cover).collect::<Vec<Item>>()),
            ("trims", (0..self.doc.edits.trims.len()).map(Item::Trim).collect::<Vec<Item>>()),
            ("fences", (0..self.doc.edits.fences.len()).map(Item::Fence).collect::<Vec<Item>>()),
            ("walls", (0..self.doc.edits.walls.len()).map(Item::Wall).collect::<Vec<Item>>()),
        ]
        .into_iter()
        .filter(|(_, items)| !items.is_empty())
        .collect();
        if groups.is_empty() {
            ui.label("no edits");
            return;
        }
        for (name, items) in groups {
            ui.collapsing(format!("{name} ({})", items.len()), |ui| {
                for item in items {
                    ui.horizontal(|ui| {
                        let hidden = self.hidden.contains(&item);
                        if ui.small_button(if hidden { "show" } else { "hide" }).clicked() {
                            if hidden {
                                self.hidden.retain(|&i| i != item);
                            } else {
                                self.hidden.push(item);
                                self.selected.retain(|&i| i != item);
                            }
                        }
                        let active = self.active() == Some(item);
                        if ui.selectable_label(active, describe(self, item)).clicked() {
                            if self.held_mods.shift {
                                // Shift toggles without moving the camera.
                                self.select_one(item, true);
                            } else {
                                // A plain click selects and flies the camera there.
                                self.show(item);
                            }
                        }
                    });
                }
            });
        }
    }

    /// The map mode's panel: the cursor's readout (e, n, s, lateral, nearest object) and the layer toggles.
    fn map_panel(&mut self, ui: &mut egui::Ui) {
        match self.map_readout() {
            Some(cursor) => {
                let (s, lateral) = cursor
                    .road
                    .map(|(s, l)| (format!("{s:.0}"), format!("{l:+.1}")))
                    .unwrap_or(("-".into(), "-".into()));
                ui.monospace(format!("map e {:.1}  n {:.1}  s {s}  lat {lateral}", cursor.e, cursor.n));
                match cursor.near {
                    Some((label, d)) => {
                        ui.monospace(format!("near {label} {d:.1} m"));
                    }
                    None => {
                        ui.monospace("near -");
                    }
                };
            }
            None => {
                ui.monospace("map cursor -");
            }
        };
        ui.monospace(format!(
            "backdrop {} (B cycles){}",
            self.backdrop().name(),
            if self.map_note().is_empty() { String::new() } else { format!(" {}", self.map_note()) }
        ));
        let credit = self.backdrop().credit();
        if !credit.is_empty() {
            ui.monospace(credit);
        }
        if self.map_data().is_none() {
            ui.monospace("no map data: --map-data DIR for ortho, lidar and osm");
        }
        ui.horizontal_wrapped(|ui| {
            for layer in Layer::all() {
                if layer == Layer::Edits {
                    continue;
                }
                if layer == Layer::Osm && self.map_data().is_none() {
                    continue;
                }
                let mut on = self.map_layers.contains(&layer);
                if ui.checkbox(&mut on, layer.name()).changed() {
                    self.map_layers.retain(|&l| l != layer);
                    if on {
                        self.map_layers.push(layer);
                    }
                }
            }
        });
    }

    /// The sidebar on the right (N toggles): the Item tab of the selection's every field, then the
    /// tool's options, undo/redo/save and the bake (the edits list lives in the outliner).
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.heading("Item");
        let [e0, n0] = self.frame.origin;
        ui.label(format!("{}  origin {e0:.0}, {n0:.0}", self.stage));
        ui.label(egui::RichText::new(HELP).size(9.5));
        ui.monospace(self.cursor_readout());
        if ui.selectable_label(self.map_mode(), "Map (M)").clicked() {
            self.toggle_map();
        }
        if self.map_mode() {
            self.map_panel(ui);
        }
        ui.separator();
        match self.tool {
            Tool::Select => {
                _ = ui.label("Click a marker or an area; drag moves, a corner drags; Delete removes; Q/E turn 15°.");
            }
            Tool::Prop => self.prop_options(ui),
            Tool::Patch => {
                pick(
                    ui,
                    "ground",
                    &mut self.patch_ground,
                    &[Ground::Lawn, Ground::Pasture, Ground::Gravel, Ground::Dirt],
                );
                self.draft_ui(ui);
            }
            Tool::Cover => {
                self.cover_defaults(ui);
                self.draft_ui(ui);
            }
            Tool::Trim => {
                self.trim_defaults(ui);
                self.draft_ui(ui);
            }
            Tool::Disc => {
                ui.add(egui::Slider::new(&mut self.disc_radius, 0.5..=20.0).text("radius m"));
                for (class, label) in [
                    (Class::Trees, "trees"),
                    (Class::Shrubs, "shrubs"),
                    (Class::Grass, "grass"),
                    (Class::Props, "props"),
                    (Class::Fences, "fences"),
                    (Class::Walls, "walls"),
                    (Class::Guardrails, "guardrails"),
                ] {
                    let mut on = self.disc_classes.contains(&class);
                    if ui.checkbox(&mut on, label).changed() {
                        self.disc_classes.retain(|&c| c != class);
                        if on {
                            self.disc_classes.push(class);
                        }
                    }
                }
                ui.label("Click to place the disc.");
            }
            Tool::Tree => self.tree_options(ui),
        }
        self.selection_fields(ui);
        ui.separator();
        ui.heading("Tool");
        match self.tool {
            Tool::Select => {
                _ = ui.label("Click a marker or an area; drag moves, a corner drags; B boxes; G/R/S transforms; X deletes; H hides; Q/E turn 15°.");
            }
            Tool::Prop => self.prop_options(ui),
            Tool::Patch => {
                pick(
                    ui,
                    "ground",
                    &mut self.patch_ground,
                    &[Ground::Lawn, Ground::Pasture, Ground::Gravel, Ground::Dirt],
                );
                self.draft_ui(ui);
            }
            Tool::Cover => {
                self.cover_defaults(ui);
                self.draft_ui(ui);
            }
            Tool::Trim => {
                self.trim_defaults(ui);
                self.draft_ui(ui);
            }
            Tool::Disc => {
                ui.add(egui::Slider::new(&mut self.disc_radius, 0.5..=20.0).text("radius m"));
                for (class, label) in [
                    (Class::Trees, "trees"),
                    (Class::Shrubs, "shrubs"),
                    (Class::Grass, "grass"),
                    (Class::Props, "props"),
                    (Class::Fences, "fences"),
                    (Class::Walls, "walls"),
                    (Class::Guardrails, "guardrails"),
                ] {
                    let mut on = self.disc_classes.contains(&class);
                    if ui.checkbox(&mut on, label).changed() {
                        self.disc_classes.retain(|&c| c != class);
                        if on {
                            self.disc_classes.push(class);
                        }
                    }
                }
                ui.label("Click to place the disc.");
            }
            Tool::Tree => self.tree_options(ui),
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.add_enabled(self.doc.can_undo(), egui::Button::new("Undo")).clicked() {
                self.undo();
            }
            if ui.add_enabled(self.doc.can_redo(), egui::Button::new("Redo")).clicked() {
                self.redo();
            }
            if ui.button(if self.dirty() { "Save *" } else { "Save" }).clicked() {
                self.save();
            }
        });
        self.bake_ui(ui);
        ui.label(&self.status);
    }

    fn prop_options(&mut self, ui: &mut egui::Ui) {
        let current = std::mem::discriminant(&self.kind);
        let label = |kind: &Kind| if matches!(kind, Kind::Model { .. }) { "library model" } else { name(kind) };
        egui::ComboBox::from_label("kind").selected_text(label(&self.kind)).show_ui(ui, |ui| {
            for kind in kinds() {
                if ui.selectable_label(std::mem::discriminant(&kind) == current, label(&kind)).clicked() {
                    self.kind = kind;
                }
            }
        });
        if matches!(self.kind, Kind::Model { .. }) {
            self.model_options(ui);
        }
        match &mut self.kind {
            Kind::Sign { shape, plate, symbol } => {
                pick(ui, "shape", shape, &[SignShape::Warning, SignShape::Diamond, SignShape::Round, SignShape::Rect]);
                pick(ui, "plate", plate, &[Plate::White, Plate::Blue, Plate::Yellow]);
                pick(ui, "symbol", symbol, &[Symbol::Bar, Symbol::Bend, Symbol::None]);
            }
            Kind::Chevron { right } => {
                ui.checkbox(right, "arrow to the right");
            }
            Kind::Model { .. } => {}
            Kind::Logs { len } => _ = ui.add(egui::Slider::new(len, 1..=12).text("length m")),
            Kind::Bales { count, pyramid, wrap } => {
                ui.add(egui::Slider::new(count, 1..=20).text("count"));
                ui.checkbox(pyramid, "pyramid");
                pick(ui, "wrap", wrap, &[Wrap::White, Wrap::Green, Wrap::Black, Wrap::Straw]);
            }
            _ => {}
        }
        ui.label(format!("Facing the camera {:+.0}° (Q/E turn). Click places.", self.yaw_offset));
    }

    /// The library palette: filter, search, the list, the scale and the chosen model's licence.
    fn model_options(&mut self, ui: &mut egui::Ui) {
        {
            let library = &mut self.library;
            if let Some(error) = &library.error {
                ui.colored_label(REMOVE, error);
            } else if library.path.is_none() {
                ui.label("No library: start the viewer with --props-index FILE.");
            } else if library.index.models.is_empty() {
                ui.label("The index lists no models.");
            }
            let categories: Vec<String> = library.categories().into_iter().map(str::to_owned).collect();
            egui::ComboBox::from_label("category")
                .selected_text(if library.category.is_empty() { "all" } else { library.category.as_str() })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut library.category, String::new(), "all");
                    for c in categories {
                        ui.selectable_value(&mut library.category, c.clone(), c);
                    }
                });
            ui.add(egui::TextEdit::singleline(&mut library.search).hint_text("search name or id"));
        }
        let rows: Vec<(String, String)> = self
            .library
            .matching()
            .into_iter()
            .map(|m| {
                let [w, d, h] = m.size;
                (m.id.clone(), format!("{}  {}  {w:.1}x{d:.1}x{h:.1} m", m.name, m.category))
            })
            .collect();
        // One row a model: its cached thumbnail (or a placeholder), its name and size; dragging the row
        // into the viewport places it, clicking only chooses it for the next click.
        egui::ScrollArea::vertical().id_salt("library list").max_height(220.0).show_rows(
            ui,
            68.0,
            rows.len(),
            |ui, range| {
                for (id, text) in &rows[range] {
                    ui.dnd_drag_source(egui::Id::new(("library", id)), format!("model:{id}"), |ui| {
                        ui.horizontal(|ui| {
                            match self.thumb_texture(ui.ctx(), id) {
                                Some(handle) => {
                                    ui.image((handle.id(), egui::vec2(64.0, 64.0)));
                                }
                                None => _ = ui.add_sized([64.0, 64.0], egui::Label::new("no thumb")),
                            }
                            let on = self.library.chosen.as_deref() == Some(id);
                            if ui.selectable_label(on, text).clicked() {
                                self.library.chosen = Some(id.clone());
                            }
                        });
                    });
                }
            },
        );
        ui.add(egui::Slider::new(&mut self.library.scale, 0.5..=2.0).text("scale"));
        match self.library.chosen_model() {
            Some(m) => {
                ui.label(egui::RichText::new(format!("{}\n{}", m.licence, m.credit)).size(9.0));
            }
            None => _ = ui.label("Pick a model, then click the stage."),
        }
    }

    /// The Patch, Cover and Trim tools' shared drawing help: the corners so far, Finish and Cancel.
    /// The Tree tool's pending tree: the kind, the species text (empty for the kind's own trees) and the height
    /// and crown (unset for the kind's defaults, as the build sizes them).
    fn tree_options(&mut self, ui: &mut egui::Ui) {
        pick(ui, "kind", &mut self.tree_kind, &[TreeKind::Conifer, TreeKind::Broadleaf, TreeKind::Shrub]);
        ui.add(egui::TextEdit::singleline(&mut self.tree_species).hint_text("species (empty: kind's own)"));
        if let Some(error) = self.library.trees.error.clone() {
            ui.colored_label(REMOVE, error);
        } else if self.library.trees.entries.is_empty() {
            ui.label("No tree set: start the viewer with --tree-set FILE.");
        } else {
            let kinds: Vec<(String, String)> = self
                .library
                .trees
                .of_kind(self.tree_kind)
                .into_iter()
                .map(|e| (e.role.clone(), e.name.clone()))
                .collect();
            let mut role = String::new();
            egui::ScrollArea::vertical().id_salt("tree species").max_height(120.0).show(ui, |ui| {
                for (r, name) in kinds {
                    if r != role {
                        role = r.clone();
                        ui.label(egui::RichText::new(&r).size(9.5).strong());
                    }
                    if ui.selectable_label(self.tree_species == name, &name).clicked() {
                        self.tree_species = name;
                    }
                }
            });
        }
        let (h, c) = match self.tree_kind {
            TreeKind::Conifer => (18.0, 2.5),
            TreeKind::Broadleaf => (12.0, 4.0),
            TreeKind::Shrub => (1.8, 0.9),
        };
        Self::opt_slider(ui, "height m", &mut self.tree_height, 0.2..=40.0, h);
        Self::opt_slider(ui, "crown m", &mut self.tree_crown, 0.1..=15.0, c);
        ui.label("Click the ground to plant.");
    }

    fn draft_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(
            "Click the ground for each corner; click the first corner or press Enter to finish (3 corners at least); Esc cancels.",
        );
        let corners = self.draft.as_ref().map_or(0, |d| d.points.len());
        if corners > 0 {
            ui.horizontal(|ui| {
                ui.label(format!("{corners} corners"));
                if ui.button("Finish").clicked() {
                    self.finish_draft();
                }
                if ui.button("Cancel").clicked() {
                    self.cancel_draft();
                }
            });
        }
    }

    /// The Cover tool's defaults for the next cover drawn.
    fn cover_defaults(&mut self, ui: &mut egui::Ui) {
        pick(ui, "kind", &mut self.cover_kind, &[CoverKind::Bracken, CoverKind::Bramble, CoverKind::Scrub]);
        ui.add(egui::Slider::new(&mut self.cover_density, 0.0..=1.0).text("density"));
        let mut custom = self.cover_height.is_some();
        let mut ends = self.cover_height.unwrap_or_else(|| default_height(self.cover_kind));
        Self::height_ui(ui, &mut custom, &mut ends);
        self.cover_height = custom.then_some(ends);
    }

    /// The Trim tool's defaults for the next trim drawn: the maximum height, an optional minimum and the trimmed look.
    fn trim_defaults(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::Slider::new(&mut self.trim_max, 0.0..=3.0).text("max m"));
        let mut has_min = self.trim_min.is_some();
        let mut min = self.trim_min.unwrap_or(self.trim_max / 2.);
        if ui.checkbox(&mut has_min, "minimum").changed() {
            self.trim_min = has_min.then_some((min * 100.).round() / 100.);
        }
        if has_min && ui.add(egui::Slider::new(&mut min, 0.0..=3.0).text("min m")).changed() {
            self.trim_min = Some((min.min(self.trim_max) * 100.).round() / 100.);
        }
        ui.checkbox(&mut self.trim_trimmed, "trimmed");
    }

    /// The height range widgets: a checkbox for the file's optional `[lo, hi]`, then the two ends.
    /// Returns whether anything changed.
    fn height_ui(ui: &mut egui::Ui, custom: &mut bool, ends: &mut [f64; 2]) -> bool {
        let mut changed = ui.checkbox(custom, "custom height").changed();
        if *custom {
            let (mut lo, mut hi) = (ends[0], ends[1]);
            changed |= ui.add(egui::Slider::new(&mut lo, 0.0..=3.0).text("low m")).changed();
            changed |= ui.add(egui::Slider::new(&mut hi, 0.0..=3.0).text("high m")).changed();
            if hi < lo {
                hi = lo;
            }
            (ends[0], ends[1]) = (lo, hi);
        }
        changed
    }

    /// The e and n drag values; whether either changed.
    fn point_fields(ui: &mut egui::Ui, e: &mut f64, n: &mut f64) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            changed |= ui.add(egui::DragValue::new(e).speed(0.5).prefix("e ")).changed();
            changed |= ui.add(egui::DragValue::new(n).speed(0.5).prefix("n ")).changed();
        });
        changed
    }

    /// An optional slider: a checkbox for the file's `Option<f64>`, then the value; whether changed.
    fn opt_slider(
        ui: &mut egui::Ui,
        label: &str,
        value: &mut Option<f64>,
        range: std::ops::RangeInclusive<f64>,
        default: f64,
    ) -> bool {
        let mut on = value.is_some();
        let mut v = value.unwrap_or(default);
        let mut changed = ui.checkbox(&mut on, label).changed();
        if on {
            changed |= ui.add(egui::Slider::new(&mut v, range)).changed();
        }
        if changed {
            *value = on.then(|| (v * 100.0).round() / 100.0);
        }
        changed
    }

    /// An optional map point: a checkbox, then the e and n drag values; whether changed.
    fn opt_point(ui: &mut egui::Ui, label: &str, value: &mut Option<[f64; 2]>) -> bool {
        let mut on = value.is_some();
        let mut p = value.unwrap_or([0.0, 0.0]);
        let mut changed = ui.checkbox(&mut on, label).changed();
        if on {
            let (mut e, mut n) = (p[0], p[1]);
            changed |= Self::point_fields(ui, &mut e, &mut n);
            (p[0], p[1]) = (e, n);
        }
        if changed {
            *value = on.then(|| [(p[0] * 100.0).round() / 100.0, (p[1] * 100.0).round() / 100.0]);
        }
        changed
    }

    /// An optional size: a checkbox, then the w and d drag values; whether changed.
    fn opt_size(ui: &mut egui::Ui, label: &str, value: &mut Option<[f64; 2]>, default: [f64; 2]) -> bool {
        let mut on = value.is_some();
        let mut size = value.unwrap_or(default);
        let mut changed = ui.checkbox(&mut on, label).changed();
        if on {
            ui.horizontal(|ui| {
                changed |= ui.add(egui::DragValue::new(&mut size[0]).speed(0.1).prefix("w ")).changed();
                changed |= ui.add(egui::DragValue::new(&mut size[1]).speed(0.1).prefix("d ")).changed();
            });
        }
        if changed {
            *value = on.then(|| [(size[0] * 100.0).round() / 100.0, (size[1] * 100.0).round() / 100.0]);
        }
        changed
    }

    /// An optional text line: a checkbox, then the text field; whether changed.
    fn opt_text(ui: &mut egui::Ui, label: &str, value: &mut Option<String>) -> bool {
        let mut on = value.is_some();
        let mut text = value.clone().unwrap_or_default();
        let mut changed = ui.checkbox(&mut on, label).changed();
        if on {
            changed |= ui.add(egui::TextEdit::singleline(&mut text)).changed();
        }
        if changed {
            *value = on.then_some(text);
        }
        changed
    }

    /// A building look's every field (an override keeps what it leaves out, an addition takes defaults).
    fn style_fields(ui: &mut egui::Ui, style: &mut rbr_stage_edits::Style) -> bool {
        let mut changed = Self::opt_slider(ui, "eave m", &mut style.eave, 1.0..=20.0, 5.0);
        changed |= Self::opt_slider(ui, "storeys", &mut style.storeys, 0.5..=10.0, 2.0);
        changed |= pick(
            ui,
            "roof",
            &mut style.roof,
            &[None, Some(Roof::Slate), Some(Roof::Terracotta), Some(Roof::FibreCement), Some(Roof::Metal)],
        );
        changed |= Self::opt_slider(ui, "pitch deg", &mut style.pitch, 0.0..=90.0, 35.0);
        changed |= pick(
            ui,
            "walls",
            &mut style.walls,
            &[None, Some(Walls::Stone), Some(Walls::Render), Some(Walls::Brick), Some(Walls::Cladding)],
        );
        changed |= Self::opt_text(ui, "colour #rrggbb", &mut style.colour);
        changed
    }

    /// The polyline's length, metres.
    fn line_length(line: &[[f64; 2]]) -> f64 {
        line.windows(2).map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1])).sum()
    }

    /// The active selection's every field (the Item tab), with one undo step per press.
    fn selection_fields(&mut self, ui: &mut egui::Ui) {
        let Some(active) = self.active() else {
            if !self.selected.is_empty() {
                ui.label(format!("{} selected", self.selected.len()));
            }
            self.field_active = false;
            return;
        };
        if self.selected.len() > 1 {
            ui.label(format!("{} selected (fields show the last)", self.selected.len()));
        }
        match active {
            Item::Prop(i) => {
                let Some(prop) = self.doc.edits.props.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                let (mut e, mut n, mut yaw, mut kind) = (prop.e, prop.n, prop.yaw, prop.kind.clone());
                let mut changed = Self::point_fields(ui, &mut e, &mut n);
                changed |= ui.add(egui::Slider::new(&mut yaw, 0.0..=360.0).text("yaw deg")).changed();
                match &mut kind {
                    Kind::Sign { shape, plate, symbol } => {
                        changed |= pick(
                            ui,
                            "shape",
                            shape,
                            &[SignShape::Warning, SignShape::Diamond, SignShape::Round, SignShape::Rect],
                        );
                        changed |= pick(ui, "plate", plate, &[Plate::White, Plate::Blue, Plate::Yellow]);
                        changed |= pick(ui, "symbol", symbol, &[Symbol::Bar, Symbol::Bend, Symbol::None]);
                    }
                    Kind::Chevron { right } => changed |= ui.checkbox(right, "arrow to the right").changed(),
                    Kind::Logs { len } => changed |= ui.add(egui::Slider::new(len, 1..=12).text("length m")).changed(),
                    Kind::Bales { count, pyramid, wrap } => {
                        changed |= ui.add(egui::Slider::new(count, 1..=20).text("count")).changed();
                        changed |= ui.checkbox(pyramid, "pyramid").changed();
                        changed |= pick(ui, "wrap", wrap, &[Wrap::White, Wrap::Green, Wrap::Black, Wrap::Straw]);
                    }
                    Kind::Model { id, scale } => {
                        changed |= ui.add(egui::TextEdit::singleline(id).hint_text("library id")).changed();
                        changed |= ui.add(egui::Slider::new(scale, 0.1..=10.0).text("scale")).changed();
                    }
                    _ => {}
                }
                if changed {
                    if let Some(p) = self.doc.edits.props.get_mut(i) {
                        (p.e, p.n) = ((e * 100.0).round() / 100.0, (n * 100.0).round() / 100.0);
                        p.yaw = (yaw * 10.0).round() / 10.0 % 360.0;
                        p.kind = kind;
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::Remove(i) => {
                let Some(disc) = self.doc.edits.remove.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                let (mut e, mut n, mut r, mut what) = (disc.e, disc.n, disc.r, disc.what.clone());
                let mut changed = Self::point_fields(ui, &mut e, &mut n);
                changed |= ui.add(egui::Slider::new(&mut r, 0.5..=20.0).text("radius m")).changed();
                for (class, label) in [
                    (Class::Trees, "trees"),
                    (Class::Shrubs, "shrubs"),
                    (Class::Grass, "grass"),
                    (Class::Props, "props"),
                    (Class::Fences, "fences"),
                    (Class::Walls, "walls"),
                    (Class::Guardrails, "guardrails"),
                ] {
                    let mut on = what.contains(&class);
                    if ui.checkbox(&mut on, label).changed() {
                        changed = true;
                        what.retain(|&c| c != class);
                        if on {
                            what.push(class);
                        }
                    }
                }
                if changed {
                    if let Some(d) = self.doc.edits.remove.get_mut(i) {
                        (d.e, d.n, d.r) =
                            ((e * 100.0).round() / 100.0, (n * 100.0).round() / 100.0, (r * 100.0).round() / 100.0);
                        d.what = what;
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::Building(i) => {
                let Some(building) = self.doc.edits.building_edits.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                let mut b = building;
                let mut changed = Self::point_fields(ui, &mut b.e, &mut b.n);
                let mut osm_on = b.osm.is_some();
                let mut osm_v = b.osm.map(|o| o as f64).unwrap_or(0.0);
                changed |= ui.checkbox(&mut osm_on, "osm way").changed();
                if osm_on {
                    changed |= ui.add(egui::DragValue::new(&mut osm_v).speed(1.0)).changed();
                }
                if osm_on != b.osm.is_some() || (osm_on && b.osm != Some(osm_v as i64)) {
                    b.osm = osm_on.then(|| osm_v as i64);
                }
                changed |= Self::opt_slider(ui, "radius m", &mut b.radius, 0.5..=50.0, 4.0);
                changed |= ui.checkbox(&mut b.remove, "remove").changed();
                changed |= Self::opt_point(ui, "move to", &mut b.to);
                changed |= Self::opt_slider(ui, "yaw deg", &mut b.yaw, 0.0..=360.0, 0.0);
                changed |= Self::opt_size(ui, "size w,d m", &mut b.size, [10.0, 8.0]);
                changed |= Self::style_fields(ui, &mut b.style);
                if changed {
                    b.e = (b.e * 100.0).round() / 100.0;
                    b.n = (b.n * 100.0).round() / 100.0;
                    if let Some(slot) = self.doc.edits.building_edits.get_mut(i) {
                        *slot = b;
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::BuildingAdd(i) => {
                let Some(building) = self.doc.edits.building_adds.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                let mut b = building;
                let mut changed = Self::point_fields(ui, &mut b.e, &mut b.n);
                changed |= ui.add(egui::Slider::new(&mut b.yaw, 0.0..=360.0).text("yaw deg")).changed();
                changed |= Self::opt_size(ui, "size w,d m", &mut b.size, [10.0, 8.0]);
                changed |= Self::style_fields(ui, &mut b.style);
                if changed {
                    b.e = (b.e * 100.0).round() / 100.0;
                    b.n = (b.n * 100.0).round() / 100.0;
                    b.yaw = (b.yaw * 10.0).round() / 10.0 % 360.0;
                    if let Some(slot) = self.doc.edits.building_adds.get_mut(i) {
                        *slot = b;
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::Tree(i) => {
                let Some(tree) = self.doc.edits.tree_edits.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                let mut t = tree;
                let mut changed = Self::point_fields(ui, &mut t.e, &mut t.n);
                changed |= pick(ui, "class", &mut t.class, &[TreeClass::Tree, TreeClass::Shrub]);
                changed |= Self::opt_slider(ui, "radius m", &mut t.radius, 0.5..=50.0, 1.5);
                changed |= ui.checkbox(&mut t.remove, "remove").changed();
                changed |= Self::opt_point(ui, "move to", &mut t.to);
                changed |= pick(
                    ui,
                    "kind",
                    &mut t.kind,
                    &[None, Some(TreeKind::Conifer), Some(TreeKind::Broadleaf), Some(TreeKind::Shrub)],
                );
                changed |= Self::opt_text(ui, "species", &mut t.species);
                changed |= Self::opt_slider(ui, "height m", &mut t.height, 0.2..=40.0, 12.0);
                changed |= Self::opt_slider(ui, "crown m", &mut t.crown, 0.1..=15.0, 4.0);
                if changed {
                    t.e = (t.e * 100.0).round() / 100.0;
                    t.n = (t.n * 100.0).round() / 100.0;
                    if let Some(slot) = self.doc.edits.tree_edits.get_mut(i) {
                        *slot = t;
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::TreeAdd(i) => {
                let Some(tree) = self.doc.edits.tree_adds.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                let mut t = tree;
                let mut changed = Self::point_fields(ui, &mut t.e, &mut t.n);
                changed |= pick(ui, "kind", &mut t.kind, &[TreeKind::Conifer, TreeKind::Broadleaf, TreeKind::Shrub]);
                changed |= Self::opt_text(ui, "species", &mut t.species);
                changed |= Self::opt_slider(ui, "height m", &mut t.height, 0.2..=40.0, 12.0);
                changed |= Self::opt_slider(ui, "crown m", &mut t.crown, 0.1..=15.0, 4.0);
                if changed {
                    t.e = (t.e * 100.0).round() / 100.0;
                    t.n = (t.n * 100.0).round() / 100.0;
                    if let Some(slot) = self.doc.edits.tree_adds.get_mut(i) {
                        *slot = t;
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::Hedge(i) => {
                let Some(hedge) = self.doc.edits.hedges.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                let (mut kind, mut height, mut width, mut trimmed) =
                    (hedge.kind.clone(), hedge.height, hedge.width, hedge.trimmed);
                ui.label(format!(
                    "{} points, {:.0} m (points edit in M2)",
                    hedge.line.len(),
                    Self::line_length(&hedge.line)
                ));
                let mut changed = ui.add(egui::TextEdit::singleline(&mut kind).hint_text("type")).changed();
                changed |= ui.add(egui::Slider::new(&mut height, 0.2..=6.0).text("height m")).changed();
                changed |= ui.add(egui::Slider::new(&mut width, 0.2..=8.0).text("width m")).changed();
                changed |= ui.checkbox(&mut trimmed, "trimmed").changed();
                if changed {
                    if let Some(h) = self.doc.edits.hedges.get_mut(i) {
                        h.kind = kind;
                        h.height = (height * 100.0).round() / 100.0;
                        h.width = (width * 100.0).round() / 100.0;
                        h.trimmed = trimmed;
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::Patch(i) => {
                let Some(ground) = self.doc.edits.patches.get(i).map(|p| (p.ground, p.polygon.len())) else {
                    return;
                };
                let prior = self.doc.edits.clone();
                ui.label(format!("{} corners", ground.1));
                let mut value = ground.0;
                let changed =
                    pick(ui, "ground", &mut value, &[Ground::Lawn, Ground::Pasture, Ground::Gravel, Ground::Dirt]);
                if changed {
                    self.doc.edits.patches[i].ground = value;
                }
                self.field_changed(changed, prior);
            }
            Item::Cover(i) => {
                let Some(cover) = self.doc.edits.covers.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                ui.label(format!("{} corners", cover.polygon.len()));
                let mut kind = cover.kind;
                let mut density = cover.density;
                let mut custom = cover.height.is_some();
                let mut ends = cover.height.unwrap_or_else(|| default_height(kind));
                let mut changed =
                    pick(ui, "kind", &mut kind, &[CoverKind::Bracken, CoverKind::Bramble, CoverKind::Scrub]);
                changed |= ui.add(egui::Slider::new(&mut density, 0.0..=1.0).text("density")).changed();
                changed |= Self::height_ui(ui, &mut custom, &mut ends);
                if changed {
                    if let Some(c) = self.doc.edits.covers.get_mut(i) {
                        c.kind = kind;
                        c.density = (density * 100.0).round() / 100.0;
                        c.height =
                            custom.then(|| [(ends[0] * 100.0).round() / 100.0, (ends[1] * 100.0).round() / 100.0]);
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::Trim(i) => {
                let Some(trim) = self.doc.edits.trims.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                ui.label(format!("{} corners", trim.polygon.len()));
                let mut max = trim.max_height;
                let mut has_min = trim.min_height.is_some();
                let mut min = trim.min_height.unwrap_or(max / 2.);
                let mut trimmed = trim.trimmed;
                let mut changed = ui.add(egui::Slider::new(&mut max, 0.0..=3.0).text("max m")).changed();
                changed |= ui.checkbox(&mut has_min, "minimum").changed();
                if has_min {
                    changed |= ui.add(egui::Slider::new(&mut min, 0.0..=3.0).text("min m")).changed();
                }
                changed |= ui.checkbox(&mut trimmed, "trimmed").changed();
                if changed {
                    if let Some(t) = self.doc.edits.trims.get_mut(i) {
                        t.max_height = (max * 100.).round() / 100.;
                        t.min_height = has_min.then(|| ((min.min(max)) * 100.).round() / 100.);
                        t.trimmed = trimmed;
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::Fence(i) => {
                let Some(fence) = self.doc.edits.fences.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                ui.label(format!(
                    "{} points, {:.0} m (points edit in M2)",
                    fence.line.len(),
                    Self::line_length(&fence.line)
                ));
                let (mut kind, mut height) = (fence.kind, fence.height);
                let mut changed = pick(
                    ui,
                    "kind",
                    &mut kind,
                    &[FenceType::WoodPostWire, FenceType::ConcretePostWire, FenceType::Mesh, FenceType::Picket],
                );
                changed |= ui.add(egui::Slider::new(&mut height, 0.2..=3.0).text("height m")).changed();
                if changed {
                    if let Some(f) = self.doc.edits.fences.get_mut(i) {
                        f.kind = kind;
                        f.height = (height * 100.0).round() / 100.0;
                    }
                }
                self.field_changed(changed, prior);
            }
            Item::Wall(i) => {
                let Some(wall) = self.doc.edits.walls.get(i).cloned() else { return };
                let prior = self.doc.edits.clone();
                ui.label(format!(
                    "{} points, {:.0} m (points edit in M2)",
                    wall.line.len(),
                    Self::line_length(&wall.line)
                ));
                let (mut kind, mut height, mut thickness) = (wall.kind, wall.height, wall.thickness);
                let mut changed = pick(
                    ui,
                    "kind",
                    &mut kind,
                    &[WallType::Drystone, WallType::MortaredStone, WallType::Concrete, WallType::Rendered],
                );
                changed |= ui.add(egui::Slider::new(&mut height, 0.2..=3.0).text("height m")).changed();
                changed |= ui.add(egui::Slider::new(&mut thickness, 0.05..=2.0).text("thickness m")).changed();
                if changed {
                    if let Some(w) = self.doc.edits.walls.get_mut(i) {
                        w.kind = kind;
                        w.height = (height * 100.0).round() / 100.0;
                        w.thickness = (thickness * 100.0).round() / 100.0;
                    }
                }
                self.field_changed(changed, prior);
            }
        }
    }

    fn bake_ui(&mut self, ui: &mut egui::Ui) {
        if self.doc.edits.bake.is_empty() {
            ui.label("No bake command: set \"bake\": [program, args...] in the file.");
            return;
        }
        let status = self.bake.status();
        if ui.add_enabled(status != bake::Status::Running, egui::Button::new("Bake")).clicked() {
            self.start_bake();
        }
        match status {
            bake::Status::Idle => {}
            bake::Status::Running => _ = ui.label("baking..."),
            bake::Status::Done => _ = ui.label("Baked. Restart the viewer to see the baked stage."),
            bake::Status::Failed(why) => _ = ui.colored_label(REMOVE, format!("bake failed: {why}")),
        }
        for line in self.bake.tail(6) {
            ui.label(egui::RichText::new(line).monospace().size(9.0));
        }
    }

    /// The edits over the 3D view, then the ghost of what a click would place.
    fn overlay(&mut self, painter: &Painter) {
        let Some(view) = self.view else { return };
        // In plan the baked vectors already show every item: only the selection, the draft and the cursor's ghost.
        let in_map = self.map.is_some();
        let items: Vec<Item> = if in_map { self.selected.clone() } else { self.doc.items().collect() };
        for item in items {
            // Hidden items never draw.
            if !self.visible(item) {
                continue;
            }
            let selected = self.selected.contains(&item);
            let active = self.active() == Some(item);
            let highlight = if active { ACTIVE } else { SELECTED };
            let Some(at) = self.anchor(item) else { continue };
            if !in_map && at.distance(view.eye) > FAR {
                continue;
            }
            match item {
                Item::Prop(i) => {
                    let prop = self.doc.edits.props[i].clone();
                    if in_map {
                        self.draw_dot(painter, (prop.e, prop.n), highlight, name(&prop.kind));
                    } else {
                        let style =
                            Style { colour: if selected { highlight } else { Color32::WHITE }, labelled: selected };
                        self.draw_prop(painter, &prop.kind, at, prop.yaw, style);
                    }
                }
                Item::Remove(i) => {
                    let disc = self.doc.edits.remove[i].clone();
                    self.draw_disc(
                        painter,
                        (disc.e, disc.n),
                        disc.r,
                        &disc.what,
                        if selected { highlight } else { REMOVE },
                    );
                }
                _ => self.draw_v2(painter, item, selected, active),
            }
        }
        for &selected in &self.selected.clone() {
            if let Some(points) = self.doc.polygon(selected).map(|p| p.to_vec()) {
                for p in &points {
                    self.draw_dot(painter, (p[0], p[1]), SELECTED, "");
                }
            }
        }
        // The box selection's rectangle, in screen points.
        if let Some(drawn) = self.box_select {
            let rect = egui::Rect::from_two_pos(
                egui::pos2(drawn.start.x, drawn.start.y),
                egui::pos2(drawn.current.x, drawn.current.y),
            );
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Middle);
        }
        if let Some(draft) = self.draft.clone() {
            let mut line = draft.points.clone();
            if let Some((e, n)) = self.cursor_map() {
                line.push([e, n]);
            }
            if line.len() >= 2 {
                self.draw_ground_line(painter, &line, false, Stroke::new(2.0, DRAFT));
            }
            for p in &draft.points {
                self.draw_dot(painter, (p[0], p[1]), DRAFT, "");
            }
        }
        let Some(hit) = self.hover.filter(|_| self.pointer.is_some()) else { return };
        match self.tool {
            Tool::Prop => {
                let Some(kind) = self.pending() else { return };
                if in_map {
                    let (e, n) = self.frame.map_of(hit);
                    self.draw_dot(painter, (e, n), Color32::from_white_alpha(120), name(&kind));
                } else {
                    let yaw = geo::heading(hit, view.eye) + self.yaw_offset;
                    let style = Style { colour: Color32::from_white_alpha(120), labelled: true };
                    self.draw_prop(painter, &kind, hit, yaw, style);
                }
            }
            Tool::Disc => {
                let (e, n) = self.frame.map_of(hit);
                let colour = REMOVE.gamma_multiply(0.6);
                self.draw_disc(painter, (e, n), self.disc_radius, &self.disc_classes.clone(), colour);
            }
            Tool::Tree => {
                let (e, n) = self.frame.map_of(hit);
                self.draw_dot(painter, (e, n), Color32::from_white_alpha(120), "new tree");
            }
            Tool::Patch | Tool::Cover | Tool::Trim | Tool::Select => {}
        }
    }

    /// A polyline on the ground (map points), each stretch cut every 3 m to follow it; closed joins the ends.
    fn draw_ground_line(&mut self, painter: &Painter, points: &[[f64; 2]], closed: bool, stroke: Stroke) {
        let count = if closed { points.len() } else { points.len().saturating_sub(1) };
        let mut line: Vec<Option<Pos2>> = Vec::new();
        for k in 0..count {
            let (a, b) = (points[k], points[(k + 1) % points.len()]);
            let parts = ((b[0] - a[0]).hypot(b[1] - a[1]) / 3.0).ceil().max(1.0) as usize;
            for j in 0..=parts {
                let t = j as f64 / parts as f64;
                let (pe, pn) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
                let (x, z) = self.frame.local(pe, pn);
                let y = self.ground_y(pe, pn) + 0.2;
                line.push(self.screen(Vec3::new(x, y, z)).map(|(p, _)| p));
            }
        }
        for pair in line.windows(2) {
            if let [Some(a), Some(b)] = pair {
                painter.line_segment([*a, *b], stroke);
            }
        }
    }

    /// A marker dot with a label at a map position.
    fn draw_dot(&mut self, painter: &Painter, (e, n): (f64, f64), colour: Color32, text: &str) {
        let (x, z) = self.frame.local(e, n);
        let p = Vec3::new(x, self.ground_y(e, n) + 0.3, z);
        if let Some((at, _)) = self.screen(p) {
            painter.circle_filled(at, 4.0, colour);
            if self.map.is_some() || self.view.is_some_and(|v| p.distance(v.eye) < LABELLED * 2.0) {
                painter.text(at + egui::vec2(6.0, -4.0), Align2::LEFT_BOTTOM, text, FontId::proportional(11.0), colour);
            }
        }
    }

    /// The version 2 entries as overlay markers: a building's outline (or a dot where an override looks for one), a
    /// tree's dot, a hedge's line, a patch's or cover's polygon.
    fn draw_v2(&mut self, painter: &Painter, item: Item, selected: bool, active: bool) {
        let highlight = if active { ACTIVE } else { SELECTED };
        let pick = |colour: Color32| if selected { highlight } else { colour };
        let stroke = |colour: Color32| Stroke::new(2.0, pick(colour));
        let (green, orange, blue) =
            (Color32::from_rgb(70, 200, 90), Color32::from_rgb(255, 150, 40), Color32::from_rgb(90, 160, 255));
        let rect = |e: f64, n: f64, yaw: f64, [w, d]: [f64; 2]| -> Vec<[f64; 2]> {
            corners(yaw, d, w).iter().map(|c| [e + f64::from(c.x), n + f64::from(c.y)]).collect()
        };
        match item {
            Item::Building(i) => {
                let b = self.doc.edits.building_edits[i].clone();
                let colour = if b.remove { REMOVE } else { orange };
                let label = if b.remove { "remove building" } else { "building" };
                self.draw_dot(painter, (b.e, b.n), pick(colour), label);
                if let (Some(to), true) = (b.to, !b.remove) {
                    self.draw_ground_line(painter, &[[b.e, b.n], to], false, stroke(colour));
                }
                if let Some(size) = b.size {
                    let c = b.to.unwrap_or([b.e, b.n]);
                    self.draw_ground_line(painter, &rect(c[0], c[1], b.yaw.unwrap_or(0.0), size), true, stroke(colour));
                }
            }
            Item::BuildingAdd(i) => {
                let b = self.doc.edits.building_adds[i].clone();
                let outline = rect(b.e, b.n, b.yaw, b.size.unwrap_or([10.0, 8.0]));
                self.draw_ground_line(painter, &outline, true, stroke(green));
                self.draw_dot(painter, (b.e, b.n), pick(green), "new building");
            }
            Item::Tree(i) => {
                let t = self.doc.edits.tree_edits[i].clone();
                let label = match (&t.species, t.remove) {
                    (_, true) => "remove tree".to_owned(),
                    (Some(s), _) => format!("tree: {s}"),
                    _ => "tree".to_owned(),
                };
                self.draw_dot(painter, (t.e, t.n), pick(if t.remove { REMOVE } else { orange }), &label);
            }
            Item::TreeAdd(i) => {
                let t = self.doc.edits.tree_adds[i].clone();
                let label =
                    format!("new {:?}{}", t.kind, t.species.as_deref().map_or(String::new(), |s| format!(": {s}")));
                self.draw_dot(painter, (t.e, t.n), pick(green), &label.to_lowercase());
            }
            Item::Hedge(i) => {
                let h = self.doc.edits.hedges[i].clone();
                self.draw_ground_line(painter, &h.line, false, Stroke::new(3.0, pick(green)));
                if let Some(p) = h.line.first() {
                    self.draw_dot(painter, (p[0], p[1]), pick(green), &format!("hedge {}", h.kind));
                }
            }
            Item::Patch(i) => {
                let p = self.doc.edits.patches[i].clone();
                self.draw_ground_line(painter, &p.polygon, true, stroke(blue));
                if let Some(c) = self.doc.position(item) {
                    self.draw_dot(painter, c, pick(blue), &format!("{:?}", p.ground).to_lowercase());
                }
            }
            Item::Cover(i) => {
                let c = self.doc.edits.covers[i].clone();
                let colour = cover_colour(c.kind);
                self.draw_ground_line(painter, &c.polygon, true, stroke(colour));
                if let Some(at) = self.doc.position(item) {
                    let mut text = format!("cover {:?}", c.kind).to_lowercase();
                    if let Some([lo, hi]) = c.height {
                        text += &format!(" {lo:.1}-{hi:.1}");
                    }
                    self.draw_dot(painter, at, pick(colour), &text);
                }
            }
            Item::Trim(i) => {
                let t = self.doc.edits.trims[i].clone();
                self.draw_ground_line(painter, &t.polygon, true, stroke(TRIM));
                if let Some(at) = self.doc.position(item) {
                    let mut text = format!("trim max{:.1}", t.max_height);
                    if t.trimmed {
                        text += " T";
                    }
                    self.draw_dot(painter, at, pick(TRIM), &text);
                }
            }
            Item::Fence(i) => {
                let f = self.doc.edits.fences[i].clone();
                self.draw_ground_line(painter, &f.line, false, Stroke::new(3.0, pick(orange)));
                if let Some(p) = f.line.first() {
                    self.draw_dot(painter, (p[0], p[1]), pick(orange), &format!("fence {:?}", f.kind).to_lowercase());
                }
            }
            Item::Wall(i) => {
                let w = self.doc.edits.walls[i].clone();
                self.draw_ground_line(painter, &w.line, false, Stroke::new(4.0, pick(blue)));
                if let Some(p) = w.line.first() {
                    self.draw_dot(painter, (p[0], p[1]), pick(blue), &format!("wall {:?}", w.kind).to_lowercase());
                }
            }
            Item::Prop(_) | Item::Remove(_) => {}
        }
    }

    fn screen(&self, p: Vec3) -> Option<(Pos2, f32)> {
        if let Some(map) = &self.map {
            // In plan the height does not matter: the map pixel of the ground under the point.
            let (e, n) = self.frame.map_of(p);
            let [x, y] = map.pixel(e, n);
            let s = self.scale.max(f32::EPSILON);
            return Some((Pos2::new(x as f32 / s, y as f32 / s), 1.0));
        }
        let view = self.view?;
        let (at, depth) = geo::project(view.view_projection, view.size, p)?;
        (depth < FAR * 1.5).then(|| (Pos2::new(at.x, at.y), depth))
    }

    /// Points per metre at depth `depth`.
    fn per_metre(&self, depth: f32) -> f32 {
        self.view.map_or(1.0, |v| v.view_projection.y_axis.y * v.size.y * 0.5 / depth)
    }

    fn draw_disc(&mut self, painter: &Painter, (e, n): (f64, f64), r: f64, what: &[Class], colour: Color32) {
        let ring: Vec<Option<Pos2>> = (0..=RING)
            .map(|k| {
                let a = k as f64 / RING as f64 * std::f64::consts::TAU;
                let (pe, pn) = (e + r * a.sin(), n + r * a.cos());
                let (x, z) = self.frame.local(pe, pn);
                let y = self.ground_y(pe, pn) + 0.15;
                self.screen(Vec3::new(x, y, z)).map(|(p, _)| p)
            })
            .collect();
        for pair in ring.windows(2) {
            if let [Some(a), Some(b)] = pair {
                painter.line_segment([*a, *b], Stroke::new(2.0, colour));
            }
        }
        let (x, z) = self.frame.local(e, n);
        let y = self.ground_y(e, n);
        if let Some((at, _)) = self.screen(Vec3::new(x, y + 0.15, z)) {
            painter.circle_filled(at, 3.0, colour);
            if self.view.is_some_and(|v| Vec3::new(x, y, z).distance(v.eye) < LABELLED * 2.0) {
                let text = format!("remove {} r{r:.1}", classes(what));
                painter.text(at + egui::vec2(6.0, -4.0), Align2::LEFT_BOTTOM, text, FontId::proportional(11.0), colour);
            }
        }
    }

    /// A library model's box: footprint on the ground, vertical edges, the front edge in its own colour.
    fn draw_model(&mut self, painter: &Painter, id: &str, scale: f64, base: Vec3, yaw: f64, style: Style) {
        let (size, listed) = self.library.size_of(id, scale);
        let colour = if listed { style.colour } else { MISSING };
        let (e, n) = self.frame.map_of(base);
        let ring = corners(yaw, size[0], size[1]);
        let height = size[2] as f32;
        let ground: Vec<Vec3> = ring
            .iter()
            .map(|c| {
                let (pe, pn) = (e + f64::from(c.x), n + f64::from(c.y));
                let (x, z) = self.frame.local(pe, pn);
                Vec3::new(x, self.ground_y(pe, pn) + 0.1, z)
            })
            .collect();
        let tops: Vec<Vec3> = ground.iter().map(|g| *g + Vec3::Y * height).collect();
        let line = |a: Vec3, b: Vec3, stroke: Stroke| {
            if let (Some((a, _)), Some((b, _))) = (self.screen(a), self.screen(b)) {
                painter.line_segment([a, b], stroke);
            }
        };
        let ink = Stroke::new(1.5, colour);
        let front = Stroke::new(3.0, if listed { FRONT } else { colour });
        for k in 0..4 {
            let next = (k + 1) % 4;
            let stroke = if k == 0 { front } else { ink };
            line(ground[k], ground[next], stroke);
            line(tops[k], tops[next], stroke);
            line(ground[k], tops[k], ink);
        }
        let Some((foot, _)) = self.screen(base) else { return };
        let near = self.view.is_some_and(|v| base.distance(v.eye) < LABELLED);
        if style.labelled || near || !listed {
            let text = match self.library.index.get(id) {
                Some(m) => m.name.clone(),
                None => format!("missing: {id}"),
            };
            painter.text(foot + egui::vec2(6.0, 4.0), Align2::LEFT_TOP, text, FontId::proportional(11.0), colour);
        }
    }

    fn draw_prop(&mut self, painter: &Painter, kind: &Kind, base: Vec3, yaw: f64, style: Style) {
        if let Kind::Model { id, scale } = kind {
            return self.draw_model(painter, id, *scale, base, yaw, style);
        }
        let Some((foot, depth)) = self.screen(base) else { return };
        let ppm = self.per_metre(depth);
        let colour = style.colour;
        let ink = Stroke::new(1.5, colour);
        let up = |m: f32| self.screen(base + Vec3::Y * m).map_or(foot, |(p, _)| p);
        let ground_dir = along(yaw);
        let across = along(yaw + 90.0);
        let at = |m: f32, side: f32, height: f32| {
            let d = ground_dir * m + across * side;
            self.screen(base + Vec3::new(d.x, height, d.y)).map_or(foot, |(p, _)| p)
        };
        let tint = |c: Color32| if colour == Color32::WHITE { c } else { c.gamma_multiply(colour.a() as f32 / 255.0) };
        let post = |height: f32| painter.line_segment([foot, up(height)], Stroke::new(2.0, colour));
        match kind {
            Kind::Sign { shape, plate, .. } => {
                post(2.0);
                let c = up(2.0);
                let s = (0.45 * ppm).max(5.0);
                let fill = tint(plate_colour(*plate));
                let rim = Stroke::new(2.0, if colour == Color32::WHITE { REMOVE } else { colour });
                let points = match shape {
                    SignShape::Warning => {
                        vec![c + egui::vec2(0.0, -s), c + egui::vec2(s, s * 0.8), c + egui::vec2(-s, s * 0.8)]
                    }
                    SignShape::Diamond => vec![
                        c + egui::vec2(0.0, -s),
                        c + egui::vec2(s, 0.0),
                        c + egui::vec2(0.0, s),
                        c + egui::vec2(-s, 0.0),
                    ],
                    SignShape::Round => {
                        (0..12).map(|k| c + egui::Vec2::angled(k as f32 / 12.0 * std::f32::consts::TAU) * s).collect()
                    }
                    SignShape::Rect => vec![
                        c + egui::vec2(-s, -s * 0.7),
                        c + egui::vec2(s, -s * 0.7),
                        c + egui::vec2(s, s * 0.7),
                        c + egui::vec2(-s, s * 0.7),
                    ],
                };
                painter.add(Shape::convex_polygon(points, fill, rim));
            }
            Kind::Chevron { right } => {
                post(1.2);
                let c = up(1.2);
                let s = (0.5 * ppm).max(5.0);
                let rect = egui::Rect::from_center_size(c, egui::vec2(s * 2.0, s * 1.6));
                painter.rect(rect, 0.0, tint(REMOVE), Stroke::new(1.5, colour), egui::StrokeKind::Middle);
                let d = if *right { 1.0 } else { -1.0 };
                let tip = c + egui::vec2(d * s * 0.6, 0.0);
                painter.line_segment([c + egui::vec2(-d * s * 0.2, -s * 0.5), tip], Stroke::new(2.0, Color32::WHITE));
                painter.line_segment([c + egui::vec2(-d * s * 0.2, s * 0.5), tip], Stroke::new(2.0, Color32::WHITE));
            }
            Kind::Logs { len } => {
                let half = f32::from(*len) / 2.0;
                painter.line_segment(
                    [at(0.0, -half, 0.3), at(0.0, half, 0.3)],
                    Stroke::new((0.7 * ppm).max(3.0), tint(Color32::from_rgb(120, 80, 40))),
                );
            }
            Kind::Bales { count, pyramid, wrap } => {
                let fill = tint(wrap_colour(*wrap));
                let radius = (0.6 * ppm).max(3.0);
                let n = f32::from(*count);
                for k in 0..*count {
                    let side = (f32::from(k) - (n - 1.0) / 2.0) * 1.25;
                    let height = if *pyramid && n > 1.0 && k % 2 == 1 { 1.0 } else { 0.0 };
                    painter.circle(at(0.0, side, 0.6 + height), radius, fill, ink);
                }
            }
            other => {
                let height = match other {
                    Kind::Lamp => 5.0,
                    Kind::Marker => 1.0,
                    _ => 0.9,
                };
                post(height);
                painter.circle_filled(up(height), (0.12 * ppm).max(2.5), colour);
            }
        }
        // Where the front faces.
        let nose = at(1.6, 0.0, 0.0);
        painter.line_segment([foot, nose], ink);
        painter.circle_filled(nose, 2.0, colour);
        if style.labelled || base.distance(self.view.map_or(base, |v| v.eye)) < LABELLED {
            painter.text(foot + egui::vec2(6.0, 4.0), Align2::LEFT_TOP, name(kind), FontId::proportional(11.0), colour);
        }
    }
}

#[derive(Clone, Copy)]
struct Style {
    colour: Color32,
    labelled: bool,
}
