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

    /// An arrow along an already sampled path: the head follows the path's end tangent and the shaft stops at its
    /// base, with every sample inside the head dropped so a kink cannot show.
    fn arrow(&mut self, mut points: Vec<[f32; 2]>) {
        let tip = points[points.len() - 1];
        let back = points[points.len() - 2];
        let angle = (tip[1] - back[1]).atan2(tip[0] - back[0]);
        while points.len() > 2 && dist(points[points.len() - 1], tip) < HEAD_LEN {
            points.pop();
        }
        let base = self.head(tip, angle);
        points.push(base);
        self.stroke(&points);
    }

    /// A small round dot of the given normalized radius.
    fn dot(&mut self, at: [f32; 2], radius: f32) {
        let ring = (0..12)
            .map(|k| {
                let a = k as f32 * std::f32::consts::PI / 6.0;
                self.pt(at[0] + radius * a.cos(), at[1] + radius * a.sin())
            })
            .collect();
        self.fills.push(ring);
    }

    /// Centred text with a symmetric dark outline (eight small offsets, so no ghost to one side).
    fn label(&mut self, at: [f32; 2], size: f32, text: &str) {
        let font = FontId::proportional(size * self.half * 2.0);
        self.texts.push((self.pt(at[0], at[1]), font, text.to_owned()));
    }

    /// Strokes a polyline; one that ends where it starts is a closed outline, so its corner has a proper join.
    fn trace(&self, line: &[Pos2], stroke: Stroke) {
        if line.len() > 3 && line[0] == line[line.len() - 1] {
            self.painter.add(Shape::closed_line(line[..line.len() - 1].to_vec(), stroke));
        } else {
            self.painter.line(line.to_vec(), stroke);
        }
    }

    /// Paints the icon: every outline (lines, filled shapes, text rims) first, then every colour.
    fn finish(&self) {
        let outline = self.half * 2.0 * 0.035;
        for line in &self.lines {
            self.trace(line, Stroke::new(self.width + outline, self.shadow));
        }
        for fill in &self.fills {
            self.painter.add(Shape::convex_polygon(fill.clone(), self.shadow, Stroke::new(outline, self.shadow)));
        }
        for line in &self.lines {
            self.trace(line, Stroke::new(self.width, self.ink));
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

    /// A corner of `grade` 1 (easy) to 6 (hairpin): a straight stem into a circular arc, the arc's length fixed so
    /// the bend tightens clearly through the grades (radius = length / turn), the whole arrow centred in the box
    /// above the number the co-driver calls (the built-in pack's 1-6 ladder, 6 fastest: easy 6 to 90 2, then H).
    fn corner(&mut self, grade: u8) {
        let turn_deg = [20.0f32, 45.0, 70.0, 95.0, 125.0, 175.0][(grade - 1) as usize];
        let turn = turn_deg.to_radians();
        let arc = if grade == 6 { 0.40 } else { 0.30 };
        let stem = if grade >= 5 { 0.14 } else { 0.22 };
        let radius = arc / turn;
        // Local frame: start at the origin heading up, turning right.
        let mut pts = vec![[0.0f32, 0.0]];
        let mut at = [0.0f32, -stem];
        pts.push(at);
        let steps = 28;
        for i in 1..=steps {
            let a = turn * i as f32 / steps as f32;
            pts.push([radius * (1.0 - a.cos()), -stem - radius * a.sin()]);
        }
        at = pts[pts.len() - 1];
        let dir = [turn.sin(), -turn.cos()];
        let tip = [at[0] + HEAD_LEN * dir[0], at[1] + HEAD_LEN * dir[1]];
        // Bounding box of the shaft and the head's corners, to centre the arrow and fit it above the number.
        let perp = [-dir[1], dir[0]];
        let mut ext = pts.clone();
        ext.extend([
            tip,
            [at[0] + HEAD_HALF * perp[0], at[1] + HEAD_HALF * perp[1]],
            [at[0] - HEAD_HALF * perp[0], at[1] - HEAD_HALF * perp[1]],
        ]);
        let (x0, x1) = ext.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p[0]), m.1.max(p[0])));
        let (y0, y1) = ext.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p[1]), m.1.max(p[1])));
        let scale = (0.70 / (x1 - x0)).min(0.62 / (y1 - y0)).min(1.0);
        let map = |p: [f32; 2]| [(p[0] - (x0 + x1) / 2.0) * scale, -0.44 + (p[1] - y0) * scale];
        let line: Vec<[f32; 2]> = pts.iter().map(|&p| map(p)).collect();
        let end = line[line.len() - 1];
        // The head sits beyond the arc's end at full size, so shaft and head meet exactly.
        self.head([end[0] + HEAD_LEN * dir[0], end[1] + HEAD_LEN * dir[1]], dir[1].atan2(dir[0]));
        self.stroke(&line);
        let called = if grade >= 6 { "H".to_owned() } else { (7 - grade).to_string() };
        self.label([0.0, 0.36], 0.30, &called);
    }

    /// Winding road: a full S with two clear bends and an arrowhead.
    fn twisty(&mut self) {
        // The S ends in a straight run as long as the head, so the head sits on a straight shaft.
        let points = (0..=40)
            .map(|i| {
                let t = i as f32 / 40.0;
                let u = (t / 0.76).min(1.0);
                [0.2 * (u * 2.0 * std::f32::consts::PI).sin() * (1.0 - (2.0 * u - 1.0).powi(6)), 0.36 - 0.72 * t]
            })
            .collect();
        self.arrow(points);
    }

    /// The road's sides closing in, with the direction of travel between them.
    fn narrow(&mut self) {
        self.seg([-0.38, 0.36], [-0.22, -0.36]);
        self.seg([0.38, 0.36], [0.22, -0.36]);
        let base = self.head([0.0, -0.22], -std::f32::consts::FRAC_PI_2);
        self.seg([0.0, 0.28], base);
    }

    /// Over a crest (bump and jump share the symbol): a broad, asymmetric road-profile silhouette.
    fn crest(&mut self) {
        let mut top = cubic([-0.40, 0.18], [-0.20, 0.18], [-0.24, -0.20], [0.0, -0.20], 16);
        top.extend(cubic([0.0, -0.20], [0.24, -0.20], [0.20, 0.18], [0.40, 0.18], 16));
        let mut fill: Vec<_> = top.iter().map(|&[x, y]| self.pt(x, y)).collect();
        fill.extend([self.pt(0.40, 0.22), self.pt(-0.40, 0.22)]);
        self.fills.push(fill);
    }

    /// The ford's waves: three broad ripples.
    fn water(&mut self) {
        for y in [-0.22, 0.0, 0.22] {
            let wave = (0..=24)
                .map(|i| {
                    let x = -0.36 + 0.72 * i as f32 / 24.0;
                    [x, y + 0.06 * ((x + 0.36) / 0.72 * 2.0 * std::f32::consts::PI).sin()]
                })
                .collect::<Vec<_>>();
            self.stroke(&wave);
        }
    }

    /// A warning triangle with a drawn exclamation mark (a stroke and a dot, so it stays bold at HUD size).
    fn caution(&mut self) {
        self.stroke(&[[0.0, -0.38], [-0.38, 0.28], [0.38, 0.28], [0.0, -0.38]]);
        self.seg([0.0, -0.12], [0.0, 0.07]);
        self.dot([0.0, 0.17], 0.05);
    }

    /// Flat out: a straight arrow with speed ticks.
    fn flat(&mut self) {
        let base = self.head([0.0, -0.36], -std::f32::consts::FRAC_PI_2);
        self.seg([0.0, 0.34], base);
        for y in [0.04, 0.22] {
            self.seg([-0.34, y], [-0.16, y]);
            self.seg([0.34, y], [0.16, y]);
        }
    }

    /// A bridge seen from the side: a deck on two piers over one round arch.
    fn bridge(&mut self) {
        self.stroke(&[[-0.27, 0.32], [-0.27, -0.14], [0.27, -0.14], [0.27, 0.32]]);
        let arch = (0..=20)
            .map(|i| {
                let a = std::f32::consts::PI * i as f32 / 20.0;
                [-0.27 * a.cos(), 0.32 - 0.27 * a.sin()]
            })
            .collect::<Vec<_>>();
        self.stroke(&arch);
    }

    /// A straight road: two parallel edges with a dashed centre line (the flat's arrow says speed).
    fn straight(&mut self) {
        self.seg([-0.17, -0.36], [-0.17, 0.36]);
        self.seg([0.17, -0.36], [0.17, 0.36]);
        self.seg([0.0, -0.32], [0.0, -0.18]);
        self.seg([0.0, -0.06], [0.0, 0.08]);
        self.seg([0.0, 0.20], [0.0, 0.32]);
    }
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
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
