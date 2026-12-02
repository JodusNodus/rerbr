//! Our pace-note symbols, drawn with the egui [`Painter`] (the game's sprites only for the development A/B,
//! [`super::pace`]). Our own design, drawn in code, no assets: a corner is a long arrow whose bend tightens with the
//! grade, its number in a small badge at the foot; the other calls use simple, distinct road and warning glyphs. Kinds without
//! an obvious glyph (a custom co-driver's text calls) keep the words.
//!
//! The icons keep the sprite path's rules: they fill the same box, are drawn in the symbol's colour at its alpha,
//! and are mirrored for the left corners. Every shape is drawn twice, first wider in a dark translucent outline so
//! the icon reads over a bright sky, then in the symbol's colour; all outlines go down before any colour, so
//! no dark line ends up inside the colour.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::hud::pace::{Kind, Mods, Symbol};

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
        ink: pace_tint(std::array::from_fn(|i| symbol.colour[i] * base_colour(kind)[i]), alpha),
        shadow: Color32::from_black_alpha((alpha.clamp(0.0, 1.0) * 235.0) as u8),
        knock: Color32::from_black_alpha((alpha.clamp(0.0, 1.0) * 235.0) as u8),
        width: rect.width() * 0.10,
        fit: 1.0,
        dx: 0.0,
        lines: Vec::new(),
        thin: Vec::new(),
        fills: Vec::new(),
        texts: Vec::new(),
    };
    match kind {
        Kind::Corner(grade) if symbol.mods != Mods::default() => {
            // Marks stand in a column at the outer edge: the corner makes room, a little smaller.
            (pen.fit, pen.dx) = (0.88, 0.12);
            pen.corner(grade.clamp(1, 6));
            (pen.fit, pen.dx) = (1.0, 0.0);
            pen.marks(symbol.mods);
        }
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

/// The icon's own colour, which the symbol's tint multiplies as it does the sprite's texels (the game's sprites carry
/// the colour in the image). The grade coding drivers know: green easy and flat, yellow the middle grades and most
/// warnings, red the tight ones, orange caution, blue water. Measured as the brightest texels' mean of each menu-bank
/// sprite (`GEN_BOX_PACE_VERSION1_*`); the bridge sprite is near black, ours is white so it reads in its tint.
fn base_colour(kind: Kind) -> [f32; 3] {
    const GREEN: [f32; 3] = [0.20, 0.80, 0.20];
    const YELLOW: [f32; 3] = [1.0, 0.83, 0.0];
    match kind {
        Kind::Corner(1 | 2) | Kind::Flat | Kind::Straight => GREEN,
        Kind::Corner(3 | 4) | Kind::Twisty | Kind::Narrow | Kind::Crest => YELLOW,
        Kind::Corner(_) => [1.0, 0.0, 0.0],
        Kind::Caution => [1.0, 0.41, 0.0],
        Kind::Water => [0.38, 0.38, 0.96],
        Kind::Bridge | Kind::Text(_) => [1.0; 3],
    }
}

fn pace_tint(rgb: [f32; 3], alpha: f32) -> Color32 {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgba_unmultiplied(c(rgb[0]), c(rgb[1]), c(rgb[2]), c(alpha))
}

/// The arrowhead's length (base to tip) and half-width, in box halves: one head for every arrow.
const HEAD_LEN: f32 = 0.20;
const HEAD_HALF: f32 = 0.12;

/// The icon's pen: normalized coordinates (x right, y down, ±0.5 the box's edges), mirrored for the left corners.
/// The icon methods only collect geometry; [`Pen::finish`] paints every outline first, then every colour.
struct Pen<'a> {
    painter: &'a Painter,
    center: Pos2,
    half: f32,
    dir: f32,
    ink: Color32,
    shadow: Color32,
    /// Colour of a digit knocked out of its badge.
    knock: Color32,
    width: f32,
    /// The icon's scale and shift in x (normalized), to make room for the marks.
    fit: f32,
    dx: f32,
    lines: Vec<Vec<Pos2>>,
    /// The marks' finer lines.
    thin: Vec<Vec<Pos2>>,
    fills: Vec<Vec<Pos2>>,
    texts: Vec<(Pos2, FontId, String)>,
}

impl Pen<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(
            self.center.x + (x * self.fit + self.dx) * self.dir * self.half * 2.0,
            self.center.y + y * self.fit * self.half * 2.0,
        )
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
        let ring = (0..20)
            .map(|k| {
                let a = k as f32 * std::f32::consts::PI / 10.0;
                self.pt(at[0] + radius * a.cos(), at[1] + radius * a.sin())
            })
            .collect();
        self.fills.push(ring);
    }

    /// A round badge with `text` knocked out of it, centred at `at`.
    fn badge(&mut self, at: [f32; 2], radius: f32, text: &str) {
        self.dot(at, radius);
        let font = FontId::proportional(radius * 1.55 * self.half * 2.0);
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

    /// Paints the icon: every outline (lines and filled shapes) first, then every colour, then the badge digits.
    fn finish(&self) {
        let outline = self.half * 2.0 * 0.035;
        let fine = self.width * 0.55;
        for line in &self.lines {
            self.trace(line, Stroke::new(self.width + outline, self.shadow));
        }
        for line in &self.thin {
            self.trace(line, Stroke::new(fine + outline, self.shadow));
        }
        for fill in &self.fills {
            self.painter.add(Shape::convex_polygon(fill.clone(), self.shadow, Stroke::new(outline, self.shadow)));
        }
        for line in &self.lines {
            self.trace(line, Stroke::new(self.width, self.ink));
        }
        for line in &self.thin {
            self.trace(line, Stroke::new(fine, self.ink));
        }
        for fill in &self.fills {
            self.painter.add(Shape::convex_polygon(fill.clone(), self.ink, Stroke::NONE));
        }
        for (pos, font, text) in &self.texts {
            // The default face has no bold: a second, slightly offset draw keeps the small digit legible.
            for dx in [0.0, font.size * 0.04] {
                self.painter.text(*pos + Vec2::new(dx, 0.0), Align2::CENTER_CENTER, text, font.clone(), self.knock);
            }
        }
    }

    /// The corner's marks in a column down its outer side, each in a cell of about a fifth of the box: a chevron
    /// to the inside for a cut, crossed for don't cut, a long shallow arc for long, a tightening spiral for tightens
    /// (with a dot for bad) and a question mark for maybe. Thin lines, like the badge's weight.
    fn marks(&mut self, mods: Mods) {
        use std::f32::consts::PI;
        for (i, mark) in Mods::ALL.into_iter().filter(|m| mods.has(*m)).take(4).enumerate() {
            let (cx, cy) = (-0.36, -0.30 + 0.27 * i as f32);
            let h = 0.11;
            let at = |x: f32, y: f32| [cx + x, cy + y];
            let spiral = |scale: f32, up: f32| -> Vec<[f32; 2]> {
                (0..=18)
                    .map(|k| {
                        let t = k as f32 / 18.0;
                        let (a, r) = (t * 1.8 * PI, 0.125 * scale * (1.0 - 0.6 * t));
                        at(r * a.cos(), up + r * a.sin())
                    })
                    .collect()
            };
            let lines: Vec<Vec<[f32; 2]>> = match mark {
                Mods::CUT => vec![vec![at(-h, -h), at(h, 0.0), at(-h, h)]],
                Mods::DONT_CUT => {
                    vec![vec![at(-h, -h), at(h, 0.0), at(-h, h)], vec![at(-h * 1.3, h * 1.3), at(h * 1.3, -h * 1.3)]]
                }
                Mods::LONG => {
                    vec![(0..=12)
                        .map(|k| {
                            let t = k as f32 / 12.0;
                            at(-0.16 + 0.32 * t, 0.06 - 0.12 * (PI * t).sin())
                        })
                        .collect()]
                }
                Mods::TIGHTENS => vec![spiral(1.0, 0.0)],
                Mods::TIGHTENS_BAD => {
                    self.dot(at(0.0, 0.12), 0.035);
                    vec![spiral(0.85, -0.03)]
                }
                _ => {
                    self.dot(at(0.0, 0.12), 0.035);
                    let mut hook: Vec<[f32; 2]> = (0..=14)
                        .map(|k| {
                            let a = PI + 1.5 * PI * k as f32 / 14.0;
                            at(0.075 * a.cos(), -0.05 + 0.075 * a.sin())
                        })
                        .collect();
                    hook.push(at(0.0, 0.05));
                    vec![hook]
                }
            };
            for line in lines {
                self.thin.push(line.iter().map(|[x, y]| self.pt(*x, *y)).collect());
            }
        }
    }

    /// A corner of `grade` 1 (easy) to 6 (hairpin): a long arrow filling the box height, a straight run in, then
    /// a circular bend whose turn and tightness carry the grade, then the head. A small badge at the arrow's foot
    /// holds the number the co-driver calls (the built-in pack's 1-6 ladder, 6 fastest: easy 6 to 90 2, then H).
    fn corner(&mut self, grade: u8) {
        let i = (grade - 1) as usize;
        let turn = [10.0f32, 28.0, 48.0, 70.0, 95.0, 180.0][i].to_radians();
        let radius = [1.2f32, 0.62, 0.36, 0.25, 0.16, 0.16][i];
        let exit = if grade == 6 { 0.08 } else { 0.0 };
        // Local frame: the foot at the origin heading up, bending right, with the stem still of length 0.
        let bend = |stem: f32| -> Vec<[f32; 2]> {
            let mut pts = vec![[0.0f32, 0.0], [0.0, -stem]];
            for k in 1..=32 {
                let a = turn * k as f32 / 32.0;
                pts.push([radius * (1.0 - a.cos()), -stem - radius * a.sin()]);
            }
            pts
        };
        let dir = [turn.sin(), -turn.cos()];
        let perp = [-dir[1], dir[0]];
        let corners = |pts: &mut Vec<[f32; 2]>| {
            let end = pts[pts.len() - 1];
            let at = [end[0] + exit * dir[0], end[1] + exit * dir[1]];
            pts.push(at);
            pts.extend([
                [at[0] + HEAD_LEN * dir[0], at[1] + HEAD_LEN * dir[1]],
                [at[0] + HEAD_HALF * perp[0], at[1] + HEAD_HALF * perp[1]],
                [at[0] - HEAD_HALF * perp[0], at[1] - HEAD_HALF * perp[1]],
            ]);
        };
        let mut probe = bend(0.0);
        corners(&mut probe);
        let top = probe.iter().fold(f32::MAX, |m, p| m.min(p[1]));
        // The stem takes up what the bend leaves of the box height.
        let stem = (0.88 + top - HEAD_HALF * 0.0).max(0.04);
        let mut pts = bend(stem);
        corners(&mut pts);
        // The head's tip and the shaft's end are the last four samples' first two: split them back out.
        let n = pts.len();
        let tip = pts[n - 3];
        let at = pts[n - 4];
        let mut shaft = pts[..n - 4].to_vec();
        shaft.push(at);
        let head_corners = [pts[n - 2], pts[n - 1]];
        // Badge: beside the foot, on the inside of the bend.
        let rb: f32 = 0.125;
        let badge = [0.05 + 0.08 + rb, 0.0 - rb];
        let (mut x0, mut x1) = (badge[0] - rb, badge[0] + rb);
        for p in shaft.iter().chain(&[tip]).chain(&head_corners) {
            x0 = x0.min(p[0]);
            x1 = x1.max(p[0]);
        }
        let (cx, y0) = ((x0 + x1) / 2.0, 0.44);
        let map = |p: [f32; 2]| [p[0] - cx, y0 + p[1]];
        let mut line: Vec<[f32; 2]> = shaft.iter().map(|&p| map(p)).collect();
        let end = line.pop().unwrap();
        let tip = map(tip);
        self.head(tip, dir[1].atan2(dir[0]));
        line.push(end);
        self.stroke(&line);
        let called = if grade >= 6 { "H".to_owned() } else { (7 - grade).to_string() };
        self.badge(map(badge), rb, &called);
    }

    /// Winding road: a smooth S of two soft bends, ending straight under its head.
    fn twisty(&mut self) {
        let points = (0..=48)
            .map(|i| {
                let t = i as f32 / 48.0;
                let u = (t / 0.72).min(1.0);
                let pi = std::f32::consts::PI;
                [0.27 * (2.0 * pi * u).sin() * (pi * u).sin(), 0.44 - 0.88 * t]
            })
            .collect();
        self.arrow(points);
    }

    /// The road's sides closing in, with the direction of travel between them.
    fn narrow(&mut self) {
        self.seg([-0.38, 0.40], [-0.22, -0.40]);
        self.seg([0.38, 0.40], [0.22, -0.40]);
        let base = self.head([0.0, -0.40], -std::f32::consts::FRAC_PI_2);
        self.seg([0.0, 0.30], base);
    }

    /// Over a crest (bump and jump share the symbol): the road's profile climbing to a hump and falling away,
    /// the road beyond the crest shown as dashes that shrink out of sight.
    fn crest(&mut self) {
        let mut hump = cubic([-0.44, 0.26], [-0.26, 0.26], [-0.22, -0.22], [0.0, -0.22], 16);
        hump.extend(cubic([0.0, -0.22], [0.16, -0.22], [0.14, -0.02], [0.24, 0.10], 16));
        self.stroke(&hump);
        self.seg([0.30, 0.17], [0.36, 0.24]);
        self.dot([0.43, 0.32], 0.045);
    }

    /// The ford's waves: three broad ripples.
    fn water(&mut self) {
        for y in [-0.24, 0.0, 0.24] {
            let wave = (0..=24)
                .map(|i| {
                    let x = -0.38 + 0.76 * i as f32 / 24.0;
                    [x, y + 0.07 * ((x + 0.38) / 0.76 * 2.0 * std::f32::consts::PI).sin()]
                })
                .collect::<Vec<_>>();
            self.stroke(&wave);
        }
    }

    /// A warning triangle with a bold exclamation mark (a stroke and a dot).
    fn caution(&mut self) {
        self.stroke(&[[0.0, -0.40], [-0.41, 0.31], [0.41, 0.31], [0.0, -0.40]]);
        self.seg([0.0, -0.10], [0.0, 0.06]);
        self.dot([0.0, 0.19], 0.055);
    }

    /// Flat out: two chevrons pointing forward.
    fn flat(&mut self) {
        for y in [-0.15, 0.17] {
            self.stroke(&[[-0.34, y + 0.14], [0.0, y - 0.14], [0.34, y + 0.14]]);
        }
    }

    /// A bridge seen from the side: a solid deck over one round arch.
    fn bridge(&mut self) {
        self.fills.push(vec![self.pt(-0.43, -0.28), self.pt(0.43, -0.28), self.pt(0.43, -0.12), self.pt(-0.43, -0.12)]);
        let mut arch = vec![[-0.29, 0.34]];
        arch.extend((0..=20).map(|i| {
            let a = std::f32::consts::PI * i as f32 / 20.0;
            [-0.29 * a.cos(), 0.30 - 0.29 * a.sin() * 1.0]
        }));
        arch.push([0.29, 0.34]);
        self.stroke(&arch);
    }

    /// A straight road ahead: a long dashed arrow (flat out has its chevrons, a called grade 6 its bend).
    fn straight(&mut self) {
        let base = self.head([0.0, -0.44], -std::f32::consts::FRAC_PI_2);
        self.seg([0.0, base[1]], [0.0, -0.08]);
        self.seg([0.0, 0.02], [0.0, 0.18]);
        self.seg([0.0, 0.28], [0.0, 0.44]);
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
