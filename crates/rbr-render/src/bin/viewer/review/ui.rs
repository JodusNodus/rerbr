//! The review's side panel (the list, the file's actions) and the markers over the 3D view, painted with egui.

use super::file::{Comment, STATUSES};
use super::{Mode, Review};
use crate::edit::geo;
use egui::{Align2, Color32, FontId, Stroke};
use glam::Vec3;
use std::path::Path;
use std::time::Instant;

/// The panel's width, points.
const PANEL: f32 = 320.0;
/// How far ahead of the camera a view comment's marker stands, metres.
const AHEAD: f32 = 8.0;
/// The marker's radius, points.
const RADIUS: f32 = 11.0;
const HELP: &str = "Up/Down or wheel 5 m, Shift 50 m, PgUp/PgDn 250 m, Home/End ends, right-drag look, F free fly, N pin the view, click pins the point, Tab hides this panel. Enter or Esc ends typing (Shift+Enter: new line).";

/// The after shot being shown: the comment, its path and the picture.
pub struct After {
    id: u64,
    path: String,
    texture: egui::TextureHandle,
}

fn colour(status: &str) -> Color32 {
    match status {
        "fixed" => Color32::from_rgb(60, 190, 90),
        "wontfix" => Color32::from_rgb(150, 150, 150),
        "question" => Color32::from_rgb(70, 140, 255),
        _ => Color32::from_rgb(235, 60, 50),
    }
}

/// The viewer-world point of a comment's marker: its picked point, else ahead of its camera.
pub fn anchor(c: &Comment) -> Option<Vec3> {
    if let Some([x, y, z]) = c.point {
        return Some(Vec3::new(x as f32, y as f32, z as f32));
    }
    let camera = super::line::parse_camera(&c.camera)?;
    Some(camera.position + camera.forward() * AHEAD)
}

/// A picture of a PNG file, as an egui texture.
fn load_image(ctx: &egui::Context, path: &Path) -> Result<egui::TextureHandle, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().map_err(|e| e.to_string())?;
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("too large")?];
    let info = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgb => buffer[..w * h * 3].chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Rgba => buffer[..w * h * 4].to_vec(),
        other => return Err(format!("{other:?} PNG not shown")),
    };
    let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    Ok(ctx.load_texture(path.display().to_string(), image, egui::TextureOptions::LINEAR))
}

impl Review {
    pub fn paint(&mut self, ctx: &egui::Context) {
        self.scale = ctx.pixels_per_point();
        if std::mem::take(&mut self.blur) {
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
        // A panel in a root ui of its own layer, as the edit mode's: a screenshot draws one pass only.
        let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::unique("review panel layer"));
        let root = egui::UiBuilder::new().layer_id(layer).max_rect(ctx.content_rect());
        let mut ui = egui::Ui::new(ctx.clone(), egui::Id::unique("review root"), root);
        if self.folded {
            self.panel = egui::Rect::NOTHING;
        } else {
            let panel = egui::Panel::left(egui::IdSalt::new("review panel"))
                .exact_size(PANEL)
                .resizable(false)
                .show(&mut ui, |ui| self.panel(ui));
            self.panel = panel.response.rect;
        }
        self.typing = ctx.egui_wants_keyboard_input();
        let painter =
            ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("review markers")));
        self.markers(&painter);
    }

    fn panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Review stage");
        let (start, end) = self.line.range();
        ui.label(format!("{}  build {}", self.stage, super::build_id(&self.folder)));
        ui.label(egui::RichText::new(HELP).size(9.5));
        ui.horizontal(|ui| {
            let mode = if self.mode == Mode::Line { "on the line" } else { "free fly" };
            ui.monospace(format!("s {:.1} of {start:.0}..{end:.0}  {mode}", self.s));
        });
        ui.horizontal(|ui| {
            ui.label("go to s");
            let field = ui.add(egui::TextEdit::singleline(&mut self.go_to).desired_width(70.0));
            let go = ui.button("Go").clicked();
            if go || (field.lost_focus() && !self.go_to.is_empty()) {
                if let Ok(s) = self.go_to.trim().parse::<f64>() {
                    self.mode = Mode::Line;
                    self.go(s);
                    self.go_to.clear();
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Pin view (N)").clicked() {
                self.pin(None, None);
            }
            if ui.button(if self.mode == Mode::Line { "Free fly (F)" } else { "To the line (F)" }).clicked() {
                self.toggle_mode();
            }
            if ui.button("Reload").clicked() {
                self.reload();
            }
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.only_open, true, "open");
            ui.selectable_value(&mut self.only_open, false, "all");
            let open = self.file.comments.iter().filter(|c| c.status == "open").count();
            ui.label(format!("{} comments, {open} open", self.file.comments.len()));
        });
        ui.label(egui::RichText::new(&self.status).size(9.5).weak());
        ui.separator();
        self.list(ui);
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        let mut jump = None;
        let mut edited = false;
        let ctx = ui.ctx().clone();
        let folder = self.path.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut after = self.after.take();
        egui::ScrollArea::vertical().id_salt("review list").auto_shrink([false, false]).show(ui, |ui| {
            for c in &mut self.file.comments {
                if self.only_open && c.status != "open" {
                    continue;
                }
                let id = c.id;
                let selected = self.selected == Some(id);
                ui.horizontal(|ui| {
                    let label = egui::RichText::new(format!("#{id}")).color(colour(&c.status)).strong();
                    if ui.selectable_label(selected, label).clicked() {
                        jump = Some(id);
                    }
                    ui.monospace(format!("s {:.0}", c.s));
                    let mut status = c.status.clone();
                    egui::ComboBox::from_id_salt(("status", id)).width(76.0).selected_text(&status).show_ui(ui, |ui| {
                        for s in STATUSES {
                            ui.selectable_value(&mut status, s.to_owned(), s);
                        }
                    });
                    if status != c.status {
                        self.pending.status.insert(id, status.clone());
                        c.status = status;
                        edited = true;
                    }
                    if c.after.is_some() {
                        let shown = after.as_ref().is_some_and(|a| a.id == id);
                        if ui.selectable_label(shown, "after").clicked() {
                            after = match (shown, &c.after) {
                                (false, Some(rel)) => load_image(&ctx, &folder.join(rel))
                                    .map(|texture| After { id, path: rel.clone(), texture })
                                    .map_err(|e| self.status = e)
                                    .ok(),
                                _ => None,
                            };
                        }
                    }
                });
                let mut text = c.text.clone();
                let field = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(2).desired_width(f32::INFINITY));
                if self.focus == Some(id) {
                    field.request_focus();
                    field.scroll_to_me(Some(egui::Align::Center));
                    self.focus = None;
                }
                if field.changed() {
                    c.text = text;
                    self.pending.text.insert(id);
                    edited = true;
                }
                if field.gained_focus() {
                    self.selected = Some(id);
                }
                if let Some(reply) = c.reply.as_deref().filter(|r| !r.is_empty()) {
                    ui.label(egui::RichText::new(format!("reply: {reply}")).italics().color(Color32::LIGHT_GREEN));
                }
                if let Some(a) = after.as_mut().filter(|a| a.id == id) {
                    // The shot shown again when the comment's `after` path changed under it.
                    if c.after.as_deref() != Some(a.path.as_str()) {
                        after = None;
                    } else {
                        let width = ui.available_width();
                        let size =
                            egui::vec2(width, width * a.texture.size_vec2().y / a.texture.size_vec2().x.max(1.0));
                        ui.image(egui::load::SizedTexture::new(a.texture.id(), size));
                    }
                }
                ui.separator();
            }
        });
        self.after = after;
        if edited {
            self.changed_at = Some(Instant::now());
        }
        if let Some(id) = jump {
            self.jump(id);
        }
    }

    /// The numbered pins in the scene, coloured by status.
    fn markers(&self, painter: &egui::Painter) {
        let Some(view) = self.view else { return };
        for c in &self.file.comments {
            let Some(at) = anchor(c) else { continue };
            let Some((p, depth)) = geo::project(view.view_projection, view.size, at) else { continue };
            if !(0.5..=3000.0).contains(&depth) {
                continue;
            }
            let centre = egui::pos2(p.x, p.y);
            let selected = self.selected == Some(c.id);
            let ring = if selected { Color32::from_rgb(255, 220, 0) } else { Color32::WHITE };
            painter.circle(
                centre,
                RADIUS,
                colour(&c.status).gamma_multiply(0.85),
                Stroke::new(if selected { 3.0 } else { 1.5 }, ring),
            );
            painter.text(centre, Align2::CENTER_CENTER, c.id.to_string(), FontId::proportional(11.0), Color32::WHITE);
        }
    }
}
