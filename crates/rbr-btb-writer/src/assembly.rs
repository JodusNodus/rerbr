//! The assembly every converter's stage build shares: the mesh being gathered, the course's frame, the driveline's
//! snap to the ground, the collision meshes and the timing keys.
use crate::bank::TextureZip;
use crate::corridor::ground_near;
use crate::geometry::{Grid, Triangle, COLLISION_TILE};
use crate::mesh::{self as xwrite, XMesh};
use crate::objects::Objects;
use crate::{ini, road::Line};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A shaded terrain triangle's corners: the coordinates its layers tile on and its vertex weights (R, G, B of the second
/// to fourth layers).
#[derive(Clone, Copy, Default)]
pub struct Corners {
    pub uv: [[f32; 2]; 3],
    pub weights: [[u8; 3]; 3],
}

/// One mesh being gathered: deduplicated vertices in the BTB mesh's axes (x, height, y) about the origin.
#[derive(Default)]
pub struct Builder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    /// A shaded vertex's layer coordinates and weights ([`Corners`]), empty for the others.
    layer_uvs: Vec<[f32; 2]>,
    weights: Vec<[u8; 3]>,
    /// The whole layer units the layer coordinates may be shifted by.
    period: f32,
    pub triangles: Vec<[u32; 3]>,
    vertices: HashMap<[u32; 11], u32>,
}

impl Builder {
    /// A mesh of shaded terrain whose layer coordinates may be shifted by whole `period` units.
    pub fn shaded(period: f32) -> Builder {
        Builder { period, ..Builder::default() }
    }

    pub fn add(&mut self, t: &Triangle, layer: Option<&Corners>, origin: [f64; 2], visible: bool) {
        let index = std::array::from_fn(|k| {
            let p = t.pos[k];
            let position = [(p[0] - origin[0]) as f32, p[2] as f32, (p[1] - origin[1]) as f32];
            let (normal, uv) = if visible {
                ([t.normal[k][0], t.normal[k][2], t.normal[k][1]], t.uv[k])
            } else {
                ([0., 1., 0.], [0.; 2])
            };
            let (layer_uv, weights) = layer.map_or(([0.; 2], [0; 3]), |l| (l.uv[k], l.weights[k]));
            let key = [
                position[0].to_bits(),
                position[1].to_bits(),
                position[2].to_bits(),
                normal[0].to_bits(),
                normal[1].to_bits(),
                normal[2].to_bits(),
                uv[0].to_bits(),
                uv[1].to_bits(),
                layer_uv[0].to_bits(),
                layer_uv[1].to_bits(),
                u32::from_le_bytes([weights[0], weights[1], weights[2], 0]),
            ];
            *self.vertices.entry(key).or_insert_with(|| {
                self.positions.push(position);
                self.normals.push(normal);
                self.uvs.push(uv);
                if layer.is_some() {
                    self.layer_uvs.push(layer_uv);
                    self.weights.push(weights);
                }
                self.positions.len() as u32 - 1
            })
        });
        if index[0] != index[1] && index[1] != index[2] && index[0] != index[2] {
            self.triangles.push(index);
        }
    }

    /// The vertices' positions, in the mesh's axes.
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.positions
    }

    /// The mesh as a `.x`; a shaded one carries the layers' coordinates as UV set 1 and its weights as sets 2 and 3.
    pub fn bytes(&self, material: &str) -> Vec<u8> {
        let period = self.period;
        // Shifted towards the origin so that `f32` holds the layers' texels in the far stretches of a long stage.
        let low = self.layer_uvs.iter().fold([f32::MAX; 2], |low, uv| [low[0].min(uv[0]), low[1].min(uv[1])]);
        let shift = low.map(|l| if period > 0. { (l / period).floor() * period } else { 0. });
        let layer_uvs: Vec<[f32; 2]> = self.layer_uvs.iter().map(|uv| [uv[0] - shift[0], uv[1] - shift[1]]).collect();
        let weight = |w: u8| f32::from(w) / 255.;
        let rg: Vec<[f32; 2]> = self.weights.iter().map(|w| [weight(w[0]), weight(w[1])]).collect();
        let b: Vec<[f32; 2]> = self.weights.iter().map(|w| [weight(w[2]), 0.]).collect();
        let shaded = !layer_uvs.is_empty();
        let more: &[&[[f32; 2]]] = if shaded { &[&rg, &b] } else { &[] };
        xwrite::write(&XMesh {
            positions: &self.positions,
            normals: &self.normals,
            uvs: &self.uvs,
            uvs2: shaded.then_some(&layer_uvs),
            more,
            triangles: &self.triangles,
            material,
        })
    }
}

/// One mesh with its `materials.ini` section, placed by the `.xform` `xform`, and its `objectlist.ini` keys; none
/// without triangles.
pub fn mesh(
    objects: &mut Objects,
    builder: &Builder,
    material: &str,
    xform: &str,
    entries: &str,
) -> Result<(), String> {
    if builder.triangles.is_empty() {
        return Ok(());
    }
    objects.add(&builder.bytes(material), xform, entries)
}

/// Writes `(geometry, material, objectlist entries)` meshes in order, placed by the `.xform` entry `xform` the caller has
/// put (`identity` is always there), deflated on every core; the meshes without triangles are left out.
pub fn meshes(objects: &mut Objects, batch: Vec<(Builder, String, String)>, xform: &str) -> Result<(), String> {
    let batch: Vec<_> = batch.into_iter().filter(|(b, ..)| !b.triangles.is_empty()).collect();
    objects.add_all(&batch, xform, |(builder, material, entries)| (builder.bytes(material), entries.clone()))
}

/// The stage's course: the source line cut to the stretch the stage keeps, its timing in that stretch's arc length, and
/// the world origin the meshes are written about.
pub struct Course {
    pub line: Line,
    /// Arc length of the stage's start and finish on `line`.
    pub start: f64,
    pub finish: f64,
    /// Arc length on the source line where `line` begins.
    pub from: f64,
    pub origin: [f64; 2],
}

impl Course {
    /// The stage keeps 50 m before the start and 40 m past the finish, resampled every 2.5 m; a circuit is its lap from
    /// the lap line, a closed ring (its last point repeats the first). `start` and `finish` are arc lengths on `line`.
    pub fn new(line: &Line, start: f64, finish: f64, circuit: bool) -> Course {
        let (from, to) =
            if circuit { (start, finish) } else { ((start - 50.).max(0.), (finish + 40.).min(line.length())) };
        let mut kept = line.stretch(from, to - from, true, 2.5);
        if circuit {
            let (first, width) = (kept.points[0], kept.width[0]);
            let last = kept.points.len() - 1;
            (kept.points[last], kept.width[last]) = (first, width);
            kept = Line::new(std::mem::take(&mut kept.points), std::mem::take(&mut kept.width));
        }
        let (start, finish) = if circuit { (0., kept.length()) } else { (start - from, finish - from) };
        let origin: [f64; 2] = std::array::from_fn(|k| {
            let (lo, hi) = kept.points.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[k]), b.max(p[k])));
            ((lo + hi) * 0.5).round()
        });
        Course { line: kept, start, finish, from, origin }
    }
}

/// Puts the line's points on `ground`; returns the number of points without ground within 3 m and the surface ids with the
/// length each covers.
pub fn snap_to_ground(line: &mut Line, ground: &Grid) -> (usize, Vec<(u8, f64)>) {
    let (mut missing, mut along) = (0, Vec::new());
    for i in 0..line.points.len() {
        match ground_near(ground, line.points[i]) {
            Some((z, t)) => {
                line.points[i][2] = z;
                if let (Some(id), Some(next)) = (t.material, line.at.get(i + 1)) {
                    along.push((id as u8, next - line.at[i]));
                }
            }
            None => missing += 1,
        }
    }
    (missing, along)
}

/// The collision meshes, by tile and surface (invisible), one flat texture per surface for `mat.ini`: written to
/// `objects`, their materials added to `sections` and `names`. Returns the triangle count, the surface ids and the
/// `mat.ini` maps.
pub fn collision_meshes(
    collision: &[&Triangle],
    origin: [f64; 2],
    objects: &mut Objects,
    bank: &mut TextureZip,
    sections: &mut String,
    names: &mut Vec<String>,
    weathers: impl Fn(u8) -> [u8; 3],
) -> Result<(usize, BTreeSet<u8>, String), String> {
    let mut col = BTreeMap::<((i64, i64), u8), Builder>::new();
    for t in collision {
        let tile = |k: usize| ((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / COLLISION_TILE).floor() as i64;
        col.entry(((tile(0), tile(1)), t.material.unwrap_or(37) as u8)).or_default().add(t, None, origin, false);
    }
    let triangles = col.values().map(|b| b.triangles.len()).sum();
    let ids: BTreeSet<u8> = col.keys().map(|(_, id)| *id).collect();
    let maps = ini::collision_surfaces(&ids, bank, sections, names, weathers)?;
    let batch: Vec<_> = col.into_iter().filter(|(_, b)| !b.triangles.is_empty()).collect();
    objects.add_all(&batch, "identity", |((_, id), builder)| {
        (builder.bytes(&ini::collision_material(*id)), ini::COLLISION_ENTRIES.to_owned())
    })?;
    Ok((triangles, ids, maps))
}

/// The timing keys of `pacenotes.ini` as `(tag, flags, distance)`: start, finish and the result marker 15 m past the
/// finish (within `line_length`), and the splits, all arc lengths on the stage's line. A circuit's start, finish and end
/// keys lie far past the lap so the 1.02 timekeeper never fires them.
pub fn timing_keys(start: f64, finish: f64, line_length: f64, splits: &[f64], circuit: bool) -> Vec<(u32, u32, f64)> {
    let far = rbr_btb::circuit::FAR;
    let mut keys = if circuit {
        vec![(0x15, 0, far), (0x16, 0, far + 10.), (0x18, 0, far + 20.)]
    } else {
        vec![(0x15, 0, start), (0x16, 0, finish), (0x18, 0, (finish + 15.).min(line_length))]
    };
    keys.extend(splits.iter().map(|s| (0x17, 0, *s)));
    keys
}
