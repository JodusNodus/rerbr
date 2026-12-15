//! A BTB stage's instanced placements (`ReRbrInstanced=1`, [`super::btb`]): each mesh's vertices stored once, in its own
//! space, and a transform per placement ([`Instance`]) that the vertex shader applies (`vs_main_placed`), where the
//! other placements are expanded into world-space vertices.

use super::mesh::{Bounds, DrawState, Layer, Lod, Vertex};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::collections::HashMap;
use std::ops::Range;

/// The instanced placements of a stage.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Placed {
    pub models: Vec<Model>,
    /// Drawn like meshes: by layer, cell and band.
    pub groups: Vec<Group>,
    /// Every group's placements, each group's in a range of its own ([`Group::instances`]).
    pub instances: Vec<Instance>,
}

/// One mesh in its own space.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// As the mesh's placements would be expanded, but untransformed: positions and normals local, colour's alpha the
    /// lerp weight, the rest of the colour left to the instance's light ([`Instance::place`]).
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// A model's placements of one cell and band, drawn in one layer with one state.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub model: usize,
    pub layer: Layer,
    pub state: DrawState,
    pub lod: Lod,
    /// Casts into the sun's near cascades ([`super::Mesh::sun_cascades`]).
    pub sun_cascades: bool,
    /// Into [`Placed::instances`].
    pub instances: Range<u32>,
    /// The union of the boxes of all placements of its layer, cell, band and cascade flag, instanced or not
    /// ([`Builder::cover`]), which the views cull and band by, and the visibility cell: the expanded mesh's.
    pub bounds: Bounds,
    pub cell: Option<Bounds>,
    /// The box of its own placements alone, inside [`Group::bounds`]: the views skip the group when it lies outside
    /// them, and band it by `bounds` still, so that a cell's placements turn their band together.
    pub cull: Bounds,
}

impl Placed {
    /// Triangles over all groups, each once per placement.
    pub fn triangle_count(&self) -> usize {
        self.groups.iter().map(|g| self.models[g.model].indices.len() / 3 * g.instances.len()).sum()
    }
}

/// [`Instance::flags`] bit: an `Up` technique, which lights with `N = (0, 1, 0)`.
pub const UP: u32 = 1;

/// A placement: the matrix's three output columns as rows, so that `dot(rows[c], (p, 1))` is the placed `p`'s
/// component `c` (`scene::place_point`), and what the effects' light needs.
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Instance {
    pub rows: [[f32; 4]; 3],
    /// Toward the sun.
    pub to_sun: [f32; 3],
    /// [`UP`] bits, as a float (the vertex attribute is a vec4).
    pub flags: f32,
}

/// The `ambient` of every BTB material (`materials.ini`, 0.4 in all folders): the light's floor.
pub const AMBIENT: f32 = 0.4;

impl Instance {
    pub fn new(placement: &[f32; 16], to_sun: Vec3, up: bool) -> Instance {
        let m = placement;
        Instance {
            rows: [0, 1, 2].map(|c| [m[c], m[4 + c], m[8 + c], m[12 + c]]),
            to_sun: to_sun.into(),
            flags: if up { UP as f32 } else { 0.0 },
        }
    }

    pub fn up(&self) -> bool {
        self.flags as u32 & UP != 0
    }

    /// `v` placed, as `vs_main_placed` does it: position and normal by the rows (`scene::place_normal`'s, normalised),
    /// the colour `0.4 + N.L` the effects light with, to 1/255.
    pub fn place(&self, v: &Vertex) -> Vertex {
        let [x, y, z] = v.position;
        let n = v.normal;
        let at = |row: &[f32; 4]| row[0] * x + row[1] * y + row[2] * z + row[3];
        let turned = Vec3::from(self.rows.map(|r| r[0] * n[0] + r[1] * n[1] + r[2] * n[2]));
        let normal = if self.up() {
            Vec3::Y
        } else if turned.length() > 0.0 {
            turned / turned.length()
        } else {
            turned
        };
        let light = (AMBIENT + normal.dot(Vec3::from(self.to_sun)).max(0.0)).min(1.0);
        let shade = (light * 255.0).round() as u8;
        Vertex {
            position: self.rows.map(|r| at(&r)),
            color: [shade, shade, shade, v.color[3]],
            normal: normal.into(),
            ..*v
        }
    }
}

/// The meshes' bounds and visibility cell for a group of placements spanning `low` to `high` and shown over `lod`: a
/// mesh whose own range reaches past the game's cells (`visibility::DRAW_REACH`) is culled by that range alone (a
/// converted stage's far scenery, kept to the far plane).
pub fn bounds_and_cell(low: Vec3, high: Vec3, lod: Lod) -> (Bounds, Option<Bounds>) {
    let bounds = Bounds { center: (low + high) / 2.0, half_extent: (high - low) / 2.0 };
    let far_scenery = matches!(lod, Lod::Band { far, .. } if f32::from(far) > crate::visibility::DRAW_REACH);
    (bounds, (!far_scenery).then_some(bounds))
}

/// The box around `boxes`.
fn boxes_union(boxes: impl IntoIterator<Item = (Vec3, Vec3)>) -> (Vec3, Vec3) {
    boxes.into_iter().fold((Vec3::MAX, Vec3::MIN), |(low, high), (l, h)| (low.min(l), high.max(h)))
}

/// Collects the placements into [`Placed`]: one group per model, cell, band and cascade flag. A model is a mesh drawn in one
/// layer ([`Builder::model`]): a translucent mesh's cut-out and blended draws are two, as the expanded placements are two
/// meshes, whose plants' normals differ (`Ground::on_foliage` takes the cut-out draws alone).
#[derive(Default)]
pub struct Builder {
    models: Vec<Model>,
    by_mesh: HashMap<(usize, Layer), usize>,
    by_key: HashMap<(usize, (i32, i32), Lod, bool), usize>,
    buckets: Vec<Bucket>,
    /// The box of every placement, instanced or not, by the expanded meshes' key (layer, cell, band, cascade flag): a
    /// group takes its key's, so that it shows and turns its band where the expanded mesh would.
    cells: HashMap<CellKey, (Vec3, Vec3)>,
}

type CellKey = (Layer, (i32, i32), Lod, bool);

struct Bucket {
    model: usize,
    cell: (i32, i32),
    lod: Lod,
    sun_cascades: bool,
    state: (Layer, DrawState),
    instances: Vec<Instance>,
    boxes: Vec<(Vec3, Vec3)>,
}

/// A bucket of at least [`SPLIT_FROM`] placements is drawn as groups of [`SPLIT`] m squares of its cell, each culled
/// by its own box ([`Group::cull`]): a cell's placements behind the eye or beside the view draw nothing. Measured at
/// 3440x1440 Ultra, the same images: 0.8 to 4.6 ms off the GPU frame in TM_spa26_chevron's woods, 0.2 to 0.8 ms on the
/// DiRT Rally 2.0 stages; 64 m squares save less.
const SPLIT: f32 = 32.0;
const SPLIT_FROM: usize = 16;

impl Builder {
    /// The model of source mesh `mesh` drawn in `layer`, made by `make` the first time.
    pub fn model(&mut self, mesh: usize, layer: Layer, make: impl FnOnce() -> Model) -> usize {
        *self.by_mesh.entry((mesh, layer)).or_insert_with(|| {
            self.models.push(make());
            self.models.len() - 1
        })
    }

    /// Counts a placement's box from `low` to `high` into the expanded meshes' key `key` ([`Builder::cells`]).
    pub fn cover(&mut self, key: CellKey, (low, high): (Vec3, Vec3)) {
        let cell = self.cells.entry(key).or_insert((low, high));
        *cell = (cell.0.min(low), cell.1.max(high));
    }

    /// Places `model` as `instance` in `cell`, drawn over `lod` with `state`, its box from `low` to `high`.
    pub fn add(
        &mut self,
        (model, cell, lod, sun_cascades): (usize, (i32, i32), Lod, bool),
        state: (Layer, DrawState),
        instance: Instance,
        (low, high): (Vec3, Vec3),
    ) {
        self.cover((state.0, cell, lod, sun_cascades), (low, high));
        let at = *self.by_key.entry((model, cell, lod, sun_cascades)).or_insert_with(|| {
            self.buckets.push(Bucket {
                model,
                cell,
                lod,
                sun_cascades,
                state,
                instances: Vec::new(),
                boxes: Vec::new(),
            });
            self.buckets.len() - 1
        });
        let bucket = &mut self.buckets[at];
        bucket.instances.push(instance);
        bucket.boxes.push((low, high));
    }

    pub fn finish(self) -> Placed {
        let mut instances = Vec::new();
        let mut groups = Vec::new();
        for bucket in self.buckets {
            let (layer, state) = bucket.state;
            let key = (layer, bucket.cell, bucket.lod, bucket.sun_cascades);
            let (low, high) =
                self.cells.get(&key).copied().unwrap_or_else(|| boxes_union(bucket.boxes.iter().copied()));
            let (bounds, cell) = bounds_and_cell(low, high, bucket.lod);
            let square = |&(low, high): &(Vec3, Vec3)| {
                let centre = (low + high) / 2.0;
                ((centre.x / SPLIT).floor() as i32, (centre.z / SPLIT).floor() as i32)
            };
            let mut order: Vec<usize> = (0..bucket.instances.len()).collect();
            let splits = order.len() >= SPLIT_FROM;
            if splits {
                order.sort_by_key(|&k| square(&bucket.boxes[k]));
            }
            let parts = order.chunk_by(|&a, &b| !splits || square(&bucket.boxes[a]) == square(&bucket.boxes[b]));
            for part in parts {
                let first = instances.len() as u32;
                instances.extend(part.iter().map(|&k| bucket.instances[k]));
                let (low, high) = boxes_union(part.iter().map(|&k| bucket.boxes[k]));
                groups.push(Group {
                    model: bucket.model,
                    layer,
                    state,
                    lod: bucket.lod,
                    sun_cascades: bucket.sun_cascades,
                    instances: first..instances.len() as u32,
                    bounds,
                    cell,
                    cull: Bounds { center: (low + high) / 2.0, half_extent: (high - low) / 2.0 },
                });
            }
        }
        // Solid before blended, as the meshes are drawn.
        groups.sort_by_key(|g| g.layer);
        Placed { models: self.models, groups, instances }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::mesh::Address;

    #[test]
    fn a_large_bucket_is_culled_by_squares_and_banded_by_its_cell() {
        let state = DrawState {
            textures: [None; 2],
            address: [Address::Wrap; 2],
            second_texture: false,
            alpha_ref: None,
            mip_bias: false,
            ground: false,
            grass: None,
            cull_back: false,
            blend: false,
            depth_test: true,
            depth_write: true,
            shade: None,
            specular: None,
            surface: None,
        };
        let lod = Lod::Band { near: 0, far: 300 };
        let place = |builder: &mut Builder, cell: (i32, i32), x: f32| {
            let at = Vec3::new(x, 0.0, 1.0);
            let instance = Instance::new(&glam::Mat4::from_translation(at).to_cols_array(), Vec3::Y, false);
            builder.add((0, cell, lod, true), (Layer::Solid, state), instance, (at - 1.0, at + 1.0));
        };
        let mut builder = Builder::default();
        // A full bucket, half in each of two squares, and a small one in the next cell.
        for k in 0..SPLIT_FROM {
            place(&mut builder, (0, 0), if k % 2 == 0 { 2.0 } else { 40.0 });
        }
        place(&mut builder, (1, 0), 130.0);
        place(&mut builder, (1, 0), 170.0);
        let placed = builder.finish();
        let groups: Vec<_> =
            placed.groups.iter().map(|g| (g.instances.len(), g.cull.center.x, g.bounds.center.x)).collect();
        assert_eq!(groups, [(SPLIT_FROM / 2, 2.0, 21.0), (SPLIT_FROM / 2, 40.0, 21.0), (2, 150.0, 150.0)]);
        assert!(placed.groups.iter().all(|g| placed.instances[g.instances.start as usize..g.instances.end as usize]
            .iter()
            .all(|i| (i.rows[0][3] - g.cull.center.x).abs() <= g.cull.half_extent.x)));
    }
}
