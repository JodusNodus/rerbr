//! The pause menu's HUD page, ours (`crate::hud::pause`): a small panel on the paused view, which sets the HUD's size,
//! which parts show and where each stands ([`Layout`], [`Parts`]). Its rows: the size, the part picked, whether it
//! shows, then the reset (every part back in its place at 100 %; what shows stays). While the page is open the HUD
//! shows [`sample`], with something in every part, and the picked part is outlined; the pointer picks a part and drags
//! it to its place ([`HudPage::grab`], [`HudPage::drag`]).

use egui::{Pos2, Rect};
use rbr_lang::t;
use rbr_recording::car::{Sector, Tyre, KELVIN, SECTORS};
use rbr_recording::splits::{Split, Splits};

use super::layout::{Layout, SCALES};
use super::menu::{self, Control, Device, Page, Row as Line, Sheet, Slider};
use super::model::{CarStatus, Card, HudView, Lamp, Message, Note};
use super::stock::ACCENT;
use super::telemetry::TracePoint;
use super::{pace, Hud, Part, Parts, Readout};
use crate::live::RaceHud;

/// One move of the size, percent.
const SCALE_STEP: i16 = 5;

/// A row of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Size,
    Part,
    Shown,
    Reset,
    Back,
}

const ROWS: [Row; 5] = [Row::Size, Row::Part, Row::Shown, Row::Reset, Row::Back];

/// A part held by the pointer: the part, where the pointer took it, and its bounds and the layout then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grab {
    part: Part,
    from: Pos2,
    bounds: Rect,
    layout: Layout,
}

/// The page: the parts shown, the layout, the part picked and the selected row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudPage {
    pub parts: Parts,
    pub layout: Layout,
    part: usize,
    row: usize,
}

impl HudPage {
    pub fn new(parts: Parts, layout: Layout) -> HudPage {
        HudPage { parts, layout, part: 0, row: 0 }
    }

    /// The selected row and the picked part.
    pub fn row(&self) -> Row {
        ROWS[self.row]
    }

    pub fn part(&self) -> Part {
        Part::ALL[self.part]
    }

    /// Picks the part `hud` drew under `pointer` and holds it; `None` on the page's panel on `screen` or off every part.
    pub fn grab(&mut self, hud: &dyn Hud, screen: Rect, pointer: Pos2) -> Option<Grab> {
        if self.sheet().panel(screen).contains(pointer) {
            return None;
        }
        let held = |part: &Part| part.carrier() == *part && hud.bounds(*part).is_some_and(|b| b.contains(pointer));
        let part = Part::ALL.into_iter().find(held)?;
        self.part = part as usize;
        Some(Grab { part, from: pointer, bounds: hud.bounds(part)?, layout: self.layout })
    }

    /// Moves the held part with the `pointer`, kept on the HUD's `screen`.
    pub fn drag(&mut self, grab: &Grab, screen: Rect, pointer: Pos2) {
        self.layout = grab.layout.moved(grab.part, grab.bounds, pointer - grab.from, screen);
    }
}

impl Page for HudPage {
    fn sheet(&self) -> Sheet {
        let (least, most) = (f32::from(*SCALES.start()), f32::from(*SCALES.end()));
        let share = |percent: u16| (f32::from(percent) - least) / (most - least);
        let line = |row: Row| match row {
            Row::Size => {
                let (scale, mark) = (self.layout.scale, Some(share(100)));
                let slider = Slider { share: share(scale), value: format!("{scale} %"), mark, centred: false };
                Line::new(t!("ingame.hud.size"), Control::Slider(slider))
            }
            Row::Part => Line::new(t!("ingame.hud.part"), Control::Choice(self.part().label().into())),
            Row::Shown => Line::new(t!("ingame.hud.show"), Control::Switch(self.parts.shows(self.part()))),
            Row::Reset => Line::new(t!("ingame.hud.reset"), Control::Button).apart(true),
            Row::Back => Line::back(),
        };
        let help = match self.row() {
            Row::Size => t!("ingame.hud.size_help"),
            Row::Part | Row::Shown => t!("ingame.hud.part_help"),
            Row::Reset => t!("ingame.hud.reset_help"),
            Row::Back => t!("ingame.hud.back_help"),
        };
        Sheet {
            title: t!("ingame.hud.title").into(),
            rows: ROWS.map(line).into(),
            selected: self.row,
            help: help.into(),
            floats: true,
            ..Sheet::default()
        }
    }

    fn pick(&mut self, row: usize) {
        self.row = row;
    }

    fn turn(&mut self, by: i32) -> bool {
        let before = *self;
        match self.row() {
            Row::Size => {
                let scale = self.layout.scale.saturating_add_signed(by as i16 * SCALE_STEP);
                self.layout.scale = scale.clamp(*SCALES.start(), *SCALES.end());
            }
            Row::Part => {
                let n = Part::ALL.len();
                self.part = (self.part + if by > 0 { 1 } else { n - 1 }) % n;
            }
            _ => self.parts.0[self.part] = !self.parts.0[self.part],
        }
        before != *self
    }

    /// The reset.
    fn act(&mut self) -> bool {
        std::mem::take(&mut self.layout) != Layout::default()
    }
}

/// `base` with something in every part, for the open page: a note called, a split just passed, a gap to a ghost, a
/// message, a damaged car, warm and cold tyres, a trace.
pub fn sample(base: Readout) -> Readout {
    let tyre = |celsius: f32, grip| {
        let (tread, sectors) = (celsius + KELVIN, [Sector { temperature: celsius + KELVIN, wear: 0.006 }; SECTORS]);
        Tyre { tread, grip_temperature: tread, sectors, grip, optimum: 348.15, pressure: 200_000.0, ..Tyre::default() }
    };
    let trace = (0..300).map(|i| {
        let t = i as f32 / 30.0;
        let pedal = (t * 1.3).sin();
        TracePoint {
            age: 10.0 - t,
            control: [pedal.max(0.0), (-pedal).max(0.0) * 0.8, 0.0, 0.0, (t * 0.9).sin() * 0.6],
        }
    });
    let state = HudView {
        card: pace::symbol(2).map(|symbol| Card {
            note: Note { symbol, flags: 0, called: 60.0, at: None, linked: true },
            alpha: 1.0,
            distance: Some(40.0),
            then: pace::symbol(8).map(|symbol| (symbol, 60.0)),
            linked: true,
        }),
        lamps: Some([Lamp::On, Lamp::Off, Lamp::Off, Lamp::Off, Lamp::Off]),
        flash_on: true,
        message: Some((Message::Stuck, 1.0)),
        progress: Some((0.4, vec![0.33, 0.66])),
        boost: Some(96_000.0),
        water: Some(92.0),
        odometer: Some((1700.0, Some(2500.0))),
        car: Some(CarStatus { systems: [1, 0, 2, 0, 0, 1], suspension: [0, 2, 0, 0], tyres: [0; 4] }),
        rev_limit: base.state.rev_limit,
        show_pressure: base.state.show_pressure,
        upshift: base.state.upshift,
        tyres: Some([tyre(52.0, 0.93), tyre(55.0, 0.95), tyre(74.0, 1.0), tyre(112.0, 0.92)]),
        ..HudView::default()
    };
    Readout {
        race: Some(RaceHud { time: 62.4, countdown: -62.4, penalties: 0.0, running: true, jump_start: false }),
        splits: Some(Splits {
            elapsed: 62.4,
            race_time: 62.4,
            splits: vec![Split { time: Some(61.0), reference: Some(61.8) }, Split::default()],
            ..Splits::default()
        }),
        state,
        ghost_gap: Some(-0.42),
        trace: trace.collect(),
        ..base
    }
}

/// Outlines the picked part where `hud` drew it, and draws the page over it.
pub fn paint(ctx: &egui::Context, screen: Rect, hud: &dyn Hud, page: &HudPage, device: Device) {
    if let Some(bounds) = hud.bounds(page.part().carrier()) {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("hud part")));
        painter.rect_stroke(bounds.expand(3.0), 4.0, (2.0, ACCENT), egui::StrokeKind::Outside);
    }
    menu::paint(ctx, screen, &page.sheet(), device);
}

#[cfg(test)]
mod tests {
    use super::super::menu::Moved;
    use super::*;
    use egui::Vec2;
    use rbr_input::nav::Nav;

    fn to(page: &mut HudPage, row: Row) {
        while page.row() != row {
            page.nav(Nav::Down);
        }
    }

    #[test]
    fn the_rows_size_pick_and_show_a_part() {
        let mut page = HudPage::new(Parts::default(), Layout::default());
        assert_eq!(page.nav(Nav::Left), Some(Moved::Changed));
        assert_eq!(page.layout.scale, 95);
        assert!(page.slide(1.0) && page.layout.scale == 200);
        assert_eq!(page.nav(Nav::Right), None);
        // Left from the first part wraps to the last, which is off until shown.
        to(&mut page, Row::Part);
        assert_eq!(page.nav(Nav::Left), Some(Moved::Changed));
        assert_eq!((page.part(), page.parts.shows(Part::Trace)), (Part::Trace, false));
        to(&mut page, Row::Shown);
        page.nav(Nav::Select);
        assert!(page.parts.shows(Part::Trace));
        page.layout.offsets[Part::Trace as usize] = [-10, 10];
        // Reset puts every part back at 100 % and leaves what shows; the back leaves.
        to(&mut page, Row::Reset);
        assert_eq!(page.nav(Nav::Select), Some(Moved::Changed));
        assert!(page.layout == Layout::default() && page.parts.shows(Part::Trace));
        assert_eq!(page.nav(Nav::Select), None);
        assert_eq!(page.nav(Nav::Back), Some(Moved::Left));
    }

    /// A look that drew the dial only.
    struct Drawn(Rect);

    impl Hud for Drawn {
        fn paint(&mut self, _: &egui::Context, _: &Readout) {}

        fn bounds(&self, part: Part) -> Option<Rect> {
            (part == Part::Dash).then_some(self.0)
        }
    }

    #[test]
    fn the_pointer_picks_the_part_under_it_and_drags_it() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let hud = Drawn(Rect::from_min_max(Pos2::new(1076.0, 516.0), Pos2::new(1260.0, 700.0)));
        let mut page = HudPage::new(Parts::default(), Layout::default());
        assert_eq!(page.grab(&hud, screen, Pos2::new(100.0, 100.0)), None);
        // Not through the page's panel.
        assert_eq!(page.grab(&Drawn(screen), screen, page.sheet().panel(screen).center()), None);
        let grab = page.grab(&hud, screen, Pos2::new(1100.0, 600.0)).unwrap();
        assert_eq!(page.part(), Part::Dash);
        page.drag(&grab, screen, Pos2::new(1000.0, 590.0));
        assert_eq!(page.layout.offsets[Part::Dash as usize], [-100, -10]);
    }
}
