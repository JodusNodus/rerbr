//! What every page of the pause menu is made of, ours: a [`Sheet`] of rows down the left side, so that the car stays in
//! view, and how the keys, the gamepad, the wheel and the pointer move through it ([`Page`]). Up and Down pick a row,
//! Left and Right change its value, the select presses a button or switches, the back leaves; the pointer picks the row
//! under it and a click acts on it, or takes a slider, which follows it until let go. The keys named at the bottom are
//! those of the [`Device`] used last. The stage result's buttons ([`super::results`]) and the race's message boxes
//! ([`super::retire`]) share the look.

use super::stock::{ACCENT, LAMP_ON};
use crate::fonts::{medium, mono, regular, semibold};
use egui::text::{LayoutJob, TextWrapping};
use egui::{Align2, Color32, Context, FontId, Mesh, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};
use rbr_input::nav::Nav;
use rbr_lang::t;

/// The panels' fill, that of the one down the left side, which lies over parts of the HUD, and what dims the paused
/// game behind the first page.
pub const PANEL: Color32 = Color32::from_rgba_premultiplied(10, 11, 14, 232);
const DOCKED: Color32 = Color32::from_rgba_premultiplied(11, 12, 15, 248);
const VEIL: Color32 = Color32::from_black_alpha(90);
/// The selected row's text and the titles, the other rows', and the captions'.
pub const LIT: Color32 = Color32::from_gray(250);
pub const TEXT: Color32 = Color32::from_gray(205);
pub const DIM: Color32 = Color32::from_gray(150);
const LINE: Color32 = Color32::from_gray(75);
const ROW_LIT: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);
const ROW_DANGER: Color32 = Color32::from_rgba_premultiplied(62, 16, 13, 78);

/// The panel down the left side, its edge fading into the view, and one that floats on it.
const DOCK: f32 = 420.0;
const FADE: f32 = 90.0;
const FLOATING: f32 = 350.0;
/// The rows' distance from the panel's sides, and their texts' from theirs.
const SIDE: f32 = 22.0;
const INSET: f32 = 14.0;
/// Between two groups of rows.
const GAP: f32 = 12.0;
/// A slider's length and its value's width; a choice's, between its arrows.
const SLIDER: f32 = 120.0;
const VALUE: f32 = 62.0;
const CHOICE: f32 = 166.0;

/// What the player used last: the hints name its keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Keys,
    Gamepad,
    Wheel,
}

impl Device {
    /// What selects and what goes back (the arrows and a d-pad look the same).
    fn keys(self) -> [&'static str; 2] {
        match self {
            Device::Keys => [t!("ingame.menu.enter"), t!("ingame.menu.esc")],
            Device::Gamepad => ["A", "B"],
            Device::Wheel => [t!("ingame.menu.gear_up"), t!("ingame.menu.gear_down")],
        }
    }
}

/// A row: its name, what it is, whether it starts a new group, and whether it throws something away.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: String,
    pub control: Control,
    pub gap: bool,
    pub danger: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    /// Does something.
    Button,
    /// Opens a page.
    Page,
    /// Leaves the page.
    Back,
    Switch(bool),
    /// One of several, by name.
    Choice(String),
    Slider(Slider),
}

/// A slider: where it stands (0 to 1), its value's text, where its default is, and whether it fills from there (a value
/// to either side) or from its left end.
#[derive(Debug, Clone, PartialEq)]
pub struct Slider {
    pub share: f32,
    pub value: String,
    pub mark: Option<f32>,
    pub centred: bool,
}

impl Row {
    pub fn new(label: impl Into<String>, control: Control) -> Row {
        Row { label: label.into(), control, gap: false, danger: false }
    }

    /// The last row of a page.
    pub fn back() -> Row {
        Row::new(t!("common.back"), Control::Back)
    }

    /// This row as the first of a group, when `gap`.
    pub fn apart(self, gap: bool) -> Row {
        Row { gap, ..self }
    }
}

/// A page as it stands: what [`paint`] draws, and where the pointer finds it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheet {
    pub title: String,
    /// The text under the title of the menu's first page and its questions, whose rows are larger and start lower.
    pub under: Option<String>,
    /// The time driven and, where the drive says it, the stage's share behind the car.
    pub progress: Option<(String, Option<f32>)>,
    pub rows: Vec<Row>,
    pub selected: usize,
    /// What the selected row does.
    pub help: String,
    /// What the back does, "Back" unless said.
    pub leave: Option<&'static str>,
    /// A small panel on the view, where every part of the HUD can be seen, in place of the whole left side.
    pub floats: bool,
}

/// What a press on the selected row asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Press {
    Move(Nav),
    /// The slider, held from now on.
    Slider,
    /// The name of a row that has a value.
    Label,
}

impl Sheet {
    /// The height over the rows, and a row's.
    fn heights(&self) -> (f32, f32) {
        match (self.under.is_some(), self.floats) {
            (true, _) => (196.0, 40.0),
            (_, true) => (68.0, 32.0),
            _ => (120.0, 32.0),
        }
    }

    /// The height down to the bottom of row `k`.
    fn down_to(&self, k: usize) -> f32 {
        let (head, row) = self.heights();
        head + row * (k + 1) as f32 + GAP * self.rows[..=k].iter().filter(|r| r.gap).count() as f32
    }

    /// The panel on `screen`, from its left edge unless it floats.
    pub fn panel(&self, screen: Rect) -> Rect {
        let inwards = inwards(screen);
        if self.floats {
            let size = Vec2::new(FLOATING, self.down_to(self.rows.len() - 1) + 100.0);
            let at = Pos2::new(screen.min.x + 24.0 + inwards, screen.center().y - size.y / 2.0);
            return Rect::from_min_size(at, size);
        }
        Rect::from_min_size(screen.min, Vec2::new((DOCK + inwards).min(screen.width()), screen.height()))
    }

    /// The panel's part that holds the rows and the texts.
    fn body(&self, screen: Rect) -> Rect {
        let panel = self.panel(screen);
        Rect::from_min_max(Pos2::new(panel.max.x - DOCK.min(panel.width()), panel.min.y), panel.max)
    }

    /// Row `k` on `screen`.
    pub fn place(&self, screen: Rect, k: usize) -> Rect {
        let (panel, bottom) = (self.body(screen), self.down_to(k));
        let down = |y: f32| panel.min.y + y;
        Rect::from_x_y_ranges(
            panel.min.x + SIDE..=panel.max.x - SIDE,
            down(bottom - self.heights().1) + 1.0..=down(bottom) - 1.0,
        )
    }

    /// The row under `pointer`.
    pub fn at(&self, screen: Rect, pointer: Pos2) -> Option<usize> {
        (0..self.rows.len()).find(|&k| self.place(screen, k).contains(pointer))
    }

    /// What a press at `pointer` on row `k` asks for.
    pub fn press(&self, screen: Rect, k: usize, pointer: Pos2) -> Press {
        let place = self.place(screen, k);
        match &self.rows[k].control {
            Control::Button | Control::Page | Control::Back | Control::Switch(_) => Press::Move(Nav::Select),
            Control::Slider(_) if pointer.x >= track(place)[0] - 12.0 => Press::Slider,
            Control::Choice(_) if pointer.x >= place.max.x - INSET - CHOICE => {
                let left = pointer.x < place.max.x - INSET - CHOICE / 2.0;
                Press::Move(if left { Nav::Left } else { Nav::Right })
            }
            Control::Slider(_) | Control::Choice(_) => Press::Label,
        }
    }

    /// How far along the selected row's slider `pointer` is, 0 to 1.
    pub fn share(&self, screen: Rect, pointer: Pos2) -> f32 {
        let [from, to] = track(self.place(screen, self.selected));
        ((pointer.x - from) / (to - from)).clamp(0.0, 1.0)
    }
}

/// How far a page stands in from the left of a `screen` wider than 16:9, a quarter of what it is wider: an ultrawide's
/// edge is far from where the driver looks.
fn inwards(screen: Rect) -> f32 {
    (screen.width() - screen.height() * 16.0 / 9.0).max(0.0) / 4.0
}

/// Fills the whole window, of which `screen` is all or a part (a triple's centre screen, a curved panel's middle).
pub fn veil(painter: &Painter, screen: Rect, colour: Color32) {
    let mut painter = painter.clone();
    painter.set_clip_rect(Rect::EVERYTHING);
    painter.rect_filled(screen.expand2(Vec2::new(2.0 * screen.width(), 0.0)), 0.0, colour);
}

/// A slider's ends in its row's `place`.
fn track(place: Rect) -> [f32; 2] {
    let end = place.max.x - INSET - VALUE;
    [end - SLIDER, end]
}

/// What a move on a page did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// A value changed: show and keep it.
    Changed,
    /// Back to the menu's first page.
    Left,
}

/// A page of the menu: what it shows and what its rows do.
pub trait Page {
    fn sheet(&self) -> Sheet;

    /// Selects row `row` of the sheet.
    fn pick(&mut self, row: usize);

    /// Moves the selected row's value one step to its right (`by` 1) or left (-1), a choice around; whether that changed
    /// it.
    fn turn(&mut self, by: i32) -> bool;

    /// Presses the selected button; whether that changed anything.
    fn act(&mut self) -> bool;

    /// Takes one move.
    fn nav(&mut self, nav: Nav) -> Option<Moved> {
        let Sheet { rows, selected, .. } = self.sheet();
        let changed = match (nav, &rows[selected].control) {
            (Nav::Back, _) | (Nav::Select, Control::Back) => return Some(Moved::Left),
            (Nav::Up | Nav::Down, _) => {
                let by = if nav == Nav::Down { 1 } else { rows.len() - 1 };
                self.pick((selected + by) % rows.len());
                false
            }
            (Nav::Select, Control::Button) => self.act(),
            (Nav::Select, Control::Switch(_) | Control::Choice(_)) => self.turn(1),
            (Nav::Left | Nav::Right, Control::Switch(_) | Control::Choice(_) | Control::Slider(_)) => {
                self.turn(if nav == Nav::Right { 1 } else { -1 })
            }
            _ => false,
        };
        changed.then_some(Moved::Changed)
    }

    /// Steps the selected row's slider as near as it comes to `to`, 0 to 1; whether that moved it.
    fn slide(&mut self, to: f32) -> bool {
        let now = |sheet: Sheet| match &sheet.rows[sheet.selected].control {
            Control::Slider(slider) => slider.share,
            _ => to,
        };
        let start = now(self.sheet());
        let by = if to > start { 1 } else { -1 };
        let mut at = start;
        while (to - at) * by as f32 > 0.0 && self.turn(by) {
            let next = now(self.sheet());
            if (next - to).abs() > (at - to).abs() {
                self.turn(-by);
                break;
            }
            if next == at {
                break;
            }
            at = next;
        }
        at != start
    }
}

/// Draws `sheet` on `screen`, the menus' own ([`Overlay::draw_with`](super::Overlay::draw_with)'s may be a curved
/// panel's middle only); the painter, and what is left of the panel under its help for a page's own drawing.
pub fn paint(ctx: &Context, screen: Rect, sheet: &Sheet, device: Device) -> (Painter, Rect) {
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("menu"));
    let painter = Painter::new(ctx.clone(), layer, Rect::EVERYTHING);
    let tall = sheet.under.is_some();
    if tall {
        veil(&painter, screen, VEIL);
    }
    if sheet.floats {
        painter.rect_filled(sheet.panel(screen), 8.0, PANEL);
    } else {
        dock(&painter, sheet.panel(screen));
    }
    let panel = sheet.body(screen);
    let left = panel.min.x + SIDE + INSET;
    let inner = panel.width() - 2.0 * (SIDE + INSET);
    let at = |y: f32| Pos2::new(left, panel.min.y + y);
    let text = |at: Pos2, align: Align2, text: &str, size: f32, family, colour: Color32| {
        painter.text(at, align, text, FontId::new(size, family), colour)
    };

    // The title, under the HUD's accent.
    let top = if tall { 48.0 } else { sheet.heights().0 - 76.0 };
    if !sheet.floats {
        painter.rect_filled(Rect::from_min_size(at(top), Vec2::new(28.0, 3.0)), 0.0, ACCENT);
        text(at(top + 11.0), Align2::LEFT_TOP, t!("ingame.menu.paused_mark"), 11.0, medium(), DIM);
    }
    let (y, size) = if sheet.floats { (18.0, 20.0) } else { (top + 26.0, 24.0) };
    painter.galley(at(y), line(&painter, &sheet.title, FontId::new(size, semibold()), LIT, inner), LIT);
    if let Some(under) = &sheet.under {
        let under = painter.layout(under.clone(), FontId::new(15.0, regular()), TEXT, inner);
        painter.galley(at(top + 60.0), under, TEXT);
    }
    if let Some((time, share)) = &sheet.progress {
        text(at(top + 90.0), Align2::LEFT_TOP, time, 14.0, mono(), TEXT);
        if let Some(share) = share {
            let percent = t!("ingame.menu.driven", percent = format_args!("{:.0}", share * 100.0));
            text(at(top + 90.0) + Vec2::new(inner, 0.0), Align2::RIGHT_TOP, &percent, 13.0, regular(), DIM);
            let bar = Rect::from_min_size(at(top + 114.0), Vec2::new(inner, 3.0));
            painter.rect_filled(bar, 1.5, LINE);
            let done = Vec2::new(inner * share.clamp(0.0, 1.0), 3.0);
            painter.rect_filled(Rect::from_min_size(bar.min, done), 1.5, ACCENT);
        }
    }

    // The rows, the selection sliding from one to the next.
    let place = sheet.place(screen, sheet.selected);
    let slid = ctx.animate_value_with_time(egui::Id::unique(("menu row", &sheet.title)), place.min.y, 0.08);
    let lit = Rect::from_min_size(Pos2::new(place.min.x, slid), place.size());
    let danger = sheet.rows[sheet.selected].danger;
    painter.rect_filled(lit, 5.0, if danger { ROW_DANGER } else { ROW_LIT });
    let edge = Rect::from_min_size(lit.min + Vec2::new(0.0, 6.0), Vec2::new(3.0, lit.height() - 12.0));
    painter.rect_filled(edge, 1.5, if danger { LAMP_ON } else { ACCENT });
    for (k, row) in sheet.rows.iter().enumerate() {
        let (place, lit) = (sheet.place(screen, k), k == sheet.selected);
        let colour = if lit { LIT } else { TEXT };
        let name = place.left_center() + Vec2::new(INSET, 0.0);
        text(name, Align2::LEFT_CENTER, &row.label, if tall { 18.0 } else { 15.0 }, medium(), colour);
        control(&painter, place, &row.control, lit);
    }

    let help = painter.layout(sheet.help.clone(), FontId::new(13.5, regular()), TEXT, inner);
    let bottom = sheet.down_to(sheet.rows.len() - 1);
    let rest = at(bottom + 14.0);
    let used = if sheet.help.is_empty() { 0.0 } else { help.size().y + 16.0 };
    painter.galley(rest, help, TEXT);

    let foot = panel.max.y - if sheet.floats { 24.0 } else { 36.0 };
    let [select, back] = device.keys();
    let mut hints: Vec<(&[&str], &str)> = vec![(&["↑", "↓"], t!("ingame.menu.choose"))];
    let (change, select, back) = ((&["←", "→"] as &[&str], t!("ingame.menu.change")), [select], [back]);
    match sheet.rows[sheet.selected].control {
        Control::Choice(_) | Control::Slider(_) => hints.push(change),
        Control::Switch(_) => hints.push((&select, t!("ingame.menu.switch"))),
        Control::Button | Control::Page | Control::Back => hints.push((&select, t!("ingame.menu.select"))),
    }
    hints.push((&back, sheet.leave.unwrap_or(t!("common.back"))));
    self::hints(&painter, Pos2::new(left, foot), false, &hints);
    (painter, Rect::from_min_max(rest + Vec2::new(0.0, used), Pos2::new(left + inner, foot - 20.0)))
}

/// The panel down the left side: dark, its right edge fading into the view.
fn dock(painter: &Painter, panel: Rect) {
    painter.rect_filled(panel, 0.0, DOCKED);
    let (from, to) = (panel.max.x, panel.max.x + FADE);
    let mut mesh = Mesh::default();
    for (x, colour) in [(from, DOCKED), (to, Color32::TRANSPARENT)] {
        mesh.colored_vertex(Pos2::new(x, panel.min.y), colour);
        mesh.colored_vertex(Pos2::new(x, panel.max.y), colour);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(mesh);
}

/// `text` on one line, cut with "…" at `width`.
fn line(painter: &Painter, text: &str, font: FontId, colour: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, colour);
    job.wrap = TextWrapping::truncate_at_width(width);
    painter.layout_job(job)
}

/// A row's value at its right side.
fn control(painter: &Painter, place: Rect, control: &Control, lit: bool) {
    let colour = if lit { LIT } else { TEXT };
    let right = place.right_center() - Vec2::new(INSET, 0.0);
    let faint = if lit { LIT } else { LINE };
    match control {
        Control::Button | Control::Back => {}
        Control::Page => chevron(painter, right - Vec2::new(4.0, 0.0), 1.0, faint),
        Control::Switch(on) => {
            let pill = Rect::from_center_size(right - Vec2::new(17.0, 0.0), Vec2::new(34.0, 18.0));
            painter.rect_filled(pill, 9.0, if *on { ACCENT } else { LINE });
            let knob = pill.center() + Vec2::new(if *on { 8.0 } else { -8.0 }, 0.0);
            painter.circle_filled(knob, 6.5, if *on { Color32::from_gray(20) } else { TEXT });
            let word = if *on { t!("common.on") } else { t!("common.off") };
            let at = right - Vec2::new(44.0, 0.0);
            painter.text(at, Align2::RIGHT_CENTER, word, FontId::new(14.0, regular()), if lit { TEXT } else { DIM });
        }
        Control::Choice(name) => {
            chevron(painter, right - Vec2::new(4.0, 0.0), 1.0, faint);
            chevron(painter, right - Vec2::new(CHOICE - 4.0, 0.0), -1.0, faint);
            let middle = right - Vec2::new(CHOICE / 2.0, 0.0);
            painter.text(middle, Align2::CENTER_CENTER, name, FontId::new(15.0, regular()), colour);
        }
        Control::Slider(Slider { share, value, mark, centred }) => {
            let [from, to] = track(place);
            let at = |share: f32| Pos2::new(from + (to - from) * share.clamp(0.0, 1.0), place.center().y);
            painter.line_segment([at(0.0), at(1.0)], Stroke::new(3.0, LINE));
            if let Some(mark) = mark {
                let notch = Vec2::new(0.0, 6.0);
                painter.line_segment([at(*mark) - notch, at(*mark) + notch], Stroke::new(1.5, DIM));
            }
            let start = mark.filter(|_| *centred).unwrap_or(0.0);
            painter.line_segment([at(start), at(*share)], Stroke::new(3.0, if lit { ACCENT } else { DIM }));
            painter.circle_filled(at(*share), 6.5, colour);
            painter.text(right, Align2::RIGHT_CENTER, value, FontId::new(13.0, mono()), colour);
        }
    }
}

/// An arrow head at `at` to the right (`way` 1) or the left (-1).
fn chevron(painter: &Painter, at: Pos2, way: f32, colour: Color32) {
    let tail = |y: f32| at + Vec2::new(-2.5 * way, y);
    let points = vec![tail(-5.0), at + Vec2::new(2.5 * way, 0.0), tail(5.0)];
    painter.add(egui::Shape::line(points, Stroke::new(1.8, colour)));
}

/// What the keys do, each as a key cap and a word: from `at`, or on a panel centred on it.
pub fn hints(painter: &Painter, at: Pos2, centred: bool, hints: &[(&[&str], &str)]) {
    const HEIGHT: f32 = 19.0;
    let laid: Vec<_> = hints
        .iter()
        .flat_map(|(keys, word)| keys.iter().map(|key| (*key, true)).chain([(*word, false)]))
        .map(|(text, key)| {
            let (font, colour) =
                if key { (FontId::new(12.0, medium()), TEXT) } else { (FontId::new(13.0, regular()), DIM) };
            let galley = painter.layout_no_wrap(text.to_owned(), font, colour);
            let wide = if key { (galley.size().x + 12.0).max(HEIGHT) } else { galley.size().x };
            (galley, key, wide, if key { 5.0 } else { 16.0 })
        })
        .collect();
    let width = laid.iter().map(|(_, _, wide, after)| wide + after).sum::<f32>() - 16.0;
    let mut x = if centred { at.x - width / 2.0 } else { at.x };
    if centred {
        painter.rect_filled(Rect::from_center_size(at, Vec2::new(width + 28.0, HEIGHT + 12.0)), 5.0, PANEL);
    }
    for (galley, key, wide, after) in laid {
        let place = Rect::from_min_size(Pos2::new(x, at.y - HEIGHT / 2.0), Vec2::new(wide, HEIGHT));
        if key {
            painter.rect(place, 4.0, Color32::from_white_alpha(12), Stroke::new(1.0, LINE), StrokeKind::Inside);
        }
        painter.galley(place.center() - galley.size() / 2.0, galley, TEXT);
        x += wide + after;
    }
}

/// The select's and the back's hints as [`hints`] takes them, with Left and Right between `choices` buttons.
pub fn button_hints(painter: &Painter, at: Pos2, device: Device, choices: usize, back: &str) {
    let [select, leave] = device.keys();
    let (select, leave) = ([select], [leave]);
    let all: [(&[&str], &str); 3] =
        [(&["←", "→"], t!("ingame.menu.choose")), (&select, t!("ingame.menu.select")), (&leave, back)];
    hints(painter, at, true, &all[usize::from(choices < 2)..]);
}

/// A button on the view, `lit` while it is selected.
pub fn button(painter: &Painter, place: Rect, label: &str, lit: bool) {
    painter.rect(
        place,
        5.0,
        if lit { ACCENT } else { PANEL },
        Stroke::new(1.0, if lit { ACCENT } else { LINE }),
        StrokeKind::Inside,
    );
    let colour = if lit { Color32::from_gray(15) } else { TEXT };
    painter.text(place.center(), Align2::CENTER_CENTER, label, FontId::new(17.0, medium()), colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of one of each row: a slider of 20 steps, a switch, a choice, a button and Back.
    struct One {
        steps: i32,
        on: bool,
        choice: i32,
        pressed: usize,
        row: usize,
    }

    impl Page for One {
        fn sheet(&self) -> Sheet {
            let slider = Slider {
                share: self.steps as f32 / 20.0,
                value: self.steps.to_string(),
                mark: Some(0.5),
                centred: false,
            };
            Sheet {
                title: "One".into(),
                rows: vec![
                    Row::new("Slider", Control::Slider(slider)),
                    Row::new("Switch", Control::Switch(self.on)),
                    Row::new("Choice", Control::Choice(self.choice.to_string())),
                    Row::new("Button", Control::Button).apart(true),
                    Row::back(),
                ],
                selected: self.row,
                ..Sheet::default()
            }
        }

        fn pick(&mut self, row: usize) {
            self.row = row;
        }

        fn turn(&mut self, by: i32) -> bool {
            match self.row {
                0 => {
                    let steps = (self.steps + by).clamp(0, 20);
                    std::mem::replace(&mut self.steps, steps) != steps
                }
                1 => {
                    self.on = !self.on;
                    true
                }
                _ => {
                    self.choice += by;
                    true
                }
            }
        }

        fn act(&mut self) -> bool {
            self.pressed += 1;
            true
        }
    }

    fn one() -> One {
        One { steps: 10, on: false, choice: 0, pressed: 0, row: 0 }
    }

    #[test]
    fn the_keys_pick_change_press_and_leave() {
        let mut page = one();
        assert_eq!((page.nav(Nav::Right), page.steps), (Some(Moved::Changed), 11));
        assert_eq!((page.nav(Nav::Select), page.steps), (None, 11), "a slider has nothing to select");
        page.nav(Nav::Down);
        assert_eq!((page.nav(Nav::Select), page.on), (Some(Moved::Changed), true));
        assert_eq!((page.nav(Nav::Left), page.on), (Some(Moved::Changed), false));
        page.nav(Nav::Down);
        page.nav(Nav::Select);
        assert_eq!(
            (page.nav(Nav::Left), page.nav(Nav::Left), page.choice),
            (Some(Moved::Changed), Some(Moved::Changed), -1)
        );
        page.nav(Nav::Down);
        assert_eq!((page.nav(Nav::Left), page.pressed), (None, 0));
        assert_eq!((page.nav(Nav::Select), page.pressed), (Some(Moved::Changed), 1));
        page.nav(Nav::Down);
        assert_eq!(page.nav(Nav::Select), Some(Moved::Left));
        // Around the ends.
        assert_eq!((page.nav(Nav::Down), page.row, page.nav(Nav::Up), page.row), (None, 0, None, 4));
        assert_eq!(page.nav(Nav::Back), Some(Moved::Left));
    }

    #[test]
    fn a_slider_goes_to_the_step_nearest_the_pointer() {
        let mut page = one();
        for (to, steps, moved) in
            [(0.77, 15, true), (0.77, 15, false), (0.02, 0, true), (0.0, 0, false), (1.0, 20, true)]
        {
            assert_eq!((page.slide(to), page.steps), (moved, steps), "{to}");
        }
        page.row = 1;
        assert!(!page.slide(0.3) && !page.on, "only a slider slides");
    }

    /// On a curved panel egui's screen is the HUD's, the middle; the page still draws to the window's edge.
    #[test]
    fn a_page_draws_beside_the_hud_s_part_of_the_screen() {
        let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(1720.0, 720.0));
        let middle = Rect::from_center_size(window.center(), Vec2::new(1280.0, 720.0));
        let ctx = Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        let sheet = Sheet { under: Some(String::new()), ..one().sheet() };
        let mut drawn = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(middle), ..Default::default() };
            let mut output = ctx.run_pass(input, |ctx| {
                paint(ctx, window, &sheet, Device::Keys);
            });
            output.textures_delta.clear();
            drawn = output.shapes;
        }
        let covers =
            |at: Pos2| drawn.iter().any(|s| s.clip_rect.contains(at) && s.shape.visual_bounding_rect().contains(at));
        assert!(covers(window.left_center()) && covers(window.right_center()));
    }

    #[test]
    fn the_pointer_finds_the_rows_and_what_a_press_there_asks() {
        // A spanned triple's centre screen starts away from the left; on an ultrawide the rows do.
        for (at, width) in [(0.0, 1280.0), (1280.0, 960.0), (0.0, 1720.0), (0.0, 2560.0)] {
            let screen = Rect::from_min_size(Pos2::new(at, 0.0), Vec2::new(width, 720.0));
            let mut sheet = one().sheet();
            for floats in [false, true] {
                sheet.floats = floats;
                assert_eq!(sheet.panel(screen).min.x == screen.min.x, !floats);
                for k in 0..sheet.rows.len() {
                    let place = sheet.place(screen, k);
                    assert!(sheet.panel(screen).contains_rect(place));
                    assert_eq!(place.min.x - at, if floats { 46.0 } else { 22.0 } + (width - 1280.0).max(0.0) / 4.0);
                    assert_eq!(sheet.at(screen, place.center()), Some(k));
                    let [left, right] = [place.left_center(), place.right_center()];
                    let press = |x: Pos2, by: f32| sheet.press(screen, k, x + Vec2::new(by, 0.0));
                    match sheet.rows[k].control {
                        Control::Slider(_) => {
                            assert_eq!((press(left, 20.0), press(right, -100.0)), (Press::Label, Press::Slider))
                        }
                        Control::Choice(_) => assert_eq!(
                            (press(left, 20.0), press(right, -CHOICE), press(right, -20.0)),
                            (Press::Label, Press::Move(Nav::Left), Press::Move(Nav::Right))
                        ),
                        _ => assert_eq!(press(left, 20.0), Press::Move(Nav::Select)),
                    }
                }
                let [from, to] = track(sheet.place(screen, 0));
                let share = |x: f32| sheet.share(screen, Pos2::new(x, 0.0));
                assert_eq!((share(from - 50.0), share((from + to) / 2.0), share(to + 50.0)), (0.0, 0.5, 1.0));
                assert_eq!(sheet.at(screen, screen.right_center()), None);
            }
        }
    }
}
