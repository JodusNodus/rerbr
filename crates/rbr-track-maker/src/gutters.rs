//! Concrete gutters ("filets d'eau") along a village road's paved edge (`--gutters FILE`): a light-grey strip of 0.2-0.5 m
//! beside the asphalt, drawn flush with it and given the road surface in the collision. The runs come from the video:
//!
//! ```json
//! { "gutters": [{ "from": 240, "to": 330, "side": "right", "width": 0.5 }] }
//! ```
//! (route metres, `side` as the car faces forward). The verge is not painted beside a gutter (`verge::mute`).
use rbr_btb_writer::geometry::{Grid, Triangle};
use rbr_btb_writer::road::Line;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub from: f64,
    pub to: f64,
    pub left: bool,
    pub width: f64,
}

/// Width where a run gives none, metres.
const WIDTH: f64 = 0.35;
/// Drawn over the collision surface (the road ribbon's 2 cm and 1 cm more); the collision's middle column lies [`MID_LIFT`]
/// over the surface and its edges on it, so a wheel meets no step.
const LIFT: f64 = 0.03;
const MID_LIFT: f64 = 0.01;
/// Metres between sections, along which the strip narrows from nothing at each end of a run, and per texture repeat.
const STEP: f64 = 0.5;
const TAPER: f64 = 4.;
const PERIOD: f64 = 4.;
/// A piece of a run is at most this long: each takes the road's light gain at its middle.
const PIECE: f64 = 10.;

pub fn load(path: &Path) -> Result<Vec<Run>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(text: &str) -> Result<Vec<Run>, String> {
    let json: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut runs = Vec::new();
    for v in json.get("gutters").and_then(Value::as_array).into_iter().flatten() {
        let number = |key: &str| v.get(key).and_then(Value::as_f64);
        let left = match v.get("side").and_then(Value::as_str) {
            Some("left") => true,
            Some("right") => false,
            other => return Err(format!("gutter side left or right, not {other:?}")),
        };
        match (number("from"), number("to")) {
            (Some(from), Some(to)) if to > from => {
                runs.push(Run { from, to, left, width: number("width").unwrap_or(WIDTH).clamp(0.1, 1.) })
            }
            _ => return Err(format!("{v}: needs from < to")),
        }
    }
    Ok(runs)
}

/// Gutters as pieces (the route metre of each one's middle, its triangles) and the collision strips (road surface).
#[derive(Default)]
pub struct Drawn {
    pub pieces: Vec<(f64, Vec<Triangle>)>,
    pub collision: Vec<Triangle>,
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The gutters of `runs` beside `line` (the paved width) and its middle's `shift`, on the surface `grid`. `to_arc` maps the
/// runs' arcs (of the cut's fitted line, converted from route metres) to the line's arc lengths; `road_id` is the collision's surface.
pub fn build(runs: &[Run], to_arc: &dyn Fn(f64) -> f64, line: &Line, shift: &Line, grid: &Grid, road_id: u32) -> Drawn {
    let mut out = Drawn::default();
    for run in runs {
        let (a, b) = (to_arc(run.from).max(0.), to_arc(run.to).min(line.length()));
        let sign = if run.left { 1. } else { -1. };
        let pieces = ((b - a) / PIECE).ceil().max(0.) as usize;
        for k in 0..pieces {
            let (pa, pb) = (a + (b - a) * k as f64 / pieces as f64, a + (b - a) * (k + 1) as f64 / pieces as f64);
            let n = ((pb - pa) / STEP).ceil().max(1.) as usize;
            // Rows of three columns, the one nearest the middle first; heights are the paved edge's, higher where the ground is.
            let rows: Vec<[([f64; 3], [f32; 3]); 3]> = (0..=n)
                .map(|i| {
                    let s = (pa + (pb - pa) * i as f64 / n as f64).clamp(0., line.length());
                    let (c, _) = line.sample(s);
                    let (p, q) = (line.sample((s - 0.5).max(0.)).0, line.sample((s + 0.5).min(line.length())).0);
                    let heading = (q[1] - p[1]).atan2(q[0] - p[0]);
                    let normal = [-heading.sin(), heading.cos()];
                    let edge = shift.width_along(s) + sign * line.width_along(s) / 2.;
                    let width = run.width * smooth(((s - a).min(b - s)) / TAPER);
                    let at = |o: f64| [c[0] + normal[0] * (edge + sign * o), c[1] + normal[1] * (edge + sign * o)];
                    let surface = |p: [f64; 2], z: f64| grid.ground(p[0], p[1], z).filter(|(h, _)| (h - z).abs() < 0.6);
                    let inner = surface(at(0.), c[2]);
                    let z0 = inner.map_or(c[2], |(h, _)| h);
                    let up = inner.map_or([0., 0., 1.], |(_, t)| {
                        let v = t.normal().map(|v| v as f32);
                        if v[2] < 0. {
                            v.map(|c| -c)
                        } else {
                            v
                        }
                    });
                    [0., 0.5, 1.].map(|f| {
                        let p = at(width * f);
                        let z = surface(p, z0).map_or(z0, |(h, _)| h.max(z0));
                        ([p[0], p[1], z], up)
                    })
                })
                .collect();
            let (mut drawn, v0) = (Vec::with_capacity(n * 4), (pa / PERIOD).floor());
            for (i, pair) in rows.windows(2).enumerate() {
                let v = |j: usize| ((pa + (pb - pa) * (i + j) as f64 / n as f64) / PERIOD - v0) as f32;
                // Columns run from the right to the left of the road, whichever side the gutter is on.
                let vertex = |j: usize, c: usize| {
                    let (p, up) = pair[j][if run.left { c } else { 2 - c }];
                    (p, [c as f32 / 2., v(j)], up)
                };
                for c in 0..2 {
                    let (p00, p01, p10, p11) = (vertex(0, c), vertex(0, c + 1), vertex(1, c), vertex(1, c + 1));
                    for t in [[p00, p01, p10], [p10, p01, p11]] {
                        let lift = |lift: &dyn Fn(usize) -> f64| Triangle {
                            pos: std::array::from_fn(|m| {
                                let mut p = t[m].0;
                                p[2] += lift(m);
                                p
                            }),
                            uv: t.map(|v| v.1),
                            normal: t.map(|v| v.2),
                            material: None,
                        };
                        drawn.push(lift(&|_| LIFT));
                        let mut c = lift(&|m| if t[m].1[0] == 0.5 { MID_LIFT } else { 0. });
                        c.material = Some(road_id);
                        out.collision.push(c);
                    }
                }
            }
            out.pieces.push((run.from + ((pa + pb) / 2. - a), drawn));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_json_is_read() {
        let runs =
            parse(r#"{"gutters":[{"from":1,"to":9,"side":"left","width":0.4},{"from":2,"to":3,"side":"right"}]}"#)
                .unwrap();
        assert_eq!(runs[0], Run { from: 1., to: 9., left: true, width: 0.4 });
        assert_eq!(runs[1].width, WIDTH);
        assert!(parse(r#"{"gutters":[{"from":1,"to":9,"side":"up"}]}"#).is_err());
        assert!(parse(r#"{"gutters":[{"from":9,"to":1,"side":"left"}]}"#).is_err());
    }

    #[test]
    fn a_gutter_lies_beside_the_edge_flush_with_the_road_id_and_no_step() {
        let flat = |pos| Triangle { pos, uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
        let floor = [
            flat([[-10., -10., 0.], [200., -10., 0.], [-10., 10., 0.]]),
            flat([[200., -10., 0.], [200., 10., 0.], [-10., 10., 0.]]),
        ];
        let grid = Grid::new(floor.iter().collect(), 4.);
        let line = Line::new((0..=40).map(|i| [f64::from(i) * 2.5, 0., 0.]).collect(), vec![5.; 41]);
        let shift = Line { width: vec![0.; 41], ..line.clone() };
        let run = Run { from: 20., to: 60., left: false, width: 0.5 };
        let out = build(&[run], &|r| r, &line, &shift, &grid, 7);
        assert_eq!(out.pieces.len(), 4);
        assert!(!out.collision.is_empty());
        for t in &out.collision {
            assert_eq!(t.material, Some(7));
            // To the right of the paved edge (y = -2.5), at most 0.5 m wide; on the surface at the edges, 1 cm over in the middle.
            for (p, uv) in t.pos.iter().zip(&t.uv) {
                assert!(p[1] <= -2.5 + 1e-9 && p[1] >= -3. - 1e-9, "{p:?}");
                let lift = if uv[0] == 0.5 { MID_LIFT } else { 0. };
                assert!((p[2] - lift).abs() < 1e-9, "{p:?}");
            }
            assert!(t.normal()[2] < 1e-12);
        }
        for t in out.pieces.iter().flat_map(|p| &p.1) {
            assert!(t.pos.iter().all(|p| (p[2] - LIFT).abs() < 1e-9) && t.normal()[2] < 1e-12);
        }
    }
}
