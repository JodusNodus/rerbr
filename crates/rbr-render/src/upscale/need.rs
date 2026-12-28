//! What upscaling each stage texture shows from the road (ours): the measure [`super::stage_plan`] upscales by. A texture
//! gains nothing where its own texels are already as fine as the screen's pixels (its mips stand in for the upscaled
//! top level), nor where they are so coarse that they stay a blur upscaled 4x ([`COARSE`]: a hill's colour map at metres
//! a texel).
//!
//! Per triangle: the texels per metre it has (its texture's size over its uv area and world area), against the pixels
//! per metre a frame `height` high needs at the triangle's nearest distance to the eye on the road (the driveline at
//! [`EYE`] above it, at least [`NEAR`] and at least the triangle's draw's near level of detail), times `2^-bias` for the
//! sharpened draws ([`MIP_MAP_BIAS`]). The field of view is the narrowest default's ([`coords::FOV_DEGREES`]). A triangle
//! weighs its area over that distance: the screen area it covers, over the stretch of road it is seen from. One large
//! for its distance is measured in pieces; an instanced model at its centre's distance per placement.

use crate::coords;
use crate::parallel::in_parallel;
use crate::stage::placed::Instance;
use crate::stage::{DrawState, Image, Layer, Lod, Stage, TextureRef, Vertex, LOD_BAND, LOD_DISTANCE, MIP_MAP_BIAS};
use glam::{Vec2, Vec3};
use rbr_formats::dds;
use std::collections::{BTreeMap, HashMap, HashSet};

/// How high above the driveline the eye is, metres: between the bonnet's and the chase camera's.
const EYE: f32 = 1.2;
/// The nearest the eye comes to any surface, metres.
const NEAR: f32 = 1.0;
/// The driveline is resampled to points at most this far apart, metres.
const STEP: f32 = 2.0;
/// The side of the grid the driveline's points are kept in, metres.
const CELL: f32 = 32.0;
/// How many rings of cells round a point are searched: past them a point is taken as `REACH * CELL` away, which is
/// nearer than it is, so it is magnified no less than it is.
const REACH: i32 = 8;
/// The magnification in a frame [`COARSE_HEIGHT`] high from which a texel is too coarse to upscale: 4x as fine it still
/// covers 8 pixels. The retail stages' road and object plates are under it over most of what they cover, the ground
/// colour maps of the converted and track maker stages (0.5 to 4 m a texel) over it (2026-12-28).
const COARSE: f32 = 32.0;
/// The frame height [`COARSE`] is meant at: a blur is as wide on the screen in any frame.
const COARSE_HEIGHT: f32 = 2160.0;
/// A triangle reaching further from its centre than this share of its distance, and than [`PIECE`] metres, is measured
/// in four, at most [`SPLITS`] times over.
const SPREAD: f32 = 0.5;
const PIECE: f32 = 2.0;
const SPLITS: u32 = 5;

/// What the road sees: the screen area of everything drawn outside the sky, and each texture's part in it.
#[derive(Debug, Default)]
pub struct View {
    pub area: f64,
    /// Not of multilayer materials; a texture with no measured triangle is absent.
    pub textures: BTreeMap<TextureRef, Seen>,
}

impl View {
    fn add(&mut self, other: View) {
        self.area += other.area;
        for (key, seen) in other.textures {
            self.textures.entry(key).or_default().add(seen);
        }
    }
}

/// The screen area a texture covers seen from the road, and how much of it upscaling sharpens.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Seen {
    /// All of it.
    area: f64,
    /// Where its texels are magnified, but not [`COARSE`].
    sharper: f64,
    /// Of that, where they are magnified over 2 times: 2x falls short of the screen's pixels.
    past_double: f64,
}

impl Seen {
    fn add(&mut self, other: Seen) {
        self.area += other.area;
        self.sharper += other.sharper;
        self.past_double += other.past_double;
    }

    /// The screen area upscaling sharpens.
    pub fn sharper(&self) -> f64 {
        self.sharper
    }

    /// The share of its screen area upscaling sharpens.
    pub fn sharper_share(&self) -> f64 {
        self.sharper / self.area
    }

    /// The share of its screen area 4x sharpens further than 2x.
    pub fn past_double_share(&self) -> f64 {
        self.past_double / self.area
    }
}

/// What the road sees of the stage in a frame `height` high; `None` without a driveline to see it from.
pub fn view(stage: &Stage, height: u32) -> Option<View> {
    let road = Road::new(&stage.driveline)?;
    let sizes: HashMap<TextureRef, Vec2> = stage
        .textures
        .iter()
        .filter_map(|(&key, texture)| {
            let Some(Image::Dds(bytes)) = texture.image.as_ref() else { return None };
            let header = dds::header(bytes).ok()?;
            Some((key, Vec2::new(header.width as f32, header.height as f32)))
        })
        .collect();
    let vertical = coords::vertical_fov(coords::FOV_DEGREES.to_radians(), 16.0 / 9.0);
    let pixels = |height: f32| height / (2.0 * (vertical * 0.5).tan());
    let measure =
        Measure { road: &road, sizes: &sizes, pixels: pixels(height as f32), coarse: pixels(COARSE_HEIGHT) / COARSE };

    let meshes: Vec<_> = stage.meshes.iter().filter(|mesh| mesh.layer != Layer::Sky).collect();
    let per_mesh = in_parallel(&meshes, |mesh| {
        let mut view = View::default();
        for draw in &mesh.draws {
            for triangle in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                let corners = [0, 1, 2].map(|i| &mesh.vertices[triangle[i] as usize]);
                measure.triangle(&draw.state, draw.lod, corners, &mut view);
            }
        }
        view
    });
    let groups: Vec<_> = stage.placed.groups.iter().filter(|group| group.layer != Layer::Sky).collect();
    let per_group = in_parallel(&groups, |group| {
        let model = &stage.placed.models[group.model];
        let instances = &stage.placed.instances[group.instances.start as usize..group.instances.end as usize];
        measure.model(&group.state, group.lod, &model.vertices, &model.indices, instances)
    });
    let mut all = View::default();
    per_mesh.into_iter().chain(per_group).for_each(|view| all.add(view));
    Some(all)
}

/// The driveline's points at [`EYE`] above it, in a grid over the ground plane, and the cells `REACH` times as large
/// that hold any.
struct Road {
    cells: HashMap<(i32, i32), Vec<Vec3>>,
    coarse: HashSet<(i32, i32)>,
}

impl Road {
    fn new(driveline: &[Vec3]) -> Option<Road> {
        let mut cells: HashMap<(i32, i32), Vec<Vec3>> = HashMap::new();
        let mut add = |p: Vec3| cells.entry(cell(p)).or_default().push(p + Vec3::Y * EYE);
        add(*driveline.first()?);
        for pair in driveline.windows(2) {
            let steps = (pair[0].distance(pair[1]) / STEP).ceil().max(1.0) as usize;
            for i in 1..=steps {
                add(pair[0].lerp(pair[1], i as f32 / steps as f32));
            }
        }
        let coarse = cells.keys().map(|&(x, z)| (x.div_euclid(REACH), z.div_euclid(REACH))).collect();
        Some(Road { cells, coarse })
    }

    /// The distance from `p` to the nearest eye point, at most `REACH * CELL`.
    fn distance(&self, p: Vec3) -> f32 {
        let (x, z) = cell(p);
        // No point in the coarse cells round `p`'s: all are past the reach, without searching its rings.
        let (cx, cz) = (x.div_euclid(REACH), z.div_euclid(REACH));
        if (-1..=1).all(|dx| (-1..=1).all(|dz| !self.coarse.contains(&(cx + dx, cz + dz)))) {
            return REACH as f32 * CELL;
        }
        let mut best = f32::INFINITY;
        for ring in 0..=REACH {
            // The points in the rings past this one are at least `ring * CELL` away.
            if best <= ring as f32 * CELL {
                return best;
            }
            for dx in -ring..=ring {
                for dz in -ring..=ring {
                    if dx.abs() != ring && dz.abs() != ring {
                        continue;
                    }
                    for q in self.cells.get(&(x + dx, z + dz)).into_iter().flatten() {
                        best = best.min(p.distance(*q));
                    }
                }
            }
        }
        best.min(REACH as f32 * CELL)
    }
}

fn cell(p: Vec3) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32)
}

struct Measure<'a> {
    road: &'a Road,
    sizes: &'a HashMap<TextureRef, Vec2>,
    /// Pixels per metre one metre from the eye.
    pixels: f32,
    /// The texels per metre one metre from the eye under which a texture is [`COARSE`].
    coarse: f32,
}

impl Measure<'_> {
    /// How `area` square metres at `texels` texels per metre and `distance` metres are seen in a draw of `state` and
    /// `lod`.
    fn of(&self, state: &DrawState, lod: Lod, texels: f32, distance: f32, area: f32) -> Seen {
        let near = match lod {
            Lod::Always | Lod::Near | Lod::Close => 0.0,
            Lod::Far => LOD_DISTANCE - LOD_BAND,
            Lod::Band { near, .. } => f32::from(near),
        };
        let bias = if state.mip_bias { (-MIP_MAP_BIAS).exp2() } else { 1.0 };
        let distance = distance.max(near).max(NEAR);
        let magnified = self.pixels * bias / (distance * texels);
        let area = f64::from(area / distance);
        let over = |sharper: bool| if sharper && distance * texels > self.coarse { area } else { 0.0 };
        Seen { area, sharper: over(magnified > 1.0), past_double: over(magnified > 2.0) }
    }

    /// The textures of `state` with their sizes and the uv each reads; none of a multilayer material's.
    fn slots<'s>(&'s self, state: &'s DrawState) -> impl Iterator<Item = (TextureRef, Vec2, usize)> + 's {
        (0..if state.layered() { 0 } else { 2 }).filter_map(move |slot| {
            let key = state.textures[slot]?;
            Some((key, *self.sizes.get(&key)?, slot))
        })
    }

    /// Adds one triangle to `view`.
    fn triangle(&self, state: &DrawState, lod: Lod, corners: [&Vertex; 3], view: &mut View) {
        let p = corners.map(|v| Vec3::from(v.position));
        let measured = self.slots(state).filter_map(|(key, size, slot)| {
            let texels = density(p, corners.map(|v| uv(v, slot)), size)?;
            Some((key, texels))
        });
        let measured: Vec<_> = measured.collect();
        self.pieces(p, SPLITS, &mut |distance, area| {
            view.area += self.of(state, lod, 1.0, distance, area).area;
            for &(key, texels) in &measured {
                view.textures.entry(key).or_default().add(self.of(state, lod, texels, distance, area));
            }
        });
    }

    /// Calls `each` with the distance to the road and the area of the triangle `p`, in pieces no larger than
    /// [`SPREAD`] allows, split at most `splits` times.
    fn pieces(&self, p: [Vec3; 3], splits: u32, each: &mut impl FnMut(f32, f32)) {
        let centre = (p[0] + p[1] + p[2]) / 3.0;
        let radius = p.iter().map(|q| q.distance(centre)).fold(0.0, f32::max);
        let distance = self.road.distance(centre);
        if splits == 0 || radius <= PIECE.max(SPREAD * distance) {
            return each(distance, (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5);
        }
        let [a, b, c] = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| (p[i] + p[j]) * 0.5);
        for piece in [[p[0], a, c], [a, p[1], b], [c, b, p[2]], [a, b, c]] {
            self.pieces(piece, splits - 1, each);
        }
    }

    /// What the road sees of one instanced model over its placements `instances`.
    fn model(&self, state: &DrawState, lod: Lod, vertices: &[Vertex], indices: &[u32], instances: &[Instance]) -> View {
        let mut view = View::default();
        if vertices.is_empty() {
            return view;
        }
        let points: Vec<Vec3> = vertices.iter().map(|v| Vec3::from(v.position)).collect();
        let centre = points.iter().sum::<Vec3>() / points.len() as f32;
        let radius = points.iter().map(|q| q.distance(centre)).fold(0.0, f32::max);
        // Each placement's scale, taken as uniform, and its distance: not nearer than the model reaches halfway.
        let placed: Vec<(f32, f32)> = instances
            .iter()
            .map(|instance| {
                let [x, y, z] = instance.rows.map(|r| Vec3::new(r[0], r[1], r[2]));
                let column = |c: usize| Vec3::new(x[c], y[c], z[c]);
                let scale = column(0).cross(column(1)).dot(column(2)).abs().cbrt().max(1e-6);
                let at = Vec3::new(
                    x.dot(centre) + instance.rows[0][3],
                    y.dot(centre) + instance.rows[1][3],
                    z.dot(centre) + instance.rows[2][3],
                );
                (scale, self.road.distance(at).max(radius * scale * 0.5))
            })
            .collect();
        let area = |p: [Vec3; 3]| (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
        let triangles = || indices.chunks_exact(3).map(|t| [0, 1, 2].map(|i| &vertices[t[i] as usize]));
        let whole: f32 = triangles().map(|corners| area(corners.map(|v| Vec3::from(v.position)))).sum();
        for &(scale, distance) in &placed {
            view.area += self.of(state, lod, 1.0, distance, whole * scale * scale).area;
        }
        for (key, size, slot) in self.slots(state) {
            // The model's area by its texels per metre, in its own metres, to a quarter of an octave.
            let mut areas: BTreeMap<i32, f32> = BTreeMap::new();
            for corners in triangles() {
                let p = corners.map(|v| Vec3::from(v.position));
                if let Some(texels) = density(p, corners.map(|v| uv(v, slot)), size) {
                    *areas.entry((texels.log2() * 4.0).round() as i32).or_default() += area(p);
                }
            }
            for (&step, &area) in &areas {
                let texels = (step as f32 / 4.0).exp2();
                for &(scale, distance) in &placed {
                    let part = self.of(state, lod, texels / scale, distance, area * scale * scale);
                    view.textures.entry(key).or_default().add(part);
                }
            }
        }
        view
    }
}

fn uv(v: &Vertex, slot: usize) -> Vec2 {
    Vec2::from(if slot == 0 { v.uv0 } else { v.uv1 })
}

/// Texels per metre on a triangle at `p` with uvs `uv` into a texture `size` texels; `None` for a degenerate one.
fn density(p: [Vec3; 3], uv: [Vec2; 3], size: Vec2) -> Option<f32> {
    let world = (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
    let texels = ((uv[1] - uv[0]) * size).perp_dot((uv[2] - uv[0]) * size).abs() * 0.5;
    (world > 1e-6 && texels > 1e-6).then(|| (texels / world).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_is_texels_per_metre() {
        let p = [Vec3::ZERO, Vec3::X * 2.0, Vec3::Z * 2.0];
        let uv = [Vec2::ZERO, Vec2::X, Vec2::Y];
        assert_eq!(density(p, uv, Vec2::splat(512.0)), Some(256.0));
        assert_eq!(density([Vec3::ZERO; 3], uv, Vec2::splat(512.0)), None);
    }

    #[test]
    fn the_road_is_searched_out_to_its_reach() {
        let road = Road::new(&[Vec3::ZERO, Vec3::X * 100.0]).unwrap();
        assert!((road.distance(Vec3::new(50.0, EYE + 10.0, 0.0)) - 10.0).abs() < 1e-4);
        assert!((road.distance(Vec3::new(50.0, EYE, 40.0)) - 40.0).abs() < 1e-4);
        assert_eq!(road.distance(Vec3::new(50.0, 0.0, 5000.0)), REACH as f32 * CELL);
        assert!(Road::new(&[]).is_none());
    }
}
