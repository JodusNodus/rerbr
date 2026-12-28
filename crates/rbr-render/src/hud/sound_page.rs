//! The pause menu's Sound page, ours (`crate::hud::pause`): a slider for each of the player's volumes
//! (`rbr_sound::volumes`), in percent of our balance, Reset, what the player listens on ([`Listening`]) and Done, with
//! what the selected one does under them. Up and Down pick a row, Left and Right move its slider by [`STEP`] or change
//! the listening, the select acts on the rows without a slider, and the back returns to the menu's first page; the pointer sets a slider where it is pressed and drags it. While the page is
//! open the last seconds of the drive play over and over (`rbr_sound::Player::audition`), so every change is heard at
//! once; it is kept for the next drives.

use super::camera_page::Moved;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};
use rbr_input::nav::Nav;
use rbr_sound::mixer::Listening;
use rbr_sound::volumes::{Lever, Volumes, MOST, STEP};

const PANEL: Color32 = Color32::from_rgba_premultiplied(10, 10, 12, 220);
const TEXT: Color32 = Color32::from_gray(235);
const HINT: Color32 = Color32::from_gray(160);
const SELECTED: Color32 = Color32::from_rgb(200, 60, 40);
const TRACK: Color32 = Color32::from_gray(70);
const WIDTH: f32 = 520.0;
const ROW: f32 = 30.0;
/// The panel over the rows (its title) and under them (the help and the hints).
const HEAD: f32 = 44.0;
const FOOT: f32 = 74.0;
/// The sliders' ends, from the panel's left side.
const BAR: [f32; 2] = [210.0, 430.0];

/// Where the pointer went down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// On a slider: it holds it.
    Slider,
    /// On a row without one: as the select.
    Select,
    Off,
}

/// The page: the volumes, what the player listens on, the selected row (the levers, then [`RESET`] and on) and the
/// slider the pointer holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundPage {
    pub volumes: Volumes,
    pub listening: Listening,
    row: usize,
    held: bool,
}

const RESET: usize = Lever::ALL.len();
const LISTENING: usize = RESET + 1;
const DONE: usize = LISTENING + 1;
const ROWS: usize = DONE + 1;

impl SoundPage {
    pub fn new(volumes: Volumes, listening: Listening) -> SoundPage {
        SoundPage { volumes, listening, ..SoundPage::default() }
    }

    /// Takes one move.
    pub fn nav(&mut self, nav: Nav) -> Option<Moved> {
        let before = (self.volumes, self.listening);
        match (nav, self.row) {
            (Nav::Up, _) => self.row = (self.row + ROWS - 1) % ROWS,
            (Nav::Down, _) => self.row = (self.row + 1) % ROWS,
            (Nav::Back, _) | (Nav::Select, DONE) => return Some(Moved::Left),
            (Nav::Select, RESET) => self.volumes = Volumes::default(),
            (Nav::Left | Nav::Right | Nav::Select, LISTENING) => {
                self.listening = match self.listening {
                    Listening::Speakers => Listening::Headphones,
                    Listening::Headphones => Listening::Speakers,
                }
            }
            (Nav::Left | Nav::Right, row) => {
                if let Some(&lever) = Lever::ALL.get(row) {
                    // To the next whole step, from wherever a file put it.
                    let percent = self.volumes.percent(lever);
                    let steps = if nav == Nav::Right { percent / STEP + 1 } else { (percent - 1).div_euclid(STEP) };
                    self.volumes.set_percent(lever, steps * STEP);
                }
            }
            _ => {}
        }
        ((self.volumes, self.listening) != before).then_some(Moved::Changed)
    }

    /// The pointer goes down at `pointer`: it picks the row there, and takes hold of its slider.
    pub fn press(&mut self, screen: Rect, pointer: Pos2) -> Press {
        let panel = panel(screen);
        let Some(row) = (0..ROWS).find(|&k| line(panel, k).contains(pointer)) else { return Press::Off };
        self.row = row;
        if row >= RESET {
            return Press::Select;
        }
        self.held = pointer.x >= panel.min.x + BAR[0] - 10.0;
        self.drag(screen, pointer);
        Press::Slider
    }

    /// The held slider follows the pointer; whether that changed it.
    pub fn drag(&mut self, screen: Rect, pointer: Pos2) -> bool {
        let Some(&lever) = Lever::ALL.get(self.row).filter(|_| self.held) else { return false };
        let before = self.volumes;
        let share = (pointer.x - panel(screen).min.x - BAR[0]) / (BAR[1] - BAR[0]);
        self.volumes.set_percent(lever, (share * (MOST / STEP) as f32).round() as i32 * STEP);
        self.volumes != before
    }

    pub fn release(&mut self) {
        self.held = false;
    }
}

/// The page's panel at the bottom of `screen`.
fn panel(screen: Rect) -> Rect {
    let size = Vec2::new(WIDTH, HEAD + ROW * ROWS as f32 + FOOT);
    Rect::from_min_size(Pos2::new(screen.center().x - WIDTH / 2.0, screen.max.y - size.y - 16.0), size)
}

/// Row `k`'s line on `panel`.
fn line(panel: Rect, k: usize) -> Rect {
    Rect::from_min_size(panel.min + Vec2::new(20.0, HEAD + ROW * k as f32), Vec2::new(WIDTH - 40.0, ROW - 4.0))
}

/// What the selected row does, in one line.
fn help(page: &SoundPage) -> &'static str {
    match (page.row, page.listening) {
        (RESET, _) => "Every volume back to 100 %, the game's own balance.",
        (LISTENING, Listening::Speakers) => "The car around you, left and right. For headphones too if you prefer it.",
        (LISTENING, Listening::Headphones) => "The car all around you. Turn off the headset's own surround sound.",
        (row, _) => Lever::ALL.get(row).map_or("Back to the menu.", |lever| lever.covers()),
    }
}

/// Draws the page at the bottom of the screen, over the undimmed view.
pub fn paint(ctx: &egui::Context, page: &SoundPage) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("sound page")));
    let panel = panel(ctx.content_rect());
    painter.rect_filled(panel, 8.0, PANEL);
    let middle = panel.center().x;
    let title = Pos2::new(middle, panel.min.y + 10.0);
    painter.text(title, Align2::CENTER_TOP, "Sound", FontId::proportional(18.0), TEXT);
    let font = FontId::proportional(16.0);
    for k in 0..ROWS {
        let line = line(panel, k);
        if k == page.row {
            painter.rect_filled(line, 4.0, SELECTED);
        }
        let name = match Lever::ALL.get(k) {
            Some(lever) => lever.name(),
            None if k == RESET => "Reset to 100 %",
            None if k == LISTENING => "Listening on",
            None => "Done",
        };
        painter.text(line.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, name, font.clone(), TEXT);
        let value = match Lever::ALL.get(k) {
            Some(&lever) => {
                let percent = page.volumes.percent(lever);
                slider(&painter, panel.min.x, line.center().y, percent);
                Some(if percent == 0 { "Off".to_owned() } else { format!("{percent} %") })
            }
            None if k != LISTENING => None,
            None if k == page.row => Some(format!("<  {}  >", page.listening.label())),
            None => Some(page.listening.label().to_owned()),
        };
        if let Some(text) = value {
            painter.text(line.right_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, text, font.clone(), TEXT);
        }
    }
    let foot = panel.max.y - FOOT;
    let help = painter.layout(help(page).into(), FontId::proportional(13.0), TEXT, WIDTH - 40.0);
    painter.galley(Pos2::new(panel.min.x + 28.0, foot + 2.0), help, TEXT);
    let hints = [
        "You hear the last seconds of your drive over and over",
        "Up/Down choose    Left/Right or drag change    Esc back",
    ];
    for (hint, up) in hints.into_iter().zip([24.0, 8.0]) {
        let at = Pos2::new(middle, panel.max.y - up);
        painter.text(at, Align2::CENTER_BOTTOM, hint, FontId::proportional(12.0), HINT);
    }
}

/// A slider at `percent` across [`BAR`], a notch where 100 % is.
fn slider(painter: &Painter, left: f32, y: f32, percent: i32) {
    let at = |percent: i32| Pos2::new(left + BAR[0] + (BAR[1] - BAR[0]) * percent.min(MOST) as f32 / MOST as f32, y);
    painter.line_segment([at(0), at(MOST)], Stroke::new(4.0, TRACK));
    painter.line_segment([at(0), at(percent)], Stroke::new(4.0, TEXT));
    let notch = Vec2::new(0.0, 7.0);
    painter.line_segment([at(100) - notch, at(100) + notch], Stroke::new(1.0, HINT));
    painter.circle_filled(at(percent), 7.0, TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn percent(page: &SoundPage) -> [i32; Lever::ALL.len()] {
        Lever::ALL.map(|l| page.volumes.percent(l))
    }

    #[test]
    fn the_keys_move_a_slider_by_whole_steps_and_reset_them_all() {
        let mut page = SoundPage::new(Volumes::parse("1,1.61,1,1,1,1,1").unwrap(), Listening::Speakers);
        page.nav(Nav::Down);
        assert_eq!((page.nav(Nav::Left), percent(&page)[1]), (Some(Moved::Changed), 160));
        assert_eq!((page.nav(Nav::Left), percent(&page)[1]), (Some(Moved::Changed), 155));
        assert_eq!((page.nav(Nav::Right), percent(&page)[1]), (Some(Moved::Changed), 160));
        for _ in 0..20 {
            page.nav(Nav::Right);
        }
        assert_eq!((page.nav(Nav::Right), percent(&page)[1]), (None, MOST));
        for _ in 0..60 {
            page.nav(Nav::Left);
        }
        assert_eq!((page.nav(Nav::Left), percent(&page)[1]), (None, 0));
        // Up from the top wraps to Done; over it are the listening and Reset, which leaves it.
        page.nav(Nav::Up);
        page.nav(Nav::Up);
        assert_eq!(page.nav(Nav::Right), None);
        page.nav(Nav::Up);
        for (nav, listening) in [
            (Nav::Right, Listening::Headphones),
            (Nav::Left, Listening::Speakers),
            (Nav::Select, Listening::Headphones),
        ] {
            assert_eq!((page.nav(nav), page.listening), (Some(Moved::Changed), listening));
        }
        page.nav(Nav::Up);
        assert_eq!(page.nav(Nav::Select), Some(Moved::Changed));
        assert_eq!((page.volumes, page.nav(Nav::Select)), (Volumes::default(), None));
        assert_eq!(page.listening, Listening::Headphones);
        page.nav(Nav::Down);
        page.nav(Nav::Down);
        assert_eq!(page.nav(Nav::Select), Some(Moved::Left));
        assert_eq!(page.nav(Nav::Back), Some(Moved::Left));
    }

    #[test]
    fn the_pointer_sets_a_slider_and_drags_it() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let (panel, mut page) = (panel(screen), SoundPage::default());
        let at = |k: usize, share: f32| {
            Pos2::new(panel.min.x + BAR[0] + (BAR[1] - BAR[0]) * share, line(panel, k).center().y)
        };
        assert_eq!(page.press(screen, at(4, 0.25)), Press::Slider);
        assert_eq!(percent(&page), [100, 100, 100, 100, 50, 100, 100]);
        // It follows off its row and past its end, until let go.
        assert!(page.drag(screen, at(1, 2.0)) && !page.drag(screen, at(1, 3.0)));
        assert_eq!(percent(&page)[4], MOST);
        page.release();
        assert!(!page.drag(screen, at(4, 0.0)));
        // A name only picks its row; the buttons select; beside the panel is nothing.
        assert_eq!((page.press(screen, at(2, -0.5)), percent(&page)[2]), (Press::Slider, 100));
        assert_eq!((page.press(screen, at(RESET, 0.5)), page.row), (Press::Select, RESET));
        assert_eq!(page.press(screen, Pos2::new(5.0, 5.0)), Press::Off);
    }
}
