//! Our own pace-note symbols for a disc-less setup: when the menu bank's sprite for a symbol is missing
//! ([`super::pace`]), we draw the symbol ourselves with the egui [`Painter`] instead of falling back to words.
//! This is our own design (drawn in code, no assets): a corner is an arrow whose bend tightens with the grade and
//! whose grade digit sits under it, the rest are simple glyphs (waves for the ford, a triangle for caution, ...).
//! Kinds without an obvious glyph (a custom co-driver's text calls) keep the words.
//!
//! The icons keep the sprite path's rules: they fill the same box, are drawn in the symbol's colour at its alpha,
//! and are mirrored for the left corners. Every stroke is drawn twice, first wider in a dark translucent outline so
//! the icon reads over a bright sky, then in the symbol's colour.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke};

use crate::hud::pace::{Kind, Symbol};

/// Whether `kind` has a vector icon: everything but a custom co-driver's text calls, which keep their words.
pub fn draws(kind: Kind) -> bool {
    !matches!(kind, Kind::Text(_))
}

/// Draws `symbol`'s vector icon in `rect` (square) at `alpha`: the caller has already looked for the menu bank's
/// sprite ([`super::pace::paint`]).
pub fn paint(painter: &Painter, rect: Rect, symbol: &Symbol, alpha: f32) {
    let Some(kind) = Some(symbol.kind).filter(|k| draws(*k)) else { return };
    let pen = Pen {
        painter,
        center: rect.center(),
        half: rect.width() / 2.0,
        dir: if symbol.left { -1.0 } else { 1.0 },
        ink: pace_tint(symbol.colour, alpha),
        shadow: Color32::from_black_alpha((alpha.clamp(0.0, 1.0) * 150.0) as u8),
        width: rect.width() * 0.085,
    };
    match kind {
        Kind::Corner(grade) => pen.corner(grade.clamp(1, 6)),
        Kind::Twisty => pen.twisty(),
        Kind::Narrow => pen.narrow(),
        Kind::Crest => pen.crest(),
        Kind::Water => pen.water(),
        Kind::Caution => pen.caution(),
        Kind::Flat => pen.flat(),
        Kind::Bridge => pen.bridge(),
        Kind::Straight => pen.straight(),
        Kind::Text(_) => {}
    }
}

fn pace_tint(rgb: [f32; 3], alpha: f32) -> Color32 {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgba_unmultiplied(c(rgb[0]), c(rgb[1]), c(rgb[2]), c(alpha))
}

/// The icon's pen: normalized coordinates (x right, y down, ±0.5 the box's edges), mirrored for the left corners.
struct Pen<'a> {
    painter: &'a Painter,
    center: Pos2,
    half: f32,
    dir: f32,
    ink: Color32,
    shadow: Color32,
    width: f32,
}

impl Pen<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.center.x + x * self.dir * self.half * 2.0, self.center.y + y * self.half * 2.0)
    }

    /// A polyline through the normalized `points`: the dark outline, then the colour.
    fn stroke(&self, points: &[[f32; 2]]) {
        let points: Vec<Pos2> = points.iter().map(|[x, y]| self.pt(*x, *y)).collect();
        self.painter.line(points.clone(), Stroke::new(self.width + self.half * 0.06, self.shadow));
        self.painter.line(points, Stroke::new(self.width, self.ink));
    }

    fn seg(&self, a: [f32; 2], b: [f32; 2]) {
        self.stroke(&[a, b]);
    }

    /// An arrowhead at the normalized `tip`, pointing along `angle` (radians, x right, y down).
    fn head(&self, tip: [f32; 2], angle: f32) {
        let len = 0.13;
        let spread = 0.5;
        for s in [1.0, -1.0] {
            let a = angle + s * (std::f32::consts::PI - spread);
            self.seg(tip, [tip[0] + len * a.cos(), tip[1] + len * a.sin()]);
        }
    }

    /// Centred text with the dark outline under it.
    fn label(&self, at: [f32; 2], size: f32, text: &str) {
        let font = FontId::proportional(size * self.half * 2.0);
        let pos = self.pt(at[0], at[1]);
        let offset = self.half * 2.0 * 0.03;
        self.painter.text(pos + egui::Vec2::splat(offset), Align2::CENTER_CENTER, text, font.clone(), self.shadow);
        self.painter.text(pos, Align2::CENTER_CENTER, text, font, self.ink);
    }

    /// A corner of `grade` 1 (easy) to 6 (hairpin): an arrow from the bottom whose bend tightens with the grade,
    /// with the grade's digit under it.
    fn corner(&self, grade: u8) {
        // How far the arrow turns from straight up, radians: a slight kink for 1, a hook back down for 6.
        let turn: f32 = [0.0, 0.44, 0.79, 1.22, 1.75, 2.27, 2.79][grade as usize];
        let dir = [turn.sin(), -turn.cos()];
        // The tight grades hook back beside the shaft, so the tip clears it.
        let lateral: f32 = [0.0, 0.0, 0.0, 0.0, 0.03, 0.06, 0.10][grade as usize];
        let bend = [lateral, -0.10];
        let tip = [bend[0] + 0.27 * dir[0], bend[1] + 0.27 * dir[1]];
        let base = [bend[0] - 0.24 * dir[0], bend[1] - 0.24 * dir[1]];
        self.stroke(&cubic([0.0, 0.18], [0.0, -0.02], base, tip, 20));
        self.head(tip, dir[1].atan2(dir[0]));
        self.label([0.0, 0.36], 0.26, &grade.to_string());
    }

    /// Winding road: an S-curve with an arrowhead.
    fn twisty(&self) {
        let end = [-0.16, -0.34];
        self.stroke(&cubic([0.16, 0.34], [0.34, 0.10], [-0.34, -0.10], end, 24));
        self.head(end, (-0.24f32).atan2(0.18));
    }

    /// The road's sides closing in.
    fn narrow(&self) {
        self.seg([-0.30, 0.36], [-0.10, -0.34]);
        self.seg([0.30, 0.36], [0.10, -0.34]);
    }

    /// Over a crest (bump and jump share the sprite): a hump traversed left to right, with an arrowhead.
    fn crest(&self) {
        let end = [0.36, 0.12];
        self.stroke(&cubic([-0.36, 0.12], [-0.20, -0.20], [0.20, -0.20], end, 20));
        self.head(end, 0.32f32.atan2(0.16));
    }

    /// The ford's waves: three ripples.
    fn water(&self) {
        for y in [-0.18, -0.02, 0.14] {
            let mut wave = Vec::with_capacity(25);
            for i in 0..=24 {
                let x = -0.32 + 0.64 * i as f32 / 24.0;
                wave.push([x, y + 0.04 * ((x + 0.32) / 0.64 * 4.0 * std::f32::consts::PI).sin()]);
            }
            self.stroke(&wave);
        }
    }

    /// A warning triangle with an exclamation mark.
    fn caution(&self) {
        let corners = [self.pt(0.0, -0.32), self.pt(-0.30, 0.24), self.pt(0.30, 0.24)];
        self.painter.add(Shape::convex_polygon(corners.to_vec(), self.shadow, Stroke::NONE));
        self.stroke(&[[0.0, -0.32], [-0.30, 0.24], [0.30, 0.24], [0.0, -0.32]]);
        self.label([0.0, 0.04], 0.34, "!");
    }

    /// Flat out: a straight arrow with speed ticks.
    fn flat(&self) {
        self.seg([0.0, 0.30], [0.0, -0.26]);
        self.head([0.0, -0.26], -std::f32::consts::FRAC_PI_2);
        for y in [0.02, 0.16] {
            self.seg([-0.28, y], [-0.15, y]);
            self.seg([0.28, y], [0.15, y]);
        }
    }

    /// A bridge seen from the side: deck and rails over an arch on two posts.
    fn bridge(&self) {
        self.seg([-0.34, -0.08], [0.34, -0.08]);
        for x in [-0.20, 0.0, 0.20] {
            self.seg([x, -0.08], [x, -0.20]);
        }
        self.seg([-0.28, -0.08], [-0.28, 0.30]);
        self.seg([0.28, -0.08], [0.28, 0.30]);
        self.stroke(&quadratic([-0.28, -0.08], [0.0, 0.26], [0.28, -0.08], 16));
    }

    /// A straight road: two edges with a dashed centre line (the flat's arrow says speed).
    fn straight(&self) {
        self.seg([-0.12, -0.32], [-0.12, 0.32]);
        self.seg([0.12, -0.32], [0.12, 0.32]);
        self.seg([0.0, -0.22], [0.0, -0.08]);
        self.seg([0.0, 0.0], [0.0, 0.14]);
    }
}

/// `n` samples of the cubic Bézier curve through the normalized points.
fn cubic(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], n: usize) -> Vec<[f32; 2]> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            [
                u * u * u * p0[0] + 3.0 * u * u * t * p1[0] + 3.0 * u * t * t * p2[0] + t * t * t * p3[0],
                u * u * u * p0[1] + 3.0 * u * u * t * p1[1] + 3.0 * u * t * t * p2[1] + t * t * t * p3[1],
            ]
        })
        .collect()
}

/// `n` samples of the quadratic Bézier curve through the normalized points.
fn quadratic(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], n: usize) -> Vec<[f32; 2]> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            [u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0], u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1]]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind has an icon or keeps its words: nothing falls through silently.
    #[test]
    fn every_kind_either_draws_or_keeps_its_words() {
        for grade in 1..=6 {
            assert!(draws(Kind::Corner(grade)), "corner {grade}");
        }
        for kind in [
            Kind::Twisty,
            Kind::Narrow,
            Kind::Crest,
            Kind::Water,
            Kind::Caution,
            Kind::Flat,
            Kind::Bridge,
            Kind::Straight,
        ] {
            assert!(draws(kind), "{kind:?}");
        }
        assert!(!draws(Kind::Text("CUT")));
    }
}
