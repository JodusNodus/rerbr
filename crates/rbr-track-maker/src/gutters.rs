//! Concrete gutters ("filets d'eau") along a village road's paved edge (`--gutters FILE`): a weathered concrete strip of
//! 0.2-0.5 m over the outer part of the paved surface, given the road surface in the collision; the asphalt ribbon ends
//! at its inner edge ([`Inset`]). PICC's surveyed road edge already takes the strips in (Chevron route 4975-5200: our
//! paved 4.6-5.3 m against 3.2-3.5 m of asphalt between the strips on the photo), so a strip laid outside it doubled
//! them; the paved edge, the collision's extent, the verge and the driveline stay where the survey puts them. The runs
//! come from the video:
//!
//! ```json
//! { "gutters": [{ "from": 240, "to": 330, "side": "right", "width": 0.5 },
//!               { "from": 400, "to": 420, "side": "left", "width": 0.15, "kind": "kerb", "height": 0.12 }] }
//! ```
//! (route metres, `side` as the car faces forward). `kind` `flush` (the default) lies on the ground; `kerb` is a raised
//! kerb stone, `height` over the asphalt. The verge is not painted beside a gutter (`verge::mute`).
use crate::road::{noise, rnd, smooth as ramp};
use rbr_btb_writer::geometry::{Grid, Triangle};
use rbr_btb_writer::road::Line;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// On the road from the paved edge inwards: the Chevron village strips (Street View 2.5-3.0 km, looking down).
    Flush,
    /// A kerb stone, its top this many metres over the asphalt, its back at the paved edge.
    Kerb { height: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub from: f64,
    pub to: f64,
    pub left: bool,
    /// Across the strip; a kerb's top.
    pub width: f64,
    pub kind: Kind,
}

/// Width where a run gives none, metres.
const WIDTH: f64 = 0.35;
/// A kerb's height where a run gives none, and the heights it may give, metres.
const KERB: f64 = 0.10;
const KERB_RANGE: [f64; 2] = [0.05, 0.15];
/// Across a kerb's chamfered face towards the road, metres.
const CHAMFER: f64 = 0.05;
/// The most a flush strip falls across, outwards, where the surface under it is lower than its inner edge; what is left
/// closes the strip's outer skirt. At `h.max(z0)` (level over falling ground) the strips floated as raised kerbs.
const CROSS_FALL: f64 = 0.08;
/// A kerb is drawn over the collision surface by the road ribbon's 2 cm and 1 cm more; a flush strip's collision middle
/// column lies [`MID_LIFT`] over the surface and its edges on it, so a wheel meets no step.
const LIFT: f64 = 0.03;
const MID_LIFT: f64 = 0.01;
/// A flush strip is drawn 3 mm over the drawn asphalt (`build::RIBBON_LIFT`), whose edge reaches [`JOINT`] metres under
/// it: at [`LIFT`], a centimetre proud, with the asphalt's dark frayed edge beside it, it read as a raised kerb from the
/// seat (Chevron s3566-3600; Street View s3575 looking down: level, a joint line between).
const FLUSH_LIFT: f64 = crate::build::RIBBON_LIFT + 0.003;
pub(crate) const JOINT: f64 = 0.05;
/// The outer skirt reaches this far under the ground, so no gap shows where the drawn ground's triangles differ.
const SINK: f64 = 0.05;
/// Metres between sections, along which the strip narrows from nothing at each end of a run, and per texture repeat.
const STEP: f64 = 0.5;
const TAPER: f64 = 4.;
const PERIOD: f64 = 4.;
/// A piece of a run is at most this long: each takes the road's light gain at its middle.
const PIECE: f64 = 10.;
/// The texture's u: the top from the asphalt's joint (0) to the outer edge ([`TOP`]); the skirt's side [`SIDE`] to 1.
const TOP: f32 = 0.8;
const SIDE: f32 = 0.9;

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
        let kind = match v.get("kind").and_then(Value::as_str) {
            None | Some("flush") => Kind::Flush,
            Some("kerb") => Kind::Kerb { height: number("height").unwrap_or(KERB).clamp(KERB_RANGE[0], KERB_RANGE[1]) },
            Some(other) => return Err(format!("gutter kind flush or kerb, not {other:?}")),
        };
        match (number("from"), number("to")) {
            (Some(from), Some(to)) if to > from => {
                runs.push(Run { from, to, left, width: number("width").unwrap_or(WIDTH).clamp(0.1, 1.), kind })
            }
            _ => return Err(format!("{v}: needs from < to")),
        }
    }
    Ok(runs)
}

/// How far in from the paved edge a run's strip reaches where it has narrowed to `taper` (0..1) of its width: a kerb's
/// chamfer comes on top of its width.
fn band(run: &Run, taper: f64) -> f64 {
    match run.kind {
        Kind::Flush => run.width * taper,
        Kind::Kerb { .. } => CHAMFER + run.width * taper,
    }
}

/// The runs on the line's arcs (each overlap the later entry's, as drawn): how far in from each paved edge the asphalt
/// ribbon stops, `[right, left]` metres at an arc, tapering as the strips do.
pub struct Inset(Vec<(f64, f64, Run)>);

impl Inset {
    pub fn new(runs: &[Run], to_arc: &dyn Fn(f64) -> f64, length: f64) -> Inset {
        Inset(owned(runs).into_iter().map(|r| (to_arc(r.from).max(0.), to_arc(r.to).min(length), r)).collect())
    }

    pub fn at(&self, s: f64) -> [f64; 2] {
        let mut out = [0f64; 2];
        for (a, b, run) in self.0.iter().filter(|(a, b, _)| (*a..=*b).contains(&s)) {
            let side = usize::from(run.left);
            out[side] = out[side].max(band(run, smooth(((s - a).min(b - s)) / TAPER)));
        }
        out
    }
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

/// A point of a section across a strip: position, texture u, normal, lift of its collision over the drawn shape's
/// (`None`: drawn only).
#[derive(Clone, Copy)]
struct Point {
    pos: [f64; 3],
    u: f32,
    normal: [f32; 3],
    collide: Option<f64>,
}

/// One section across a run, from its inner edge outwards to the paved edge, and the pairs of its points that make
/// faces. `edge` is the inner edge's point and `z0` its height; `out` the horizontal unit vector away from the road; `ground` the surface
/// height at a point near a height; `taper` 0..1 at the run's ends.
fn section(
    run: &Run,
    edge: [f64; 2],
    z0: f64,
    out: [f64; 2],
    up: [f32; 3],
    ground: &dyn Fn([f64; 2], f64) -> Option<f64>,
    taper: f64,
) -> (Vec<Point>, &'static [(usize, usize)]) {
    let at = |o: f64| [edge[0] + out[0] * o, edge[1] + out[1] * o];
    let side = [out[0] as f32, out[1] as f32, 0.];
    let point = |p: [f64; 2], z: f64, u: f32, normal: [f32; 3], collide: Option<f64>| Point {
        pos: [p[0], p[1], z],
        u,
        normal,
        collide,
    };
    match run.kind {
        Kind::Flush => {
            let width = run.width * taper;
            // On the surface where it is higher than the inner edge, else falling to it at most CROSS_FALL.
            let z = |o: f64| ground(at(o), z0).map_or(z0, |h| h.max(z0 - CROSS_FALL * o));
            let rim = at(width);
            let (top, foot) = (z(width), ground(rim, z0).unwrap_or(z0 - CROSS_FALL * width));
            let points = vec![
                point(at(0.), z0, 0., up, Some(0.)),
                point(at(width / 2.), z(width / 2.), TOP / 2., up, Some(MID_LIFT)),
                point(rim, top, TOP, up, Some(0.)),
                point(rim, top, SIDE, side, None),
                point(rim, foot - SINK - FLUSH_LIFT, 1., side, None),
            ];
            (points, &[(0, 1), (1, 2), (3, 4)])
        }
        Kind::Kerb { height } => {
            let top = z0 + height * taper;
            let rim = at(CHAMFER + run.width * taper);
            let foot = ground(rim, top).unwrap_or(z0).min(top);
            // The chamfer's normal: up and towards the road, the face rising `height` over CHAMFER.
            let (rise, across) = ((height * taper) as f32, CHAMFER as f32);
            let k = (rise * rise + across * across).sqrt();
            let face = [-side[0] * rise / k, -side[1] * rise / k, across / k];
            let points = vec![
                // The face in clean concrete (u past the joint's dirt line): with it, its lower half drew near black.
                point(at(0.), z0, 0.12, face, Some(0.)),
                point(at(CHAMFER), top, 0.2, face, Some(0.)),
                point(at(CHAMFER), top, 0.2, up, Some(0.)),
                point(rim, top, TOP, up, Some(0.)),
                // The back down to the ground: in the collision too, a wheel on the top meets the same shape.
                point(rim, top, SIDE, side, Some(0.)),
                point(rim, foot - SINK - LIFT, 1., side, Some(SINK + LIFT)),
            ];
            (points, &[(0, 1), (2, 3), (4, 5)])
        }
    }
}

/// `runs` with each overlap on one side given to the later entry: the earlier run is cut there (the look's entries come
/// after the `--gutters` file's), so a `kerb` entry replaces a `flush` run over its metres.
fn owned(runs: &[Run]) -> Vec<Run> {
    let mut out = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let mut parts = vec![run.clone()];
        for later in runs[i + 1..].iter().filter(|r| r.left == run.left) {
            parts = parts
                .into_iter()
                .flat_map(|p| {
                    let before = Run { to: p.to.min(later.from), ..p.clone() };
                    let after = Run { from: p.from.max(later.to), ..p };
                    [before, after].into_iter().filter(|r| r.to > r.from)
                })
                .collect();
        }
        out.extend(parts);
    }
    out
}

/// The gutters of `runs` inside the paved edges of `line` (the paved width) and its middle's `shift`, on the surface `grid`. `to_arc` maps the
/// runs' arcs (of the cut's fitted line, converted from route metres) to the line's arc lengths; `road_id` is the collision's surface.
pub fn build(runs: &[Run], to_arc: &dyn Fn(f64) -> f64, line: &Line, shift: &Line, grid: &Grid, road_id: u32) -> Drawn {
    let mut out = Drawn::default();
    for run in &owned(runs) {
        let (a, b) = (to_arc(run.from).max(0.), to_arc(run.to).min(line.length()));
        let sign = if run.left { 1. } else { -1. };
        let lift = if run.kind == Kind::Flush { FLUSH_LIFT } else { LIFT };
        let pieces = ((b - a) / PIECE).ceil().max(0.) as usize;
        for k in 0..pieces {
            let (pa, pb) = (a + (b - a) * k as f64 / pieces as f64, a + (b - a) * (k + 1) as f64 / pieces as f64);
            let n = ((pb - pa) / STEP).ceil().max(1.) as usize;
            let mut faces = &[][..];
            let rows: Vec<Vec<Point>> = (0..=n)
                .map(|i| {
                    let s = (pa + (pb - pa) * i as f64 / n as f64).clamp(0., line.length());
                    let (c, _) = line.sample(s);
                    let (p, q) = (line.sample((s - 0.5).max(0.)).0, line.sample((s + 0.5).min(line.length())).0);
                    let heading = (q[1] - p[1]).atan2(q[0] - p[0]);
                    let out = [-heading.sin() * sign, heading.cos() * sign];
                    let taper = smooth(((s - a).min(b - s)) / TAPER);
                    let o = shift.width_along(s) * sign + line.width_along(s) / 2. - band(run, taper);
                    let edge = [c[0] + out[0] * o, c[1] + out[1] * o];
                    let surface = |p: [f64; 2], z: f64| grid.ground(p[0], p[1], z).filter(|(h, _)| (h - z).abs() < 0.6);
                    let inner = surface(edge, c[2]);
                    let z0 = inner.map_or(c[2], |(h, _)| h);
                    let up = inner.map_or([0., 0., 1.], |(_, t)| {
                        let v = t.normal().map(|v| v as f32);
                        if v[2] < 0. {
                            v.map(|c| -c)
                        } else {
                            v
                        }
                    });
                    let (points, pairs) = section(run, edge, z0, out, up, &|p, z| surface(p, z).map(|(h, _)| h), taper);
                    faces = pairs;
                    points
                })
                .collect();
            let (mut drawn, v0) = (Vec::with_capacity(n * 6), (pa / PERIOD).floor());
            for (i, pair) in rows.windows(2).enumerate() {
                let v = |j: usize| ((pa + (pb - pa) * (i + j) as f64 / n as f64) / PERIOD - v0) as f32;
                for &(e, f) in faces {
                    // Points run from the right to the left of the road, whichever side the gutter is on.
                    let (e, f) = if run.left { (e, f) } else { (f, e) };
                    let (p00, p01, p10, p11) = (pair[0][e], pair[0][f], pair[1][e], pair[1][f]);
                    let corners = [[(p00, 0), (p01, 0), (p10, 1)], [(p10, 1), (p01, 0), (p11, 1)]];
                    for t in corners {
                        let face = |lift: &dyn Fn(&Point) -> f64| Triangle {
                            pos: t.map(|(p, _)| [p.pos[0], p.pos[1], p.pos[2] + lift(&p)]),
                            uv: t.map(|(p, j)| [p.u, v(j)]),
                            normal: t.map(|(p, _)| p.normal),
                            material: None,
                        };
                        let shown = face(&|_| lift);
                        if area(&shown) < 1e-6 {
                            continue;
                        }
                        drawn.push(shown);
                        if t.iter().all(|(p, _)| p.collide.is_some()) {
                            let mut c = face(&|p| p.collide.unwrap_or(0.));
                            c.material = Some(road_id);
                            out.collision.push(c);
                        }
                    }
                }
            }
            out.pieces.push((run.from + ((pa + pb) / 2. - a), drawn));
        }
    }
    out
}

fn area(t: &Triangle) -> f64 {
    let [a, b, c] = t.pos;
    let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.
}

/// The concrete's texture: `W` texels across (u, from the asphalt's joint), `H` along [`PERIOD`] metres; `base` its mean
/// colour. Street View looking down (Chevron 2.5-3.0 km, s*p-40): a continuous cast strip (no cross joints), pale grey
/// and mottled, a dark dirt line along the joint with the asphalt, soil and moss creeping over the outer part in
/// patches. u past [`SIDE`] is the outer skirt: shaded and soil-stained, darker downwards. A DXT1 `.dds`.
pub fn texture(base: [f32; 3]) -> Vec<u8> {
    const W: u32 = 64;
    const H: u32 = 512;
    let luma = f64::from(0.2126 * base[0] + 0.7152 * base[1] + 0.0722 * base[2]);
    // Soil and moss against the concrete's luma.
    let (soil, moss) = ([0.78, 0.68, 0.52], [0.56, 0.64, 0.34]);
    let mut rgba = vec![255u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let (u, v) = ((f64::from(x) + 0.5) / f64::from(W), (f64::from(y) + 0.5) / f64::from(H));
            // Mottling: stains a metre or so long (what is left of it at 20 m), blotches, a finer grain and dark
            // aggregate specks.
            let stain = noise(90, u * 2., v * 5., 2, 5);
            let blotch = noise(91, u * 3., v * 24., 3, 24) * 0.6 + noise(92, u * 8., v * 64., 8, 64) * 0.4;
            let grain = rnd(93, i64::from(x), i64::from(y));
            let k =
                (0.72 + 0.24 * stain + 0.24 * blotch + 0.12 * (grain - 0.5)) * if grain > 0.985 { 0.75 } else { 1. };
            let concrete = base.map(|c| f64::from(c) * k);
            let patch = noise(94, u * 2., v * 16., 2, 16);
            let green = noise(96, u * 6., v * 40., 6, 40);
            let dirt: [f64; 3] =
                std::array::from_fn(|i| luma * (0.75 + 0.5 * grain) * (soil[i] * (1. - green) + moss[i] * green));
            let c: [f64; 3] = if u < f64::from(TOP) {
                let top = u / f64::from(TOP);
                // The dirt line at the joint, a few centimetres, wider in places.
                let joint = 1. - ramp(0.03, 0.08 + 0.06 * patch, top);
                // Soil and moss over the outer third, in patches.
                let creep = ramp(0.6 + 0.25 * patch, 1.0, top) * ramp(0.3, 0.6, noise(95, u * 4., v * 20., 4, 20));
                std::array::from_fn(|i| (concrete[i] * (1. - 0.8 * creep) + dirt[i] * 0.8 * creep) * (1. - 0.5 * joint))
            } else {
                let down = ramp(f64::from(SIDE), 1., u);
                std::array::from_fn(|i| (concrete[i] * (1. - 0.5 * down) + dirt[i] * 0.5 * down) * (0.6 - 0.25 * down))
            };
            let o = ((y * W + x) * 4) as usize;
            (0..3).for_each(|i| rgba[o + i] = (c[i].clamp(0., 1.) * 255.).round() as u8);
        }
    }
    rbr_btb_writer::textures::encode_fine(false, W, H, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_json_is_read() {
        let runs = parse(
            r#"{"gutters":[{"from":1,"to":9,"side":"left","width":0.4},{"from":2,"to":3,"side":"right"},
                {"from":4,"to":5,"side":"right","kind":"kerb"},{"from":4,"to":5,"side":"left","kind":"kerb","height":0.3},
                {"from":6,"to":7,"side":"left","kind":"flush","height":0.12}]}"#,
        )
        .unwrap();
        assert_eq!(runs[0], Run { from: 1., to: 9., left: true, width: 0.4, kind: Kind::Flush });
        assert_eq!(runs[1].width, WIDTH);
        assert_eq!(runs[2].kind, Kind::Kerb { height: KERB });
        assert_eq!(runs[3].kind, Kind::Kerb { height: 0.15 });
        assert_eq!(runs[4].kind, Kind::Flush);
        assert!(parse(r#"{"gutters":[{"from":1,"to":9,"side":"up"}]}"#).is_err());
        assert!(parse(r#"{"gutters":[{"from":9,"to":1,"side":"left"}]}"#).is_err());
        assert!(parse(r#"{"gutters":[{"from":1,"to":9,"side":"left","kind":"wall"}]}"#).is_err());
    }

    fn flat(pos: [[f64; 3]; 3]) -> Triangle {
        Triangle { pos, uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None }
    }

    /// A straight 100 m road along x, 5 m wide, on the ground `z(y)` (two strips: the road's and the right verge's).
    fn road(verge: f64) -> (Grid<'static>, Line, Line) {
        let floor = Box::leak(Box::new([
            flat([[-10., -2.5, 0.], [200., -2.5, 0.], [-10., 10., 0.]]),
            flat([[200., -2.5, 0.], [200., 10., 0.], [-10., 10., 0.]]),
            flat([[-10., -10., verge], [200., -10., verge], [-10., -2.5, 0.]]),
            flat([[200., -10., verge], [200., -2.5, 0.], [-10., -2.5, 0.]]),
        ]));
        let line = Line::new((0..=40).map(|i| [f64::from(i) * 2.5, 0., 0.]).collect(), vec![5.; 41]);
        let shift = Line { width: vec![0.; 41], ..line.clone() };
        (Grid::new(floor.iter().collect(), 4.), line, shift)
    }

    #[test]
    fn a_flush_gutter_lies_inside_the_edge_on_the_road_with_the_road_id_and_no_step() {
        let (grid, line, shift) = road(0.);
        let run = Run { from: 20., to: 60., left: false, width: 0.5, kind: Kind::Flush };
        let out = build(&[run], &|r| r, &line, &shift, &grid, 7);
        assert_eq!(out.pieces.len(), 4);
        assert!(!out.collision.is_empty());
        for t in &out.collision {
            assert_eq!(t.material, Some(7));
            // Inside the paved edge (y = -2.5), at most 0.5 m wide; on the surface at the edges, 1 cm over in the middle.
            for (p, uv) in t.pos.iter().zip(&t.uv) {
                assert!(p[1] >= -2.5 - 1e-9 && p[1] <= -2. + 1e-9, "{p:?}");
                let lift = if uv[0] == TOP / 2. { MID_LIFT } else { 0. };
                assert!((p[2] - lift).abs() < 1e-9, "{p:?}");
            }
            assert!(t.normal()[2] < 1e-12);
        }
        // The full width in the run's middle: from 0.5 m in to the paved edge.
        let ys: Vec<f64> =
            out.collision.iter().flat_map(|t| t.pos).filter(|p| (p[0] - 40.).abs() < 1e-6).map(|p| p[1]).collect();
        assert!(ys.iter().any(|y| (y + 2.).abs() < 1e-9) && ys.iter().any(|y| (y + 2.5).abs() < 1e-9), "{ys:?}");
        // The top within 5 mm of the drawn asphalt; the skirt at the paved edge from there to under the ground, facing out.
        for t in out.pieces.iter().flat_map(|p| &p.1) {
            if t.uv.iter().all(|uv| uv[0] <= TOP) {
                assert!(t.pos.iter().all(|p| (p[2] - FLUSH_LIFT).abs() < 1e-9) && t.normal()[2] < 1e-12);
                assert!((0. ..=0.005).contains(&(FLUSH_LIFT - crate::build::RIBBON_LIFT)));
            } else {
                let skirt =
                    |p: &[f64; 3]| p[2] <= FLUSH_LIFT + 1e-9 && p[2] >= -SINK - 1e-9 && (p[1] + 2.5).abs() < 1e-9;
                assert!(t.pos.iter().all(skirt));
                assert!(t.normal()[2].abs() < 1e-9 && t.normal()[1] > 0., "{t:?}");
            }
        }
    }

    #[test]
    fn the_asphalt_ends_at_a_gutters_inner_edge_and_the_paved_edge_stays() {
        // The verge falls 1 m over 7.5 m: the strip keeps to the road over it.
        let (grid, line, shift) = road(-1.);
        let runs = [Run { from: 20., to: 60., left: false, width: 0.5, kind: Kind::Flush }];
        let inset = Inset::new(&runs, &|r| r, line.length());
        assert_eq!(inset.at(40.), [0.5, 0.]);
        assert_eq!(inset.at(10.), [0.; 2]);
        // Tapering as the strip does over its first TAPER metres.
        assert!(inset.at(21.)[0] > 0. && inset.at(21.)[0] < 0.5);
        let (ribbon, rows, _) = crate::build::ribbon_rows(&line, &shift, &grid, 4., None, &|s| inset.at(s));
        let right = |x: f64| rows.iter().find(|r| (r.s - x).abs() < 1e-9).expect("a row").outer[0].0[1];
        assert!((right(40.) + 2.).abs() < 1e-9, "{}", right(40.));
        assert!((right(10.) + 2.5).abs() < 1e-9 && (right(80.) + 2.5).abs() < 1e-9);
        assert!(ribbon.iter().flat_map(|t| t.pos).filter(|p| (30. ..50.).contains(&p[0])).all(|p| p[1] >= -2. - 1e-9));
        // The strip reaches the paved edge, on the road all the way.
        let out = build(&runs, &|r| r, &line, &shift, &grid, 7);
        let ys = out.collision.iter().flat_map(|t| t.pos).map(|p| p[1]);
        assert!((ys.fold(f64::MAX, f64::min) + 2.5).abs() < 1e-9);
        assert!(out.collision.iter().flat_map(|t| t.pos).all(|p| p[2] >= -1e-9 && p[2] <= MID_LIFT + 1e-9));
    }

    #[test]
    fn beside_a_flush_gutter_the_asphalt_reaches_only_its_joint_under_it_and_keeps_its_middle_texture() {
        let (grid, line, shift) = road(0.);
        let runs = [Run { from: 20., to: 60., left: false, width: 0.5, kind: Kind::Flush }];
        let inset = Inset::new(&runs, &|r| r, line.length());
        let at: Vec<f64> = (0..=40).map(|i| f64::from(i) * 2.5).collect();
        let spec = crate::pavement::Spec { edge: true, rough: None, drop: None };
        let plan = at.iter().map(|&s| [s, 0.]).collect();
        let pavement =
            crate::pavement::Pavement::new(&spec, &at, plan, &[5.; 41], &[0.; 41], None, Vec::new(), [vec![], vec![]]);
        let (ribbon, _, _) = crate::build::ribbon_rows(&line, &shift, &grid, 4., Some(&pavement), &|s| inset.at(s));
        let near = |x: f64| ribbon.iter().flat_map(|t| t.pos.into_iter().zip(t.uv)).filter(move |(p, _)| p[0] == x);
        // At the run's middle the asphalt's last column is JOINT under the strip (whose inner edge is at y = -2), its
        // u past the texture's frayed edge (0.15 of the width); away from the run, the chamfer outside the paved edge.
        let (y, u) = near(40.).map(|(p, uv)| (p[1], uv[0])).fold((0., 1.), |a, b| if b.0 < a.0 { b } else { a });
        assert!((y + 2. + JOINT).abs() < 1e-9 && u > 0.08, "{y} {u}");
        assert!(near(10.).all(|(p, uv)| p[1] > -2.5 - 0.25 && uv[0] >= 0.));
        assert!(near(10.).any(|(p, uv)| p[1] < -2.5 && uv[0] == 0.));
    }

    #[test]
    fn a_kerb_stands_its_height_over_the_asphalt_with_a_chamfered_face() {
        let (grid, line, shift) = road(0.);
        let run = Run { from: 20., to: 60., left: true, width: 0.15, kind: Kind::Kerb { height: 0.12 } };
        let out = build(&[run], &|r| r, &line, &shift, &grid, 7);
        let at = |y: f64| {
            let near = out
                .collision
                .iter()
                .flat_map(|t| t.pos)
                .filter(move |p| (p[0] - 40.).abs() < 1e-6 && (p[1] - y).abs() < 1e-6);
            near.map(|p| p[2]).fold(f64::MIN, f64::max)
        };
        // The road edge at y = 2.5: the kerb's back there, its top 15 cm wide inside it, the chamfer 5 cm further in.
        let foot = 2.5 - CHAMFER - 0.15;
        assert!(at(foot).abs() < 1e-9);
        assert!((at(foot + CHAMFER) - 0.12).abs() < 1e-9);
        assert!((at(2.5) - 0.12).abs() < 1e-9);
        assert!(out.collision.iter().all(|t| t.material == Some(7)));
        assert!(out
            .collision
            .iter()
            .flat_map(|t| t.pos)
            .all(|p| p[2] >= -1e-9 && p[2] <= 0.12 + 1e-9 && p[1] >= foot - 1e-9 && p[1] <= 2.5 + 1e-9));
        // Drawn LIFT over it, the face towards the road (its normal leans to -y), none upside down.
        let drawn: Vec<&Triangle> = out.pieces.iter().flat_map(|p| &p.1).collect();
        assert!(drawn.iter().flat_map(|t| t.pos).all(|p| p[2] <= 0.12 + LIFT + 1e-9));
        assert!(drawn.iter().any(|t| t.normal()[1] > 0.5 && t.normal()[2] < 0.));
        assert!(drawn.iter().all(|t| t.normal()[2] < 1e-9));
    }

    #[test]
    fn a_later_entry_owns_the_overlap_on_its_side() {
        let run = |from: f64, to: f64, left: bool, kind: Kind| Run { from, to, left, width: 0.3, kind };
        let kerb = Kind::Kerb { height: KERB };
        let runs = [run(0., 100., false, Kind::Flush), run(0., 100., true, Kind::Flush), run(40., 60., false, kerb)];
        assert_eq!(
            owned(&runs),
            vec![
                run(0., 40., false, Kind::Flush),
                run(60., 100., false, Kind::Flush),
                run(0., 100., true, Kind::Flush),
                run(40., 60., false, kerb)
            ]
        );
        // A later run over all of an earlier one leaves nothing of it; one past its end cuts only its tail.
        assert_eq!(
            owned(&[run(10., 20., true, Kind::Flush), run(0., 30., true, kerb)]),
            vec![run(0., 30., true, kerb)]
        );
        assert_eq!(
            owned(&[run(0., 20., true, Kind::Flush), run(15., 30., true, kerb)])[0],
            run(0., 15., true, Kind::Flush)
        );
    }
}
