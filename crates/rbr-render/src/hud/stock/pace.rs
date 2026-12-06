//! The pace-note symbols: our vector icons (`pace_vector`), tinted by the symbol's colour and mirrored for the left
//! corners. A custom co-driver's text calls keep their words.

use egui::{Color32, FontId, Painter, Rect, Vec2};

use crate::hud::pace::{self, Kind, Symbol};

/// The symbol's box size, points.
pub const SIZE: Vec2 = Vec2::splat(72.0);

fn colour(rgb: [f32; 3], alpha: f32) -> Color32 {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgba_unmultiplied(c(rgb[0]), c(rgb[1]), c(rgb[2]), c(alpha))
}

/// Draws `symbol` in `rect` (square) at `alpha`: our own vector icon ([`pace_vector`]), else its words.
pub fn paint(painter: &Painter, rect: Rect, symbol: &Symbol, alpha: f32) {
    let tint = colour(symbol.colour, alpha);
    if super::pace_vector::draws(symbol.kind) {
        super::pace_vector::paint(painter, rect, symbol, alpha);
        return;
    }
    let words = match symbol.kind {
        Kind::Text(word) => word.to_owned(),
        _ => pace::label(symbol).to_uppercase(),
    };
    // The words wrapped to the box, centred.
    let mut job = egui::text::LayoutJob::simple(words, FontId::proportional(rect.width() * 0.2), tint, rect.width());
    job.halign = egui::Align::Center;
    let galley = painter.layout_job(job);
    painter.galley(rect.center() - Vec2::new(0.0, galley.size().y / 2.0), galley, tint);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Pos2;

    /// Every symbol paints without panicking on a headless context: as our own vector icon, or as words.
    #[test]
    fn every_symbol_paints() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            ..Default::default()
        };
        let mut kinds = vec![Kind::Twisty, Kind::Text("CUT"), Kind::Text("A VERY LONG CUSTOM CALL NAME")];
        for grade in 1..=6 {
            kinds.push(Kind::Corner(grade));
        }
        kinds.extend([Kind::Narrow, Kind::Crest, Kind::Water, Kind::Caution, Kind::Flat, Kind::Bridge, Kind::Straight]);
        assert_eq!(kinds.len(), 3 + 6 + 7);
        let mut fullscreen = ctx.run_pass(raw, |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            for (k, kind) in kinds.iter().enumerate() {
                for (side, left) in [false, true].iter().enumerate() {
                    for alpha in [1.0, 0.5, 0.15] {
                        let symbol = Symbol {
                            kind: *kind,
                            left: *left,
                            mods: Default::default(),
                            colour: [1.0, 0.5, 0.25],
                            tag: k as u32,
                        };
                        let at = Pos2::new(60.0 + 80.0 * k as f32, 60.0 + 90.0 * side as f32 + 30.0 * alpha);
                        paint(&painter, Rect::from_center_size(at, SIZE), &symbol, alpha);
                    }
                }
            }
        });
        let _ = ctx.tessellate(fullscreen.shapes, fullscreen.pixels_per_point);
        fullscreen.textures_delta.clear();
    }
}
