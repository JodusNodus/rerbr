//! The edit mode's side panel and its overlay over the 3D view, painted with egui.

use super::geo::{self, along};
use super::state::{classes, name, Item};
use super::{bake, Editor, Tool};
use egui::{Align2, Color32, FontId, Painter, Pos2, Shape, Stroke};
use glam::Vec3;
use rbr_stage_edits::{Class, Kind, Plate, Shape as SignShape, Symbol, Wrap};

/// The panel's width, points.
const PANEL: f32 = 290.0;
/// Edits farther than this are not drawn, metres.
const FAR: f32 = 400.0;
/// Edits nearer than this get their name, metres.
const LABELLED: f32 = 60.0;
/// Points on a removal disc's ring.
const RING: usize = 32;
const SELECTED: Color32 = Color32::from_rgb(255, 220, 0);
const REMOVE: Color32 = Color32::from_rgb(230, 40, 40);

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
    ]
}

fn pick<T: Copy + PartialEq + std::fmt::Debug>(ui: &mut egui::Ui, label: &str, value: &mut T, all: &[T]) {
    egui::ComboBox::from_label(label).selected_text(format!("{value:?}")).show_ui(ui, |ui| {
        all.iter().for_each(|&v| _ = ui.selectable_value(value, v, format!("{v:?}")));
    });
}

/// One edit's line in the list.
fn describe(editor: &Editor, item: Item) -> String {
    let edits = &editor.doc.edits;
    match item {
        Item::Prop(i) => {
            let p = &edits.props[i];
            format!("{} {:.1}, {:.1}  {:.0}°", name(&p.kind), p.e, p.n, p.yaw)
        }
        Item::Remove(i) => {
            let r = &edits.remove[i];
            format!("remove {} r{:.1}  {:.1}, {:.1}", classes(&r.what), r.r, r.e, r.n)
        }
    }
}

impl Editor {
    /// Paints the panel and the overlay for the frame (the window's and the screenshot's `--edit`).
    pub fn paint(&mut self, ctx: &egui::Context) {
        self.scale = ctx.pixels_per_point();
        // A panel in a root ui of its own layer, over the overlay's: an area would hide itself for its first, sizing pass, and a
        // screenshot draws one pass only.
        let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::unique("edit panel layer"));
        let root = egui::UiBuilder::new().layer_id(layer).max_rect(ctx.content_rect());
        let mut ui = egui::Ui::new(ctx.clone(), egui::Id::unique("edit root"), root);
        let panel = egui::Panel::left(egui::IdSalt::new("edit panel"))
            .exact_size(PANEL)
            .resizable(false)
            .show(&mut ui, |ui| self.panel(ui));
        self.panel = panel.response.rect;
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("edit overlay")));
        self.overlay(&painter);
    }

    fn panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Edit stage");
        let [e0, n0] = self.frame.origin;
        ui.label(format!("{}  origin {e0:.0}, {n0:.0}", self.stage));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tool, Tool::Select, "Select");
            ui.selectable_value(&mut self.tool, Tool::Prop, "Place prop");
            ui.selectable_value(&mut self.tool, Tool::Disc, "Remove disc");
        });
        match self.tool {
            Tool::Select => _ = ui.label("Click a marker; drag moves it; Delete removes; Q/E turn 15°."),
            Tool::Prop => self.prop_options(ui),
            Tool::Disc => {
                ui.add(egui::Slider::new(&mut self.disc_radius, 0.5..=20.0).text("radius m"));
                for (class, label) in [
                    (Class::Trees, "trees"),
                    (Class::Shrubs, "shrubs"),
                    (Class::Grass, "grass"),
                    (Class::Props, "props"),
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
        ui.separator();
        ui.label(format!("Edits ({})", self.doc.items().count()));
        let items: Vec<Item> = self.doc.items().collect();
        let mut chosen = None;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 18.0, items.len(), |ui, rows| {
            for &item in &items[rows] {
                let text = describe(self, item);
                if ui.selectable_label(self.selected == Some(item), text).clicked() {
                    chosen = Some(item);
                }
            }
        });
        if let Some(item) = chosen {
            self.show(item);
        }
    }

    fn prop_options(&mut self, ui: &mut egui::Ui) {
        let current = std::mem::discriminant(&self.kind);
        egui::ComboBox::from_label("kind").selected_text(name(&self.kind)).show_ui(ui, |ui| {
            for kind in kinds() {
                if ui.selectable_label(std::mem::discriminant(&kind) == current, name(&kind)).clicked() {
                    self.kind = kind;
                }
            }
        });
        match &mut self.kind {
            Kind::Sign { shape, plate, symbol } => {
                pick(ui, "shape", shape, &[SignShape::Warning, SignShape::Diamond, SignShape::Round, SignShape::Rect]);
                pick(ui, "plate", plate, &[Plate::White, Plate::Blue, Plate::Yellow]);
                pick(ui, "symbol", symbol, &[Symbol::Bar, Symbol::Bend, Symbol::None]);
            }
            Kind::Chevron { right } => {
                ui.checkbox(right, "arrow to the right");
            }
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
        let items: Vec<Item> = self.doc.items().collect();
        for item in items {
            let selected = self.selected == Some(item);
            let Some(at) = self.anchor(item) else { continue };
            if at.distance(view.eye) > FAR {
                continue;
            }
            match item {
                Item::Prop(i) => {
                    let prop = self.doc.edits.props[i].clone();
                    let style = Style { colour: if selected { SELECTED } else { Color32::WHITE }, labelled: selected };
                    self.draw_prop(painter, &prop.kind, at, prop.yaw, style);
                }
                Item::Remove(i) => {
                    let disc = self.doc.edits.remove[i].clone();
                    self.draw_disc(
                        painter,
                        (disc.e, disc.n),
                        disc.r,
                        &disc.what,
                        if selected { SELECTED } else { REMOVE },
                    );
                }
            }
        }
        let Some(hit) = self.hover.filter(|_| self.pointer.is_some()) else { return };
        match self.tool {
            Tool::Prop => {
                let yaw = geo::heading(hit, view.eye) + self.yaw_offset;
                let style = Style { colour: Color32::from_white_alpha(120), labelled: true };
                self.draw_prop(painter, &self.kind.clone(), hit, yaw, style);
            }
            Tool::Disc => {
                let (e, n) = self.frame.map_of(hit);
                let colour = REMOVE.gamma_multiply(0.6);
                self.draw_disc(painter, (e, n), self.disc_radius, &self.disc_classes.clone(), colour);
            }
            Tool::Select => {}
        }
    }

    fn screen(&self, p: Vec3) -> Option<(Pos2, f32)> {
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

    fn draw_prop(&mut self, painter: &Painter, kind: &Kind, base: Vec3, yaw: f64, style: Style) {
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
