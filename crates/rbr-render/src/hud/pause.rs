//! The live drive's pause menu over the paused game (`rbr_gameplay::pause_menu`): the game's items for the mode and
//! the moment (the live process's MNU1 record), moved through with the keys, the gamepad or the wheel, and the game's
//! confirm box before an item that ends or leaves the race. The texts are 1.02's English string table's (`bstrings.eng`); the
//! panels' look is ours, as the rest of the HUD's. Ours too: the Camera item after Resume, which opens the Camera
//! page ([`super::camera_page`]), the HUD item after it ([`super::hud_page`]), the Sound item with the drive's sound on
//! ([`super::sound_page`]), and with the wheel's force feedback
//! on, the Force feedback item after that ([`super::ffb_page`]).

use super::camera_page::{self, CameraPage, Moved};
use super::ffb_page::{self, FfbPage};
use super::hud_page::{self, HudPage};
use super::sound_page::{self, SoundPage};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};
use rbr_gameplay::flow::FlowMode;
use rbr_gameplay::pause_menu::{self, Item, MenuState};
use rbr_input::nav::Nav;
use rbr_recording::menu::Menu as Record;

const PANEL: Color32 = Color32::from_rgba_premultiplied(10, 10, 12, 235);
const TEXT: Color32 = Color32::from_gray(235);
const DIM: Color32 = Color32::from_gray(110);
const HINT: Color32 = Color32::from_gray(160);
const SELECTED: Color32 = Color32::from_rgb(200, 60, 40);
/// The paused game behind the menu.
const PAUSE: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 140);
const WIDTH: f32 = 360.0;
const ROW: f32 = 40.0;

/// A row of the menu's first page: the game's item, or ours, each a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Game(Item),
    Camera,
    Hud,
    Sound,
    ForceFeedback,
}

/// What a move in the menu did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The item chosen (a confirmed one, or `Item::Resume` for the back), which closes the menu.
    Chosen(Item),
    /// The Camera page changed the view or a nudge ([`PauseMenu::camera`]): show and keep it.
    Camera,
    /// The Force feedback page changed the car's sensitivity ([`PauseMenu::ffb`]): apply and keep it.
    ForceFeedback,
    /// The HUD page changed what shows, where or how large ([`PauseMenu::hud`]): show and keep it.
    Hud,
    /// The Sound page changed a volume ([`PauseMenu::sound`]): play at it and keep it.
    Sound,
}

/// The open menu: its rows, the selected one, the confirm box that is up and the Camera page.
#[derive(Debug, Clone, PartialEq)]
pub struct PauseMenu {
    mode: FlowMode,
    /// The race is over or its finish line passed ([`Item::confirm`]).
    done: bool,
    items: Vec<(Entry, bool)>,
    selected: usize,
    /// The item asking, and whether its box has Yes selected.
    confirm: Option<(Item, bool)>,
    camera: CameraPage,
    hud: HudPage,
    sound: Option<SoundPage>,
    ffb: Option<FfbPage>,
    /// The page open, of ours.
    on: Option<Entry>,
    /// A wheel moves through it: the hint says how.
    wheel: bool,
}

impl PauseMenu {
    /// The menu as the race stands (the last MNU1, and whether the finish line was passed), its Camera page starting from
    /// `camera`, and a Force feedback page starting from `ffb` when there is one.
    pub fn open(record: Record, finished: bool, camera: CameraPage, ffb: Option<FfbPage>) -> PauseMenu {
        let Record { mode, driving, help, over } = record;
        let state = MenuState { mode: FlowMode(mode), driving, help, finished, over };
        let mut items: Vec<_> =
            pause_menu::items(state).into_iter().map(|(item, on)| (Entry::Game(item), on)).collect();
        items.insert(1, (Entry::Camera, true));
        items.insert(2, (Entry::Hud, true));
        if ffb.is_some() {
            items.insert(3, (Entry::ForceFeedback, true));
        }
        let hud = HudPage::new(Default::default(), Default::default());
        let done = over || finished;
        PauseMenu {
            mode: state.mode,
            done,
            items,
            selected: 0,
            confirm: None,
            camera,
            hud,
            sound: None,
            ffb,
            on: None,
            wheel: false,
        }
    }

    /// This menu with its HUD page starting from `hud`.
    pub fn with_hud(self, hud: HudPage) -> PauseMenu {
        PauseMenu { hud, ..self }
    }

    /// This menu with a Sound page starting from `sound`, when there is one.
    pub fn with_sound(mut self, sound: Option<SoundPage>) -> PauseMenu {
        if sound.is_some() {
            self.items.insert(3, (Entry::Sound, true));
        }
        PauseMenu { sound, ..self }
    }

    /// This menu saying how a wheel moves through it, with one that does.
    pub fn with_wheel(self, wheel: bool) -> PauseMenu {
        PauseMenu { wheel, ..self }
    }

    /// The HUD page while it is open.
    pub fn hud(&self) -> Option<&HudPage> {
        (self.on == Some(Entry::Hud)).then_some(&self.hud)
    }

    pub fn hud_mut(&mut self) -> Option<&mut HudPage> {
        (self.on == Some(Entry::Hud)).then_some(&mut self.hud)
    }

    /// The Sound page while it is open.
    pub fn sound(&self) -> Option<&SoundPage> {
        self.sound.as_ref().filter(|_| self.on == Some(Entry::Sound))
    }

    pub fn sound_mut(&mut self) -> Option<&mut SoundPage> {
        self.sound.as_mut().filter(|_| self.on == Some(Entry::Sound))
    }

    /// The Camera page while it is open.
    pub fn camera(&self) -> Option<&CameraPage> {
        (self.on == Some(Entry::Camera)).then_some(&self.camera)
    }

    /// The Force feedback page while it is open.
    pub fn ffb(&self) -> Option<&FfbPage> {
        self.ffb.as_ref().filter(|_| self.on == Some(Entry::ForceFeedback))
    }

    /// Takes one move.
    pub fn nav(&mut self, nav: Nav) -> Option<Outcome> {
        let page = match self.on {
            Some(Entry::Camera) => Some((self.camera.nav(nav), Outcome::Camera)),
            Some(Entry::Hud) => Some((self.hud.nav(nav), Outcome::Hud)),
            Some(Entry::Sound) => self.sound.as_mut().map(|p| (p.nav(nav), Outcome::Sound)),
            Some(Entry::ForceFeedback) => self.ffb.as_mut().map(|p| (p.nav(nav), Outcome::ForceFeedback)),
            _ => None,
        };
        if let Some((moved, outcome)) = page {
            return match moved? {
                Moved::Changed => Some(outcome),
                Moved::Left => {
                    self.on = None;
                    None
                }
            };
        }
        if let Some((item, yes)) = self.confirm {
            match nav {
                Nav::Up | Nav::Down | Nav::Left | Nav::Right => self.confirm = Some((item, !yes)),
                Nav::Select if yes => return Some(Outcome::Chosen(item)),
                Nav::Select | Nav::Back => self.confirm = None,
            }
            return None;
        }
        let step = |from: usize, by: usize| {
            let n = self.items.len();
            (1..=n).map(|k| (from + by * k) % n).find(|&i| self.items[i].1).unwrap_or(from)
        };
        match nav {
            Nav::Up => self.selected = step(self.selected, self.items.len() - 1),
            Nav::Down => self.selected = step(self.selected, 1),
            Nav::Left | Nav::Right => {}
            Nav::Back => return Some(Outcome::Chosen(Item::Resume)),
            Nav::Select => match self.items[self.selected].0 {
                entry @ (Entry::Camera | Entry::Hud | Entry::Sound | Entry::ForceFeedback) => self.on = Some(entry),
                Entry::Game(item) => match item.confirm(self.mode, self.done) {
                    Some(_) => self.confirm = Some((item, true)),
                    None => return Some(Outcome::Chosen(item)),
                },
            },
        }
        None
    }
}

/// The English text of a `bstrings` key the menu uses.
pub fn text(key: &str) -> &'static str {
    match key {
        "PAUSED" => "Paused",
        "RESUME" => "Resume",
        "HELPCALL" => "Call for help",
        "RESTART" => "Restart",
        "RETIRE" => "Retire",
        "EXIT2MM" => "Exit To Main Menu",
        "CONTINUE" => "Continue",
        // Ours: not in the table.
        "FINISH_STAGE" => "Finish stage",
        "CAMERA" => "Camera",
        "HUD" => "HUD",
        "SOUND" => "Sound",
        "FORCE_FEEDBACK" => "Force feedback",
        "YES" => "Yes",
        "NO" => "No",
        "MSG_RESTART" => "Are you sure you want to restart the stage?",
        "MSG_RET_STAGE" => "Are you sure you want to retire from the stage?",
        "MSG_RET_RALLY" => {
            "Are you sure you want to retire from the rally? You will be unplaced in this rally and not awarded any \
             points!"
        }
        "MSG_CONFIRM_EXIT" => "Exit to Main Menu?\nAll progress will be lost.",
        _ => "",
    }
}

/// Draws the menu over the dimmed game, or the confirm box in its place, or one of our pages (the HUD's
/// with `hud`'s parts) over the undimmed game.
pub fn paint(ctx: &egui::Context, hud: &dyn super::Hud, menu: &PauseMenu) {
    if let Some(page) = menu.camera() {
        camera_page::paint(ctx, page);
        return;
    }
    if let Some(page) = menu.hud() {
        hud_page::paint(ctx, hud, page);
        return;
    }
    if let Some(page) = menu.sound() {
        sound_page::paint(ctx, page);
        return;
    }
    if let Some(page) = menu.ffb() {
        ffb_page::paint(ctx, page);
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("pause")));
    let screen = ctx.content_rect();
    painter.rect_filled(screen, 0.0, PAUSE);
    if let Some((item, yes)) = menu.confirm {
        confirm(&painter, screen, text(item.confirm(menu.mode, menu.done).unwrap_or_default()), yes);
        return;
    }
    let rows = menu.items.len() as f32;
    let panel = Rect::from_center_size(screen.center(), Vec2::new(WIDTH, 84.0 + ROW * rows));
    painter.rect_filled(panel, 8.0, PANEL);
    let mut at = Pos2::new(panel.center().x, panel.min.y + 18.0);
    painter.text(at, Align2::CENTER_TOP, text("PAUSED"), FontId::proportional(26.0), TEXT);
    at.y += 54.0;
    for (i, &(item, enabled)) in menu.items.iter().enumerate() {
        let row = Rect::from_center_size(Pos2::new(at.x, at.y + ROW / 2.0), Vec2::new(WIDTH - 40.0, ROW - 6.0));
        if i == menu.selected {
            painter.rect_filled(row, 4.0, SELECTED);
        }
        let colour = if enabled { TEXT } else { DIM };
        let key = match item {
            Entry::Game(item) => item.key(),
            Entry::Camera => "CAMERA",
            Entry::Hud => "HUD",
            Entry::Sound => "SOUND",
            Entry::ForceFeedback => "FORCE_FEEDBACK",
        };
        painter.text(row.center(), Align2::CENTER_CENTER, text(key), FontId::proportional(20.0), colour);
        at.y += ROW;
    }
    let wheel = menu.wheel.then_some("Wheel: D-pad choose    Gear up select    Gear down resume");
    for (k, hint) in ["Up/Down choose    Enter select    Esc resume"].into_iter().chain(wheel).enumerate() {
        let at = Pos2::new(panel.center().x, panel.max.y + 10.0 + 18.0 * k as f32);
        painter.text(at, Align2::CENTER_TOP, hint, FontId::proportional(13.0), HINT);
    }
}

/// The confirm box: the question, wrapped, and Yes and No.
fn confirm(painter: &Painter, screen: Rect, question: &str, yes: bool) {
    let wrap = 440.0;
    let galley = painter.layout(question.to_owned(), FontId::proportional(18.0), TEXT, wrap);
    let panel = Rect::from_center_size(screen.center(), Vec2::new(wrap + 60.0, galley.size().y + 110.0));
    painter.rect_filled(panel, 8.0, PANEL);
    let top = Pos2::new(panel.center().x - galley.size().x / 2.0, panel.min.y + 26.0);
    painter.galley(top, galley, TEXT);
    let buttons = [("YES", yes), ("NO", !yes)];
    for (k, (key, selected)) in buttons.into_iter().enumerate() {
        let centre = Pos2::new(panel.center().x + (k as f32 - 0.5) * 140.0, panel.max.y - 34.0);
        let button = Rect::from_center_size(centre, Vec2::new(120.0, 34.0));
        if selected {
            painter.rect_filled(button, 4.0, SELECTED);
        }
        painter.text(centre, Align2::CENTER_CENTER, text(key), FontId::proportional(18.0), TEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::CarView;

    fn open(record: Record) -> PauseMenu {
        PauseMenu::open(
            record,
            false,
            CameraPage::new(CarView::Cockpit, Default::default(), Default::default(), Default::default()),
            None,
        )
    }

    fn quick(driving: bool) -> PauseMenu {
        open(Record { mode: 1, driving, help: true, over: false })
    }

    fn chosen(item: Item) -> Option<Outcome> {
        Some(Outcome::Chosen(item))
    }

    #[test]
    fn the_keys_move_choose_and_confirm() {
        let mut menu = quick(true);
        assert_eq!(menu.nav(Nav::Select), chosen(Item::Resume));
        menu.nav(Nav::Down);
        menu.nav(Nav::Down);
        assert_eq!(menu.nav(Nav::Down), None);
        assert_eq!(menu.nav(Nav::Select), chosen(Item::CallForHelp));
        // Up from the top wraps to the exit, which asks first; No goes back to the menu.
        let mut menu = quick(true);
        menu.nav(Nav::Up);
        assert_eq!(menu.nav(Nav::Select), None);
        assert_eq!(menu.confirm, Some((Item::Exit, true)));
        menu.nav(Nav::Down);
        assert_eq!(menu.nav(Nav::Select), None);
        assert_eq!(menu.confirm, None);
        menu.nav(Nav::Select);
        assert_eq!(menu.nav(Nav::Select), chosen(Item::Exit));
        // The back closes the box, then the menu.
        let mut menu = quick(true);
        menu.nav(Nav::Up);
        menu.nav(Nav::Select);
        assert_eq!(menu.nav(Nav::Back), None);
        assert_eq!(menu.nav(Nav::Back), chosen(Item::Resume));
    }

    #[test]
    fn the_camera_item_opens_its_page_and_the_back_returns() {
        let mut menu = quick(true);
        assert_eq!(menu.items[1], (Entry::Camera, true));
        menu.nav(Nav::Down);
        assert_eq!(menu.nav(Nav::Select), None);
        let page = menu.camera().unwrap();
        assert_eq!((page.view, page.row()), (CarView::Cockpit, camera_page::Row::View));
        assert_eq!(menu.nav(Nav::Right), Some(Outcome::Camera));
        assert_eq!(menu.camera().unwrap().view, CarView::Bonnet);
        // The back (and the pause action, which is the back) returns to the first page, the Camera item selected.
        assert_eq!(menu.nav(Nav::Back), None);
        assert!(menu.camera().is_none());
        assert_eq!(menu.items[menu.selected].0, Entry::Camera);
        // Opened again, the page keeps what was changed.
        menu.nav(Nav::Select);
        assert_eq!(menu.camera().unwrap().view, CarView::Bonnet);
        menu.nav(Nav::Up);
        assert_eq!(menu.nav(Nav::Select), None, "Done");
        assert_eq!(menu.nav(Nav::Back), chosen(Item::Resume));
    }

    #[test]
    fn the_hud_item_opens_its_page_which_keeps_its_changes() {
        let mut menu = quick(true);
        assert_eq!(menu.items[2], (Entry::Hud, true));
        menu.nav(Nav::Down);
        menu.nav(Nav::Down);
        assert_eq!((menu.nav(Nav::Select), menu.camera()), (None, None));
        assert_eq!(menu.nav(Nav::Right), Some(Outcome::Hud));
        assert_eq!(menu.hud().unwrap().layout.scale, 105);
        assert_eq!(menu.nav(Nav::Back), None);
        assert!(menu.hud().is_none());
        menu.nav(Nav::Select);
        assert_eq!(menu.hud().unwrap().layout.scale, 105);
    }

    #[test]
    fn the_force_feedback_item_is_there_with_a_page_and_changes_it() {
        let record = Record { mode: 1, driving: true, help: true, over: false };
        let page = FfbPage::new(1, 250, false, 250);
        let camera = CameraPage::new(CarView::Cockpit, Default::default(), Default::default(), Default::default());
        let mut menu = PauseMenu::open(record, false, camera, Some(page));
        assert_eq!(menu.items[3], (Entry::ForceFeedback, true));
        menu.nav(Nav::Down);
        menu.nav(Nav::Down);
        menu.nav(Nav::Down);
        assert_eq!((menu.nav(Nav::Select), menu.camera()), (None, None));
        assert_eq!(menu.nav(Nav::Left), Some(Outcome::ForceFeedback));
        assert_eq!(menu.ffb().map(|p| (p.value, p.own)), Some((245, true)));
        assert_eq!(menu.nav(Nav::Back), None);
        assert!(menu.ffb().is_none());
        assert_eq!(menu.items[menu.selected].0, Entry::ForceFeedback);
        assert!(!quick(true).items.iter().any(|(e, _)| *e == Entry::ForceFeedback));
    }

    #[test]
    fn the_sound_item_is_there_with_a_page_and_changes_a_volume() {
        use rbr_sound::volumes::Lever;
        let mut menu = quick(true).with_sound(Some(SoundPage::default()));
        assert_eq!(menu.items[3], (Entry::Sound, true));
        for _ in 0..3 {
            menu.nav(Nav::Down);
        }
        assert!(menu.sound().is_none());
        assert_eq!(menu.nav(Nav::Select), None);
        assert_eq!(menu.nav(Nav::Left), Some(Outcome::Sound));
        assert_eq!(menu.sound().map(|p| p.volumes.percent(Lever::Overall)), Some(95));
        assert_eq!(menu.nav(Nav::Back), None);
        assert!(menu.sound().is_none());
        assert!(!quick(true).with_sound(None).items.iter().any(|(e, _)| *e == Entry::Sound));
    }

    #[test]
    fn a_greyed_item_is_skipped() {
        // Page 1 outside mode 1 greys the retire.
        let mut menu = open(Record { mode: 2, driving: true, help: false, over: false });
        let shown: Vec<Entry> = menu.items.iter().map(|&(item, _)| item).collect();
        let game = [Item::Restart, Item::Retire, Item::Exit].map(Entry::Game);
        assert_eq!(shown, [[Entry::Game(Item::Resume), Entry::Camera, Entry::Hud].as_slice(), &game].concat());
        menu.nav(Nav::Down);
        menu.nav(Nav::Down);
        menu.nav(Nav::Down);
        menu.nav(Nav::Down);
        assert_eq!(menu.items[menu.selected].0, Entry::Game(Item::Exit));
    }

    #[test]
    fn a_championship_retire_asks_the_rally_s_question() {
        let mut menu = open(Record { mode: 3, driving: true, help: false, over: false });
        menu.nav(Nav::Up);
        assert_eq!(menu.nav(Nav::Select), None);
        assert_eq!(menu.confirm, Some((Item::Retire, true)));
        assert_eq!(menu.nav(Nav::Select), chosen(Item::Retire));
    }

    /// The texts are the English table's.
    #[test]
    fn the_texts_are_the_games() {
        let strings = rbr_formats::strings::english();
        let keys = [
            "PAUSED",
            "RESUME",
            "HELPCALL",
            "RESTART",
            "RETIRE",
            "EXIT2MM",
            "CONTINUE",
            "YES",
            "NO",
            "MSG_RESTART",
            "MSG_RET_STAGE",
            "MSG_RET_RALLY",
            "MSG_CONFIRM_EXIT",
        ];
        for key in keys {
            assert_eq!(text(key), strings.get(key).unwrap().trim_end(), "{key}");
        }
    }
}
