//! How far each stage texture's top level is magnified on screen when seen from the road (ours): the measure
//! [`super::stage_plan`] upscales by. A texture never magnified gains nothing upscaled, since its mips stand in for the
//! upscaled top level.
//!
//! Per triangle: the texels per metre it has (its texture's size over its uv area and world area), against the pixels
//! per metre a frame `height` high needs at the triangle's nearest distance to the eye on the road (the driveline at
//! [`EYE`] above it, at least [`NEAR`] and at least the triangle's draw's near level of detail), times `2^-bias` for the
//! sharpened draws ([`MIP_MAP_BIAS`]). The field of view is the narrowest default's ([`coords::FOV_DEGREES`]); an
//! instanced model's least dense triangle stands for all of it, at its bounding sphere's nearest point.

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

/// The most each stage texture's top level is magnified, texels needed per texel it has, over every triangle drawn
/// with it outside the sky; `None` without a driveline to see it from. A texture with no measured triangle is absent.
pub fn magnification(stage: &Stage, height: u32) -> Option<BTreeMap<TextureRef, f32>> {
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
    let pixels = height as f32 / (2.0 * (vertical * 0.5).tan());
    let measure = Measure { road: &road, sizes: &sizes, pixels };

    let meshes: Vec<_> = stage.meshes.iter().filter(|mesh| mesh.layer != Layer::Sky).collect();
    let per_mesh = in_parallel(&meshes, |mesh| {
        let mut most = BTreeMap::new();
        for draw in &mesh.draws {
            let triangles = mesh.indices[draw.indices.clone()].chunks_exact(3);
            for triangle in triangles {
                let corners = [0, 1, 2].map(|i| &mesh.vertices[triangle[i] as usize]);
                measure.triangle(&draw.state, draw.lod, corners, &mut most);
            }
        }
        most
    });
    let groups: Vec<_> = stage.placed.groups.iter().filter(|group| group.layer != Layer::Sky).collect();
    let per_group = in_parallel(&groups, |group| {
        let model = &stage.placed.models[group.model];
        let instances = &stage.placed.instances[group.instances.start as usize..group.instances.end as usize];
        measure.model(&group.state, group.lod, &model.vertices, &model.indices, instances)
    });
    let mut most: BTreeMap<TextureRef, f32> = BTreeMap::new();
    for (key, m) in per_mesh.into_iter().chain(per_group).flatten() {
        let entry = most.entry(key).or_insert(0.0);
        *entry = entry.max(m);
    }
    Some(most)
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
}

impl Measure<'_> {
    /// The magnification of a surface `texels` texels per metre at `distance` metres in a draw of `state` and `lod`.
    fn of(&self, state: &DrawState, lod: Lod, texels: f32, distance: f32) -> f32 {
        let near = match lod {
            Lod::Always | Lod::Near | Lod::Close => 0.0,
            Lod::Far => LOD_DISTANCE - LOD_BAND,
            Lod::Band { near, .. } => f32::from(near),
        };
        let bias = if state.mip_bias { (-MIP_MAP_BIAS).exp2() } else { 1.0 };
        self.pixels * bias / (distance.max(near).max(NEAR) * texels)
    }

    /// The textures of `state` with their sizes and the uv each reads.
    fn slots<'s>(&'s self, state: &'s DrawState) -> impl Iterator<Item = (TextureRef, Vec2, usize)> + 's {
        (0..2).filter_map(move |slot| {
            let key = state.textures[slot]?;
            Some((key, *self.sizes.get(&key)?, slot))
        })
    }

    /// Raises `most` by one triangle's magnifications.
    fn triangle(&self, state: &DrawState, lod: Lod, corners: [&Vertex; 3], most: &mut BTreeMap<TextureRef, f32>) {
        let p = corners.map(|v| Vec3::from(v.position));
        let centre = (p[0] + p[1] + p[2]) / 3.0;
        let radius = p.iter().map(|q| q.distance(centre)).fold(0.0, f32::max);
        let distance = self.road.distance(centre) - radius;
        for (key, size, slot) in self.slots(state) {
            let Some(texels) = density(p, corners.map(|v| uv(v, slot)), size) else { continue };
            let m = self.of(state, lod, texels, distance);
            let entry = most.entry(key).or_insert(0.0);
            *entry = entry.max(m);
        }
    }

    /// One instanced model's magnifications over its placements `instances`.
    fn model(
        &self,
        state: &DrawState,
        lod: Lod,
        vertices: &[Vertex],
        indices: &[u32],
        instances: &[Instance],
    ) -> BTreeMap<TextureRef, f32> {
        let mut most = BTreeMap::new();
        if vertices.is_empty() {
            return most;
        }
        let points: Vec<Vec3> = vertices.iter().map(|v| Vec3::from(v.position)).collect();
        let centre = points.iter().sum::<Vec3>() / points.len() as f32;
        let radius = points.iter().map(|q| q.distance(centre)).fold(0.0, f32::max);
        for (key, size, slot) in self.slots(state) {
            // The least dense triangle, in the model's own metres.
            let least = indices
                .chunks_exact(3)
                .filter_map(|t| {
                    let corners = [0, 1, 2].map(|i| &vertices[t[i] as usize]);
                    density(corners.map(|v| Vec3::from(v.position)), corners.map(|v| uv(v, slot)), size)
                })
                .fold(f32::INFINITY, f32::min);
            if !least.is_finite() {
                continue;
            }
            let m = instances
                .iter()
                .map(|instance| {
                    let [x, y, z] = instance.rows.map(|r| Vec3::new(r[0], r[1], r[2]));
                    let column = |c: usize| Vec3::new(x[c], y[c], z[c]);
                    // The placement's scale, taken as uniform.
                    let scale = column(0).cross(column(1)).dot(column(2)).abs().cbrt().max(1e-6);
                    let at = Vec3::new(
                        x.dot(centre) + instance.rows[0][3],
                        y.dot(centre) + instance.rows[1][3],
                        z.dot(centre) + instance.rows[2][3],
                    );
                    self.of(state, lod, least / scale, self.road.distance(at) - radius * scale)
                })
                .fold(0.0, f32::max);
            most.insert(key, m);
        }
        most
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
