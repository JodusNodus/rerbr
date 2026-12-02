//! The pace card (ours, [`Part::Pace`]): one small card under the progress bar for the call being driven to, from the
//! co-driver's call until just after the car passes the note: its symbol (with its marks) and the metres left, and,
//! when the next note follows soon or is linked to it (the co-driver's AND, INTO or ONTO), its symbol alone in a chip
//! beside it, with a small arrow between them for a link. Nothing is drawn between calls.

use egui::{Align2, FontId, Painter, Pos2, Rect, Vec2};

use super::{digits, pace, ACCENT, PANEL, RADIUS, TEXT};
use crate::hud::model::Card;
use crate::hud::pace::{CardMode, Mods, Symbol};
use crate::hud::{Part, Readout};

/// The card's top, under the progress line.
const TOP: f32 = 56.0;
/// The symbol's size and the card's padding, points at 100 %; the distance's width and font.
const SYMBOL: f32 = 64.0;
const PAD: f32 = 8.0;
const DISTANCE_WIDTH: f32 = 62.0;
const DISTANCE_FONT: f32 = 24.0;
/// The chip's size and symbol, and its gap to the card (wider with the link arrow).
const CHIP: Vec2 = Vec2::new(52.0, 56.0);
const CHIP_SYMBOL: f32 = 40.0;
const CHIP_GAP: f32 = 8.0;
const LINK_GAP: f32 = 18.0;

/// The card of the call ([`Part::Pace`]).
pub fn paint(painter: &Painter, screen: Rect, r: &Readout, sprites: &pace::Sprites) {
    let Some(card) = r.state.card.filter(|_| r.parts.shows(Part::Pace) && r.pace.mode != CardMode::Off) else {
        return;
    };
    let k = f32::from(r.pace.scale) / 100.0;
    let size = Vec2::new(PAD * 3.0 + SYMBOL + DISTANCE_WIDTH, SYMBOL + 2.0 * PAD) * k;
    let panel = Rect::from_min_size(Pos2::new(screen.center().x - size.x / 2.0, screen.min.y + TOP), size);
    body(painter, panel, k, &card, sprites);
    if let (CardMode::CardThen, Some((symbol, _))) = (r.pace.mode, card.then) {
        chip(painter, panel, k, &card, symbol, sprites);
    }
}

fn body(painter: &Painter, panel: Rect, k: f32, card: &Card, sprites: &pace::Sprites) {
    let alpha = card.alpha;
    painter.rect_filled(panel, RADIUS * k, PANEL.gamma_multiply(alpha));
    let symbol = Rect::from_center_size(
        Pos2::new(panel.min.x + (PAD + SYMBOL / 2.0) * k, panel.center().y),
        Vec2::splat(SYMBOL * k),
    );
    pace::paint(painter, symbol, &card.note.symbol, alpha, sprites);
    if let Some(d) = card.distance {
        let text = format!("{:.0} m", rbr_sound::codriver::snap(d));
        let at = Pos2::new(panel.max.x - PAD * k, panel.center().y);
        digits(
            painter,
            at,
            Align2::RIGHT_CENTER,
            &text,
            FontId::proportional(DISTANCE_FONT * k),
            TEXT.gamma_multiply(alpha),
        );
    }
}

/// The next note's symbol, alone, beside the card (marks left off: too small to read), with a small arrow between
/// them when the call is linked.
fn chip(painter: &Painter, panel: Rect, k: f32, card: &Card, symbol: Symbol, sprites: &pace::Sprites) {
    let alpha = card.alpha;
    let gap = if card.linked { LINK_GAP } else { CHIP_GAP };
    let chip = Rect::from_min_size(Pos2::new(panel.max.x + gap * k, panel.center().y - CHIP.y * k / 2.0), CHIP * k);
    if card.linked {
        let mid = Pos2::new(panel.max.x + gap * k / 2.0, panel.center().y);
        let half = Vec2::new(3.0, 5.0) * k;
        let points =
            vec![mid + Vec2::new(-half.x, -half.y), mid + Vec2::new(half.x, 0.0), mid + Vec2::new(-half.x, half.y)];
        painter.add(egui::Shape::convex_polygon(points, ACCENT.gamma_multiply(alpha), egui::Stroke::NONE));
    }
    painter.rect_filled(chip, RADIUS * k, PANEL.gamma_multiply(alpha));
    let symbol = Symbol { mods: Mods::default(), ..symbol };
    pace::paint(painter, Rect::from_center_size(chip.center(), Vec2::splat(CHIP_SYMBOL * k)), &symbol, alpha, sprites);
}
