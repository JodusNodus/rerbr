//! Side roads at junctions (`--osm-roads guide`): short stubs of the roads OSM maps where they meet the stage road, drawn
//! as road ribbons on the stage's ground and given the road surface in the collision, so a car running wide into a mouth
//! drives on tarmac, not on a photograph of it.
use crate::build::{ribbon, RIBBON_LIFT};
use crate::osmroads::SideRoad;
use rbr_btb_writer::geometry::{Grid, Triangle};
use rbr_btb_writer::road::Line;

/// The collision strip lies this far over the surface in its middle columns and on it at the edges, so a wheel meets no
/// step: the drawn ribbon's 2 cm would be one.
const LIFT: f64 = 0.01;
/// The stub starts this far inside the stage road's paved edge (`osmroads::side_roads`); its collision starts at the edge.
const OVERLAP: f64 = 0.6;
/// The first metre of a stub lies half the ribbon's lift lower, between the ground and the stage road's own ribbon, so
/// it never z-fights with the road and still covers the ground where the road's drawn edge falls short of it (sunk the
/// whole lift it lay in the ground: a grass band between the two roads, green wedges on the junction).
const SINK: f64 = 1.;
/// A branch lies this far under the road it leaves where the two overlap, metres.
/// Most a flank runs back from the start to the stage road's edge, metres.
const BACK: f64 = 8.;
const BRANCH_DROP: f64 = 0.008;

/// Each side grows by [`FLARE`] metres at the mouth, back to nothing over [`FLARE_LENGTH`]; the last [`TAPER_LENGTH`] metres narrow
/// by the share [`TAPER`] (the stub ends where OSM's data and the stage's ground do, not where the road does).
const FLARE: f64 = 1.5;
const FLARE_LENGTH: f64 = 8.;
const TAPER_LENGTH: f64 = 10.;
const TAPER: f64 = 0.5;

/// A side road's drawn ribbon and its collision strip (road surface `road_id`).
#[derive(Default)]
pub struct Drawn {
    pub drawn: Vec<Triangle>,
    /// The drawn triangles by road: its start (E, N) and the triangles, for the road look's materials.
    pub by_road: Vec<([f64; 2], Vec<Triangle>)>,
    pub collision: Vec<Triangle>,
}

/// The ribbons of `roads` on the surface `grid` (the stage's ground out to the drawn edge, and the road), `period` metres a
/// texture repeat. A road ends where the surface does; only its first `solid` points collide. `line` is the stage line, for the surface's height at each start.
pub fn build(roads: &[SideRoad], line: &Line, grid: &Grid, period: f64, road_id: u32) -> Drawn {
    let mut out = Drawn::default();
    let mut built: Vec<[f64; 3]> = Vec::new();
    for r in roads {
        let start = r.points[0];
        // The height to start from: the stage line's beside a mouth; a branch takes the nearest point of the roads built.
        let hint = if r.branch {
            let near = |p: &[f64; 3]| (p[0] - start[0]).hypot(p[1] - start[1]);
            built.iter().min_by(|a, b| near(a).total_cmp(&near(b))).map_or(0., |p| p[2])
        } else {
            let (_, i) = crate::build::nearest(line, start[0], start[1]);
            line.points[i][2]
        };
        let mut z = hint;
        let heading = {
            let (a, b) = (r.points[0], r.points[r.points.len().min(4) - 1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
        };
        let half = r.width / 2. + FLARE + r.shift.abs();
        // Rows behind the start, enough for each flank to reach the stage road's edge.
        let back: Vec<[f64; 2]> = if r.branch {
            Vec::new()
        } else {
            let run = [-half, 0., half].map(|o| flank_reach(start, heading, o, line)).into_iter().fold(0., f64::max);
            (1..=run.ceil() as usize + 1)
                .rev()
                .map(|k| [start[0] - heading[0] * k as f64, start[1] - heading[1] * k as f64])
                .collect()
        };
        let mut points = Vec::with_capacity(r.points.len() + back.len());
        // A road that runs out of ground ends at the drawn world's edge, not in the middle of a field: no narrowing.
        let mut ended = false;
        for p in back.iter().chain(&r.points) {
            match grid.ground(p[0], p[1], z).filter(|(h, _)| (h - z).abs() < 1.5) {
                Some((h, _)) => {
                    z = h;
                    points.push([p[0], p[1], h]);
                }
                None => {
                    ended = true;
                    break;
                }
            }
        }
        if points.len() < 6 + back.len() {
            continue;
        }
        built.extend(points.iter().step_by(4));
        // Wider at the mouth, where the real road flares into the stage road, and narrowing to the stub's end.
        let n = points.len();
        let width = (0..n)
            .map(|i| {
                let from_start = i.saturating_sub(back.len()) as f64;
                let to_end = (n - 1 - i) as f64;
                let flare = FLARE * (1. - from_start / FLARE_LENGTH).max(0.);
                let t = if r.open || ended { 0. } else { (1. - to_end / TAPER_LENGTH).max(0.) };
                (r.width + 2. * flare) * (1. - TAPER * t * t * (3. - 2. * t))
            })
            .collect();
        let centre = Line::new(points, width);
        let shift = Line { width: vec![r.shift; centre.points.len()], ..centre.clone() };
        let mut triangles = ribbon(&centre, &shift, grid, period);
        if !back.is_empty() {
            clip_start(&mut triangles, start, heading, line, grid);
        }
        settle(&mut triangles, grid);
        let d = {
            let (a, b) = (centre.points[0], centre.points[1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
        };
        let behind = |p: &[f64; 3]| (p[0] - start[0]) * d[0] + (p[1] - start[1]) * d[1] < SINK;
        for t in &mut triangles {
            for p in &mut t.pos {
                if behind(p) {
                    p[2] -= RIBBON_LIFT / 2.;
                    continue;
                }
                if r.branch {
                    p[2] -= BRANCH_DROP;
                }
            }
        }
        for t in &triangles {
            // Only the first stretch collides; the rest is drawn.
            let mid = [0, 1].map(|k| t.pos.iter().map(|p| p[k]).sum::<f64>() / 3.);
            let nearest = (0..centre.points.len())
                .min_by(|&a, &b| {
                    let d = |i: usize| (centre.points[i][0] - mid[0]).hypot(centre.points[i][1] - mid[1]);
                    d(a).total_cmp(&d(b))
                })
                .unwrap_or(0);
            if nearest >= r.solid + back.len() {
                continue;
            }
            // The collision starts at the stage road's edge: the first stretch lies under the road's own surface.
            let along = t.pos.iter().map(|p| (p[0] - start[0]) * d[0] + (p[1] - start[1]) * d[1]).sum::<f64>() / 3.;
            if along < OVERLAP {
                continue;
            }
            let mut c = *t;
            for (p, uv) in c.pos.iter_mut().zip(&t.uv) {
                let edge = uv[0] <= 1e-4 || uv[0] >= 1. - 1e-4;
                // Back to the surface under the vertex, then up by LIFT unless on an edge or in the sunk start.
                let surface = grid.ground(p[0], p[1], p[2]).map_or(p[2] - RIBBON_LIFT, |(h, _)| h);
                p[2] = surface + if edge || behind(p) { 0. } else { LIFT };
            }
            c.material = Some(road_id);
            out.collision.push(c);
        }
        out.drawn.extend(triangles.iter().copied());
        out.by_road.push((start, triangles));
    }
    out
}

/// The run of an oblique mouth's flank at offset `o` (left of the way) back from its start along `d` until it meets the
/// stage road's paved strip (inside it by [`OVERLAP`]), at most [`BACK`] metres: the side road's own edge goes on to the
/// stage road's edge instead of ending in a square cut with a corner on the verge.
fn flank_reach(start: [f64; 2], d: [f64; 2], o: f64, line: &Line) -> f64 {
    let at = |k: f64| [start[0] - d[1] * o - d[0] * k, start[1] + d[0] * o - d[1] * k];
    let inside = |q: [f64; 2]| {
        let (s, dist) = rbr_btb_writer::road::project(line, [q[0], q[1], 0.]);
        dist <= line.width_along(s) / 2. - OVERLAP
    };
    (0..=(BACK / 0.25) as usize).map(|k| k as f64 * 0.25).find(|&k| inside(at(k))).unwrap_or(BACK)
}

/// Vertices behind the start run no further back than their flank's meeting with the stage road's edge.
fn clip_start(triangles: &mut [Triangle], start: [f64; 2], d: [f64; 2], line: &Line, grid: &Grid) {
    for p in triangles.iter_mut().flat_map(|t| t.pos.iter_mut()) {
        let (x, y) = (p[0] - start[0], p[1] - start[1]);
        let (a, o) = (x * d[0] + y * d[1], -x * d[1] + y * d[0]);
        // Only a vertex behind the start can lie past its flank's reach (each probe of it projects on the whole line).
        if a >= 0. {
            continue;
        }
        let reach = flank_reach(start, d, o, line);
        if -a > reach {
            let q = [start[0] - d[1] * o - d[0] * reach, start[1] + d[0] * o - d[1] * reach];
            let z = grid.ground(q[0], q[1], p[2]).map_or(p[2], |(h, _)| h + RIBBON_LIFT);
            *p = [q[0], q[1], z];
        }
    }
}

/// Where the ground between a ribbon's vertices rises over the ribbon (a crease the five columns and the metre rows miss; at
/// a mouth, 3-10 cm) it shows through as patches of ground: each vertex goes up by the most the ground stands over a
/// triangle it belongs to, found on a lattice of points in each, the corners staying shared.
fn settle(triangles: &mut [Triangle], grid: &Grid) {
    const LATTICE: usize = 4;
    let key = |p: &[f64; 3]| [p[0], p[1]].map(|v| (v * 1000.).round() as i64);
    for _ in 0..2 {
        let mut up: std::collections::HashMap<[i64; 2], f64> = std::collections::HashMap::new();
        for t in triangles.iter() {
            let mut over = 0f64;
            for i in 0..=LATTICE {
                for j in 0..=LATTICE - i {
                    let w = [i, j, LATTICE - i - j].map(|v| v as f64 / LATTICE as f64);
                    let p: [f64; 3] = std::array::from_fn(|k| (0..3).map(|c| t.pos[c][k] * w[c]).sum());
                    let above = grid
                        .hits(p[0], p[1])
                        .into_iter()
                        .filter(|(h, g)| g.normal()[2].abs() > 0.3 && (h - p[2]).abs() < 0.3)
                        .map(|(h, _)| h - p[2])
                        .fold(0., f64::max);
                    over = over.max(above);
                }
            }
            if over > 0. {
                for p in &t.pos {
                    let e = up.entry(key(p)).or_insert(0.);
                    *e = e.max(over + 0.005);
                }
            }
        }
        for p in triangles.iter_mut().flat_map(|t| t.pos.iter_mut()) {
            if let Some(d) = up.get(&key(p)) {
                p[2] += d;
            }
        }
    }
}
