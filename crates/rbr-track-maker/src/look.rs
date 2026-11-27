//! How the road looks beyond its asphalt: a small JSON read from the video (`--road-look FILE`), by route metres.
//!
//! ```json
//! { "tint": [1.05, 1.0, 0.9],
//!   "sections": [{ "from": 0, "to": 250, "gain": 0.45, "litter": 0.1 }],
//!   "markings": [{ "kind": "edge", "from": 9650, "to": 11350, "side": "right", "width": 0.13 },
//!                { "kind": "centre", "from": 10650, "to": 11350, "style": "solid" }] }
//! ```
//! `tint` multiplies the road texture's colour; a section's `gain` is the light the road takes there (`ReRbrLight`,
//! default 1) and `litter` how many leaves lie on it (0..1, 0.1 where no section reaches); markings are the paint
//! drawn over the road: edge lines (`side` left, right or both, the default; as seen driving the stage's direction) and a
//! centre line (`style` dashed, the default, or solid); `width` in metres overrides the line's width. Drawn only: no collision, no surface ids.
use rbr_btb_writer::geometry::{Grid, Triangle};
use rbr_btb_writer::road::Line;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub from: f64,
    pub to: f64,
    pub gain: f64,
    pub litter: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Marking {
    pub centre: bool,
    pub from: f64,
    pub to: f64,
    /// Edge lines: the sides painted, +1 left, -1 right, as seen driving forward.
    pub sides: Vec<f64>,
    /// Centre line: one unbroken strip instead of dashes.
    pub solid: bool,
    /// Line width in metres, the default of its kind where none.
    pub width: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Look {
    pub tint: [f32; 3],
    pub sections: Vec<Section>,
    pub markings: Vec<Marking>,
}

/// Leaves where no section says.
pub const LITTER: f64 = 0.1;
/// The light gain's steps: sections within one step share a material.
const GAIN_STEP: f64 = 0.04;
/// Leaf litter's two textures: bare roads and roads under trees.
const LITTER_LEVELS: [f64; 2] = [0.1, 0.9];

impl Look {
    pub fn load(path: &Path) -> Result<Look, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Look, String> {
        let json: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64);
        let range = |v: &Value| match (number(v, "from"), number(v, "to")) {
            (Some(a), Some(b)) if b > a => Ok((a, b)),
            _ => Err(format!("{v}: needs from < to")),
        };
        let mut look = Look { tint: [1.; 3], ..Look::default() };
        if let Some(t) = json.get("tint").and_then(Value::as_array) {
            let t: Vec<f64> = t.iter().filter_map(Value::as_f64).collect();
            if t.len() != 3 {
                return Err("tint needs 3 numbers".into());
            }
            look.tint = [t[0] as f32, t[1] as f32, t[2] as f32];
        }
        for v in json.get("sections").and_then(Value::as_array).into_iter().flatten() {
            let (from, to) = range(v)?;
            let gain = number(v, "gain").unwrap_or(1.).clamp(0.1, 2.);
            look.sections.push(Section { from, to, gain, litter: number(v, "litter").unwrap_or(LITTER).clamp(0., 1.) });
        }
        for v in json.get("markings").and_then(Value::as_array).into_iter().flatten() {
            let (from, to) = range(v)?;
            let centre = match v.get("kind").and_then(Value::as_str) {
                Some("centre") => true,
                Some("edge") => false,
                other => return Err(format!("marking kind centre or edge, not {other:?}")),
            };
            let sides = match v.get("side").and_then(Value::as_str) {
                None | Some("both") => vec![-1., 1.],
                Some("left") => vec![1.],
                Some("right") => vec![-1.],
                other => return Err(format!("marking side left, right or both, not {other:?}")),
            };
            let solid = match v.get("style").and_then(Value::as_str) {
                None | Some("dashed") => false,
                Some("solid") => true,
                other => return Err(format!("marking style dashed or solid, not {other:?}")),
            };
            look.markings.push(Marking { centre, from, to, sides, solid, width: number(v, "width") });
        }
        Ok(look)
    }

    /// The material key at route metres `route`: the light gain in steps and the leaf level (an index in [`LITTER_LEVELS`]).
    pub fn variant(&self, route: f64) -> (i32, usize) {
        let section = self.sections.iter().find(|s| (s.from..s.to).contains(&route));
        let (gain, litter) = section.map_or((1., LITTER), |s| (s.gain, s.litter));
        let level = usize::from(litter > (LITTER_LEVELS[0] + LITTER_LEVELS[1]) / 2.);
        ((gain / GAIN_STEP).round() as i32, level)
    }

    /// A key's light gain and leaf amount.
    pub fn values(key: (i32, usize)) -> (f64, f64) {
        (f64::from(key.0) * GAIN_STEP, LITTER_LEVELS[key.1])
    }
}

/// Metres the paint lies over the collision surface: the ribbon's 2 cm and 2 cm more.
const LIFT: f64 = 0.04;
/// Centre dashes: the pattern's length and the dash in it, metres.
const DASH: (f64, f64) = (6., 2.);
/// Line widths, and the edge line's distance from the paved edge.
const EDGE_WIDTH: f64 = 0.13;
const CENTRE_WIDTH: f64 = 0.12;
const EDGE_INSET: f64 = 0.35;
/// Metres between a strip's sections, and along the paint texture.
const STEP: f64 = 0.5;
const PAINT_PERIOD: f64 = 4.;
/// Roads narrower than this (paved width, metres) carry no edge lines.
const EDGE_MIN_WIDTH: f64 = 3.6;

/// One strip of paint from arc `a` to `b` of the course, its middle `offset(s)` left of the road's middle, `width` wide.
fn strip(
    out: &mut Vec<Triangle>,
    (a, b): (f64, f64),
    width: f64,
    offset: &dyn Fn(f64) -> f64,
    line: &Line,
    grid: &Grid,
) {
    let n = ((b - a) / STEP).ceil().max(1.) as usize;
    let v0 = (a / PAINT_PERIOD).floor();
    let rows: Vec<[([f64; 3], [f32; 3]); 2]> = (0..=n)
        .map(|i| {
            let s = (a + (b - a) * i as f64 / n as f64).clamp(0., line.length());
            let (c, _) = line.sample(s);
            let (p, q) = (line.sample((s - 0.5).max(0.)).0, line.sample((s + 0.5).min(line.length())).0);
            let heading = (q[1] - p[1]).atan2(q[0] - p[0]);
            let normal = [-heading.sin(), heading.cos()];
            [-0.5, 0.5].map(|side| {
                let o = offset(s) + side * width;
                let (x, y) = (c[0] + normal[0] * o, c[1] + normal[1] * o);
                let found = grid.ground(x, y, c[2]).filter(|(h, _)| (h - c[2]).abs() < 0.6);
                let up = found.map_or([0., 0., 1.], |(_, t)| {
                    let v = t.normal().map(|v| v as f32);
                    if v[2] < 0. {
                        v.map(|c| -c)
                    } else {
                        v
                    }
                });
                ([x, y, found.map_or(c[2], |(h, _)| h) + LIFT], up)
            })
        })
        .collect();
    for (i, pair) in rows.windows(2).enumerate() {
        let v = |k: usize| ((a + (b - a) * (i + k) as f64 / n as f64) / PAINT_PERIOD - v0) as f32;
        let vertex = |k: usize, c: usize| (pair[k][c].0, [c as f32, v(k)], pair[k][c].1);
        let (p00, p01, p10, p11) = (vertex(0, 0), vertex(0, 1), vertex(1, 0), vertex(1, 1));
        for c in [[p00, p01, p10], [p10, p01, p11]] {
            out.push(Triangle { pos: c.map(|v| v.0), uv: c.map(|v| v.1), normal: c.map(|v| v.2), material: None });
        }
    }
}

/// The paint of `look`'s markings over the road, in the course's arc lengths: `to_arc` maps route metres to them.
/// `line` carries the paved width, `shift` the strip's middle's offset (as the ribbon's).
pub fn paint(look: &Look, to_arc: &dyn Fn(f64) -> f64, line: &Line, shift: &Line, grid: &Grid) -> Vec<Triangle> {
    let mut out = Vec::new();
    let length = line.length();
    for m in &look.markings {
        let (a, b) = (to_arc(m.from).max(0.), to_arc(m.to).min(length));
        if b <= a {
            continue;
        }
        if m.centre {
            let width = m.width.unwrap_or(CENTRE_WIDTH);
            let centre = |s| shift.width_along(s);
            if m.solid {
                strip(&mut out, (a, b), width, &centre, line, grid);
            } else {
                let mut s = a;
                while s + DASH.1 <= b {
                    strip(&mut out, (s, s + DASH.1), width, &centre, line, grid);
                    s += DASH.0;
                }
            }
        } else {
            // Runs of road wide enough, a side at a time.
            for &side in &m.sides {
                let mut run: Option<f64> = None;
                let mut s = a;
                while s <= b + STEP {
                    let wide = s <= b && line.width_at(s) >= EDGE_MIN_WIDTH;
                    match (wide, run) {
                        (true, None) => run = Some(s),
                        (false, Some(from)) => {
                            let offset = |s: f64| shift.width_along(s) + side * (line.width_along(s) / 2. - EDGE_INSET);
                            strip(&mut out, (from, s - STEP), m.width.unwrap_or(EDGE_WIDTH), &offset, line, grid);
                            run = None;
                        }
                        _ => {}
                    }
                    s += STEP;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_json_is_read_and_a_section_picks_its_material() {
        let look = Look::parse(
            r#"{"tint":[1.1,1,0.9],"sections":[{"from":0,"to":100,"gain":0.5,"litter":0.9},{"from":100,"to":200,"gain":0.52}],
                "markings":[{"kind":"edge","from":10,"to":20},{"kind":"centre","from":12,"to":18}]}"#,
        )
        .unwrap();
        assert_eq!(look.tint, [1.1, 1., 0.9]);
        assert_eq!(look.markings.len(), 2);
        let (a, b, c) = (look.variant(50.), look.variant(150.), look.variant(300.));
        assert_eq!(a, (13, 1));
        assert_eq!(b, (13, 0));
        assert_eq!(c, (25, 0));
        assert!((Look::values(a).0 - 0.52).abs() < 1e-9);
        assert!(Look::parse(r#"{"markings":[{"kind":"zebra","from":0,"to":1}]}"#).is_err());
        assert!(Look::parse(r#"{"markings":[{"kind":"edge","side":"up","from":0,"to":1}]}"#).is_err());
        assert!(Look::parse(r#"{"markings":[{"kind":"centre","style":"wavy","from":0,"to":1}]}"#).is_err());
        let m = Look::parse(
            r#"{"markings":[{"kind":"edge","side":"left","from":0,"to":1,"width":0.08},{"kind":"centre","style":"solid","from":0,"to":1}]}"#,
        )
        .unwrap()
        .markings;
        assert_eq!((m[0].sides.clone(), m[0].width, m[1].solid), (vec![1.], Some(0.08), true));
        assert_eq!(look.markings[0].sides, [-1., 1.]);
        assert!(Look::parse(r#"{"sections":[{"from":5,"to":1}]}"#).is_err());
    }

    #[test]
    fn paint_lies_on_the_road_in_dashes_and_edge_lines() {
        let flat = |pos| Triangle { pos, uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
        let floor = [
            flat([[-10., -10., 0.], [200., -10., 0.], [-10., 10., 0.]]),
            flat([[200., -10., 0.], [200., 10., 0.], [-10., 10., 0.]]),
        ];
        let grid = Grid::new(floor.iter().collect(), 4.);
        let line = Line::new((0..=40).map(|i| [f64::from(i) * 2.5, 0., 0.]).collect(), vec![5.; 41]);
        let shift = Line { width: vec![0.; 41], ..line.clone() };
        let look = Look {
            tint: [1.; 3],
            sections: vec![],
            markings: vec![
                Marking { centre: true, from: 10., to: 40., sides: vec![], solid: false, width: None },
                Marking { centre: false, from: 50., to: 60., sides: vec![-1., 1.], solid: false, width: None },
                Marking { centre: true, from: 70., to: 80., sides: vec![], solid: true, width: None },
                Marking { centre: false, from: 90., to: 100., sides: vec![1.], solid: false, width: Some(0.08) },
            ],
        };
        let triangles = paint(&look, &|r| r, &line, &shift, &grid);
        let centre: Vec<_> =
            triangles.iter().filter(|t| t.pos.iter().all(|p| p[1].abs() < 0.1 && p[0] < 45.)).collect();
        // Dashes at 10, 16, 22, 28, 34: five of 4 sections, 2 triangles each.
        assert_eq!(centre.len(), 5 * 4 * 2);
        let edges: Vec<_> = triangles.iter().filter(|t| t.pos.iter().all(|p| (49.9..=61.).contains(&p[0]))).collect();
        assert!(!edges.is_empty() && edges.iter().all(|t| t.pos.iter().all(|p| (p[1].abs() - 2.15).abs() < 0.1)));
        // A solid centre line is one strip: 20 sections of 0.5 m, 2 triangles each.
        let solid: Vec<_> = triangles.iter().filter(|t| t.pos.iter().all(|p| (70. ..=80.).contains(&p[0]))).collect();
        assert_eq!(solid.len(), 20 * 2);
        // A left edge line only, 8 cm wide, on +y.
        let left: Vec<_> = triangles.iter().filter(|t| t.pos.iter().all(|p| p[0] >= 89.9)).collect();
        assert!(!left.is_empty() && left.iter().all(|t| t.pos.iter().all(|p| (p[1] - 2.15).abs() < 0.05)));
        for t in &triangles {
            assert!(t.normal()[2] < 0. && t.pos.iter().all(|p| (p[2] - LIFT).abs() < 1e-9));
        }
    }
}
