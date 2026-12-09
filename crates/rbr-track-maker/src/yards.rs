//! Gravel yards, farm drives and dirt tracks (`--yards osm`): OSM's `highway=track` and `service` ways and its farmyard
//! and unpaved areas near the road give the ground under them a gravel or dirt surface id in the collision, so a car that
//! runs wide into a yard or a junction mouth meets loose ground, not grass. Only the triangles' material changes: no
//! geometry is added, so the seam to the ground stays as it was.
use crate::osm::{Area, Highway};
use std::collections::HashMap;

/// `Gravel_Fine_Shallow_Dry` (class 1 gravel, static mu 0.90, kinetic 0.75, 9 mm).
pub const GRAVEL: u8 = 17;
/// `Dirt_Hard_Dry` (class 4, mu 0.84, 9 mm).
pub const DIRT: u8 = 133;
/// Features reach the stage this near the road line, metres.
pub const REACH: f64 = 40.;
/// Track widths when OSM has none: a farm track, a drive.
const TRACK_WIDTH: f64 = 3.5;
const DRIVE_WIDTH: f64 = 3.;
const CELL: f64 = 16.;

#[derive(Clone, Debug)]
enum Shape {
    Ring(Vec<[f64; 2]>),
    /// A centre line and its half width.
    Strip(Vec<[f64; 2]>, f64),
}

#[derive(Clone, Debug)]
pub struct Yards {
    shapes: Vec<(Shape, u8)>,
    cells: HashMap<[i64; 2], Vec<usize>>,
    pub strips: usize,
    pub areas: usize,
    /// Paved drives from the survey ([`entrance_drives`]): a yard in the picture, no surface id (they are paved).
    pub drives: Vec<(Vec<[f64; 2]>, f64)>,
}

/// The nearest point of `line` to `p`, its distance and the unit direction of its segment.
fn closest(line: &[[f64; 2]], p: [f64; 2]) -> Option<([f64; 2], f64, [f64; 2])> {
    line.windows(2)
        .filter_map(|s| {
            let d = [s[1][0] - s[0][0], s[1][1] - s[0][1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            (l2 > 1e-12).then(|| {
                let t = (((p[0] - s[0][0]) * d[0] + (p[1] - s[0][1]) * d[1]) / l2).clamp(0., 1.);
                let q = [s[0][0] + d[0] * t, s[0][1] + d[1] * t];
                let l = l2.sqrt();
                (q, (q[0] - p[0]).hypot(q[1] - p[1]), [d[0] / l, d[1] / l])
            })
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Drives from the survey's property entrances (PICC `EPR`: the edges of a drive or of the path to a door): where two
/// entrance lines run alongside each other (within 30 degrees) 1.2 to 8 m apart, the ground between them is a drive,
/// its centre line and half width; only points that are `near` (the road). Theux route 4890 m: Street View's block
/// paving and the aerial photo's concrete drive run from the asphalt to the doors between two such lines, ours was lawn
/// (the user, 7 Dec 2026: "driveways dont all connect well").
pub fn entrance_drives(lines: &[Vec<[f64; 2]>], near: &dyn Fn([f64; 2]) -> bool) -> Vec<(Vec<[f64; 2]>, f64)> {
    const APART: (f64, f64) = (1.2, 8.);
    let boxes: Vec<[f64; 4]> = lines.iter().map(|l| crate::trees::bounds(l)).collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let (mut run, mut halves) = (Vec::new(), Vec::new());
        let mut flush = |run: &mut Vec<[f64; 2]>, halves: &mut Vec<f64>| {
            if run.len() >= 2 {
                out.push((std::mem::take(run), halves.iter().sum::<f64>() / halves.len() as f64));
            }
            run.clear();
            halves.clear();
        };
        let points = crate::barriers::stations(line, 1.);
        for (k, &p) in points.iter().enumerate() {
            let (a, b) = (points[k.saturating_sub(1)], points[(k + 1).min(points.len() - 1)]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            let dir = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let partner = near(p)
                .then(|| {
                    (0..lines.len())
                        .filter(|&j| {
                            let bx = boxes[j];
                            j != i
                                && p[0] >= bx[0] - APART.1
                                && p[0] <= bx[2] + APART.1
                                && p[1] >= bx[1] - APART.1
                                && p[1] <= bx[3] + APART.1
                        })
                        .filter_map(|j| closest(&lines[j], p))
                        .filter(|(_, d, e)| {
                            (APART.0..=APART.1).contains(d) && (dir[0] * e[0] + dir[1] * e[1]).abs() >= 0.866
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                })
                .flatten();
            match partner {
                Some((q, d, _)) => {
                    run.push([(p[0] + q[0]) / 2., (p[1] + q[1]) / 2.]);
                    halves.push(d / 2.);
                }
                None => flush(&mut run, &mut halves),
            }
        }
        flush(&mut run, &mut halves);
    }
    out
}

fn cell(p: [f64; 2]) -> [i64; 2] {
    [(p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64]
}

/// Whether `p` lies inside the polygon `ring` (even-odd).
pub fn inside(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut on = false;
    let mut j = ring.len().wrapping_sub(1);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            on = !on;
        }
        j = i;
    }
    on
}

/// Distance from `p` to the polyline `line`.
pub fn distance(line: &[[f64; 2]], p: [f64; 2]) -> f64 {
    crate::trees::distance_to(line, p[0], p[1])
}

/// The surface of an unpaved `surface` tag, `None` for a paved or unknown one.
pub fn tagged(surface: &str) -> Option<u8> {
    match surface {
        "gravel" | "fine_gravel" | "pebblestone" | "compacted" => Some(GRAVEL),
        "dirt" | "ground" | "unpaved" | "earth" | "mud" | "sand" => Some(DIRT),
        _ => None,
    }
}

/// The surface a highway way gives its strip: tracks are dirt and drives gravel unless tagged; paved ways, paths and
/// the roads a car drives (they are the stage's or the side-road stubs') give none.
fn strip_of(h: &Highway) -> Option<(u8, f64)> {
    if h.bridge || h.tunnel || h.layer != 0 {
        return None;
    }
    let (default, width) = match h.class.as_str() {
        "track" => (DIRT, TRACK_WIDTH),
        "service" => (GRAVEL, DRIVE_WIDTH),
        _ => return None,
    };
    let id = match h.surface.as_deref() {
        None => default,
        Some(s) => tagged(s).or_else(|| matches!(s, "grass").then_some(default))?,
    };
    Some((id, h.width.unwrap_or(width) / 2.))
}

fn near(line: &[[f64; 2]], stage: &[[f64; 2]]) -> bool {
    line.iter().any(|&p| distance(stage, p) <= REACH)
}

impl Yards {
    /// The strips of `ways` and the polygons of `areas` that come within [`REACH`] of the stage line `stage`.
    pub fn new(ways: &[Highway], areas: &[Area], stage: &[[f64; 2]]) -> Yards {
        let mut shapes = Vec::new();
        let (mut strips, mut polygons) = (0, 0);
        for h in ways.iter().filter(|h| near(&h.line, stage)) {
            if let Some((id, half)) = strip_of(h) {
                shapes.push((Shape::Strip(h.line.clone(), half), id));
                strips += 1;
            }
        }
        for a in areas.iter().filter(|a| near(&a.ring, stage)) {
            shapes.push((Shape::Ring(a.ring.clone()), a.surface));
            polygons += 1;
        }
        let mut cells: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
        for (i, (shape, _)) in shapes.iter().enumerate() {
            let (points, pad) = match shape {
                Shape::Ring(r) => (r, 0.),
                Shape::Strip(l, half) => (l, *half),
            };
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for p in points {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k] - pad);
                    hi[k] = hi[k].max(p[k] + pad);
                }
            }
            let (c0, c1) = (cell(lo), cell(hi));
            for i0 in c0[0]..=c1[0] {
                for j0 in c0[1]..=c1[1] {
                    cells.entry([i0, j0]).or_default().push(i);
                }
            }
        }
        Yards { shapes, cells, strips, areas: polygons, drives: Vec::new() }
    }

    /// The shapes as rings with the land class zone of their ground (`landclass`: 5 bare soil for dirt, 4 a yard for
    /// gravel; the survey's paved drives a yard), the areas before the strips so a strip wins; a strip is a quad a
    /// segment, its width across.
    pub fn zones(&self) -> Vec<(Vec<[f64; 2]>, u8)> {
        let zone = |id: u8| if id == DIRT { 5 } else { 4 };
        let mut out = Vec::new();
        for (shape, id) in &self.shapes {
            if let Shape::Ring(r) = shape {
                out.push((r.clone(), zone(*id)));
            }
        }
        let strips = self.shapes.iter().filter_map(|(shape, id)| match shape {
            Shape::Strip(line, half) => Some((line, *half, zone(*id))),
            Shape::Ring(_) => None,
        });
        for (line, half, zone) in strips.chain(self.drives.iter().map(|(line, half)| (line, *half, 4))) {
            for s in line.windows(2) {
                let (d, l) = ([s[1][0] - s[0][0], s[1][1] - s[0][1]], (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]));
                if l < 1e-9 {
                    continue;
                }
                let n = [-d[1] / l * half, d[0] / l * half];
                let at = |p: [f64; 2], k: f64| [p[0] + n[0] * k, p[1] + n[1] * k];
                out.push((vec![at(s[0], 1.), at(s[1], 1.), at(s[1], -1.), at(s[0], -1.)], zone));
            }
        }
        out
    }

    /// The surface id at `p`, `None` where no yard, drive or track lies (a strip wins over an area: dirt over gravel).
    pub fn surface(&self, p: [f64; 2]) -> Option<u8> {
        let mut found = None;
        for &i in self.cells.get(&cell(p))? {
            let (shape, id) = &self.shapes[i];
            let hit = match shape {
                Shape::Ring(r) => inside(r, p),
                Shape::Strip(l, half) => distance(l, p) <= *half,
            };
            if hit && (found.is_none() || matches!(shape, Shape::Strip(..))) {
                found = Some(*id);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(class: &str, surface: Option<&str>, line: Vec<[f64; 2]>) -> Highway {
        Highway {
            id: 1,
            line,
            class: class.into(),
            width: None,
            surface: surface.map(str::to_owned),
            tracktype: None,
            bridge: false,
            tunnel: false,
            layer: 0,
            service: None,
            access: None,
        }
    }

    #[test]
    fn polygon_test_is_even_odd() {
        let l = [[0., 0.], [10., 0.], [10., 10.], [5., 4.], [0., 10.]];
        assert!(inside(&l, [2., 2.]) && inside(&l, [8., 5.]));
        assert!(!inside(&l, [5., 8.]) && !inside(&l, [8., 8.]) && !inside(&l, [-1., 5.]) && !inside(&l, [11., 5.]));
    }

    #[test]
    fn a_dirt_tracks_zone_is_soil_across_its_width() {
        let stage: Vec<[f64; 2]> = (0..40).map(|i| [f64::from(i), 0.]).collect();
        let y = Yards::new(&[way("track", None, vec![[2., 0.], [12., 0.], [12., 10.]])], &[], &stage);
        let zones = y.zones();
        assert_eq!(zones.len(), 2, "a quad a segment");
        assert!(zones.iter().all(|(_, z)| *z == 5));
        assert!(inside(&zones[0].0, [7., 1.5]) && !inside(&zones[0].0, [7., 2.]) && inside(&zones[1].0, [11., 5.]));
    }

    #[test]
    fn a_track_takes_half_its_width_either_side() {
        let stage = [[0., -10.], [0., 10.]];
        let y = Yards::new(&[way("track", None, vec![[2., 0.], [30., 0.]])], &[], &stage);
        assert_eq!(y.surface([10., 1.7]), Some(DIRT));
        assert_eq!(y.surface([10., -1.7]), Some(DIRT));
        assert_eq!(y.surface([10., 1.8]), None);
        assert_eq!(y.surface([1.9, 0.]), Some(DIRT), "the cap is within half a width of the end");
        assert_eq!(y.surface([0., 0.]), None);
    }

    #[test]
    fn surfaces_follow_the_tags() {
        let stage = [[0., 0.], [0., 10.]];
        let line = vec![[3., 0.], [3., 10.]];
        let id =
            |class: &str, s: Option<&str>| Yards::new(&[way(class, s, line.clone())], &[], &stage).surface([3., 5.]);
        assert_eq!(id("track", None), Some(DIRT));
        assert_eq!(id("track", Some("gravel")), Some(GRAVEL));
        assert_eq!(id("track", Some("compacted")), Some(GRAVEL));
        assert_eq!(id("track", Some("asphalt")), None);
        assert_eq!(id("service", None), Some(GRAVEL));
        assert_eq!(id("service", Some("paved")), None);
        assert_eq!(id("tertiary", Some("dirt")), None);
        assert_eq!(id("path", None), None);
    }

    #[test]
    fn a_strip_wins_over_an_area_and_far_features_are_dropped() {
        let stage = [[0., 0.], [0., 10.]];
        let ring = vec![[5., 0.], [20., 0.], [20., 10.], [5., 10.]];
        let area = Area { id: 1, ring, surface: GRAVEL };
        let track = way("track", None, vec![[5., 5.], [20., 5.]]);
        let y = Yards::new(&[track], std::slice::from_ref(&area), &stage);
        assert_eq!((y.strips, y.areas), (1, 1));
        assert_eq!(y.surface([10., 5.]), Some(DIRT));
        assert_eq!(y.surface([10., 8.]), Some(GRAVEL));
        let far = Area { ring: vec![[100., 0.], [110., 0.], [110., 10.]], ..area };
        assert_eq!(Yards::new(&[], &[far], &stage).areas, 0);
    }

    #[test]
    fn two_entrance_lines_alongside_are_a_drive_and_a_lone_or_far_one_is_not() {
        let edge = |x: f64| vec![[x, 0.], [x, 10.]];
        let drives = entrance_drives(&[edge(0.), edge(4.), edge(30.)], &|p| p[1] <= 6.);
        // Each of the pair finds the other: the same drive twice, along x 2, half width 2, up to the near limit.
        assert_eq!(drives.len(), 2);
        for (line, half) in &drives {
            assert!(
                (half - 2.).abs() < 1e-9 && line.iter().all(|p| (p[0] - 2.).abs() < 1e-9 && p[1] <= 6.),
                "{line:?}"
            );
        }
        let across = vec![[0., 5.], [4., 5.]];
        assert!(entrance_drives(&[edge(0.), across], &|_| true).is_empty());
    }
}
