//! The review mode (`viewer STAGE --review FILE`): a driver's-eye walk along a track-maker stage's driveline, with
//! comments pinned on what looks wrong, into a JSON review file ([`file`]) whose shots sit beside it. The parent agent
//! reads the comments, fixes the stage and sets the comments' status, `after` and `reply` in the file, which the viewer
//! reloads. Presentation only: it reads the stage's collision mesh and writes the review file and its screenshots,
//! never the stage, the physics state or the edits file.
//!
//! [`line`] is the rail (the driveline's camera and the `--camera` strings), [`file`] the comments' file, [`ui`] the
//! panel and the markers. This module holds the state, the pointer and key handling the window forwards (`window/review.rs`),
//! the camera each frame, the pins and the saves.

mod file;
pub mod line;
mod ui;

use crate::args::Args;
use crate::edit::{geo, load_probe};
use file::{Comment, Pending, Ray, ReviewFile};
use glam::{Mat4, Vec2, Vec3};
use line::Line;
use rbr_formats::data::Data;
use rbr_render::camera::FreeFly;
use rbr_render::renderer::Renderer;
use rbr_render::stage_probe::StageProbe;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use winit::keyboard::KeyCode;

/// How long after the last text change the file is written.
const AUTOSAVE: Duration = Duration::from_millis(600);
/// How often the file's time on disk is looked at.
const WATCH: Duration = Duration::from_millis(500);
/// How near, in points, a click must be to a marker to pick it.
const PICK_RADIUS: f32 = 14.0;
/// The metres a wheel line, an arrow key, Shift and an arrow key, and Page Up move along the line.
const STEP: f64 = 5.0;
const FAST: f64 = 50.0;
const PAGE: f64 = 250.0;
/// The size of a comment's shot.
const SHOT: (u32, u32) = (1280, 720);
/// The field of view the review starts with (degrees), as `shots.py`.
pub const FOV: f32 = 75.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// On the driveline, 1.2 m up.
    Line,
    /// The free camera.
    Free,
}

/// The camera of the frame last drawn, for picking and the markers.
#[derive(Clone, Copy, Debug)]
struct View {
    view_projection: Mat4,
    /// The image's size in the overlay's points.
    size: Vec2,
}

pub struct Review {
    path: PathBuf,
    /// The track folder (`tm-build.json`, `driveline.ini`) and its name.
    folder: PathBuf,
    stage: String,
    line: Line,
    file: ReviewFile,
    pending: Pending,
    /// The file's time when last read or written, when it was last looked at, and when text last changed.
    mtime: Option<SystemTime>,
    watched: Option<Instant>,
    changed_at: Option<Instant>,
    probe: Option<Arc<StageProbe>>,
    mode: Mode,
    /// The full stage's route distance of the camera (in free mode the nearest line point's).
    s: f64,
    go_to: String,
    only_open: bool,
    /// Horizontal field of view, degrees.
    fov: f64,
    view: Option<View>,
    /// The camera of the last frame, and one the next frame takes.
    cam: FreeFly,
    next_cam: Option<FreeFly>,
    pointer: Option<Vec2>,
    panel: egui::Rect,
    hover: Option<Vec3>,
    events: Vec<egui::Event>,
    scale: f32,
    folded: bool,
    /// A text field has the keyboard; Enter or Escape asks it to let go.
    typing: bool,
    blur: bool,
    /// The comment whose text takes the keyboard next, the one selected in the list, and those to shoot.
    focus: Option<u64>,
    selected: Option<u64>,
    shots: Vec<u64>,
    status: String,
    after: Option<ui::After>,
}

/// The build a stage folder is at: the first 12 hex digits of the SHA-256 of `tm-build.json` and `driveline.ini`.
pub fn build_id(folder: &Path) -> String {
    let mut hash = Sha256::new();
    for name in ["tm-build.json", "driveline.ini"] {
        hash.update(std::fs::read(folder.join(name)).unwrap_or_default());
    }
    hash.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect()
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn round(v: f32, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (f64::from(v) * k).round() / k
}

impl Review {
    /// The review of the stage `args.stage` (a track folder's `track-1_M`) into the file `args.review`.
    pub fn open(args: &Args, data: &Data) -> Result<Option<Review>, String> {
        let Some(path) = &args.review else { return Ok(None) };
        let stage =
            args.stage.as_deref().ok_or("--review needs a stage: viewer <track folder>/track-1_M --review FILE")?;
        let folder = Path::new(stage)
            .parent()
            .filter(|p| p.is_dir())
            .ok_or_else(|| format!("--review: {stage} is not inside a track folder (give <track folder>/track-1_M)"))?;
        let line = Line::load(folder)?;
        let file = if path.exists() { ReviewFile::load(path)? } else { ReviewFile::default() };
        let probe = load_probe(data, stage).map(Arc::new);
        if probe.is_none() {
            eprintln!("viewer: --review: no collision for {stage}; points cannot be picked");
        }
        let name = folder.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let mut review = Review::new(path.clone(), folder.to_owned(), name, line, file, probe);
        review.fov = round(args.fov.to_degrees(), 3);
        if let Some(camera) = args.camera {
            review.mode = Mode::Free;
            review.next_cam = Some(camera);
        }
        review.mtime = mtime(path);
        review.status = format!("{} comments in {}", review.file.comments.len(), path.display());
        Ok(Some(review))
    }

    pub fn new(
        path: PathBuf,
        folder: PathBuf,
        stage: String,
        line: Line,
        file: ReviewFile,
        probe: Option<Arc<StageProbe>>,
    ) -> Review {
        let s = line.range().0;
        let cam = line.pose(s);
        Review {
            path,
            folder,
            stage,
            line,
            file,
            pending: Pending::default(),
            mtime: None,
            watched: None,
            changed_at: None,
            probe,
            mode: Mode::Line,
            s,
            go_to: String::new(),
            only_open: false,
            fov: f64::from(FOV),
            view: None,
            cam,
            next_cam: Some(cam),
            pointer: None,
            panel: egui::Rect::NOTHING,
            hover: None,
            events: Vec::new(),
            scale: 1.0,
            folded: false,
            typing: false,
            blur: false,
            focus: None,
            selected: None,
            shots: Vec::new(),
            status: String::new(),
            after: None,
        }
    }

    /// The camera for this frame: a jump's or a step's pose, else the free camera's; on the line, its position.
    pub fn drive(&mut self, camera: &mut FreeFly) {
        if let Some(next) = self.next_cam.take() {
            *camera = next;
        }
        match self.mode {
            Mode::Line => camera.position = self.line.pose(self.s).position,
            Mode::Free => self.s = self.line.nearest(camera.position),
        }
        self.cam = *camera;
    }

    /// The frame's camera, then the pointer's pick and the file's upkeep.
    pub fn frame(&mut self, view_projection: Mat4, size: Vec2, now: Instant) {
        self.set_view(view_projection, size);
        self.update(now);
    }

    pub fn set_view(&mut self, view_projection: Mat4, size: Vec2) {
        self.view = Some(View { view_projection, size });
    }

    pub fn take_events(&mut self) -> Vec<egui::Event> {
        std::mem::take(&mut self.events)
    }

    fn over_panel(&self) -> bool {
        self.pointer.is_some_and(|p| self.panel.contains(egui::pos2(p.x, p.y)))
    }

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

    /// The wheel: the panel's list scrolls, else the camera moves along the line (5 m a line, 50 with Shift).
    pub fn scrolled(&mut self, lines: Vec2, shift: bool) {
        if self.over_panel() {
            let (unit, modifiers) = (egui::MouseWheelUnit::Line, egui::Modifiers::NONE);
            let (phase, source) = (egui::TouchPhase::Move, egui::MouseWheelSource::Unknown);
            let delta = egui::vec2(lines.x, lines.y);
            self.events.push(egui::Event::MouseWheel { unit, delta, phase, source, modifiers });
        } else {
            let step = if shift { FAST } else { STEP };
            self.walk(f64::from(lines.y) * step);
        }
    }

    /// The left button: the panel's, or a pin on the stage (a marker's click selects its comment instead).
    pub fn left_button(&mut self, pressed: bool) {
        let Some(at) = self.pointer else { return };
        let over = self.over_panel();
        if over || !pressed {
            let button = egui::PointerButton::Primary;
            let pos = egui::pos2(at.x, at.y);
            self.events.push(egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE });
        }
        if !pressed || over {
            return;
        }
        if let Some(id) = self.nearest(at) {
            self.selected = Some(id);
            self.focus = Some(id);
            return;
        }
        let ray = self.view.and_then(|v| geo::ray(v.view_projection, geo::ndc(at, v.size)));
        self.pin(self.hover, ray);
    }

    /// Moves `delta` metres along the line (nothing in free mode), looking along it again.
    fn walk(&mut self, delta: f64) {
        if self.mode == Mode::Line {
            self.go(self.line.step(self.s, delta));
        }
    }

    fn go(&mut self, s: f64) {
        self.s = self.line.clamp(s);
        self.next_cam = Some(self.line.pose(self.s));
    }

    /// A key, down or up (`repeat`: held), with the text it types. Whether the review took it (releases never).
    pub fn key(&mut self, code: KeyCode, pressed: bool, repeat: bool, shift: bool, text: Option<&str>) -> bool {
        if self.typing {
            return self.type_key(code, pressed, repeat, shift, text) && pressed;
        }
        if !pressed {
            return false;
        }
        let (small, big) = (if shift { FAST } else { STEP }, PAGE);
        let (start, end) = self.line.range();
        match code {
            KeyCode::ArrowUp => self.walk(small),
            KeyCode::ArrowDown => self.walk(-small),
            KeyCode::PageUp => self.walk(big),
            KeyCode::PageDown => self.walk(-big),
            KeyCode::Home if self.mode == Mode::Line => self.go(start),
            KeyCode::End if self.mode == Mode::Line => self.go(end),
            KeyCode::Tab if !repeat => self.folded = !self.folded,
            KeyCode::KeyF if !repeat => self.toggle_mode(),
            KeyCode::KeyN if !repeat => self.pin(None, None),
            _ => return false,
        }
        true
    }

    /// A key while a text field has the keyboard: its text, the editing keys, Enter (Shift+Enter a new line) and Escape end it.
    fn type_key(&mut self, code: KeyCode, pressed: bool, repeat: bool, shift: bool, text: Option<&str>) -> bool {
        let modifiers = egui::Modifiers { shift, ..Default::default() };
        let named = |key| egui::Event::Key { key, physical_key: Some(key), pressed, repeat, modifiers };
        let key = match code {
            KeyCode::Backspace => Some(egui::Key::Backspace),
            KeyCode::Delete => Some(egui::Key::Delete),
            KeyCode::ArrowLeft => Some(egui::Key::ArrowLeft),
            KeyCode::ArrowRight => Some(egui::Key::ArrowRight),
            KeyCode::ArrowUp => Some(egui::Key::ArrowUp),
            KeyCode::ArrowDown => Some(egui::Key::ArrowDown),
            KeyCode::Home => Some(egui::Key::Home),
            KeyCode::End => Some(egui::Key::End),
            KeyCode::Enter | KeyCode::NumpadEnter if shift => Some(egui::Key::Enter),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape => {
                self.blur |= pressed;
                None
            }
            _ => None,
        };
        self.events.extend(key.map(named));
        let text = text.filter(|t| key.is_none() && !t.is_empty() && !t.chars().any(char::is_control));
        if let Some(text) = text.filter(|_| pressed) {
            self.events.push(egui::Event::Text(text.to_owned()));
        }
        // Shift, Ctrl and the rest are the window's.
        key.is_some() || text.is_some() || matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape)
    }

    fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            Mode::Line => Mode::Free,
            Mode::Free => {
                self.go(self.s);
                Mode::Line
            }
        };
    }

    /// The marker of a comment nearest the point `at` (points), within the picking radius.
    fn nearest(&self, at: Vec2) -> Option<u64> {
        let view = self.view?;
        self.file
            .comments
            .iter()
            .filter_map(|c| {
                let on = geo::project(view.view_projection, view.size, ui::anchor(c)?)?.0;
                let d = on.distance(at);
                (d <= PICK_RADIUS).then_some((c.id, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// Pins the current view: a comment with the camera, `point` and `ray` (a click's), saved now with its shot to
    /// be taken on the next frame; its text field takes the keyboard.
    fn pin(&mut self, point: Option<Vec3>, ray: Option<(Vec3, Vec3)>) {
        let id = self.file.next_id();
        let triple = |v: Vec3| [round(v.x, 3), round(v.y, 3), round(v.z, 3)];
        let comment = Comment {
            id,
            created: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
            stage: self.stage.clone(),
            build: build_id(&self.folder),
            s: (self.s * 10.0).round() / 10.0,
            camera: line::camera_string(&self.cam),
            fov: self.fov,
            point: point.map(triple),
            ray: ray.map(|(origin, direction)| Ray {
                origin: triple(origin),
                direction: direction.to_array().map(|v| round(v, 5)),
            }),
            status: file::STATUSES[0].to_owned(),
            screenshot: format!("review/{id:04}.png"),
            ..Default::default()
        };
        self.file.comments.push(comment);
        self.pending.text.insert(id);
        self.shots.push(id);
        self.selected = Some(id);
        self.focus = Some(id);
        self.save();
    }

    /// Flies the camera to the comment's, on the line if it was taken there.
    fn jump(&mut self, id: u64) {
        let Some(c) = self.file.comments.iter().find(|c| c.id == id) else { return };
        let Some(camera) = line::parse_camera(&c.camera) else { return };
        let on_line = self.line.pose(c.s).position.distance(camera.position) < 0.05;
        self.mode = if on_line { Mode::Line } else { Mode::Free };
        self.s = self.line.clamp(c.s);
        self.next_cam = Some(camera);
        self.selected = Some(id);
    }

    /// Reads the file again, keeping the user's unwritten changes.
    fn reload(&mut self) {
        if !self.path.exists() {
            return;
        }
        match ReviewFile::load(&self.path) {
            Ok(disk) => {
                self.file.merge(disk, &self.pending);
                self.file.version = file::VERSION;
                self.mtime = mtime(&self.path);
                self.status = format!("loaded {} comments", self.file.comments.len());
            }
            Err(e) => self.status = format!("not loaded: {e}"),
        }
    }

    /// Writes the file, after taking in what changed on disk since.
    fn save(&mut self) {
        if mtime(&self.path) != self.mtime && self.path.exists() {
            self.reload();
        }
        match self.file.save(&self.path) {
            Ok(()) => {
                self.pending = Pending::default();
                self.mtime = mtime(&self.path);
                self.status = format!("saved {}", self.path.display());
            }
            Err(e) => self.status = format!("not saved: {e}"),
        }
        self.changed_at = None;
    }

    /// Each frame, after the view is set: the ground under the pointer, the autosave, the file's changes on disk.
    pub fn update(&mut self, now: Instant) {
        self.hover = None;
        if let (Some(view), Some(at), Some(probe)) = (self.view, self.pointer, &self.probe) {
            if !self.over_panel() {
                self.hover = geo::pick(probe, view.view_projection, geo::ndc(at, view.size));
            }
        }
        if self.changed_at.is_some_and(|t| now.duration_since(t) >= AUTOSAVE) {
            self.save();
        }
        if self.watched.is_none_or(|t| now.duration_since(t) >= WATCH) {
            self.watched = Some(now);
            if mtime(&self.path) != self.mtime && self.path.exists() {
                self.reload();
            }
        }
    }

    /// The scripted seam (`--review-pin`, with `--screenshot`): each spec pins at line position S (looking along the
    /// line; `@X,Y` picks the ground at that pixel of the 1280x720 view; `=TEXT` is its text), or sets the text of
    /// comment `#ID=TEXT`; the shots are taken at once.
    pub fn script(&mut self, specs: &[String], renderer: &mut Renderer, format: wgpu::TextureFormat) {
        for spec in specs {
            let (head, text) = spec.split_once('=').map_or((spec.as_str(), None), |(h, t)| (h, Some(t)));
            if let Some(id) = head.strip_prefix('#').and_then(|id| id.parse::<u64>().ok()) {
                if let Some(c) = self.file.comments.iter_mut().find(|c| c.id == id) {
                    c.text = text.unwrap_or_default().to_owned();
                    self.pending.text.insert(id);
                    self.save();
                }
                continue;
            }
            let (s, pixel) = head.split_once('@').map_or((head, None), |(s, p)| (s, Some(p)));
            let Ok(s) = s.parse::<f64>() else {
                eprintln!("viewer: --review-pin {spec}: needs S[@X,Y][=TEXT]");
                continue;
            };
            let pixel = pixel
                .and_then(|p| p.split_once(','))
                .and_then(|(x, y)| Some(Vec2::new(x.parse().ok()?, y.parse().ok()?)));
            self.mode = Mode::Line;
            self.s = self.line.clamp(s);
            self.cam = self.line.pose(self.s);
            let size = Vec2::new(SHOT.0 as f32, SHOT.1 as f32);
            let view_projection = self.cam.lens(self.fov.to_radians() as f32).view_projection(size.x / size.y);
            let ground = pixel
                .zip(self.probe.as_ref())
                .and_then(|(p, probe)| geo::pick(probe, view_projection, geo::ndc(p, size)));
            let ray = pixel.and_then(|p| geo::ray(view_projection, geo::ndc(p, size)));
            self.pin(ground, ray);
            if let (Some(text), Some(c)) = (text, self.file.comments.last_mut()) {
                c.text = text.to_owned();
                self.save();
            }
            self.capture(renderer, format);
        }
    }

    /// Takes the shots of the pinned comments from their cameras at 1280x720, without the panel and the markers, on the
    /// window's renderer (before the frame draws). `format` is the window's colour format.
    pub fn capture(&mut self, renderer: &mut Renderer, format: wgpu::TextureFormat) {
        for id in std::mem::take(&mut self.shots) {
            let Some(c) = self.file.comments.iter().find(|c| c.id == id) else { continue };
            let Some(camera) = line::parse_camera(&c.camera) else { continue };
            let path = self.path.with_file_name(&c.screenshot);
            let aspect = SHOT.0 as f32 / SHOT.1 as f32;
            let views = camera.lens(c.fov.to_radians() as f32).views(None, aspect);
            let frame_view = rbr_render::renderer::FrameView { views: &views, index: 0, first: true, at: None };
            let result = renderer.render_offscreen_view(SHOT, frame_view, |_, _| {});
            self.status = match result {
                Ok((_, pixels)) => match write_png(&path, SHOT, &pixels, format) {
                    Ok(()) => format!("shot {}", c.screenshot),
                    Err(e) => format!("shot {}: {e}", c.screenshot),
                },
                Err(e) => format!("shot {}: {e:?}", c.screenshot),
            };
        }
    }
}

/// An 8-bit RGB PNG of `pixels` (four bytes each, in the order of `format`), written under its folder.
fn write_png(
    path: &Path,
    (width, height): (u32, u32),
    pixels: &[u8],
    format: wgpu::TextureFormat,
) -> Result<(), String> {
    use wgpu::TextureFormat as F;
    let order = match format {
        F::Rgba8Unorm | F::Rgba8UnormSrgb => [0, 1, 2],
        F::Bgra8Unorm | F::Bgra8UnormSrgb => [2, 1, 0],
        other => return Err(format!("colour format {other:?} not saved")),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = pixels.chunks_exact(4).flat_map(|p| order.map(|i| p[i])).collect();
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&rgb).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
