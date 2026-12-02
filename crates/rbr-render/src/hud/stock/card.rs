//! The pace card (ours, [`Part::Pace`]): one card under the progress bar for the call being driven to, from the
//! co-driver's call until just after the car passes the note. Its symbol, the way left to the note in metres, a thin bar of the way covered, the call's
//! words under it and, when the next note follows soon or is linked to it (the co-driver's AND, INTO or ONTO), a small
//! "then" chip beside it, with a small arrow between them for a link. Nothing is drawn between calls.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};

use super::{digits, pace, ACCENT, DIM, PANEL, RADIUS, TEXT};
use crate::hud::model::Card;
use crate::hud::pace::{label, modifier, CardMode, Kind, Symbol};
use crate::hud::{Part, Readout};

/// The card's top, under the progress line.
const TOP: f32 = 56.0;
/// The card's size and the symbol's, points at 100 %.
const CARD: Vec2 = Vec2::new(192.0, 92.0);
const SYMBOL: f32 = 76.0;
/// The chip's height, its gap to the card and the symbol's size in it.
const CHIP_HEIGHT: f32 = 50.0;
const CHIP_GAP: f32 = 8.0;
const LINK_GAP: f32 = 18.0;
const CHIP_SYMBOL: f32 = 42.0;

/// The card of the call ([`Part::Pace`]).
pub fn paint(painter: &Painter, screen: Rect, r: &Readout, sprites: &pace::Sprites) {
    let Some(card) = r.state.card.filter(|_| r.parts.shows(Part::Pace) && r.pace.mode != CardMode::Off) else {
        return;
    };
    let k = f32::from(r.pace.scale) / 100.0;
    let panel = Rect::from_min_size(Pos2::new(screen.center().x - CARD.x * k / 2.0, screen.min.y + TOP), CARD * k);
    body(painter, panel, k, &card, sprites);
    if let (CardMode::CardThen, Some((symbol, gap))) = (r.pace.mode, card.then) {
        chip(painter, panel, k, &card, (symbol, gap), sprites);
    }
}

fn body(painter: &Painter, panel: Rect, k: f32, card: &Card, sprites: &pace::Sprites) {
    let alpha = card.alpha;
    let ink = |c: Color32| c.gamma_multiply(alpha);
    painter.rect_filled(panel, RADIUS * k, PANEL.gamma_multiply(alpha));
    let symbol = Rect::from_center_size(
        Pos2::new(panel.min.x + (8.0 + SYMBOL / 2.0) * k, panel.center().y),
        Vec2::splat(SYMBOL * k),
    );
    pace::paint(painter, symbol, &card.note.symbol, alpha, sprites);
    let x = symbol.max.x + 8.0 * k;
    let right = panel.max.x - 10.0 * k;
    if let Some(d) = card.distance {
        let text = format!("{:.0} m", rbr_sound::codriver::snap(d));
        digits(painter, Pos2::new(right, panel.min.y + 10.0 * k), Align2::RIGHT_TOP, &text, font(28.0 * k), ink(TEXT));
    }
    let bar = Rect::from_min_size(Pos2::new(x, panel.min.y + 50.0 * k), Vec2::new(right - x, 5.0 * k));
    painter.rect_filled(bar, 2.5 * k, ink(Color32::from_white_alpha(40)));
    let covered = Rect::from_min_size(bar.min, Vec2::new(bar.width() * card.fraction, bar.height()));
    painter.rect_filled(covered, 2.5 * k, ink(ACCENT));
    if !matches!(card.note.symbol.kind, Kind::Text(_)) {
        let mut line = label(&card.note.symbol).to_owned();
        if let Some(word) = modifier(card.note.flags) {
            line = format!("{line}, {word}");
        }
        painter.text(Pos2::new(x, panel.min.y + 62.0 * k), Align2::LEFT_TOP, line, font(14.0 * k), ink(DIM));
    }
}

/// "then" and the next note's symbol, beside the card.
fn chip(painter: &Painter, panel: Rect, k: f32, card: &Card, (symbol, gap): (Symbol, f32), sprites: &pace::Sprites) {
    let alpha = card.alpha;
    let size = Vec2::new(104.0 * k, CHIP_HEIGHT * k);
    // A linked call (said with an AND, INTO or ONTO) joins the chip with a small arrow.
    let gap_width = if card.linked { LINK_GAP } else { CHIP_GAP };
    let chip = Rect::from_min_size(Pos2::new(panel.max.x + gap_width * k, panel.center().y - size.y / 2.0), size);
    if card.linked {
        let mid = Pos2::new(panel.max.x + gap_width * k / 2.0, panel.center().y);
        let half = Vec2::new(3.0, 5.0) * k;
        let points =
            vec![mid + Vec2::new(-half.x, -half.y), mid + Vec2::new(half.x, 0.0), mid + Vec2::new(-half.x, half.y)];
        painter.add(egui::Shape::convex_polygon(points, ACCENT.gamma_multiply(alpha), egui::Stroke::NONE));
    }
    painter.rect_filled(chip, size.y / 2.0, PANEL.gamma_multiply(alpha));
    painter.text(
        Pos2::new(chip.min.x + 12.0 * k, chip.center().y - 7.0 * k),
        Align2::LEFT_CENTER,
        "then",
        font(13.0 * k),
        DIM.gamma_multiply(alpha),
    );
    painter.text(
        Pos2::new(chip.min.x + 12.0 * k, chip.center().y + 8.0 * k),
        Align2::LEFT_CENTER,
        format!("{:.0} m", rbr_sound::codriver::snap(gap)),
        font(12.0 * k),
        DIM.gamma_multiply(alpha),
    );
    let at = Pos2::new(chip.max.x - (6.0 + CHIP_SYMBOL / 2.0) * k, chip.center().y);
    pace::paint(painter, Rect::from_center_size(at, Vec2::splat(CHIP_SYMBOL * k)), &symbol, alpha, sprites);
}

fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
