//! Where water stands on the wet roads ([`crate::renderer::Enhance::wet`], ours, not the game's look): how far each
//! ground vertex lies below the ground around it, so the puddles (`puddle_shape` in `water.wgsl`) are larger in dips
//! and along the road's lower edges. The game's own puddle quads (`.col` list A) are not used: only 10 of the 43
//! retail maps have them (gravel stages, none on tarmac).
//!
//! The road is every opaque, unlit near ground draw (`DrawState::ground`) with a specular map, over all
//! meshes, since the stage splits it into chunks; measured against the road only (with the terrain about it, the
//! whole road lay below its banks). Each vertex is compared with the mean height of the
//! ground vertices in the 3 x 3 cells about it at two scales ([`CELLS`]), measured from the vertex's tangent plane
//! (its smooth normal) at their mean position: a discrete Laplacian, zero on a plane however steep, positive in a
//! hollow. The renderer passes it to the shader in the length of the vertex normal
//! (1 + lowness), which every other use normalises away.
//!
//! The road is the ground whose collision surface takes the film ([`mark_roads`], [`Vertex::wet`]), the retail
//! stages' and the RSF stages' alike; the game's specular maps (only on retail roads) are left to its own shine.

use crate::parallel::in_parallel;
use crate::particles::ground::{Ground, Hit};
use crate::stage::{Draw, Layer, Mesh, TextureRef, Vertex};
use glam::{Vec3, Vec3Swizzles};
use rbr_formats::lsp_keys::{Class, KEYS};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

/// [`Vertex::edge`] of the off-road ground's vertices (ours, the grass field, [`mark_ground`]): the road's edge distance
/// is 0 or more, so a negative one marks ground. The grass field lowers it by how likely the ground is grass, 0 to 1
/// (`grass::prior`), for the ground shader's thatch.
pub(crate) const GROUND_MARK: f32 = -1.0;

/// A stage whose ground is more than one in this many triangles on snow is a snow stage.
const SNOW_STAGE: usize = 20;

/// The cells' sizes, metres, and each scale's share: ruts and potholes, then dips along the road.
const CELLS: [(f32, f32); 2] = [(1.0, 0.6), (4.0, 0.4)];
/// The depth below the mean, metres, that counts as fully low.
const DEEP: f32 = 0.08;

/// Whether `draw` of `mesh` is the ground: opaque and unlit, the near ground ([`DrawState::ground`]).
///
/// [`DrawState::ground`]: crate::stage::DrawState::ground
pub(crate) fn ground(mesh: &Mesh, draw: &Draw) -> bool {
    mesh.layer == Layer::Solid && draw.state.shade.is_none() && draw.state.alpha_ref.is_none() && draw.state.ground
}

/// The share of the wet film a ground of surface `name` takes (ours): tarmac all, gravel and dirt half, the rest
/// (grass, rock, verges) none.
fn film_by_name(name: &str) -> f32 {
    let name = name.trim_start_matches("US2_").trim_start_matches("BR2_");
    if name.starts_with("Tarmac_") {
        1.0
    } else if ["Gravel_", "Dirt_"].iter().any(|p| name.starts_with(p)) {
        0.5
    } else {
        0.0
    }
}

/// How strongly a road of surface `name` takes its relief material (ours, [`relief_grains`]): by its grade, a coarse
/// gravel's or tarmac's stones all of it, a fine one's less, hard-packed dirt little (RSF Svince's hard dirt road,
/// smooth to the eye, took the gravel's stones whole); and 1 where a gravel's loose layer lies deep (`_Deep`,
/// `_Deeper`), else 0: BTB Karankamäki's and Kuri Bush 2's smooth roads are `Gravel_Coarse` too, for the most part
/// `_Shallow`.
fn grain_by_name(name: &str) -> [f32; 2] {
    let name = name.trim_start_matches("US2_").trim_start_matches("BR2_");
    let grade =
        |grades: [(&str, f32); 3]| grades.into_iter().find(|(grade, _)| name.contains(grade)).map_or(1.0, |g| g.1);
    if name.starts_with("Dirt_") {
        [grade([("_Hard", 0.3), ("_Medium", 0.45), ("_Soft", 0.6)]), 0.0]
    } else {
        let deep = name.starts_with("Gravel_") && name.contains("_Deep");
        [grade([("_Fine", 0.6), ("_Medium", 0.8), ("_Coarse", 1.0)]), f32::from(u8::from(deep))]
    }
}

/// [`grain_by_name`] of each road surface id in the exe's `MaterialManager` table ([`film_by_name`] its roads); 0 for
/// the others.
static GRAIN: LazyLock<[[f32; 2]; 256]> = LazyLock::new(|| {
    let mut by_id = [[0.0; 2]; 256];
    for key in KEYS.iter().filter(|k| k.class == Class::MaterialManager && film_by_name(k.key) > 0.0) {
        if let Some(grain) = by_id.get_mut(key.offset as usize) {
            *grain = grain_by_name(key.key);
        }
    }
    by_id
});

/// Each road texture's relief strength and deep loose layer's share ([`grain_by_name`]): the means over the road
/// triangles it is drawn on, by the collision surface under each (`mode.bank.w` and `.z`, `relief` in
/// `terrain_detail.wgsl`).
pub(crate) fn relief_grains(ground: &[GroundTriangle]) -> BTreeMap<TextureRef, [f32; 2]> {
    let mut sums: BTreeMap<TextureRef, [f32; 3]> = BTreeMap::new();
    for triangle in ground.iter().filter(|t| t.road) {
        let (Some(texture), Some(hit)) = (triangle.texture, triangle.hit) else { continue };
        let [grain, deep] = GRAIN.get(hit.surface as usize).copied().unwrap_or_default();
        if grain > 0.0 {
            let sum = sums.entry(texture).or_default();
            *sum = [sum[0] + grain, sum[1] + deep, sum[2] + 1.0];
        }
    }
    sums.into_iter().map(|(texture, [grain, deep, count])| (texture, [grain / count, deep / count])).collect()
}

/// Whether a `MaterialManager` surface is snow (`SnowOnGravel_*`, `SnowOnIce_*`, `Snowwall*`): the snow scan's ground
/// (`Enhance::snow`; ours).
fn snow_by_name(name: &str) -> bool {
    name.trim_start_matches("US2_").trim_start_matches("BR2_").starts_with("Snow")
}

/// [`snow_by_name`] of each surface id in the exe's `MaterialManager` table.
static SNOW: LazyLock<[bool; 256]> = LazyLock::new(|| {
    let mut by_id = [false; 256];
    for key in KEYS.iter().filter(|k| k.class == Class::MaterialManager) {
        if let Some(snow) = by_id.get_mut(key.offset as usize) {
            *snow = snow_by_name(key.key);
        }
    }
    by_id
});

/// [`Vertex::wet`] of the snow's ground vertices that take no film: below the film's shares, so nothing of the wet road
/// takes them (ours, the snow scan).
pub(crate) const SNOW_MARK: f32 = -1.0;

/// [`film_by_name`] of each surface id in the exe's `MaterialManager` table; none for an id it lacks.
static FILM: LazyLock<[f32; 256]> = LazyLock::new(|| {
    let mut by_id = [0.0; 256];
    for key in KEYS.iter().filter(|k| k.class == Class::MaterialManager) {
        if let Some(share) = by_id.get_mut(key.offset as usize) {
            *share = film_by_name(key.key);
        }
    }
    by_id
});

/// Whether each surface id is in the exe's `MaterialManager` table. Gabiria's road has stretches on id 254, which the
/// table lacks: they share the road's texture and mesh but took no film (a hard edge across the wet tarmac).
static NAMED: LazyLock<[bool; 256]> = LazyLock::new(|| {
    let mut by_id = [false; 256];
    for key in KEYS.iter().filter(|k| k.class == Class::MaterialManager) {
        if let Some(named) = by_id.get_mut(key.offset as usize) {
            *named = true;
        }
    }
    by_id
});

/// The farthest from the road's edge, metres, that [`Vertex::edge`] tells apart.
const EDGE_RANGE: f32 = 8.0;
/// A position, in centimetres: the key that joins the vertices the stage splits across meshes and chunks.
type Spot = [i32; 3];
/// The two ends of a road edge.
type Segment = ([f32; 3], [f32; 3]);

fn spot(p: [f32; 3]) -> Spot {
    p.map(|c| (c * 100.0).round() as i32)
}

/// The distance from `p` to the segment `a` to `b`.
fn segment_distance(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab = [0, 1, 2].map(|c| b[c] - a[c]);
    let ap = [0, 1, 2].map(|c| p[c] - a[c]);
    let len2 = ab.iter().map(|c| c * c).sum::<f32>();
    let t = if len2 > 0.0 { (ap.iter().zip(&ab).map(|(x, y)| x * y).sum::<f32>() / len2).clamp(0.0, 1.0) } else { 0.0 };
    (0..3).map(|c| (ap[c] - t * ab[c]).powi(2)).sum::<f32>().sqrt()
}

/// A ground triangle: its mesh, its vertex indices, its draw's first texture, its centre's height, the collision hit
/// under its centre, and whether it may be road ([`ground_triangles`]).
pub(crate) struct GroundTriangle {
    m: usize,
    t: [usize; 3],
    texture: Option<TextureRef>,
    y: f32,
    hit: Option<Hit>,
    road: bool,
}

/// The ground triangles of `meshes`, in order. The hits go over the machine's threads: a large stage has millions of
/// triangles, each a lookup in the collision grid. With `roads` ([`roads`]) only the triangles that look like one of its
/// textures and lie by its driveline may be road; without, all.
pub(crate) fn ground_triangles(meshes: &[Mesh], collision: &Ground, roads: Option<&Roads>) -> Vec<GroundTriangle> {
    let line = roads.map(|roads| Line::new(&roads.driveline));
    let mut found = Vec::new();
    for (m, mesh) in meshes.iter().enumerate() {
        for draw in mesh.draws.iter().filter(|draw| ground(mesh, draw)) {
            for t in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                let t = [0, 1, 2].map(|k| t[k] as usize);
                if t.iter().any(|&i| i >= mesh.vertices.len()) {
                    continue;
                }
                let centre = [0, 1, 2].map(|c| t.iter().map(|&i| mesh.vertices[i].position[c]).sum::<f32>() / 3.0);
                let road = match (roads, &line) {
                    (Some(roads), Some(line)) => {
                        look(mesh, draw, t).is_some_and(|look| roads.textures.contains(&look))
                            && line.beside(Vec3::from(centre))
                    }
                    _ => true,
                };
                found.push((m, t, draw.state.textures[0], centre, road));
            }
        }
    }
    let hits = in_parallel(&found, |&(.., [x, y, z], _)| collision.below([x, z, y]));
    found
        .into_iter()
        .zip(hits)
        .map(|((m, t, texture, [_, y, _], road), hit)| GroundTriangle { m, t, texture, y, hit, road })
        .collect()
}

/// The texture a ground triangle shows: the second one where it blends in over half (by the vertex alpha), else the
/// first.
fn look(mesh: &Mesh, draw: &Draw, t: [usize; 3]) -> Option<TextureRef> {
    let weight: f32 = t.iter().map(|&i| f32::from(mesh.vertices[i].color[3])).sum::<f32>() / (3.0 * 255.0);
    match draw.state.textures {
        [_, Some(second)] if draw.state.second_texture && weight > 0.5 => Some(second),
        [first, _] => first,
    }
}

/// How far the driveline may lie over or under the ground it runs on, metres ([`roads`]), and the road over or under the
/// driveline beside it ([`Line::beside`]).
const ROAD_REACH: f32 = 2.0;
/// How far the road reaches to either side of the driveline, metres ([`Line::beside`]): the driveline is a racing line
/// (a converted stage's AI line), at times by one edge of the road.
const ROAD_SIDE: f32 = 10.0;
/// A texture is the road's when it is under at least this many of the driveline's points ([`roads`]): one is a stray
/// triangle's.
const ROAD_POINTS: usize = 2;
/// A texture is the road's when it is under at least this share of the driveline's points it lies beside (within
/// [`ROAD_SIDE`]; [`roads`]): the driveline runs on the road, and only past the ground about it.
const ROAD_SHARE: f32 = 0.15;

/// Where the road is on a stage whose collision surfaces do not tell it from the ground about it (ours; a BTB stage's
/// terrain is often tarmac to the physics: Cueva Santa's fields are `Tarmac_Fine_Covered`; Coll de la Teixeta, converted,
/// is all AC's `KRB`, tarmac too): the ground showing one of the road's textures, by the driveline.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Roads {
    /// What the ground triangle under each of the driveline's points shows ([`look`]), the nearest within
    /// [`ROAD_REACH`] of its height, under at least [`ROAD_POINTS`] of them. Some stages' roads are tiles of textures
    /// of their own (Coll de la Teixeta's, baked from AC's layers, each under a few points).
    pub textures: HashSet<TextureRef>,
    /// The driveline's points, in stage space.
    pub driveline: Vec<Vec3>,
}

/// The driveline's segments by [`Line::CELL`] cells (each in the cells within [`ROAD_SIDE`] of it).
struct Line<'a> {
    points: &'a [Vec3],
    cells: HashMap<(i32, i32), Vec<u32>>,
}

impl<'a> Line<'a> {
    const CELL: f32 = 16.0;

    fn new(points: &'a [Vec3]) -> Line<'a> {
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, pair) in points.windows(2).enumerate() {
            let low = cell_of((pair[0].min(pair[1]) - ROAD_SIDE).to_array(), Self::CELL);
            let high = cell_of((pair[0].max(pair[1]) + ROAD_SIDE).to_array(), Self::CELL);
            for cell in (low.0..=high.0).flat_map(|x| (low.1..=high.1).map(move |z| (x, z))) {
                cells.entry(cell).or_default().push(i as u32);
            }
        }
        Line { points, cells }
    }

    /// Whether `p` lies within [`ROAD_SIDE`] of the driveline across and [`ROAD_REACH`] of its height there.
    fn beside(&self, p: Vec3) -> bool {
        let Some(segments) = self.cells.get(&cell_of(p.to_array(), Self::CELL)) else { return false };
        segments.iter().any(|&i| {
            let (a, b) = (self.points[i as usize], self.points[i as usize + 1]);
            let along = b.xz() - a.xz();
            let t = (p.xz() - a.xz()).dot(along) / along.length_squared().max(1e-6);
            let at = a.lerp(b, t.clamp(0.0, 1.0));
            at.xz().distance(p.xz()) < ROAD_SIDE && (p.y - at.y).abs() < ROAD_REACH
        })
    }
}

/// Where the road of `meshes` is ([`Roads`]), by `driveline`.
pub(crate) fn roads(meshes: &[Mesh], driveline: &[Vec3]) -> Roads {
    const CELL: f32 = 16.0;
    let mut points: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
    for (i, p) in driveline.iter().enumerate() {
        points.entry(cell_of(p.to_array(), CELL)).or_default().push(i as u32);
    }
    // Each mesh's (point, height off it, look) for the triangles under a point, and the (point, look) of those beside
    // it, over the load's threads.
    let found = in_parallel(meshes, |mesh| {
        let (mut under, mut beside) = (Vec::new(), HashSet::new());
        for draw in mesh.draws.iter().filter(|draw| ground(mesh, draw)) {
            for t in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                let t = [0, 1, 2].map(|k| t[k] as usize);
                if t.iter().any(|&i| i >= mesh.vertices.len()) {
                    continue;
                }
                let Some(look) = look(mesh, draw, t) else { continue };
                let corners = t.map(|i| Vec3::from(mesh.vertices[i].position));
                let centre = (corners[0] + corners[1] + corners[2]) / 3.0;
                let low = cell_of((corners[0].min(corners[1]).min(corners[2]) - ROAD_SIDE).to_array(), CELL);
                let high = cell_of((corners[0].max(corners[1]).max(corners[2]) + ROAD_SIDE).to_array(), CELL);
                for cell in (low.0..=high.0).flat_map(|x| (low.1..=high.1).map(move |z| (x, z))) {
                    for &i in points.get(&cell).into_iter().flatten() {
                        let p = driveline[i as usize];
                        if let Some(y) = crate::sky_dome::height_over(&corners, p.xz()) {
                            if (y - p.y).abs() < ROAD_REACH {
                                under.push((i, (y - p.y).abs(), look));
                                beside.insert((i, look));
                            }
                        } else if centre.xz().distance(p.xz()) < ROAD_SIDE && (centre.y - p.y).abs() < ROAD_REACH {
                            beside.insert((i, look));
                        }
                    }
                }
            }
        }
        (under, beside)
    });
    let mut nearest: HashMap<u32, (f32, TextureRef)> = HashMap::new();
    let mut beside: HashSet<(u32, TextureRef)> = HashSet::new();
    for (under, near) in found {
        for (i, off, look) in under {
            if nearest.get(&i).is_none_or(|&(best, _)| off < best) {
                nearest.insert(i, (off, look));
            }
        }
        beside.extend(near);
    }
    // Per texture, the points it is under and those it lies beside.
    let mut counts: HashMap<TextureRef, [usize; 2]> = HashMap::new();
    for &(_, look) in nearest.values() {
        counts.entry(look).or_default()[0] += 1;
    }
    for (_, look) in beside {
        counts.entry(look).or_default()[1] += 1;
    }
    let textures = (counts.into_iter())
        .filter(|&(_, [under, beside])| under >= ROAD_POINTS && under as f32 >= ROAD_SHARE * beside as f32)
        .map(|(texture, _)| texture)
        .collect();
    Roads { textures, driveline: driveline.to_vec() }
}

/// The ground vertices of `meshes` with their share of the wet film ([`film_by_name`], [`Vertex::wet`]): the most of
/// their triangles' (`ground`, [`ground_triangles`]), each by the collision surface under its centre. A road's edge vertices lie on the verge's
/// surface as often as on the road's; by the vertex, a road two triangles wide was half wet across. Then the road's
/// edge: an edge of a film triangle that a ground triangle without film shares (by position, over all meshes), and
/// each film vertex's distance to the nearest ([`Vertex::edge`]). With `by_texture` a film triangle takes the share most
/// of its texture's film triangles have; without, its own: a BTB stage's texture is often an atlas of the road and the
/// ground about it (Bareyo's road strip is tarmac to the physics, its verges dirt), whose verges took the road's film.
pub(crate) fn mark_roads(meshes: &mut [Mesh], ground: &[GroundTriangle], by_texture: bool) {
    // Each ground triangle with its texture and the share of the surface under it, and per texture how many film
    // triangles take each share: a stage may tag stretches of its tarmac as gravel (RSF Bois de Bie, 46000 of its 185000
    // road triangles), so a film triangle takes the share most of its texture's film triangles have.
    let mut shares = Vec::new();
    let mut unnamed = HashSet::new();
    let mut snowy = Vec::new();
    let mut votes: HashMap<Option<TextureRef>, HashMap<u32, u32>> = HashMap::new();
    for &GroundTriangle { m, t, texture, hit, road, .. } in ground {
        let surface = hit.map_or(0, |hit| hit.surface);
        let share = if road { FILM.get(surface as usize).copied().unwrap_or(0.0) } else { 0.0 };
        if share > 0.0 {
            *votes.entry(texture).or_default().entry(share.to_bits()).or_default() += 1;
        }
        if SNOW.get(surface as usize).copied().unwrap_or(false) {
            snowy.push((m, t));
        }
        if road && !NAMED.get(surface as usize).copied().unwrap_or(false) {
            unnamed.insert((m, t));
        }
        shares.push((m, t, texture, share));
    }
    let most: HashMap<_, f32> = votes
        .into_iter()
        .filter_map(|(texture, shares)| {
            let (bits, _) = shares.into_iter().max_by_key(|&(bits, count)| (count, bits))?;
            Some((texture, f32::from_bits(bits)))
        })
        .collect();
    // A triangle on a surface the table lacks takes its texture's share too (before the road's edge is looked for).
    if by_texture {
        for share in shares.iter_mut().filter(|s| unnamed.contains(&(s.0, s.1))) {
            share.3 = most.get(&share.2).copied().unwrap_or(share.3);
        }
    }
    // The film triangles' edges, each with whether a ground triangle without film shares it: the road's edge. Only the
    // film's go in the map and the others' are looked up, over the load's threads (every ground edge counted, 2.3M on
    // 580, took 0.5 s).
    let sides = |mesh: &Mesh, t: [usize; 3]| {
        [0, 1, 2].map(|k| {
            let [a, b] = [t[k], t[(k + 1) % 3]].map(|i| spot(mesh.vertices[i].position));
            (a.min(b), a.max(b))
        })
    };
    let mut edges: HashMap<(Spot, Spot), bool> = HashMap::new();
    for &(m, t, ..) in shares.iter().filter(|s| s.3 > 0.0) {
        for side in sides(&meshes[m], t) {
            edges.insert(side, false);
        }
    }
    let others: Vec<_> = shares.iter().filter(|s| s.3 == 0.0).map(|&(m, t, ..)| (m, t)).collect();
    let touching = in_parallel(&others, |&(m, t)| sides(&meshes[m], t).map(|side| edges.contains_key(&side)));
    for (&(m, t), touching) in others.iter().zip(touching).filter(|(_, touching)| touching.contains(&true)) {
        for (side, _) in sides(&meshes[m], t).into_iter().zip(touching).filter(|&(_, touches)| touches) {
            edges.insert(side, true);
        }
    }
    for (m, t, texture, share) in shares {
        let share = if share > 0.0 && by_texture { most.get(&texture).copied().unwrap_or(share) } else { share };
        for i in t {
            let vertex = &mut meshes[m].vertices[i];
            vertex.wet = vertex.wet.max(share);
        }
    }
    // The snow's vertices that took no film.
    for (m, t) in snowy {
        for i in t {
            let wet = &mut meshes[m].vertices[i].wet;
            if *wet <= 0.0 {
                *wet = SNOW_MARK;
            }
        }
    }
    let mut grid: HashMap<(i32, i32), Vec<Segment>> = HashMap::new();
    for (&(a, b), _) in edges.iter().filter(|(_, &shared)| shared) {
        let [a, b] = [a, b].map(|s| s.map(|c| c as f32 / 100.0));
        let (x, z) = (cell_of(a, EDGE_RANGE), cell_of(b, EDGE_RANGE));
        for cx in x.0.min(z.0)..=x.0.max(z.0) {
            for cz in x.1.min(z.1)..=x.1.max(z.1) {
                grid.entry((cx, cz)).or_default().push((a, b));
            }
        }
    }
    // Each road vertex's distance to the nearest edge, over the load's threads (0.23 s one mesh after another on 580).
    let nearest = |p: [f32; 3]| {
        let (x, z) = cell_of(p, EDGE_RANGE);
        (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dz| (x + dx, z + dz)))
            .filter_map(|c| grid.get(&c))
            .flatten()
            .map(|&(a, b)| segment_distance(p, a, b))
            .fold(EDGE_RANGE, f32::min)
    };
    let distances = in_parallel(meshes, |mesh| {
        let road = ground_vertices(mesh).collect::<std::collections::BTreeSet<_>>();
        road.into_iter().map(|i| (i, nearest(mesh.vertices[i].position))).collect::<Vec<_>>()
    });
    for (mesh, distances) in meshes.iter_mut().zip(distances) {
        for (i, edge) in distances {
            mesh.vertices[i].edge = edge;
        }
    }
}

/// How far a road's tarmac reaches over the road material the collision calls gravel or dirt for the sheen, metres.
const SHOULDER_REACH: f32 = 8.0;

/// Marks what the BTB road sheen (`Surface::sheen`, `ReRbrSheen`) needs beyond [`mark_roads`], over a road ([`roads`]):
/// the road material (a texture of `roads`) the collision calls gravel or dirt (0.5), within [`SHOULDER_REACH`] of
/// tarmac, takes the tarmac's 1 (Roure's shoulders showed as a dark band beside the sheened tarmac).
pub(crate) fn mark_sheen(meshes: &mut [Mesh], roads: &Roads) {
    const CELL: f32 = SHOULDER_REACH;
    let mut tarmac: HashMap<(i32, i32), Vec<[f32; 3]>> = HashMap::new();
    for mesh in meshes.iter() {
        for i in ground_vertices(mesh).collect::<HashSet<_>>() {
            let v = &mesh.vertices[i];
            if v.wet >= 1.0 {
                tarmac.entry(cell_of(v.position, CELL)).or_default().push(v.position);
            }
        }
    }
    let near = |p: [f32; 3]| {
        let (x, z) = cell_of(p, CELL);
        (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dz| (x + dx, z + dz)))
            .filter_map(|c| tarmac.get(&c))
            .flatten()
            .any(|t| (t[0] - p[0]).hypot(t[2] - p[2]) < SHOULDER_REACH && (t[1] - p[1]).abs() < ROAD_REACH)
    };
    let marks = in_parallel(meshes, |mesh| {
        let mut marks = HashMap::<usize, f32>::new();
        for draw in &mesh.draws {
            let sheen = draw.state.surface.is_some_and(|s| s.sheen.is_some());
            let on_road = draw.state.textures[0].is_some_and(|t| roads.textures.contains(&t));
            if !sheen {
                continue;
            }
            for &i in &mesh.indices[draw.indices.clone()] {
                let Some(v) = mesh.vertices.get(i as usize) else { continue };
                if marks.contains_key(&(i as usize)) {
                    continue;
                }
                if draw.state.ground && on_road && v.wet > 0.0 && v.wet < 1.0 && near(v.position) {
                    marks.insert(i as usize, 1.0);
                }
            }
        }
        marks
    });
    for (mesh, marks) in meshes.iter_mut().zip(marks) {
        for (i, wet) in marks {
            mesh.vertices[i].wet = mesh.vertices[i].wet.max(wet);
        }
    }
}

/// How far above the collision surface, metres, a ground triangle's centre may lie and still be the ground itself
/// (not a wall, a roof or a bridge deck over it).
const GROUND_REACH: f32 = 0.6;

/// Marks the vertices of the off-road ground of `meshes` ([`Vertex::edge`] [`GROUND_MARK`]): the ground draws' triangles
/// (`ground`, [`ground_triangles`]) lying on a collision surface that is neither the road's (taking the film) nor snow, or
/// on none and not the road's texture by the road (a converted stage keeps its collision to a corridor about the road, and
/// Gunma's large terrain triangles have their middle past it), and whose vertices [`mark_roads`] left unmarked. Run after
/// it (the grass field, `Enhance::grass`).
pub(crate) fn mark_ground(meshes: &mut [Mesh], ground: &[GroundTriangle]) {
    let mut marked = Vec::new();
    for &GroundTriangle { m, t, y, hit, road, .. } in ground {
        let Some(hit) = hit else {
            if !road {
                marked.extend(t.map(|i| (m, i)));
            }
            continue;
        };
        let surface = hit.surface as usize;
        let snow = SNOW.get(surface).copied().unwrap_or(false);
        let road = (road && FILM.get(surface).copied().unwrap_or(0.0) > 0.0) || snow;
        if !road && y - hit.z < GROUND_REACH {
            marked.extend(t.map(|i| (m, i)));
        }
    }
    for (m, i) in marked {
        let v = &mut meshes[m].vertices[i];
        if v.wet == 0.0 {
            v.edge = GROUND_MARK;
        }
    }
}

/// Whether the stage is a snow stage ([`SNOW_STAGE`]), by the collision surfaces under its ground triangles (`ground`,
/// [`ground_triangles`]).
pub(crate) fn snow_ground(ground: &[GroundTriangle]) -> bool {
    snow_stage(ground.iter().filter_map(|t| t.hit.as_ref()).map(|hit| hit.surface as usize))
}

/// [`snow_ground`] by the ground triangles' `surfaces`.
fn snow_stage(surfaces: impl Iterator<Item = usize>) -> bool {
    let (snow, all) = surfaces.fold((0, 0), |(snow, all), surface| {
        (snow + usize::from(SNOW.get(surface).copied().unwrap_or(false)), all + 1)
    });
    snow * SNOW_STAGE > all
}

/// The sum of a cell's road positions and their count.
type Cells = HashMap<(i32, i32), ([f32; 3], u32)>;

/// Sums of the road's positions and their counts per cell, at each of [`CELLS`]' scales.
pub(crate) struct Heights {
    cells: [Cells; 2],
}

impl Heights {
    /// The ground vertices of `meshes` (with `vertices` in place of each mesh's own, by index).
    pub(crate) fn of<'a>(meshes: impl Iterator<Item = (&'a Mesh, &'a [Vertex])>) -> Heights {
        let mut heights = Heights { cells: [HashMap::new(), HashMap::new()] };
        for (mesh, vertices) in meshes {
            for i in ground_vertices(mesh) {
                heights.add(vertices[i].position);
            }
        }
        heights
    }

    fn add(&mut self, p: [f32; 3]) {
        for (scale, &(size, _)) in self.cells.iter_mut().zip(&CELLS) {
            let cell = scale.entry(cell_of(p, size)).or_insert(([0.0; 3], 0));
            cell.0 = [cell.0[0] + p[0], cell.0[1] + p[1], cell.0[2] + p[2]];
            cell.1 += 1;
        }
    }

    /// How low a point at `p` with normal `n` lies: 0 level with or above the ground about it, 1 [`DEEP`] or more
    /// below it.
    pub(crate) fn lowness(&self, p: [f32; 3], n: [f32; 3]) -> f32 {
        if n[1] < 0.3 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() {
            return 0.0;
        }
        let slope = [-n[0] / n[1], -n[2] / n[1]];
        let mut low = 0.0;
        for (scale, &(size, share)) in self.cells.iter().zip(&CELLS) {
            let (x, z) = cell_of(p, size);
            let (mut sum, mut count) = ([0.0; 3], 0);
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if let Some(&(s, n)) = scale.get(&(x + dx, z + dz)) {
                        sum = [sum[0] + s[0], sum[1] + s[1], sum[2] + s[2]];
                        count += n;
                    }
                }
            }
            if count > 0 {
                let mean = sum.map(|c| c / count as f32);
                let plane = p[1] + slope[0] * (mean[0] - p[0]) + slope[1] * (mean[2] - p[2]);
                low += share * ((mean[1] - plane) / DEEP).clamp(0.0, 1.0);
            }
        }
        low
    }
}

fn cell_of(p: [f32; 3], size: f32) -> (i32, i32) {
    ((p[0] / size).floor() as i32, (p[2] / size).floor() as i32)
}

/// The indices of `mesh`'s road vertices (with repeats): the ground's marked by [`mark_roads`].
fn ground_vertices(mesh: &Mesh) -> impl Iterator<Item = usize> + '_ {
    mesh.draws
        .iter()
        .filter(|draw| ground(mesh, draw))
        .flat_map(|draw| mesh.indices[draw.indices.clone()].iter().map(|&i| i as usize))
        .filter(|&i| mesh.vertices.get(i).is_some_and(|v| v.wet > 0.0))
}

/// `vertices` (of `mesh`, with normals) with each ground vertex's normal lengthened by its lowness.
pub(crate) fn with_lowness(mut vertices: Vec<Vertex>, mesh: &Mesh, heights: &Heights) -> Vec<Vertex> {
    let mut done = vec![false; vertices.len()];
    for i in ground_vertices(mesh) {
        if std::mem::replace(&mut done[i], true) {
            continue;
        }
        let v = &mut vertices[i];
        let scale = 1.0 + heights.lowness(v.position, v.normal);
        v.normal = v.normal.map(|c| c * scale);
    }
    vertices
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heights(f: impl Fn(f32, f32) -> f32) -> Heights {
        let mut heights = Heights { cells: [HashMap::new(), HashMap::new()] };
        for x in -40..=40 {
            for z in -40..=40 {
                let (x, z) = (x as f32 * 0.5, z as f32 * 0.5);
                heights.add([x, f(x, z), z]);
            }
        }
        heights
    }

    #[test]
    fn snow_is_its_own_ground_apart_from_the_film() {
        assert!(["SnowOnGravel_Deep", "SnowOnIce_Shallow", "Snowwall_Bottom"].iter().all(|n| snow_by_name(n)));
        assert!(!["Gravel_Fine_Deep_Dry", "Tarmac_Fine_Clean_Wet", "Grass_Soft_Dry"].iter().any(|n| snow_by_name(n)));
        assert!(SNOW.iter().any(|&snow| snow));
        assert!(SNOW.iter().zip(FILM.iter()).all(|(&snow, &film)| !(snow && film > 0.0)));
    }

    #[test]
    fn a_snow_stage_is_one_with_over_a_twentieth_of_its_ground_on_snow() {
        let snow = SNOW.iter().position(|&snow| snow).unwrap();
        let bare = SNOW.iter().position(|&snow| !snow).unwrap();
        let ground = |snowy: usize| (0..100).map(move |i| if i < snowy { snow } else { bare });
        assert!(snow_stage(ground(100)));
        assert!(snow_stage(ground(6)));
        assert!(!snow_stage(ground(5)));
        assert!(!snow_stage(ground(0)));
        assert!(!snow_stage(std::iter::empty()));
    }

    #[test]
    fn the_grade_and_the_loose_layer_s_depth_by_name() {
        assert_eq!(grain_by_name("Gravel_Coarse_Shallow_Dry"), [1.0, 0.0]);
        assert_eq!(grain_by_name("Gravel_Medium_Deep_Damp"), [0.8, 1.0]);
        assert_eq!(grain_by_name("BR2_Gravel_Coarse_Deeper_Dry"), [1.0, 1.0]);
        assert_eq!(grain_by_name("Tarmac_Coarse_Sprinkled_Dry"), [1.0, 0.0]);
        assert_eq!(grain_by_name("Dirt_Hard_Dry"), [0.3, 0.0]);
    }

    /// A ground mesh of one quad, x and z from `low` to `high` at height `y`, showing `textures` (the second blending in
    /// by the vertex alpha `weight`).
    fn quad(low: [f32; 2], high: [f32; 2], y: f32, textures: [Option<u32>; 2], weight: u8) -> Mesh {
        let corner = |x: f32, z: f32| Vertex {
            position: [x, y, z],
            color: [255, 255, 255, weight],
            ..bytemuck::Zeroable::zeroed()
        };
        let state = crate::stage::DrawState {
            textures: textures.map(|t| t.map(|index| TextureRef { set: crate::stage::TextureSet::Stage, index })),
            address: [crate::stage::Address::Wrap; 2],
            second_texture: textures[1].is_some(),
            alpha_ref: None,
            mip_bias: false,
            ground: true,
            grass: None,
            cull_back: false,
            blend: false,
            depth_test: true,
            depth_write: true,
            shade: None,
            specular: None,
            surface: None,
        };
        Mesh {
            layer: Layer::Solid,
            bounds: None,
            cell: None,
            vertices: vec![
                corner(low[0], low[1]),
                corner(high[0], low[1]),
                corner(high[0], high[1]),
                corner(low[0], high[1]),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            draws: vec![Draw { indices: 0..6, state, lod: crate::stage::Lod::Always }],
            sun_cascades: true,
        }
    }

    #[test]
    fn the_road_is_what_the_driveline_runs_over() {
        // A road (0) on a field (1) a little below it, a stray patch (2) under one of the driveline's 201 points, a
        // blended road whose second texture (4) shows over its first (3), and a verge (5) the driveline runs past all
        // along and onto at three points.
        let meshes = [
            quad([-3.0, 0.0], [3.0, 100.0], 0.0, [Some(0), None], 255),
            quad([-50.0, -10.0], [50.0, 210.0], -0.5, [Some(1), None], 255),
            quad([-1.0, 49.9], [1.0, 50.1], 0.1, [Some(2), None], 255),
            quad([-3.0, 100.0], [3.0, 200.0], 0.0, [Some(3), Some(4)], 200),
            quad([3.0, 0.0], [6.0, 200.0], -0.1, [Some(5), None], 255),
        ];
        let x = |i: usize| if (70..73).contains(&i) { 4.5 } else { 0.0 };
        let driveline: Vec<Vec3> = (0..=200).map(|i| Vec3::new(x(i), 0.3, i as f32)).collect();
        let roads = roads(&meshes, &driveline);
        let indices: std::collections::BTreeSet<u32> = roads.textures.iter().map(|t| t.index).collect();
        assert_eq!(indices, [0, 4].into());
        // By the driveline: across, along and up.
        let line = Line::new(&roads.driveline);
        assert!(line.beside(Vec3::new(9.0, -1.0, 50.0)));
        assert!(!line.beside(Vec3::new(11.0, 0.0, 50.0)));
        assert!(!line.beside(Vec3::new(3.0, 3.0, 50.0)));
        assert!(!line.beside(Vec3::new(0.0, 0.0, 220.0)));
    }

    #[test]
    fn a_slope_is_not_low_and_a_hollow_is() {
        let slope = heights(|x, _| 0.3 * x);
        assert!(slope.lowness([0.25, 0.075, 0.25], [-0.3, 1.0, 0.0]) < 0.01);
        let hollow = heights(|x, z| 0.02 * (x * x + z * z));
        assert!(hollow.lowness([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]) > 0.5);
        let ridge = heights(|x, _| -0.05 * x * x);
        assert_eq!(ridge.lowness([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]), 0.0);
    }
}
