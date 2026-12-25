//! The in-car glass (rbr-recomp `notes/particles.md`, "In-car glass effects"; replaces 1.02's `NParticleSystem2D`): rain and snow
//! on the windscreen by weather and speed, bugs in the dry, and the wipers sweeping them off. Drawn on the car's
//! windscreen (`i_window_f`) in the in-car views; the wiper meshes (`i_wiper_l`, `i_wiper_r`) turn on their pivots.
//!
//! The exterior wipers (`e_wiper_l`, `e_wiper_r`) turn in step with them on the exterior windscreen (`e_window_f`), by
//! the same rule, in the outside views, and the glass's drops, film and dirt are drawn there too (ours: on `e_window_f`
//! at the points over `i_window_f`'s). The tyre spray spatters mud on the glass ([`crate::dirt`]). The wipers follow
//! their switch ([`model::Switch`]: the launcher's setting and the wiper key).
//!
//! The side windows (`i_window_lf`, `lb`, `rf`, `rb`; ours) each have their own glass by the same model: no wipers or
//! bugs, less of the rain and spray, and the airflow running back along them ([`model::Glass::side`]); outside they
//! are drawn on the exterior side windows.
//!
//! - [`model`]: the pure drop and wiper model, in the glass's chart.
//! - [`gpu`]: the drops as lenses over the frame.
//! - [`sim`]: the windscreen's fine water as a simulation on the GPU.
//!
//! The glass's chart: the windscreen's mean plane, `x` across it to the driver's right and `y` up it, with a height
//! grid that puts a chart point back on the curved glass ([`Windscreen`]). Each wiper's pivot is the low end of its mesh
//! and its blade the far part ([`wiper_of`]). Ours: all of it but the bug data (`model`) and the spray amount; the
//! automatic switch runs the wipers by the weather and the mud ([`model::Switch::wiping`]).

pub mod gpu;
pub mod model;
pub mod sim;

mod drawn;
mod mud;

pub use drawn::Drawn;
pub use mud::Mud;

use std::collections::BTreeMap;

use glam::{DMat3, DVec3, Mat3, Vec2, Vec3};
use rbr_formats::data::Data;
use rbr_formats::sgc;

use crate::car;
use crate::coords;
use crate::damage::{self, MeshDamage};
use crate::parallel::in_parallel;
use crate::stage::{Mesh, StageTexture, TextureRef};
use model::{Glass, Wiper};

/// The windscreen and wiper parts of the interior set, and of the exterior set.
const WINDSCREEN: &str = "i_window_f";
pub(crate) const WIPERS: [&str; 2] = ["i_wiper_r", "i_wiper_l"];
const EXTERIOR_WINDSCREEN: &str = "e_window_f";
const EXTERIOR_WIPERS: [&str; 2] = ["e_wiper_r", "e_wiper_l"];
/// The side windows (ours): the interior part, the exterior one, and the way out (`+x` the car's left).
const SIDES: [(&str, &str, f32); 4] = [
    ("i_window_lf", "e_window_lf", 1.0),
    ("i_window_lb", "e_window_lb", 1.0),
    ("i_window_rf", "e_window_rf", -1.0),
    ("i_window_rb", "e_window_rb", -1.0),
];
/// A payload period, seconds: the warm-up counts frames in it, and the glass takes it for a first frame.
const STEP: f32 = rbr_recording::STEP_SECONDS;
/// Frames replayed before a jump in the drive (a screenshot, a seek): 8 s, so that the glass has its water.
pub const WARM_UP: usize = (8.0 / STEP) as usize;
/// The height grid's cells across and up.
const GRID: [usize; 2] = [64, 32];
/// Each wiper's sweep from its park, radians, in [`WIPERS`]' order (`E88Wiper::InitTable` 0x5f8a50: blade 1 from
/// 0.0942 to 1.4137 turns `*_wiper_r`, blade 0 from 0.0942 to 1.4765 turns `*_wiper_l`, `CLM_CharacterCar` LM
/// 0x1001cb20 (`Unk1cb20`) turns the parked node by `RotationY`).
const SWEEPS: [f32; 2] = [1.413_716_7 - 0.094_247_78, 1.476_548_6 - 0.094_247_78];

/// The windscreen's chart: its mean plane (`origin`, `axes` across, up and out), the glass's height over it on a
/// grid (`None` off the glass), and its triangles (the chart's x and y, the height in z) and outline in the chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Windscreen {
    origin: Vec3,
    axes: [Vec3; 3],
    bounds: [Vec2; 2],
    heights: Vec<Option<f32>>,
    area: f32,
    faces: Vec<[Vec3; 3]>,
    outline: Vec<[Vec2; 2]>,
}

impl Windscreen {
    /// The chart of a windscreen's model-space triangles. The model's front is `-z`, its left `+x` and its up `+y`.
    pub fn new(triangles: &[[Vec3; 3]]) -> Option<Windscreen> {
        Windscreen::chart_of(triangles, Vec3::new(0.0, 1.0, -0.6), |out| Vec3::NEG_X - out * out.dot(Vec3::NEG_X))
    }

    /// The chart of a side window's triangles, facing out along `out_hint` (`+x` left, `-x` right): `x` across it,
    /// level, and `y` up it.
    pub fn side(triangles: &[[Vec3; 3]], out_hint: Vec3) -> Option<Windscreen> {
        Windscreen::chart_of(triangles, out_hint, |out| Vec3::Y.cross(out))
    }

    /// The chart of `triangles` facing out along `out_hint`, with `x` along `across` of the outward normal.
    fn chart_of(triangles: &[[Vec3; 3]], out_hint: Vec3, across: impl Fn(Vec3) -> Vec3) -> Option<Windscreen> {
        let (mut normal, mut area, mut origin) = (Vec3::ZERO, 0.0, Vec3::ZERO);
        for [a, b, c] in triangles {
            let n = (*b - *a).cross(*c - *a);
            let n = if n.dot(out_hint) < 0.0 { -n } else { n };
            normal += n;
            area += n.length() * 0.5;
            origin += (*a + *b + *c) / 3.0 * n.length() * 0.5;
        }
        if area <= 0.0 {
            return None;
        }
        let out = normal.normalize();
        let origin = origin / area;
        let across = across(out).normalize();
        let up = out.cross(across);
        let axes = [across, up, out];
        let chart = |p: Vec3| Vec2::new((p - origin).dot(across), (p - origin).dot(up));
        let (lo, hi) = triangles.iter().flatten().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), &p| {
            let q = chart(p);
            (lo.min(q), hi.max(q))
        });
        let faces: Vec<[Vec3; 3]> =
            triangles.iter().map(|t| t.map(|p| chart(p).extend((p - origin).dot(out)))).collect();
        let on_face = |p: Vec2, t: &[Vec3; 3]| barycentric(p, t[0].truncate(), t[1].truncate(), t[2].truncate());
        // The faces that a point in each cell of the height grid may lie on, in order: those whose box, a little wider
        // than the barycentric test's slack, reaches into it.
        let cell = |p: Vec2| {
            let f = ((p - lo) / (hi - lo) * Vec2::new(GRID[0] as f32, GRID[1] as f32)).floor();
            let (x, y) = (f.x.clamp(0.0, (GRID[0] - 1) as f32) as usize, f.y.clamp(0.0, (GRID[1] - 1) as f32) as usize);
            y * GRID[0] + x
        };
        let mut near: Vec<Vec<usize>> = vec![Vec::new(); GRID[0] * GRID[1]];
        for (k, t) in faces.iter().enumerate() {
            let (low, high) =
                t.iter().fold((Vec2::MAX, Vec2::MIN), |(l, h), p| (l.min(p.truncate()), h.max(p.truncate())));
            let (first, last) = (cell(low - Vec2::splat(NEAR_SLACK)), cell(high + Vec2::splat(NEAR_SLACK)));
            for y in first / GRID[0]..=last / GRID[0] {
                (first % GRID[0]..=last % GRID[0]).for_each(|x| near[y * GRID[0] + x].push(k));
            }
        }
        let near_faces = |p: Vec2| near[cell(p)].iter().map(|&k| &faces[k]);
        let heights = (0..GRID[0] * GRID[1])
            .map(|i| {
                let at = cell_centre([lo, hi], i);
                near_faces(at).find_map(|t| {
                    let w = on_face(at, t)?;
                    Some(t.iter().zip(w).map(|(p, w)| p.z * w).sum())
                })
            })
            .collect();
        let on = |p: Vec2| near_faces(p).any(|t| on_face(p, t).is_some());
        // An edge is on the outline when the glass does not go on past it.
        let outline = faces
            .iter()
            .map(|t| t.map(Vec3::truncate))
            .flat_map(|[a, b, c]| [[a, b, c], [b, c, a], [c, a, b]])
            .filter_map(|[a, b, c]| {
                let across = (b - a).perp().normalize_or_zero();
                let away = if across.dot(c - a) > 0.0 { -across } else { across };
                (across != Vec2::ZERO && !on((a + b) * 0.5 + away * OUTLINE_PROBE)).then_some([a, b])
            })
            .collect();
        Some(Windscreen { origin, axes, bounds: [lo, hi], heights, area, faces, outline })
    }

    /// How far chart point `at` lies inside the glass's outline, metres; negative off the glass.
    pub fn edge(&self, at: Vec2) -> f32 {
        let distance = self.outline.iter().map(|&[a, b]| at.distance(closest(at, a, b))).fold(f32::MAX, f32::min);
        match self.faces.iter().any(|t| barycentric(at, t[0].truncate(), t[1].truncate(), t[2].truncate()).is_some()) {
            true => distance,
            false => -distance,
        }
    }

    /// The model-space point of the glass at chart point `at`, on its triangles (the grid's heights step from cell to
    /// cell); off the glass at the height of the nearest point on it, so that a cell over the outline lies along it.
    fn point_near(&self, at: Vec2) -> Vec3 {
        // Each triangle's nearest point (`at` itself on it), how far, and its height there.
        let nearest = |t: &[Vec3; 3]| {
            let [a, b, c] = t.map(Vec3::truncate);
            let near = match barycentric(at, a, b, c) {
                Some(_) => at,
                None => [(a, b), (b, c), (c, a)]
                    .map(|(p, q)| closest(at, p, q))
                    .into_iter()
                    .min_by(|p, q| p.distance_squared(at).total_cmp(&q.distance_squared(at)))?,
            };
            let w = weights(near, a, b, c)?.map(|w| w.clamp(0.0, 1.0));
            Some((near.distance_squared(at), t[0].z * w[0] + t[1].z * w[1] + t[2].z * w[2]))
        };
        let h = self.faces.iter().filter_map(nearest).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |n| n.1);
        self.origin + self.axes[0] * at.x + self.axes[1] * at.y + self.axes[2] * h
    }

    /// A model-space point in the chart.
    pub fn chart(&self, p: Vec3) -> Vec2 {
        Vec2::new((p - self.origin).dot(self.axes[0]), (p - self.origin).dot(self.axes[1]))
    }

    fn height(&self, at: Vec2) -> Option<f32> {
        let [lo, hi] = self.bounds;
        let f = (at - lo) / (hi - lo);
        if !(0.0..1.0).contains(&f.x) || !(0.0..1.0).contains(&f.y) {
            return None;
        }
        let (i, j) = ((f.x * GRID[0] as f32) as usize, (f.y * GRID[1] as f32) as usize);
        self.heights[j * GRID[0] + i]
    }

    /// Whether a chart point is on the glass.
    pub fn inside(&self, at: Vec2) -> bool {
        self.height(at).is_some()
    }

    /// The model-space point of the glass at the fractions `f` of the chart's bounds, across and up.
    pub fn at_fraction(&self, f: Vec2) -> Vec3 {
        let [lo, hi] = self.bounds;
        self.point(lo + (hi - lo) * f.clamp(Vec2::ZERO, Vec2::ONE), 0.0)
    }

    /// The glass's outward normal (the chart's third axis), model space.
    pub fn normal(&self) -> Vec3 {
        self.axes[2]
    }

    /// The chart's width over its height.
    pub fn ratio(&self) -> f32 {
        let [lo, hi] = self.bounds;
        (hi.x - lo.x) / (hi.y - lo.y).max(1e-6)
    }

    /// The model-space point of the glass at a chart point (on the mean plane off the glass), lifted by `lift`.
    pub fn point(&self, at: Vec2, lift: f32) -> Vec3 {
        let h = self.height(at).unwrap_or(0.0) + lift;
        self.origin + self.axes[0] * at.x + self.axes[1] * at.y + self.axes[2] * h
    }

    /// The model-space axis wiper `wiper` turns about (ours): the normal of the plane that best fits the glass over
    /// its sweep, so that the blade keeps to the curved glass. About the chart's normal, the GC8's blades left it by up
    /// to 7 cm at the top of their sweep, and the water they push, on the glass, showed off the blade.
    pub fn turning_axis(&self, wiper: &Wiper) -> Vec3 {
        // The glass's height over the fan as `a + b x + c y`, least squares.
        let (mut normal, mut sums) = (Mat3::ZERO, Vec3::ZERO);
        for i in 0..=8 {
            for j in 0..=8 {
                let r = wiper.reach[0] + (wiper.reach[1] - wiper.reach[0]) * i as f32 / 8.0;
                let at = wiper.at(r, wiper.sweep * j as f32 / 8.0);
                let Some(h) = self.height(at) else { continue };
                let row = Vec3::new(1.0, at.x, at.y);
                normal += Mat3::from_cols(row * row.x, row * row.y, row * row.z);
                sums += row * h;
            }
        }
        if normal.determinant().abs() < 1e-9 {
            return self.axes[2];
        }
        let [_, b, c] = (normal.inverse() * sums).to_array();
        (self.axes[2] - self.axes[0] * b - self.axes[1] * c).normalize()
    }
}

/// The centre of grid cell `i` over `bounds`.
fn cell_centre([lo, hi]: [Vec2; 2], i: usize) -> Vec2 {
    let (x, y) = (i % GRID[0], i / GRID[0]);
    lo + (hi - lo) * Vec2::new((x as f32 + 0.5) / GRID[0] as f32, (y as f32 + 0.5) / GRID[1] as f32)
}

/// How far past an edge [`Windscreen::new`] looks for more glass, metres.
const OUTLINE_PROBE: f32 = 0.001;
/// How much wider than a face's box [`Windscreen::new`] looks for points on it, metres: far more than [`barycentric`]'s
/// slack lets a point lie off a face (1e-4 of its size).
const NEAR_SLACK: f32 = 0.01;

/// The point of the segment `a b` nearest `p`.
fn closest(p: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let ab = b - a;
    a + ab * ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0)
}

/// The barycentric weights of `p` in the triangle `a b c`, or `None` outside it.
fn barycentric(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> Option<[f32; 3]> {
    weights(p, a, b, c).filter(|w| w.iter().all(|&w| w >= -1e-4))
}

/// The barycentric weights of `p` over the triangle `a b c`, inside it or not; `None` for a degenerate one.
fn weights(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> Option<[f32; 3]> {
    let (v0, v1, v2) = (b - a, c - a, p - a);
    let d = v0.perp_dot(v1);
    if d.abs() < 1e-12 {
        return None;
    }
    let v = v2.perp_dot(v1) / d;
    let w = v0.perp_dot(v2) / d;
    Some([1.0 - v - w, v, w])
}

/// How near a wiper's end its node must stand to be its spindle, metres: of the retail and RSF cars' 438 wipers every
/// node does (at most 8 cm off); a car of ours has its nodes at the car's origin.
const SPINDLE_NEAR: f32 = 0.12;
/// How far from a wiper's end its vertices are the end's, metres.
const WIPER_END: f32 = 0.04;
/// The lengths [`rubber`] parts a wiper in, and how much above the lowest vertex of its length one is the blade's edge
/// still, metres.
const RUBBER_LENGTHS: f32 = 24.0;
const RUBBER_DEEP: f32 = 0.003;
/// How far the blade's edge may lie off its curve, metres.
const RUBBER_OFF: f32 = 0.012;
/// The least a wiper's face covers, square metres: the smaller are specks, which some models scatter off the wiper.
const SPECK: f32 = 1e-7;

/// A wiper's vertices in the chart, each with its height over the glass, metres.
type Laid = [(Vec2, f32)];

/// A wiper from its mesh's model-space vertices and its node's place: it turns about its [`spindle`], and wipes along
/// its rubber's edge, which passes the spindle by. It sweeps `sweep` radians up from its park.
pub fn wiper_of(glass: &Windscreen, vertices: &[Vec3], node: Vec3, sweep: f32) -> Option<Wiper> {
    let laid = vertices.iter().map(|&p| {
        let at = glass.chart(p);
        (at, (p - glass.point(at, 0.0)).dot(glass.axes[2]))
    });
    let laid: Vec<(Vec2, f32)> = laid.collect();
    let pivot = spindle(&laid, glass.chart(node))?;
    let (edge, far) = rubber(&laid, pivot);
    let blade: Vec<Vec2> = edge.iter().copied().filter(|p| p.length() > far / 3.0).collect();
    let first = Curve::through(&blade)?;
    let fit: Vec<Vec2> = blade.iter().copied().filter(|&p| first.off(p) < RUBBER_OFF).collect();
    let curve = Curve::through(&fit).unwrap_or(first);
    // The rubber begins where the edge leaves its curve for the arm's.
    let on = |p: &&Vec2| p.length() > far / 2.0 || curve.off(**p) < RUBBER_OFF;
    let near = edge.iter().rev().take_while(on).last()?.length();
    let Curve { park, offset, bend } = curve;
    let turn = if blade.last()?.x >= 0.0 { 1.0 } else { -1.0 };
    Some(Wiper { pivot, reach: [near, far], park, offset, bend, turn, sweep })
}

/// Where a parked wiper turns: its node's place when that is at one of its ends, or else the end most of three signs
/// tell: it lies lower on the glass, it is thicker (the hub), and the rubber's line passes it by, where it ends at the
/// tip. Where the nodes tell, the three find 416 of 438 and the lower end alone 392.
fn spindle(laid: &Laid, node: Vec2) -> Option<Vec2> {
    let farthest = |from: Vec2| laid.iter().map(|p| p.0).max_by(|a, b| a.distance(from).total_cmp(&b.distance(from)));
    let a = farthest(laid.first()?.0)?;
    let b = farthest(a)?;
    let signs = |end: Vec2| {
        let near = || laid.iter().filter(|p| p.0.distance(end) < WIPER_END);
        let (low, high) = near().fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p.1), high.max(p.1)));
        let at = middle(near().map(|p| p.0));
        let (edge, far) = rubber(laid, at);
        let inner: Vec<Vec2> = edge.into_iter().filter(|p| (0.25..0.75).contains(&(p.length() / far))).collect();
        (at, [-at.y, high - low, Curve::line(&inner).map_or(0.0, |line| line.offset.abs())])
    };
    let ((a, of_a), (b, of_b)) = (signs(a), signs(b));
    if a.distance(node).min(b.distance(node)) < SPINDLE_NEAR {
        return Some(node);
    }
    let votes = of_a.iter().zip(of_b).filter(|&(a, b)| *a > b).count();
    Some(if votes > 1 { a } else { b })
}

/// The wiper's edge on the glass from `pivot` out, relative to it: the mean of the lowest vertices of each length of
/// it; and the farthest vertex's distance.
fn rubber(laid: &Laid, pivot: Vec2) -> (Vec<Vec2>, f32) {
    let far = laid.iter().map(|p| p.0.distance(pivot)).fold(0.0, f32::max);
    let mut lengths = vec![Vec::new(); RUBBER_LENGTHS as usize + 1];
    for p in laid {
        lengths[(p.0.distance(pivot) / far.max(1e-3) * RUBBER_LENGTHS) as usize].push(*p);
    }
    let edge = lengths.iter().filter(|of| !of.is_empty()).map(|of| {
        let lowest = of.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        middle(of.iter().filter(|p| p.1 < lowest + RUBBER_DEEP).map(|p| p.0)) - pivot
    });
    (edge.collect(), far)
}

/// A blade's edge in the chart, from its pivot: at the angle `park + offset / r + bend r`, `r` metres off (a straight
/// blade that passes the pivot `offset` to the left, and what the flat chart of a curved glass bends it).
#[derive(Debug, Clone, Copy)]
struct Curve {
    park: f32,
    offset: f32,
    bend: f32,
}

impl Curve {
    /// The straight line that best fits `points`; `None` without points.
    fn line(points: &[Vec2]) -> Option<Curve> {
        let mean = middle(points.iter().copied());
        let (even, odd) = points
            .iter()
            .map(|&p| p - mean)
            .fold((0.0, 0.0), |(even, odd), d| (even + d.x * d.x - d.y * d.y, odd + 2.0 * d.x * d.y));
        let along = Vec2::from_angle(0.5 * f32::atan2(odd, even));
        let along = if along.dot(mean) < 0.0 { -along } else { along };
        (!points.is_empty()).then_some(Curve { park: along.to_angle(), offset: along.perp_dot(mean), bend: 0.0 })
    }

    /// The curve that best fits `points`, least squares across it; the line where they do not tell one.
    fn through(points: &[Vec2]) -> Option<Curve> {
        let line = Curve::line(points)?;
        let along = Vec2::from_angle(line.park);
        let (mut normal, mut sums) = (DMat3::ZERO, DVec3::ZERO);
        for p in points {
            let r = p.length();
            let row = Vec3::new(r, 1.0, r * r).as_dvec3();
            normal += DMat3::from_cols(row * row.x, row * row.y, row * row.z);
            sums += row * f64::from(along.angle_to(*p) * r);
        }
        if normal.determinant().abs() < 1e-9 {
            return Some(line);
        }
        let [turned, offset, bend] = (normal.inverse() * sums).as_vec3().to_array();
        Some(Curve { park: line.park + turned, offset, bend })
    }

    /// How far `p` lies off the curve.
    fn off(&self, p: Vec2) -> f32 {
        let r = p.length();
        let here = Vec2::from_angle(self.park + self.offset / r.max(1e-3) + self.bend * r);
        here.angle_to(p).abs() * r
    }
}

/// The mean of `points`, zero without any.
fn middle(points: impl Iterator<Item = Vec2>) -> Vec2 {
    let (sum, count) = points.fold((Vec2::ZERO, 0), |(sum, n), p| (sum + p, n + 1));
    sum / count.max(1) as f32
}

/// A car's glass: the windscreen's chart and each wiper with its mesh's box centre (model space), for the interior set,
/// and the same for the exterior set when the car has its parts; and its side windows.
#[derive(Debug, Clone, PartialEq)]
pub struct CarGlass {
    pub windscreen: Windscreen,
    pub wipers: Vec<(Wiper, Vec3)>,
    pub exterior: Option<(Windscreen, Vec<(Wiper, Vec3)>)>,
    pub sides: Vec<Side>,
}

/// A side window (ours): its interior part, its interior pane's chart, and its exterior pane's when the car has one.
#[derive(Debug, Clone, PartialEq)]
pub struct Side {
    pub part: &'static str,
    pub inside: Windscreen,
    pub outside: Option<Windscreen>,
}

impl CarGlass {
    /// Car `name`'s windscreen and wipers from its `.sgc`, placed as `car::load` places them.
    pub fn load(data: &Data, name: &str) -> Result<CarGlass, String> {
        let model = car::model(data, name).map_err(|e| e.to_string())?;
        let chained = sgc::chained_worlds(&model);
        let placed = |part: &str| {
            model.iter().find_map(|e| match e {
                sgc::Element::Mesh(m) if m.node.name == part => {
                    let world = chained.get(&m.node.id).copied().unwrap_or(m.node.world);
                    let matrix = coords::part_to_car(world, m.node.transform.words());
                    let vertices: Vec<Vec3> =
                        m.vertices.iter().map(|v| matrix.transform_point3(Vec3::from(v.position))).collect();
                    Some((vertices, m.triangles.clone(), coords::affine(world).w_axis.truncate()))
                }
                _ => None,
            })
        };
        let triangles = |part: &str| {
            let (vertices, triangles, _) = placed(part)?;
            let triangles: Vec<[Vec3; 3]> = triangles
                .iter()
                .filter_map(|t| {
                    let [a, b, c] = t.map(|i| vertices.get(i as usize).copied());
                    Some([a?, b?, c?])
                })
                .collect();
            Some(triangles)
        };
        let set = |glass: &str, wipers: [&str; 2]| {
            let pane = triangles(glass).ok_or(format!("{name}: no {glass}"))?;
            let windscreen = Windscreen::new(&pane).ok_or(format!("{name}: {glass} has no area"))?;
            let wipers = wipers
                .iter()
                .zip(SWEEPS)
                .filter_map(|(part, sweep)| {
                    let (vertices, _, node) = placed(part)?;
                    let faces = triangles(part)?;
                    let seen = faces.into_iter().filter(|[a, b, c]| (b - a).cross(c - a).length() * 0.5 > SPECK);
                    let corners: Vec<Vec3> = seen.flatten().collect();
                    let (lo, hi) = vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
                    Some((wiper_of(&windscreen, &corners, node, sweep)?, (lo + hi) * 0.5))
                })
                .collect();
            Ok::<_, String>((windscreen, wipers))
        };
        let (windscreen, wipers) = set(WINDSCREEN, WIPERS)?;
        let exterior = set(EXTERIOR_WINDSCREEN, EXTERIOR_WIPERS).map_err(|e| eprintln!("glass: {e}")).ok();
        let pane = |part: &str, out: f32| Windscreen::side(&triangles(part)?, Vec3::new(out, 0.0, 0.0));
        let sides = SIDES
            .iter()
            .filter_map(|&(inside, outside, out)| {
                Some(Side { part: inside, inside: pane(inside, out)?, outside: pane(outside, out) })
            })
            .collect();
        Ok(CarGlass { windscreen, wipers, exterior, sides })
    }
}

/// What the interior set's window faces let through (ours): all but what is printed on the glass ([`printed`]) under a
/// point of a pane, 1 off them. The sun strips and visors printed on the glass keep the sun and the sky off the dust
/// behind them; a tint lets it all through, as the glass is drawn neutral.
#[derive(Debug, Clone, Default)]
pub struct Tints {
    /// The faces: their window slot ([`damage::window_slot`]), model-space corners, uvs and image in `images`.
    faces: Vec<(usize, [Vec3; 3], [Vec2; 3], usize)>,
    /// The textures as RGBA rows, their width and height.
    images: Vec<(usize, usize, Vec<u8>)>,
}

/// The largest texture level [`Tints`] reads.
const TINT_LEVEL: u32 = 512;

impl Tints {
    /// The blended faces of the window parts among `meshes` (the interior set, model space), `damage` per mesh.
    pub fn measure(meshes: &[Mesh], damage: &[MeshDamage], textures: &BTreeMap<TextureRef, StageTexture>) -> Tints {
        let mut tints = Tints::default();
        let mut keys: Vec<TextureRef> = Vec::new();
        for (mesh, slot) in meshes.iter().zip(damage).filter_map(|(mesh, d)| Some((mesh, d.window?))) {
            for draw in mesh.draws.iter().filter(|draw| draw.state.blend) {
                let Some(key) = draw.state.textures[0] else { continue };
                let image = match keys.iter().position(|k| *k == key) {
                    Some(image) => image,
                    None => {
                        let image = textures.get(&key).and_then(|t| t.image.as_ref());
                        let Some(rgba) = image.and_then(|image| car::cabin::rgba_at_most(image, TINT_LEVEL)) else {
                            continue;
                        };
                        keys.push(key);
                        tints.images.push(rgba);
                        keys.len() - 1
                    }
                };
                for t in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                    let v = [t[0], t[1], t[2]].map(|i| &mesh.vertices[i as usize]);
                    tints.faces.push((slot, v.map(|v| Vec3::from(v.position)), v.map(|v| Vec2::from(v.uv0)), image));
                }
            }
        }
        tints
    }

    /// What window part `part`'s faces let through at chart point `at` of its chart `w`.
    fn through(&self, part: &str, w: &Windscreen, at: Vec2) -> f32 {
        let Some(slot) = damage::window_slot(part) else { return 1.0 };
        self.faces
            .iter()
            .filter(|face| face.0 == slot)
            .find_map(|(_, corners, uvs, image)| {
                let [a, b, c] = corners.map(|p| w.chart(p));
                let weights = barycentric(at, a, b, c)?;
                let uv = uvs[0] * weights[0] + uvs[1] * weights[1] + uvs[2] * weights[2];
                let (width, height, rgba) = &self.images[*image];
                let x = ((uv.x.rem_euclid(1.0) * *width as f32) as usize).min(width - 1);
                let y = ((uv.y.rem_euclid(1.0) * *height as f32) as usize).min(height - 1);
                let at = (y * width + x) * 4;
                Some(1.0 - printed(rgba[at..at + 4].try_into().unwrap()))
            })
            .unwrap_or(1.0)
    }

    /// What part `part`'s glass lets through over `glass`'s film, [`gpu::PANE_TINTS`] steps a cell, row by row.
    fn film_tints(&self, part: &str, glass: &Glass, w: &Windscreen) -> Vec<f32> {
        let [columns, rows] = model::FILM_CELLS.map(|n| n * gpu::PANE_TINTS);
        let (lo, hi) = (glass.film_corner(0, 0), glass.film_corner(model::FILM_CELLS[0], model::FILM_CELLS[1]));
        let points: Vec<Vec2> = (0..=rows)
            .flat_map(|row| (0..=columns).map(move |column| (column, row)))
            .map(|(column, row)| lo + (hi - lo) * Vec2::new(column as f32 / columns as f32, row as f32 / rows as f32))
            .collect();
        // Over the load's threads: one after another the five panes' took 0.22 s (the 208 Rally4's 4200 faces).
        in_parallel(&points, |&at| self.through(part, w, at))
    }
}

/// How much of a glass texel `rgba` is printed on the glass (a sun strip, a visor, a banner), as opaque, rather than a
/// tint, which the glass leaves out (`glass_printed` in `shader.wgsl`): by its alpha from 0.5, wholly at 0.75, or by
/// its colour's chroma from 0.3 to 0.45 whatever its alpha. Its alpha times that.
pub fn printed(rgba: [u8; 4]) -> f32 {
    let [r, g, b, a] = rgba.map(|c| f32::from(c) / 255.0);
    let chroma = r.max(g).max(b) - r.min(g).min(b);
    a * smoothstep(0.5, 0.75, a).max(smoothstep(0.3, 0.45, chroma))
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The film corners of `glass` on its chart `w`, row by row.
fn film_corners(glass: &Glass, w: &Windscreen) -> Vec<Corner> {
    let [columns, rows] = model::FILM_CELLS;
    let points: Vec<Vec2> =
        (0..=rows).flat_map(|row| (0..=columns).map(move |column| glass.film_corner(column, row))).collect();
    in_parallel(&points, |&at| Corner { point: w.point_near(at), edge: w.edge(at) })
}

/// A film corner of a pane seen from inside (`pane_cells`): its model-space point and how far inside the glass's
/// outline it lies ([`Windscreen::edge`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Corner {
    point: Vec3,
    edge: f32,
}

#[cfg(test)]
mod tests {
    use super::mud::pane_cells;
    use super::*;

    /// A flat windscreen 1.4 m wide and 0.8 m up its slope, leaning back like COROLLA's, as two triangles.
    fn flat() -> Windscreen {
        let up = Vec3::new(0.0, 0.53, 0.85) * 0.8;
        let (a, b) = (Vec3::new(0.7, 0.72, -2.13), Vec3::new(-0.7, 0.72, -2.13));
        Windscreen::new(&[[a, b, b + up], [a, b + up, a + up]]).unwrap()
    }

    #[test]
    fn the_chart_runs_right_and_up_the_glass_and_maps_back() {
        let w = flat();
        assert!((w.area - 1.12).abs() < 0.01);
        assert!(w.axes[0].x < -0.99, "across is to the driver's right, -x");
        assert!(w.axes[1].y > 0.5 && w.axes[1].z > 0.8, "up the slope, back toward the driver");
        assert!(w.axes[2].y > 0.8 && w.axes[2].z < -0.5, "out, up and forward");
        let p = Vec3::new(0.3, 0.72, -2.13) + Vec3::new(0.0, 0.53, 0.85) * 0.2;
        let at = w.chart(p);
        assert!(w.inside(at));
        assert!(w.point(at, 0.0).distance(p) < 1e-4);
        assert!(!w.inside(Vec2::new(0.0, 5.0)));
    }

    #[test]
    fn the_outline_is_the_glass_s_rim_not_the_edges_its_triangles_share() {
        let w = flat();
        assert_eq!(w.outline.len(), 4, "the diagonal is not on it");
        let [lo, hi] = w.bounds;
        let middle = (lo + hi) * 0.5;
        assert!((w.edge(middle) - 0.4).abs() < 1e-3, "half the 0.8 m height in from the top and the foot");
        assert!((w.edge(Vec2::new(middle.x, lo.y - 0.1)) + 0.1).abs() < 1e-3, "off the glass, negative");
        // Off the glass a point lies at the height of the nearest point on it: here, in the glass's plane.
        let off = w.point_near(Vec2::new(hi.x + 0.2, middle.y));
        assert!((off - w.origin).dot(w.axes[2]).abs() < 1e-4);
    }

    #[test]
    fn a_side_window_charts_level_across_and_up() {
        // A left front window: in the plane x = 0.7, leaning in 20 degrees at the top.
        let (lo, up) = (Vec3::new(0.7, 0.8, -1.5), Vec3::new(-0.17, 0.47, 0.0));
        let (a, b) = (lo, lo + Vec3::new(0.0, 0.0, 0.9));
        let w = Windscreen::side(&[[a, b, b + up], [a, b + up, a + up]], Vec3::X).unwrap();
        assert!(w.axes[0].z < -0.99, "across is forward, -z");
        assert!(w.axes[1].y > 0.9, "up the pane");
        assert!(w.axes[2].x > 0.9, "out, to the left");
    }

    /// A parked wiper's vertices and the ends of its rubber, in the chart: a hub 4 cm high at `hub`, an arm over the glass
    /// to the middle of a blade 40 cm long up to `tip`, which passes the hub `beside` it on the left.
    fn parked(w: &Windscreen, hub: Vec2, tip: Vec2, beside: f32) -> (Vec<Vec3>, [Vec2; 2]) {
        let straight = tip - hub;
        let along = Vec2::from_angle(straight.to_angle() - (beside / straight.length()).asin());
        let heel = tip - along * 0.4;
        let on = |from: Vec2, to: Vec2, k: usize| from.lerp(to, k as f32 / 20.0);
        let hub_round = (0..8).map(|k| (hub + Vec2::from_angle(k as f32 * 0.785) * 0.015, 0.04 * (k % 2) as f32));
        let arm = (0..=20).map(|k| (on(hub, heel.lerp(tip, 0.5), k), 0.03));
        let blade = (0..=20).flat_map(|k| [(on(heel, tip, k), 0.0), (on(heel, tip, k), 0.012)]);
        let vertices = hub_round.chain(arm).chain(blade).map(|(at, lift)| w.point(at, lift)).collect();
        (vertices, [heel, tip])
    }

    #[test]
    fn a_wiper_turns_about_its_spindle_and_wipes_along_its_rubber() {
        let w = flat();
        // The tip above the hub, and below it, as a curved windscreen's sides lie higher in the chart.
        for tip in [Vec2::new(0.42, -0.22), Vec2::new(0.42, -0.36)] {
            let hub = Vec2::new(-0.15, -0.3);
            let (vertices, rubber) = parked(&w, hub, tip, 0.05);
            // Its node there, or at the car's origin.
            for node in [w.point(hub, -0.02), Vec3::ZERO] {
                let wiper = wiper_of(&w, &vertices, node, SWEEPS[1]).unwrap();
                assert!(wiper.pivot.distance(hub) < 0.01, "{:?}", wiper.pivot);
                assert!(wiper.turn == 1.0);
                for (at, reach) in rubber.into_iter().zip(wiper.reach) {
                    let r = at.distance(hub);
                    assert!(wiper.at(r, 0.0).distance(at) < 0.005 && (r - reach).abs() < 0.03, "{wiper:?}, {at}");
                }
            }
        }
    }

    #[test]
    fn a_wiper_turns_about_the_glass_it_sweeps() {
        // The flat windscreen's halves swept back 12 cm at the sides; a wiper over the right half (chart +x).
        let up = Vec3::new(0.0, 0.53, 0.85) * 0.8;
        let (a, c, b) = (Vec3::new(0.7, 0.72, -2.01), Vec3::new(0.0, 0.72, -2.13), Vec3::new(-0.7, 0.72, -2.01));
        let w = Windscreen::new(&[[c, a, a + up], [c, a + up, c + up], [b, c, c + up], [b, c + up, b + up]]).unwrap();
        let pivot = Vec2::new(0.15, w.bounds[0].y + 0.05);
        let wiper = Wiper { pivot, reach: [0.05, 0.4], park: 0.0, offset: 0.0, bend: 0.0, turn: 1.0, sweep: 0.5 };
        let right = (c - b).cross(up).normalize();
        let axis = w.turning_axis(&wiper);
        assert!(axis.dot(right).abs() > 0.9999, "the right half's normal, {axis} {right}");
        assert!(axis.dot(w.axes[2]).abs() < 0.999, "not the chart's, 5 degrees off it");
    }

    #[test]
    fn a_sun_strip_on_the_glass_lets_little_through() {
        // The windscreen's faces with uv v 0 at the top, on a texture tinted below and a near-opaque strip on top.
        let up = Vec3::new(0.0, 0.53, 0.85) * 0.8;
        let (a, b) = (Vec3::new(0.7, 0.72, -2.13), Vec3::new(-0.7, 0.72, -2.13));
        let uv = |u: f32, v: f32| Vec2::new(u, v);
        let slot = damage::window_slot(WINDSCREEN).unwrap();
        let tints = Tints {
            faces: vec![
                (slot, [a, b, b + up], [uv(0.0, 1.0), uv(1.0, 1.0), uv(1.0, 0.0)], 0),
                (slot, [a, b + up, a + up], [uv(0.0, 1.0), uv(1.0, 0.0), uv(0.0, 0.0)], 0),
            ],
            images: vec![(1, 4, [[0, 0, 0, 240], [9, 9, 9, 30], [9, 9, 9, 30], [9, 9, 9, 30]].concat())],
        };
        let w = flat();
        let on = |up_the_glass: f32| w.chart(a.lerp(b, 0.5) + up * up_the_glass);
        assert!(tints.through(WINDSCREEN, &w, on(0.9)) < 0.1, "the strip");
        assert_eq!(tints.through(WINDSCREEN, &w, on(0.3)), 1.0, "the clear glass, its tint left out");
        assert_eq!(tints.through(WINDSCREEN, &w, Vec2::new(0.0, 5.0)), 1.0, "off the glass");
        assert_eq!(tints.through("i_window_lf", &w, on(0.9)), 1.0, "another window's faces");
        // The pane's samples find the strip's edge (three quarters up the glass) to a quarter of a cell.
        let glass = Glass::new(w.bounds, w.area, Vec::new(), 1);
        let samples = tints.film_tints(WINDSCREEN, &glass, &w);
        let [columns, rows] = model::FILM_CELLS.map(|n| n * gpu::PANE_TINTS);
        let [lo, hi] = w.bounds;
        let step = (hi.y - lo.y) / rows as f32;
        let strip: Vec<f32> = (0..=rows)
            .filter(|row| samples[row * (columns + 1) + columns / 2] < 0.5)
            .map(|row| lo.y + step * row as f32)
            .collect();
        let edge = on(0.75).y;
        let nearest = strip.iter().map(|y| (y - edge).abs()).fold(f32::MAX, f32::min);
        assert!(!strip.is_empty() && nearest <= step * 1.01, "{nearest} m from the edge, a step {step} m");
        // Packed 4 bits each, a cell's samples row by row from its low corner.
        let cells = pane_cells(&glass, &w, &film_corners(&glass, &w), &samples, 0.0);
        let packed = |d: &gpu::Drop| (0..25).map(|k| (d.tint[k / 8] >> (4 * (k % 8))) & 15).collect::<Vec<_>>();
        assert!(cells.iter().map(packed).any(|s| s.contains(&1) && s.contains(&15)), "strip 1/15, clear 15/15");
    }
}
