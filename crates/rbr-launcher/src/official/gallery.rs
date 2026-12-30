//! The published packs as the player sees them: the cards of Get more cars and Get more stages, and of the first start,
//! where they are picked; a pack's own view with its pictures; and the sidebar's notices of updates and of packs
//! published since the player last looked.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Duration;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Modifiers, Rect, RichText, Sense, Vec2};
use rbr_lang::t;

use super::catalogue::{self, Entry, Picture, LIST, NEW, READING};
use super::{Kind, Manifest};
use crate::content::{kind::car, Outcome};
use crate::get_page::GetMore;
use crate::gvrc;
use crate::job::{Progress, Report};
use crate::kit::{self, line};
use crate::theme::{medium, mono, white, ACCENT, BUTTON, INPUT, LINE_MODAL, MODAL, PANEL, TEXT, TEXT_2, TEXT_3, WARN};
use crate::Form;

/// The most packs a sidebar card names.
const CARD_LINES: usize = 3;
/// The least width of a gallery's card, the gap between them and the height of a card's text.
const CARD: f32 = 270.0;
const GAP: f32 = 12.0;
const CARD_TEXT: f32 = 112.0;

/// The pack open in its own view, and which of its pictures.
pub struct View {
    id: String,
    at: usize,
}

#[derive(Clone)]
enum Shown {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

/// The pictures asked for, by hash: whole, or at half size for a card.
static PICTURES: Mutex<BTreeMap<(String, bool), Shown>> = Mutex::new(BTreeMap::new());

/// `picture` as it is now; it is read on a thread of its own the first time.
fn shown(ctx: &egui::Context, home: PathBuf, picture: &Picture, whole: bool) -> Shown {
    let key = (picture.sha256.clone(), whole);
    let mut pictures = PICTURES.lock().unwrap();
    if let Some(shown) = pictures.get(&key) {
        return shown.clone();
    }
    pictures.insert(key.clone(), Shown::Loading);
    let (ctx, picture) = (ctx.clone(), picture.clone());
    std::thread::spawn(move || {
        let shown = match load(&ctx, &home, &picture, whole) {
            Ok(texture) => Shown::Ready(texture),
            Err(e) => {
                eprintln!("launcher: {e}");
                Shown::Failed
            }
        };
        // Its view may have closed since.
        if let Some(entry) = PICTURES.lock().unwrap().get_mut(&key) {
            *entry = shown;
        }
        ctx.request_repaint();
    });
    Shown::Loading
}

fn load(ctx: &egui::Context, home: &Path, picture: &Picture, whole: bool) -> Result<egui::TextureHandle, String> {
    let bytes = catalogue::picture(home, picture)?;
    let mut image = rbr_image::decode_image(&bytes).ok_or_else(|| format!("{}: not a picture", picture.url))?;
    if !whole {
        image = rbr_image::half(image.0, image.1, &image.2);
    }
    let (width, height, rgba) = image;
    let image = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
    Ok(ctx.load_texture(&picture.sha256, image, egui::TextureOptions::LINEAR))
}

/// `picture` in `rect`, or the space it will take.
fn paint(ui: &egui::Ui, home: PathBuf, picture: Option<&Picture>, whole: bool, rect: Rect, radius: CornerRadius) {
    ui.painter().rect_filled(rect, radius, INPUT);
    let none = |text: &str| {
        let font = egui::FontId::proportional(12.0);
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, font, TEXT_3);
    };
    match picture.map(|picture| shown(ui.ctx(), home, picture, whole)) {
        Some(Shown::Ready(texture)) => {
            egui::Image::new(&texture).corner_radius(radius).paint_at(ui, rect);
        }
        Some(Shown::Loading) => none(t!("official.loading")),
        Some(Shown::Failed) => none(t!("official.picture_failed")),
        None => none(t!("official.no_picture")),
    }
}

/// `bytes` for a button: `83 MB`, `1.1 GB`.
pub fn size_text(bytes: u64) -> String {
    match bytes {
        0..1_000_000_000 => format!("{} MB", bytes.div_ceil(1_000_000)),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

/// `text` on at most `lines` lines.
fn clipped(ui: &mut egui::Ui, text: &str, lines: usize) {
    let mut job = LayoutJob::simple(text.to_owned(), egui::FontId::proportional(12.0), TEXT_2, ui.available_width());
    job.wrap = TextWrapping { max_width: ui.available_width(), max_rows: lines, ..Default::default() };
    ui.add(egui::Label::new(job));
}

/// Whether `entry` can be downloaded: this ReRBR plays it, and the installed version is older, if there is one.
fn gettable(entry: &Entry, here: Option<&Manifest>) -> bool {
    entry.pack.needs().is_none() && here.is_none_or(|here| entry.pack.newer_than(here))
}

/// Download or Update with the size, or that it is installed. Whether it was pressed. One that needs a newer ReRBR has
/// Update ReRBR instead.
fn action(ui: &mut egui::Ui, entry: &Entry, here: Option<&Manifest>, idle: bool) -> bool {
    if here.is_some_and(|here| !entry.pack.newer_than(here)) {
        ui.label(RichText::new(format!("✔ {}", t!("official.installed"))).size(12.0).color(TEXT_2));
        return false;
    }
    if entry.pack.needs().is_some() {
        if ui.button(t!("official.update_rerbr")).clicked() {
            crate::update::show();
        }
        return false;
    }
    let what = if here.is_some() { t!("official.update") } else { t!("common.download") };
    ui.add_enabled(idle, egui::Button::new(format!("{what} · {}", size_text(entry.size)))).clicked()
}

/// The version, and the installed one when it is another.
fn version(pack: &Manifest, here: Option<&Manifest>) -> String {
    match here {
        Some(here) if here.version == super::COPY_VERSION => format!("{} · {}", pack.version, t!("official.have_copy")),
        Some(here) if here.version != pack.version => {
            format!("{} · {}", pack.version, t!("official.have", version = here.version))
        }
        _ => pack.version.clone(),
    }
}

/// What was pressed on a card: its view, or Download, Update or the pick.
enum Pressed {
    Open,
    Get,
}

/// `text` on `fill` at the top left of a card's picture `rect`.
fn badge(ui: &egui::Ui, rect: Rect, text: &str, fill: Color32) {
    let text = ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::new(11.5, medium()), Color32::WHITE);
    let badge = Rect::from_min_size(rect.min + Vec2::splat(10.0), Vec2::new(text.size().x + 18.0, 20.0));
    ui.painter().rect_filled(badge, 5, fill);
    ui.painter().galley(badge.center() - text.size() / 2.0, text, Color32::WHITE);
}

/// The tick of a card to pick, at the top right of its picture `rect`.
fn tick(ui: &egui::Ui, rect: Rect, on: bool) {
    let c = rect.right_top() + Vec2::new(-22.0, 22.0);
    let (fill, edge) = if on { (ACCENT, Color32::WHITE) } else { (Color32::from_black_alpha(110), white(170)) };
    ui.painter().circle(c, 11.0, fill, (1.5, edge));
    if on {
        let points = vec![c + Vec2::new(-4.5, 0.0), c + Vec2::new(-1.0, 3.5), c + Vec2::new(5.0, -3.5)];
        ui.painter().add(egui::Shape::line(points, egui::Stroke::new(2.0, Color32::WHITE)));
    }
}

/// A pack's card in `rect`: its first picture, name, version and what it is, and Download or Update. One to pick has its
/// tick and size instead; a click anywhere on it picks it, but for Pictures. One that needs a newer ReRBR is dimmed and
/// says so.
fn card(
    ui: &mut egui::Ui,
    home: PathBuf,
    rect: Rect,
    entry: &Entry,
    here: Option<&Manifest>,
    look: Look,
) -> Option<Pressed> {
    let (pack, mut pressed) = (&entry.pack, None);
    let picture = Rect::from_min_size(rect.min, Vec2::new(rect.width(), (rect.width() * 9.0 / 16.0).round()));
    let open = ui.interact(rect, ui.scope_id().with(("pack card", &pack.id)), Sense::click());
    let open = open.on_hover_cursor(egui::CursorIcon::PointingHand);
    let needs = pack.needs();
    let picked = look.picked.filter(|_| gettable(entry, here));
    if open.clicked() {
        pressed = Some(if picked.is_some() { Pressed::Get } else { Pressed::Open });
    }
    let edge = if open.hovered() || picked == Some(true) { ACCENT } else { LINE_MODAL };
    ui.painter().rect(rect, 8, PANEL, line(edge), egui::StrokeKind::Inside);
    let inside = Rect::from_min_max(picture.min + Vec2::splat(1.0), picture.max - Vec2::new(1.0, 0.0));
    let corners = CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 };
    paint(ui, home, entry.pictures.first(), false, inside, corners);
    if let Some(version) = needs {
        ui.painter().rect_filled(inside, corners, Color32::from_black_alpha(150));
        badge(ui, picture, &t!("official.needs", version = version), BUTTON);
    }
    if let Some(on) = picked {
        tick(ui, picture, on);
    }
    if look.new {
        badge(ui, picture, t!("official.new"), ACCENT);
    }
    let text = Rect::from_min_max(picture.left_bottom(), rect.max).shrink2(Vec2::new(12.0, 10.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(text), |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let color = if needs.is_some() { TEXT_2 } else { TEXT };
        ui.add(egui::Label::new(RichText::new(&pack.name).family(medium()).color(color)).truncate().selectable(false));
        clipped(ui, &pack.about, 2);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.horizontal(|ui| {
                let left = match (picked, here, pack.kind) {
                    (None, ..) => version(pack, here),
                    (_, Some(_), _) => format!("{} · {}", t!("official.update"), size_text(entry.size)),
                    (_, _, Kind::Car) => format!("{} · {}", t!("common.car"), size_text(entry.size)),
                    (_, _, Kind::Stage) => format!("{} · {}", t!("common.stage"), size_text(entry.size)),
                };
                ui.add(egui::Label::new(RichText::new(left).font(mono(11.5)).color(TEXT_3)).truncate());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| match picked {
                    Some(_) if kit::link(ui, t!("official.pictures")).clicked() => pressed = Some(Pressed::Open),
                    None if action(ui, entry, here, look.idle) => pressed = Some(Pressed::Get),
                    _ => {}
                });
            });
        });
    });
    pressed
}

#[derive(Clone, Copy)]
struct Look {
    new: bool,
    idle: bool,
    /// For picking: whether it is picked.
    picked: Option<bool>,
}

/// For `--screenshot`: a fixed list, its long stage new.
pub fn screenshot() {
    let entry = |kind, id: &str, name: &str, about: &str, size, credits: &[&str]| Entry {
        pack: Manifest {
            id: id.into(),
            kind,
            name: name.into(),
            about: about.into(),
            version: "1.1.0".into(),
            folder: id.into(),
            driving: 1,
            min_rerbr: "0.1.0".into(),
            licence: "GPL-3.0-or-later".into(),
            credits: credits.iter().map(|c| (*c).to_owned()).collect(),
        },
        url: String::new(),
        size,
        sha256: String::new(),
        pictures: Vec::new(),
    };
    let golf = "Front-wheel drive, 1987. Tarmac, gravel and snow setups";
    let mut later = entry(Kind::Car, "later", "A car for a newer ReRBR", "Rear-wheel drive, 1983", 86_000_000, &[]);
    later.pack.min_rerbr = "99.0.0".into();
    *LIST.lock().unwrap() = Some(Ok(vec![
        entry(Kind::Car, "vw-golf-ii-gti-16v-gra", "VW Golf II GTI 16V Group A", golf, 82_998_280, &[]),
        entry(Kind::Stage, "playground", "Playground", "Free roam on gravel and tarmac", 144_901_504, &["A", "B"]),
        entry(Kind::Stage, "long", "A long stage", "19 km of tarmac", 1_053_000_000, &["A"]),
        later,
    ]));
    *NEW.lock().unwrap() = vec!["long".into()];
}

impl Form {
    /// The published packs; without them, that the list is being read, or why it was not and Try again.
    fn listed(&self, ui: &mut egui::Ui) -> Option<Vec<Entry>> {
        let list = LIST.lock().unwrap().clone();
        match list {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(t!("official.reading")).color(TEXT_2));
                });
                ui.ctx().request_repaint_after(Duration::from_millis(300));
                None
            }
            Some(Err(e)) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("⚠ {e}")).color(WARN));
                    if kit::link(ui, t!("common.try_again")).clicked() {
                        *LIST.lock().unwrap() = None;
                        PICTURES.lock().unwrap().retain(|_, shown| !matches!(shown, Shown::Failed));
                        catalogue::read(self.here());
                    }
                });
                None
            }
            Some(Ok(entries)) => Some(entries),
        }
    }

    /// The published packs of `kind` as cards, the new ones first, those that need a newer ReRBR last.
    pub fn gallery_ui(&mut self, ui: &mut egui::Ui, kind: Kind) {
        let Some(mut entries) = self.listed(ui) else { return };
        entries.retain(|e| e.pack.kind == kind);
        entries.sort_by_key(|e| (e.pack.needs().is_some(), !self.is_new(e)));
        match self.cards_ui(ui, &entries, None) {
            Some((Pressed::Open, entry)) => self.pack_view = Some(View { id: entry.pack.id.clone(), at: 0 }),
            Some((Pressed::Get, entry)) => self.get_packs(vec![entry.clone()]),
            None => {}
        }
    }

    /// The first start's cards: every published pack to pick from, those it picks itself first, the cars before the
    /// stages, those that need a newer ReRBR last.
    pub fn pick_packs_ui(&mut self, ui: &mut egui::Ui) {
        let Some(mut entries) = self.listed(ui) else { return };
        entries.sort_by_key(|e| (e.pack.needs().is_some(), !catalogue::starter(&e.pack), e.pack.kind == Kind::Stage));
        let picked = self.picked_packs();
        match self.cards_ui(ui, &entries, Some(&picked)) {
            Some((Pressed::Open, entry)) => self.pack_view = Some(View { id: entry.pack.id.clone(), at: 0 }),
            Some((Pressed::Get, entry)) => self.pick_pack(&entry.pack.id),
            None => {}
        }
    }

    /// The packs picked ([`Page::picks`]): until the player changes it, the [`catalogue::starter`] ones not here, or here in
    /// an older version.
    pub fn picked_packs(&self) -> Vec<Entry> {
        let picked = |e: &&Entry| match &self.picked_packs {
            Some(ids) => ids.contains(&e.pack.id),
            None => catalogue::starter(&e.pack) && gettable(e, self.packs.iter().find(|m| m.id == e.pack.id)),
        };
        match &*LIST.lock().unwrap() {
            Some(Ok(list)) => list.iter().filter(picked).cloned().collect(),
            _ => Vec::new(),
        }
    }

    /// Picks the pack `id`, or drops it when it is picked.
    fn pick_pack(&mut self, id: &str) {
        let mut ids: Vec<String> = self.picked_packs().into_iter().map(|e| e.pack.id).collect();
        match ids.iter().position(|i| i == id) {
            Some(at) => _ = ids.remove(at),
            None => ids.push(id.to_owned()),
        }
        self.picked_packs = Some(ids);
    }

    fn is_new(&self, entry: &Entry) -> bool {
        let id = &entry.pack.id;
        NEW.lock().unwrap().contains(id) && !self.packs.iter().any(|m| m.id == *id)
    }

    /// `entries` as cards, as many beside each other as fit; with `picked`, to pick instead of to download. The one
    /// pressed.
    fn cards_ui<'a>(
        &self,
        ui: &mut egui::Ui,
        entries: &'a [Entry],
        picked: Option<&[Entry]>,
    ) -> Option<(Pressed, &'a Entry)> {
        let idle = !self.content.busy() && self.child.is_none();
        let across = ((ui.available_width() + GAP) / (CARD + GAP)).floor().max(1.0);
        let width = ((ui.available_width() + GAP) / across - GAP).floor();
        let size = Vec2::new(width, (width * 9.0 / 16.0).round() + CARD_TEXT);
        let mut pressed = None;
        for cards in entries.chunks(across as usize) {
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size.y), Sense::hover());
            // A picture is read once its card is scrolled to.
            if ui.is_rect_visible(row) {
                for (k, entry) in cards.iter().enumerate() {
                    let rect = Rect::from_min_size(row.min + Vec2::new(k as f32 * (width + GAP), 0.0), size);
                    let here = self.packs.iter().find(|m| m.id == entry.pack.id);
                    let picked = picked.map(|p| p.contains(entry));
                    // Where they are picked all are offered as new.
                    let look = Look { new: picked.is_none() && self.is_new(entry), idle, picked };
                    pressed = card(ui, self.here(), rect, entry, here, look).map(|p| (p, entry)).or(pressed);
                }
            }
            ui.add_space(GAP);
        }
        pressed
    }

    /// A pack's own view over the gallery, when open: its pictures one at a time, large, what it is, its licence and
    /// credits, and Download or Update.
    pub fn pack_view_modal(&mut self, ctx: &egui::Context) {
        let Some(View { id, mut at }) = self.pack_view.take() else { return };
        let entry = match &*LIST.lock().unwrap() {
            Some(Ok(list)) => list.iter().find(|e| e.pack.id == id).cloned(),
            _ => None,
        };
        let Some(entry) = entry else { return };
        let (pack, count) = (&entry.pack, entry.pictures.len());
        let here = self.packs.iter().find(|m| m.id == id);
        let idle = !self.content.busy() && self.child.is_none();
        let pick = (self.page.picks() && gettable(&entry, here)).then(|| self.picked_packs().contains(&entry));
        let (mut close, mut wanted, mut step) = (false, false, 0);
        ctx.input_mut(|i| {
            step += i32::from(i.consume_key(Modifiers::NONE, Key::ArrowRight));
            step -= i32::from(i.consume_key(Modifiers::NONE, Key::ArrowLeft));
        });
        let window = ctx.content_rect().size();
        let width = (window.x - 80.0).min((window.y - 220.0) * 16.0 / 9.0).clamp(480.0, 1280.0).round();
        let frame = Frame::new().fill(MODAL).stroke(line(LINE_MODAL)).corner_radius(12);
        let modal = egui::Modal::new(egui::Id::unique("pack view")).backdrop_color(crate::theme::BACKDROP).frame(frame);
        let response = modal.show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, (width * 9.0 / 16.0).round()), Sense::hover());
            let top = CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 };
            paint(ui, self.here(), entry.pictures.get(at), true, rect, top);
            if count > 1 {
                for (forward, x) in [(-1, rect.left() + 32.0), (1, rect.right() - 32.0)] {
                    step += forward * i32::from(arrow(ui, egui::pos2(x, rect.center().y), forward));
                }
                for k in 0..count {
                    let x = rect.center().x + (k as f32 - (count - 1) as f32 / 2.0) * 14.0;
                    let color = if k == at { Color32::WHITE } else { Color32::from_white_alpha(90) };
                    ui.painter().circle_filled(egui::pos2(x, rect.bottom() - 14.0), 3.5, color);
                }
            }
            Frame::new().inner_margin(Margin::symmetric(20, 14)).show(ui, |ui| {
                ui.set_width(width - 40.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&pack.name).size(16.0).family(medium()).color(TEXT));
                    ui.label(RichText::new(version(pack, here)).font(mono(11.5)).color(TEXT_3));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.button(t!("common.close")).clicked();
                        wanted = match pick {
                            Some(true) => ui.button(format!("✔ {}", t!("official.picked"))).clicked(),
                            Some(false) => ui.button(t!("official.pick")).clicked(),
                            None => action(ui, &entry, here, idle),
                        };
                    });
                });
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(&pack.about).color(TEXT_2)).wrap());
                ui.add_space(4.0);
                let licence = match pack.credits.len() {
                    0 => pack.licence.clone(),
                    n => format!("{} · {}", pack.licence, t!("official.credits", count = n)),
                };
                let licence = ui.label(RichText::new(licence).size(11.5).color(TEXT_3));
                if !pack.credits.is_empty() {
                    licence.on_hover_text(pack.credits.join("\n"));
                }
            });
        });
        if close || (wanted && pick.is_none()) || response.should_close() {
            PICTURES.lock().unwrap().retain(|(_, whole), _| !whole);
        } else {
            at = (at as i32 + step).rem_euclid(count.max(1) as i32) as usize;
            self.pack_view = Some(View { id, at });
        }
        match pick {
            _ if !wanted => {}
            Some(_) => self.pick_pack(&entry.pack.id),
            None => self.get_packs(vec![entry]),
        }
    }

    /// Downloads and installs `entries` in one run, one after the other, until it is cancelled.
    fn get_packs(&mut self, entries: Vec<Entry>) {
        self.get_all(entries, Vec::new());
    }

    /// Downloads what is picked on the first start, the packs and gvrc.de's cars.
    pub fn get_picked(&mut self) {
        let (packs, (cars, _)) = (self.picked_packs(), self.picked_cars());
        self.clear_picked();
        self.get_all(packs, cars);
    }

    pub fn clear_picked(&mut self) {
        self.picked_packs = Some(Vec::new());
        self.clear_picked_cars();
    }

    /// Downloads and installs `packs`, then gvrc.de's `cars`, in one run, until it is cancelled.
    fn get_all(&mut self, packs: Vec<Entry>, cars: Vec<gvrc::Entry>) {
        let (home, cars_dir) = (self.here(), self.cars_dir());
        self.start_run(move |report, cancel| {
            let all = packs.len() + cars.len();
            let get = |(k, entry): (usize, &Entry)| {
                let nth = |pack: &str| match all {
                    0 | 1 => pack.to_owned(),
                    _ => t!("official.nth", pack = pack, n = k + 1, total = all),
                };
                let report: Report<'_> = &|p| report(&Progress { subject: nth(&p.subject), ..p.clone() });
                catalogue::get(&home, entry, report, cancel)
            };
            let going = |_: &(usize, &Entry)| !cancel.load(Ordering::Relaxed);
            let mut done: Vec<Outcome> = packs.iter().enumerate().take_while(going).map(get).collect();
            if !cars.is_empty() && !cancel.load(Ordering::Relaxed) {
                let added = gvrc::download_cars(&cars_dir, &cars, report, cancel);
                done.extend(car::outcomes(added, cars.iter().map(|c| c.name.clone())));
            }
            done
        });
    }

    /// The Get more modal over `what` closed: its packs have been seen.
    pub fn gallery_closed(&mut self, what: GetMore) {
        self.pack_view = None;
        match what {
            GetMore::Cars => catalogue::seen(&self.here(), Some(Kind::Car)),
            GetMore::Stages => catalogue::seen(&self.here(), Some(Kind::Stage)),
            GetMore::Skins | GetMore::Codrivers => {}
        }
    }

    /// The sidebar's notices: the installed packs with a newer version, with a button that updates them all, and the
    /// packs published since the player last looked.
    pub fn pack_notices_ui(&mut self, ui: &mut egui::Ui) {
        // The window wakes to show them when the read ends.
        if READING.load(Ordering::Relaxed) {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        let (updates, new) = match &*LIST.lock().unwrap() {
            Some(Ok(list)) => {
                let new = NEW.lock().unwrap();
                let there = |e: &&Entry| self.packs.iter().any(|m| m.id == e.pack.id);
                let new = list.iter().filter(|e| new.contains(&e.pack.id) && !there(e));
                (catalogue::updates(list, &self.packs), new.cloned().collect::<Vec<_>>())
            }
            _ => return,
        };
        // The updates go while a run is going, whose progress line shows instead.
        let updating = !updates.is_empty() && !self.content.busy();
        if updating {
            self.updates_card(ui, updates);
        }
        if !new.is_empty() {
            self.new_card(ui, &new, updating);
        }
    }

    fn updates_card(&mut self, ui: &mut egui::Ui, updates: Vec<Entry>) {
        let (title, button) = match updates.len() {
            1 => (t!("official.update_available").to_owned(), t!("official.update")),
            n => (t!("official.updates_available", count = n), t!("official.update_all")),
        };
        let size = size_text(updates.iter().map(|e| e.size).sum());
        let card = Frame::new().fill(ACCENT.gamma_multiply(0.16)).corner_radius(8).inner_margin(10);
        let clicked = card.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(title).family(medium()).color(TEXT));
            names(ui, updates.iter().map(|e| format!("{} {}", e.pack.name, e.pack.version)));
            ui.add_space(4.0);
            let button =
                egui::Button::new(RichText::new(format!("{button} · {size}")).color(Color32::WHITE)).fill(ACCENT);
            // Sized by the ui, which centres the label.
            ui.add_enabled_ui(self.child.is_none(), |ui| ui.add_sized([ui.available_width(), 28.0], button))
                .inner
                .on_disabled_hover_text(t!("common.close_drive_first"))
                .clicked()
        });
        if clicked.inner {
            self.get_packs(updates);
        }
    }

    /// The `new` packs, with Show and a ×; without their names when the update card is above it (`under`), for a low
    /// window's sake.
    fn new_card(&mut self, ui: &mut egui::Ui, new: &[Entry], under: bool) {
        let of = |kind| new.iter().any(|e| e.pack.kind == kind);
        let (title, what) = match (of(Kind::Car), of(Kind::Stage)) {
            (true, false) if new.len() == 1 => (t!("official.new_car"), GetMore::Cars),
            (true, false) => (t!("official.new_cars"), GetMore::Cars),
            (true, true) => (t!("official.new_both"), GetMore::Cars),
            _ if new.len() == 1 => (t!("official.new_stage"), GetMore::Stages),
            _ => (t!("official.new_stages"), GetMore::Stages),
        };
        let (mut show, mut close) = (false, false);
        Frame::new().fill(white(10)).corner_radius(8).inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).family(medium()).color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = kit::close_button(ui, t!("official.dismiss"));
                });
            });
            if under {
                show = kit::link(ui, t!("official.show")).clicked();
            } else {
                names(ui, new.iter().map(|e| e.pack.name.clone()));
                ui.add_space(4.0);
                show = ui.add_sized([ui.available_width(), 28.0], egui::Button::new(t!("official.show"))).clicked();
            }
        });
        if show {
            self.open_get_more(what);
        }
        if close {
            catalogue::seen(&self.here(), None);
        }
    }
}

/// A sidebar card's lines: the first [`CARD_LINES`] names, and how many more.
fn names(ui: &mut egui::Ui, names: impl ExactSizeIterator<Item = String>) {
    let more = names.len().saturating_sub(CARD_LINES);
    for name in names.take(CARD_LINES) {
        ui.add(egui::Label::new(RichText::new(name).size(12.0).color(TEXT_2)).wrap());
    }
    if more > 0 {
        ui.label(RichText::new(t!("content.and_more", count = more)).size(12.0).color(TEXT_2));
    }
}

/// A round arrow button over a picture, pointing on (1) or back (-1).
fn arrow(ui: &mut egui::Ui, centre: egui::Pos2, forward: i32) -> bool {
    let rect = Rect::from_center_size(centre, Vec2::splat(36.0));
    let response = ui.interact(rect, ui.scope_id().with(("picture arrow", forward)), Sense::click());
    let fill = if response.hovered() { 210 } else { 140 };
    ui.painter().circle_filled(centre, 18.0, Color32::from_black_alpha(fill));
    let (x, tip) = (4.0 * forward as f32, centre + Vec2::new(2.0 * forward as f32 + 2.0 * forward as f32, 0.0));
    for y in [-7.0, 7.0] {
        ui.painter().line_segment([egui::pos2(centre.x - x / 1.3, centre.y + y), tip], (2.0, Color32::WHITE));
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
