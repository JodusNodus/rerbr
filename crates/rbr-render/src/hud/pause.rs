//! The live drive's pause menu over the paused game (`rbr_gameplay::pause_menu`): the game's items for the mode and
//! the moment (the live process's MNU1 record), those that can't be chosen left out, and its question before one that
//! ends or leaves the race. Ours: the look and the moves ([`super::menu`]), the words, the order, the Camera page
//! ([`super::camera_page`]), the HUD page ([`super::hud_page`]), the Sound page with the drive's sound on
//! ([`super::sound_page`]), and with the wheel's force feedback on the Force feedback page ([`super::ffb_page`]).

use super::camera_page::CameraPage;
use super::ffb_page::{self, FfbPage};
use super::hud_page::{self, HudPage};
use super::menu::{self, Control, Device, Moved, Page, Press, Row, Sheet};
use super::sound_page::SoundPage;
use super::Clock;
use crate::live::RaceHud;
use egui::{Pos2, Rect};
use rbr_gameplay::flow::FlowMode;
use rbr_gameplay::pause_menu::{self, Item, MenuState};
use rbr_input::nav::Nav;
use rbr_lang::t;
use rbr_recording::menu::Menu as Record;

/// A row of the menu's first page: the game's item, or ours, each a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Game(Item),
    Camera,
    Hud,
    Sound,
    ForceFeedback,
}

/// The first page's rows from top to bottom, those that there are: what goes on with the drive, what changes how it
/// looks and sounds, and what gives it up.
const ORDER: [Entry; 11] = [
    Entry::Game(Item::Resume),
    Entry::Game(Item::Finish),
    Entry::Game(Item::Continue),
    Entry::Game(Item::Restart),
    Entry::Game(Item::CallForHelp),
    Entry::Camera,
    Entry::Hud,
    Entry::Sound,
    Entry::ForceFeedback,
    Entry::Game(Item::Retire),
    Entry::Game(Item::Exit),
];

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

/// The open menu: its rows, the selected one, the question that is up and the pages.
#[derive(Debug, Clone, PartialEq)]
pub struct PauseMenu {
    mode: FlowMode,
    /// The race is over or its finish line passed ([`Item::confirm`]).
    done: bool,
    /// The game's items that can be chosen.
    items: Vec<Item>,
    /// The stage and the car, and the time driven with the share of the stage behind the car.
    title: String,
    progress: Option<(String, Option<f32>)>,
    selected: usize,
    /// The item asking, and whether its yes is selected.
    confirm: Option<(Item, bool)>,
    camera: CameraPage,
    hud: HudPage,
    sound: Option<SoundPage>,
    ffb: Option<FfbPage>,
    /// The page open, of ours.
    on: Option<Entry>,
    /// The pointer holds the selected row's slider.
    held: bool,
}

impl PauseMenu {
    /// The menu as the race stands (the last MNU1, and whether the finish line was passed), its Camera page starting from
    /// `camera`, and a Force feedback page starting from `ffb` when there is one.
    pub fn open(record: Record, finished: bool, camera: CameraPage, ffb: Option<FfbPage>) -> PauseMenu {
        let Record { mode, driving, help, over } = record;
        let state = MenuState { mode: FlowMode(mode), driving, help, finished, over };
        PauseMenu {
            mode: state.mode,
            done: over || finished,
            items: pause_menu::items(state).into_iter().filter_map(|(item, on)| on.then_some(item)).collect(),
            title: String::new(),
            progress: None,
            selected: 0,
            confirm: None,
            camera,
            hud: HudPage::new(Default::default(), Default::default()),
            sound: None,
            ffb,
            on: None,
            held: false,
        }
    }

    /// This menu headed by the drive's `title` ("stage · car"), its race clock and how far along the stage it is.
    pub fn with_drive(self, title: &str, race: Option<&RaceHud>, along: Option<f32>) -> PauseMenu {
        let progress = race.map(|race| (Clock::race(race).time, along));
        PauseMenu { title: title.to_owned(), progress, ..self }
    }

    /// This menu with its HUD page starting from `hud`.
    pub fn with_hud(self, hud: HudPage) -> PauseMenu {
        PauseMenu { hud, ..self }
    }

    /// This menu with a Sound page starting from `sound`, when there is one.
    pub fn with_sound(self, sound: Option<SoundPage>) -> PauseMenu {
        PauseMenu { sound, ..self }
    }

    /// The first page's rows.
    fn entries(&self) -> Vec<Entry> {
        let shows = |entry: &Entry| match entry {
            Entry::Game(item) => self.items.contains(item),
            Entry::Camera | Entry::Hud => true,
            Entry::Sound => self.sound.is_some(),
            Entry::ForceFeedback => self.ffb.is_some(),
        };
        ORDER.into_iter().filter(shows).collect()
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

    /// The Camera page while it is open.
    pub fn camera(&self) -> Option<&CameraPage> {
        (self.on == Some(Entry::Camera)).then_some(&self.camera)
    }

    /// The Force feedback page while it is open.
    pub fn ffb(&self) -> Option<&FfbPage> {
        self.ffb.as_ref().filter(|_| self.on == Some(Entry::ForceFeedback))
    }

    /// The page open, and what a change on it is.
    fn page(&mut self) -> Option<(&mut dyn Page, Outcome)> {
        match self.on? {
            Entry::Camera => Some((&mut self.camera, Outcome::Camera)),
            Entry::Hud => Some((&mut self.hud, Outcome::Hud)),
            Entry::Sound => Some((self.sound.as_mut()?, Outcome::Sound)),
            Entry::ForceFeedback => Some((self.ffb.as_mut()?, Outcome::ForceFeedback)),
            Entry::Game(_) => None,
        }
    }

    /// What the menu shows now: the page open, the question that is up, or the first page.
    fn sheet(&self) -> Sheet {
        match self.on {
            Some(Entry::Camera) => return self.camera.sheet(),
            Some(Entry::Hud) => return self.hud.sheet(),
            Some(Entry::Sound) => return self.sound.as_ref().map(Page::sheet).unwrap_or_default(),
            Some(Entry::ForceFeedback) => return self.ffb.as_ref().map(Page::sheet).unwrap_or_default(),
            _ => {}
        }
        let school = self.mode.school();
        if let Some((item, yes)) = self.confirm {
            let (title, under, act) = question(item, item.confirm(self.mode, self.done), school);
            let act = Row { danger: item != Item::Restart, ..Row::new(act, Control::Button) };
            return Sheet {
                title,
                under: Some(under),
                rows: vec![act, Row::new(t!("common.cancel"), Control::Button)],
                selected: usize::from(!yes),
                ..Sheet::default()
            };
        }
        let row = |entry: Entry| match entry {
            Entry::Camera => Row::new(t!("ingame.camera.title"), Control::Page).apart(true),
            Entry::Hud => Row::new(t!("ingame.hud.title"), Control::Page),
            Entry::Sound => Row::new(t!("ingame.sound.title"), Control::Page),
            Entry::ForceFeedback => Row::new(t!("ingame.ffb.title"), Control::Page),
            Entry::Game(item) => {
                let danger = matches!(item, Item::Retire | Item::Exit) && !self.done;
                let first = item == Item::Retire || item == Item::Exit && !self.items.contains(&Item::Retire);
                Row { danger, ..Row::new(label(item, school), Control::Button) }.apart(first)
            }
        };
        let (stage, car) = self.title.split_once(" · ").unwrap_or((&self.title, ""));
        Sheet {
            title: if stage.is_empty() { t!("ingame.pause.paused") } else { stage }.to_owned(),
            under: Some(car.to_owned()),
            progress: self.progress.clone(),
            rows: self.entries().into_iter().map(row).collect(),
            selected: self.selected,
            leave: Some(t!("ingame.pause.resume")),
            ..Sheet::default()
        }
    }

    /// Takes one move.
    pub fn nav(&mut self, nav: Nav) -> Option<Outcome> {
        if let Some((page, outcome)) = self.page() {
            return match page.nav(nav)? {
                Moved::Changed => Some(outcome),
                Moved::Left => {
                    self.on = None;
                    None
                }
            };
        }
        if let Some((item, yes)) = self.confirm {
            match nav {
                Nav::Up | Nav::Down => self.confirm = Some((item, !yes)),
                Nav::Left | Nav::Right => {}
                Nav::Select if yes => return Some(Outcome::Chosen(item)),
                Nav::Select | Nav::Back => self.confirm = None,
            }
            return None;
        }
        let entries = self.entries();
        let n = entries.len();
        match nav {
            Nav::Up => self.selected = (self.selected + n - 1) % n,
            Nav::Down => self.selected = (self.selected + 1) % n,
            Nav::Left | Nav::Right => {}
            Nav::Back => return Some(Outcome::Chosen(Item::Resume)),
            Nav::Select => match entries[self.selected] {
                Entry::Game(item) => match item.confirm(self.mode, self.done) {
                    // A restart is a slip at worst; the others end the drive, so they start on Cancel.
                    Some(_) => self.confirm = Some((item, item == Item::Restart)),
                    None => return Some(Outcome::Chosen(item)),
                },
                page => self.on = Some(page),
            },
        }
        None
    }

    /// The pointer moved to `pointer`: the slider it holds follows it, else the row under it is selected.
    pub fn hover(&mut self, screen: Rect, pointer: Pos2) -> Option<Outcome> {
        let sheet = self.sheet();
        if self.held {
            let (page, outcome) = self.page()?;
            return page.slide(sheet.share(screen, pointer)).then_some(outcome);
        }
        let row = sheet.at(screen, pointer)?;
        if let Some((page, _)) = self.page() {
            page.pick(row);
        } else if let Some((_, yes)) = &mut self.confirm {
            *yes = row == 0;
        } else {
            self.selected = row;
        }
        None
    }

    /// The pointer pressed at `pointer`: whether that is on the menu, and what it did.
    pub fn press(&mut self, screen: Rect, pointer: Pos2) -> (bool, Option<Outcome>) {
        self.hover(screen, pointer);
        let sheet = self.sheet();
        let Some(row) = sheet.at(screen, pointer) else { return (sheet.panel(screen).contains(pointer), None) };
        let outcome = match sheet.press(screen, row, pointer) {
            Press::Move(nav) => self.nav(nav),
            Press::Slider => {
                self.held = true;
                self.hover(screen, pointer)
            }
            Press::Label => None,
        };
        (true, outcome)
    }

    /// Whether the pointer holds a slider.
    pub fn holds(&self) -> bool {
        self.held
    }

    /// The pointer let go; what changed when it held a slider, to keep.
    pub fn release(&mut self) -> Option<Outcome> {
        std::mem::take(&mut self.held).then(|| self.page().map(|(_, outcome)| outcome))?
    }
}

/// The name of an item, on a stage or in a lesson (`school`).
pub(super) fn label(item: Item, school: bool) -> String {
    match item {
        Item::Resume => t!("ingame.pause.resume").into(),
        Item::CallForHelp => t!("ingame.pause.call_for_help").into(),
        Item::Restart if school => t!("ingame.pause.restart_lesson").into(),
        Item::Restart => t!("ingame.pause.restart_stage").into(),
        Item::Retire => t!("ingame.pause.retire").into(),
        Item::Finish if school => t!("ingame.pause.finish_lesson").into(),
        Item::Finish => t!("ingame.pause.finish_stage").into(),
        Item::Exit => t!("ingame.pause.exit_to_launcher").into(),
        Item::Continue => t!("common.continue").into(),
    }
}

/// What the menu asks before `item` by the game's question ([`Item::confirm`]): the question, what follows and the yes.
fn question(item: Item, game: Option<&str>, school: bool) -> (String, String, &'static str) {
    match (item, game) {
        (Item::Restart, _) if school => (
            t!("ingame.pause.restart_lesson_question").into(),
            t!("ingame.pause.restart_lesson_note").into(),
            t!("ingame.pause.restart"),
        ),
        (Item::Restart, _) => (
            t!("ingame.pause.restart_stage_question").into(),
            t!("ingame.pause.restart_stage_note").into(),
            t!("ingame.pause.restart"),
        ),
        (Item::Retire, Some("MSG_RET_RALLY")) => (
            t!("ingame.pause.retire_rally_question").into(),
            t!("ingame.pause.retire_rally_note").into(),
            t!("ingame.pause.retire"),
        ),
        (Item::Retire, _) => {
            let question = match school {
                true => t!("ingame.pause.retire_lesson_question"),
                false => t!("ingame.pause.retire_stage_question"),
            };
            (question.into(), t!("ingame.pause.retire_note").into(), t!("ingame.pause.retire"))
        }
        _ => (t!("ingame.pause.exit_question").into(), t!("ingame.pause.exit_note").into(), t!("ingame.pause.exit")),
    }
}

/// Draws the menu down the left side of `screen` (where the pointer finds it too): the first page and its questions over
/// the dimmed game, our pages over the view as it is, the HUD's with `hud`'s parts. The hints name `device`'s keys.
pub fn paint(ctx: &egui::Context, screen: Rect, hud: &dyn super::Hud, menu: &PauseMenu, device: Device) {
    if let Some(page) = menu.hud() {
        hud_page::paint(ctx, screen, hud, page, device);
    } else if let Some(page) = menu.ffb() {
        ffb_page::paint(ctx, screen, page, device);
    } else {
        menu::paint(ctx, screen, &menu.sheet(), device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::camera_page;
    use crate::views::CarView;
    use egui::Vec2;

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

    /// Selects `entry` of the first page.
    fn to(menu: &mut PauseMenu, entry: Entry) {
        while menu.entries()[menu.selected] != entry {
            assert_eq!(menu.nav(Nav::Down), None);
        }
    }

    #[test]
    fn the_keys_move_choose_and_confirm() {
        let mut menu = quick(true);
        assert_eq!(menu.nav(Nav::Select), chosen(Item::Resume));
        to(&mut menu, Entry::Game(Item::CallForHelp));
        assert_eq!(menu.nav(Nav::Select), chosen(Item::CallForHelp));
        // Up from the top wraps to the exit, which asks first and starts on Cancel: back to the menu.
        let mut menu = quick(true);
        menu.nav(Nav::Up);
        assert_eq!(menu.nav(Nav::Select), None);
        assert_eq!(menu.confirm, Some((Item::Exit, false)));
        assert_eq!((menu.nav(Nav::Select), menu.confirm), (None, None));
        menu.nav(Nav::Select);
        menu.nav(Nav::Up);
        assert_eq!(menu.nav(Nav::Select), chosen(Item::Exit));
        // The back closes the question, then the menu.
        let mut menu = quick(true);
        menu.nav(Nav::Up);
        menu.nav(Nav::Select);
        assert_eq!(menu.nav(Nav::Back), None);
        assert_eq!(menu.nav(Nav::Back), chosen(Item::Resume));
        // A restart starts on its yes.
        to(&mut menu, Entry::Game(Item::Restart));
        assert_eq!((menu.nav(Nav::Select), menu.nav(Nav::Select)), (None, chosen(Item::Restart)));
    }

    #[test]
    fn the_camera_item_opens_its_page_and_the_back_returns() {
        let mut menu = quick(true);
        to(&mut menu, Entry::Camera);
        assert_eq!(menu.nav(Nav::Select), None);
        let page = menu.camera().unwrap();
        assert_eq!((page.view, page.row()), (CarView::Cockpit, camera_page::Row::View));
        assert_eq!(menu.nav(Nav::Right), Some(Outcome::Camera));
        assert_eq!(menu.camera().unwrap().view, CarView::Bonnet);
        // The back (and the pause action, which is the back) returns to the first page, the Camera item selected.
        assert_eq!(menu.nav(Nav::Back), None);
        assert!(menu.camera().is_none());
        assert_eq!(menu.entries()[menu.selected], Entry::Camera);
        // Opened again, the page keeps what was changed.
        menu.nav(Nav::Select);
        assert_eq!(menu.camera().unwrap().view, CarView::Bonnet);
        menu.nav(Nav::Up);
        assert_eq!(menu.nav(Nav::Select), None, "Back");
        assert_eq!(menu.nav(Nav::Back), chosen(Item::Resume));
    }

    #[test]
    fn each_page_is_there_when_it_can_be_and_keeps_its_changes() {
        use rbr_sound::volumes::Lever;
        assert!(!quick(true).entries().iter().any(|e| matches!(e, Entry::Sound | Entry::ForceFeedback)));
        let camera = CameraPage::new(CarView::Cockpit, Default::default(), Default::default(), Default::default());
        let record = Record { mode: 1, driving: true, help: true, over: false };
        let mut menu = PauseMenu::open(record, false, camera, Some(FfbPage::new(1, 250, false, 250)))
            .with_sound(Some(SoundPage::default()));
        for (entry, outcome) in
            [(Entry::Hud, Outcome::Hud), (Entry::Sound, Outcome::Sound), (Entry::ForceFeedback, Outcome::ForceFeedback)]
        {
            to(&mut menu, entry);
            assert!(menu.hud().is_none() && menu.sound().is_none() && menu.ffb().is_none());
            assert_eq!((menu.nav(Nav::Select), menu.nav(Nav::Left)), (None, Some(outcome)));
            assert_eq!(menu.on, Some(entry));
            assert_eq!(menu.nav(Nav::Back), None);
        }
        assert_eq!(menu.hud.layout.scale, 95);
        assert_eq!(menu.sound.as_ref().map(|p| p.volumes.percent(Lever::Overall)), Some(95));
        assert_eq!(menu.ffb.as_ref().map(|p| (p.value, p.own)), Some((245, true)));
    }

    #[test]
    fn the_pointer_does_all_the_keys_do() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let mut menu = quick(true).with_sound(Some(SoundPage::default()));
        let at = |menu: &PauseMenu, entry: Entry| {
            let row = menu.entries().iter().position(|&e| e == entry).unwrap();
            menu.sheet().place(screen, row).center()
        };
        let sound = at(&menu, Entry::Sound);
        assert_eq!((menu.hover(screen, sound), menu.entries()[menu.selected]), (None, Entry::Sound));
        assert_eq!((menu.press(screen, sound), menu.on), ((true, None), Some(Entry::Sound)));
        // A slider takes hold, follows off its row and past its end, and is kept when let go.
        let slider = menu.sheet().place(screen, 0).right_center() - Vec2::new(90.0, 0.0);
        assert_eq!(menu.press(screen, slider), (true, Some(Outcome::Sound)));
        assert_eq!(menu.hover(screen, Pos2::new(2000.0, 700.0)), Some(Outcome::Sound));
        assert_eq!(menu.sheet().rows[0].control, menu.sound().unwrap().sheet().rows[0].control);
        assert_eq!(menu.sound().unwrap().volumes.percent(rbr_sound::Lever::Overall), 200);
        assert_eq!((menu.release(), menu.release()), (Some(Outcome::Sound), None));
        assert_eq!(menu.hover(screen, slider), None, "let go");
        let back = menu.sheet().place(screen, menu.sheet().rows.len() - 1).center();
        assert_eq!((menu.press(screen, back), menu.on), ((true, None), None));
        // The exit's question, its Cancel, its yes.
        let exit = at(&menu, Entry::Game(Item::Exit));
        menu.press(screen, exit);
        let [yes, no] = [0, 1].map(|row| menu.sheet().place(screen, row).center());
        assert_eq!((menu.press(screen, no), menu.confirm), ((true, None), None));
        menu.press(screen, exit);
        assert_eq!(menu.press(screen, yes), (true, chosen(Item::Exit)));
        // On the panel beside its rows is still the menu; the view is not.
        assert_eq!(menu.press(screen, Pos2::new(5.0, 5.0)), (true, None));
        assert_eq!(menu.press(screen, screen.center()), (false, None));
    }

    #[test]
    fn an_item_that_can_t_be_chosen_is_left_out() {
        // Page 1 outside mode 1 greys the retire.
        let menu = open(Record { mode: 2, driving: true, help: false, over: false });
        let [resume, restart, exit] = [Item::Resume, Item::Restart, Item::Exit].map(Entry::Game);
        assert_eq!(menu.entries(), [resume, restart, Entry::Camera, Entry::Hud, exit]);
    }

    #[test]
    fn a_championship_retire_asks_the_rally_s_question() {
        let mut menu = open(Record { mode: 3, driving: true, help: false, over: false });
        menu.nav(Nav::Up);
        assert_eq!(menu.nav(Nav::Select), None);
        assert_eq!(menu.confirm, Some((Item::Retire, false)));
        assert_eq!(menu.sheet().title, "Retire from the rally?");
        // Its rows are one over the other: only up and down pick between them.
        menu.nav(Nav::Left);
        menu.nav(Nav::Right);
        assert_eq!(menu.confirm, Some((Item::Retire, false)));
        menu.nav(Nav::Up);
        assert_eq!(menu.nav(Nav::Select), chosen(Item::Retire));
    }
}
