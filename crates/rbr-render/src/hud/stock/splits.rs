//! The split panels (`crate::hud::splits`): under the clock a row for the gap to the ghost (ours) and one for a passed
//! split's time and difference; once the race is over the stage's result, its time with the penalties and the
//! difference to its reference over a table of the splits and the time: this run's, with `--saves` the stage record's
//! and the personal best's (`CQRResultUI::Vf40` 0x5c3b10), and the differences; and a retired race's end page. The
//! layout is ours.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};
use rbr_lang::t;
use rbr_recording::splits::Splits;

use super::{figure, figures, gain, top, ACCENT, AHEAD, ALERT, DIM, EMPTY, LAMP_ON, PANEL, RADIUS, TEXT};
use crate::fonts::{medium, regular, semibold};
use crate::hud::splits::{self, difference, end_page_title, signed, verdict_text};
use crate::hud::time_label;

/// The panel's top, points: below the pace card. Its padding, a table row's height, and the widths of its names and of
/// each of its times.
const TOP: f32 = 176.0;
const PAD: f32 = 26.0;
const ROW: f32 = 24.0;
const NAMES: f32 = 210.0;
const COLUMN: f32 = 86.0;

/// Whether `record` has an end page to show ([`page`]): once the race is over, as the car still drives from the finish
/// line to the stage's end. A school drive has none: the lesson ends on its verdict panel (`super::school`).
pub fn has_page(record: &Splits, school: bool) -> bool {
    record.over && !school
}

/// Draws `record`'s result or end page over the top of `screen` ([`has_page`]); `page` is the race's end page once it
/// is over (FLW1).
pub fn page(painter: &Painter, screen: Rect, record: &Splits, page: Option<u32>) {
    if record.retired {
        retired(painter, screen, record, page);
    } else {
        result(painter, screen, record);
    }
}

/// Draws the time behind the ghost (`gap`, negative ahead of it) as a row under the clock, its top left at `at`; the
/// top of the space under it.
pub fn ghost_gap(painter: &Painter, at: Pos2, gap: f32) -> f32 {
    top::row(painter, at, t!("ingame.results.ghost"), &[(signed(gap), gain(gap))])
}

/// Draws the split `record` has just passed, when there is one, as a row with its top left at `at` (under the clock):
/// its number, its time and the difference.
pub fn passed(painter: &Painter, at: Pos2, record: &Splits) {
    if let Some((number, split)) = splits::flash(record) {
        let time = (time(split.time), TEXT);
        let difference = difference(&split).map(|d| (signed(d), gain(d)));
        let texts: Vec<_> = difference.into_iter().chain([time]).collect();
        top::row(painter, at, &t!("ingame.results.split", number = number), &texts);
    }
}

/// A time that there is, else a dash.
fn time(seconds: Option<f32>) -> String {
    let there = seconds.filter(|t| *t > 0.0 && t.is_finite());
    there.map_or("–".to_owned(), |t| time_label(f64::from(t)))
}

/// A panel `size` large in the top middle, `title` in it under a line of `accent`; where the rest goes.
fn panel(painter: &Painter, screen: Rect, size: Vec2, title: &str, accent: Color32) -> Rect {
    let at = Pos2::new(screen.center().x - size.x / 2.0, screen.min.y + TOP);
    let panel = Rect::from_min_size(at, size);
    painter.rect_filled(panel, RADIUS, PANEL);
    let inner = panel.shrink2(Vec2::new(PAD, 20.0));
    painter.rect_filled(Rect::from_min_size(inner.min, Vec2::new(28.0, 3.0)), 0.0, accent);
    let title_at = inner.min + Vec2::new(0.0, 10.0);
    painter.text(title_at, Align2::LEFT_TOP, title, FontId::new(20.0, semibold()), TEXT);
    Rect::from_min_max(inner.min + Vec2::new(0.0, 40.0), inner.max)
}

/// A row of the result's table: its name, what goes small after that, and its cells, all in their colours.
struct Line {
    name: &'static str,
    of: String,
    cells: Vec<(String, Color32)>,
}

/// The stage's result.
fn result(painter: &Painter, screen: Rect, record: &Splits) {
    let n = record.splits.len();
    let line = |name, of: &str, splits: &dyn Fn(usize) -> Option<f32>, total: f32, colour: Color32| {
        let times = (0..n).map(splits).chain([Some(total)]);
        Line { name, of: of.to_owned(), cells: times.map(|t| (time(t), colour)).collect() }
    };
    let mut lines = vec![line(t!("ingame.results.this_run"), "", &|i| record.splits[i].time, record.race_time, TEXT)];
    let difference_at_finish = record.reference_finish.map(|reference| record.race_time - reference);
    let differences: Vec<_> = record.splits.iter().map(difference).chain([difference_at_finish]).collect();
    if differences.iter().any(Option::is_some) {
        let cell = |d: Option<f32>| d.map_or((String::new(), DIM), |d| (signed(d), gain(d)));
        let cells = differences.into_iter().map(cell).collect();
        lines.push(Line { name: t!("ingame.results.difference"), of: String::new(), cells });
    }
    if let Some(standing) = &record.standing {
        // A stage nobody has a record on has an infinite one.
        let (held, best) = (Some(&standing.record).filter(|r| r.time.is_finite()), &standing.personal);
        for (name, mark) in
            [(t!("ingame.results.stage_record"), held), (t!("ingame.results.personal_best"), best.as_ref())]
        {
            if let Some(mark) = mark {
                lines.push(line(name, &mark.holder, &|i| mark.splits.get(i).copied(), mark.time, DIM));
            }
        }
    }

    let message = record.standing.as_ref().and_then(verdict_text);
    let penalties = (record.penalties > 0.0)
        .then(|| t!("ingame.results.penalties_included", seconds = format_args!("{:.0}", record.penalties)));
    let within = NAMES + COLUMN * (n + 1) as f32;
    let width = within + 2.0 * PAD;
    let notes: Vec<_> = [(message, AHEAD), (penalties, ALERT)]
        .into_iter()
        .filter_map(|(note, colour)| Some(painter.layout(note?, FontId::new(14.0, medium()), colour, within)))
        .collect();
    let noted: f32 = notes.iter().map(|note| note.size().y + 5.0).sum();
    let height = 80.0 + 48.0 + noted + 12.0 + ROW * (lines.len() + 1) as f32 + 2.0;
    let inner = panel(painter, screen, Vec2::new(width, height), t!("ingame.results.stage_result"), ACCENT);

    // The time, and at its right the difference to what it is measured against.
    let text = |at: Pos2, align: Align2, text: &str, font: FontId, colour: Color32| {
        painter.text(at, align, text, font, colour);
    };
    let label = time(Some(record.race_time));
    let (whole, hundredths) = label.split_at(label.find('.').unwrap_or(label.len()));
    figure(painter, inner.min, Align2::LEFT_TOP, whole, hundredths, 36.0, TEXT);
    if let Some((gap, reference)) = difference_at_finish.zip(record.reference_finish) {
        let right = Pos2::new(inner.max.x, inner.min.y + 4.0);
        figure(painter, right, Align2::RIGHT_TOP, &signed(gap), "", 21.0, gain(gap));
        let to = t!("ingame.results.to_reference", time = time(Some(reference)));
        text(right + Vec2::new(0.0, 26.0), Align2::RIGHT_TOP, &to, FontId::new(12.5, regular()), DIM);
    }
    let mut y = inner.min.y + 48.0;
    for note in notes {
        let height = note.size().y + 5.0;
        painter.galley(Pos2::new(inner.min.x, y), note, TEXT);
        y += height;
    }

    // The table, a rule under its head.
    y += 6.0;
    let cell = |k: usize| inner.max.x - COLUMN * (n - k) as f32;
    let small = FontId::new(12.5, regular());
    for k in 0..=n {
        let name =
            if k == n { t!("ingame.results.time").to_owned() } else { t!("ingame.results.split", number = k + 1) };
        text(Pos2::new(cell(k), y + ROW / 2.0), Align2::RIGHT_CENTER, &name, small.clone(), DIM);
    }
    y += ROW;
    painter.hline(inner.x_range(), y, (1.0, EMPTY));
    y += 2.0;
    for Line { name, of, cells } in lines {
        let at = Pos2::new(inner.min.x, y + ROW / 2.0);
        let ink = cells.last().map_or(DIM, |(_, colour)| if *colour == TEXT { TEXT } else { DIM });
        let after = painter.text(at, Align2::LEFT_CENTER, name, FontId::new(14.0, medium()), ink).max.x;
        text(Pos2::new(after + 8.0, at.y + 0.5), Align2::LEFT_CENTER, &of, small.clone(), DIM);
        for (k, (value, colour)) in cells.into_iter().enumerate() {
            let value = [(value.as_str(), FontId::new(14.0, medium()), colour)];
            figures(painter, Pos2::new(cell(k), at.y), Align2::RIGHT_CENTER, &value);
        }
        y += ROW;
    }
}

/// A retired race (DNF): the end page's title and the race time it was given up at.
fn retired(painter: &Painter, screen: Rect, record: &Splits, page: Option<u32>) {
    let inner = panel(painter, screen, Vec2::new(380.0, 100.0), end_page_title(page), LAMP_ON);
    let line = t!("ingame.results.no_time", time = time_label(f64::from(record.race_time)));
    painter.text(inner.min, Align2::LEFT_TOP, line, FontId::new(15.0, regular()), DIM);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_result_waits_for_the_end_of_the_stage_past_the_finish_line() {
        let finished = Splits { finished: true, ..Splits::default() };
        assert!(!has_page(&finished, false), "over the road while the car drives on");
        assert!(has_page(&Splits { over: true, ..finished }, false));
    }
}
