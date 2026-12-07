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
use crate::wear::{self, Tones};
use rbr_btb_writer::assembly::Corners;
use rbr_btb_writer::geometry::Triangle;
use rbr_btb_writer::road::Line;
use rbr_stage_edits as ed;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

type P = [f64; 3];
type V = [f64; 2];

mod worn;

/// The wall's foot goes this far under the ground, metres.
const PLINTH: f64 = 0.5;
/// Buildings with a point this near the line (plus half its width) collide.
pub const COLLIDE_WITHIN: f64 = 30.;
/// Houses with a point this near the line get windows, metres.
const WINDOWS_WITHIN: f64 = 150.;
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
pub(crate) fn min_rect(points: &[V]) -> Option<(V, V, [f64; 2])> {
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
            class: None,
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

/// The photo a surface tiles (the layers of the buildings' material, in this order) and the metres it repeats over.
/// `Render` and `Timber` only occur in the second buildings material (weathered render, timber boarding), whose
/// first two layers they are; everywhere else the first material's stone, brick, slate and metal apply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    Stone,
    Brick,
    Slate,
    Metal,
    Render,
    Timber,
}

pub const SURFACES: [(Surface, &str, f32); 4] = [
    (Surface::Stone, "rustic_stone_wall_02", 2.5),
    (Surface::Brick, "red_brick_03", 1.5),
    (Surface::Slate, "roof_slates_02", 1.5),
    (Surface::Metal, "corrugated_iron", 3.),
];

impl Surface {
    /// Vertex weights of the second to fourth layers (the first is what is left).
    fn weights(self) -> [u8; 3] {
        match self {
            Surface::Stone | Surface::Render => [0, 0, 0],
            Surface::Brick | Surface::Timber => [255, 0, 0],
            Surface::Slate => [0, 255, 0],
            Surface::Metal => [0, 0, 255],
        }
    }
}

/// Whether a wall surface goes on the second buildings material (render, timber boarding) or the first.
pub fn second_material(surface: Surface) -> bool {
    matches!(surface, Surface::Render | Surface::Timber)
}

/// House and barn styles for [`Context::detail`] (`--building-detail`): picked from the OSM tag, the footprint's
/// size, the LiDAR's roof (form, wall height) and the ortho's roof colour, so villages read as schist farmhouses,
/// brick houses, render and barns rather than one hash of wall colours. Hand edits ([`styled`]) still win.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Facade {
    /// Dark schist or stone walls, pale stone surrounds, white or dark frames, small panes.
    Schist,
    /// Stone walls, red-brick surrounds.
    StoneBrick,
    /// Red-brick walls (terracotta roofs), white frames, no surrounds.
    Brick,
    /// White plastered walls, dark frames.
    RenderWhite,
    /// Cream plastered walls, dark frames.
    RenderCream,
    /// Slate courses hung on the walls, white frames.
    SlateHung,
    /// Boarded barn with an arched door and a small loft window.
    TimberBarn,
    /// Clad shed or garage with a rectangular gate.
    MetalShed,
}

/// The extra facade detail `--building-detail` draws; `None` is the old look, byte for byte.
pub struct Detail {
    facade: Facade,
    /// Wall colour index (stone, brick or render styles); sheds take `shed_wall` instead.
    wall: usize,
    /// Cladding swatch index for sheds (`None` keeps the old hash).
    shed_wall: Option<usize>,
    /// Window frame swatch.
    frame: usize,
    /// Surround swatch round windows and house doors (`None` for none).
    surround: Option<usize>,
    /// Window pane width and height, metres (schist farmhouses have small deep windows).
    win: (f64, f64),
    /// Shutter swatch beside ground-floor windows (`None` for none).
    shutter: Option<usize>,
    /// A small high loft window on a barn's longest wall.
    loft: bool,
    /// An arched barn door rather than the rectangular gate.
    arched: bool,
    /// One gabled dormer on the roof.
    dormer: bool,
}

/// OSM barn classes: boarded, with an arched door under `--building-detail`.
fn is_barn_class(class: Option<&str>) -> bool {
    matches!(class, Some("barn" | "stable" | "cowshed" | "farm_auxiliary" | "riding_hall" | "silo" | "greenhouse"))
}

/// OSM classes drawn as clad sheds or garages with a rectangular gate.
fn is_metal_class(class: Option<&str>) -> bool {
    matches!(
        class,
        Some(
            "garage"
                | "garages"
                | "carport"
                | "hangar"
                | "warehouse"
                | "industrial"
                | "service"
                | "storage_tank"
                | "bunker"
        )
    )
}

/// Dark schist wall colours (indices of [`WALLS`]).
const SCHIST: [usize; 5] = [3, 7, 8, 11, 21];

impl Detail {
    /// Picks the style: barns by tag, brick by terracotta roofs, render for small cottages, slate-hung walls
    /// on some slate-roofed houses, schist and red-surround stone otherwise; `pick` is the id hash the old
    /// colours use, so neighbours still vary.
    fn pick(f: &Footprint, house: bool, tile: bool, k: f64, wall_h: f64, pick: u32) -> Detail {
        let area = area(&f.ring).abs();
        if !house {
            let facade = if is_barn_class(f.class.as_deref()) {
                Facade::TimberBarn
            } else if is_metal_class(f.class.as_deref()) || area > 350. {
                Facade::MetalShed
            } else if pick % 3 == 2 {
                Facade::TimberBarn
            } else {
                Facade::MetalShed
            };
            return Detail {
                facade,
                wall: 0,
                // Boarded barns take the brown boards, clad sheds the grey or dark grey.
                shed_wall: Some(match facade {
                    Facade::TimberBarn => 2,
                    _ => [1, 4][pick as usize % 2],
                }),
                frame: SWATCH_FRAME,
                surround: None,
                win: (0.6, 0.8),
                shutter: None,
                loft: facade == Facade::TimberBarn,
                arched: facade == Facade::TimberBarn,
                dormer: false,
            };
        }
        let facade = if tile {
            Facade::Brick
        } else if area < 60. || (area < 80. && wall_h < 3.4) {
            [Facade::RenderWhite, Facade::RenderCream][pick as usize % 2]
        } else {
            match pick % 8 {
                0 | 1 | 5 | 6 => Facade::Schist,
                2 => Facade::StoneBrick,
                3 => Facade::RenderWhite,
                4 => Facade::RenderCream,
                _ if k > 0. => Facade::SlateHung,
                _ => Facade::Brick,
            }
        };
        let tall = wall_h >= 7.;
        let facade = match (facade, tall) {
            // Tall farmhouses are stone, not render.
            (Facade::RenderWhite | Facade::RenderCream, true) => Facade::Schist,
            (f, _) => f,
        };
        let (wall, frame, surround, win, shutter) = match facade {
            Facade::Schist => (
                SCHIST[pick as usize % SCHIST.len()],
                [SWATCH_FRAME, SWATCH_FRAME_GREY, SWATCH_FRAME_BROWN][pick as usize % 3],
                Some(SWATCH_SURROUND),
                (0.8, 1.15),
                None,
            ),
            Facade::StoneBrick => (
                SCHIST[(pick / 3) as usize % SCHIST.len()],
                [SWATCH_FRAME, SWATCH_FRAME_BROWN][pick as usize % 2],
                Some(SWATCH_SURROUND_RED),
                (0.8, 1.15),
                Some(SWATCH_SHUTTER_RED),
            ),
            Facade::Brick => (15, SWATCH_FRAME, None, FRAME, Some(SWATCH_SHUTTER_GREEN)),
            Facade::RenderWhite => (19, SWATCH_FRAME_BROWN, None, FRAME, Some(SWATCH_SHUTTER_GREEN)),
            Facade::RenderCream => (9, SWATCH_FRAME_BROWN, None, FRAME, Some(SWATCH_SHUTTER_GREEN)),
            Facade::SlateHung => (0, SWATCH_FRAME, None, (0.9, 1.25), None),
            _ => (0, SWATCH_FRAME, None, FRAME, None),
        };
        Detail {
            facade,
            wall,
            shed_wall: None,
            frame,
            surround,
            win,
            shutter,
            loft: false,
            arched: false,
            dormer: k > 0. && pick.is_multiple_of(3),
        }
    }
}

/// The least footprint (m2) of a house a trimmed hedge stands by: a `yes` of 20-50 m2 is a garden shed or a lean-to.
const DWELLING_AREA: f64 = 50.;

/// Sheds and barns, not houses: by OSM's `building` value, else by size (`yes` is most of them: under 20 m2 or over
/// 350 m2 is a shed, a barn or a hall); a cluster the point cloud shows is a shed.
fn is_shed(f: &Footprint) -> bool {
    if f.from_lidar {
        return true;
    }
    match f.class.as_deref() {
        Some(
            "shed" | "barn" | "farm_auxiliary" | "stable" | "industrial" | "greenhouse" | "garage" | "garages"
            | "carport" | "hangar" | "riding_hall" | "warehouse" | "service" | "cowshed" | "silo" | "roof"
            | "storage_tank" | "bunker",
        ) => true,
        Some(
            "house" | "detached" | "residential" | "semidetached_house" | "terrace" | "bungalow" | "apartments"
            | "farm" | "church" | "chapel" | "castle",
        ) => false,
        _ => !(20.0..=350.).contains(&area(&f.ring)),
    }
}

/// What a building became: its faces, and each face's layer coordinates and weights.
pub struct Mesh {
    pub walls: Vec<Triangle>,
    pub roof: Vec<Triangle>,
    pub wall_layers: Vec<Corners>,
    pub roof_layers: Vec<Corners>,
    /// Window frames and panes, drawn only.
    pub windows: Vec<Triangle>,
    pub window_layers: Vec<Corners>,
    pub centre: V,
}

/// The layer corners of a quad's two triangles from the layer coordinates of its four corners.
fn quad_layers(corners: [P; 4], uv: [[f32; 2]; 4], outward: P, surface: Surface) -> [Corners; 2] {
    quad(corners, uv, outward, None).map(|t| Corners { uv: t.uv, weights: [surface.weights(); 3] })
}

/// `ring` (counter-clockwise) moved out [`EAVE`] m.
fn eaves(ring: &[V]) -> Vec<V> {
    offset_ring(ring, EAVE)
}

/// `ring` (counter-clockwise) moved out `dist` m: each corner along the bisector of its two edges' normals.
fn offset_ring(ring: &[V], dist: f64) -> Vec<V> {
    let n = ring.len();
    let sign = if ring_area(ring) < 0. { -1. } else { 1. };
    let normal = |a: V, b: V| {
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        [sign * (b[1] - a[1]) / l, -sign * (b[0] - a[0]) / l]
    };
    (0..n)
        .map(|i| {
            let (p, q, r) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let (u, v) = (normal(p, q), normal(q, r));
            let k = dist / (1. + u[0] * v[0] + u[1] * v[1]).max(0.3);
            [q[0] + (u[0] + v[0]) * k, q[1] + (u[1] + v[1]) * k]
        })
        .collect()
}

fn ring_area(ring: &[V]) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.
}

/// A chimney on the ridge a quarter of its length from one end (the end by the ring's first corner), in the wall's colour.
fn chimney(
    ring: &[V],
    shape: &Shape,
    uv_wall: [f32; 2],
    out: &mut Vec<Triangle>,
    layers: &mut Vec<Corners>,
    pot: bool,
) {
    let along = [shape.n[1], -shape.n[0]];
    let t: Vec<f64> =
        ring.iter().map(|p| (p[0] - shape.centre[0]) * along[0] + (p[1] - shape.centre[1]) * along[1]).collect();
    let (lo, hi) = (t.iter().copied().fold(f64::MAX, f64::min), t.iter().copied().fold(f64::MIN, f64::max));
    if hi - lo < CHIMNEY.2 {
        return;
    }
    let at = if t[0] < (lo + hi) / 2. { lo + (hi - lo) * 0.25 } else { hi - (hi - lo) * 0.25 };
    let c = [
        shape.centre[0] + along[0] * at + shape.n[0] * shape.c,
        shape.centre[1] + along[1] * at + shape.n[1] * shape.c,
    ];
    let (h, z0, z1) = (CHIMNEY.0 / 2., shape.top - 0.4, shape.top + CHIMNEY.1);
    let corner =
        |a: f64, b: f64, z: f64| [c[0] + along[0] * a + shape.n[0] * b, c[1] + along[1] * a + shape.n[1] * b, z];
    for (oa, ob) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
        let (ta, tb) = (-ob * h, oa * h);
        let (ca, cb) = (oa * h, ob * h);
        let q = [
            corner(ca - ta, cb - tb, z0),
            corner(ca - ta, cb - tb, z1),
            corner(ca + ta, cb + tb, z1),
            corner(ca + ta, cb + tb, z0),
        ];
        let outward = [along[0] * oa + shape.n[0] * ob, along[1] * oa + shape.n[1] * ob, 0.];
        out.extend(quad(q, [uv_wall; 4], outward, None));
        layers.extend(quad_layers(q, [[0., 0.], [0., 1.], [0.6, 1.], [0.6, 0.]], outward, Surface::Stone));
    }
    let q = [corner(-h, -h, z1), corner(-h, h, z1), corner(h, h, z1), corner(h, -h, z1)];
    out.extend(quad(q, [uv_wall; 4], [0., 0., 1.], None));
    layers.extend(quad_layers(q, [[0.; 2]; 4], [0., 0., 1.], Surface::Stone));
    if pot {
        // A clay pot on the cap: four tapered sides, in the brick-red swatch.
        let (pw, ph) = (0.16, 0.35);
        for (oa, ob) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            let side = |a: f64, top: bool| {
                let w = if top { pw * 0.8 } else { pw };
                let z = if top { z1 + ph } else { z1 };
                corner(oa * w + -ob * a, ob * w + oa * a, z)
            };
            let q = [side(-pw, false), side(-pw, true), side(pw, true), side(pw, false)];
            let outward = [along[0] * oa + shape.n[0] * ob, along[1] * oa + shape.n[1] * ob, 0.];
            out.extend(quad(q, [swatch(SWATCH_SURROUND_RED); 4], outward, None));
            layers.extend(quad_layers(q, [[0.; 2]; 4], outward, Surface::Stone));
        }
    }
}

/// A triangle with its winding set against `outward`, like [`quad`] does for quads.
fn tri_outward(pos: [P; 3], uv: [f32; 2], outward: P) -> Triangle {
    let mut n = cross3(sub(pos[1], pos[0]), sub(pos[2], pos[0]));
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
    n = n.map(|v| v / l);
    let flip = n[0] * outward[0] + n[1] * outward[1] + n[2] * outward[2] > 0.;
    let pos = if flip { [pos[0], pos[2], pos[1]] } else { pos };
    let l = (outward[0] * outward[0] + outward[1] * outward[1] + outward[2] * outward[2]).sqrt().max(1e-12);
    Triangle { pos, uv: [uv; 3], normal: [outward.map(|v| (v / l) as f32); 3], material: None }
}

/// A stable hash of the footprint in 0..1 (same every build) for dormer sides and velux offsets.
fn hash01(ring: &[V]) -> f64 {
    ((ring[0][0] * 12.9898 + ring[0][1] * 78.233).sin() * 43758.5453).fract().abs()
}

/// Roof furniture for `--building-detail`: one gabled dormer tucked under the ridge (a third of the houses) and a
/// roof window lying on each slope that fits one, as the video's velux show.
#[allow(clippy::too_many_arguments)]
fn roof_furniture(
    ring: &[V],
    shape: &Shape,
    det: &Detail,
    uv_wall: [f32; 2],
    uv_roof: [f32; 2],
    roof_surface: Surface,
    roof: &mut Vec<Triangle>,
    roof_layers: &mut Vec<Corners>,
    windows: &mut Vec<Triangle>,
    window_layers: &mut Vec<Corners>,
) {
    let along = [shape.n[1], -shape.n[0]];
    let t_of = |p: V| (p[0] - shape.centre[0]) * along[0] + (p[1] - shape.centre[1]) * along[1];
    let (t_lo, t_hi) = ring.iter().map(|&p| t_of(p)).fold((f64::MAX, f64::MIN), |(a, b), t| (a.min(t), b.max(t)));
    if t_hi - t_lo < 3. {
        return;
    }
    // Ridge capping: a tent of two narrow strips along the ridge, a little proud of the slates.
    {
        let cap = |t: f64, dd: f64, lift: f64| {
            let p = [
                shape.centre[0] + along[0] * t + shape.n[0] * (dd + shape.c),
                shape.centre[1] + along[1] * t + shape.n[1] * (dd + shape.c),
            ];
            [p[0], p[1], shape.top - shape.k * dd.abs() + lift]
        };
        for s in [1., -1.] {
            let q = [cap(t_lo, s * 0.16, 0.02), cap(t_lo, 0., 0.09), cap(t_hi, 0., 0.09), cap(t_hi, s * 0.16, 0.02)];
            let outward = [s * shape.k * shape.n[0], s * shape.k * shape.n[1], 1.];
            windows.extend(quad(q, [swatch(SLATE_TINT * 16 + 3); 4], outward, None));
            window_layers.extend(quad_layers(q, [[0.; 2]; 4], outward, Surface::Stone));
        }
    }
    let plan = |t: f64, dd: f64| {
        [
            shape.centre[0] + along[0] * t + shape.n[0] * (dd + shape.c),
            shape.centre[1] + along[1] * t + shape.n[1] * (dd + shape.c),
        ]
    };
    let h = hash01(ring);
    let (mut dormer_t, mut dormer_s) = (f64::NAN, 0.);
    if det.dormer {
        dormer_s = if h < 0.5 { 1. } else { -1. };
        let reach = ring.iter().map(|&p| dormer_s * shape.d(p)).fold(0., f64::max);
        let q = reach * 0.55;
        let t_d = ((t_lo + t_hi) / 2. + (h - 0.25) * (t_hi - t_lo - 2. * DORMER.0).max(0.))
            .clamp(t_lo + DORMER.0 / 2. + 0.05, t_hi - DORMER.0 / 2. - 0.05);
        let z_base = shape.top - shape.k * q - 0.2;
        // The front stays under the ridge: shorter on shallow roofs.
        let z_top = (z_base + DORMER.1).min(shape.top - 0.2);
        if reach >= 3.2 && z_top - z_base >= 0.9 {
            dormer_t = t_d;
            let f0 = plan(t_d, dormer_s * q);
            let outward = [shape.n[0] * dormer_s, shape.n[1] * dormer_s, 0.];
            let at = |dt: f64, z: f64| {
                [f0[0] + along[0] * dt + outward[0] * 0.03, f0[1] + along[1] * dt + outward[1] * 0.03, z]
            };
            let w = DORMER.0 / 2.;
            let front = [at(-w, z_base), at(-w, z_top), at(w, z_top), at(w, z_base)];
            windows.extend(quad(front, [swatch(det.frame); 4], outward, None));
            window_layers.extend(quad_layers(front, [[0.; 2]; 4], outward, Surface::Stone));
            let glass = [
                at(-w + 0.08, z_base + 0.08),
                at(-w + 0.08, z_top - 0.08),
                at(w - 0.08, z_top - 0.08),
                at(w - 0.08, z_base + 0.08),
            ]
            .map(|p| [p[0] + outward[0] * 0.02, p[1] + outward[1] * 0.02, p[2]]);
            windows.extend(quad(glass, [swatch(SWATCH_GLASS); 4], outward, None));
            window_layers.extend(quad_layers(glass, [[0.; 2]; 4], outward, Surface::Stone));
            // Cheeks back upslope and a cap sloping down to the roof.
            for side in [-1., 1.] {
                let back = plan(t_d + side * w, dormer_s * (q - DORMER.2));
                let zb = shape.z(back);
                let fb = [f0[0] + along[0] * side * w, f0[1] + along[1] * side * w, z_base];
                let ft = [fb[0], fb[1], z_top];
                let bt = [back[0], back[1], zb.min(z_top) + 0.05];
                let bb = [back[0], back[1], zb - 0.3];
                let outward = [along[0] * side, along[1] * side, 0.];
                windows.extend(quad([fb, ft, bt, bb], [uv_wall; 4], outward, None));
                window_layers.extend(quad_layers([fb, ft, bt, bb], [[0.; 2]; 4], outward, Surface::Stone));
            }
            let back_c = plan(t_d, dormer_s * (q - DORMER.2));
            let zb = shape.z(back_c).min(z_top) + 0.05;
            let cap = [
                [f0[0] + along[0] * w, f0[1] + along[1] * w, z_top],
                [f0[0] - along[0] * w, f0[1] - along[1] * w, z_top],
                [back_c[0] - along[0] * w, back_c[1] - along[1] * w, zb],
                [back_c[0] + along[0] * w, back_c[1] + along[1] * w, zb],
            ];
            let outward = [dormer_s * shape.k * shape.n[0], dormer_s * shape.k * shape.n[1], 1.];
            roof.extend(quad(cap, [uv_roof; 4], outward, None));
            roof_layers.extend(quad_layers(cap, [[0.; 2]; 4], outward, roof_surface));
        }
    }
    for s in [1., -1.] {
        let reach = ring.iter().map(|&p| s * shape.d(p)).fold(0., f64::max);
        if reach < 3.5 {
            continue;
        }
        let mut t_v = t_lo + 1.2 + ((h * 7.13 + if s > 0. { 0.31 } else { 0.77 }) % 1.) * (t_hi - t_lo - 2.4).max(0.5);
        if dormer_s == s && (t_v - dormer_t).abs() < 2. {
            t_v += 2.2;
            if t_v > t_hi - 1. {
                continue;
            }
        }
        let q = reach * 0.5;
        let outward = [s * shape.k * shape.n[0], s * shape.k * shape.n[1], 1.];
        let (a, b) = (VELUX.0 / 2., VELUX.1 / 2.);
        for (da, db, lift, sw) in [(a, b, 0.03, det.frame), (a - 0.1, b - 0.1, 0.06, SWATCH_GLASS)] {
            let corner = |sa: f64, sb: f64| {
                let p = plan(t_v + sa * da, s * (q + sb * db));
                [p[0], p[1], shape.z(p) + lift]
            };
            let qd = [corner(-1., -1.), corner(-1., 1.), corner(1., 1.), corner(1., -1.)];
            windows.extend(quad(qd, [swatch(sw); 4], outward, None));
            window_layers.extend(quad_layers(qd, [[0.; 2]; 4], outward, Surface::Stone));
        }
    }
}

/// Verge trim for `--building-detail`: bargeboards up each gable's rake to the peak and a fascia under each eave's
/// edge, in the frame colour.
fn verge_trim(ring: &[V], shape: &Shape, eave: &[V], frame: usize, out: &mut Vec<Triangle>, layers: &mut Vec<Corners>) {
    let along = [shape.n[1], -shape.n[0]];
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if len < 1e-9 {
            continue;
        }
        let nrm = [(b[1] - a[1]) / len, (a[0] - b[0]) / len];
        let off = [nrm[0] * BARGE.1, nrm[1] * BARGE.1];
        let uv = [swatch(frame); 4];
        if (nrm[0] * along[0] + nrm[1] * along[1]).abs() > 0.5 {
            // A gable end: boards from each wall top up the rake to the peak.
            let (da, db) = (shape.d(a), shape.d(b));
            let peak = if da * db < 0. {
                let t = da / (da - db);
                ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], shape.top)
            } else if shape.z(a) > shape.z(b) {
                (a, shape.z(a))
            } else {
                (b, shape.z(b))
            };
            for e in [a, b] {
                let ze = shape.z(e);
                let q = [
                    [e[0] + off[0], e[1] + off[1], ze + 0.05],
                    [peak.0[0] + off[0], peak.0[1] + off[1], peak.1 + 0.05],
                    [peak.0[0] + off[0], peak.0[1] + off[1], peak.1 + 0.05 - BARGE.0],
                    [e[0] + off[0], e[1] + off[1], ze + 0.05 - BARGE.0],
                ];
                out.extend(quad(q, uv, [nrm[0], nrm[1], 0.], None));
                layers.extend(quad_layers(q, [[0.; 2]; 4], [nrm[0], nrm[1], 0.], Surface::Stone));
            }
        } else {
            // An eave wall: a fascia under the overhang's edge.
            let (ea, eb) = (eave[i], eave[(i + 1) % n]);
            let za = shape.z(ea);
            let zb = shape.z(eb);
            let q = [
                [ea[0] + off[0], ea[1] + off[1], za],
                [eb[0] + off[0], eb[1] + off[1], zb],
                [eb[0] + off[0], eb[1] + off[1], zb - FASCIA],
                [ea[0] + off[0], ea[1] + off[1], za - FASCIA],
            ];
            out.extend(quad(q, uv, [nrm[0], nrm[1], 0.], None));
            layers.extend(quad_layers(q, [[0.; 2]; 4], [nrm[0], nrm[1], 0.], Surface::Stone));
            // A dark gutter hung proud of the fascia.
            let go = [nrm[0] * GUTTER.1, nrm[1] * GUTTER.1];
            let q = [
                [ea[0] + go[0], ea[1] + go[1], za - 0.03],
                [eb[0] + go[0], eb[1] + go[1], zb - 0.03],
                [eb[0] + go[0], eb[1] + go[1], zb - 0.03 - GUTTER.0],
                [ea[0] + go[0], ea[1] + go[1], za - 0.03 - GUTTER.0],
            ];
            out.extend(quad(q, [swatch(SWATCH_GATE); 4], [nrm[0], nrm[1], 0.], None));
            layers.extend(quad_layers(q, [[0.; 2]; 4], [nrm[0], nrm[1], 0.], Surface::Stone));
        }
    }
}

/// The walls and roof of `ring` under `shape`; `None` when the ground is missing under it.
/// `det` ([`Detail`]) is the `--building-detail` look; `None` is the old look, byte for byte.
#[allow(clippy::too_many_arguments)]
fn mesh(
    ring: &[V],
    shape: &Shape,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    uv_wall: [f32; 2],
    uv_roof: [f32; 2],
    surfaces: (Surface, Surface),
    with_windows: bool,
    gate: bool,
    surround: bool,
    frame: usize,
    grain: f32,
    det: Option<&Detail>,
    apron: bool,
    mut wear: Option<&mut worn::Wear>,
) -> Option<Mesh> {
    // Floors count from the mean ground of the footprint: where the ground falls away under a wall, the extra height is a
    // plinth (and a door) under the same one or two rows, not more storeys.
    let g_ref = {
        let g: Vec<f64> = ring.iter().filter_map(|p| ground(p[0], p[1])).collect();
        g.iter().sum::<f64>() / g.len().max(1) as f64
    };
    let mut windows = Vec::new();
    let mut window_layers = Vec::new();
    let mut walls = Vec::new();
    let mut wall_layers = Vec::new();
    // The detail look's pane size, frame and surround; otherwise the old ones.
    let (frame, surround_sw) = match det {
        Some(d) => (d.frame, d.surround),
        None => (frame, surround.then_some(SWATCH_SURROUND)),
    };
    let (win_w, win_h) = det.map_or(FRAME, |d| d.win);
    let n = ring.len();
    // The door goes on the longest wall.
    let door_wall = (0..n)
        .max_by(|&i, &j| {
            let len = |i: usize| (ring[(i + 1) % n][0] - ring[i][0]).hypot(ring[(i + 1) % n][1] - ring[i][1]);
            len(i).total_cmp(&len(j))
        })
        .unwrap_or(0);
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let out = [b[1] - a[1], a[0] - b[0], 0.];
        // A worn facade's own tone in place of the house's swatch.
        let uv_wall = wear.as_deref().map_or(uv_wall, |w| wear::uv(w.walls[i], 8.));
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
        let rows = rows?;
        for (k, w) in rows.windows(2).enumerate() {
            let corners = [w[0].0, w[0].1, w[1].1, w[1].0];
            walls.extend(quad(corners, [uv_wall; 4], out, None));
            // Metres along the wall and up, the height from a multiple of 30 m so every photo's period divides it.
            let (s0, s1) = (len * ts[k], len * ts[k + 1]);
            let base = 30. * (w[0].0[2] / 30.).floor();
            let up = |p: P| (p[2] - base) as f32;
            let uv =
                [[s0 as f32, up(w[0].0)], [s0 as f32, up(w[0].1)], [s1 as f32, up(w[1].1)], [s1 as f32, up(w[1].0)]]
                    .map(|c| c.map(|v| v * grain));
            wall_layers.extend(quad_layers(corners, uv, out, surfaces.0));
            if det.is_some() && (with_windows || gate) {
                // A damp dark base course standing a little proud of the wall (drawn only).
                let nrm = [out[0] / len, out[1] / len];
                let at = |p: P, z: f64| [p[0] + nrm[0] * BASE_COURSE.1, p[1] + nrm[1] * BASE_COURSE.1, z];
                let (g0, g1) = (w[0].0[2] + PLINTH, w[1].0[2] + PLINTH);
                if let Some(wr) = wear.as_deref() {
                    // Worn: a foot of the wall's own tone, darkest at the ground and fading up, its top uneven (splashed).
                    let pieces = ((s1 - s0) / 0.8).ceil().max(1.) as usize;
                    let at_t = |j: usize| {
                        let t = j as f64 / pieces as f64;
                        let (p, q) = (w[0].0, w[1].0);
                        let g = g0 + (g1 - g0) * t;
                        let h = worn::foot(wr.seed, i, s0 + (s1 - s0) * t);
                        ([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, g], h, s0 + (s1 - s0) * t)
                    };
                    for j in 0..pieces {
                        let ((p0, h0, m0), (p1, h1, m1)) = (at_t(j), at_t(j + 1));
                        let q = [at(p0, p0[2] - 0.1), at(p0, p0[2] + h0), at(p1, p1[2] + h1), at(p1, p1[2] - 0.1)];
                        let tone = wr.walls[i];
                        let (dark, plain) = (wear::uv(tone, 0.5), wear::uv(tone, 4.5));
                        let uv = [
                            [m0 as f32, up(q[0])],
                            [m0 as f32, up(q[1])],
                            [m1 as f32, up(q[2])],
                            [m1 as f32, up(q[3])],
                        ]
                        .map(|c| c.map(|v| v * grain));
                        windows.extend(quad(q, [dark, plain, plain, dark], out, None));
                        window_layers.extend(quad_layers(q, uv, out, Surface::Stone));
                    }
                } else {
                    let q = [
                        at(w[0].0, g0 - 0.1),
                        at(w[0].0, g0 + BASE_COURSE.0),
                        at(w[1].0, g1 + BASE_COURSE.0),
                        at(w[1].0, g1 - 0.1),
                    ];
                    let sw = if surfaces.0 == Surface::Stone { SWATCH_BASE_STONE } else { SWATCH_BASE_CONCRETE };
                    let uv =
                        [[s0 as f32, up(q[0])], [s0 as f32, up(q[1])], [s1 as f32, up(q[2])], [s1 as f32, up(q[3])]]
                            .map(|c| c.map(|v| v * grain));
                    windows.extend(quad(q, [swatch(sw); 4], out, None));
                    window_layers.extend(quad_layers(q, uv, out, Surface::Stone));
                }
            }
        }
        if det.is_some() && with_windows && shape.k > 0. && len >= 4. {
            // A downpipe from the gutter to the ground at the wall's far end, on the eave walls.
            let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
            let nrm = [out[0] / len, out[1] / len];
            let along = [shape.n[1], -shape.n[0]];
            if (nrm[0] * along[0] + nrm[1] * along[1]).abs() <= 0.5 {
                let c = [b[0] - dir[0] * 0.3, b[1] - dir[1] * 0.3];
                if let Some(g) = ground(c[0], c[1]) {
                    let top = shape.z(c) - 0.1;
                    let at =
                        |s: f64, o: f64, z: f64| [c[0] + dir[0] * s + nrm[0] * o, c[1] + dir[1] * s + nrm[1] * o, z];
                    let (h, o) = (PIPE / 2., 0.05 + PIPE);
                    let faces = [
                        ([at(-h, o, g), at(-h, o, top), at(h, o, top), at(h, o, g)], out),
                        ([at(-h, 0.03, g), at(-h, 0.03, top), at(-h, o, top), at(-h, o, g)], [-dir[0], -dir[1], 0.]),
                        ([at(h, o, g), at(h, o, top), at(h, 0.03, top), at(h, 0.03, g)], [dir[0], dir[1], 0.]),
                    ];
                    for (q, outward) in faces {
                        windows.extend(quad(q, [swatch(SWATCH_GATE); 4], outward, None));
                        window_layers.extend(quad_layers(q, [[0.; 2]; 4], outward, Surface::Stone));
                    }
                    if let Some(wr) = wear.as_deref() {
                        // The leak at the pipe: a stain fanning out behind and beside it.
                        let tone = wr.walls[i];
                        let place = |s: f64, o: f64, z: f64| at(s, o, z);
                        let s_pipe = len - 0.3;
                        let photo = |s: f64, z: f64| {
                            let base = 30. * ((g - PLINTH) / 30.).floor();
                            [(s_pipe + s) as f32 * grain, (z - base) as f32 * grain]
                        };
                        worn::streak(
                            (&mut windows, &mut window_layers),
                            &place,
                            &photo,
                            out,
                            tone,
                            (0., top, (top - g - 0.4).max(0.3), 0.36),
                            0.7,
                        );
                    }
                }
                if let Some(wr) = wear.as_deref() {
                    // Gutter overflow: streaks from the eave between the windows, away from the corners and the pipe.
                    let tone = wr.walls[i];
                    let n_win =
                        if with_windows && len >= 4.5 { ((len - 1.5) / WINDOW_PITCH).floor() as usize } else { 0 };
                    let first = (len - (n_win as f64 - 1.) * WINDOW_PITCH) / 2.;
                    for j in 0..3u64 {
                        let h = |k: u64| wear::hash(wr.seed, 3000 + i as u64 * 100 + j * 8 + k);
                        if h(0) < 0.35 {
                            continue;
                        }
                        let s = 0.5 + (len - 1.6) * h(1);
                        if (0..n_win).any(|k| (s - (first + WINDOW_PITCH * k as f64)).abs() < 0.9) {
                            continue;
                        }
                        let (x, y) = (a[0] + dir[0] * s, a[1] + dir[1] * s);
                        let Some(g) = ground(x, y) else { continue };
                        let top = shape.z([x, y]) - 0.15;
                        let at = |s: f64, o: f64, z: f64| {
                            [a[0] + dir[0] * s + nrm[0] * o, a[1] + dir[1] * s + nrm[1] * o, z]
                        };
                        let len_s = (0.9 + 1.3 * h(2)).min(top - g - 1.0);
                        if len_s > 0.4 {
                            let photo = |s: f64, z: f64| {
                                let base = 30. * ((g - PLINTH) / 30.).floor();
                                [s as f32 * grain, (z - base) as f32 * grain]
                            };
                            worn::streak(
                                (&mut windows, &mut window_layers),
                                &at,
                                &photo,
                                out,
                                tone,
                                (s, top, len_s, 0.1 + 0.14 * h(3)),
                                0.4 + 0.4 * h(4),
                            );
                        }
                    }
                }
            }
        }
        if with_windows && len >= 4.5 {
            let n_win = ((len - 1.5) / WINDOW_PITCH).floor() as usize;
            let first = (len - (n_win as f64 - 1.) * WINDOW_PITCH) / 2.;
            let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
            let nrm = [out[0] / len, out[1] / len];
            for i0 in 0..n_win {
                let s = first + WINDOW_PITCH * i0 as f64;
                let s_c = s;
                let c = [a[0] + dir[0] * s, a[1] + dir[1] * s];
                let Some(g) = ground(c[0], c[1]) else { continue };
                // Rows of floors while the eave (the roof over this point) clears the pane's top; the ground row of the
                // door's wall has a door at its middle.
                let door = i == door_wall && i0 == n_win / 2;
                let mut floor = 0;
                loop {
                    let ground_door = door && floor == 0;
                    let (bottom, tall, half) = if ground_door {
                        (g, DOOR.1, DOOR.0 / 2.)
                    } else {
                        (
                            if g_ref > g && shape.z(c) - g_ref >= PLINTH_WALL { g_ref } else { g }
                                + SILL
                                + FLOOR * floor as f64,
                            win_h,
                            win_w / 2.,
                        )
                    };
                    if bottom + tall + 0.3 >= shape.z(c) || floor >= MAX_ROWS {
                        break;
                    }
                    // Now and then an upper window is missing (a blank bay), so the rows do not read as a grid. The draw is
                    // the house's place's (its top's bits drew another row of blanks for a nanometre of terrain).
                    let seed = wear::place_seed(shape.centre[0], shape.centre[1]);
                    let bay = wear::hash(seed, (i as u64) * 64 + (i0 as u64) * 4 + floor as u64);
                    if floor > 0 && bay < BLANK_BAY {
                        floor += 1;
                        continue;
                    }
                    let (inner, fill) = if ground_door { (SWATCH_DOOR, 0.15) } else { (SWATCH_GLASS, 0.1) };
                    let leaf = if ground_door { SWATCH_FRAME_BROWN } else { frame };
                    // Worn paint: this window's frame tone (yellowed, faded, dirtier at the foot).
                    let key = (i as u64) * 64 + (i0 as u64) * 4 + floor as u64;
                    let paint = wear.as_deref_mut().map(|w| (w.paint(frame, key), w.paint(leaf, key)));
                    let frame_uv = paint.map_or(swatch(frame), |p| wear::uv(p.0, 8.));
                    let mut parts = vec![(half, tall, 0., leaf), (half - 0.1, tall - fill - 0.1, fill, inner)];
                    if !ground_door {
                        if let Some(sw) = surround_sw {
                            // Stone or brick round the opening, coloured by the style.
                            parts.insert(0, (half + SURROUND, tall + 2. * SURROUND, -SURROUND, sw));
                        }
                    } else if let Some(sw) = det.and_then(|d| d.surround) {
                        // The house door gets the style's surround too.
                        parts.insert(0, (half + SURROUND, tall + 2. * SURROUND, -SURROUND, sw));
                    }
                    if det.is_some() && !ground_door && surround_sw.is_none() {
                        // The reveal: the opening's shadow on the wall (top and sides, 9 cm), so the frame reads as set back.
                        parts.insert(0, (half + 0.09, tall + 0.14, -0.05, SWATCH_BASE_STONE));
                    }
                    for (half, height, lift, swatch_uv) in parts {
                        // With detail a ground door clears the base course.
                        let off = if ground_door && det.is_some() { 0.05 } else { 0.03 } + lift * 0.1;
                        let at =
                            |t: f64, z: f64| [c[0] + dir[0] * t + nrm[0] * off, c[1] + dir[1] * t + nrm[1] * off, z];
                        let (z0, z1) = (bottom + lift, bottom + lift + height);
                        let q = [at(-half, z0), at(-half, z1), at(half, z1), at(half, z0)];
                        let uv = match paint {
                            // The leaf's paint grimes towards its foot (a door more).
                            Some((_, tone)) if swatch_uv == leaf => {
                                let (top, foot) = if ground_door { (6.5, 15.2) } else { (8., 13.8) };
                                let (t, f) = (wear::uv(tone, top), wear::uv(tone, foot));
                                [f, t, t, f]
                            }
                            _ => [swatch(swatch_uv); 4],
                        };
                        windows.extend(quad(q, uv, out, None));
                        window_layers.extend(quad_layers(q, [[0.; 2]; 4], out, Surface::Stone));
                    }
                    // A lintel of pale stone over the opening, and on windows two glazing bars (a cross) in the frame's colour.
                    let at =
                        |s: f64, o: f64, z: f64| [c[0] + dir[0] * s + nrm[0] * o, c[1] + dir[1] * s + nrm[1] * o, z];
                    let top = bottom + tall;
                    let mut bars = vec![(half + 0.12, 0.03, top + 0.02, top + 0.2)];
                    if !ground_door {
                        let (z0, z1) = (bottom + 0.1, top - 0.1);
                        let rail = z0 + (z1 - z0) * 0.6;
                        bars.push((0.025, 0.06, z0, z1));
                        bars.push((half - 0.1, 0.06, rail - 0.025, rail + 0.025));
                    }
                    for (w, o, z0, z1) in bars {
                        let q = [at(-w, o, z0), at(-w, o, z1), at(w, o, z1), at(w, o, z0)];
                        windows.extend(quad(q, [frame_uv; 4], out, None));
                        window_layers.extend(quad_layers(q, [[0.; 2]; 4], out, Surface::Stone));
                    }
                    if !ground_door {
                        // The sill: its front and top, in the frame's colour.
                        let (l, t, r) = (SILL_BOX.0 / 2., SILL_BOX.1, SILL_BOX.2);
                        let at = |s: f64, o: f64, z: f64| {
                            [c[0] + dir[0] * s + nrm[0] * o, c[1] + dir[1] * s + nrm[1] * o, z]
                        };
                        let uv = [frame_uv; 4];
                        let front = [at(-l, r, bottom - t), at(-l, r, bottom), at(l, r, bottom), at(l, r, bottom - t)];
                        let top = [at(-l, 0.02, bottom), at(-l, r, bottom), at(l, r, bottom), at(l, 0.02, bottom)];
                        for (q, outward) in [(front, out), (top, [0., 0., 1.])] {
                            windows.extend(quad(q, uv, outward, None));
                            window_layers.extend(quad_layers(q, [[0.; 2]; 4], outward, Surface::Stone));
                        }
                        if let Some(wr) = wear.as_deref() {
                            // Rain streaks under the sill's ends, longer on the upper floors.
                            let tone = wr.walls[i];
                            for j in 0..2u64 {
                                let h = |k: u64| wear::hash(wr.seed, 4000 + key * 16 + j * 8 + k);
                                if h(0) < 0.3 {
                                    continue;
                                }
                                let side = if j == 0 { -1. } else { 1. };
                                let (s_off, len_s) =
                                    (side * (0.2 + 0.4 * h(1)), (0.5 + 1.2 * h(2)).min(bottom - g - 0.4));
                                if len_s > 0.3 {
                                    let place = |s: f64, o: f64, z: f64| at(s, o, z);
                                    let photo = |s: f64, z: f64| {
                                        let base = 30. * ((g - PLINTH) / 30.).floor();
                                        [(s_c + s) as f32 * grain, (z - base) as f32 * grain]
                                    };
                                    worn::streak(
                                        (&mut windows, &mut window_layers),
                                        &place,
                                        &photo,
                                        out,
                                        tone,
                                        (s_off, bottom - t - 0.01, len_s, 0.07 + 0.1 * h(3)),
                                        0.35 + 0.5 * h(4),
                                    );
                                }
                            }
                        }
                        if let Some(sh) = det.and_then(|d| d.shutter).filter(|_| floor == 0) {
                            // Shutters each side of a ground-floor opening, where the wall has room.
                            let w = 0.45;
                            let z1 = bottom + tall;
                            if s - half - w - 0.1 > 0. && s + half + w + 0.1 < len {
                                for side in [-1., 1.] {
                                    let (s0, s1) = (side * (half + 0.06), side * (half + 0.06 + w));
                                    let q = [
                                        at(s0, 0.035, bottom),
                                        at(s0, 0.035, z1),
                                        at(s1, 0.035, z1),
                                        at(s1, 0.035, bottom),
                                    ];
                                    windows.extend(quad(q, [swatch(sh); 4], out, None));
                                    window_layers.extend(quad_layers(q, [[0.; 2]; 4], out, Surface::Stone));
                                }
                            }
                        }
                    } else if det.is_some() {
                        // A step slab before a house door, in the pale stone swatch.
                        let at = |s: f64, o: f64, z: f64| {
                            [c[0] + dir[0] * s + nrm[0] * o, c[1] + dir[1] * s + nrm[1] * o, z]
                        };
                        let uv = [swatch(SWATCH_SURROUND); 4];
                        let w = half + 0.15;
                        let slab =
                            [at(-w, 0.03, g + 0.1), at(-w, 0.4, g + 0.1), at(w, 0.4, g + 0.1), at(w, 0.03, g + 0.1)];
                        let face =
                            [at(-w, 0.4, g - 0.1), at(-w, 0.4, g + 0.1), at(w, 0.4, g + 0.1), at(w, 0.4, g - 0.1)];
                        for (q, outward) in [(slab, [0., 0., 1.]), (face, out)] {
                            windows.extend(quad(q, uv, outward, None));
                            window_layers.extend(quad_layers(q, [[0.; 2]; 4], outward, Surface::Stone));
                        }
                    }
                    floor += 1;
                }
            }
        }
    }
    if apron {
        // A paved strip round the house, following the ground (drawn only).
        // Two bands: worn paving, then a darker gravel fringe that melts into the ground.
        let mid = offset_ring(ring, APRON.0);
        let far = offset_ring(ring, APRON.0 + APRON_FRINGE);
        for (inner, outer, swatch_i, lift) in
            [(ring, &mid, SWATCH_PAVING, APRON.1), (&mid[..], &far, SWATCH_BASE_STONE, APRON.1 - 0.015)]
        {
            for i in 0..n {
                let j = (i + 1) % n;
                let len = (ring[j][0] - ring[i][0]).hypot(ring[j][1] - ring[i][1]);
                let steps = (len / SEGMENT).ceil().max(1.) as usize;
                let lerp = |p: V, q: V, t: f64| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
                for k in 0..steps {
                    let (t0, t1) = (k as f64 / steps as f64, (k + 1) as f64 / steps as f64);
                    let pts = [
                        lerp(inner[i], inner[j], t0),
                        lerp(outer[i], outer[j], t0),
                        lerp(outer[i], outer[j], t1),
                        lerp(inner[i], inner[j], t1),
                    ];
                    let q: Option<Vec<P>> =
                        pts.iter().map(|p| ground(p[0], p[1]).map(|g| [p[0], p[1], g + lift])).collect();
                    let Some(q) = q else { continue };
                    let q = [q[0], q[1], q[2], q[3]];
                    let uv = q.map(|p| [p[0] as f32, p[1] as f32]);
                    windows.extend(quad(q, [swatch(swatch_i); 4], [0., 0., 1.], None));
                    window_layers.extend(quad_layers(q, uv, [0., 0., 1.], Surface::Stone));
                }
            }
        }
    }
    if gate {
        // A shed's gate: a dark leaf at the middle of the longest wall, when the eave clears it.
        let (a, b) = (ring[door_wall], ring[(door_wall + 1) % n]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let c = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
        if let Some(g) = ground(c[0], c[1]).filter(|g| len >= 6. && shape.z(c) > g + GATE.1 + 0.4) {
            let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
            let out = [b[1] - a[1], a[0] - b[0], 0.];
            let nrm = [out[0] / len, out[1] / len];
            let arched = det.is_some_and(|d| d.arched);
            // With detail the gate clears the base course.
            let gate_off = if det.is_some() { 0.05 } else { 0.04 };
            // An arched barn door (straight sides, a half-circle fan over half the width) where the
            // barn is tall enough, else the rectangular leaf.
            if arched && len >= 5. && shape.z(c) > g + ARCH.1 + 0.4 {
                let half = ARCH.0 / 2.;
                let at =
                    |t: f64, z: f64| [c[0] + dir[0] * t + nrm[0] * gate_off, c[1] + dir[1] * t + nrm[1] * gate_off, z];
                let q = [at(-half, g), at(-half, g + ARCH.1), at(half, g + ARCH.1), at(half, g)];
                windows.extend(quad(q, [swatch(SWATCH_GATE); 4], out, None));
                window_layers.extend(quad_layers(q, [[0.; 2]; 4], out, Surface::Stone));
                let centre = [c[0] + nrm[0] * gate_off, c[1] + nrm[1] * gate_off, g + ARCH.1];
                let rim = |t: f64| {
                    [
                        centre[0] + dir[0] * half * t,
                        centre[1] + dir[1] * half * t,
                        centre[2] + half * (1. - t * t).sqrt().max(0.),
                    ]
                };
                let mut prev = rim(-1.);
                for s in 1..=ARCH_SEGMENTS {
                    let next = rim(-1. + 2. * s as f64 / ARCH_SEGMENTS as f64);
                    let t = tri_outward([centre, prev, next], swatch(SWATCH_GATE), out);
                    windows.push(t);
                    window_layers.push(Corners { uv: [[0.; 2]; 3], weights: [Surface::Stone.weights(); 3] });
                    prev = next;
                }
            } else {
                let at =
                    |t: f64, z: f64| [c[0] + dir[0] * t + nrm[0] * gate_off, c[1] + dir[1] * t + nrm[1] * gate_off, z];
                let half = GATE.0 / 2.;
                let q = [at(-half, g), at(-half, g + GATE.1), at(half, g + GATE.1), at(half, g)];
                windows.extend(quad(q, [swatch(SWATCH_GATE); 4], out, None));
                window_layers.extend(quad_layers(q, [[0.; 2]; 4], out, Surface::Stone));
            }
        }
    }
    if gate && det.is_some_and(|d| d.loft) {
        // A small high window on the barn's longest wall, for haylofts.
        let (a, b) = (ring[door_wall], ring[(door_wall + 1) % n]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let c = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
        if let Some(g) = ground(c[0], c[1]) {
            let bottom = g + LOFT.1;
            if len >= 5. && shape.z(c) > bottom + LOFT.0 + 0.4 {
                let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
                let out = [b[1] - a[1], a[0] - b[0], 0.];
                let nrm = [out[0] / len, out[1] / len];
                let half = LOFT.0 / 2.;
                let frame = det.map_or(SWATCH_FRAME, |d| d.frame);
                for (w, h, lift, sw) in [(half, LOFT.1, 0., frame), (half - 0.08, LOFT.1 - 0.16, 0.08, SWATCH_GLASS)] {
                    let off = 0.03 + lift * 0.1;
                    let at = |t: f64, z: f64| [c[0] + dir[0] * t + nrm[0] * off, c[1] + dir[1] * t + nrm[1] * off, z];
                    let q = [at(-w, bottom), at(-w, bottom + h), at(w, bottom + h), at(w, bottom)];
                    windows.extend(quad(q, [swatch(sw); 4], out, None));
                    window_layers.extend(quad_layers(q, [[0.; 2]; 4], out, Surface::Stone));
                }
            }
        }
    }
    let mut roof = Vec::new();
    let mut roof_layers = Vec::new();
    // The roof's photo runs along the ridge and down the slope.
    let along = [shape.n[1], -shape.n[0]];
    let slope = (1. + shape.k * shape.k).sqrt();
    // Gabled roofs reach past the walls; the underside closes the gap in the walls' top. With detail the overhang
    // is drawn on every gabled roof, not just the near ones'.
    let eave = if shape.k > 0. && (with_windows || det.is_some()) { eaves(ring) } else { ring.to_vec() };
    if eave != ring {
        let outward = [0., 0., -1.];
        for i in 0..n {
            let j = (i + 1) % n;
            let top = |p: V| [p[0], p[1], shape.z(p)];
            let q = [top(ring[i]), top(eave[i]), top(eave[j]), top(ring[j])];
            roof.extend(quad(q, [uv_roof; 4], outward, None));
            roof_layers.extend(quad_layers(q, [[0.; 2]; 4], outward, surfaces.1));
        }
    }
    for t in triangulate(ring) {
        let tri = t.map(|i| eave[i]);
        let pieces: Vec<Vec<V>> = if shape.k > 0. {
            let d = |p: V| shape.d(p);
            vec![clip(&tri, &d, 1.), clip(&tri, &d, -1.)]
        } else {
            vec![tri.to_vec()]
        };
        for (slope_side, poly) in pieces.into_iter().enumerate().filter(|(_, p)| p.len() >= 3) {
            // A worn gabled roof's slopes have tones of their own (moss on the shaded one).
            let uv_roof = match &wear {
                Some(w) if shape.k > 0. => wear::uv(w.roofs[slope_side], 8.),
                _ => uv_roof,
            };
            for i in 1..poly.len() - 1 {
                let pos = [poly[0], poly[i], poly[i + 1]].map(|p| [p[0], p[1], shape.z(p)]);
                if let Some(face) = roof_face(pos, uv_roof) {
                    let at = |p: P| {
                        let (x, y) = (p[0] - shape.centre[0], p[1] - shape.centre[1]);
                        [(x * along[0] + y * along[1]) as f32, (shape.d([p[0], p[1]]) * slope) as f32]
                    };
                    roof_layers.push(Corners { uv: face.pos.map(at), weights: [surfaces.1.weights(); 3] });
                    roof.push(face);
                }
            }
        }
    }
    if with_windows && shape.k > 0. {
        chimney(ring, shape, uv_wall, &mut windows, &mut window_layers, det.is_some());
    }
    if let Some(d) = det {
        if with_windows && shape.k > 0. {
            roof_furniture(
                ring,
                shape,
                d,
                uv_wall,
                uv_roof,
                surfaces.1,
                &mut roof,
                &mut roof_layers,
                &mut windows,
                &mut window_layers,
            );
            verge_trim(ring, shape, &eave, d.frame, &mut windows, &mut window_layers);
            if let Some(w) = wear.as_mut() {
                worn::roof_patches(ring, &eave, shape, w, (&mut windows, &mut window_layers));
            }
        }
    }
    let (lo, hi) = bbox(ring);
    Some(Mesh {
        walls,
        roof,
        wall_layers,
        roof_layers,
        windows,
        window_layers,
        centre: [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.],
    })
}

/// Roof colours: 6 tints (rows) of 16 lightnesses (columns) from 30 to 195, then the 24 wall colours, in 16 px swatches
/// of a 16 x 16 grid.
pub const SWATCH: u32 = 16;
/// The red row is the tiles' muted red-brown: the photo's own red ([`PHOTO_TINTS`]) drew bright orange-red beside the
/// video's November tiles.
const TINTS: [[f32; 3]; 6] =
    [[1., 1., 1.], [1., 1., 0.97], [1.27, 0.91, 0.8], [1.2, 0.96, 0.78], [0.88, 1.08, 0.92], [1.08, 1.0, 0.9]];
/// The hue each tint row is matched by in the photo ([`tone`]): slate reads as a cool blue-grey from the air, drawn neutral;
/// red tiles by their red from the air.
const PHOTO_TINTS: [[f32; 3]; 6] = {
    let mut t = TINTS;
    t[SLATE_TINT] = [0.94, 0.98, 1.08];
    t[RED_TINT] = [1.4, 0.88, 0.72];
    t
};
/// The red tiles' row of [`TINTS`].
const RED_TINT: usize = 2;
const WALL_BASE: usize = 6 * 16;
/// Swatches after the wall colours: window frames and panes.
const SWATCH_FRAME: usize = WALL_BASE + 24;
const SWATCH_GLASS: usize = WALL_BASE + 25;
const SWATCH_DOOR: usize = WALL_BASE + 26;
/// Shed cladding colours (swatches after the door): dark green, grey, brown, cream, dark grey, grey-green.
const SHED_BASE: usize = WALL_BASE + 27;
/// A shed's gate leaf, after the cladding colours.
const SWATCH_GATE: usize = SHED_BASE + 6;
/// Pale stone round windows of stone houses.
const SWATCH_SURROUND: usize = SHED_BASE + 7;
/// Dark grey and dark brown window frames, after the white one ([`SWATCH_FRAME`]); the brown is the doors' too.
const SWATCH_FRAME_GREY: usize = SHED_BASE + 8;
const SWATCH_FRAME_BROWN: usize = SHED_BASE + 9;
/// Red-brick surrounds of stone houses, green and red-brown shutters (`--building-detail` only, at the top of the
/// grid so the default palette stays byte-identical; hand-edit colours must stay below them, see [`extra_swatch`]).
const SWATCH_SURROUND_RED: usize = 250;
/// Detail swatches: the damp dark base course of stone walls, the concrete one of the others, and paving.
const SWATCH_BASE_STONE: usize = 253;
const SWATCH_BASE_CONCRETE: usize = 254;
const SWATCH_PAVING: usize = 255;
/// The base course: height over the ground, projection from the wall, metres.
const BASE_COURSE: (f64, f64) = (0.65, 0.025);
/// The paved apron round a house, metres wide, and its lift over the ground.
const APRON: (f64, f64) = (0.9, 0.03);
/// The darker gravel fringe outside the apron, metres wide.
const APRON_FRINGE: f64 = 0.6;
/// Gutter and downpipe: gutter drop under the eave, projection from the wall, downpipe width.
const GUTTER: (f64, f64) = (0.12, 0.13);
const PIPE: f64 = 0.09;
const SWATCH_SHUTTER_GREEN: usize = 251;
const SWATCH_SHUTTER_RED: usize = 252;
/// How far the brick reaches past a window frame on each side (m).
const SURROUND: f64 = 0.18;
/// Swatches for the colours hand edits ask for (`Set::extra`), after the fixed ones.
const EXTRA_BASE: usize = SHED_BASE + 10;
/// A hand edit's terracotta roof: the tiles' muted red-brown, about the photo-classed red roofs' own swatch. A roof
/// draws at about twice its swatch: 158, 82, 58 drew 238, 171, 138 (bright orange), 108, 60, 48 drew 215, 139, 123 and
/// 84, 48, 38 drew 184, 118, 102, where the video's sunlit tiles are 164, 102, 88 (Theux 6.3 km).
const TERRACOTTA: [u8; 3] = [64, 43, 37];
/// A shed's gate: width and height (m).
const GATE: (f64, f64) = (3.6, 3.2);
/// An arched barn door: width and straight-side height (m), the half circle over half the width; segments of the fan.
const ARCH: (f64, f64) = (3.2, 2.4);
const ARCH_SEGMENTS: usize = 6;
/// A barn's loft window: width, and height of its bottom over the ground (m).
const LOFT: (f64, f64) = (0.6, 2.2);
/// A dormer's front width and height, its length back upslope (m).
const DORMER: (f64, f64, f64) = (1.1, 1.3, 1.0);
/// A roof window's width along the ridge and length down the slope (m).
const VELUX: (f64, f64) = (0.9, 1.2);
/// Verge trim: a bargeboard's drop under the rake and reach out of the gable, a fascia's drop under the eave (m).
const BARGE: (f64, f64) = (0.14, 0.04);
const FASCIA: f64 = 0.18;
const SHEDS: [[u8; 3]; 6] = [[52, 58, 54], [78, 80, 80], [64, 50, 40], [124, 120, 108], [54, 56, 58], [66, 72, 68]];
/// Their cumulative shares of 256: muted green 10 %, grey 35 %, brown 8 %, cream 12 %, dark grey 25 %, grey-green 10 %.
const SHED_SHARES: [u32; 6] = [26, 115, 136, 166, 230, 256];
/// Roof swatch columns (lightness 30 + 11 per column) of houses' slate and sheds' fibre-cement; the render comes out
/// about 2.2 times the swatch under the stage's light, the video's slate is luma 45-75.
const SLATE_COLUMN: usize = 0;
/// The cool grey-blue tint row of [`TINTS`] slate uses.
const SLATE_TINT: usize = 1;
const CEMENT_COLUMN: usize = 0;
/// Wall colours (indices of [`WALLS`]) that are rendered or painted plaster, not stone: the photo is stretched [`RENDER_GRAIN`] times.
const RENDER: [usize; 5] = [9, 12, 18, 19, 23];
const RENDER_GRAIN: f32 = 0.04;
/// The stone colours are this much darker than their entries (the render's luma against our reference, AC Crequy 2025's
/// houses, under `--clouds heavy`: stone 70-75 at 0.48, Crequy's walls and roofs 60-76, so 0.6 for the schist's texture).
const STONE_GAIN: f32 = 0.6;
/// Rendered or painted walls: the render's pale colours are this much darker.
const RENDER_GAIN: f32 = 0.9;
/// A roof's eaves reach this far (m) past the walls.
const EAVE: f64 = 0.3;
/// A chimney's side, its rise over the ridge and the ridge's least length for one (m).
const CHIMNEY: (f64, f64, f64) = (0.55, 0.9, 6.);
/// A door's width and height (m).
const DOOR: (f64, f64) = (1.0, 2.1);
/// A sill's length, thickness and reach out of the wall (m).
const SILL_BOX: (f64, f64, f64) = (1.25, 0.1, 0.08);
/// Windows on houses: one row per floor, a pane every 3 m; frame width and height, sill height, floor height, metres.
const WINDOW_PITCH: f64 = 3.;
const FRAME: (f64, f64) = (1., 1.4);
const SILL: f64 = 0.9;
const FLOOR: f64 = 2.8;
/// Rows of windows a house wall carries at most (a cottage's attic is in its roof; the ground falling away under a wall adds
/// no storeys), and the share of upper windows left out.
const MAX_ROWS: usize = 2;
/// The windows start at the mean ground only where the wall above it is at least this high (m); lower, they start at the local
/// ground, so a road-facing wall on a slope never ends up without windows.
const PLINTH_WALL: f64 = 4.0;
/// A house's roof, fitted at a pitch under [`PITCH_KEEP`] (slope, tangent), is a shallow one and stays; steeper ones, down to
/// the fit's own, go to [`PITCH_HOUSE`] (about 42 degrees: Ardennes slate) with the ridge where it is, the eave following,
/// but never under [`EAVE_FLOOR`] over the highest ground.
const PITCH_KEEP: f64 = 0.3;
const PITCH_HOUSE: f64 = 0.9;
const EAVE_FLOOR: f64 = 3.0;
const BLANK_BAY: f64 = 0.15;
/// Metres over the fitted roof from which a return is not the roof's (a crown, a chimney) and the fit is redone without it.
const LIFTED: f64 = 1.0;
/// A default (untagged, few returns) house's wall height over its mean ground (m).
const DEFAULT_WALL: f64 = 5.0;

fn lightness(column: usize) -> f32 {
    30. + column as f32 * 11.
}

/// Wall colours: mostly the Ardennes' grey-brown schist and sandstone, a few rendered or brick; one light render.
const WALLS: [[u8; 3]; 24] = [
    [128, 122, 112],
    [112, 106, 98],
    [140, 134, 124],
    [98, 94, 88],
    [122, 114, 104],
    [108, 100, 92],
    [138, 128, 114],
    [104, 98, 90],
    [92, 88, 82],
    [190, 180, 160],
    [116, 108, 96],
    [108, 104, 100],
    [150, 140, 128],
    [128, 118, 104],
    [116, 108, 96],
    // Brick: the Ardennes' dark red-brown, R/G 1.3 as Street View's (Chevron 8.78 km: 154, 118, 99); 140, 82, 66 drew
    // orange-pink, 106, 60, 50 a saturated red (R/G 1.7).
    [90, 68, 58],
    [120, 112, 100],
    [135, 128, 116],
    [150, 150, 146],
    [170, 168, 162],
    [152, 150, 140],
    [114, 106, 98],
    [126, 118, 106],
    [142, 142, 138],
];

/// The palette image: width, height, RGBA.
pub fn palette() -> (u32, u32, Vec<u8>) {
    palette_with(&[])
}

/// The palette image with `extra` (a set's [`Set::extra`]) in the swatches after the fixed ones.
pub fn palette_with(extra: &[[u8; 3]]) -> (u32, u32, Vec<u8>) {
    let side = 16 * SWATCH;
    let mut rgba = vec![255u8; (side * side * 4) as usize];
    for i in 0..256usize {
        let c = if i < WALL_BASE {
            TINTS[i / 16].map(|t| (lightness(i % 16) * t).clamp(0., 255.) as u8)
        } else if i < WALL_BASE + WALLS.len() {
            let k = i - WALL_BASE;
            if RENDER.contains(&k) {
                WALLS[k].map(|v| (f32::from(v) * RENDER_GAIN) as u8)
            } else {
                WALLS[k].map(|v| (f32::from(v) * STONE_GAIN) as u8)
            }
        } else if i == SWATCH_FRAME {
            [190, 190, 184]
        } else if i == SWATCH_GLASS {
            [44, 44, 42]
        } else if i == SWATCH_DOOR {
            [58, 44, 34]
        } else if i >= SHED_BASE && i < SHED_BASE + SHEDS.len() {
            SHEDS[i - SHED_BASE]
        } else if i == SWATCH_GATE {
            [46, 48, 50]
        } else if i == SWATCH_SURROUND {
            [140u8, 134, 124].map(|v| (f32::from(v) * STONE_GAIN) as u8)
        } else if i == SWATCH_FRAME_GREY {
            [58, 60, 62]
        } else if i == SWATCH_FRAME_BROWN {
            [64, 48, 36]
        } else if i >= EXTRA_BASE && i - EXTRA_BASE < extra.len() {
            extra[i - EXTRA_BASE]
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

/// The detail swatches' colours: red-brick surrounds, green ground-floor shutters on brick and render houses,
/// red-brown ones on red-surround stone houses (muted: the render roughly doubles the albedo under our light).
const DETAIL_SWATCHES: [(usize, [u8; 3]); 15] = [
    // Schist walls: the warm cast out (the grade turned their light mortar pink-mauve), green-grey instead.
    (WALL_BASE + 3, [58, 57, 53]),
    (WALL_BASE + 7, [61, 59, 55]),
    (WALL_BASE + 8, [54, 54, 50]),
    (WALL_BASE + 11, [64, 63, 60]),
    (WALL_BASE + 21, [66, 64, 59]),
    // November cladding: the grey sheds' blue-grey cast out (warm grey, brown-grey, olive-grey).
    (SHED_BASE + 1, [74, 73, 67]),
    (SHED_BASE + 4, [50, 50, 47]),
    (SHED_BASE + 5, [64, 68, 60]),
    (SWATCH_BASE_STONE, [46, 44, 40]),
    (SWATCH_BASE_CONCRETE, [84, 82, 76]),
    (SWATCH_PAVING, [50, 48, 43]),
    (SWATCH_SURROUND_RED, [84, 60, 50]),
    (SWATCH_SHUTTER_GREEN, [64, 74, 60]),
    (SWATCH_SHUTTER_RED, [96, 60, 52]),
    // Window glass: darker, with a cold sky tint.
    (SWATCH_GLASS, [26, 29, 33]),
];

/// The palette image with the `--building-detail` swatches filled in (over `extra`); without the flag the build
/// uses [`palette_with`], so the default stage stays byte-identical.
pub fn palette_with_detail(extra: &[[u8; 3]]) -> (u32, u32, Vec<u8>) {
    palette_with_tones(extra, &Tones::default())
}

/// [`palette_with_detail`] with the wear tones of a set ([`Set::tones`]) painted in.
pub fn palette_with_tones(extra: &[[u8; 3]], tones: &Tones) -> (u32, u32, Vec<u8>) {
    let (w, h, mut rgba) = palette_with(extra);
    let side = 16 * SWATCH;
    for &(i, c) in &DETAIL_SWATCHES {
        let (x0, y0) = ((i % 16) as u32 * SWATCH, (i / 16) as u32 * SWATCH);
        for y in y0..y0 + SWATCH {
            for x in x0..x0 + SWATCH {
                let o = ((y * side + x) * 4) as usize;
                rgba[o..o + 3].copy_from_slice(&c);
            }
        }
    }
    wear::paint(tones, &mut rgba, side as usize);
    (w, h, rgba)
}

/// A roof colour from the imagery's mean: its lightness times `gain` (the photo is sunlit) and the nearest tint of the
/// colour with half its chroma (slate and tile are duller than the sky their sheen picks up); slate if none.
fn tone(colour: Option<[u8; 3]>, gain: f32) -> usize {
    let c = colour.unwrap_or([70, 72, 78]).map(f32::from);
    let luma = (0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]).max(1.);
    let ratio = c.map(|v| 1. + (v / luma - 1.) * 0.5);
    let tint = (0..TINTS.len())
        .min_by(|&a, &b| {
            let d = |t: usize| (0..3).map(|k| (PHOTO_TINTS[t][k] - ratio[k]).powi(2)).sum::<f32>();
            d(a).total_cmp(&d(b))
        })
        .unwrap_or(0);
    let column = (((luma * gain - 30.) / 11.).round().clamp(0., 15.)) as usize;
    tint * 16 + column
}

/// The buildings made: drawn and colliding triangles in the stage frame (collision material left `None`).
#[derive(Default)]
pub struct Set {
    pub drawn: Vec<Triangle>,
    /// The layer coordinates and weights of each of `drawn`.
    pub layers: Vec<Corners>,
    /// Rendered houses and boarded sheds, for the second buildings material; empty without the surf pack.
    pub drawn2: Vec<Triangle>,
    /// The layer coordinates and weights of each of `drawn2`.
    pub layers2: Vec<Corners>,
    pub collision: Vec<Triangle>,
    pub footprints: Vec<Vec<V>>,
    /// The footprints of the houses among them (not sheds, barns or halls): a trimmed hedge stands by a house.
    pub dwellings: Vec<Vec<V>>,
    pub osm: usize,
    pub lidar_only: usize,
    pub dropped_near_road: usize,
    /// The ids of those footprints (OSM ids), with their distance past the road's half width (m).
    pub dropped_ids: Vec<(i64, f64)>,
    pub no_ground: usize,
    pub gabled: usize,
    pub flat: usize,
    pub defaulted: usize,
    pub colliding: usize,
    /// Median of (class 2 ground minus the stage's ground) over the buildings with ground points, metres.
    pub ground_offset: f64,
    /// `--building-detail` was on: facades by style with dormers and arches (see [`palette_with_detail`]).
    pub detail: bool,
    /// Colours hand edits asked for, in the palette's swatches from [`EXTRA_BASE`] (see [`palette_with`]).
    pub extra: Vec<[u8; 3]>,
    /// The wear tones of the detail look (drifted wall and roof colours, worn paint), painted by [`palette_with_tones`].
    pub tones: Tones,
    /// Of `tones`, the hand colours' (the first ones).
    pub hand_tones: usize,
}

pub struct Context<'a> {
    pub line: &'a Line,
    /// The paved edge's distance from each of `line`'s points (m).
    pub half: &'a [f64],
    pub ground: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync),
    /// Mean imagery colour inside a ring, `None` where there is none.
    pub colour: &'a dyn Fn(&[V]) -> Option<[u8; 3]>,
    /// Hand-edited looks by footprint id (`edits::apply_buildings`); empty for none.
    pub styles: &'a HashMap<i64, ed::Style>,
    /// `--building-detail`: facades by style with arched barn doors, dormers, shutters and verge trim;
    /// off is the old look, byte for byte.
    pub detail: bool,
    /// The surf pack is on: rendered walls and boarded sheds get their own photos on a second material.
    pub surf: bool,
}

fn extra_swatch(extra: &mut Vec<[u8; 3]>, c: [u8; 3]) -> [f32; 2] {
    let i = extra.iter().position(|&x| x == c).unwrap_or_else(|| {
        extra.push(c);
        extra.len() - 1
    });
    debug_assert!(EXTRA_BASE + i < wear::BASE, "hand colours reach the detail swatches");
    swatch((EXTRA_BASE + i).min(255))
}

/// A house's gabled roof at the Ardennes pitch, the ridge unchanged (see [`PITCH_HOUSE`]).
fn steepen(shape: Shape, ring: &[V], ground: &dyn Fn(f64, f64) -> Option<f64>) -> Shape {
    let reach = ring.iter().map(|p| shape.d(*p).abs()).fold(0., f64::max);
    if shape.k < PITCH_KEEP || reach < 1. {
        return shape;
    }
    let g_max = ring.iter().filter_map(|p| ground(p[0], p[1])).fold(f64::MIN, f64::max);
    let k = PITCH_HOUSE.min((shape.top - g_max - EAVE_FLOOR) / reach).max(shape.k);
    Shape { k, ..shape }
}

/// The roof of `shape` over `ring` with a hand-edited eave height and pitch (the ridge keeps its place; a flat roof gets its
/// ridge along the long side).
fn restyle(shape: Shape, ring: &[V], ground: &dyn Fn(f64, f64) -> Option<f64>, s: &ed::Style) -> Shape {
    let g_max = ring.iter().filter_map(|p| ground(p[0], p[1])).fold(f64::MIN, f64::max);
    let reach = |sh: &Shape| ring.iter().map(|p| sh.d(*p).abs()).fold(0., f64::max);
    let eave = match (s.eave, s.storeys) {
        (Some(e), _) => g_max + e,
        (None, Some(n)) => g_max + n * FLOOR,
        _ => shape.top - shape.k * reach(&shape),
    };
    let mut out = shape;
    if let Some(p) = s.pitch {
        out.k = p.clamp(0., 70.).to_radians().tan();
        if out.k > 0. && shape.k == 0. {
            if let Some((c, u, _)) = min_rect(ring) {
                out = Shape { centre: c, n: [-u[1], u[0]], c: 0., ..out };
            }
        }
    }
    out.top = eave + out.k * reach(&out);
    out
}

type Look = (usize, bool, [f32; 2], [f32; 2], (Surface, Surface));

/// A hand colour is the wall as seen (sampled from the video or Street View); the swatch is its albedo at this share, the
/// pre-darkening the built-in swatches have: the render draws a wall about twice its swatch, and a shed written #5a4330
/// (90, 67, 48) drew a pale tan [169, 139, 116] (Chevron s12920 L, zz-chevron25).
const SEEN_ALBEDO: f32 = 0.5;

/// The swatch colour of a hand colour `c` seen in a photo ([`SEEN_ALBEDO`]).
fn albedo(c: [u8; 3]) -> [u8; 3] {
    c.map(|v| (f32::from(v) * SEEN_ALBEDO).round() as u8)
}

/// The wall pick, house flag, wall and roof swatches and surfaces with a hand-edited style's choices in place of `base`'s.
fn styled(s: &ed::Style, base: Look, extra: &mut Vec<[u8; 3]>) -> Look {
    let (mut wall, mut house, mut uv_wall, mut uv_roof, mut surfaces) = base;
    let rgb = s.rgb().map(albedo);
    match s.walls {
        Some(ed::Walls::Stone) => {
            if RENDER.contains(&wall) || wall == 15 {
                wall = 0;
            }
            (house, uv_wall, surfaces.0) = (true, swatch(WALL_BASE + wall), Surface::Stone);
        }
        Some(ed::Walls::Render) => {
            wall = RENDER[0];
            (house, uv_wall, surfaces.0) = (true, extra_swatch(extra, rgb.unwrap_or([200, 190, 170])), Surface::Stone);
        }
        Some(ed::Walls::Brick) => {
            wall = 15;
            let uv = rgb.map_or_else(|| swatch(WALL_BASE + 15), |c| extra_swatch(extra, c));
            (house, uv_wall, surfaces.0) = (true, uv, Surface::Brick);
        }
        Some(ed::Walls::Cladding) => {
            (house, uv_wall, surfaces.0) = (false, extra_swatch(extra, rgb.unwrap_or([70, 80, 70])), Surface::Metal);
        }
        None => {
            // A colour alone tints the building's own walls: brick, render or a shed's cladding; stone keeps its colours.
            let own =
                surfaces.0 == Surface::Brick || !house || (surfaces.0 == Surface::Stone && RENDER.contains(&wall));
            if let Some(c) = rgb.filter(|_| own) {
                uv_wall = extra_swatch(extra, c);
            }
        }
    }
    match s.roof {
        Some(ed::Roof::Slate) => (uv_roof, surfaces.1) = (swatch(SLATE_TINT * 16 + SLATE_COLUMN), Surface::Slate),
        Some(ed::Roof::Terracotta) => (uv_roof, surfaces.1) = (extra_swatch(extra, TERRACOTTA), Surface::Slate),
        Some(ed::Roof::FibreCement) => (uv_roof, surfaces.1) = (swatch(CEMENT_COLUMN), Surface::Metal),
        Some(ed::Roof::Metal) => (uv_roof, surfaces.1) = (swatch(SHED_BASE + 1), Surface::Metal),
        None => {}
    }
    (wall, house, uv_wall, uv_roof, surfaces)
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
        // Returns standing over the fitted roof (a tree's crown on it, a chimney) lift a plain fit: drop them and fit again.
        let kept: Vec<P> = roof.iter().copied().filter(|p| p[2] <= shape.z([p[0], p[1]]) + LIFTED).collect();
        if kept.len() < roof.len() && kept.len() >= 6 && kept.len() as f64 >= 0.15 * area {
            shape = fit(&f.ring, &kept, centre, u);
        }
        // Eaves at least 2.4 m over the highest ground at the walls.
        let eave = shape.top - shape.k * f.ring.iter().map(|p| shape.d(*p).abs()).fold(0., f64::max);
        if eave < g_max + 2.4 {
            shape.top += g_max + 2.4 - eave;
        }
        return (shape, false);
    }
    // Too few returns: tags, else a house-sized default.
    let wall = f.height.map(|h| (h - 2.5).max(2.4)).or(f.levels.map(|l| l * 2.8)).unwrap_or(if area < 60. {
        3.
    } else {
        DEFAULT_WALL
    });
    let (_, _, half) = min_rect(&f.ring).unwrap_or((centre, u, [1., 1.]));
    let gabled = f.roof_shape.as_deref().map_or(area >= 30. && half[0] >= 1.2 * half[1], |s| s == "gabled");
    let n = [-u[1], u[0]];
    let k = if gabled { 0.6 } else { 0. };
    (Shape { centre, n, c: 0., k, top: g_mean + wall + k * half[1] }, true)
}

/// The set from the footprints: heights and roofs from `cloud`, clearance from the road, colour from the imagery.
pub fn make(footprints: &[Footprint], cloud: &Cloud, ctx: &Context) -> Set {
    let line2d: Vec<V> = ctx.line.points.iter().map(|p| [p[0], p[1]]).collect();
    let mut set = Set { detail: ctx.detail, ..Default::default() };
    let mut offsets = Vec::new();
    let mut palette = (0, palette_with_detail(&[]).2);
    // The hand colours take the first tones, one each, exact: the palette holds `wear::CAPACITY` and a full one gives the
    // nearest there is, so a late hand colour drew another building's (Theux s4695: zz-theux09's brown brick #5a443b drew
    // grey [49, 52, 54], 148 of 148 tones taken on a 0.35 km piece). Sorted: the same build gives the same palette.
    if ctx.detail {
        let hand: std::collections::BTreeSet<[u8; 3]> =
            ctx.styles.values().filter_map(|s| s.rgb()).map(albedo).collect();
        hand.into_iter().for_each(|c| _ = set.tones.index(c));
        set.hand_tones = set.tones.colours.len();
    }
    for f in footprints {
        // The road's edge: any ring point (every 2 m) nearer than the width's half plus the clearance drops it.
        let n = f.ring.len();
        let near = |p: V| {
            let (mut best, mut half) = (f64::MAX, 2.25);
            for (i, q) in ctx.line.points.iter().enumerate() {
                let d = (q[0] - p[0]).hypot(q[1] - p[1]);
                if d < best {
                    (best, half) = (d, ctx.half.get(i).copied().unwrap_or(ctx.line.width[i] / 2.));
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
        // A hand-styled building stays: someone placed it against the video.
        if nearest.0 - nearest.1 < CLEARANCE && !ctx.styles.contains_key(&f.id) {
            set.dropped_near_road += 1;
            set.dropped_ids.push((f.id, nearest.0 - nearest.1));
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
        let style = ctx.styles.get(&f.id);
        let shape = style.filter(|s| s.eave.is_some() || s.storeys.is_some() || s.pitch.is_some()).map_or_else(
            || if is_shed(f) { shape } else { steepen(shape, &f.ring, ctx.ground) },
            |s| restyle(shape, &f.ring, ctx.ground, s),
        );
        let mut wall = (f.id.unsigned_abs().wrapping_mul(2_654_435_761) >> 8) as usize % WALLS.len();
        // The imagery is sunlit and sky-tinted, so it does not choose the colour: slate for houses, fibre-cement for
        // sheds, and sheds' cladding from a hash of the id (green, grey, brown, cream).
        let house = !is_shed(f) || (f.from_lidar && shape.k > 0. && (40.0..=350.).contains(&area(&f.ring)));
        let pick = (f.id.unsigned_abs().wrapping_mul(40_503) >> 4) as u32 % 256;
        let mut shed_wall = SHED_SHARES.iter().position(|&s| pick < s).unwrap_or(0);
        let colour = (ctx.colour)(&f.ring);
        let tile = house && colour.is_some_and(|c| f32::from(c[0]) > 1.3 * f32::from(c[2]).max(1.) && c[0] > 90);
        // The detail style from the OSM tag, size, roof and eave height; hand edits still win below.
        let det = ctx.detail.then(|| {
            let cen = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
            let reach = f.ring.iter().map(|p| shape.d(*p).abs()).fold(0., f64::max);
            let g_c = (ctx.ground)(cen[0], cen[1]).unwrap_or(shape.top - shape.k * reach - 4.);
            Detail::pick(f, house, tile, shape.k, shape.top - shape.k * reach - g_c, pick)
        });
        let slate_hung = det.as_ref().is_some_and(|d| d.facade == Facade::SlateHung);
        // The detail style's wall colour and cladding replace the hash's before the swatch is taken (they used to set
        // the photo but not the colour).
        if let Some(d) = &det {
            if house {
                if d.facade != Facade::SlateHung {
                    wall = d.wall;
                }
            } else if let Some(s) = d.shed_wall {
                shed_wall = s;
            }
        }
        let uv_wall = if slate_hung {
            swatch(SLATE_TINT * 16 + 2)
        } else if house {
            swatch(WALL_BASE + wall)
        } else {
            swatch(SHED_BASE + shed_wall)
        };
        let roof_swatch = if tile {
            tone(colour, 0.4)
        } else if house {
            SLATE_TINT * 16 + SLATE_COLUMN
        } else {
            CEMENT_COLUMN
        };
        let uv_roof = swatch(roof_swatch);
        let surfaces = if !house {
            (Surface::Metal, Surface::Metal)
        } else if slate_hung {
            (Surface::Slate, Surface::Slate)
        } else if wall == 15 {
            (Surface::Brick, Surface::Slate)
        } else {
            (Surface::Stone, Surface::Slate)
        };
        let (wall, house, uv_wall, uv_roof, surfaces) = match style {
            Some(s) => styled(s, (wall, house, uv_wall, uv_roof, surfaces), &mut set.extra),
            None => (wall, house, uv_wall, uv_roof, surfaces),
        };
        // With the surf pack, rendered walls and boarded sheds take their own photos on the second material:
        // plastered houses and cream sheds render, brown sheds and styled cladding board.
        let surfaces = if ctx.surf {
            let plastered = house && surfaces.0 == Surface::Stone && RENDER.contains(&wall);
            let boards =
                !house && shed_wall == 2 || style.is_some_and(|s| matches!(s.walls, Some(ed::Walls::Cladding)));
            if plastered || (!house && shed_wall == 3) {
                (Surface::Render, surfaces.1)
            } else if boards {
                (Surface::Timber, surfaces.1)
            } else {
                surfaces
            }
        } else {
            surfaces
        };
        let close = nearest.0 <= WINDOWS_WITHIN;
        // With detail, LiDAR-only sheds get gates too (arched for barns).
        let gate = !house && (!f.from_lidar || ctx.detail);
        // Two stone houses in five have pale stone round their windows.
        let brick = surfaces.0 == Surface::Stone && !RENDER.contains(&wall) && pick / 3 % 5 < 2;
        // Frames: white in half of the houses, dark grey in three in ten, dark brown the rest.
        let frame = match pick / 15 % 10 {
            0..=4 => SWATCH_FRAME,
            5..=7 => SWATCH_FRAME_GREY,
            _ => SWATCH_FRAME_BROWN,
        };
        let grain = if RENDER.contains(&wall) && surfaces.0 == Surface::Stone { RENDER_GRAIN } else { 1. };
        // Wear: tones drifting from house to house and facade to facade, worn paint, streaks, moss and patches on the roof.
        if palette.0 != set.extra.len() {
            palette = (set.extra.len(), palette_with_detail(&set.extra).2);
        }
        // A wall in a hand colour (its own swatch, not a stone wall the colour left alone) takes that colour's tone.
        let hand = style
            .and_then(ed::Style::rgb)
            .and_then(|c| set.extra.iter().position(|&x| x == albedo(c)))
            .is_some_and(|i| swatch((EXTRA_BASE + i).min(255)) == uv_wall);
        let mut wear = ctx
            .detail
            .then(|| worn::Wear::new(&mut set.tones, &palette.1, f.id, f.ring.len(), uv_wall, uv_roof, &shape, hand));
        let Some(mut m) = mesh(
            &f.ring,
            &shape,
            ctx.ground,
            uv_wall,
            uv_roof,
            surfaces,
            house && close,
            gate && close,
            brick && close,
            frame,
            grain,
            det.as_ref(),
            ctx.detail && house && close && nearest.0 - nearest.1 > 2.2,
            wear.as_mut(),
        ) else {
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
        // An old roof's ridge sags, in the drawn copy only (the collision above is the straight one).
        if ctx.detail {
            if let Some(sag) = worn::Sag::new(&f.ring, &shape, wear::id_seed(f.id), !house) {
                for list in [&mut m.walls, &mut m.roof, &mut m.windows] {
                    sag.apply(list);
                }
            }
        }
        // Rendered and boarded walls go on the second buildings material (empty without the surf pack).
        let (drawn, layers) = if second_material(surfaces.0) {
            (&mut set.drawn2, &mut set.layers2)
        } else {
            (&mut set.drawn, &mut set.layers)
        };
        drawn.extend(m.walls.iter().chain(&m.roof).copied());
        drawn.extend(m.windows.iter().copied());
        layers.extend(m.wall_layers.iter().chain(&m.roof_layers).chain(&m.window_layers).copied());
        set.footprints.push(f.ring.clone());
        if !is_shed(f) && area(&f.ring) >= DWELLING_AREA {
            set.dwellings.push(f.ring.clone());
        }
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
        Footprint { id: 5, ring, levels: None, height: None, roof_shape: None, class: None, from_lidar: false }
    }

    fn tagged(ring: Vec<V>, class: &str) -> Footprint {
        Footprint { class: Some(class.into()), ..footprint(ring) }
    }

    /// A gabled house shape over `ring`: ridge along the long side, 0.4 slope, top 308 over ground 300.
    fn house_shape() -> Shape {
        Shape { centre: [1010., 2005.], n: [0., 1.], c: 0., k: 0.4, top: 308. }
    }

    #[test]
    fn a_ridge_over_the_long_axis_is_found_and_the_walls_follow_the_roof() {
        let f = footprint(rect(1000., 2000., 20., 10.));
        let ground = |_: f64, _: f64| Some(300.);
        let line = Line::new((0..=20).map(|i| [1000. + f64::from(i), 1900., 0.]).collect(), vec![4.5; 21]);
        let ctx = Context {
            line: &line,
            half: &[],
            ground: &ground,
            colour: &|_| None,
            styles: &HashMap::new(),
            surf: false,
            detail: false,
        };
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
        let m = mesh(
            &f.ring,
            &shape,
            &ctx.ground,
            [0.1, 0.1],
            [0.2, 0.2],
            (Surface::Stone, Surface::Slate),
            false,
            false,
            false,
            SWATCH_FRAME,
            1.,
            None,
            false,
            None,
        )
        .unwrap();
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
        // Close up the roof reaches past the walls, a chimney stands on the ridge and a door and sills are added.
        let near = mesh(
            &f.ring,
            &shape,
            &ctx.ground,
            [0.1, 0.1],
            [0.2, 0.2],
            (Surface::Stone, Surface::Slate),
            true,
            false,
            true,
            SWATCH_FRAME,
            1.,
            None,
            false,
            None,
        )
        .unwrap();
        let reach = |m: &Mesh| m.roof.iter().flat_map(|t| t.pos).map(|p| p[1].abs()).fold(0., f64::max);
        assert!((reach(&near) - reach(&m) - EAVE).abs() < 0.05, "{} {}", reach(&near), reach(&m));
        assert!(near.roof.len() > m.roof.len());
        let top = near.windows.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MIN, f64::max);
        assert!((top - (308. + CHIMNEY.1)).abs() < 0.1, "{top}");
        assert!(near.windows.iter().flat_map(|t| t.pos).any(|p| p[2] < 300.1 && p[2] > 299.9));
    }

    #[test]
    fn sheds_and_houses_are_told_apart_by_tag_then_size() {
        let with = |class: Option<&str>, w: f64| Footprint {
            class: class.map(str::to_owned),
            ..footprint(rect(0., 0., w, 8.))
        };
        assert!(is_shed(&with(Some("farm_auxiliary"), 10.)));
        assert!(!is_shed(&with(Some("house"), 40.)));
        assert!(!is_shed(&with(None, 12.)));
        assert!(is_shed(&with(None, 2.)));
        assert!(is_shed(&with(None, 50.)));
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
    fn hand_colours_take_the_first_tones_exact_before_the_generated_houses() {
        let ground = |_: f64, _: f64| Some(100.);
        let line = Line::new((0..=400).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.5; 401]);
        // Three hundred generated houses first (their drifted tones), then the hand one, in a colour drifts never make.
        let mut all: Vec<Footprint> = (0..300)
            .map(|k| {
                let at = rect(f64::from(k % 75) * 5., 20. + f64::from(k / 75) * 8., 4., 4.);
                Footprint { id: 100 + i64::from(k), ..footprint(at) }
            })
            .collect();
        all.push(footprint(rect(30., 60., 10., 6.)));
        let seen = [0x5a, 0x43, 0x30];
        let style =
            ed::Style { walls: Some(ed::Walls::Cladding), colour: Some("#5a4330".into()), ..ed::Style::default() };
        let styles = HashMap::from([(5, style)]);
        let ctx = Context {
            line: &line,
            half: &[],
            ground: &ground,
            colour: &|_| None,
            styles: &styles,
            surf: false,
            detail: true,
        };
        let set = make(&all, &Cloud::default(), &ctx);
        assert!(set.tones.colours.len() > 20);
        assert_eq!((set.hand_tones, set.tones.colours[0]), (1, albedo(seen)));
        // Its walls draw that tone, no drifted copy of it was asked for.
        assert!(set.drawn.iter().any(|t| t.uv[0] == wear::uv(0, 8.)));
        let near = |c: &[u8; 3]| (0..3).all(|k| (i32::from(c[k]) - i32::from(albedo(seen)[k])).abs() <= 4);
        assert_eq!(set.tones.colours.iter().filter(|c| near(c)).count(), 1);
    }

    #[test]
    fn a_hand_style_sets_the_eave_the_pitch_and_the_colours() {
        let ground = |_: f64, _: f64| Some(100.);
        let line = Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.5; 101]);
        let f = footprint(rect(30., 20., 10., 6.));
        let top = |styles: &HashMap<i64, ed::Style>| {
            let ctx = Context {
                line: &line,
                half: &[],
                ground: &ground,
                colour: &|_| None,
                styles,
                surf: false,
                detail: false,
            };
            let set = make(std::slice::from_ref(&f), &Cloud::default(), &ctx);
            let z = set.drawn.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MIN, f64::max);
            (z, set)
        };
        let (plain, base) = top(&HashMap::new());
        assert!(base.extra.is_empty());
        let style = ed::Style {
            eave: Some(6.),
            roof: Some(ed::Roof::Terracotta),
            pitch: Some(45.),
            walls: Some(ed::Walls::Cladding),
            colour: Some("#304050".into()),
            ..ed::Style::default()
        };
        let (styled, set) = top(&HashMap::from([(5, style.clone())]));
        // 6 m eaves over the ground, a 45 degree roof over half the 6 m width (the ridge runs along the long side), the
        // chimney's rise left out: the ridge is near 100 + 6 + 3 = 109.
        assert!(styled > plain && (styled - 109.).abs() < 1.5, "{plain} {styled}");
        assert_eq!(set.extra, [albedo([0x30, 0x40, 0x50]), TERRACOTTA]);
        let (_, _, rgba) = palette_with(&set.extra);
        let at = |i: usize| {
            let o = ((((i / 16) as u32 * SWATCH) * 16 * SWATCH + (i % 16) as u32 * SWATCH) * 4) as usize;
            [rgba[o], rgba[o + 1], rgba[o + 2]]
        };
        assert_eq!(at(EXTRA_BASE), [0x18, 0x20, 0x28]);
        assert_eq!(palette().2, palette_with(&[]).2);
        // Storeys: three floors of 2.8 m.
        let by_storeys = ed::Style { storeys: Some(3.), pitch: Some(0.), ..ed::Style::default() };
        let (flat, _) = top(&HashMap::from([(5, by_storeys)]));
        assert!((flat - 108.4).abs() < 0.5, "{flat}");
    }

    #[test]
    fn a_seen_colour_alone_tints_brick_render_and_sheds_at_half_but_not_stone() {
        let colour = ed::Style { colour: Some("#6b3a2e".into()), ..ed::Style::default() };
        let roof = swatch(SLATE_TINT * 16 + SLATE_COLUMN);
        let look = |wall: usize, house: bool, surface: Surface| {
            let mut extra = Vec::new();
            let base = (wall, house, swatch(WALL_BASE + wall), roof, (surface, Surface::Slate));
            (styled(&colour, base, &mut extra).2, extra)
        };
        for (wall, house, surface) in
            [(15, true, Surface::Brick), (RENDER[0], true, Surface::Stone), (0, false, Surface::Metal)]
        {
            // The seen colour, halved to the albedo.
            assert_eq!(look(wall, house, surface), (swatch(EXTRA_BASE), vec![[54, 29, 23]]));
        }
        assert_eq!(look(0, true, Surface::Stone), (swatch(WALL_BASE), vec![]));
    }

    #[test]
    fn a_flat_roof_stays_flat_and_footprints_beside_the_road_are_dropped() {
        let ground = |_: f64, _: f64| Some(100.);
        let line = Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.5; 101]);
        let ctx = Context {
            line: &line,
            half: &[],
            ground: &ground,
            colour: &|_| Some([200, 60, 40]),
            styles: &HashMap::new(),
            surf: false,
            detail: false,
        };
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
        assert_eq!(tone(Some([200, 60, 40]), 0.4) / 16, 2);
        let slate = tone(Some([93, 106, 122]), 0.4);
        assert_eq!(slate / 16, 1);
        assert!(lightness(slate % 16) < 105.);
    }

    #[test]
    fn detail_picks_styles_from_tag_size_and_roof() {
        // Barns board with an arched door and a loft; garages clad with a rectangular gate.
        let barn = Detail::pick(&tagged(rect(0., 0., 14., 9.), "barn"), false, false, 0.5, 4., 3);
        assert_eq!(barn.facade, Facade::TimberBarn);
        assert!(barn.arched && barn.loft && !barn.dormer);
        assert_eq!(barn.shed_wall, Some(2));
        let garage = Detail::pick(&tagged(rect(0., 0., 8., 6.), "garage"), false, false, 0., 3., 3);
        assert_eq!(garage.facade, Facade::MetalShed);
        assert!(!garage.arched && !garage.loft);
        // Terracotta roofs mean brick; small cottages render; slate roofs may hang slate.
        let brick = Detail::pick(&footprint(rect(0., 0., 12., 8.)), true, true, 0.5, 5., 1);
        assert_eq!((brick.facade, brick.shutter), (Facade::Brick, Some(SWATCH_SHUTTER_GREEN)));
        assert_eq!((brick.win, brick.surround), (FRAME, None));
        let cottage = Detail::pick(&footprint(rect(0., 0., 8., 6.)), true, false, 0.5, 3., 1);
        assert!(matches!(cottage.facade, Facade::RenderWhite | Facade::RenderCream));
        let hung = Detail::pick(&footprint(rect(0., 0., 14., 9.)), true, false, 0.6, 5., 7);
        assert_eq!(hung.facade, Facade::SlateHung);
        // Tall farmhouses stay stone, small panes and a surround on schist.
        let tall = Detail::pick(&footprint(rect(0., 0., 14., 10.)), true, false, 0.6, 8., 1);
        assert_eq!(tall.facade, Facade::Schist);
        assert_eq!(tall.surround, Some(SWATCH_SURROUND));
        assert!(tall.win.0 < FRAME.0);
    }

    #[test]
    fn detail_adds_roof_furniture_verge_and_shutters() {
        let ground = |_: f64, _: f64| Some(300.);
        let f = footprint(rect(1000., 2000., 20., 10.));
        let shape = house_shape();
        let plain = mesh(
            &f.ring,
            &shape,
            &ground,
            [0.1, 0.1],
            [0.2, 0.2],
            (Surface::Stone, Surface::Slate),
            true,
            false,
            true,
            SWATCH_FRAME,
            1.,
            None,
            false,
            None,
        )
        .unwrap();
        let schist = Detail {
            facade: Facade::Schist,
            wall: 3,
            shed_wall: None,
            frame: SWATCH_FRAME,
            surround: Some(SWATCH_SURROUND),
            win: (0.8, 1.15),
            shutter: Some(SWATCH_SHUTTER_GREEN),
            loft: false,
            arched: false,
            dormer: false,
        };
        let velux = mesh(
            &f.ring,
            &shape,
            &ground,
            [0.1, 0.1],
            [0.2, 0.2],
            (Surface::Stone, Surface::Slate),
            true,
            false,
            true,
            SWATCH_FRAME,
            1.,
            Some(&schist),
            false,
            None,
        )
        .unwrap();
        // Shutters, velux and verge trim: more window triangles, the same walls (eaves both).
        assert!(velux.windows.len() > plain.windows.len() + 8, "{} {}", plain.windows.len(), velux.windows.len());
        assert_eq!(velux.walls.len(), plain.walls.len());
        // Roof windows lie on the slopes: glass above the wall tops matches the roof's height.
        let glass = swatch(SWATCH_GLASS);
        let mut high = 0;
        for t in velux.windows.iter().chain(&velux.roof) {
            if t.uv.iter().all(|&u| u == glass) && t.pos.iter().all(|p| p[2] > 305.) {
                assert!(t.pos.iter().all(|p| (p[2] - shape.z([p[0], p[1]])).abs() < 0.15), "{t:?}");
                high += 1;
            }
        }
        // Two slopes, a glass quad (two triangles) each.
        assert_eq!(high, 4, "{high}");
        // A dormer tucks under the ridge: glass above the eaves, cap on the roof.
        let dormered = Detail { dormer: true, ..schist };
        let dorm = mesh(
            &f.ring,
            &shape,
            &ground,
            [0.1, 0.1],
            [0.2, 0.2],
            (Surface::Stone, Surface::Slate),
            true,
            false,
            true,
            SWATCH_FRAME,
            1.,
            Some(&dormered),
            false,
            None,
        )
        .unwrap();
        assert!(dorm.roof.len() > velux.roof.len(), "{} {}", dorm.roof.len(), velux.roof.len());
        assert!(dorm.windows.iter().flat_map(|t| t.pos).all(|p| p[2] <= shape.top + CHIMNEY.1 + 0.4));
        let fronts: Vec<_> = dorm
            .windows
            .iter()
            .filter(|t| t.uv.iter().all(|&u| u == glass) && t.pos.iter().all(|p| p[2] > 306.4))
            .collect();
        assert!(!fronts.is_empty());
    }

    #[test]
    fn detail_adds_base_course_gutters_pipes_ridge_and_apron_to_drawn_geometry_only() {
        let ground = |_: f64, _: f64| Some(300.);
        let f = footprint(rect(1000., 2000., 20., 10.));
        let shape = house_shape();
        let det = Detail::pick(&f, true, false, 0.4, 5., 1);
        let run = |det: Option<&Detail>, apron: bool| {
            mesh(
                &f.ring,
                &shape,
                &ground,
                [0.1, 0.1],
                [0.2, 0.2],
                (Surface::Stone, Surface::Slate),
                true,
                false,
                true,
                SWATCH_FRAME,
                1.,
                det,
                apron,
                None,
            )
            .unwrap()
        };
        let (old, new, paved) = (run(None, false), run(Some(&det), false), run(Some(&det), true));
        // The collision's triangles (walls and roof) are the old ones' in count and place: the walls the same,
        // and every addition is drawn only (the roof's overhang and dormer are not part of this change).
        assert_eq!(new.walls.len(), old.walls.len());
        assert!(new.walls.iter().zip(&old.walls).all(|(a, b)| a.pos == b.pos));
        let base = swatch(SWATCH_BASE_STONE);
        assert!(new
            .windows
            .iter()
            .any(|t| t.uv[0] == base && t.pos.iter().all(|p| p[2] <= 300. + BASE_COURSE.0 + 1e-6)));
        // Gutters and downpipes are the dark swatch, the ridge is over the roof's top.
        let dark = swatch(SWATCH_GATE);
        assert!(
            new.windows.iter().any(|t| t.uv[0] == dark && t.pos.iter().any(|p| (p[2] - 300.).abs() < 1e-9)),
            "downpipe"
        );
        assert!(
            new.windows.iter().any(|t| t.uv[0] == dark && t.pos.iter().all(|p| p[2] > 305. && p[2] < 306.)),
            "gutter"
        );
        assert!(new.windows.iter().any(|t| t.pos.iter().any(|p| (p[2] - (shape.top + 0.09)).abs() < 1e-6)));
        // The apron lies on the ground (+3 cm), all outside the walls.
        let pave = swatch(SWATCH_PAVING);
        let strips: Vec<_> = paved.windows.iter().filter(|t| t.uv[0] == pave).collect();
        assert!(strips.len() >= 8);
        assert!(strips.iter().flat_map(|t| t.pos).all(|p| (p[2] - 300. - APRON.1).abs() < 1e-9));
        assert!(new.windows.iter().all(|t| t.uv[0] != pave));
    }

    #[test]
    fn detail_arches_barn_doors_and_lofts_them() {
        let ground = |_: f64, _: f64| Some(300.);
        let f = tagged(rect(0., 0., 12., 8.), "barn");
        let shape = Shape { centre: [6., 4.], n: [0., 1.], c: 0., k: 0.5, top: 306. };
        let det = Detail::pick(&f, false, false, 0.5, 5., 3);
        assert!(det.arched);
        let arched = mesh(
            &f.ring,
            &shape,
            &ground,
            [0.1, 0.1],
            [0.2, 0.2],
            (Surface::Metal, Surface::Metal),
            false,
            true,
            false,
            SWATCH_FRAME,
            1.,
            Some(&det),
            false,
            None,
        )
        .unwrap();
        let plain = mesh(
            &f.ring,
            &shape,
            &ground,
            [0.1, 0.1],
            [0.2, 0.2],
            (Surface::Metal, Surface::Metal),
            false,
            true,
            false,
            SWATCH_FRAME,
            1.,
            None,
            false,
            None,
        )
        .unwrap();
        // The fan (6) and the loft window (2 quads): more triangles, all over the walls' foot and under the eaves.
        assert!(arched.windows.len() > plain.windows.len() + 8);
        assert!(arched.windows.iter().flat_map(|t| t.pos).all(|p| p[2] >= 299.9 && p[2] <= shape.top));
        // The arch's top clears the straight leaf: a vertex over the leaf's top.
        let leaf_top = 300. + ARCH.1;
        assert!(arched.windows.iter().flat_map(|t| t.pos).any(|p| p[2] > leaf_top + 0.5));
    }

    #[test]
    fn the_detail_palette_only_fills_its_own_swatches() {
        let (w, h, base) = palette_with(&[]);
        let (w2, h2, rgba) = palette_with_detail(&[]);
        assert_eq!((w, h), (w2, h2));
        let (x, y) = (SWATCH_SURROUND_RED % 16 * SWATCH as usize, SWATCH_SURROUND_RED / 16 * SWATCH as usize);
        let o = (y * w as usize + x) * 4;
        assert_eq!(&rgba[o..o + 3], &[84, 60, 50]);
        // Every other swatch is the default's: the default build stays byte-identical.
        let mut changed = 0;
        for i in 0..256usize {
            if DETAIL_SWATCHES.iter().any(|&(k, _)| k == i) {
                continue;
            }
            let (x, y) = (i % 16 * SWATCH as usize, i / 16 * SWATCH as usize);
            let o = (y * w as usize + x) * 4;
            if rgba[o..o + 3] != base[o..o + 3] {
                changed += 1;
            }
        }
        assert_eq!(changed, 0);
    }
}
