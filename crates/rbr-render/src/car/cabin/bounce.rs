//! The light the cabin's faces bounce onto each other, per vertex (ours, 2026-11-25). In place of a closed room of one
//! mean albedo, `a / (1 - a)`, which gave every face the same bounce (until 2026-11-25), each vertex gathers what its
//! own rays meet ([`super::bake::Look::hits`]): the faces' light times their albedo, over [`BOUNCES`] bounces. Two
//! terms, per unit of the light that comes in through the glass: the sky's (each face lit by the share of the sky it
//! sees, as the window light lights it) and the sun's, which depends on where the sun is, as a linear function of its
//! direction in the car's model space ([`Linear`], which the open rays give, [`Linear::of`]). The sun's bounce is grey,
//! coloured by the sky bounce's hue (the same faces give both back). `cabin.wgsl` reads them (`cabin_bounce`,
//! `cabin_irradiance`).
//!
//! The lit dials light the cabin about them at night ([`Dial`]; the binnacle, the hands).

use super::bake::{albedo_lift, calibrated, inside, opaque, rgba_at_most, Albedos, Look};
use super::faces::{Faces, START};
use crate::parallel::in_parallel;
use crate::stage::{Draw, Image, Mesh, StageTexture, TextureRef, Vertex};
use glam::{Mat4, Vec2, Vec3};
use std::collections::BTreeMap;

/// How many times the light goes round the cabin.
const BOUNCES: usize = 3;

/// `c0 + c1 . d` for a direction `d`: a light's dependence on where the sun is, fitted over the sphere (the mean and three
/// times the mean of the light times the direction, spherical harmonics' first two bands).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Linear {
    pub c0: f32,
    pub c1: Vec3,
}

impl Linear {
    /// The sun on a face that sees the outside as `look` says: over the sphere the mean of `n.l` past the car is a
    /// quarter of the cosine-weighted open share, and three times the mean of it times the direction three quarters of
    /// the open rays' mean.
    fn of(look: &Look) -> Linear {
        Linear { c0: 0.25 * look.sky, c1: 0.75 * look.seen }
    }

    fn scaled(self, k: f32) -> Linear {
        Linear { c0: self.c0 * k, c1: self.c1 * k }
    }

    fn plus(self, other: Linear) -> Linear {
        Linear { c0: self.c0 + other.c0, c1: self.c1 + other.c1 }
    }

    /// Its value toward `d`, at least 0.
    pub fn at(self, d: Vec3) -> f32 {
        (self.c0 + self.c1.dot(d)).max(0.0)
    }
}

/// An interior face: its albedo, the sky share it sees, its sun past the car, its vertices' points and its area as
/// `SunIn` weighs it (by how far it is inside the cabin).
struct Face {
    albedo: Vec3,
    sky: f32,
    sun: Linear,
    points: [usize; 3],
    weight: f32,
}

/// The normals of `interior`'s opaque faces in the bake's order, by which a ray's hit counts only on a face's front.
pub(super) fn normals(interior: &[Mesh]) -> Vec<Vec3> {
    let normal = |mesh: &Mesh, t: &[u32]| {
        t.iter().map(|&i| Vec3::from(mesh.vertices[i as usize].normal)).sum::<Vec3>().normalize_or_zero()
    };
    interior
        .iter()
        .flat_map(|mesh| {
            mesh.draws
                .iter()
                .filter(|draw| opaque(draw))
                .flat_map(move |draw| mesh.indices[draw.indices.clone()].chunks_exact(3).map(move |t| normal(mesh, t)))
        })
        .collect()
}

/// The light the cabin's faces give each other, from the points' `looks` (whose hits are the interior's opaque faces in
/// order) and each vertex's point (`of_vertex`, all the meshes' vertices in order).
pub(super) fn bake(
    interior: &[Mesh],
    of_vertex: &[u32],
    looks: &[Look],
    textures: &BTreeMap<TextureRef, StageTexture>,
) -> Bounced {
    let mut albedos = Albedos::new(textures);
    let mut printing = Printing { textures, lit: BTreeMap::new() };
    let mut dials: BTreeMap<[[i32; 3]; 2], Dial> = BTreeMap::new();
    let mut faces: Vec<Face> = Vec::new();
    let mut keys: Vec<Option<TextureRef>> = Vec::new();
    let mut first = 0;
    for mesh in interior {
        for draw in mesh.draws.iter().filter(|draw| opaque(draw)) {
            for t in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                let t = [t[0], t[1], t[2]];
                let v = t.map(|i| &mesh.vertices[i as usize]);
                let [a, b, c] = v.map(|v| Vec3::from(v.position));
                let points = t.map(|i| of_vertex[first + i as usize] as usize);
                let sky = points.iter().map(|&i| looks[i].sky).sum::<f32>() / 3.0;
                let sun = points.iter().fold(Linear::default(), |sum, &i| sum.plus(Linear::of(&looks[i])));
                let area = 0.5 * (b - a).cross(c - a).length();
                let shown = printing.of(draw, v);
                if shown.max_element() > PRINTED {
                    let light = area * shown;
                    let normal = v.iter().map(|v| Vec3::from(v.normal)).sum::<Vec3>().normalize_or_zero();
                    let middle = (a + b + c) / 3.0;
                    let key = [middle / DIAL_CELL, 1.5 * normal].map(|v| v.round().as_ivec3().to_array());
                    let dial = dials.entry(key).or_default();
                    dial.light += light;
                    dial.place += middle * light.element_sum();
                    dial.normal += normal * light.element_sum();
                }
                let weight = inside(sky) * area;
                faces.push(Face { albedo: albedos.of(draw, v), sky, sun: sun.scaled(1.0 / 3.0), points, weight });
                keys.push(draw.state.textures[0]);
            }
        }
        first += mesh.vertices.len();
    }
    let luma = |albedo: Vec3| albedo.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let mut grouped: BTreeMap<TextureRef, Vec<(f32, f32)>> = BTreeMap::new();
    for (face, key) in faces.iter().zip(&keys) {
        if let Some(key) = key {
            grouped.entry(*key).or_default().push((luma(face.albedo), face.weight));
        }
    }
    let lifts: BTreeMap<TextureRef, f32> =
        grouped.into_iter().map(|(key, faces)| (key, albedo_lift(faces.into_iter()))).collect();
    let faces: Vec<Face> = faces
        .into_iter()
        .zip(&keys)
        .map(|(face, key)| {
            let lift = key.and_then(|key| lifts.get(&key).copied()).unwrap_or(1.0);
            Face { albedo: calibrated(face.albedo, lift), ..face }
        })
        .collect();
    let area: f32 = faces.iter().map(|f| f.weight).sum();
    let fitted = faces
        .iter()
        .fold(Linear::default(), |sum, f| sum.plus(f.sun.scaled(f.weight)))
        .scaled(if area > 0.0 { 1.0 / area } else { 0.0 });
    let placed = |dial: Dial| Dial {
        place: dial.place / dial.light.element_sum(),
        normal: dial.normal.normalize_or_zero(),
        ..dial
    };
    let dials = dials.into_values().map(placed).collect();
    Bounced { points: gather(&faces, looks), dials, fitted, lifts }
}

/// What [`bake`] finds, per point and of the whole cabin.
pub(super) struct Bounced {
    /// The bounce each point takes: the sky's per channel and the sun's.
    pub(super) points: Vec<(Vec3, Linear)>,
    /// The lit dials.
    pub(super) dials: Vec<Dial>,
    /// The faces' mean sun, weighed as `SunIn` weighs them.
    pub(super) fitted: Linear,
    /// Each texture's albedo lift ([`albedo_lift`]), by which its faces' albedos are taken.
    pub(super) lifts: BTreeMap<TextureRef, f32>,
}

/// The lit printing about one place of the cabin ([`DIAL_CELL`]) as one small light: where its middle is, the way it
/// faces, and its light over its area, m2, linear, white printing at a dial's luminance as 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Dial {
    place: Vec3,
    normal: Vec3,
    light: Vec3,
}

/// The least mean light of a face that counts as printed: under it the masks' compression.
const PRINTED: f32 = 1e-3;
/// The side of the cells whose lit faces make one [`Dial`], metres.
const DIAL_CELL: f32 = 0.05;
/// The least share of a point's half space whose light is worth a ray.
const DIAL_LEAST: f32 = 1e-4;

impl Dial {
    /// What a point of normal `n` at `p` takes of its light past `faces`, as a mean over the point's half space (that
    /// of a disc of its area seen from there).
    pub(super) fn on(&self, (p, n): (Vec3, Vec3), faces: &Faces) -> Vec3 {
        let (dir, away) = (self.place - p).normalize_and_length();
        let facing = n.dot(dir).max(0.0) * (-self.normal.dot(dir)).max(0.0);
        let area = self.light.max_element();
        let share = self.light * facing / (std::f32::consts::PI * away * away + area);
        let clear = || faces.hit(p + n * START, dir, away - 2.0 * START).is_none();
        if share.max_element() > DIAL_LEAST && clear() {
            share
        } else {
            Vec3::ZERO
        }
    }
}

/// The light the faces of a texture with a glow mask give off at night, linear, against white printing at a dial's
/// luminance: the texel through its mask as `backlit` in `shader.wgsl` shows it. Each texture's in levels
/// ([`lit_levels`]), as the printing is finer than one face and coarser than another.
struct Printing<'a> {
    textures: &'a BTreeMap<TextureRef, StageTexture>,
    lit: BTreeMap<TextureRef, Option<Vec<Vec<Vec3>>>>,
}

/// The widest level of a lit texture read, texels: the ticks and digits are still themselves.
const PRINTING: u32 = 1024;

impl Printing<'_> {
    /// The mean over `draw`'s face of vertices `v`, from the level whose cells are about a quarter of it.
    fn of(&mut self, draw: &Draw, v: [&Vertex; 3]) -> Vec3 {
        let Some(key) = draw.state.textures[0] else { return Vec3::ZERO };
        let textures = self.textures;
        let lit = self.lit.entry(key).or_insert_with(|| textures.get(&key).and_then(lit_levels));
        let Some(levels) = lit else { return Vec3::ZERO };
        let uv = v.map(|v| Vec2::from(v.uv0));
        let across = (uv[0].max(uv[1]).max(uv[2]) - uv[0].min(uv[1]).min(uv[2])).max_element();
        let level = ((4.0 / across.max(1e-6)).log2().max(0.0) as usize).min(levels.len() - 1);
        let (cells, side) = (&levels[level], 1 << level);
        let at = |uv: f32| ((uv.rem_euclid(1.0) * side as f32) as usize).min(side - 1);
        let inside = [[4, 1, 1], [1, 4, 1], [1, 1, 4], [2, 2, 2], [3, 3, 0], [3, 0, 3], [0, 3, 3]];
        let taken = inside.map(|parts: [u8; 3]| {
            let uv = uv.iter().zip(parts).map(|(uv, part)| *uv * f32::from(part) / 6.0).sum::<Vec2>();
            cells[at(uv.y) * side + at(uv.x)]
        });
        taken.iter().sum::<Vec3>() / taken.len() as f32
    }
}

/// `texture`'s light in cells, 1, 2, 4 and so on a side, down to two of its texels ([`PRINTING`]); `None` without a
/// glow mask.
fn lit_levels(texture: &StageTexture) -> Option<Vec<Vec<Vec3>>> {
    let glow = texture.glow.as_ref()?;
    // DXT1 has no alpha to read (`renderer::textures::Glow`).
    let white = rbr_formats::dds::parse(glow).ok()?.format != rbr_formats::dds::Format::Dxt1;
    let (w, h, texels) = rgba_at_most(texture.image.as_ref()?, PRINTING)?;
    let (across, down, mask) = rgba_at_most(&Image::Dds(glow.clone()), PRINTING)?;
    let linear: Vec<f32> = (0..=255).map(|c| (c as f32 / 255.0).powf(2.2)).collect();
    let finest = (w.min(h) / 2).max(1).ilog2();
    let mut side = 1 << finest;
    let mut cells = vec![(Vec3::ZERO, 0.0f32); side * side];
    for (k, texel) in texels.chunks_exact(4).enumerate() {
        let (x, y) = (k % w, k / w);
        let through = &mask[4 * (y * down / h * across + x * across / w)..][..4];
        let shown = |c: usize| {
            let light = u32::from(through[c]) + if white { u32::from(through[3]) } else { 0 };
            linear[(u32::from(texel[c]) * light.min(255) / 255) as usize]
        };
        let (light, count) = &mut cells[y * side / h * side + x * side / w];
        *light += Vec3::new(shown(0), shown(1), shown(2));
        *count += 1.0;
    }
    let mut levels = vec![cells.into_iter().map(|(light, count)| light / count).collect::<Vec<Vec3>>()];
    while side > 1 {
        side /= 2;
        let finer = &levels[levels.len() - 1];
        let mean = |k: usize| {
            let corner = 2 * (k / side) * 2 * side + 2 * (k % side);
            [0, 1, 2 * side, 2 * side + 1].map(|next| finer[corner + next]).iter().sum::<Vec3>() / 4.0
        };
        levels.push((0..side * side).map(mean).collect());
    }
    levels.reverse();
    Some(levels)
}

/// The light round the cabin, [`BOUNCES`] times: each face gives back its albedo times what it takes in (its own sky
/// and sun and the bounce at its points), each point takes in the mean over its rays of what the faces they meet give
/// back.
fn gather(faces: &[Face], looks: &[Look]) -> Vec<(Vec3, Linear)> {
    let grey = |albedo: Vec3| albedo.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let taken = |given: &[(Vec3, Linear)]| -> Vec<(Vec3, Linear)> {
        in_parallel(looks, |look| {
            let met = look.hits.iter().filter_map(|&h| given.get(h as usize));
            let (sky, sun) = met.fold((Vec3::ZERO, Linear::default()), |(sky, sun), &(face_sky, face_sun)| {
                (sky + face_sky, sun.plus(face_sun))
            });
            (sky / look.rays.max(1) as f32, sun.scaled(1.0 / look.rays.max(1) as f32))
        })
    };
    let mut given: Vec<(Vec3, Linear)> =
        faces.iter().map(|f| (f.albedo * f.sky, f.sun.scaled(grey(f.albedo)))).collect();
    for _ in 1..BOUNCES {
        let at = taken(&given);
        given = faces
            .iter()
            .map(|f| {
                let (sky, sun) = f.points.iter().fold((Vec3::ZERO, Linear::default()), |(sky, sun), &i| {
                    (sky + at[i].0 / 3.0, sun.plus(at[i].1.scaled(1.0 / 3.0)))
                });
                (f.albedo * (f.sky + sky), f.sun.plus(sun).scaled(grey(f.albedo)))
            })
            .collect();
    }
    taken(&given)
}

/// The most of the sky's bounce a vertex holds (`bounce[1]`, three 10-bit square roots).
const SKY_MOST: f32 = 1.0;
/// The sun bounce's direction term against its mean at most (`bounce[0]`, three 10-bit shares of -it to it).
const SUN_SLOPE: f32 = 2.0;

fn ten_bits(x: f32) -> u32 {
    (x.clamp(0.0, 1.0) * 1023.0).round() as u32
}

/// `vertex` with its bounce: the sky's in `bounce[1]`, the sun's mean in the low half of `sky_dir` (a 16-bit square
/// root), its direction term against the mean in `bounce[0]`, and the dials' light (`dial`, a share of white
/// printing's) in the high half of `sky_dir`, as `shader.wgsl`'s `cabin_bounce` reads them.
pub(super) fn packed(vertex: Vertex, (sky, sun): (Vec3, Linear), dial: f32) -> Vertex {
    let sky = (sky / SKY_MOST).max(Vec3::ZERO).powf(0.5);
    let c0 = sun.c0.max(0.0);
    let slope = if c0 > 0.0 { sun.c1 / c0 } else { Vec3::ZERO };
    Vertex {
        bounce: [slope_bits(slope), ten_bits(sky.x) | ten_bits(sky.y) << 10 | ten_bits(sky.z) << 20],
        sky_dir: root_bits(c0) | root_bits(dial) << 16,
        ..vertex
    }
}

fn root_bits(x: f32) -> u32 {
    (x.clamp(0.0, 1.0).sqrt() * 65535.0).round() as u32
}

fn slope_bits(slope: Vec3) -> u32 {
    let bits = |x: f32| ten_bits(0.5 + 0.5 * x / SUN_SLOPE);
    bits(slope.x) | bits(slope.y) << 10 | bits(slope.z) << 20
}

fn slope_of(bits: u32) -> Vec3 {
    let share = |k: u32| ((bits >> k) & 1023) as f32 / 1023.0;
    Vec3::new(share(0), share(10), share(20)).map(|s| (2.0 * s - 1.0) * SUN_SLOPE)
}

/// `vertex`'s sun bounce turned by `matrix` with the part it is on (`cabin::turned`).
pub(super) fn turned(vertex: Vertex, matrix: Mat4) -> Vertex {
    let slope = matrix.transform_vector3(slope_of(vertex.bounce[0]));
    Vertex { bounce: [slope_bits(slope), vertex.bounce[1]], ..vertex }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    #[test]
    fn a_fitted_sun_takes_the_cosine_toward_the_sun() {
        // A face open to the whole sky: its mean n.l over the sphere is 1/4, the direction term half the normal, which
        // its look's share and mean direction give.
        let n = Vec3::Y;
        let open = Look { sky: 1.0, seen: n * 2.0 / 3.0, ..Look::default() };
        assert!((Linear::of(&open).c0 - 0.25).abs() < 1e-6 && (Linear::of(&open).c1 - 0.5 * n).length() < 1e-6);
        let steps = 4000;
        let fit = (0..steps)
            .map(|k| {
                let y = 1.0 - 2.0 * (k as f32 + 0.5) / steps as f32;
                let (r, a) = ((1.0 - y * y).sqrt(), k as f32 * 2.399_963);
                Vec3::new(r * a.cos(), y, r * a.sin())
            })
            .filter(|d| n.dot(*d) > 0.0)
            .fold(Linear::default(), |sum, d| sum.plus(Linear { c0: 1.0, c1: 3.0 * d }.scaled(n.dot(d))))
            .scaled(1.0 / steps as f32);
        assert!((fit.c0 - 0.25).abs() < 1e-3 && (fit.c1 - 0.5 * n).length() < 1e-2, "{fit:?}");
        assert!(fit.at(Vec3::Y) > fit.at(Vec3::X) && fit.at(Vec3::NEG_Y) == 0.0);
    }

    #[test]
    fn two_faces_light_each_other_and_a_ray_out_takes_nothing() {
        let face = |sky: f32, points: [usize; 3]| Face {
            albedo: Vec3::splat(0.5),
            sky,
            sun: Linear { c0: 0.2, c1: Vec3::Y * 0.1 },
            points,
            weight: 1.0,
        };
        let faces = [face(1.0, [0, 0, 0]), face(0.0, [1, 1, 1])];
        // Point 0's rays meet face 1 on half of them; point 1's meet face 0 on all.
        let looks = |hits: [Vec<u32>; 2]| hits.map(|hits| Look { hits, rays: 64, ..Look::default() });
        let at = gather(&faces, &looks([vec![1; 32], vec![0; 64]]));
        // Face 0 gives 0.5 of its full sky and its bounce; point 1 takes it from all its rays.
        assert!(at[1].0.x > 0.5 && at[1].0.x < 0.6, "{:?}", at[1]);
        // Face 1 sees no sky: it gives back only what point 1 takes, half of that reaches point 0.
        assert!(at[0].0.x > 0.0 && at[0].0.x < 0.5 * at[1].0.x, "{:?}", at[0]);
        assert!(at[1].1.c0 > 0.1 && at[1].1.c1.y > 0.0, "{:?}", at[1]);
        // A ray past the faces (the exterior shell) gives nothing.
        assert_eq!(gather(&faces, &looks([vec![7; 64], vec![7; 64]]))[0], (Vec3::ZERO, Linear::default()));
    }

    #[test]
    fn the_packed_bounce_reads_back_and_turns() {
        let sun = Linear { c0: 0.25, c1: Vec3::new(0.0, 0.25, 0.0) };
        let v = packed(Vertex::zeroed(), (Vec3::new(0.04, 0.09, 0.16), sun), 0.04);
        let sky = Vec3::new(0.2, 0.3, 0.4) * 1023.0;
        assert_eq!(v.bounce[1], sky.x.round() as u32 | (sky.y.round() as u32) << 10 | (sky.z.round() as u32) << 20);
        assert_eq!((v.sky_dir & 0xffff, v.sky_dir >> 16), (32768, 13107));
        assert!((slope_of(v.bounce[0]) - Vec3::Y).length() < 0.01);
        let turn = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
        assert!((slope_of(turned(v, turn).bounce[0]) - Vec3::NEG_X).length() < 0.01);
    }
}
