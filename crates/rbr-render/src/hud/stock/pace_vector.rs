//! Our own pace-note symbols for a disc-less setup: when the menu bank's sprite for a symbol is missing
//! ([`super::pace`]), we draw the symbol ourselves with the egui [`Painter`] instead of falling back to words.
//! This is our own design (drawn in code, no assets): a corner is a broad arrow whose bend tightens with the grade
//! and whose called grade sits under it; the other calls use simple, distinct road and warning glyphs. Kinds without
//! an obvious glyph (a custom co-driver's text calls) keep the words.
//!
//! The icons keep the sprite path's rules: they fill the same box, are drawn in the symbol's colour at its alpha,
//! and are mirrored for the left corners. Every shape is drawn twice, first wider in a dark translucent outline so
//! the icon reads over a bright sky, then in the symbol's colour; all outlines go down before any colour, so
//! no dark line ends up inside the colour.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::hud::pace::{Kind, Symbol};

/// Whether `kind` has a vector icon: everything but a custom co-driver's text calls, which keep their words.
pub fn draws(kind: Kind) -> bool {
    !matches!(kind, Kind::Text(_))
}

/// Draws `symbol`'s vector icon in `rect` (square) at `alpha`: the caller has already looked for the menu bank's
/// sprite ([`super::pace::paint`]).
pub fn paint(painter: &Painter, rect: Rect, symbol: &Symbol, alpha: f32) {
    if !draws(symbol.kind) {
        return;
    }
    let kind = symbol.kind;
    let mut pen = Pen {
        painter,
        center: rect.center(),
        half: rect.width() / 2.0,
        dir: if symbol.left { -1.0 } else { 1.0 },
        ink: pace_tint(symbol.colour, alpha),
        shadow: Color32::from_black_alpha((alpha.clamp(0.0, 1.0) * 160.0) as u8),
        width: rect.width() * 0.10,
        lines: Vec::new(),
        fills: Vec::new(),
        texts: Vec::new(),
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
    pen.finish();
}

fn pace_tint(rgb: [f32; 3], alpha: f32) -> Color32 {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgba_unmultiplied(c(rgb[0]), c(rgb[1]), c(rgb[2]), c(alpha))
}

/// The arrowhead's length (base to tip) and half-width, in box halves.
const HEAD_LEN: f32 = 0.17;
const HEAD_HALF: f32 = 0.105;

/// The icon's pen: normalized coordinates (x right, y down, ±0.5 the box's edges), mirrored for the left corners.
/// The icon methods only collect geometry; [`Pen::finish`] paints every outline first, then every colour.
struct Pen<'a> {
    painter: &'a Painter,
    center: Pos2,
    half: f32,
    dir: f32,
    ink: Color32,
    shadow: Color32,
    width: f32,
    lines: Vec<Vec<Pos2>>,
    fills: Vec<Vec<Pos2>>,
    texts: Vec<(Pos2, FontId, String)>,
}

impl Pen<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.center.x + x * self.dir * self.half * 2.0, self.center.y + y * self.half * 2.0)
    }

    /// A polyline through the normalized `points`.
    fn stroke(&mut self, points: &[[f32; 2]]) {
        self.lines.push(points.iter().map(|[x, y]| self.pt(*x, *y)).collect());
    }

    fn seg(&mut self, a: [f32; 2], b: [f32; 2]) {
        self.stroke(&[a, b]);
    }

    /// A clean triangular arrowhead at the normalized `tip`, pointing along `angle` (radians, x right, y down):
    /// returns the triangle's base centre, where the shaft ends so the two meet without a gap or an overlap.
    fn head(&mut self, tip: [f32; 2], angle: f32) -> [f32; 2] {
        let dir = [angle.cos(), angle.sin()];
        let base = [tip[0] - HEAD_LEN * dir[0], tip[1] - HEAD_LEN * dir[1]];
        let perp = [-dir[1], dir[0]];
        self.fills.push(vec![
            self.pt(tip[0], tip[1]),
            self.pt(base[0] + HEAD_HALF * perp[0], base[1] + HEAD_HALF * perp[1]),
            self.pt(base[0] - HEAD_HALF * perp[0], base[1] - HEAD_HALF * perp[1]),
        ]);
        base
    }

    /// An arrow along an already sampled path, with its head following the path's last segment.
    fn arrow(&mut self, mut points: Vec<[f32; 2]>) {
        let n = points.len();
        let delta = [points[n - 1][0] - points[n - 2][0], points[n - 1][1] - points[n - 2][1]];
        points[n - 1] = self.head(points[n - 1], delta[1].atan2(delta[0]));
        self.stroke(&points);
    }

    /// Centred text with a symmetric dark outline (eight small offsets, so no ghost to one side).
    fn label(&mut self, at: [f32; 2], size: f32, text: &str) {
        let font = FontId::proportional(size * self.half * 2.0);
        self.texts.push((self.pt(at[0], at[1]), font, text.to_owned()));
    }

    /// Paints the icon: every outline (lines, filled shapes, text rims) first, then every colour.
    fn finish(&self) {
        let outline = self.half * 2.0 * 0.035;
        for line in &self.lines {
            self.painter.line(line.clone(), Stroke::new(self.width + outline, self.shadow));
        }
        for fill in &self.fills {
            self.painter.add(Shape::convex_polygon(fill.clone(), self.shadow, Stroke::new(outline, self.shadow)));
        }
        for line in &self.lines {
            self.painter.line(line.clone(), Stroke::new(self.width, self.ink));
        }
        for fill in &self.fills {
            self.painter.add(Shape::convex_polygon(fill.clone(), self.ink, Stroke::NONE));
        }
        for (pos, font, text) in &self.texts {
            let r = font.size * 0.075;
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let off = Vec2::new(a.cos() * r, a.sin() * r);
                self.painter.text(*pos + off, Align2::CENTER_CENTER, text, font.clone(), self.shadow);
            }
            // The default face has no bold: a second, slightly offset draw keeps small grade digits legible.
            self.painter.text(*pos, Align2::CENTER_CENTER, text, font.clone(), self.ink);
            self.painter.text(
                *pos + Vec2::new(font.size * 0.025, 0.0),
                Align2::CENTER_CENTER,
                text,
                font.clone(),
                self.ink,
            );
        }
    }

    /// A corner of `grade` 1 (easy) to 6 (hairpin): one common stem, a bend tightening through the grades, and
    /// the number the co-driver calls under it (the built-in pack's 1-6 ladder, 6 fastest: easy 6 to 90 2, then H).
    fn corner(&mut self, grade: u8) {
        // Tip and outgoing direction per grade. The hairpin turns right back down; 90 hooks past a right angle.
        let (turn, tip): (f32, [f32; 2]) = [
            (20.0, [0.05, -0.34]),
            (40.0, [0.14, -0.34]),
            (65.0, [0.26, -0.27]),
            (95.0, [0.35, -0.15]),
            (125.0, [0.34, -0.02]),
            (170.0, [0.24, 0.13]),
        ][(grade - 1) as usize];
        let turn = turn.to_radians();
        let dir = [turn.sin(), -turn.cos()];
        let base = self.head(tip, dir[1].atan2(dir[0]));
        // A vertical start and a tangent-aligned end keep the family smooth without changing its silhouette at speed.
        let start = [-0.08, 0.16];
        let control1 = [-0.08, -0.12];
        let lead = if grade == 6 { 0.16 } else { 0.10 };
        let control2 = [base[0] - lead * dir[0], base[1] - lead * dir[1]];
        self.stroke(&cubic(start, control1, control2, base, 24));
        let called = if grade >= 6 { "H".to_owned() } else { (7 - grade).to_string() };
        self.label([0.02, 0.36], 0.25, &called);
    }

    /// Winding road: a full S with two clear bends and an arrowhead.
    fn twisty(&mut self) {
        let points = (0..=32)
            .map(|i| {
                let t = i as f32 / 32.0;
                [0.15 * (t * 2.0 * std::f32::consts::PI).sin(), 0.32 - 0.64 * t]
            })
            .collect();
        self.arrow(points);
    }

    /// The road's sides closing in, with the direction of travel between them.
    fn narrow(&mut self) {
        self.seg([-0.32, 0.34], [-0.12, -0.32]);
        self.seg([0.32, 0.34], [0.12, -0.32]);
        let base = self.head([0.0, -0.27], -std::f32::consts::FRAC_PI_2);
        self.seg([0.0, 0.25], base);
    }

    /// Over a crest (bump and jump share the symbol): a broad, asymmetric road-profile silhouette.
    fn crest(&mut self) {
        let mut top = cubic([-0.38, 0.16], [-0.20, 0.16], [-0.22, -0.18], [0.0, -0.18], 16);
        top.extend(cubic([0.0, -0.18], [0.22, -0.18], [0.20, 0.16], [0.38, 0.16], 16));
        let mut fill: Vec<_> = top.iter().map(|&[x, y]| self.pt(x, y)).collect();
        fill.extend([self.pt(0.38, 0.24), self.pt(-0.38, 0.24)]);
        self.fills.push(fill);
    }

    /// The ford's waves: three broad ripples.
    fn water(&mut self) {
        for y in [-0.20, 0.0, 0.20] {
            let mut wave = Vec::with_capacity(25);
            for i in 0..=24 {
                let x = -0.34 + 0.68 * i as f32 / 24.0;
                wave.push([x, y + 0.045 * ((x + 0.34) / 0.68 * 3.0 * std::f32::consts::PI).sin()]);
            }
            self.stroke(&wave);
        }
    }

    /// A warning triangle with an exclamation mark, open rather than filled so the mark cannot disappear into it.
    fn caution(&mut self) {
        self.stroke(&[[0.0, -0.35], [-0.34, 0.26], [0.34, 0.26], [0.0, -0.35]]);
        self.label([0.0, 0.04], 0.34, "!");
    }

    /// Flat out: a straight arrow with speed ticks.
    fn flat(&mut self) {
        let base = self.head([0.0, -0.34], -std::f32::consts::FRAC_PI_2);
        self.seg([0.0, 0.32], base);
        for y in [0.02, 0.18] {
            self.seg([-0.32, y], [-0.17, y]);
            self.seg([0.32, y], [0.17, y]);
        }
    }

    /// A bridge seen from the side: a deck on two banks over one clear arch.
    fn bridge(&mut self) {
        self.seg([-0.36, -0.22], [0.36, -0.22]);
        self.seg([-0.30, -0.22], [-0.30, 0.28]);
        self.seg([0.30, -0.22], [0.30, 0.28]);
        self.stroke(&quadratic([-0.30, 0.28], [0.0, -0.16], [0.30, 0.28], 20));
    }

    /// A straight road: two parallel edges with a dashed centre line (the flat's arrow says speed).
    fn straight(&mut self) {
        self.seg([-0.16, -0.34], [-0.16, 0.34]);
        self.seg([0.16, -0.34], [0.16, 0.34]);
        self.seg([0.0, -0.28], [0.0, -0.14]);
        self.seg([0.0, -0.04], [0.0, 0.10]);
        self.seg([0.0, 0.20], [0.0, 0.30]);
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
