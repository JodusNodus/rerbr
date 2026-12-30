//! How much of a stage's road the sun reaches from a direction (ours), for where golden hour's sun stands
//! (`relight::Clock::golden`): the share of points along the driveline, [`HEIGHT`] over it, whose ray toward the sun
//! meets none of what casts the sun's shadows (`renderer::shadows`). That is the world's draws that write depth and do
//! not blend, less the far level of detail and our grass (`Lod::Close`), their cut-out texels letting the ray through
//! (`foliage::Cut`); and the backdrop but a sky dome, [`crate::sun::backdrop_drop`] lower as in the sun's maps. The
//! stage's own grass tufts, which cast no sun shadow either, block the rays here: telling them from the other plants
//! (`foliage::with_plants`) took 50 s on 580 Helette, the probe about a second. On the CPU at load, before the renderer
//! is built: the sun stays where it is for the drive.

use crate::foliage::{self, Cut};
use crate::parallel::in_parallel;
use crate::renderer::cutout;
use crate::stage::placed::{boxes_union, Model};
use crate::stage::{Draw, Layer, Lod, Stage, TextureRef, Vertex};
use glam::{Mat3, Vec2, Vec3, Vec3Swizzles};
use std::collections::HashMap;

/// The points' spacing along the driveline, metres.
const SPACING: f32 = 10.0;
/// The points' height over the driveline, metres: about a car's middle.
const HEIGHT: f32 = 1.0;
/// The grid's cell, metres, at the least: wider where the stage is more than [`CELLS`] of them across.
const CELL: f32 = 8.0;
const CELLS: f32 = 2048.0;

/// The triangles a [`Tree`]'s last boxes hold at the most.
const LEAF: usize = 4;
/// How much wider than its triangles a [`Tree`]'s box is, metres in the model: past the rounding of a ray from kilometres
/// off.
const SLACK: f32 = 0.01;

/// A triangle that may stand in the sun's way: its mesh, its first index, and its cut-out texture.
#[derive(Clone, Copy)]
struct Blocker {
    mesh: u32,
    first: u32,
    cut: Option<TextureRef>,
}

/// An instanced placement ([`crate::stage::placed`]) that may: its group and its instance. A stage has hundreds of
/// millions of placed triangles (Tossa's one bush: 5,380, 41,277 times), so they are found in the model's own [`Tree`].
#[derive(Clone, Copy)]
struct Placement {
    group: u32,
    instance: u32,
}

/// A stage's road points and what stands between them and the sun: the stage's own triangles, its placements and the
/// backdrop's triangles.
pub struct Sunlit<'a> {
    stage: &'a Stage,
    cuts: HashMap<TextureRef, Cut>,
    points: Vec<Vec3>,
    world: Grid<Blocker>,
    placed: Grid<Placement>,
    /// By model; empty for those without a placement in `placed`.
    trees: Vec<Tree>,
    backdrop: Grid<Blocker>,
}

/// A model's triangles in boxes within boxes, for the few a ray can meet.
#[derive(Default)]
struct Tree {
    /// The first is the whole model's; a box's two halves are the one after it and its `next`.
    boxes: Vec<TreeBox>,
    /// The triangles' first indices, by box.
    firsts: Vec<u32>,
}

struct TreeBox {
    low: Vec3,
    high: Vec3,
    /// `Ok`: the second half; `Err`: no halves, these of [`Tree::firsts`].
    next: Result<u32, (u32, u32)>,
}

/// Blockers by the cells of a grid over x and z that their boxes cover, and each cell's highest point.
struct Grid<T> {
    blockers: Vec<T>,
    low: Vec2,
    cell: f32,
    size: [usize; 2],
    /// Cell `i`'s blockers are `items[starts[i]..starts[i + 1]]`.
    starts: Vec<u32>,
    items: Vec<u32>,
    top: Vec<f32>,
    highest: f32,
}

impl<'a> Sunlit<'a> {
    /// `stage`'s (its textures loaded, `Stage::load_textures`).
    pub fn of(stage: &'a Stage) -> Sunlit<'a> {
        let cuts = foliage::cut_out(stage, cutout);
        let over = crate::sky_dome::Over::of(&stage.meshes, &stage.driveline);
        let (mut blockers, mut backdrop) = (Vec::new(), Vec::new());
        for (m, mesh) in stage.meshes.iter().enumerate() {
            let back = match mesh.layer {
                Layer::Solid => false,
                Layer::Sky if !over.as_ref().is_some_and(|o| o.roofed_by(mesh)) => true,
                _ => continue,
            };
            let casts = |draw: &&Draw| {
                (draw.state.depth_write || back) && !draw.state.blend && !matches!(draw.lod, Lod::Close | Lod::Far)
            };
            for draw in mesh.draws.iter().filter(casts) {
                let cut = draw.state.textures[0].filter(|texture| cutout(&draw.state) && cuts.contains_key(texture));
                let into = if back { &mut backdrop } else { &mut blockers };
                into.extend(draw.indices.clone().step_by(3).map(|first| Blocker {
                    mesh: m as u32,
                    first: first as u32,
                    cut,
                }));
            }
        }
        let placed = &stage.placed;
        let mut trees: Vec<Tree> = placed.models.iter().map(|_| Tree::default()).collect();
        let mut placements = Vec::new();
        for (g, group) in placed.groups.iter().enumerate().filter(|(_, g)| g.layer == Layer::Solid) {
            let state = &group.state;
            if !state.depth_write || state.blend || matches!(group.lod, Lod::Close | Lod::Far) {
                continue;
            }
            if trees[group.model].boxes.is_empty() {
                trees[group.model] = Tree::of(&placed.models[group.model]);
            }
            placements.extend(group.instances.clone().map(|instance| Placement { group: g as u32, instance }));
        }
        let triangle = |b: &Blocker| around(corners(stage, b));
        let placement = |p: &Placement| {
            let whole = trees[placed.groups[p.group as usize].model].boxes.first()?;
            let ends = [whole.low, whole.high];
            let corner = |k: usize| Vec3::new(ends[k & 1].x, ends[k >> 1 & 1].y, ends[k >> 2].z);
            Some(around(std::array::from_fn::<_, 8, _>(|k| place(stage, p.instance, corner(k)))))
        };
        placements.retain(|p| placement(p).is_some());
        let world = Grid::of(blockers, triangle);
        let backdrop = Grid::of(backdrop, triangle);
        let placed = Grid::of(placements, |p| placement(p).expect("a model with triangles"));
        Sunlit { stage, cuts, points: points(&stage.driveline), world, placed, trees, backdrop }
    }

    /// The share of the road points the sun `toward` reaches; all of them on a stage without a driveline.
    pub fn share(&self, toward: Vec3) -> f32 {
        if self.points.is_empty() {
            return 1.0;
        }
        let toward = toward.normalize();
        let drop = crate::sun::backdrop_drop(-toward);
        let stops = |b: &Blocker, from: Vec3| {
            let mesh = &self.stage.meshes[b.mesh as usize];
            self.stops(corners(self.stage, b), (&mesh.vertices, &mesh.indices), (b.first, b.cut), from, toward)
        };
        let placed = |p: &Placement, from: Vec3| self.placement_stops(p, from, toward);
        let lit = in_parallel(&self.points, |&p| {
            !self.world.blocks(p, toward, stops)
                && !self.placed.blocks(p, toward, placed)
                && !self.backdrop.blocks(p - drop, toward, stops)
        });
        lit.iter().filter(|&&lit| lit).count() as f32 / self.points.len() as f32
    }

    /// Whether the placement stops the ray from `from` along `dir`. Its model's tree picks the triangles, which are met
    /// where they are placed.
    fn placement_stops(&self, p: &Placement, from: Vec3, dir: Vec3) -> bool {
        let group = &self.stage.placed.groups[p.group as usize];
        let model = &self.stage.placed.models[group.model];
        let cut = group.state.textures[0].filter(|_| cutout(&group.state));
        let rows = &self.stage.placed.instances[p.instance as usize].rows;
        let turn = Mat3::from_cols_array_2d(&rows.map(|r| [r[0], r[1], r[2]])).transpose().inverse();
        let local = (turn * (from - Vec3::from(rows.map(|r| r[3]))), turn * dir);
        self.trees[group.model].any(local.0, local.1, |first| {
            let corner = |k: usize| Vec3::from(model.vertices[model.indices[first as usize + k] as usize].position);
            let corners = [0, 1, 2].map(|k| place(self.stage, p.instance, corner(k)));
            self.stops(corners, (&model.vertices, &model.indices), (first, cut), from, dir)
        })
    }

    /// Whether the triangle at index `first`, placed at `corners`, stops the ray from `from` along `dir`: it meets the
    /// triangle at an opaque texel.
    fn stops(
        &self,
        corners: [Vec3; 3],
        (vertices, indices): (&[Vertex], &[u32]),
        (first, cut): (u32, Option<TextureRef>),
        from: Vec3,
        dir: Vec3,
    ) -> bool {
        let Some((u, v)) = meet(corners, from, dir) else { return false };
        let Some(cut) = cut.and_then(|texture| self.cuts.get(&texture)) else { return true };
        let uv = |k: usize| Vec2::from(vertices[indices[first as usize + k] as usize].uv0);
        !cut.clear_at((uv(0) * (1.0 - u - v) + uv(1) * u + uv(2) * v).to_array())
    }
}

impl Tree {
    fn of(model: &Model) -> Tree {
        let mut triangles: Vec<(u32, [Vec3; 2])> = (0..model.indices.len() as u32 / 3)
            .map(|t| {
                let corner = |k: u32| model.vertices[model.indices[(3 * t + k) as usize] as usize].position;
                let (low, high) = around([0, 1, 2].map(|k| Vec3::from(corner(k))));
                (3 * t, [low, high])
            })
            .collect();
        let mut tree = Tree::default();
        if !triangles.is_empty() {
            tree.split(&mut triangles, 0);
        }
        tree.firsts = triangles.iter().map(|t| t.0).collect();
        tree
    }

    /// Adds the box of `triangles`, which are [`Tree::firsts`] from `start`, and its halves: their middles either side of
    /// the median on the longest axis.
    fn split(&mut self, triangles: &mut [(u32, [Vec3; 2])], start: u32) {
        let (low, high) = boxes_union(triangles.iter().map(|t| (t.1[0], t.1[1])));
        let at = self.boxes.len();
        let slack = Vec3::splat(SLACK);
        let own = Err((start, start + triangles.len() as u32));
        self.boxes.push(TreeBox { low: low - slack, high: high + slack, next: own });
        if triangles.len() <= LEAF {
            return;
        }
        let axis = (high - low).max_position();
        let half = triangles.len() / 2;
        let middle = |t: &(u32, [Vec3; 2])| t.1[0][axis] + t.1[1][axis];
        triangles.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
        let (one, other) = triangles.split_at_mut(half);
        self.split(one, start);
        self.boxes[at].next = Ok(self.boxes.len() as u32);
        self.split(other, start + half as u32);
    }

    /// Whether `stops` holds for a triangle whose box the ray from `from` along `dir` enters.
    fn any(&self, from: Vec3, dir: Vec3, stops: impl Fn(u32) -> bool) -> bool {
        let over = dir.recip();
        // A box waits for each halving, and a model has less than 2^32 triangles.
        let (mut waiting, mut count) = ([0u32; 33], 1);
        while count > 0 {
            count -= 1;
            let at = waiting[count];
            let b = &self.boxes[at as usize];
            let (one, other) = ((b.low - from) * over, (b.high - from) * over);
            // `min` and `max` skip the NaN of a ray in the plane of a side.
            let (enter, leave) = (one.min(other).max_element(), one.max(other).min_element());
            if enter > leave || leave < 0.0 {
                continue;
            }
            match b.next {
                Ok(next) => {
                    waiting[count] = next;
                    waiting[count + 1] = at + 1;
                    count += 2;
                }
                Err((start, end)) => {
                    if self.firsts[start as usize..end as usize].iter().any(|&first| stops(first)) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

impl<T> Grid<T> {
    /// Whether a blocker `stops` the ray from `from` along `dir` (up): the cells it crosses, in order, until
    /// it is over the highest of them or past the grid (Amanatides and Woo's walk).
    fn blocks(&self, from: Vec3, dir: Vec3, stops: impl Fn(&T, Vec3) -> bool) -> bool {
        let g = self;
        if g.blockers.is_empty() {
            return false;
        }
        let at = (from.xz() - g.low) / g.cell;
        let (mut x, mut z) = (at.x.floor() as i64, at.y.floor() as i64);
        let end = (g.highest - from.y) / dir.y.max(1e-4);
        let step = |d: f32| if d > 0.0 { 1 } else { -1 };
        let (sx, sz) = (step(dir.x), step(dir.z));
        let cross = |c: i64, s: i64, o: f32, d: f32| {
            let edge = (c + i64::from(s > 0)) as f32;
            if d == 0.0 {
                f32::INFINITY
            } else {
                (edge - o) * g.cell / d
            }
        };
        let (mut tx, mut tz) = (cross(x, sx, at.x, dir.x), cross(z, sz, at.y, dir.z));
        let (dx, dz) = (g.cell / dir.x.abs(), g.cell / dir.z.abs());
        let mut enter = 0.0f32;
        while enter <= end {
            let past = |c: i64, s: i64, size: usize| if s > 0 { c >= size as i64 } else { c < 0 };
            if past(x, sx, g.size[0]) || past(z, sz, g.size[1]) {
                return false;
            }
            // A ray may start beside the grid and come onto it.
            let on = x >= 0 && z >= 0 && x < g.size[0] as i64 && z < g.size[1] as i64;
            let cell = if on { z as usize * g.size[0] + x as usize } else { 0 };
            if on && g.top[cell] >= from.y + dir.y * enter {
                let items = &g.items[g.starts[cell] as usize..g.starts[cell + 1] as usize];
                if items.iter().any(|&i| stops(&self.blockers[i as usize], from)) {
                    return true;
                }
            }
            if tx < tz {
                (x, enter, tx) = (x + sx, tx, tx + dx);
            } else {
                (z, enter, tz) = (z + sz, tz, tz + dz);
            }
        }
        false
    }

    fn empty() -> Grid<T> {
        Grid {
            blockers: Vec::new(),
            low: Vec2::ZERO,
            cell: CELL,
            size: [0, 0],
            starts: vec![0],
            items: Vec::new(),
            top: Vec::new(),
            highest: 0.0,
        }
    }

    /// `blockers`, whose boxes `bounds` gives.
    fn of(blockers: Vec<T>, bounds: impl Fn(&T) -> (Vec3, Vec3)) -> Grid<T> {
        let boxes: Vec<(Vec3, Vec3)> = blockers.iter().map(bounds).collect();
        if boxes.is_empty() {
            return Grid::empty();
        }
        let (low, high) = boxes_union(boxes.iter().copied());
        let span = (high - low).xz();
        let cell = CELL.max(span.max_element() / CELLS);
        let size = [(span.x / cell) as usize + 1, (span.y / cell) as usize + 1];
        let cells = |(l, h): (Vec3, Vec3)| {
            let at = |p: Vec3| (((p.x - low.x) / cell) as usize, ((p.z - low.z) / cell) as usize);
            let ((x0, z0), (x1, z1)) = (at(l), at(h));
            (z0..=z1.min(size[1] - 1)).flat_map(move |z| (x0..=x1.min(size[0] - 1)).map(move |x| z * size[0] + x))
        };
        let mut counts = vec![0u32; size[0] * size[1] + 1];
        let mut top = vec![f32::MIN; size[0] * size[1]];
        for &b in &boxes {
            for i in cells(b) {
                counts[i + 1] += 1;
                top[i] = top[i].max(b.1.y);
            }
        }
        for i in 1..counts.len() {
            counts[i] += counts[i - 1];
        }
        let mut items = vec![0u32; counts[counts.len() - 1] as usize];
        let mut fill = counts.clone();
        for (k, &b) in boxes.iter().enumerate() {
            for i in cells(b) {
                items[fill[i] as usize] = k as u32;
                fill[i] += 1;
            }
        }
        Grid { blockers, low: low.xz(), cell, size, starts: counts, items, top, highest: high.y }
    }
}

/// Blocker `b`'s corners.
fn corners(stage: &Stage, b: &Blocker) -> [Vec3; 3] {
    let mesh = &stage.meshes[b.mesh as usize];
    [0, 1, 2].map(|k| Vec3::from(mesh.vertices[mesh.indices[b.first as usize + k] as usize].position))
}

/// The model's point `p` in the stage, by the placement's rows.
fn place(stage: &Stage, instance: u32, p: Vec3) -> Vec3 {
    let rows = &stage.placed.instances[instance as usize].rows;
    Vec3::from(rows.map(|r| r[0] * p.x + r[1] * p.y + r[2] * p.z + r[3]))
}

/// The box around `points`.
fn around<const N: usize>(points: [Vec3; N]) -> (Vec3, Vec3) {
    boxes_union(points.map(|p| (p, p)))
}

/// Points [`SPACING`] apart along `driveline`, [`HEIGHT`] over it.
fn points(driveline: &[Vec3]) -> Vec<Vec3> {
    let mut out = Vec::new();
    let mut along = 0.0;
    for pair in driveline.windows(2) {
        let length = pair[0].distance(pair[1]);
        while along < length {
            out.push(pair[0].lerp(pair[1], along / length) + Vec3::Y * HEIGHT);
            along += SPACING;
        }
        along -= length;
    }
    out
}

/// Where the ray from `from` along `dir` meets the triangle `[a, b, c]` ahead of it, as the weights of `b` and `c`
/// (Möller and Trumbore), from either side.
fn meet([a, b, c]: [Vec3; 3], from: Vec3, dir: Vec3) -> Option<(f32, f32)> {
    let (e1, e2) = (b - a, c - a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = (from - a) / det;
    let u = s.dot(p);
    let q = s.cross(e1);
    let v = dir.dot(q);
    let t = e2.dot(q);
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 1e-3).then_some((u, v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::placed::{Builder, Instance};
    use crate::stage::testing::flat;
    use crate::stage::DrawState;
    use glam::{EulerRot, Mat4, Quat};

    #[test]
    fn a_ray_meets_a_triangle_ahead_from_either_side() {
        let t = [Vec3::new(-1.0, 5.0, -1.0), Vec3::new(1.0, 5.0, -1.0), Vec3::new(0.0, 5.0, 1.0)];
        assert!(meet(t, Vec3::ZERO, Vec3::Y).is_some());
        assert!(meet(t, Vec3::new(0.0, 10.0, 0.0), -Vec3::Y).is_some());
        assert!(meet(t, Vec3::ZERO, -Vec3::Y).is_none());
        assert!(meet(t, Vec3::new(3.0, 0.0, 0.0), Vec3::Y).is_none());
    }

    #[test]
    fn a_placement_blocks_the_rays_its_triangles_do_where_they_stand() {
        // A crown of small triangles round a hollow, placed turned, leaning, flattened and mirrored.
        let mut seed = 7u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
        };
        let mut near = |at: Vec3, by: f32| at + Vec3::new(random(), random(), random()) * by;
        let triangles: Vec<[Vec3; 3]> = (0..400)
            .map(|_| {
                let at = near(Vec3::ZERO, 2.0).normalize() * 3.0 + Vec3::Y * 4.0;
                [near(at, 0.8), near(at, 0.8), near(at, 0.8)]
            })
            .collect();
        let state = DrawState { depth_write: true, ..Default::default() };
        let model = flat(&triangles, Vec3::Y, state);
        let places = [
            Mat4::from_scale_rotation_translation(
                Vec3::new(1.4, 0.7, 1.1),
                Quat::from_euler(EulerRot::YXZ, 0.9, 0.4, -0.3),
                Vec3::new(30.0, 1.0, 12.0),
            ),
            Mat4::from_translation(Vec3::new(55.0, -2.0, -9.0)) * Mat4::from_scale(Vec3::new(-1.0, 1.5, 1.0)),
        ];
        let driveline = vec![Vec3::new(-200.0, 0.0, 3.0), Vec3::new(300.0, 0.0, 3.0)];
        let mut builder = Builder::default();
        let whole = Lod::Always;
        let of = builder
            .model(0, Layer::Solid, || Model { vertices: model.vertices.clone(), indices: model.indices.clone() });
        for place in &places {
            let instance = Instance::new(&place.to_cols_array(), Vec3::Y, false);
            builder.add((of, (0, 0), whole, false), (Layer::Solid, state), instance, (Vec3::ZERO, Vec3::ONE));
        }
        let placed = Stage { driveline: driveline.clone(), placed: builder.finish(), ..Default::default() };
        let stand = |m: &Mat4| triangles.iter().map(|t| t.map(|p| m.transform_point3(p))).collect::<Vec<_>>();
        let meshes = vec![flat(&places.iter().flat_map(stand).collect::<Vec<_>>(), Vec3::Y, state)];
        let standing = Stage { driveline, meshes, ..Default::default() };
        let (placed, standing) = (Sunlit::of(&placed), Sunlit::of(&standing));
        let points: Vec<Vec3> = (0..500).map(|i| Vec3::new(i as f32 * 0.4 - 80.0, 1.0, 3.0)).collect();
        let (mut met, mut missed) = (0, 0);
        for k in 0..12 {
            let (up, round) = (0.08 + 0.06 * (k / 4) as f32, k as f32 * 0.55 - 3.0);
            let toward = Vec3::new(up.cos() * round.cos(), up.sin(), up.cos() * round.sin());
            for &p in &points {
                let stops = |b: &Placement, from: Vec3| placed.placement_stops(b, from, toward);
                let other = |b: &Blocker, from: Vec3| meet(corners(standing.stage, b), from, toward).is_some();
                let blocked = placed.placed.blocks(p, toward, stops);
                assert_eq!(blocked, standing.world.blocks(p, toward, other), "from {p} toward {toward}");
                *(if blocked { &mut met } else { &mut missed }) += 1;
            }
        }
        assert!(met > 50 && missed > 50, "{met} met, {missed} missed");
    }

    #[test]
    fn the_points_lie_evenly_along_the_driveline() {
        let line = [Vec3::ZERO, Vec3::new(15.0, 0.0, 0.0), Vec3::new(15.0, 0.0, 25.0)];
        let p = points(&line);
        assert_eq!(p.len(), 4);
        assert!((p[2] - Vec3::new(15.0, HEIGHT, 5.0)).length() < 1e-4);
    }
}
