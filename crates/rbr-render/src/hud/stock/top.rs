//! The top left clock, with its rows under it, and the stage's progress across the top.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};

use super::{caption, figure, figures, gain, ACCENT, AHEAD, ALERT, BEHIND, DIM, EMPTY, MARGIN, PANEL, RADIUS, TEXT};
use crate::fonts::medium;
use crate::hud::laps::{LapClock, Tone};
use crate::hud::splits::difference;
use crate::hud::{Part, Readout};

/// The clock's width, a row's height under it and the gap between them, points.
const WIDTH: f32 = 210.0;
const TIME: f32 = 48.0;
const ROW: f32 = 22.0;
const GAP: f32 = 2.0;
/// The progress bar's share of the screen's width, and the room at either end of it for a distance.
const BAR: f32 = 0.38;
const END: f32 = 62.0;

/// The clock ([`Readout::clock`]): its name over the time in large digits, and a row for each note. The top of the
/// space under it.
pub fn clock(painter: &Painter, screen: Rect, r: &Readout) -> f32 {
    if !r.parts.shows(Part::Clock) {
        return screen.min.y + MARGIN;
    }
    let clock = r.clock();
    let mut at = time(painter, screen, clock.title, &clock.time);
    for (name, amount) in clock.notes {
        at.y = row(painter, at, name, &[(amount, ALERT)]);
    }
    at.y
}

/// The lap clock of a circuit session ([`crate::hud::laps::clock`]) in the clock's place: the lap over its time in large
/// digits and a row each for the sector just passed, the last lap and the best. The top of the space under it.
pub fn lap_clock(painter: &Painter, screen: Rect, lap: &LapClock) -> f32 {
    let mut at = time(painter, screen, &lap.title, &lap.time);
    for lap_row in &lap.rows {
        let texts: Vec<(String, Color32)> =
            lap_row.values.iter().map(|(text, tone)| (text.clone(), colour(*tone))).collect();
        at.y = row(painter, at, &lap_row.name, &texts);
    }
    at.y
}

/// The clock itself: `title` over `time`, its thousandths small; where its first row goes.
fn time(painter: &Painter, screen: Rect, title: &str, time: &str) -> Pos2 {
    let place = Rect::from_min_size(screen.min + Vec2::splat(MARGIN), Vec2::new(WIDTH, TIME));
    painter.rect_filled(place, RADIUS, PANEL);
    caption(painter, place.min + Vec2::new(10.0, 4.0), Align2::LEFT_TOP, title);
    let (minutes, thousandths) = time.split_at(time.find('.').unwrap_or(time.len()));
    let at = place.left_bottom() + Vec2::new(10.0, 1.0);
    figure(painter, at, Align2::LEFT_BOTTOM, minutes, thousandths, 27.0, TEXT);
    place.left_bottom() + Vec2::new(0.0, GAP)
}

/// A value's colour by its tone.
fn colour(tone: Tone) -> Color32 {
    match tone {
        Tone::Normal => TEXT,
        Tone::Dim => DIM,
        Tone::Ahead => AHEAD,
        Tone::Behind => BEHIND,
    }
}

/// A row under the clock, its top left at `at`: `name` at its left and `texts` from its right edge leftwards, each in
/// its colour. The top of the space under it.
pub fn row(painter: &Painter, at: Pos2, name: &str, texts: &[(String, Color32)]) -> f32 {
    let row = Rect::from_min_size(at, Vec2::new(WIDTH, ROW));
    painter.rect_filled(row, RADIUS, PANEL);
    caption(painter, row.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, name);
    let mut right = row.max.x - 10.0;
    for (text, colour) in texts {
        let at = Pos2::new(right, row.center().y);
        let text = [(text.as_str(), FontId::new(14.0, medium()), *colour)];
        right = figures(painter, at, Align2::RIGHT_CENTER, &text).min.x - 10.0;
    }
    row.max.y + GAP
}

/// The stage's progress across the top: the distance driven at the left, the stage's length at the right, between them
/// the bar with the car on it and a mark for each split, in the colour of its difference once passed.
pub fn progress(painter: &Painter, screen: Rect, r: &Readout) {
    let s = &r.state;
    // A circuit session has no stage to progress along: its lap clock stands in the clock's place.
    if !r.parts.shows(Part::Progress) || s.helicopter || s.laps.is_some() {
        return;
    }
    let Some((car, splits)) = &s.progress else { return };
    let middle = Pos2::new(screen.center().x, screen.min.y + MARGIN + 11.0);
    let bar = Rect::from_center_size(middle, Vec2::new(screen.width() * BAR, 4.0));
    painter.rect_filled(Rect::from_center_size(middle, Vec2::new(bar.width() + 2.0 * END, ROW)), RADIUS, PANEL);
    let at = |share: f32| Pos2::new(bar.min.x + bar.width() * share.clamp(0.0, 1.0), middle.y);
    painter.rect_filled(bar, 2.0, EMPTY);
    painter.rect_filled(Rect::from_min_max(bar.min, Pos2::new(at(*car).x, bar.max.y)), 2.0, ACCENT);
    for (k, split) in splits.iter().enumerate() {
        let passed = r.splits.as_ref().and_then(|record| difference(record.splits.get(k)?));
        let mark = Rect::from_center_size(at(*split), Vec2::new(3.0, 12.0));
        painter.rect_filled(mark, 1.5, passed.map_or(DIM, gain));
    }
    painter.circle(at(*car), 5.5, TEXT, (2.0, Color32::from_black_alpha(200)));
    if let Some((driven, to_go)) = s.odometer {
        distance(painter, bar.left_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, driven, r.mph);
        if let Some(to_go) = to_go {
            let length = driven + to_go.max(0.0);
            distance(painter, bar.right_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, length, r.mph);
        }
    }
}

/// A distance in km (or miles with `mph`, the speed's unit; ours) to one decimal.
fn distance(painter: &Painter, at: Pos2, align: Align2, metres: f32, mph: bool) {
    let (distance, unit) = if mph { (metres / 1609.344, " mi") } else { (metres / 1000.0, " km") };
    figure(painter, at, align, &format!("{distance:.1}"), unit, 14.0, TEXT);
}
