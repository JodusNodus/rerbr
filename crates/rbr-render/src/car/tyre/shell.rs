//! The rubber a model's wheel holds (ours): which of its triangles are the tyre, and the tyre's size and place.
//!
//! A wheel is one mesh for rim and tyre in all but one installed model (the i20 Rally2's snow wheel has a
//! `e_wheel_snow_tyre_<side>` child), and its shader classes do not tell them apart (39 of the 116 tarmac wheels are
//! one `CarRim` face, 20 one `CarTire` face). But the tyre is a shell of its own, not welded to the rim, in most
//! installed wheels (`tests/tyre_data.rs` counts them): the triangles joined through shared vertex places fall into
//! parts, and the tyre's carcass is the part that reaches the wheel's radius, stays clear of the hub and spans the
//! width. Its tread blocks and studs, where modelled, are parts that lie wholly in its radii.
//!
//! What the triangles show ([`Look`], from their texels) tells the rest. A carcass may start with the rim's lip
//! (XSARA's is welded to the tyre and textured as the rim): its outer half's rings that look like a rim stay with the
//! model, and the tyre starts above them. A tyre welded to its rim is cut the same way, where the wheel under it
//! shows as a rim. Triangles that are not drawn (the installed models' `invisible` materials, which hold other
//! wheels' shapes) are left out.

use glam::{Mat4, Vec3};
use rbr_formats::sgc;
use std::collections::HashMap;

/// Vertices nearer than this, m, are one place.
const WELD: f32 = 2e-4;
/// The wheel's vertices spread along its axle at most this share of their spread across it (the installed wheels'
/// reach 0.62, a wide tyre's with its vertices in its walls).
const THIN: f32 = 0.8;
/// The carcass reaches this share of the wheel's radius, and stays outside this share (the rims are inside it: the
/// installed carcasses start at 0.45 to 0.85 of the radius).
const REACH: f32 = 0.9;
const CLEAR: f32 = 0.4;
/// A carcass that starts above this share of the radius is a tread band alone, not a tyre.
const BAND_ONLY: f32 = 0.87;
/// The carcass spans this share of the wheel's width.
const SPAN: f32 = 0.5;
/// Another part is rubber when it starts no lower than the carcass (but [`SLACK`], m) and reaches this share of the
/// wall's height: a rim's flange, which may start at the bead, does not.
const WALL_REACH: f32 = 0.4;
const SLACK: f32 = 0.002;
/// The beads are read from the carcass's vertices within this share of the wall's height above its inner radius;
/// beads closer than [`BEADS_APART`] of the width are one wall's (an open carcass) and give way to
/// [`BEAD_DEFAULT`] of it.
const BEAD_BAND: f32 = 0.12;
const BEADS_APART: f32 = 0.4;
const BEAD_DEFAULT: f32 = 0.82;
/// The carcass's outer half in rings by radius: a ring is a rim's lip when more than [`LIP_SHARE`] of its area looks
/// like a rim, in the lower [`LIP_MOST`] of the wall's height. Rubber above the lip of which more than
/// [`RUBBER_BRIGHT`] looks like a rim is a tyre drawn in a rim's colours, which is left as it is. A tyre welded to
/// its rim is cut at the lip only where [`WELDED_RIM`] of the wheel's face under it looks like a rim (under a band
/// painted on a tyre's wall there is dark rubber, and often a dark rim).
const LIP_RINGS: usize = 24;
const LIP_SHARE: f32 = 0.6;
const LIP_MOST: f32 = 0.6;
const RUBBER_BRIGHT: f32 = 0.3;
const WELDED_RIM: f32 = 0.5;

/// A modelled tyre's size and place in the car's model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// The point on the axle at the middle of the tyre's width.
    pub centre: Vec3,
    /// The axle, unit, out of the car.
    pub axle: Vec3,
    /// The tread's radius.
    pub radius: f32,
    /// The section's width.
    pub width: f32,
    /// The radius the walls end at, at the rim.
    pub bead_radius: f32,
    /// The radius the outer wall shows from: the rim's edge where it covers the bead, else the bead.
    pub rim_radius: f32,
    /// The outer and the inner bead's place along the axle from `centre`.
    pub beads: [f32; 2],
    /// Whether the model's triangles wind counter-clockwise seen from outside (their cross product points out of
    /// the tyre), which the made tyre's follow.
    pub ccw: bool,
}

/// A wheel's rubber: per mesh given, per triangle, whether it is the tyre's; and the tyre's fit.
#[derive(Debug, Clone, PartialEq)]
pub struct Rubber {
    pub fit: Fit,
    pub cut: Vec<Vec<bool>>,
}

/// What a part of a wheel spans about the axle.
#[derive(Debug, Clone, Copy)]
struct Part {
    radii: [f32; 2],
    along: [f32; 2],
    triangles: usize,
}

/// What a wheel's triangle shows, by its texels ([`look`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Dark and grey: rubber, or a rim's dark parts.
    Dark,
    /// Bright or coloured: a rim, not rubber.
    Rim,
    /// Nothing: transparent texels on a blended face.
    Hidden,
}

/// A drawn triangle of the wheel: its mesh, its index there, its corners' welded places and whether it looks like
/// a rim.
struct Triangle {
    mesh: usize,
    index: usize,
    ids: [u32; 3],
    rim: bool,
}

/// The rubber of the wheel made of `meshes` (each with its placement in the car), or why it cannot be told from
/// the rest. `look(mesh, triangle)` is what the triangle shows.
pub fn find(meshes: &[(&sgc::Mesh, Mat4)], look: &dyn Fn(usize, usize) -> Look) -> Result<Rubber, &'static str> {
    const NONE: &str = "no wheel mesh";
    const WELDED: &str = "the tyre is welded to the rim";
    // Every vertex's place in the car, welded.
    let mut places: HashMap<[i32; 3], u32> = HashMap::new();
    let mut points: Vec<Vec3> = Vec::new();
    let welded: Vec<Vec<u32>> = meshes
        .iter()
        .map(|(mesh, matrix)| {
            mesh.vertices
                .iter()
                .map(|v| {
                    let p = matrix.transform_point3(Vec3::from(v.position));
                    let key = (p / WELD).round().as_ivec3().to_array();
                    *places.entry(key).or_insert_with(|| {
                        points.push(p);
                        points.len() as u32 - 1
                    })
                })
                .collect()
        })
        .collect();
    // The triangles drawn; one with an index outside its mesh joins nothing.
    let mut triangles: Vec<Triangle> = Vec::new();
    for (m, (mesh, _)) in meshes.iter().enumerate() {
        for (index, triangle) in mesh.triangles.iter().enumerate() {
            let [Some(a), Some(b), Some(c)] = triangle.map(|i| welded[m].get(usize::from(i)).copied()) else {
                continue;
            };
            let look = look(m, index);
            if look != Look::Hidden {
                triangles.push(Triangle { mesh: m, index, ids: [a, b, c], rim: look == Look::Rim });
            }
        }
    }
    let corners = |triangle: &Triangle| triangle.ids.map(|id| points[id as usize]);
    let mut parent: Vec<u32> = (0..points.len() as u32).collect();
    let mut drawn = vec![false; points.len()];
    for triangle in &triangles {
        let [a, b, c] = triangle.ids;
        join(&mut parent, a, b);
        join(&mut parent, b, c);
        for id in triangle.ids {
            drawn[id as usize] = true;
        }
    }
    let shown: Vec<Vec3> = points.iter().zip(&drawn).filter(|(_, drawn)| **drawn).map(|(p, _)| *p).collect();
    if shown.len() < 16 {
        return Err(NONE);
    }

    // The axle: the largest mesh's local axis the wheel is thinnest along.
    let (_, matrix) = meshes.iter().max_by_key(|(mesh, _)| mesh.vertices.len()).ok_or(NONE)?;
    let mean = shown.iter().sum::<Vec3>() / shown.len() as f32;
    let spread = |axis: Vec3| shown.iter().map(|p| (*p - mean).dot(axis).powi(2)).sum::<f32>();
    let mut axes: Vec<(f32, Vec3)> = [Vec3::X, Vec3::Y, Vec3::Z]
        .into_iter()
        .filter_map(|axis| matrix.transform_vector3(axis).try_normalize())
        .map(|axis| (spread(axis), axis))
        .collect();
    axes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [(thin, axle), (next, _), _] = axes[..] else { return Err("no axle") };
    if thin > THIN * next {
        return Err("no axle");
    }

    // Each part's radii and span about the axle through the wheel's middle.
    let spans = |centre: Vec3, parent: &mut Vec<u32>| -> HashMap<u32, Part> {
        let mut parts: HashMap<u32, Part> = HashMap::new();
        for triangle in &triangles {
            let part = parts.entry(root(parent, triangle.ids[0])).or_insert(Part {
                radii: [f32::MAX, 0.0],
                along: [f32::MAX, f32::MIN],
                triangles: 0,
            });
            part.triangles += 1;
            for p in corners(triangle) {
                let (along, radius) = about(p, centre, axle);
                part.radii = [part.radii[0].min(radius), part.radii[1].max(radius)];
                part.along = [part.along[0].min(along), part.along[1].max(along)];
            }
        }
        parts
    };
    // The carcass, and whether it is welded to the rim: the part that reaches the radius and spans the width, clear
    // of the hub; where there is none, the one that holds the hub too.
    let carcass_of = |parts: &HashMap<u32, Part>| -> Option<(u32, Part, bool)> {
        let radius = parts.values().map(|p| p.radii[1]).fold(0.0, f32::max);
        let low = parts.values().map(|p| p.along[0]).fold(f32::MAX, f32::min);
        let high = parts.values().map(|p| p.along[1]).fold(f32::MIN, f32::max);
        let reaching = |welded: bool| {
            parts
                .iter()
                .filter(|(_, p)| {
                    p.radii[1] > REACH * radius
                        && (welded || p.radii[0] > CLEAR * radius)
                        && p.radii[0] < BAND_ONLY * radius
                        && p.along[1] - p.along[0] > SPAN * (high - low)
                })
                .max_by_key(|(_, p)| p.triangles)
                .map(|(id, p)| (*id, *p, welded))
        };
        reaching(false).or_else(|| reaching(true))
    };
    let parts = spans(box_centre(&shown, mean, axle), &mut parent);
    let (carcass, _, _) = carcass_of(&parts).ok_or(WELDED)?;
    // Again about the carcass's own middle (a wheel with its brake or a cap off centre).
    let own: Vec<Vec3> = (0..points.len() as u32)
        .filter(|&id| drawn[id as usize] && root(&mut parent, id) == carcass)
        .map(|id| points[id as usize])
        .collect();
    let centre = box_centre(&own, mean, axle);
    let parts = spans(centre, &mut parent);
    let (carcass, shell, welded) = carcass_of(&parts).ok_or(WELDED)?;
    let reach = parts.values().map(|p| p.radii[1]).fold(0.0, f32::max);
    // The carcass's middle for now, and the axle out of the car: away from its middle plane.
    let centre = centre + axle * (shell.along[0] + shell.along[1]) / 2.0;
    let axle = if axle.x * centre.x < 0.0 { -axle } else { axle };

    // The rim's lip: the rings of the carcass's outer half that look like a rim, from where a tyre may start.
    let base = if welded { CLEAR * reach } else { shell.radii[0] };
    let mut rings = [[0.0f32; 2]; LIP_RINGS];
    for triangle in &triangles {
        let [a, b, c] = corners(triangle);
        let (side, radius) = about((a + b + c) / 3.0, centre, axle);
        if root(&mut parent, triangle.ids[0]) != carcass || side <= 0.0 || radius < base {
            continue;
        }
        let share = (radius - base) / (reach - base);
        let ring = &mut rings[((share * LIP_RINGS as f32) as usize).min(LIP_RINGS - 1)];
        let area = (b - a).cross(c - a).length();
        ring[0] += area;
        if triangle.rim {
            ring[1] += area;
        }
    }
    // The lip ends with the highest ring of the wall's lower part that looks like a rim (under it the carcass may
    // hold the rim's dark barrel); above it the tyre is rubber, or it is one drawn in a rim's colours.
    let most = if welded { (BAND_ONLY - CLEAR) / (1.0 - CLEAR) } else { LIP_MOST };
    let low = (most * LIP_RINGS as f32) as usize;
    let lip = rings[..low].iter().rposition(|[area, rim]| *area > 0.0 && *rim > LIP_SHARE * *area).map_or(0, |k| k + 1);
    let sum = |rings: &[[f32; 2]]| rings.iter().fold([0.0; 2], |sum, ring| [sum[0] + ring[0], sum[1] + ring[1]]);
    let [area, rim] = sum(&rings[lip..]);
    if rim > RUBBER_BRIGHT * area {
        return Err("the tyre is drawn in a rim's colours");
    }
    let [area, rim] = sum(&rings[..lip]);
    if welded && (lip == 0 || rim < WELDED_RIM * area) {
        return Err(WELDED);
    }
    let lip_radius = base + (reach - base) * lip as f32 / LIP_RINGS as f32;

    let start = if welded { lip_radius } else { shell.radii[0] };
    let rubber: Vec<u32> = parts
        .iter()
        .filter(|(id, p)| {
            **id == carcass || p.radii[0] >= start - SLACK && p.radii[1] >= start + WALL_REACH * (reach - start)
        })
        .map(|(id, _)| *id)
        .collect();

    // The cut, and the model's winding from its rubber's triangles: each one's cross product against the way out of
    // the tyre there, from the ring through the middle of its section (the normals point in on two installed models).
    let ring = (reach + start) / 2.0;
    let mut cut: Vec<Vec<bool>> = meshes.iter().map(|(mesh, _)| vec![false; mesh.triangles.len()]).collect();
    let mut winding = 0.0;
    // The tyre spans the vertices cut, and shows from the rim's edge: the highest of what is left on the outer half,
    // where that is not something past the wall's lower half (a flap, a cover).
    let (mut radii, mut along, mut rim_radius) = ([f32::MAX, 0.0f32], [f32::MAX, f32::MIN], 0.0f32);
    for triangle in &triangles {
        let [a, b, c] = corners(triangle);
        let middle = (a + b + c) / 3.0;
        let (side, radius) = about(middle, centre, axle);
        let spots = [a, b, c].map(|p| about(p, centre, axle));
        if !rubber.contains(&root(&mut parent, triangle.ids[0])) || radius < lip_radius {
            if side > 0.0 {
                rim_radius = spots.iter().fold(rim_radius, |high, spot| high.max(spot.1));
            }
            continue;
        }
        cut[triangle.mesh][triangle.index] = true;
        for (x, r) in spots {
            radii = [radii[0].min(r), radii[1].max(r)];
            along = [along[0].min(x), along[1].max(x)];
        }
        let from_axle = middle - centre;
        let radial = from_axle - axle * from_axle.dot(axle);
        let out = from_axle - radial.normalize_or_zero() * ring;
        winding += (b - a).cross(c - a).dot(out);
    }
    let radius = radii[1];
    let width = along[1] - along[0];
    let centre = centre + axle * (along[0] + along[1]) / 2.0;
    let bead_radius = if lip > 0 { radii[0].max(base) } else { base };
    // The beads: the span along the axle of the carcass's vertices just above the bead.
    let (mut inner, mut outer) = (f32::MAX, f32::MIN);
    for p in &own {
        let (along, r) = about(*p, centre, axle);
        if r >= bead_radius - SLACK && r < bead_radius + BEAD_BAND * (radius - bead_radius) {
            (inner, outer) = (inner.min(along), outer.max(along));
        }
    }
    if outer - inner < BEADS_APART * width {
        (inner, outer) = (-BEAD_DEFAULT * width / 2.0, BEAD_DEFAULT * width / 2.0);
    }
    let beads = [outer.min(width / 2.0), inner.max(-width / 2.0)];
    let rim_radius =
        if rim_radius < bead_radius + 0.5 * (radius - bead_radius) { rim_radius.max(bead_radius) } else { bead_radius };

    let fit = Fit { centre, axle, radius, width, bead_radius, rim_radius, beads, ccw: winding >= 0.0 };
    let sane = (0.2..0.5).contains(&radius)
        && (0.1..0.45).contains(&width)
        && radius - bead_radius > 0.03
        && bead_radius > CLEAR * radius;
    sane.then_some(Rubber { fit, cut }).ok_or("no tyre's size")
}

/// A texel brighter than this, or with more colour than [`RIM_COLOUR`] (sRGB, 0 to 1), is a rim's and not rubber's
/// (the installed tyres' texels reach 0.45; `shader.wgsl`'s `WHEEL_LUMA` splits a wheel's rubber from its metal at
/// 0.58), and one with less alpha than [`SHOWN`] on a blended face is not drawn.
const RIM_BRIGHT: f32 = 0.5;
const RIM_COLOUR: f32 = 0.16;
const SHOWN: f32 = 0.1;

/// What the triangle with texture coordinates `uvs` shows: what most of four samples inside it do (`tone` the
/// texture's colour and alpha at a uv, sRGB, 0 to 1; `blended` whether the face's alpha is its opacity). A tyre's
/// white lettering crosses few triangles.
pub fn look(uvs: [[f32; 2]; 3], tone: &dyn Fn([f32; 2]) -> [f32; 4], blended: bool) -> Look {
    let third = 1.0 / 3.0;
    let samples = [[third; 3], [0.6, 0.2, 0.2], [0.2, 0.6, 0.2], [0.2, 0.2, 0.6]]
        .map(|weights: [f32; 3]| tone([0, 1].map(|c| (0..3).map(|k| weights[k] * uvs[k][c]).sum::<f32>())));
    let most = |is: &dyn Fn(&[f32; 4]) -> bool| samples.iter().filter(|sample| is(sample)).count() >= 3;
    if blended && most(&|[.., a]| *a < SHOWN) {
        Look::Hidden
    } else if most(&|[r, g, b, _]| {
        0.2126 * r + 0.7152 * g + 0.0722 * b > RIM_BRIGHT || r.max(*g).max(*b) - r.min(*g).min(*b) > RIM_COLOUR
    }) {
        Look::Rim
    } else {
        Look::Dark
    }
}

/// `mesh` without the triangles `cut` marks: its faces keep their order and take what is left of their ranges.
pub fn without(mesh: &sgc::Mesh, cut: &[bool]) -> sgc::Mesh {
    let mut triangles = Vec::with_capacity(mesh.triangles.len());
    let faces = mesh
        .faces
        .iter()
        .map(|face| {
            let (start, count) = (face.start_index as usize, face.prim_count as usize);
            let first = triangles.len();
            if let Some(range) = start.is_multiple_of(3).then(|| start / 3..start / 3 + count) {
                if let Some(kept) = mesh.triangles.get(range.clone()) {
                    let keep = kept.iter().zip(range).filter(|(_, i)| !cut.get(*i).copied().unwrap_or(false));
                    triangles.extend(keep.map(|(t, _)| *t));
                } else {
                    // A range outside the list stays as it is: the builder counts and drops it.
                    return face.clone();
                }
            } else {
                return face.clone();
            }
            sgc::Face { prim_count: (triangles.len() - first) as u32, start_index: 3 * first as u32, ..face.clone() }
        })
        .collect();
    sgc::Mesh { triangles, faces, ..mesh.clone() }
}

/// `p`'s place along the axle from `centre` and its radius about it.
fn about(p: Vec3, centre: Vec3, axle: Vec3) -> (f32, f32) {
    let d = p - centre;
    let along = d.dot(axle);
    (along, (d - axle * along).length())
}

/// The middle of `points`' box across the axle (two axes square to it), on the axle's plane through `origin`.
fn box_centre(points: &[Vec3], origin: Vec3, axle: Vec3) -> Vec3 {
    let side = axle.any_orthonormal_vector();
    let up = axle.cross(side);
    let middle = |axis: Vec3| {
        let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |(low, high), p| {
            let x = (*p - origin).dot(axis);
            (low.min(x), high.max(x))
        });
        (low + high) / 2.0
    };
    origin + side * middle(side) + up * middle(up)
}

fn root(parent: &mut [u32], mut id: u32) -> u32 {
    while parent[id as usize] != id {
        parent[id as usize] = parent[parent[id as usize] as usize];
        id = parent[id as usize];
    }
    id
}

fn join(parent: &mut [u32], a: u32, b: u32) {
    let (a, b) = (root(parent, a), root(parent, b));
    parent[a as usize] = b;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// A lathed ring about `x` through the origin: the `(along, radius)` outline closed or open, `steps` round.
    pub(crate) fn lathe(outline: &[[f32; 2]], steps: usize, mesh: &mut sgc::Mesh) {
        let base = mesh.vertices.len() as u16;
        for k in 0..steps {
            let (sin, cos) = (k as f32 / steps as f32 * TAU).sin_cos();
            for [along, radius] in outline {
                let position = [*along, radius * cos, radius * sin];
                mesh.vertices.push(sgc::Vertex { position, normal: [0.0, cos, sin] });
            }
        }
        let n = outline.len() as u16;
        for k in 0..steps as u16 {
            let next = (k + 1) % steps as u16;
            for j in 0..n - 1 {
                let (a, b, c, d) =
                    (base + k * n + j, base + next * n + j, base + k * n + j + 1, base + next * n + j + 1);
                mesh.triangles.extend([[a, b, c], [b, d, c]]);
            }
        }
    }

    pub(crate) fn empty_mesh() -> sgc::Mesh {
        sgc::Mesh {
            node: sgc::Node {
                name: "e_wheel_tarmac_lf".to_owned(),
                id: 1,
                parent: -1,
                transform: sgc::Transform {
                    scale: [0.0; 3],
                    axis: [0.0; 3],
                    angle: 0.0,
                    translation: [0.0; 3],
                    axis2: [0.0; 3],
                    angle2: 0.0,
                },
                world: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
            },
            damageable: false,
            centre: [0.0; 3],
            half_extent: [0.0; 3],
            stream_flags: sgc::STREAM_VERTICES,
            vertices: Vec::new(),
            uvs: Vec::new(),
            aux: Vec::new(),
            triangles: Vec::new(),
            faces: Vec::new(),
            morph_targets: Vec::new(),
            morph_lists: Vec::new(),
        }
    }

    /// A wheel: a rim from the hub to 0.2 m, and a tyre shell from 0.19 to 0.32 m, 0.22 m wide.
    pub(crate) fn wheel() -> sgc::Mesh {
        let mut mesh = empty_mesh();
        lathe(&[[0.0, 0.02], [0.02, 0.19], [0.1, 0.2], [-0.1, 0.2], [-0.08, 0.02]], 16, &mut mesh);
        let rim = mesh.triangles.len();
        lathe(&[[0.09, 0.19], [0.11, 0.26], [0.09, 0.32], [-0.09, 0.32], [-0.11, 0.26], [-0.09, 0.19]], 24, &mut mesh);
        mesh.faces = vec![
            sgc::Face {
                name: "rim".to_owned(),
                prim_count: rim as u32,
                min_vertex: 0,
                num_vertices: 0,
                start_index: 0,
            },
            sgc::Face {
                name: "tyre".to_owned(),
                prim_count: (mesh.triangles.len() - rim) as u32,
                min_vertex: 0,
                num_vertices: 0,
                start_index: 3 * rim as u32,
            },
        ];
        mesh
    }

    #[test]
    fn the_shell_clear_of_the_hub_is_the_rubber() {
        let mesh = wheel();
        // On the car's left, 0.75 m out, cambered a little.
        let place = Mat4::from_translation(Vec3::new(0.75, 0.3, -1.2)) * Mat4::from_rotation_z(0.03);
        let rubber = find(&[(&mesh, place)], &|_, _| Look::Dark).expect("a tyre");
        let rim = mesh.faces[0].prim_count as usize;
        assert!(rubber.cut[0][..rim].iter().all(|cut| !cut));
        assert!(rubber.cut[0][rim..].iter().all(|cut| *cut));
        let fit = rubber.fit;
        assert!((fit.radius - 0.32).abs() < 1e-4 && (fit.bead_radius - 0.19).abs() < 1e-4, "{fit:?}");
        assert!((fit.width - 0.22).abs() < 1e-4, "{fit:?}");
        assert!(fit.centre.distance(Vec3::new(0.75, 0.3, -1.2)) < 1e-4, "{fit:?}");
        assert!(fit.axle.distance(Vec3::new(0.03f32.cos(), 0.03f32.sin(), 0.0)) < 1e-4, "{fit:?}");
        assert!((fit.beads[0] - 0.09).abs() < 1e-4 && (fit.beads[1] + 0.09).abs() < 1e-4, "{fit:?}");

        // The right wheel's axle points the other way, and its outer bead is still the first.
        let right = Mat4::from_translation(Vec3::new(-0.75, 0.3, -1.2));
        let fit = find(&[(&mesh, right)], &|_, _| Look::Dark).unwrap().fit;
        assert!(fit.axle.distance(Vec3::NEG_X) < 1e-4 && fit.beads[0] > 0.0, "{fit:?}");
    }

    #[test]
    fn a_lip_drawn_as_the_rim_stays_with_the_model() {
        // The tyre's shell starts with a lip ring from 0.19 to 0.22 m, on both sides.
        let mut mesh = empty_mesh();
        let outline = [
            [0.09, 0.19],
            [0.1, 0.22],
            [0.11, 0.26],
            [0.09, 0.32],
            [-0.09, 0.32],
            [-0.11, 0.26],
            [-0.1, 0.22],
            [-0.09, 0.19],
        ];
        lathe(&outline, 24, &mut mesh);
        let place = Mat4::from_translation(Vec3::new(0.75, 0.3, 0.0));
        // A triangle's middle's radius about the lathe's axis.
        let radius_of = |triangle: usize| {
            let middle: Vec3 =
                mesh.triangles[triangle].iter().map(|&i| Vec3::from(mesh.vertices[usize::from(i)].position)).sum();
            (middle.y / 3.0).hypot(middle.z / 3.0)
        };
        let lip = |_, triangle| if radius_of(triangle) < 0.22 { Look::Rim } else { Look::Dark };
        let rubber = find(&[(&mesh, place)], &lip).expect("a tyre");
        assert!((rubber.fit.bead_radius - 0.22).abs() < 1e-4, "{:?}", rubber.fit);
        assert!((rubber.fit.beads[0] - 0.1).abs() < 1e-4, "{:?}", rubber.fit);
        // The lip stays on both sides: the inner side's lowest ring is left by its radius.
        for (triangle, cut) in rubber.cut[0].iter().enumerate() {
            assert_eq!(*cut, radius_of(triangle) >= 0.22, "triangle {triangle}");
        }
        // A tyre drawn bright all over is not cut.
        assert_eq!(find(&[(&mesh, place)], &|_, _| Look::Rim), Err("the tyre is drawn in a rim's colours"));
    }

    #[test]
    fn a_triangle_shows_what_most_of_its_texels_do() {
        let uvs = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        assert_eq!(look(uvs, &|_| [0.8, 0.8, 0.8, 1.0], false), Look::Rim);
        assert_eq!(look(uvs, &|_| [0.3, 0.1, 0.1, 1.0], false), Look::Rim);
        assert_eq!(look(uvs, &|_| [0.4, 0.4, 0.4, 1.0], false), Look::Dark);
        // White lettering across a corner of a dark triangle.
        let lettered = |uv: [f32; 2]| if uv[0] > 0.5 { [1.0; 4] } else { [0.1, 0.1, 0.1, 1.0] };
        assert_eq!(look(uvs, &lettered, false), Look::Dark);
        // Alpha hides a blended face only.
        assert_eq!(look(uvs, &|_| [1.0, 1.0, 1.0, 0.0], true), Look::Hidden);
        assert_eq!(look(uvs, &|_| [1.0, 1.0, 1.0, 0.0], false), Look::Rim);
    }

    /// A wheel in one piece: the rim's face out to 0.2 m, then the tyre to 0.32 m.
    fn welded_wheel() -> sgc::Mesh {
        let mut mesh = empty_mesh();
        lathe(
            &[[0.0, 0.02], [0.08, 0.14], [0.1, 0.2], [0.11, 0.26], [0.09, 0.32], [-0.09, 0.32], [-0.1, 0.2]],
            16,
            &mut mesh,
        );
        mesh
    }

    #[test]
    fn a_tyre_welded_to_its_rim_is_cut_where_the_rim_shows() {
        let mesh = welded_wheel();
        let radius_of = |triangle: usize| {
            let middle: Vec3 =
                mesh.triangles[triangle].iter().map(|&i| Vec3::from(mesh.vertices[usize::from(i)].position)).sum();
            (middle.y / 3.0).hypot(middle.z / 3.0)
        };
        let place = Mat4::from_translation(Vec3::new(0.75, 0.3, 0.0));
        let bright_rim = |_, triangle| if radius_of(triangle) < 0.2 { Look::Rim } else { Look::Dark };
        let rubber = find(&[(&mesh, place)], &bright_rim).expect("a tyre");
        assert!(
            (rubber.fit.bead_radius - 0.2).abs() < 1e-4 && (rubber.fit.radius - 0.32).abs() < 1e-4,
            "{:?}",
            rubber.fit
        );
        assert!(
            (rubber.fit.width - 0.21).abs() < 1e-4 && (rubber.fit.centre.x - 0.755).abs() < 1e-4,
            "{:?}",
            rubber.fit
        );
        for (triangle, cut) in rubber.cut[0].iter().enumerate() {
            assert_eq!(*cut, radius_of(triangle) >= 0.2, "triangle {triangle}");
        }
        // A dark rim cannot be told from its tyre, nor can a band painted on the tyre's wall be taken for one.
        const WELDED: Result<Rubber, &str> = Err("the tyre is welded to the rim");
        assert_eq!(find(&[(&mesh, place)], &|_, _| Look::Dark), WELDED);
        let band = |_, triangle| if (0.23..0.26).contains(&radius_of(triangle)) { Look::Rim } else { Look::Dark };
        assert_eq!(find(&[(&mesh, place)], &band), WELDED);
    }

    #[test]
    fn hidden_triangles_join_nothing() {
        // The wheel's tyre shell, and a hidden disc that welds it to the rim.
        let mut mesh = wheel();
        let shown = mesh.triangles.len();
        lathe(&[[0.1, 0.2], [0.09, 0.19]], 16, &mut mesh);
        let hidden = |_, triangle| if triangle < shown { Look::Dark } else { Look::Hidden };
        let rubber = find(&[(&mesh, Mat4::IDENTITY)], &hidden).expect("a tyre");
        assert!(rubber.cut[0][shown..].iter().all(|cut| !cut));
        assert!((rubber.fit.bead_radius - 0.19).abs() < 1e-4, "{:?}", rubber.fit);
    }

    #[test]
    fn the_cut_mesh_keeps_the_other_faces() {
        let mesh = wheel();
        let rubber = find(&[(&mesh, Mat4::IDENTITY)], &|_, _| Look::Dark).unwrap();
        let cut = without(&mesh, &rubber.cut[0]);
        let rim = mesh.faces[0].prim_count;
        assert_eq!(cut.triangles.len() as u32, rim);
        assert_eq!((cut.faces[0].prim_count, cut.faces[0].start_index), (rim, 0));
        assert_eq!((cut.faces[1].prim_count, cut.faces[1].start_index), (0, 3 * rim));
        assert_eq!(cut.vertices, mesh.vertices);
    }
}
