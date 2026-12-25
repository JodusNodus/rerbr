//! The cabin light's bake (ours): what the cabin's surface sees ([`look`]) at points a finger's width apart
//! ([`Points`]), its rays cast at the car's opaque faces ([`Faces`]), laid evenly over the vertices ([`bake`]); and how
//! light gets in ([`SunIn`]).

use super::bounce::Bounced;
use super::faces::{Faces, NO_FACE};
use super::points::Points;
use super::{bounce, with_seen, Mirror, FACING, INTERIOR, MIRROR};
use crate::damage::MeshDamage;
use crate::parallel::in_parallel;
use crate::stage::{Draw, Image, Mesh, StageTexture, TextureRef, Vertex};
use glam::{Vec2, Vec3};
use std::collections::BTreeMap;

/// The rays over a point's hemisphere at first; then about how many more all the points' come to and the most a point
/// takes of them, by how uneven its light still is ([`uneven`]) and how few points lie about it to even it out
/// ([`Points::crowds`]): a dark roof looks closely, the thousands of points on a cage's padding roughly. With as many
/// for every surface (until 2026-12-25) a handful found the windows from the Alpine's headlining, which the rain's light
/// showed in blotches.
const RAYS: usize = 24;
const RAYS_AGAIN: f32 = 1.5e6;
const RAYS_MOST: f32 = 1024.0;
/// The light a cabin's face takes off the others, about, as a share of the open sky's.
const BOUNCED: f32 = 0.02;
/// How far a ray looks, metres: past the car's length, so a ray that has not met the car by then is out of it.
const REACH: f32 = 10.0;
/// How far the near occlusion looks, metres ([`Look::near`]): the cabin's own faces within it close a face in (the
/// binnacle's hood over the dials, the footwells), each by how near it lies.
const NEAR: f32 = 0.3;

/// How near over a point another layer covers it, metres ([`Look::covered`]).
const COVER: f32 = 0.03;

/// What a point of the cabin's surface sees.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Look {
    /// The cosine-weighted share of its hemisphere that is open.
    pub(super) sky: f32,
    /// Where that lies: the mean of the rays' directions, each that meets the car counted zero. The mean's length over
    /// the share says how gathered the open directions are: 2/3 for the whole hemisphere, toward 1 for a narrow window.
    pub(super) seen: Vec3,
    /// The near occlusion: the mean over the rays of how much of [`NEAR`] the face each meets leaves, 0 to 1.
    pub(super) near: f32,
    /// The faces the rays that do not get out meet, one a ray: a face's index where the ray meets its front,
    /// [`NO_FACE`] where it meets a face's back (the back of a door's outer skin is not the skin's sunlit side) or none
    /// of the interior's.
    pub(super) hits: Vec<u32>,
    /// How many rays it cast.
    pub(super) rays: usize,
    /// Whether it lies under another layer: three in four of its rays meet a face within [`COVER`]. Many models line a
    /// roof or a door twice (the skin's inside behind the lining), and the hidden layer's dark smudged the one seen
    /// (the Alpine's roof). Such a point sees what its largest face does where that comes out ([`largest_faces`]).
    pub(super) covered: bool,
}

impl Look {
    /// Takes in what `more` rays from the same place saw.
    fn join(&mut self, more: Option<Look>) {
        let Some(more) = more else { return };
        let share = more.rays as f32 / (self.rays + more.rays) as f32;
        self.sky += (more.sky - self.sky) * share;
        self.seen += (more.seen - self.seen) * share;
        self.near += (more.near - self.near) * share;
        self.hits.extend(more.hits);
        self.rays += more.rays;
    }
}

/// How uneven a ray's sample of the sky leaves the light of a surface that sees `sky` of it, squared: the spread of an
/// open or shut ray over the light the surface has. A face that sees none has only the bounce.
fn uneven(sky: f32) -> f32 {
    sky * (1.0 - sky) / (sky + BOUNCED).powi(2)
}

/// What `rays` cosine-weighted rays from `p` over `normal` see past `faces`, turned `turn` of a round about it so that
/// points side by side look different ways. `normals` are the interior's faces', toward the light.
fn look(faces: &Faces, (p, normal): (Vec3, Vec3), rays: usize, turn: f32, normals: &[Vec3]) -> Look {
    let n = normal.normalize_or_zero();
    if n == Vec3::ZERO {
        return Look { sky: 1.0, ..Look::default() };
    }
    let (t, b) = n.any_orthonormal_pair();
    let mut look = Look::default();
    let mut under = 0;
    for k in 0..rays {
        // A spiral over the disc, lifted onto the hemisphere: cosine-weighted.
        let s = (k as f32 + 0.5) / rays as f32;
        let (sin, cos) = (k as f32 * 2.399_963 + turn * std::f32::consts::TAU).sin_cos();
        let dir = (t * cos + b * sin) * s.sqrt() + n * (1.0 - s).sqrt();
        match faces.seen_from((p, n), dir, REACH) {
            None => {
                look.sky += 1.0;
                look.seen += dir;
            }
            Some((d, face)) => {
                look.near += (1.0 - d / NEAR).max(0.0);
                let front = normals.get(face as usize).is_some_and(|m| m.dot(dir) < 0.0);
                look.hits.push(if front { face } else { NO_FACE });
                under += usize::from(d < COVER);
            }
        }
    }
    let share = 1.0 / rays as f32;
    Look {
        sky: look.sky * share,
        seen: look.seen * share,
        near: look.near * share,
        hits: look.hits,
        rays,
        covered: 4 * under > 3 * rays,
    }
}

/// Whether `draw` writes depth and does not blend (the glass and the cut-out plastic let light in).
pub(super) fn opaque(draw: &Draw) -> bool {
    draw.state.depth_write && !draw.state.blend
}

/// The normal and area of each triangle of `mesh`'s blended draws: the glass.
fn panes(mesh: &Mesh) -> impl Iterator<Item = (Vec3, f32)> + '_ {
    let at = |i: u32| Vec3::from(mesh.vertices[i as usize].position);
    mesh.draws.iter().filter(|draw| draw.state.blend).flat_map(move |draw| {
        mesh.indices[draw.indices.clone()].chunks_exact(3).map(move |t| {
            let cross = (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0]));
            (cross.normalize_or_zero(), 0.5 * cross.length())
        })
    })
}

/// The share of the light at cosine `cos` to a clear pane's normal through its two faces, `(1 - F)^2`, `F` Schlick's
/// with [`PANE_F0`] (`glass.wgsl`'s). Over the sky (the cosine-weighed hemisphere) it is 0.848, `cabin.wgsl`'s
/// `CABIN_SKY_THROUGH`.
pub(crate) fn pane_through(cos: f32) -> f32 {
    let f = PANE_F0 + (1.0 - PANE_F0) * (1.0 - cos.clamp(0.0, 1.0)).powi(5);
    (1.0 - f) * (1.0 - f)
}

const PANE_F0: f32 = 0.04;

/// Whether the exterior set's `draw` is its painted shell (a class that reflects, `Kf` over 0): the rest of the
/// exterior holds its own low-detail cabin (the Escort Mk II's `e_internal`, the i20 WRC 2020's `e_tablero` and
/// `e_jaula`), never drawn in the in-car view, which sat over the interior's dash and shut it off from the sky (the
/// Escort's dash top saw none through the windscreen).
fn shell(draw: &Draw) -> bool {
    opaque(draw) && draw.state.shade.is_some_and(|shade| shade.kf > 0.0)
}

/// The triangles of `mesh`'s [`opaque`] draws.
fn opaque_triangles(mesh: &Mesh) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    triangles_of(mesh, opaque)
}

/// The triangles of `mesh`'s draws that `keep` admits.
fn triangles_of(mesh: &Mesh, keep: fn(&Draw) -> bool) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    let at = |i: u32| Vec3::from(mesh.vertices[i as usize].position);
    mesh.draws.iter().filter(move |draw| keep(draw)).flat_map(move |draw| {
        mesh.indices[draw.indices.clone()].chunks_exact(3).map(move |t| [at(t[0]), at(t[1]), at(t[2])])
    })
}

/// The corners of the largest of `interior`'s opaque faces at each of `points`, its own place without any.
fn largest_faces(interior: &[Mesh], points: &Points) -> Vec<[Vec3; 3]> {
    let mut faces: Vec<(f32, [Vec3; 3])> = points.places.iter().map(|&(place, _)| (0.0, [place; 3])).collect();
    let mut first = 0;
    for mesh in interior {
        for draw in mesh.draws.iter().filter(|draw| opaque(draw)) {
            for t in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(mesh.vertices[i as usize].position));
                let size = (b - a).cross(c - a).length_squared();
                for &i in t {
                    let largest = &mut faces[points.of_vertex[first + i as usize] as usize];
                    if size > largest.0 {
                        *largest = (size, [a, b, c]);
                    }
                }
            }
        }
        first += mesh.vertices.len();
    }
    faces.into_iter().map(|(_, corners)| corners).collect()
}

/// Stores in each vertex of `interior` how much it is shut off from the sky, `1 - sky`, past the opaque faces of
/// `interior` and the [`shell`] of `exterior` (at the same placement), in `specular[2]`, its near occlusion
/// ([`Look::near`]) in `occlusion`, and marks those of its [`opaque`] draws [`INTERIOR`] (the glass the outside is seen
/// through stays lit as in the game), and the glass of its mirror parts (`damage`, per mesh) [`MIRROR`], with where
/// each sees the sky ([`seen`](super::seen)). Returns how light gets into the cabin ([`SunIn`]), the interior's faces'
/// colours read from `textures`.
pub fn bake(
    interior: &mut [Mesh],
    damage: &[MeshDamage],
    exterior: &[Mesh],
    textures: &BTreeMap<TextureRef, StageTexture>,
) -> Option<SunIn> {
    let shell: Vec<[Vec3; 3]> = exterior.iter().flat_map(|mesh| triangles_of(mesh, shell)).collect();
    let triangles: Vec<[Vec3; 3]> = interior.iter().flat_map(opaque_triangles).collect();
    // What moves shades nothing at its rest: the wipers parked over a low dash top, the needles over their dials.
    let moving: Vec<bool> = interior
        .iter()
        .enumerate()
        .flat_map(|(k, mesh)| {
            let moves = damage.get(k).is_some_and(|d| d.wiper || d.needle.is_some());
            opaque_triangles(mesh).map(move |_| moves)
        })
        .collect();
    let faces = Faces::of(&triangles, &moving)?.in_shell(Faces::of(&shell, &[]));
    let vertices: Vec<(Vec3, Vec3)> = interior
        .iter()
        .flat_map(|m| m.vertices.iter().map(|v| (Vec3::from(v.position), Vec3::from(v.normal))))
        .collect();
    let points = Points::of(&vertices);
    let normals = bounce::normals(interior);
    let largest = largest_faces(interior, &points);
    let numbers: Vec<usize> = (0..points.places.len()).collect();
    let see = |k: usize, place: Vec3, rays: usize, turn: f32| {
        look(&faces, (place, points.places[k].1), rays, (k as f32 * 0.618_034 + turn).fract(), &normals)
    };
    let mut looks = in_parallel(&numbers, |&k| {
        let from = |place| see(k, place, RAYS, 0.0);
        let own = from(points.places[k].0);
        if !own.covered {
            return own;
        }
        // Its face may come out from under what covers it here: a horn button whose rim lies in the wheel's hub.
        let [a, b, c] = largest[k];
        let mut inner = [(a + b + c) / 3.0, (a + b) / 2.0, (b + c) / 2.0, (c + a) / 2.0].into_iter().map(from);
        inner.find(|look| !look.covered).map_or(own, |open| Look { covered: true, ..open })
    });
    let about = points.crowds(|k| (!looks[k].covered).then_some(looks[k].sky));
    let needs: Vec<f32> = looks
        .iter()
        .zip(about)
        .map(|(look, (crowd, sky))| if look.covered { 0.0 } else { uneven(sky) / crowd })
        .collect();
    let each = RAYS_AGAIN / needs.iter().sum::<f32>().max(1e-9);
    let more = in_parallel(&numbers, |&k| {
        let rays = (needs[k] * each).min(RAYS_MOST) as usize;
        (rays > 0).then(|| see(k, points.places[k].0, rays, 0.5))
    });
    for (look, more) in looks.iter_mut().zip(more) {
        look.join(more);
    }
    let Bounced { points: bounced, dials, fitted, lifts } = bounce::bake(interior, &points.of_vertex, &looks, textures);
    let dials = in_parallel(&points.places, |&place| dials.iter().map(|dial| dial.on(place, &faces)).sum::<Vec3>());
    // The dials' light as one colour for the car and its share at each point.
    let luma = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let dash = dials.iter().sum::<Vec3>();
    let dash = dash / dash.max_element().max(1e-9);
    let taken: Vec<[f32; 13]> = looks
        .iter()
        .zip(&bounced)
        .zip(&dials)
        .map(|((look, (sky, sun)), &dial)| {
            let ([sx, sy, sz], [r, g, b], [x, y, z]) = (look.seen.into(), (*sky).into(), sun.c1.into());
            [look.sky, sx, sy, sz, look.near, r, g, b, sun.c0, x, y, z, luma(dial) / luma(dash).max(1e-9)]
        })
        .collect();
    let shown: Vec<bool> = looks.iter().map(|look| !look.covered).collect();
    let baked = points.spread(&taken, &shown, &vertices);
    let skies: Vec<(f32, Vec3)> = baked.iter().map(|v| (v[0], Vec3::new(v[1], v[2], v[3]))).collect();
    let panes: Vec<(Vec3, f32)> = interior.iter().chain(exterior).flat_map(panes).collect();
    let sun_in = SunIn { dash, ..SunIn::measure(&faces, interior, &skies, &panes, fitted) };
    // Each texture's albedo lift on its draws, for `cabin_albedo` (`mode.car.z`).
    for draw in interior.iter_mut().flat_map(|mesh| &mut mesh.draws) {
        let lift = draw.state.textures[0].and_then(|key| lifts.get(&key));
        if let (Some(shade), Some(lift)) = (draw.state.shade.as_mut(), lift) {
            shade.albedo_lift = (lift * 100.0).round() as u8;
        }
    }
    let lifted: Vec<String> = lifts.values().filter(|&&l| l < 1.0).map(|l| format!("{l:.2}")).collect();
    eprintln!("cabin: {} of {} textures' albedos lifted ({})", lifted.len(), lifts.len(), lifted.join(", "));
    let mirrors: Vec<Option<Mirror>> = (0..interior.len()).map(|k| damage.get(k).and_then(|d| d.mirror)).collect();
    let glass_parts = mirrors.contains(&Some(Mirror::Glass));
    let mut baked = baked.into_iter();
    for (k, mesh) in interior.iter_mut().enumerate() {
        let Mesh { draws, indices, vertices, .. } = mesh;
        let seen: Vec<Vec3> = vertices
            .iter_mut()
            .zip(baked.by_ref())
            .map(|(vertex, [sky, sx, sy, sz, near, r, g, b, c0, x, y, z, dial])| {
                vertex.specular[2] = 1.0 - sky;
                vertex.occlusion = near;
                let sun = bounce::Linear { c0, c1: Vec3::new(x, y, z) };
                *vertex = bounce::packed(*vertex, (Vec3::new(r, g, b), sun), dial);
                Vec3::new(sx, sy, sz)
            })
            .collect();
        for draw in draws.iter().filter(|draw| opaque(draw)) {
            for &i in &indices[draw.indices.clone()] {
                let vertex = &mut vertices[i as usize];
                vertex.specular[1] = INTERIOR;
                *vertex = with_seen(*vertex, seen[i as usize]);
            }
        }
        let glass = |t: &&[u32]| match mirrors[k] {
            Some(Mirror::Glass) => true,
            Some(Mirror::Housing) if !glass_parts => {
                t.iter().map(|&i| Vec3::from(vertices[i as usize].normal)).sum::<Vec3>().normalize_or_zero().z > FACING
            }
            _ => false,
        };
        let glass: Vec<u32> = indices.chunks_exact(3).filter(glass).flatten().copied().collect();
        for i in glass {
            let vertex = &mut vertices[i as usize];
            vertex.specular[1] = MIRROR;
            *vertex = with_seen(*vertex, seen[i as usize]);
        }
    }
    Some(sun_in)
}

/// How light gets into the cabin (ours), means over the interior set's opaque faces by area, each weighed by how far it
/// is inside the cabin ([`inside`]): the sun on each by the sun's direction in the car's model space, `n.l` where the
/// sun reaches it past the car's opaque faces, measured at load for [`SUN_DIRECTIONS`] directions over the sphere from
/// [`SUN_FACES`] of the faces, with the share of the sun the glass lets through from each (its panes weighed by their
/// area toward the sun, [`pane_through`]; 1 with no glass that way, an open cockpit); the share of the sky each sees
/// and where it sees it ([`Look`]). The interior set holds the body seen through the glass too, which takes in
/// light the cabin does not: counted, it took the Clio Rally3's sky share from 0.055 to 0.361.
#[derive(Debug, Clone, PartialEq)]
pub struct SunIn {
    directions: Vec<Vec3>,
    lit: Vec<f32>,
    through: Vec<f32>,
    /// The mean sky share and the mean of where the faces see it (model space).
    pub sky: f32,
    pub seen: Vec3,
    /// The faces' mean sun as the bounce's bake fitted it ([`bounce`]), by which the vertices' sun bounce is
    /// scaled to the measured mean ([`SunIn::bounce_scale`]).
    fitted: bounce::Linear,
    /// The colour of the light the lit dials give the cabin about them, brightest channel 1; black without any.
    pub dash: Vec3,
}

/// The most [`SunIn::bounce_scale`] gives.
const BOUNCE_SCALE_MOST: f32 = 4.0;

/// The directions [`SunIn`] measures.
const SUN_DIRECTIONS: usize = 128;
/// The most faces [`SunIn`] measures from (every so many of them, for the load's time).
const SUN_FACES: usize = 3000;
/// How sharply [`SunIn::at`] weighs the measured directions by their closeness.
const SUN_SHARPNESS: i32 = 32;

/// The sky share over which a face goes from inside the cabin to outside it (the body seen through the glass), the
/// range over which `cabin.wgsl` lights a face as the outside view does (`CABIN_OUT`).
const OUTSIDE: [f32; 2] = [0.6, 0.9];

/// How far a face that sees `sky` of the sky is inside the cabin, 1 to 0 over [`OUTSIDE`].
pub(super) fn inside(sky: f32) -> f32 {
    let t = ((sky - OUTSIDE[0]) / (OUTSIDE[1] - OUTSIDE[0])).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// The largest texel the albedo is read at: the texture's level at most this wide.
const ALBEDO_LEVEL: u32 = 64;
/// The most a face's albedo is taken as (`shader.wgsl`'s `ALBEDO_MOST`).
const ALBEDO_MOST: f32 = 0.9;
/// The cabin's textures' decoding (`CABIN_GAMMA` in `cabin.wgsl`).
const CABIN_GAMMA: f32 = 1.6;

/// The cabin's albedos (ours, 2026-12-22; `cabin_albedo` in `cabin.wgsl`). Its textures are painted for the game's
/// light, darker than its materials: decoded (`CABIN_GAMMA`), the median cabin pixel in view lay at 0.007 (GR Yaris)
/// to 0.056 (quattro A2) where dark plastic, cloth and carbon are about 0.04 to 0.05, and the cabin measured a fifth to
/// a hundredth of a real one's luminance (`notes/renderer.md`, light audit). Within a car the textures differ as much
/// (the Clio Rally3's main atlas 0.004 at its median face, its other 0.037). Each texture's albedos are lifted by a
/// power under [`ALBEDO_MOST`] ([`albedo_lift`]) so that its median face, by area inside the cabin, is
/// [`DARK_ALBEDO`], its light texels (a white cage, a coloured button) where they were: a scale lifting the dark
/// texture with them washed the GR Yaris's wheel buttons out. None is under [`ALBEDO_LEAST`] (black flock and velvet).
const DARK_ALBEDO: f32 = 0.04;
const ALBEDO_LEAST: f32 = 0.01;
/// The least power [`albedo_lift`] gives (a texel at 0.004 lifted to 0.04 takes 0.57).
const LIFT_LEAST: f32 = 0.5;

/// The power that lifts a texture's albedos ([`calibrated`]) from its faces' decoded albedos' luminance and weights:
/// its median face to [`DARK_ALBEDO`], 1 for a texture lighter than that.
pub(super) fn albedo_lift(faces: impl Iterator<Item = (f32, f32)>) -> f32 {
    let mut faces: Vec<(f32, f32)> = faces.filter(|&(_, weight)| weight > 0.0).collect();
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = faces.iter().map(|f| f.1).sum::<f32>() / 2.0;
    let mut below = 0.0;
    let median = faces.iter().find(|f| {
        below += f.1;
        below >= half
    });
    let Some(&(median, _)) = median.filter(|f| f.0 < DARK_ALBEDO) else { return 1.0 };
    ((DARK_ALBEDO / ALBEDO_MOST).ln() / (median.max(1e-6) / ALBEDO_MOST).ln()).clamp(LIFT_LEAST, 1.0)
}

/// A decoded albedo `raw` lifted by the power `lift` under [`ALBEDO_MOST`], at least [`ALBEDO_LEAST`].
pub(super) fn calibrated(raw: Vec3, lift: f32) -> Vec3 {
    raw.map(|x| (ALBEDO_MOST * (x / ALBEDO_MOST).max(0.0).powf(lift)).clamp(ALBEDO_LEAST, ALBEDO_MOST))
}

/// The interior's faces' decoded albedo, as `cabin.wgsl` decodes them before [`calibrated`]: the texel at a face's
/// middle (its texture's level at most [`ALBEDO_LEVEL`] wide) times its vertex colour.
pub(super) struct Albedos<'a> {
    textures: &'a BTreeMap<TextureRef, StageTexture>,
    decoded: BTreeMap<TextureRef, Option<(usize, usize, Vec<u8>)>>,
}

impl<'a> Albedos<'a> {
    pub(super) fn new(textures: &'a BTreeMap<TextureRef, StageTexture>) -> Albedos<'a> {
        Albedos { textures, decoded: BTreeMap::new() }
    }

    fn texel(&mut self, key: &TextureRef, uv: Vec2) -> Option<Vec3> {
        let textures = self.textures;
        let entry =
            self.decoded.entry(*key).or_insert_with(|| rgba_at_most(textures.get(key)?.image.as_ref()?, ALBEDO_LEVEL));
        let (w, h, rgba) = entry.as_ref()?;
        let x = ((uv.x.rem_euclid(1.0) * *w as f32) as usize).min(w - 1);
        let y = ((uv.y.rem_euclid(1.0) * *h as f32) as usize).min(h - 1);
        let at = (y * w + x) * 4;
        Some(Vec3::new(rgba[at] as f32, rgba[at + 1] as f32, rgba[at + 2] as f32) / 255.0)
    }

    /// The albedo of `draw`'s face of vertices `v`.
    pub(super) fn of(&mut self, draw: &Draw, v: [&Vertex; 3]) -> Vec3 {
        let middle = v.iter().map(|v| Vec2::from(v.uv0)).sum::<Vec2>() / 3.0;
        let tint = v.iter().map(|v| Vec3::new(v.color[0] as f32, v.color[1] as f32, v.color[2] as f32)).sum::<Vec3>()
            / (3.0 * 255.0);
        let colour =
            draw.state.textures[0].as_ref().and_then(|key| self.texel(key, middle)).unwrap_or(Vec3::ONE) * tint;
        colour.powf(CABIN_GAMMA)
    }
}

impl SunIn {
    /// The faces' mean sky share and where they see it ([`SunIn`]), `skies` per vertex of `interior` in order
    /// ([`Look`]).
    fn incoming(interior: &[Mesh], skies: &[(f32, Vec3)]) -> (f32, Vec3) {
        let (mut area, mut sky, mut seen) = (0.0, 0.0, Vec3::ZERO);
        let mut first = 0;
        for mesh in interior {
            for draw in mesh.draws.iter().filter(|draw| opaque(draw)) {
                for t in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                    let t = [t[0], t[1], t[2]];
                    let v = t.map(|i| &mesh.vertices[i as usize]);
                    let [a, b, c] = v.map(|v| Vec3::from(v.position));
                    let size = 0.5 * (b - a).cross(c - a).length();
                    let [sa, sb, sc] = t.map(|i| skies[first + i as usize]);
                    let share = (sa.0 + sb.0 + sc.0) / 3.0;
                    let size = size * inside(share);
                    area += size;
                    sky += size * share;
                    seen += size * (sa.1 + sb.1 + sc.1) / 3.0;
                }
            }
            first += mesh.vertices.len();
        }
        if area <= 0.0 {
            return (0.0, Vec3::ZERO);
        }
        (sky / area, seen / area)
    }

    fn measure(
        faces: &Faces,
        interior: &[Mesh],
        skies: &[(f32, Vec3)],
        panes: &[(Vec3, f32)],
        fitted: bounce::Linear,
    ) -> SunIn {
        let (sky, seen) = SunIn::incoming(interior, skies);
        // The faces inside the cabin by area ([`inside`]): the body seen through the glass takes in light the cabin does
        // not.
        let mut places: Vec<(Vec3, Vec3, f32)> = Vec::new();
        let mut first = 0;
        for mesh in interior {
            let vertex = |i: u32| &mesh.vertices[i as usize];
            for draw in mesh.draws.iter().filter(|draw| opaque(draw)) {
                for t in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                    let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(vertex(i).position));
                    let normal = t.iter().map(|&i| Vec3::from(vertex(i).normal)).sum::<Vec3>().normalize_or_zero();
                    let share = t.iter().map(|&i| skies[first + i as usize].0).sum::<f32>() / 3.0;
                    places.push(((a + b + c) / 3.0, normal, inside(share) * 0.5 * (b - a).cross(c - a).length()));
                }
            }
            first += mesh.vertices.len();
        }
        let places: Vec<_> = places.iter().step_by(places.len().div_ceil(SUN_FACES).max(1)).copied().collect();
        let area: f32 = places.iter().map(|f| f.2).sum();
        let directions: Vec<Vec3> = (0..SUN_DIRECTIONS)
            .map(|k| {
                // A Fibonacci spiral over the sphere.
                let y = 1.0 - 2.0 * (k as f32 + 0.5) / SUN_DIRECTIONS as f32;
                let (r, angle) = ((1.0 - y * y).sqrt(), k as f32 * 2.399_963);
                Vec3::new(r * angle.cos(), y, r * angle.sin())
            })
            .collect();
        let lit = in_parallel(&directions, |&l| {
            let sum: f32 = places
                .iter()
                .filter(|&&(_, n, _)| n.dot(l) > 0.0)
                .filter(|&&(p, n, _)| faces.seen_from((p, n), l, REACH).is_none())
                .map(|&(_, n, a)| a * n.dot(l))
                .sum();
            if area > 0.0 {
                sum / area
            } else {
                0.0
            }
        });
        let through = directions
            .iter()
            .map(|&l| {
                let (sum, weight) = panes.iter().fold((0.0, 0.0), |(sum, weight), &(n, a)| {
                    let cos = n.dot(l).abs();
                    (sum + a * cos * pane_through(cos), weight + a * cos)
                });
                if weight > 0.0 {
                    sum / weight
                } else {
                    1.0
                }
            })
            .collect();
        SunIn { directions, lit, through, sky, seen, fitted, dash: Vec3::ZERO }
    }

    /// The cabin's mean sun with the sun toward `to_sun` (model space): the measured directions near it, weighed.
    pub fn at(&self, to_sun: Vec3) -> f32 {
        self.weighed(&self.lit, to_sun)
    }

    /// The baked sun bounce's scale with the sun toward `to_sun` (model space): the faces' measured mean sun over the
    /// fit's ([`SunIn::fitted`]). The fit's two bands smear the sun that gets in only through the windows over every
    /// direction, so where the roof shades it the fit is too high; the measured mean keeps the cabin's total and the fit
    /// says where it lands. At most [`BOUNCE_SCALE_MOST`].
    pub fn bounce_scale(&self, to_sun: Vec3) -> f32 {
        (self.at(to_sun) / self.fitted.at(to_sun.normalize_or_zero()).max(1e-4)).min(BOUNCE_SCALE_MOST)
    }

    /// The share of the sun toward `to_sun` (model space) the glass lets in.
    pub fn through(&self, to_sun: Vec3) -> f32 {
        self.weighed(&self.through, to_sun)
    }

    /// `values` per measured direction at `to_sun`: the directions near it, weighed.
    fn weighed(&self, values: &[f32], to_sun: Vec3) -> f32 {
        let to_sun = to_sun.normalize_or_zero();
        let (sum, weight) = self.directions.iter().zip(values).fold((0.0, 0.0), |(sum, weight), (d, &value)| {
            let w = d.dot(to_sun).max(0.0).powi(SUN_SHARPNESS);
            (sum + w * value, weight + w)
        });
        if weight > 0.0 {
            sum / weight
        } else {
            0.0
        }
    }
}

/// A texture's level at most `largest` wide as RGBA rows, its width and height.
pub(crate) fn rgba_at_most(image: &Image, largest: u32) -> Option<(usize, usize, Vec<u8>)> {
    match image {
        Image::Solid(texel) => Some((1, 1, texel.to_vec())),
        Image::Dds(bytes) => {
            let file = rbr_formats::dds::parse(bytes).ok()?;
            let levels = file.levels();
            let level = levels.iter().find(|l| l.width.max(l.height) <= largest).or(levels.last())?;
            let rgba = rbr_image::dds_level_rgba(file.format, level.data, level.width, level.height);
            Some((level.width as usize, level.height as usize, rgba))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::{Address, DrawState, Layer, Lod};
    use bytemuck::Zeroable;

    #[test]
    fn a_bc7_textures_colour_is_read() {
        let file = rbr_image::encode_bc7(false, 8, 8, [200, 100, 50, 255].repeat(64));
        let (w, h, rgba) = rgba_at_most(&Image::Dds(file), 4).unwrap();
        assert_eq!((w, h), (4, 4));
        assert!(rgba.iter().zip([200u8, 100, 50, 255].iter().cycle()).all(|(a, b)| a.abs_diff(*b) < 6), "{rgba:?}");
    }

    #[test]
    fn a_dark_texture_is_lifted_to_a_dark_plastic_its_light_texels_kept() {
        // Most of the area at 0.01, the median: lifted to `DARK_ALBEDO`, the light and the darkest with it.
        let lift = albedo_lift([(0.002, 1.0), (0.01, 4.0), (0.3, 1.0)].into_iter());
        assert!(lift > LIFT_LEAST && lift < 1.0, "{lift}");
        assert!((calibrated(Vec3::splat(0.01), lift).x - DARK_ALBEDO).abs() < 1e-4);
        let light = calibrated(Vec3::splat(0.3), lift).x;
        assert!(light > 0.3 && light < 0.5, "{light}");
        assert_eq!(calibrated(Vec3::splat(ALBEDO_MOST), lift).x, ALBEDO_MOST);
        assert_eq!(calibrated(Vec3::ZERO, lift).x, ALBEDO_LEAST);
        assert_eq!(albedo_lift([(0.2, 1.0)].into_iter()), 1.0, "a light texture keeps its albedos");
    }

    /// One opaque draw of `triangles`, each vertex with `normal`.
    fn opaque_mesh(triangles: &[[Vec3; 3]], normal: Vec3) -> Mesh {
        let vertices: Vec<Vertex> = triangles
            .iter()
            .flatten()
            .map(|&p| Vertex { position: p.into(), normal: normal.into(), ..Vertex::zeroed() })
            .collect();
        Mesh {
            layer: Layer::Solid,
            bounds: None,
            cell: None,
            indices: (0..vertices.len() as u32).collect(),
            draws: vec![Draw {
                indices: 0..vertices.len(),
                state: DrawState {
                    textures: [None, None],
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
                },
                lod: Lod::Always,
            }],
            vertices,
            sun_cascades: true,
        }
    }

    /// The two triangles of the square `a b c d`.
    fn square(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> [[Vec3; 3]; 2] {
        [[a, b, c], [a, c, d]]
    }

    /// The sky share, where it lies and the near occlusion at `p` over `normal`.
    fn sees(faces: &Faces, p: Vec3, normal: Vec3) -> (f32, Vec3, f32) {
        let look = look(faces, (p, normal), 64, 0.0, &[]);
        (look.sky, look.seen, look.near)
    }

    #[test]
    fn a_floor_sees_the_sky_and_a_roof_takes_it() {
        let floor = square(
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(1.0, 0.0, -1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(-1.0, 0.0, 1.0),
        );
        let faces = Faces::of(&floor, &[]).unwrap();
        assert_eq!(sees(&faces, Vec3::ZERO, Vec3::Y).0, 1.0);
        // A roof 0.5 m up over a 2 m square: only the rays low toward the sides get out.
        let roof = square(
            Vec3::new(-1.0, 0.5, -1.0),
            Vec3::new(1.0, 0.5, -1.0),
            Vec3::new(1.0, 0.5, 1.0),
            Vec3::new(-1.0, 0.5, 1.0),
        );
        let faces = Faces::of(&[floor, roof].concat(), &[]).unwrap();
        let (under, _, near) = sees(&faces, Vec3::ZERO, Vec3::Y);
        assert!(under > 0.05 && under < 0.4, "{under}");
        // The roof lies past the near occlusion's reach overhead; only the rays low toward it meet it within reach.
        assert!(near < 0.05, "{near}");
        // A shelf 0.1 m over the floor closes it in.
        let shelf = square(
            Vec3::new(-1.0, 0.1, -1.0),
            Vec3::new(1.0, 0.1, -1.0),
            Vec3::new(1.0, 0.1, 1.0),
            Vec3::new(-1.0, 0.1, 1.0),
        );
        let faces_shelf = Faces::of(&[floor, shelf].concat(), &[]).unwrap();
        let (_, _, near) = sees(&faces_shelf, Vec3::ZERO, Vec3::Y);
        assert!(near > 0.3 && near < 0.9, "{near}");
        // Facing a wall a hand away from the edge, it sees out the open side.
        assert!(sees(&faces, Vec3::new(0.95, 0.25, 0.0), Vec3::X).0 > 0.8);
    }

    #[test]
    fn a_layer_under_another_is_covered() {
        let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let sheet = |y: f32| square(at(-1.0, y, -1.0), at(1.0, y, -1.0), at(1.0, y, 1.0), at(-1.0, y, 1.0));
        let covered = |over: f32, y: f32| {
            let faces = Faces::of(&[sheet(0.0), sheet(over)].concat(), &[]).unwrap();
            look(&faces, (at(0.0, y, 0.0), Vec3::Y), 64, 0.0, &[Vec3::Y; 4]).covered
        };
        assert!(covered(0.01, 0.0) && !covered(0.01, 0.01), "the lower of two linings");
        assert!(!covered(0.02, 0.0), "a slot's floor is in the cabin");
    }

    #[test]
    fn a_face_with_its_corners_under_a_frame_takes_its_middles_light() {
        let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let sheet = |[a, b]: [f32; 2], z: f32, y: f32| square(at(a, y, -z), at(b, y, -z), at(b, y, z), at(a, y, z));
        // A button 10 cm square, 4 cm at two sides of it under a frame 1 cm over it.
        let button = opaque_mesh(&sheet([-0.05, 0.05], 0.05, 0.0), Vec3::Y);
        let frame = [sheet([-0.2, -0.01], 0.2, 0.01), sheet([0.01, 0.2], 0.2, 0.01)].concat();
        let mut interior = [button, opaque_mesh(&frame, Vec3::Y)];
        bake(&mut interior, &[], &[], &BTreeMap::new()).unwrap();
        let shut = |mesh: &Mesh| mesh.vertices.iter().map(|v| v.specular[2]).fold(0.0, f32::max);
        assert!((0.1..0.6).contains(&shut(&interior[0])), "{}", shut(&interior[0]));
        assert!(shut(&interior[1]) < 0.01, "{}", shut(&interior[1]));
    }

    #[test]
    fn the_shells_copy_of_a_face_does_not_shut_it_off() {
        let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let sheet = |y: f32| square(at(-1.0, y, -1.0), at(1.0, y, -1.0), at(1.0, y, 1.0), at(-1.0, y, 1.0));
        let seen = |y: f32| {
            let faces = Faces::of(&sheet(0.0), &[]).unwrap().in_shell(Faces::of(&sheet(y), &[]));
            look(&faces, (Vec3::ZERO, Vec3::Y), 64, 0.0, &[Vec3::Y; 2])
        };
        assert_eq!(seen(0.03).sky, 1.0);
        let roof = seen(0.1);
        assert!(roof.sky < 0.1 && roof.hits.iter().all(|&hit| hit == NO_FACE), "{roof:?}");
    }

    #[test]
    fn a_lit_dial_lights_what_faces_it() {
        let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let dial = |k: f32| square(at(-k, 0.0, -k), at(k, 0.0, -k), at(k, 0.0, k), at(-k, 0.0, k));
        let (panel, hood) = (dial(0.05), dial(0.05).map(|t| t.map(|p| p + 0.3 * Vec3::Y)));
        let image = |rgba: [u8; 4]| rbr_formats::dds::rgba8_file(4, 4, &rgba.repeat(16));
        let key = TextureRef { set: crate::stage::TextureSet::Car, index: 0 };
        let lit = |glow: Option<Vec<u8>>| {
            let texture = StageTexture { request: String::new(), image: Some(Image::Dds(image([255; 4]))), glow };
            let mut dials = opaque_mesh(&panel, Vec3::Y);
            dials.draws[0].state.textures[0] = Some(key);
            let mut interior = [dials, opaque_mesh(&hood, Vec3::NEG_Y)];
            let sun_in = bake(&mut interior, &[], &[], &BTreeMap::from([(key, texture)])).unwrap();
            let share = |mesh: &Mesh| mesh.vertices[0].sky_dir >> 16;
            (share(&interior[0]), share(&interior[1]), sun_in.dash)
        };
        let (panel, hood, dash) = lit(Some(image([0, 255, 0, 0])));
        assert_eq!((panel, dash), (0, Vec3::Y), "a green dial, which sees none itself");
        // The square of the root: 0.01 m2 a good 0.3 m over it.
        let share = (hood as f32 / 65535.0).powi(2);
        assert!((0.025..0.035).contains(&share), "{share}");
        assert_eq!(lit(None), (0, 0, Vec3::ZERO), "without a mask");
    }

    #[test]
    fn a_wiper_over_the_glass_shades_no_dash() {
        let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let floor = square(at(-1.0, 0.0, -1.0), at(1.0, 0.0, -1.0), at(1.0, 0.0, 1.0), at(-1.0, 0.0, 1.0));
        // A finger over the floor.
        let wiper = square(at(-0.2, 0.01, -0.2), at(0.2, 0.01, -0.2), at(0.2, 0.01, 0.2), at(-0.2, 0.01, 0.2));
        let faces = [floor, wiper].concat();
        assert_eq!(sees(&Faces::of(&faces, &[]).unwrap(), Vec3::ZERO, Vec3::Y).0, 0.0);
        let left_out: Vec<bool> = (0..faces.len()).map(|k| k >= floor.len()).collect();
        assert_eq!(sees(&Faces::of(&faces, &left_out).unwrap(), Vec3::ZERO, Vec3::Y).0, 1.0);
    }

    #[test]
    fn a_face_by_an_open_side_sees_the_sky_that_way() {
        // Over a floor, under a roof 0.5 m up that reaches past x = -1 but stops at x = 1: the sky is seen toward +x.
        let floor = square(
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(1.0, 0.0, -1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(-1.0, 0.0, 1.0),
        );
        let roof = square(
            Vec3::new(-3.0, 0.5, -3.0),
            Vec3::new(1.0, 0.5, -3.0),
            Vec3::new(1.0, 0.5, 3.0),
            Vec3::new(-3.0, 0.5, 3.0),
        );
        let faces = Faces::of(&[floor, roof].concat(), &[]).unwrap();
        let (share, seen, _) = sees(&faces, Vec3::new(0.5, 0.0, 0.0), Vec3::Y);
        assert!(share > 0.1 && share < 0.6, "{share}");
        assert!(seen.x > 0.5 * seen.length(), "{seen}");
        // Gathered: the mean's length over the share is past the whole hemisphere's 2/3.
        assert!(seen.length() / share > 0.7, "{seen} {share}");
        // Below the floor, facing down: all open, the mean at the whole hemisphere's.
        let (open, wide, _) = sees(&faces, Vec3::new(0.0, -0.1, 0.0), Vec3::NEG_Y);
        assert_eq!(open, 1.0);
        assert!((wide.length() - 2.0 / 3.0).abs() < 0.02, "{wide}");
    }

    #[test]
    fn a_pane_passes_less_at_a_slant() {
        assert!((pane_through(1.0) - 0.96 * 0.96).abs() < 1e-6);
        assert!(pane_through(0.2) < 0.75 && pane_through(0.0) == 0.0);
        // Over the cosine-weighed hemisphere: `cabin.wgsl`'s `CABIN_SKY_THROUGH`.
        let steps = 10_000;
        let sky: f32 = (0..steps).map(|k| (k as f32 + 0.5) / steps as f32).map(|c| pane_through(c) * 2.0 * c).sum();
        assert!((sky / steps as f32 - 0.848).abs() < 1e-3, "{}", sky / steps as f32);
    }

    #[test]
    fn the_sun_gets_in_under_an_open_side() {
        // A floor under a roof open toward +x, as the interior's one opaque face.
        let floor = square(
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(-1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, -1.0),
        );
        let roof = square(
            Vec3::new(-3.0, 0.5, -3.0),
            Vec3::new(1.0, 0.5, -3.0),
            Vec3::new(1.0, 0.5, 3.0),
            Vec3::new(-3.0, 0.5, 3.0),
        );
        let faces = Faces::of(&[floor, roof].concat(), &[]).unwrap();
        let mut mesh = opaque_mesh(&floor, Vec3::Y);
        for v in &mut mesh.vertices {
            v.color = [128, 128, 128, 255];
        }
        let skies: Vec<(f32, Vec3)> = mesh
            .vertices
            .iter()
            .map(|v| sees(&faces, Vec3::from(v.position), Vec3::from(v.normal)))
            .map(|(sky, seen, _)| (sky, seen))
            .collect();
        let sun_in = SunIn::measure(&faces, &[mesh], &skies, &[], Default::default());
        // Seen out the open side only.
        assert!(sun_in.sky > 0.05 && sun_in.sky < 0.6, "{}", sun_in.sky);
        assert!(sun_in.seen.x > 0.0, "{}", sun_in.seen);
        let low_side = sun_in.at(Vec3::new(1.0, 0.4, 0.0));
        assert!(low_side > 0.05, "{low_side}");
        for shut in [Vec3::Y, Vec3::new(-1.0, 0.4, 0.0), Vec3::NEG_Y] {
            assert!(sun_in.at(shut) < 0.1 * low_side, "{shut}: {}", sun_in.at(shut));
        }
    }

    #[test]
    fn a_closed_box_sees_no_sky() {
        let (l, h) = (Vec3::splat(-0.5), Vec3::splat(0.5));
        let corner = |x: bool, y: bool, z: bool| {
            Vec3::new([l.x, h.x][x as usize], [l.y, h.y][y as usize], [l.z, h.z][z as usize])
        };
        let faces = [
            square(
                corner(false, false, false),
                corner(true, false, false),
                corner(true, false, true),
                corner(false, false, true),
            ),
            square(
                corner(false, true, false),
                corner(true, true, false),
                corner(true, true, true),
                corner(false, true, true),
            ),
            square(
                corner(false, false, false),
                corner(true, false, false),
                corner(true, true, false),
                corner(false, true, false),
            ),
            square(
                corner(false, false, true),
                corner(true, false, true),
                corner(true, true, true),
                corner(false, true, true),
            ),
            square(
                corner(false, false, false),
                corner(false, true, false),
                corner(false, true, true),
                corner(false, false, true),
            ),
            square(
                corner(true, false, false),
                corner(true, true, false),
                corner(true, true, true),
                corner(true, false, true),
            ),
        ];
        let faces = Faces::of(&faces.concat(), &[]).unwrap();
        let (sky, seen, _) = sees(&faces, Vec3::new(0.0, -0.5, 0.0), Vec3::Y);
        assert_eq!((sky, seen), (0.0, Vec3::ZERO));
    }
}
