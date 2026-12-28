//! The pause menu's Force feedback page, ours (`crate::hud::pause`; `rbr_input::ffb::Session`). Its rows: this car's
//! NGP sensitivity on the drive's surface, "Use suggested" when there is a suggestion other than the sensitivity, the
//! wheel's strength and smoothing (every car's), on NGP's car the force model (NGP's or the tyres', and with the tyres'
//! the road's texture), on the physical car, whose force is always the tyres', a switch for each of its parts on trial
//! ([`PARTS`]; `rbr_input::ffb::Model`), and the reset of a car's own sensitivity to every car's.
//! Under them a graph of the wheel's force (NGP's curve, or a line with the force from the tyres:
//! `rbr_input::ffb::shape`) at the sensitivity shown over the player's steering load with this car on this surface
//! (`rbr_input::ffb::load`), the region where the wheel maxes out shaded, and one line of advice (`load::advice`). Left
//! and Right change the value by [`STEP`] (the smoothing by [`SMOOTHING_STEP`]). A change takes effect on the paused
//! drive (`rbr_input::ffb::reshape`, `Wheel::set_strength`, `Wheel::set_smoothing`, the model from the next frame on:
//! `Live::set_force`, `Wheel::set_linearity`) and is kept; nothing changes without the player.

use super::menu::{self, Control, Device, Page, Row as Line, Sheet, Slider, DIM, TEXT};
use crate::fonts::regular;
use egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use rbr_input::ffb::load::{self, Advice, Load};
use rbr_input::ffb::{Model, Session, SENSITIVITY_RANGE, SMOOTHING_RANGE, SURFACES};
use std::ops::RangeInclusive;

const BARS: Color32 = Color32::from_rgba_premultiplied(90, 110, 140, 200);
const MAXED: Color32 = Color32::from_rgba_premultiplied(70, 16, 12, 110);
/// The graph's height, points.
const GRAPH: f32 = 96.0;

/// One step of the sensitivity and the strength, percent.
pub const STEP: i32 = 5;
/// One step of the smoothing, ms.
pub const SMOOTHING_STEP: i32 = 2;
/// The strength's range, percent.
const STRENGTH: RangeInclusive<i32> = 0..=100;

/// A row of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Sensitivity,
    Strength,
    Smoothing,
    /// On NGP's car: its force or the front tyres'.
    Force,
    /// With the tyres' on NGP's car: the road's texture.
    Texture,
    /// On the physical car: one of [`PARTS`].
    Part(usize),
    /// Sets the sensitivity to the suggestion.
    UseSuggested,
    /// With a sensitivity of the car's own: every car's again.
    Reset,
    Back,
}

/// The page: the drive's surface (0 gravel, 1 tarmac, 2 snow), the car's sensitivity on it, whether the car has its
/// own, the one every car takes, the strength, the player's load with the car on the surface, and the selected row.
#[derive(Debug, Clone, PartialEq)]
pub struct FfbPage {
    pub surface: usize,
    pub value: i32,
    pub own: bool,
    global: i32,
    /// The wheel's strength, percent.
    pub strength: i32,
    /// The smoothing, ms (`rbr_input::ffb::smooth`).
    pub smoothing: i32,
    /// The force model; how linear the force is follows it (`Model::linearity`).
    pub model: Model,
    load: Load,
    row: Row,
}

impl FfbPage {
    /// A page at full strength with no smoothing, NGP's force and no load tracked.
    pub fn new(surface: usize, value: i32, own: bool, global: i32) -> FfbPage {
        let (load, row, model) = (Load::default(), Row::Sensitivity, Model::default());
        FfbPage { surface, value, own, global, strength: 100, smoothing: 0, model, load, row }
    }

    /// The page for the drive's car on `surface` (FFB1's: 0 gravel, 1 tarmac, 2 snow).
    pub fn of(session: &Session, surface: u32) -> FfbPage {
        let surface = surface.min(2) as usize;
        let page = FfbPage::new(surface, session.now()[surface], session.own(), session.global[surface]);
        let strength = (session.strength * 100.0).round() as i32;
        let (smoothing, model) = (session.smoothing, session.model);
        FfbPage { strength, smoothing, model, load: session.load_on(surface), ..page }
    }

    /// The selected row.
    pub fn row(&self) -> Row {
        self.row
    }

    /// How linear the force is, percent (`rbr_input::ffb::shape`).
    fn linearity(&self) -> i32 {
        self.model.linearity()
    }

    /// The suggestion, when there is driving enough to give one.
    fn suggested(&self) -> Option<i32> {
        load::suggested(&self.load, self.linearity(), SENSITIVITY_RANGE)
            .filter(|_| self.load.seconds() >= load::ADVICE_SECONDS)
    }

    /// The rows shown: Use suggested only with a suggestion other than the sensitivity, the force and
    /// (with the tyres') the texture only on NGP's car, the parts on trial only on the physical car, the reset only with
    /// something to reset.
    fn rows(&self) -> Vec<Row> {
        let suggest = self.suggested().is_some_and(|p| p != self.value);
        let all = [Row::Sensitivity, Row::UseSuggested, Row::Strength, Row::Smoothing, Row::Force, Row::Texture];
        all.into_iter()
            .chain((0..PARTS.len()).map(Row::Part))
            .chain([Row::Reset, Row::Back])
            .filter(|&r| r != Row::UseSuggested || suggest)
            .filter(|&r| match r {
                Row::Force => !self.model.physical,
                Row::Texture => self.model.tyres && !self.model.physical,
                Row::Part(_) => self.model.physical,
                Row::Reset => self.own,
                _ => true,
            })
            .collect()
    }
}

impl Page for FfbPage {
    fn sheet(&self) -> Sheet {
        let rows = self.rows();
        let line = |&row: &Row| {
            let control = match row {
                Row::Sensitivity => {
                    let mark = self.own.then_some(share(&SENSITIVITY_RANGE, self.global));
                    slider(&SENSITIVITY_RANGE, self.value, format!("{} %", self.value), mark)
                }
                Row::Strength => slider(&STRENGTH, self.strength, format!("{} %", self.strength), None),
                Row::Smoothing => {
                    let value = if self.smoothing == 0 { "Off".into() } else { format!("{} ms", self.smoothing) };
                    slider(&SMOOTHING_RANGE, self.smoothing, value, None)
                }
                Row::Force => Control::Choice(if self.model.tyres { "From the tyres" } else { "NGP 7" }.into()),
                Row::Texture => Control::Switch(self.model.surface),
                Row::Part(k) => Control::Switch(self.model.parts[k]),
                Row::UseSuggested | Row::Reset => Control::Button,
                Row::Back => Control::Back,
            };
            Line::new(label(self, row), control).apart(matches!(row, Row::Force | Row::Part(0) | Row::Reset))
        };
        Sheet {
            title: "Force feedback".into(),
            rows: rows.iter().map(line).collect(),
            selected: rows.iter().position(|&r| r == self.row).unwrap_or(0),
            help: help(self),
            ..Sheet::default()
        }
    }

    fn pick(&mut self, row: usize) {
        self.row = self.rows()[row];
    }

    fn turn(&mut self, by: i32) -> bool {
        let step = |range: &RangeInclusive<i32>, value: &mut i32, step: i32| {
            let to = (*value + by * step).clamp(*range.start(), *range.end());
            std::mem::replace(value, to) != to
        };
        let on = match self.row {
            Row::Sensitivity => {
                let changed = step(&SENSITIVITY_RANGE, &mut self.value, STEP);
                self.own |= changed;
                return changed;
            }
            Row::Strength => return step(&STRENGTH, &mut self.strength, STEP),
            Row::Smoothing => return step(&SMOOTHING_RANGE, &mut self.smoothing, SMOOTHING_STEP),
            Row::Force => &mut self.model.tyres,
            Row::Texture => &mut self.model.surface,
            Row::Part(k) => &mut self.model.parts[k],
            Row::UseSuggested | Row::Reset | Row::Back => return false,
        };
        *on = !*on;
        true
    }

    /// Use suggested, or the reset; either leaves its row's reason to show, so the sensitivity is selected.
    fn act(&mut self) -> bool {
        (self.value, self.own) = match (self.row, self.suggested()) {
            (Row::UseSuggested, Some(to)) => (to, true),
            _ => (self.global, false),
        };
        self.row = Row::Sensitivity;
        true
    }
}

/// How far `value` is along `range`.
fn share(range: &RangeInclusive<i32>, value: i32) -> f32 {
    (value - range.start()) as f32 / (range.end() - range.start()) as f32
}

fn slider(range: &RangeInclusive<i32>, at: i32, value: String, mark: Option<f32>) -> Control {
    Control::Slider(Slider { share: share(range, at), value, mark, centred: false })
}

fn surface(page: &FfbPage) -> &'static str {
    SURFACES[page.surface.min(2)]
}

fn label(page: &FfbPage, row: Row) -> String {
    match row {
        Row::Sensitivity => format!("Sensitivity, {}", surface(page)),
        Row::Strength => "Strength".into(),
        Row::Smoothing => "Smoothing".into(),
        Row::Force => "Force".into(),
        Row::Texture => "Road texture".into(),
        Row::Part(k) => format!("{} (trial)", PARTS[k].0),
        Row::UseSuggested => match page.suggested().unwrap_or(page.value) {
            p if p >= *SENSITIVITY_RANGE.end() => format!("Use suggested ({p} %, the most)"),
            p => format!("Use suggested ({p} %)"),
        },
        Row::Reset => "Reset sensitivity".into(),
        Row::Back => "Back".into(),
    }
}

/// The parts on trial in the physical car's force (`rbr_recording::realtime::FORCE_PARTS`, in its order), here and in
/// the launcher's Settings > Experimental: what each is called and does.
pub const PARTS: [(&str, &str); 2] = [
    (
        "Drive shafts",
        "A trial: counts how the drive shafts and brakes hold the front wheels, which changes how hard the throttle \
         tugs at the wheel in a front- or four-wheel-drive car. Rear-wheel drive barely changes.",
    ),
    (
        "Wheel spin",
        "A trial: the front wheels are gyroscopes. At speed they push on the steering as the car leans, turns or rides \
         over a bump on one side.",
    ),
];

/// What the selected row does.
fn help(page: &FfbPage) -> String {
    match page.row {
        Row::Sensitivity => "Higher feels lighter, lower feels heavier. Set it for each car until the wheel rarely \
                             maxes out."
            .into(),
        Row::Strength => "How strong the wheel is, for every car. Set it once for your wheel.".into(),
        Row::Smoothing => SMOOTHING_HELP.into(),
        Row::Force => "NGP 7's force through its curve, or the front tyres' grip in a straight line: it goes light as \
                       the front lets go. From the next moment you drive; records are kept either way."
            .into(),
        Row::Texture => "Adds the bumps the front wheels ride over: rough on gravel and grass, smooth on tarmac and \
                         snow."
            .into(),
        Row::Part(k) => PARTS[k].1.into(),
        Row::UseSuggested => "Sets Sensitivity to the suggestion. You can change it again.".into(),
        Row::Reset => format!("Drops this car's own sensitivity: it takes every car's again, {} %.", page.global),
        Row::Back => String::new(),
    }
}

/// What the smoothing does, here and on the launcher's Controls page.
pub const SMOOTHING_HELP: &str = "Takes the rattle out of the wheel, for every car. Higher: quieter, and the force \
                                  follows the car that many ms later. Off: NGP's force as it is.";

/// The advice at the sensitivity shown (`load::advice`).
fn status(page: &FfbPage) -> String {
    let percent = |share: f32| (share * 100.0).round() as i32;
    match load::advice(&page.load, page.value, page.linearity(), SENSITIVITY_RANGE) {
        Advice::DriveMore(seconds) => format!(
            "Drive a bit more on {} to see your steering load ({}/{} s)",
            surface(page),
            seconds.floor() as i32,
            load::ADVICE_SECONDS as i32
        ),
        Advice::Raise(maxed, to) => format!(
            "The wheel maxes out often ({} % of your driving): raise Sensitivity to about {to} %",
            percent(maxed)
        ),
        Advice::High(maxed, to) => format!(
            "Your usual cornering sits high in the wheel's range (maxed out {} %): raise Sensitivity to about {to} %",
            percent(maxed)
        ),
        Advice::Lower(to) => {
            format!(
                "Your cornering uses little of the wheel's range: lower Sensitivity to about {to} %, or raise Strength"
            )
        }
        Advice::Good(maxed) => format!("Good: your usual cornering sits mid-range (maxed out {} %)", percent(maxed)),
    }
}

/// The graph's load range: past where the wheel maxes out at the sensitivity shown, and past the load's last bin.
fn x_range(page: &FfbPage) -> f32 {
    let maxed = load::maxed_from(page.value, page.linearity());
    let last = page.load.tenths.iter().rposition(|t| *t > 0.0).map_or(0.0, |k| (k + 1) as f32 * load::BIN);
    (maxed * 1.4).max(last * 1.05).clamp(20.0, load::BINS as f32 * load::BIN)
}

/// Draws the graph into `rect`: the load's bars, the maxed-out region and the wheel's force (as linear as shown) at
/// the sensitivity shown; its legend under it.
fn graph(painter: &egui::Painter, rect: Rect, page: &FfbPage) {
    let x_max = x_range(page);
    let at =
        |x: f32, f: f32| Pos2::new(rect.min.x + rect.width() * (x / x_max).min(1.0), rect.max.y - rect.height() * f);
    let small = FontId::new(11.0, regular());
    let maxed = load::maxed_from(page.value, page.linearity());
    if maxed < x_max {
        painter.rect_filled(Rect::from_min_max(at(maxed, 1.0), rect.max), 0.0, MAXED);
        painter.text(at(maxed, 1.0) + Vec2::new(4.0, 14.0), Align2::LEFT_TOP, "maxed out", small.clone(), TEXT);
    }
    // Square-root heights: the cornering's tail shows next to the straights' near-zero load.
    let top = page.load.tenths.iter().copied().fold(0.0, f32::max).sqrt();
    for (k, t) in page.load.tenths.iter().enumerate().filter(|(_, t)| **t > 0.0) {
        let x0 = k as f32 * load::BIN;
        if x0 >= x_max {
            break;
        }
        let bar = Rect::from_min_max(at(x0, 0.85 * t.sqrt() / top), at(x0 + load::BIN, 0.0));
        painter.rect_filled(bar.shrink2(Vec2::new(0.5, 0.0)), 0.0, BARS);
    }
    let curve: Vec<Pos2> = (0..=80)
        .map(|k| k as f32 * x_max / 80.0)
        .map(|x| at(x, load::shaped(x, page.value, page.linearity())))
        .collect();
    painter.add(Shape::line(curve, Stroke::new(2.0, TEXT)));
    painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, DIM));
    painter.line_segment([rect.left_bottom(), rect.left_top()], Stroke::new(1.0, DIM));
    painter.text(rect.left_top() + Vec2::new(4.0, 0.0), Align2::LEFT_TOP, "wheel force", small.clone(), DIM);
    painter.text(rect.right_bottom() + Vec2::new(0.0, 2.0), Align2::RIGHT_TOP, "steering load", small.clone(), DIM);
    // The legend: the bars and the line.
    let mut x = rect.min.x;
    let y = rect.max.y + 22.0;
    for (bars, text) in [(true, "bars: your driving"), (false, "line: wheel force")] {
        if bars {
            painter.rect_filled(Rect::from_min_size(Pos2::new(x, y - 4.0), Vec2::new(10.0, 8.0)), 0.0, BARS);
        } else {
            painter.line_segment([Pos2::new(x, y), Pos2::new(x + 10.0, y)], Stroke::new(2.0, TEXT));
        }
        let r = painter.text(Pos2::new(x + 14.0, y), Align2::LEFT_CENTER, text, small.clone(), DIM);
        x = r.max.x + 14.0;
    }
}

/// Draws the page with its graph and advice.
pub fn paint(ctx: &egui::Context, screen: Rect, page: &FfbPage, device: Device) {
    let (painter, rest) = menu::paint(ctx, screen, &page.sheet(), device);
    graph(&painter, Rect::from_min_size(rest.min, Vec2::new(rest.width(), GRAPH)), page);
    let status = painter.layout(status(page), FontId::new(14.0, regular()), TEXT, rest.width());
    painter.galley(rest.min + Vec2::new(0.0, GRAPH + 38.0), status, TEXT);
}

#[cfg(test)]
mod tests {
    use super::super::menu::Moved;
    use super::*;
    use rbr_input::ffb::Options;
    use rbr_input::nav::Nav;

    /// The value shown in `row`.
    fn value(page: &FfbPage, row: Row) -> String {
        let at = page.rows().iter().position(|&r| r == row).unwrap();
        match page.sheet().rows.remove(at).control {
            Control::Slider(slider) => slider.value,
            Control::Choice(name) => name,
            Control::Switch(on) => if on { "on" } else { "off" }.into(),
            _ => String::new(),
        }
    }

    #[test]
    fn the_sensitivity_steps_within_its_range_and_resets() {
        let mut p = FfbPage::new(0, 280, false, 280);
        assert_eq!(
            (label(&p, Row::Sensitivity), value(&p, Row::Sensitivity)),
            ("Sensitivity, gravel".into(), "280 %".into())
        );
        assert!(!p.rows().contains(&Row::Reset), "nothing to reset");
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        assert_eq!((p.value, p.own), (285, true));
        for _ in 0..100 {
            p.nav(Nav::Right);
        }
        assert_eq!(p.value, *SENSITIVITY_RANGE.end());
        assert_eq!(p.nav(Nav::Right), None);
        // Reset: every car's again, once (past Strength, Smoothing and Force).
        for _ in 0..4 {
            p.nav(Nav::Down);
        }
        assert_eq!(p.nav(Nav::Select), Some(Moved::Changed));
        assert_eq!((p.value, p.own, p.row()), (280, false, Row::Sensitivity));
        assert!(!p.rows().contains(&Row::Reset));
        // Back and the back leave; Up from the top wraps to Back.
        let mut p = FfbPage::new(2, 15, true, 100);
        assert_eq!(p.nav(Nav::Left), Some(Moved::Changed));
        assert_eq!(p.nav(Nav::Left), None, "at the range's start");
        assert_eq!(p.nav(Nav::Up), None);
        assert_eq!(p.row(), Row::Back);
        assert_eq!((p.nav(Nav::Select), p.nav(Nav::Back)), (Some(Moved::Left), Some(Moved::Left)));
    }

    #[test]
    fn the_strength_steps_from_none_to_full() {
        let mut p = FfbPage::new(0, 280, false, 280);
        p.nav(Nav::Down);
        assert_eq!((p.row(), value(&p, Row::Strength)), (Row::Strength, "100 %".into()));
        assert_eq!(p.nav(Nav::Right), None);
        assert_eq!(p.nav(Nav::Left), Some(Moved::Changed));
        assert_eq!((p.strength, p.value, p.own), (95, 280, false));
        for _ in 0..30 {
            p.nav(Nav::Left);
        }
        assert_eq!(p.strength, 0);
    }

    #[test]
    fn the_smoothing_steps_from_off_to_its_most() {
        let mut p = FfbPage::new(0, 280, false, 280);
        p.nav(Nav::Down);
        p.nav(Nav::Down);
        assert_eq!((p.row(), value(&p, Row::Smoothing)), (Row::Smoothing, "Off".into()));
        assert_eq!(p.nav(Nav::Left), None);
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        assert_eq!((p.smoothing, value(&p, Row::Smoothing), p.strength, p.own), (2, "2 ms".into(), 100, false));
        for _ in 0..30 {
            p.nav(Nav::Right);
        }
        assert_eq!(p.smoothing, *SMOOTHING_RANGE.end());
    }

    /// The force switches between NGP's and the tyres', which bring the texture row and a straight line; the model's rows say what they are.
    #[test]
    fn the_force_model_switches_and_brings_its_rows() {
        let mut p = FfbPage::new(0, 280, false, 280);
        for _ in 0..3 {
            p.nav(Nav::Down);
        }
        assert_eq!((p.row(), value(&p, Row::Force), p.linearity()), (Row::Force, "NGP 7".into(), 0));
        assert!(!p.rows().contains(&Row::Texture));
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        assert_eq!((value(&p, Row::Force), p.linearity()), ("From the tyres".into(), 100));
        assert_eq!(p.rows(), [Row::Sensitivity, Row::Strength, Row::Smoothing, Row::Force, Row::Texture, Row::Back]);
        p.nav(Nav::Down);
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        let model = Model { tyres: true, surface: true, ..Model::default() };
        assert_eq!((p.model, value(&p, Row::Texture)), (model, "on".into()));
        // NGP's again keeps the texture for the next time.
        p.nav(Nav::Up);
        assert_eq!(p.nav(Nav::Left), Some(Moved::Changed));
        assert_eq!((p.model, p.rows().len()), (Model { tyres: false, ..model }, 5));
        assert_eq!((model.bits(), Model::default().bits()), (5, 0));
    }

    /// On the physical car the force is the tyres' line whatever the switches were, so the page shows no choice of it; its
    /// parts on trial switch on their own, off to start with. NGP's car has none of them.
    #[test]
    fn the_physical_car_has_its_parts_in_place_of_the_force() {
        let mut p = FfbPage::new(0, 280, false, 280);
        assert!(!p.rows().iter().any(|r| matches!(r, Row::Part(_))));
        p.model = Model { physical: true, tyres: true, surface: true, ..Model::default() };
        assert_eq!(p.linearity(), 100);
        assert!(!p.rows().iter().any(|r| matches!(r, Row::Force | Row::Texture)));
        p.nav(Nav::Down);
        p.nav(Nav::Down);
        for (k, (_, about)) in PARTS.iter().enumerate() {
            p.nav(Nav::Down);
            assert_eq!((p.row(), value(&p, Row::Part(k)), help(&p)), (Row::Part(k), "off".into(), (*about).into()));
            assert_eq!((p.nav(Nav::Right), value(&p, Row::Part(k))), (Some(Moved::Changed), "on".into()));
            assert_eq!(p.model.parts.iter().filter(|on| **on).count(), 1);
            assert_eq!(p.nav(Nav::Left), Some(Moved::Changed));
        }
    }

    /// A page on tarmac at `value` over a load of `seconds` at x 42.5 (suggested 100 %).
    fn page(value: i32, seconds: f32) -> FfbPage {
        let mut session = Session::load(None, Some("rsf-81".into()), &Options::default(), [100; 3]);
        let mut stored = Load::default();
        stored.add(40.0, seconds);
        session.loads.cars.insert(("rsf-81".into(), 1), stored);
        FfbPage { value, own: true, ..FfbPage::of(&session, 1) }
    }

    #[test]
    fn the_status_says_what_to_do() {
        assert_eq!(status(&page(100, 12.5)), "Drive a bit more on tarmac to see your steering load (12/20 s)");
        assert_eq!(
            status(&page(30, 30.0)),
            "The wheel maxes out often (100 % of your driving): raise Sensitivity to about 100 %"
        );
        assert_eq!(
            status(&page(65, 30.0)),
            "Your usual cornering sits high in the wheel's range (maxed out 0 %): raise Sensitivity to about 100 %"
        );
        assert_eq!(
            status(&page(145, 30.0)),
            "Your cornering uses little of the wheel's range: lower Sensitivity to about 100 %, or raise Strength"
        );
        // Near the suggestion, a little below or above it, is good.
        for value in [70, 100, 140] {
            assert_eq!(status(&page(value, 30.0)), "Good: your usual cornering sits mid-range (maxed out 0 %)");
        }
        // The graph reaches past where the wheel maxes out.
        assert!(x_range(&page(200, 30.0)) > load::ratio_at(load::MAXED, 200));
    }

    #[test]
    fn use_suggested_is_one_select_away() {
        // Not with too little driving, nor at the suggestion already.
        assert!(!page(100, 12.5).rows().contains(&Row::UseSuggested));
        assert!(!page(100, 30.0).rows().contains(&Row::UseSuggested));
        let mut p = page(155, 30.0);
        assert_eq!(
            p.rows(),
            [Row::Sensitivity, Row::UseSuggested, Row::Strength, Row::Smoothing, Row::Force, Row::Reset, Row::Back]
        );
        p.nav(Nav::Down);
        assert_eq!((p.row(), label(&p, Row::UseSuggested)), (Row::UseSuggested, "Use suggested (100 %)".into()));
        assert_eq!(p.nav(Nav::Select), Some(Moved::Changed));
        assert_eq!((p.value, p.own, p.row()), (100, true, Row::Sensitivity));
        assert!(!p.rows().contains(&Row::UseSuggested));
        assert_eq!(
            help(&p),
            "Higher feels lighter, lower feels heavier. Set it for each car until the wheel rarely maxes out."
        );
        p.nav(Nav::Down);
        assert_eq!(
            (p.row(), help(&p)),
            (Row::Strength, "How strong the wheel is, for every car. Set it once for your wheel.".into())
        );
        // At the cap the label says it is the most.
        let mut heavy = Load::default();
        heavy.add(300.0, 30.0);
        let p = FfbPage { load: heavy, ..page(100, 30.0) };
        assert_eq!(label(&p, Row::UseSuggested), "Use suggested (500 %, the most)");
    }
}
