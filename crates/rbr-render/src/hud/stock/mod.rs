//! Our HUD's look (decision 2026-10-17: modern and simple, with every feature of the original; the layout after EA
//! WRC): the clock at the top left with the gap to the ghost and a passed split under it and the stage's progress
//! across the top (`top`, `splits`), the frame rate at the top right, the pace card, result panels and the race's
//! calls in the middle (`centre`, `splits`, `countdown`), the dial at the bottom right (`dial`), the car's status at
//! the bottom left (`car_status`) and the telemetry the player asked for beside the dial and under the status
//! (`telemetry`). Shapes and the launcher's font on the menu's dark panels, not the minidash or digidash art: the
//! figures heavy, their names and units small and dim, colour only where it says something. The pace notes are our
//! vector icons (`pace_vector`).

use crate::fonts::{medium, regular, semibold};
use egui::{Align2, Color32, FontId, Pos2, Rect, Vec2};
use rbr_lang::t;

use super::laps;
use super::layout::Layout;
use super::retire::PAGE_FAILED;
use super::{Hud, Part, Readout};

mod car_status;
mod card;
mod centre;
mod countdown;
mod dial;
pub mod pace;
mod pace_vector;
mod splits;
mod telemetry;
mod top;

/// Margin, padding and corner radius, points.
const MARGIN: f32 = 20.0;
const PAD: f32 = 12.0;
const RADIUS: f32 = 5.0;
/// The panels' fill, the accent, the text and the captions; what is not filled of a bar or an arc.
const PANEL: Color32 = Color32::from_rgba_premultiplied(9, 10, 12, 205);
pub(super) const ACCENT: Color32 = Color32::from_rgb(255, 196, 0);
const TEXT: Color32 = Color32::from_gray(248);
const DIM: Color32 = Color32::from_gray(172);
const EMPTY: Color32 = Color32::from_rgba_premultiplied(50, 50, 50, 50);
/// A lit lamp, the redline and the warnings; the messages and penalties.
pub(super) const LAMP_ON: Color32 = Color32::from_rgb(235, 60, 50);
const ALERT: Color32 = Color32::from_rgb(240, 160, 60);
/// Ahead of the time compared with, and behind it.
const AHEAD: Color32 = Color32::from_rgb(90, 215, 110);
const BEHIND: Color32 = Color32::from_rgb(245, 95, 80);

/// Our HUD, with our vector pace icons.
#[derive(Default)]
pub struct Stock {
    /// Where each part was last drawn, by its index in [`Part::ALL`]; `None` for one that drew nothing.
    bounds: [Option<Rect>; Part::ALL.len()],
}

impl Hud for Stock {
    /// Each part where its layout puts it ([`Readout::layout`]).
    fn paint(&mut self, ctx: &egui::Context, r: &Readout) {
        let (painter, screen) = (&ctx.layer_painter(egui::LayerId::background()), ctx.content_rect());
        let bounds = &mut self.bounds;
        *bounds = [None; Part::ALL.len()];
        let mut part = |part: Part, paint: &mut dyn FnMut()| {
            bounds[part as usize] = placed(painter, screen, &r.layout, part, paint);
        };

        // Top right: the rendered frames per second, when the viewer measures them. Ours.
        if let Some(fps) = r.fps {
            let at = Pos2::new(screen.max.x - MARGIN - 8.0, screen.min.y + MARGIN + 11.0);
            let under = painter.add(egui::Shape::Noop);
            let drawn = figure(painter, at, Align2::RIGHT_CENTER, &format!("{fps:.0}"), " fps", 15.0, TEXT);
            let pill = Rect::from_x_y_ranges(drawn.min.x - 8.0..=at.x + 8.0, at.y - 11.0..=at.y + 11.0);
            painter.set(under, egui::Shape::rect_filled(pill, RADIUS, PANEL));
        }

        let school = r.state.school.is_some();
        // A car that cannot go on after the finish has its own page (`super::retire`), the stage's time on it.
        let failed = r.state.end_page == Some(PAGE_FAILED);
        let page = r.splits.as_ref().filter(|record| !failed && splits::has_page(record, school));
        part(Part::Clock, &mut || {
            // A circuit session's lap clock stands in the clock's place, its own rows under it and no split rows.
            if let Some(lap) = r.state.laps.as_ref().and_then(laps::clock) {
                if r.parts.shows(Part::Clock) {
                    top::lap_clock(painter, screen, &lap);
                }
                return;
            }
            let mut at = Pos2::new(screen.min.x + MARGIN, top::clock(painter, screen, r));
            if !r.parts.shows(Part::Splits) {
                return;
            }
            if let Some(gap) = r.ghost_gap {
                at.y = splits::ghost_gap(painter, at, gap);
            }
            if let Some(record) = r.splits.as_ref().filter(|_| page.is_none()) {
                splits::passed(painter, at, record);
            }
        });
        if let Some(record) = page {
            splits::page(painter, screen, record, r.state.end_page);
        }
        // `HUD::Update` draws nothing while the rescue helicopter flies; the caption is ours.
        if r.state.helicopter && r.state.end_page.is_none() {
            let at = Pos2::new(screen.center().x, screen.min.y + MARGIN + 17.0);
            centre::notice(painter, at, t!("ingame.messages.helicopter_called"), 1.0);
            return;
        }
        part(Part::Progress, &mut || top::progress(painter, screen, r));
        part(Part::Pace, &mut || card::paint(painter, screen, r));
        part(Part::Messages, &mut || centre::message(painter, screen, r));
        centre::calls(painter, screen, r);
        // The telemetry's cards stand beside the dial and the car's status over the trace before the layout moves
        // them, whichever of them show.
        let mut dial = screen.max.x;
        part(Part::Dash, &mut || dial = dial::paint(painter, screen, r));
        part(Part::Tyres, &mut || telemetry::tyres(painter, screen, dial, r));
        let mut bottom = screen.max.y;
        part(Part::Trace, &mut || bottom = telemetry::trace(painter, screen, r));
        part(Part::Car, &mut || {
            if r.parts.shows(Part::Car) {
                let screen = Rect::from_min_max(screen.min, Pos2::new(screen.max.x, bottom));
                car_status::paint(painter, screen, &r.state);
            }
        });
    }

    fn bounds(&self, part: Part) -> Option<Rect> {
        self.bounds[part as usize]
    }
}

/// Paints a part and puts what it drew where `layout` has it ([`Layout::place`]); where that is, `None` when it drew
/// nothing.
fn placed(painter: &egui::Painter, screen: Rect, layout: &Layout, part: Part, paint: &mut dyn FnMut()) -> Option<Rect> {
    let start = painter.add(egui::Shape::Noop);
    paint();
    let end = painter.add(egui::Shape::Noop);
    painter.ctx().graphics_mut(|graphics| {
        let list = graphics.entry(painter.layer_id());
        let drawn = list.all_entries().take(end.0).skip(start.0 + 1);
        let bounds = drawn.map(|s| s.shape.visual_bounding_rect()).filter(Rect::is_positive).reduce(Rect::union)?;
        let place = layout.place(part, bounds, screen);
        if place != egui::emath::TSTransform::IDENTITY {
            list.transform_range(start, end, place);
        }
        Some(place * bounds)
    })
}

/// The colour of `seconds` to the time compared with: ahead of it (negative) or behind.
fn gain(seconds: f32) -> Color32 {
    if seconds < 0.0 {
        AHEAD
    } else {
        BEHIND
    }
}

/// A figure's small name.
fn caption(painter: &egui::Painter, at: Pos2, align: Align2, text: &str) -> Rect {
    painter.text(at, align, text, FontId::new(12.0, regular()), DIM)
}

/// `number` in the heavy face with `unit` small after it, aligned at `at` ([`figures`]).
fn figure(
    painter: &egui::Painter,
    at: Pos2,
    align: Align2,
    number: &str,
    unit: &str,
    size: f32,
    colour: Color32,
) -> Rect {
    let unit = (unit, FontId::new(size * 0.6, medium()), colour.gamma_multiply(0.7));
    figures(painter, at, align, &[(number, FontId::new(size, semibold()), colour), unit])
}

/// `texts` one after the other on one baseline, aligned at `at`, each digit in a cell of its font's one width, so that
/// they line up under each other and do not jitter as they change; where they stand.
fn figures(painter: &egui::Painter, at: Pos2, align: Align2, texts: &[(&str, FontId, Color32)]) -> Rect {
    let mut laid = Vec::new();
    for (text, font, colour) in texts {
        let cell = painter.layout_no_wrap("0".to_owned(), font.clone(), *colour).size().x;
        laid.extend(text.chars().map(|c| {
            let galley = painter.layout_no_wrap(c.to_string(), font.clone(), *colour);
            let width = if c.is_ascii_digit() { cell } else { galley.size().x };
            (galley, width, *colour)
        }));
    }
    let baseline = |galley: &egui::Galley| {
        galley.rows.first().and_then(|row| Some(row.pos.y + row.glyphs.first()?.pos.y)).unwrap_or_default()
    };
    let width = laid.iter().map(|(_, width, _)| width).sum();
    let (height, line) = laid.first().map_or((0.0, 0.0), |(galley, ..)| (galley.size().y, baseline(galley)));
    let place = align.anchor_size(at, Vec2::new(width, height));
    let mut x = place.min.x;
    for (galley, width, colour) in laid {
        let at = Pos2::new(x + (width - galley.size().x) / 2.0, place.min.y + line - baseline(&galley));
        painter.galley(at, galley, colour);
        x += width;
    }
    place
}
