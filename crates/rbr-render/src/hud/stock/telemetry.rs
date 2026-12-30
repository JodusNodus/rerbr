//! The telemetry cards along the bottom, each only when its part is shown (`crate::hud::telemetry`), clear of the
//! chase view's car in the middle: beside the dial the tyres' temperatures, with the tread worn under each, as the car
//! from above, and at the bottom left the trace of the pedals and the steering, the newest at the right. Ours.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};
use rbr_lang::t;

use super::dial::{BRAKE, CLUTCH, HANDBRAKE, THROTTLE};
use super::{caption, DIM, EMPTY, MARGIN, PANEL, RADIUS, TEXT};
use crate::fonts::{medium, regular, semibold};
use crate::hud::telemetry::{tyre_view, TracePoint, TRACE_SECONDS};
use crate::hud::{Part, Readout};

/// The cards' sizes and the gap between them, points.
const TRACE: Vec2 = Vec2::new(300.0, 100.0);
const TYRES: Vec2 = Vec2::new(112.0, 120.0);
const GAP: f32 = 8.0;
/// The space over what a card holds, for its caption, and beside it.
const TOP: f32 = 24.0;
const SIDE: f32 = 10.0;
/// A tyre at its best temperature, too cold and too hot.
const BEST: Color32 = Color32::from_rgb(38, 130, 68);
const COLD: Color32 = Color32::from_rgb(45, 100, 200);
const HOT: Color32 = Color32::from_rgb(205, 50, 42);

/// A card of the bottom row, its right edge at `right`: its fill; the space inside it, under the caption's.
fn card(painter: &Painter, screen: Rect, right: f32, size: Vec2) -> Rect {
    let rect = Rect::from_min_size(Pos2::new(right, screen.max.y - MARGIN) - size, size);
    painter.rect_filled(rect, RADIUS, PANEL);
    Rect::from_min_max(rect.min + Vec2::new(SIDE, TOP), rect.max - Vec2::splat(SIDE))
}

/// The tyres' card ([`Part::Tyres`]) left of `dial`, the left edge of what stands at the bottom right.
pub fn tyres(painter: &Painter, screen: Rect, dial: f32, r: &Readout) {
    let Some(tyres) = r.state.tyres.filter(|_| r.parts.shows(Part::Tyres)) else { return };
    let pressure = r.state.show_pressure;
    let title = if pressure { t!("ingame.telemetry.tyres_pressure") } else { t!("ingame.telemetry.tyres") };
    let right = dial.min(screen.max.x - MARGIN + GAP) - GAP;
    let size = if pressure { Vec2::new(154.0, 156.0) } else { TYRES };
    let inner = card(painter, screen, right, size);
    caption(painter, inner.min - Vec2::new(0.0, TOP / 2.0), Align2::LEFT_CENTER, title);
    let small = Color32::from_white_alpha(215);
    let size = (inner.size() - Vec2::splat(4.0)) / 2.0;
    for (w, tyre) in tyres.iter().enumerate() {
        let at = inner.min + Vec2::new((w % 2) as f32, (w / 2) as f32) * (size + Vec2::splat(4.0));
        let tile = Rect::from_min_size(at, size);
        if let Some(view) = tyre_view(tyre) {
            let to = if view.heat < 0.0 { COLD } else { HOT };
            painter.rect_filled(tile, 4.0, BEST.lerp_to_gamma(to, view.heat.abs()));
            let y = if pressure { tile.top() + 14.0 } else { tile.center().y - 6.5 };
            let (at, text) = (Pos2::new(tile.center().x, y), format!("{:.0}", view.celsius));
            painter.text(at, Align2::CENTER_CENTER, text, FontId::new(17.0, semibold()), TEXT);
            let y = if pressure { tile.bottom() - 10.5 } else { tile.center().y + 10.0 };
            let (at, text) = (Pos2::new(tile.center().x, y), format!("{:.1} %", view.worn));
            painter.text(at, Align2::CENTER_CENTER, text, FontId::new(10.5, medium()), small);
        } else {
            // Snow tyres still have pressure, even though they have no tread temperature or wear.
            painter.rect_filled(tile, 4.0, EMPTY);
        }
        if pressure {
            let bar = format!("{:.2}", tyre.pressure / 100_000.0);
            let at = tile.center() + Vec2::new(0.0, 1.5);
            painter.text(at, Align2::CENTER_CENTER, bar, FontId::new(14.0, medium()), TEXT);
        }
    }
}

/// The trace's card at the bottom left ([`Part::Trace`]); the bottom of what is left of the screen's left side.
pub fn trace(painter: &Painter, screen: Rect, r: &Readout) -> f32 {
    if !r.parts.shows(Part::Trace) || r.trace.len() < 2 {
        return screen.max.y;
    }
    let inner = card(painter, screen, screen.min.x + MARGIN + TRACE.x, TRACE);
    lines(painter, inner, &r.trace);
    // Each line by its name in its colour, in the caption's place.
    let mut at = inner.min - Vec2::new(0.0, TOP / 2.0);
    for (name, colour) in names() {
        at.x = painter.text(at, Align2::LEFT_CENTER, name, FontId::new(11.5, regular()), colour).max.x + 11.0;
    }
    inner.min.y - TOP - GAP + MARGIN
}

/// The trace's lines and their colours.
fn names() -> [(&'static str, Color32); 5] {
    [
        (t!("ingame.telemetry.throttle"), THROTTLE),
        (t!("ingame.telemetry.brake"), BRAKE),
        (t!("ingame.telemetry.handbrake"), HANDBRAKE),
        (t!("ingame.telemetry.clutch"), CLUTCH),
        (t!("ingame.telemetry.steering"), DIM),
    ]
}

/// The trace in `rect`: the pedals from its bottom to its top, the steering about its middle.
fn lines(painter: &Painter, rect: Rect, points: &[TracePoint]) {
    painter.line_segment([rect.left_center(), rect.right_center()], (1.0, Color32::from_white_alpha(30)));
    let line = |lane: usize, colour: Color32, width: f32| {
        let at = |p: &TracePoint| {
            let x = rect.max.x - rect.width() * p.age / TRACE_SECONDS as f32;
            let value = p.control[lane];
            let y = if lane == 4 { 0.5 - 0.5 * value.clamp(-1.0, 1.0) } else { 1.0 - value.clamp(0.0, 1.0) };
            Pos2::new(x, rect.min.y + rect.height() * y)
        };
        painter.add(egui::Shape::line(points.iter().map(at).collect(), (width, colour)));
    };
    line(4, DIM, 1.5);
    line(3, CLUTCH, 2.0);
    line(2, HANDBRAKE, 2.0);
    line(1, BRAKE, 2.0);
    line(0, THROTTLE, 2.0);
}
