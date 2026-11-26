//! Buildings beside the road: OSM footprints (`osm`) given heights and roofs by the LiDAR's class 1 returns, drawn as
//! walls and a flat or gabled roof in a palette texture, the ones near the road also colliding.
//!
//! Height: the class 1 returns inside a footprint (roof points, at least 1.5 m over the ground) in the stage frame's
//! absolute heights, corrected by the median of (class 2 ground near the footprint minus the stage's ground) when that
//! is under a metre. Roof: for each of the footprint's two axes the returns are fitted by `z = top - k |d - c|` (d the
//! distance across that axis from the footprint's centre, c the ridge's offset, searched over a quarter of the
//! width); gabled when that axis fits at under 0.6 of the residual of a flat roof (the median), with a slope of 0.12-1.6
//! and a ridge 0.8 m over the eaves; else flat. Too few returns: OSM's height or levels, else a default.
//! Walls go from 0.5 m under the ground at each point of their foot to the roof's height over it.
use crate::deck::quad;
use crate::lidar;
use crate::osm::{area, Footprint};
use crate::trees::{distance_to, Corridor};
use rbr_btb_writer::geometry::Triangle;
use rbr_btb_writer::road::Line;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

type P = [f64; 3];
type V = [f64; 2];

/// The wall's foot goes this far under the ground, metres.
const PLINTH: f64 = 0.5;
/// Buildings with a point this near the line (plus half its width) collide.
pub const COLLIDE_WITHIN: f64 = 30.;
/// Clearance kept between a footprint and the road's edge, metres: a footprint closer is a mismatch of OSM and the
/// road and is dropped.
const CLEARANCE: f64 = 1.0;
/// Wall segments are at most this long so the foot follows a slope, metres.
const SEGMENT: f64 = 3.;
const CELL: f64 = 8.;

/// The class 1 and class 2 returns kept: roof points along the corridor, ground points near the footprints.
#[derive(Default)]
pub struct Cloud {
    roof: HashMap<(i32, i32), Vec<P>>,
    ground: HashMap<(i32, i32), Vec<P>>,
}

fn cell(e: f64, n: f64) -> (i32, i32) {
    ((e / CELL).floor() as i32, (n / CELL).floor() as i32)
}

impl Cloud {
    fn points(map: &HashMap<(i32, i32), Vec<P>>, lo: V, hi: V) -> impl Iterator<Item = &P> {
        let (a, b) = (cell(lo[0], lo[1]), cell(hi[0], hi[1]));
        (a.0..=b.0)
            .flat_map(move |i| (a.1..=b.1).map(move |j| (i, j)))
            .filter_map(move |c| map.get(&c))
            .flatten()
            .filter(move |p| p[0] >= lo[0] && p[0] <= hi[0] && p[1] >= lo[1] && p[1] <= hi[1])
    }
    pub fn roof_points(&self) -> usize {
        self.roof.values().map(Vec::len).sum()
    }
}

fn bbox(ring: &[V]) -> (V, V) {
    let mut lo = [f64::MAX; 2];
    let mut hi = [f64::MIN; 2];
    for p in ring {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// Reads class 1 returns within `reach` of `line` and class 2 returns within 6 m of the footprints' boxes.
pub fn read_cloud(
    tiles: &[PathBuf],
    line: &[V],
    reach: f64,
    footprints: &[Footprint],
    log: &dyn Fn(&str),
) -> Result<Cloud, String> {
    let corridor = Corridor::new(line, reach, 10.);
    let mut wanted = HashSet::new();
    for f in footprints {
        let (lo, hi) = bbox(&f.ring);
        let (a, b) = (cell(lo[0] - 6., lo[1] - 6.), cell(hi[0] + 6., hi[1] + 6.));
        for i in a.0..=b.0 {
            for j in a.1..=b.1 {
                wanted.insert((i, j));
            }
        }
    }
    let mut cloud = Cloud::default();
    for tile in tiles {
        let t = lidar::bounds(tile)?;
        if !line
            .iter()
            .any(|p| p[0] > t[0] - reach && p[0] < t[2] + reach && p[1] > t[1] - reach && p[1] < t[3] + reach)
        {
            continue;
        }
        log(&format!("buildings: reading {}", tile.display()));
        let keep = |p: &lidar::Point| match p.class {
            lidar::OFF_GROUND => corridor.contains(p.e, p.n),
            lidar::GROUND => wanted.contains(&cell(p.e, p.n)),
            _ => false,
        };
        for p in lidar::read(tile, [t[0] - 1., t[1] - 1., t[2] + 1., t[3] + 1.], keep)? {
            let map = if p.class == lidar::OFF_GROUND { &mut cloud.roof } else { &mut cloud.ground };
            map.entry(cell(p.e, p.n)).or_default().push([p.e, p.n, f64::from(p.z)]);
        }
    }
    Ok(cloud)
}

pub(crate) fn inside(ring: &[V], p: V) -> bool {
    let mut c = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

fn hull(points: &[V]) -> Vec<V> {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cross = |o: V, a: V, b: V| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut h: Vec<V> = Vec::new();
    for pass in 0..2 {
        let start = h.len();
        for &q in p.iter() {
            while h.len() >= start + 2 && cross(h[h.len() - 2], h[h.len() - 1], q) <= 0. {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        if pass == 0 {
            p.reverse();
        }
    }
    h
}

/// The least-area oriented rectangle round `points`: centre, unit long axis and half extents (long, short).
fn min_rect(points: &[V]) -> Option<(V, V, [f64; 2])> {
    let h = hull(points);
    let mut best: Option<(f64, V, V, [f64; 2])> = None;
    for i in 0..h.len() {
        let (a, b) = (h[i], h[(i + 1) % h.len()]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 1e-9 {
            continue;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let v = [-u[1], u[0]];
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &h {
            for (k, ax) in [u, v].iter().enumerate() {
                let d = p[0] * ax[0] + p[1] * ax[1];
                lo[k] = lo[k].min(d);
                hi[k] = hi[k].max(d);
            }
        }
        let area = (hi[0] - lo[0]) * (hi[1] - lo[1]);
        if best.as_ref().is_none_or(|b| area < b.0) {
            let mid = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
            let centre = [u[0] * mid[0] + v[0] * mid[1], u[1] * mid[0] + v[1] * mid[1]];
            let half = [(hi[0] - lo[0]) / 2., (hi[1] - lo[1]) / 2.];
            best = Some((
                area,
                centre,
                if half[0] >= half[1] { u } else { v },
                [half[0].max(half[1]), half[0].min(half[1])],
            ));
        }
    }
    best.map(|(_, c, u, e)| (c, u, e))
}

/// Buildings the point cloud shows that OSM lacks: connected 1 m cells of class 1 returns (3 or more each, 2.2-25 m over
/// the ground) beyond 3 m of every footprint, 16+ cells, filling 0.55 of their rectangle, which becomes the footprint.
pub fn lidar_only(cloud: &Cloud, footprints: &[Footprint], ground: &dyn Fn(f64, f64) -> Option<f64>) -> Vec<Footprint> {
    let mut covered: HashSet<(i64, i64)> = HashSet::new();
    for f in footprints {
        let (lo, hi) = bbox(&f.ring);
        for i in (lo[0] - 3.).floor() as i64..=(hi[0] + 3.).ceil() as i64 {
            for j in (lo[1] - 3.).floor() as i64..=(hi[1] + 3.).ceil() as i64 {
                let c = [i as f64 + 0.5, j as f64 + 0.5];
                if inside(&f.ring, c) || distance_to(&[f.ring.clone(), vec![f.ring[0]]].concat(), c[0], c[1]) < 3. {
                    covered.insert((i, j));
                }
            }
        }
    }
    let mut count: HashMap<(i64, i64), (u32, f64)> = HashMap::new();
    for p in cloud.roof.values().flatten() {
        let k = (p[0].floor() as i64, p[1].floor() as i64);
        if !covered.contains(&k) {
            let e = count.entry(k).or_default();
            e.0 += 1;
            e.1 += p[2];
        }
    }
    let solid: HashSet<(i64, i64)> = count
        .iter()
        .filter(|(k, (n, sum))| {
            *n >= 3
                && ground(k.0 as f64 + 0.5, k.1 as f64 + 0.5)
                    .is_some_and(|g| (2.2..=25.).contains(&(sum / f64::from(*n) - g)))
        })
        .map(|(k, _)| *k)
        .collect();
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    let mut order: Vec<_> = solid.iter().copied().collect();
    order.sort();
    for start in order {
        if !seen.insert(start) {
            continue;
        }
        let (mut stack, mut cells) = (vec![start], Vec::new());
        while let Some(c) = stack.pop() {
            cells.push(c);
            for (di, dj) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
                let n = (c.0 + di, c.1 + dj);
                if solid.contains(&n) && seen.insert(n) {
                    stack.push(n);
                }
            }
        }
        if cells.len() < 16 {
            continue;
        }
        let corners: Vec<V> = cells
            .iter()
            .flat_map(|c| [[0., 0.], [1., 0.], [0., 1.], [1., 1.]].map(|d| [c.0 as f64 + d[0], c.1 as f64 + d[1]]))
            .collect();
        let Some((c, u, h)) = min_rect(&corners) else { continue };
        if h[1] < 1.5 || cells.len() as f64 / (4. * h[0] * h[1]) < 0.55 {
            continue;
        }
        let v = [-u[1], u[0]];
        let ring: Vec<V> = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .iter()
            .map(|&(a, b)| [c[0] + u[0] * a * h[0] + v[0] * b * h[1], c[1] + u[1] * a * h[0] + v[1] * b * h[1]])
            .collect();
        out.push(Footprint {
            id: -(out.len() as i64) - 1,
            ring,
            levels: None,
            height: None,
            roof_shape: None,
            from_lidar: true,
        });
    }
    out
}

/// A roof: `z(p) = top - k |d(p)|`, `d = (p - centre) . n - c`; flat when `k` is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub centre: V,
    pub n: V,
    pub c: f64,
    pub k: f64,
    pub top: f64,
}

impl Shape {
    fn d(&self, p: V) -> f64 {
        (p[0] - self.centre[0]) * self.n[0] + (p[1] - self.centre[1]) * self.n[1] - self.c
    }
    fn z(&self, p: V) -> f64 {
        self.top - self.k * self.d(p).abs()
    }
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Fits the roof to `points` (e, n, z) inside `ring`, whose least rectangle is `(centre, u, half)`.
fn fit(ring: &[V], points: &[P], centre: V, u: V) -> Shape {
    let flat_top = median(&mut points.iter().map(|p| p[2]).collect::<Vec<_>>());
    let flat_ss: f64 = points.iter().map(|p| (p[2] - flat_top).powi(2)).sum();
    let mut best = Shape { centre, n: [-u[1], u[0]], c: 0., k: 0., top: flat_top };
    let mut best_ss = flat_ss * 0.6;
    for n in [[-u[1], u[0]], u] {
        let w = ring.iter().map(|p| ((p[0] - centre[0]) * n[0] + (p[1] - centre[1]) * n[1]).abs()).fold(0., f64::max);
        for step in -5..=5 {
            let c = f64::from(step) * w * 0.05;
            let x: Vec<f64> =
                points.iter().map(|p| (((p[0] - centre[0]) * n[0] + (p[1] - centre[1]) * n[1]) - c).abs()).collect();
            let m = points.len() as f64;
            let (mx, mz) = (x.iter().sum::<f64>() / m, points.iter().map(|p| p[2]).sum::<f64>() / m);
            let var: f64 = x.iter().map(|v| (v - mx).powi(2)).sum();
            if var < 1e-6 {
                continue;
            }
            let slope = x.iter().zip(points).map(|(v, p)| (v - mx) * (p[2] - mz)).sum::<f64>() / var;
            let (k, top) = (-slope, mz - slope * mx);
            let ss: f64 = x.iter().zip(points).map(|(v, p)| (p[2] - (top - k * v)).powi(2)).sum();
            let reach = w + c.abs();
            if (0.12..=1.6).contains(&k) && k * reach >= 0.8 && ss < best_ss {
                best_ss = ss;
                best = Shape { centre, n, c, k, top };
            }
        }
    }
    best
}

/// The ear-clipped triangles of a counter-clockwise ring.
fn triangulate(ring: &[V]) -> Vec<[usize; 3]> {
    let cross = |o: V, a: V, b: V| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut out = Vec::new();
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (ring[left[(i + n - 1) % n]], ring[left[i]], ring[left[(i + 1) % n]]);
            cross(a, b, c) > 1e-9
                && left.iter().all(|&j| {
                    let p = ring[j];
                    p == a || p == b || p == c || {
                        let (d1, d2, d3) = (cross(a, b, p), cross(b, c, p), cross(c, a, p));
                        !(d1 >= 0. && d2 >= 0. && d3 >= 0.)
                    }
                })
        });
        match ear {
            Some(i) => {
                out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
                left.remove(i);
            }
            None => {
                // Degenerate: fan the rest.
                out.extend((1..n - 1).map(|i| [left[0], left[i], left[i + 1]]));
                return out;
            }
        }
    }
    if left.len() == 3 {
        out.push([left[0], left[1], left[2]]);
    }
    out
}

/// The polygon `poly` cut to the side of the plane `d = 0` where `sign * d >= 0`.
fn clip(poly: &[V], d: &dyn Fn(V) -> f64, sign: f64) -> Vec<V> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (da, db) = (d(a) * sign, d(b) * sign);
        if da >= 0. {
            out.push(a);
        }
        if (da > 0. && db < 0.) || (da < 0. && db > 0.) {
            let t = da / (da - db);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(u: P, v: P) -> P {
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

/// A triangle seen from above (counter-clockwise from above), in the mesh's winding, with its own face normal.
fn roof_face(pos: [P; 3], uv: [f32; 2]) -> Option<Triangle> {
    let mut n = cross3(sub(pos[1], pos[0]), sub(pos[2], pos[0]));
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if l < 1e-6 {
        return None;
    }
    n = n.map(|v| v / l);
    // The mesh's winding: the cross product opposes the outward (upward) normal.
    let (pos, n) = if n[2] > 0. { ([pos[0], pos[2], pos[1]], n) } else { (pos, n.map(|v| -v)) };
    Some(Triangle { pos, uv: [uv; 3], normal: [n.map(|v| v as f32); 3], material: None })
}

/// What a building became.
pub struct Mesh {
    pub walls: Vec<Triangle>,
    pub roof: Vec<Triangle>,
    pub centre: V,
}

/// The walls and roof of `ring` under `shape`; `None` when the ground is missing under it.
fn mesh(
    ring: &[V],
    shape: &Shape,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    uv_wall: [f32; 2],
    uv_roof: [f32; 2],
) -> Option<Mesh> {
    let mut walls = Vec::new();
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let out = [b[1] - a[1], a[0] - b[0], 0.];
        let mut ts: Vec<f64> = (0..=((len / SEGMENT).ceil().max(1.) as usize))
            .map(|s| s as f64 / (len / SEGMENT).ceil().max(1.))
            .collect();
        let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        if shape.k > 0. {
            let (da, db) = (shape.d(a), shape.d(b));
            if da * db < 0. {
                ts.push(da / (da - db));
                ts.sort_by(f64::total_cmp);
                ts.dedup_by(|x, y| (*x - *y).abs() * len < 0.05);
            }
        }
        let rows: Option<Vec<(P, P)>> = ts
            .iter()
            .map(|&t| {
                let p = at(t);
                ground(p[0], p[1]).map(|g| ([p[0], p[1], g - PLINTH], [p[0], p[1], shape.z(p)]))
            })
            .collect();
        for w in rows?.windows(2) {
            walls.extend(quad([w[0].0, w[0].1, w[1].1, w[1].0], [uv_wall; 4], out, None));
        }
    }
    let mut roof = Vec::new();
    for t in triangulate(ring) {
        let tri = t.map(|i| ring[i]);
        let pieces: Vec<Vec<V>> = if shape.k > 0. {
            let d = |p: V| shape.d(p);
            vec![clip(&tri, &d, 1.), clip(&tri, &d, -1.)]
        } else {
            vec![tri.to_vec()]
        };
        for poly in pieces.into_iter().filter(|p| p.len() >= 3) {
            for i in 1..poly.len() - 1 {
                let pos = [poly[0], poly[i], poly[i + 1]].map(|p| [p[0], p[1], shape.z(p)]);
                roof.extend(roof_face(pos, uv_roof));
            }
        }
    }
    let (lo, hi) = bbox(ring);
    Some(Mesh { walls, roof, centre: [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.] })
}

/// Roof colours: 6 tints (rows) of 16 lightnesses (columns) from 30 to 195, then the 24 wall colours, in 16 px swatches
/// of a 16 x 16 grid.
pub const SWATCH: u32 = 16;
const TINTS: [[f32; 3]; 6] =
    [[1., 1., 1.], [0.94, 0.98, 1.08], [1.4, 0.88, 0.72], [1.2, 0.96, 0.78], [0.88, 1.08, 0.92], [1.08, 1.0, 0.9]];
const WALL_BASE: usize = 6 * 16;

fn lightness(column: usize) -> f32 {
    30. + column as f32 * 11.
}

/// Wall colours: mostly the Ardennes' grey-brown schist and sandstone, a few rendered or brick; one light render.
const WALLS: [[u8; 3]; 24] = [
    [128, 122, 112],
    [112, 106, 98],
    [140, 134, 124],
    [98, 94, 88],
    [130, 110, 90],
    [118, 98, 80],
    [145, 122, 98],
    [104, 98, 90],
    [92, 88, 82],
    [190, 180, 160],
    [116, 108, 96],
    [108, 104, 100],
    [150, 140, 128],
    [128, 118, 104],
    [122, 106, 86],
    [140, 82, 66],
    [120, 112, 100],
    [135, 128, 116],
    [150, 150, 146],
    [170, 168, 162],
    [150, 152, 134],
    [120, 104, 88],
    [134, 116, 96],
    [140, 146, 140],
];

/// The palette image: width, height, RGBA.
pub fn palette() -> (u32, u32, Vec<u8>) {
    let side = 16 * SWATCH;
    let mut rgba = vec![255u8; (side * side * 4) as usize];
    for i in 0..256usize {
        let c = if i < WALL_BASE {
            TINTS[i / 16].map(|t| (lightness(i % 16) * t).clamp(0., 255.) as u8)
        } else if i < WALL_BASE + WALLS.len() {
            WALLS[i - WALL_BASE]
        } else {
            [128; 3]
        };
        let (x0, y0) = ((i % 16) as u32 * SWATCH, (i / 16) as u32 * SWATCH);
        for y in y0..y0 + SWATCH {
            for x in x0..x0 + SWATCH {
                let o = ((y * side + x) * 4) as usize;
                rgba[o..o + 3].copy_from_slice(&c);
            }
        }
    }
    (side, side, rgba)
}

fn swatch(i: usize) -> [f32; 2] {
    [((i % 16) as f32 + 0.5) / 16., ((i / 16) as f32 + 0.5) / 16.]
}

/// A roof colour from the imagery's mean: its lightness times `gain` (the photo is sunlit) and the nearest tint of the
/// colour with half its chroma (slate and tile are duller than the sky their sheen picks up); slate if none.
fn tone(colour: Option<[u8; 3]>, gain: f32) -> usize {
    let c = colour.unwrap_or([70, 72, 78]).map(f32::from);
    let luma = (0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]).max(1.);
    let ratio = c.map(|v| 1. + (v / luma - 1.) * 0.5);
    let tint = (0..TINTS.len())
        .min_by(|&a, &b| {
            let d = |t: usize| (0..3).map(|k| (TINTS[t][k] - ratio[k]).powi(2)).sum::<f32>();
            d(a).total_cmp(&d(b))
        })
        .unwrap_or(0);
    let column = (((luma * gain - 30.) / 11.).round().clamp(0., 15.)) as usize;
    tint * 16 + column
}

fn roof_swatch(colour: Option<[u8; 3]>) -> usize {
    tone(colour, 0.75)
}

/// The buildings made: drawn and colliding triangles in the stage frame (collision material left `None`).
#[derive(Default)]
pub struct Set {
    pub drawn: Vec<Triangle>,
    pub collision: Vec<Triangle>,
    pub footprints: Vec<Vec<V>>,
    pub osm: usize,
    pub lidar_only: usize,
    pub dropped_near_road: usize,
    pub no_ground: usize,
    pub gabled: usize,
    pub flat: usize,
    pub defaulted: usize,
    pub colliding: usize,
    /// Median of (class 2 ground minus the stage's ground) over the buildings with ground points, metres.
    pub ground_offset: f64,
}

pub struct Context<'a> {
    pub line: &'a Line,
    pub ground: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync),
    /// Mean imagery colour inside a ring, `None` where there is none.
    pub colour: &'a dyn Fn(&[V]) -> Option<[u8; 3]>,
}

/// Wall and roof heights from the cloud for one footprint.
fn shape_of(f: &Footprint, cloud: &Cloud, ctx: &Context, offset: f64) -> (Shape, bool) {
    let (lo, hi) = bbox(&f.ring);
    let area = area(&f.ring);
    let (centre, u, _) =
        min_rect(&f.ring).unwrap_or(([(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.], [1., 0.], [1., 1.]));
    let grounds: Vec<f64> = f.ring.iter().filter_map(|p| (ctx.ground)(p[0], p[1])).collect();
    let g_max = grounds.iter().copied().fold(f64::MIN, f64::max);
    let g_mean = grounds.iter().sum::<f64>() / grounds.len().max(1) as f64;
    let roof: Vec<P> = Cloud::points(&cloud.roof, lo, hi)
        .filter(|p| inside(&f.ring, [p[0], p[1]]) && p[2] - offset > g_mean + 1.5)
        .map(|p| [p[0], p[1], p[2] - offset])
        .collect();
    if roof.len() >= 6 && roof.len() as f64 >= 0.15 * area {
        let mut shape = fit(&f.ring, &roof, centre, u);
        // Eaves at least 2.4 m over the highest ground at the walls.
        let eave = shape.top - shape.k * f.ring.iter().map(|p| shape.d(*p).abs()).fold(0., f64::max);
        if eave < g_max + 2.4 {
            shape.top += g_max + 2.4 - eave;
        }
        return (shape, false);
    }
    // Too few returns: tags, else a house-sized default.
    let wall =
        f.height.map(|h| (h - 2.5).max(2.4)).or(f.levels.map(|l| l * 2.8)).unwrap_or(if area < 60. { 3. } else { 5.2 });
    let (_, _, half) = min_rect(&f.ring).unwrap_or((centre, u, [1., 1.]));
    let gabled = f.roof_shape.as_deref().map_or(area >= 30. && half[0] >= 1.2 * half[1], |s| s == "gabled");
    let n = [-u[1], u[0]];
    let k = if gabled { 0.6 } else { 0. };
    (Shape { centre, n, c: 0., k, top: g_max + wall + k * half[1] }, true)
}

/// The set from the footprints: heights and roofs from `cloud`, clearance from the road, colour from the imagery.
pub fn make(footprints: &[Footprint], cloud: &Cloud, ctx: &Context) -> Set {
    let line2d: Vec<V> = ctx.line.points.iter().map(|p| [p[0], p[1]]).collect();
    let mut set = Set::default();
    let mut offsets = Vec::new();
    for f in footprints {
        // The road's edge: any ring point (every 2 m) nearer than the width's half plus the clearance drops it.
        let n = f.ring.len();
        let near = |p: V| {
            let (mut best, mut half) = (f64::MAX, 2.25);
            for (i, q) in ctx.line.points.iter().enumerate() {
                let d = (q[0] - p[0]).hypot(q[1] - p[1]);
                if d < best {
                    (best, half) = (d, ctx.line.width[i] / 2.);
                }
            }
            (best, half)
        };
        let samples: Vec<V> = (0..n)
            .flat_map(|i| {
                let (a, b) = (f.ring[i], f.ring[(i + 1) % n]);
                let k = (((b[0] - a[0]).hypot(b[1] - a[1])) / 2.).ceil().max(1.) as usize;
                (0..k).map(move |s| {
                    [a[0] + (b[0] - a[0]) * s as f64 / k as f64, a[1] + (b[1] - a[1]) * s as f64 / k as f64]
                })
            })
            .collect();
        let (lo, hi) = bbox(&f.ring);
        let c = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
        if distance_to(&line2d, c[0], c[1]) > 400. {
            continue;
        }
        let nearest =
            samples.iter().map(|&p| near(p)).fold((f64::MAX, 0.), |a, b| if b.0 - b.1 < a.0 - a.1 { b } else { a });
        if nearest.0 - nearest.1 < CLEARANCE {
            set.dropped_near_road += 1;
            continue;
        }
        // Ground offset: class 2 near the footprint against the stage's ground.
        let mut diffs: Vec<f64> = Cloud::points(&cloud.ground, [lo[0] - 5., lo[1] - 5.], [hi[0] + 5., hi[1] + 5.])
            .filter(|p| !inside(&f.ring, [p[0], p[1]]))
            .filter_map(|p| (ctx.ground)(p[0], p[1]).map(|g| p[2] - g))
            .collect();
        let offset = if diffs.len() >= 5 { median(&mut diffs) } else { 0. };
        offsets.push(offset);
        let offset = if offset.abs() < 1. { offset } else { 0. };
        let (shape, defaulted) = shape_of(f, cloud, ctx, offset);
        let wall = (f.id.unsigned_abs().wrapping_mul(2_654_435_761) >> 8) as usize % WALLS.len();
        let colour = (ctx.colour)(&f.ring);
        // A cluster OSM lacks is often a stack of bales or a shed: its walls take the colour seen from above.
        let uv_wall = if f.from_lidar { swatch(tone(colour, 1.)) } else { swatch(WALL_BASE + wall) };
        let uv_roof = swatch(roof_swatch(colour));
        let Some(m) = mesh(&f.ring, &shape, ctx.ground, uv_wall, uv_roof) else {
            set.no_ground += 1;
            continue;
        };
        if f.from_lidar {
            set.lidar_only += 1;
        } else {
            set.osm += 1;
        }
        set.defaulted += usize::from(defaulted);
        if shape.k > 0. {
            set.gabled += 1;
        } else {
            set.flat += 1;
        }
        if nearest.0 <= COLLIDE_WITHIN {
            set.colliding += 1;
            set.collision.extend(m.walls.iter().chain(&m.roof).copied());
        }
        set.drawn.extend(m.walls.iter().chain(&m.roof).copied());
        set.footprints.push(f.ring.clone());
    }
    if !offsets.is_empty() {
        offsets.sort_by(f64::total_cmp);
        set.ground_offset = offsets[offsets.len() / 2];
    }
    set
}

/// The mean colour of the pixels of an image (`width`, `height`, RGBA rows from the north; its south-west corner and side in
/// metres) whose centres lie inside `ring`; `None` when none do.
pub fn mean_colour(ring: &[V], (width, height, rgba): (u32, u32, &[u8]), corner: V, side: f64) -> Option<[u8; 3]> {
    let (lo, hi) = bbox(ring);
    let per = side / f64::from(width);
    let (mut sum, mut count) = ([0u64; 3], 0u64);
    let mut e = lo[0] + per / 2.;
    while e < hi[0] {
        let mut n = lo[1] + per / 2.;
        while n < hi[1] {
            let (x, y) = (((e - corner[0]) / per) as i64, ((corner[1] + side - n) / per) as i64);
            if x >= 0 && y >= 0 && x < i64::from(width) && y < i64::from(height) && inside(ring, [e, n]) {
                let o = (y as usize * width as usize + x as usize) * 4;
                for k in 0..3 {
                    sum[k] += u64::from(rgba[o + k]);
                }
                count += 1;
            }
            n += per;
        }
        e += per;
    }
    (count > 0).then(|| sum.map(|v| (v / count) as u8))
}

/// Whether `(e, n)` lies inside a footprint grown by `margin` metres.
pub fn covers(footprints: &[Vec<V>], e: f64, n: f64, margin: f64) -> bool {
    footprints.iter().any(|r| {
        let (lo, hi) = bbox(r);
        e >= lo[0] - margin
            && e <= hi[0] + margin
            && n >= lo[1] - margin
            && n <= hi[1] + margin
            && (inside(r, [e, n]) || distance_to(&[r.clone(), vec![r[0]]].concat(), e, n) < margin)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(e: f64, n: f64, w: f64, h: f64) -> Vec<V> {
        vec![[e, n], [e + w, n], [e + w, n + h], [e, n + h]]
    }

    fn footprint(ring: Vec<V>) -> Footprint {
        Footprint { id: 5, ring, levels: None, height: None, roof_shape: None, from_lidar: false }
    }

    #[test]
    fn a_ridge_over_the_long_axis_is_found_and_the_walls_follow_the_roof() {
        let f = footprint(rect(1000., 2000., 20., 10.));
        let ground = |_: f64, _: f64| Some(300.);
        let line = Line::new((0..=20).map(|i| [1000. + f64::from(i), 1900., 0.]).collect(), vec![4.5; 21]);
        let ctx = Context { line: &line, ground: &ground, colour: &|_| None };
        // Points over 1000..1020 x 2000..2010 only.
        let mut cloud = Cloud::default();
        for (e, n) in (0..200)
            .flat_map(|i| (0..100).map(move |j| (i, j)))
            .map(|(i, j)| (1000.05 + f64::from(i) * 0.1, 2000.05 + f64::from(j) * 0.1))
        {
            let z = 308. - 0.4 * (n - 2005.).abs();
            cloud.roof.entry(cell(e, n)).or_default().push([e, n, z]);
        }
        let (shape, defaulted) = shape_of(&f, &cloud, &ctx, 0.);
        assert!(!defaulted);
        assert!((shape.k - 0.4).abs() < 0.02 && (shape.top - 308.).abs() < 0.1, "{shape:?}");
        assert!(shape.n[1].abs() > 0.99, "ridge along east: {shape:?}");
        let m = mesh(&f.ring, &shape, &ctx.ground, [0.1, 0.1], [0.2, 0.2]).unwrap();
        // Wall tops reach the ridge at the gable ends and the eaves (306) along the long sides.
        let top = m.walls.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MIN, f64::max);
        assert!((top - 308.).abs() < 0.1, "{top}");
        assert!(m.walls.iter().flat_map(|t| t.pos).any(|p| (p[2] - 306.).abs() < 0.1));
        assert!(m.walls.iter().flat_map(|t| t.pos).all(|p| p[2] >= 299.5 - 1e-9));
        // Roof area: the two slopes, each 20 x sqrt(5^2 + 2^2).
        let roof_area: f64 = m
            .roof
            .iter()
            .map(|t| {
                let c = cross3(sub(t.pos[1], t.pos[0]), sub(t.pos[2], t.pos[0]));
                0.5 * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
            })
            .sum();
        assert!((roof_area - 2. * 20. * (29f64).sqrt()).abs() < 1.0, "{roof_area}");
        // Outward faces: every wall's winding opposes its normal.
        for t in m.walls.iter().chain(&m.roof) {
            let (c, n) = (t.normal(), t.normal[0].map(f64::from));
            assert!(c[0] * n[0] + c[1] * n[1] + c[2] * n[2] < 0., "{t:?}");
        }
    }

    #[test]
    fn the_mean_colour_is_read_inside_the_ring_only() {
        // A 4 x 4 m image at 1 m a pixel: the left half red, the right half blue, rows from the north.
        let mut rgba = Vec::new();
        for _ in 0..4 {
            for x in 0..4 {
                rgba.extend(if x < 2 { [200, 0, 0, 255] } else { [0, 0, 200, 255] });
            }
        }
        let ring = rect(100., 200., 1.9, 3.);
        assert_eq!(mean_colour(&ring, (4, 4, &rgba), [100., 200.], 4.), Some([200, 0, 0]));
        assert_eq!(mean_colour(&rect(500., 500., 2., 2.), (4, 4, &rgba), [100., 200.], 4.), None);
    }

    #[test]
    fn an_l_shaped_footprint_triangulates_to_its_area() {
        let ring = vec![[0., 0.], [10., 0.], [10., 4.], [4., 4.], [4., 10.], [0., 10.]];
        let tris = triangulate(&ring);
        let total: f64 = tris.iter().map(|t| area(&t.map(|i| ring[i]))).sum();
        assert_eq!(tris.len(), 4);
        assert!((total - 64.).abs() < 1e-9, "{total}");
    }

    #[test]
    fn the_least_rectangle_has_the_long_axis_and_half_extents() {
        let pts = [[0., 0.], [20., 0.], [20., 6.], [0., 6.], [10., 3.]];
        let (c, u, h) = min_rect(&pts).unwrap();
        assert!((c[0] - 10.).abs() < 1e-9 && (c[1] - 3.).abs() < 1e-9 && (u[0].abs() - 1.).abs() < 1e-9);
        assert!((h[0] - 10.).abs() < 1e-9 && (h[1] - 3.).abs() < 1e-9);
    }

    #[test]
    fn a_flat_roof_stays_flat_and_footprints_beside_the_road_are_dropped() {
        let ground = |_: f64, _: f64| Some(100.);
        let line = Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.5; 101]);
        let ctx = Context { line: &line, ground: &ground, colour: &|_| Some([200, 60, 40]) };
        let mut cloud = Cloud::default();
        for i in 0..100 {
            for j in 0..100 {
                let (e, n) = (30.05 + f64::from(i) * 0.1, 20.05 + f64::from(j) * 0.1);
                cloud.roof.entry(cell(e, n)).or_default().push([e, n, 104.]);
            }
        }
        let set = make(&[footprint(rect(30., 20., 10., 10.)), footprint(rect(50., 2., 8., 6.))], &cloud, &ctx);
        assert_eq!((set.osm, set.flat, set.gabled, set.dropped_near_road), (1, 1, 0, 1));
        assert!(set.drawn.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MIN, f64::max) < 104.01);
        assert_eq!(set.colliding, 1);
        assert!(covers(&set.footprints, 35., 25., 1.) && !covers(&set.footprints, 45., 25., 1.));
        // The imagery's red snaps to a cube swatch.
        // Red-brown goes to the terracotta row; the sky-tinted grey to slate, darker than the photo.
        assert_eq!(roof_swatch(Some([200, 60, 40])) / 16, 2);
        let slate = roof_swatch(Some([93, 106, 122]));
        assert_eq!(slate / 16, 1);
        assert!(lightness(slate % 16) < 105.);
    }
}
