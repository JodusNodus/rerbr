//! The pause menu's Sound page, ours (`crate::hud::pause`): a slider for each of the player's volumes
//! (`rbr_sound::volumes`), in percent of our balance, the reset, and what the player listens on ([`Listening`]). Left
//! and Right move a slider by [`STEP`]. While the page is open the last seconds of the drive play over and over
//! (`rbr_sound::Player::audition`), so every change is heard at once; it is kept for the next drives.

use super::menu::{Control, Page, Row, Sheet, Slider};
use rbr_sound::mixer::Listening;
use rbr_sound::volumes::{Lever, Volumes, MOST, STEP};

/// The page: the volumes, what the player listens on and the selected row (the levers, then [`RESET`] and on).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundPage {
    pub volumes: Volumes,
    pub listening: Listening,
    row: usize,
}

const RESET: usize = Lever::ALL.len();
const LISTENING: usize = RESET + 1;

impl SoundPage {
    pub fn new(volumes: Volumes, listening: Listening) -> SoundPage {
        SoundPage { volumes, listening, ..SoundPage::default() }
    }

    /// What the selected row does.
    fn help(&self) -> String {
        let text = match (self.row, self.listening) {
            (RESET, _) => "Every volume back to 100 %, the game's own balance.",
            (LISTENING, Listening::Speakers) => {
                "The car around you, left and right. For headphones too if you prefer it."
            }
            (LISTENING, Listening::Headphones) => "The car all around you. Turn off the headset's own surround sound.",
            (row, _) => Lever::ALL.get(row).map_or("", |lever| lever.covers()),
        };
        let end = if text.is_empty() || text.ends_with('.') { "" } else { "." };
        format!("{text}{end}\n\nYou hear the last seconds of your drive over and over.").trim_start().to_owned()
    }
}

impl Page for SoundPage {
    fn sheet(&self) -> Sheet {
        let share = |percent: i32| percent as f32 / MOST as f32;
        let lever = |lever: Lever| {
            let percent = self.volumes.percent(lever);
            let value = if percent == 0 { "Off".into() } else { format!("{percent} %") };
            let slider = Slider { share: share(percent), value, mark: Some(share(100)), centred: false };
            Row::new(lever.name(), Control::Slider(slider)).apart(lever == Lever::ALL[1])
        };
        let rest = [
            Row::new("Reset volumes", Control::Button),
            Row::new("Listening on", Control::Choice(self.listening.label().into())).apart(true),
            Row::back(),
        ];
        Sheet {
            title: "Sound".into(),
            rows: Lever::ALL.map(lever).into_iter().chain(rest).collect(),
            selected: self.row,
            help: self.help(),
            ..Sheet::default()
        }
    }

    fn pick(&mut self, row: usize) {
        self.row = row;
    }

    fn turn(&mut self, by: i32) -> bool {
        let Some(&lever) = Lever::ALL.get(self.row) else {
            self.listening = match self.listening {
                Listening::Speakers => Listening::Headphones,
                Listening::Headphones => Listening::Speakers,
            };
            return true;
        };
        // To the next whole step, from wherever a file put it.
        let (before, percent) = (self.volumes, self.volumes.percent(lever));
        let steps = if by > 0 { percent / STEP + 1 } else { (percent - 1).div_euclid(STEP) };
        self.volumes.set_percent(lever, steps * STEP);
        self.volumes != before
    }

    /// The reset.
    fn act(&mut self) -> bool {
        std::mem::take(&mut self.volumes) != Volumes::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::menu::Moved;
    use super::*;
    use rbr_input::nav::Nav;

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
        // Up from the top wraps to Back; over it are the listening and Reset, which leaves it.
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
    fn a_slider_slides_to_whole_steps() {
        let mut page = SoundPage::default();
        page.pick(4);
        assert!(page.slide(0.26));
        assert_eq!(percent(&page), [100, 100, 100, 100, 50, 100, 100]);
        assert!(page.slide(1.0) && !page.slide(1.0));
        assert_eq!(percent(&page)[4], MOST);
        assert!(page.slide(0.0) && percent(&page)[4] == 0);
    }
}
