//! The middle of the screen: the race's calls (the countdown's plaque, FALSE START, WRONG WAY, the rally's false-start
//! warning) and the pace stack, and the messages.

use egui::{FontId, Painter, Pos2, Rect, Vec2};

use super::{countdown, pace, ALERT, LAMP_ON, MARGIN, PANEL, RADIUS, TEXT};
use crate::fonts::{medium, semibold};
use crate::hud::model::StackNote;
use crate::hud::{countdown_call, Part, Readout, FALSE_START_WARNINGS, REFERENCE_HEIGHT, WRONG_WAY};

/// Lines of `text` on a panel centred at `at`, a mark in the alerts' colour before them.
pub fn notice(painter: &Painter, at: Pos2, text: &str, alpha: f32) {
    let ink = TEXT.gamma_multiply(alpha);
    let text = painter.layout_no_wrap(text.to_owned(), FontId::new(17.0, medium()), ink);
    let panel = Rect::from_center_size(at, text.size() + Vec2::new(48.0, 14.0));
    painter.rect_filled(panel, RADIUS, PANEL.gamma_multiply(alpha));
    let mark = Rect::from_min_size(panel.min + Vec2::splat(8.0), Vec2::new(3.0, panel.height() - 16.0));
    painter.rect_filled(mark, 1.5, ALERT.gamma_multiply(alpha));
    painter.galley(panel.center() - text.size() / 2.0, text, ink);
}

/// A call the driver must not miss: `text` on a red plate centred at `at`.
fn plate(painter: &Painter, at: Pos2, text: &str, alpha: f32) {
    let ink = TEXT.gamma_multiply(alpha);
    let text = painter.layout_no_wrap(text.to_owned(), FontId::new(36.0, semibold()), ink);
    let plate = Rect::from_center_size(at, text.size() + Vec2::new(56.0, 14.0));
    painter.rect_filled(plate, RADIUS, LAMP_ON.gamma_multiply(0.92 * alpha));
    painter.galley(plate.center() - text.size() / 2.0, text, ink);
}

/// The race's calls, which stay where they are: the countdown, FALSE START, WRONG WAY, the rally's false-start
/// warning, and the pace stack.
pub fn calls(painter: &Painter, screen: Rect, r: &Readout) {
    let s = &r.state;
    let at = |down: f32| Pos2::new(screen.center().x, screen.min.y + screen.height() * down);
    // A lesson has no countdown: its confirm drives at once (the clock's word stays at the reset).
    if s.school.is_none() {
        if let Some(call) = r.race.as_ref().and_then(countdown_call) {
            countdown::paint(painter, at(0.3) + Vec2::new(0.0, 20.0), &call);
        }
    }
    if let Some(alpha) = s.false_start {
        plate(painter, at(0.42), "FALSE START", alpha);
    }
    if let Some(alpha) = s.wrong_way {
        plate(painter, at(0.52), WRONG_WAY, alpha);
    }
    if let Some((count, alpha)) = s.warning {
        // The game's own panel is never more than half opaque; its text is at the fade's full strength.
        let text = FALSE_START_WARNINGS[usize::from(count.clamp(1, 3)) - 1];
        notice(painter, at(0.78), text, (alpha * 2.0).min(1.0));
    }
    if !s.stack.is_empty() {
        paint_stack(painter, screen, &s.stack);
    }
}

/// The stand-still and car-problem message ([`Part::Messages`]).
pub fn message(painter: &Painter, screen: Rect, r: &Readout) {
    if let Some((message, alpha)) = r.state.message.filter(|_| r.parts.shows(Part::Messages)) {
        let at = Pos2::new(screen.center().x, screen.min.y + screen.height() * 0.62);
        notice(painter, at, message.text(), alpha);
    }
}

/// Points of the 480-line screen the game lays the HUD out on.
const GAME_POINT: f32 = REFERENCE_HEIGHT / 480.0;

/// The pace stack (`HUD::Update`, `PN_STACK`): a column of small symbols at the right (x 605 of 640), the next note at
/// y 190 + 46 times the way covered to it, the passed one 44 below it, the later ones above, 3 apart. The positions
/// and the symbols are the game's.
fn paint_stack(painter: &Painter, screen: Rect, stack: &[StackNote]) {
    let size = pace::SIZE * 0.6;
    let x = screen.max.x - MARGIN - size.x / 2.0;
    let fraction = stack.first().map_or(1.0, |n| n.fraction);
    let mut y = screen.min.y + (190.0 + 46.0 * fraction) * GAME_POINT;
    for note in stack {
        let at = if note.passed { y + 44.0 * GAME_POINT } else { y };
        let rect = Rect::from_center_size(Pos2::new(x, at), size);
        painter.rect_filled(rect.expand(4.0), RADIUS, PANEL.gamma_multiply(note.alpha));
        pace::paint(painter, rect, &note.symbol, (note.alpha * 2.0).min(1.0));
        if !note.passed {
            y -= size.y + 3.0 * GAME_POINT + 8.0;
        }
    }
}
