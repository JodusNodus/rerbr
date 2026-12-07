//! A light near model for a tree whose source mesh is millions of triangles, in the writer's [`ModelPart`]s: the solid
//! parts (trunk, branches) merged and thinned by vertex clustering into one flat-coloured part, the cut-out foliage
//! (twigs, leaves) replaced by [`FOLIAGE_CLUSTERS`] pairs of crossed quads, each textured with the foliage of its voxel
//! rendered from outside ([`rbr_btb_writer::trees::render`]) into one atlas.
//!
//! The detailed method ([`Method::DETAILED`], behind `--near-detail`) keeps the source's shape and bark: the solids are
//! thinned per part and keep their textures in one bark atlas instead of one flat colour, and the foliage is more,
//! larger quads with an inner shade like the cards' ([`crate::crown::shade`]).
//!
//! The mesh method ([`Method::MESH`], behind `--near-mesh`) keeps the source's own geometry: the solids decimated
//! per part with their bark textures, and the foliage decimated by dropping leaf cards, keeping their alpha-cut
//! textures and orientation, instead of voxel quads.
use rbr_btb_writer::trees::{render, Lod, ModelPart, Prototype, Sampler, SourcePart};
use rbr_image::Image;
use std::collections::{HashMap, HashSet};

/// How a near model is built: the classic flat-colour trunk and sparse quads, the detailed bark-textured one, or the
/// mesh one that keeps the source's own geometry.
#[derive(Clone, Copy)]
pub struct Method {
    /// Voxels of foliage that get a pair of crossed quads (4 triangles) each.
    pub clusters: usize,
    /// Triangles the merged solid parts are thinned to, at most.
    pub trunk_triangles: usize,
    /// A foliage quad's half-size as a multiple of its voxel, so twigs cut by a voxel's face are mostly drawn.
    pub reach: f32,
    /// The solids keep their bark textures (one atlas) instead of one flat colour.
    pub bark: bool,
    /// The foliage tiles' inner shade (0 none): darker where the tile is dense, the tile's mean kept.
    pub shade: f32,
    /// Keep the source's foliage geometry (decimated to [`MESH_FOLIAGE`] triangles) instead of voxel quads.
    pub mesh: bool,
    /// A reduced copy of the mesh method's model ([`Method::REDUCED`]): this share of the triangles the mesh method keeps,
    /// the foliage quads that stay grown to cover the ones dropped. 0 is the full model.
    pub share: f32,
    /// The mesh method's foliage budget (triangles) and whether its kept quads grow to cover the dropped ones.
    pub foliage: usize,
    pub grow: bool,
}

impl Method {
    /// The flat-colour trunk and sparse quads: the default, byte-identical without `--near-detail`.
    pub const CLASSIC: Self = Self {
        clusters: FOLIAGE_CLUSTERS,
        trunk_triangles: TRUNK_TRIANGLES,
        reach: REACH,
        bark: false,
        shade: 0.,
        mesh: false,
        share: 0.,
        foliage: MESH_FOLIAGE,
        grow: false,
    };
    /// Bark texture and denser overlapping quads with an inner shade.
    pub const DETAILED: Self = Self {
        clusters: DETAIL_CLUSTERS,
        trunk_triangles: DETAIL_TRUNK,
        reach: DETAIL_REACH,
        bark: true,
        shade: 0.35,
        mesh: false,
        share: 0.,
        foliage: MESH_FOLIAGE,
        grow: false,
    };
    /// The source's own geometry: decimated solids with bark, decimated leaf cards with their cut-outs.
    pub const MESH: Self = Self {
        clusters: 0,
        trunk_triangles: MESH_TRUNK,
        reach: 1.,
        bark: true,
        shade: 0.,
        mesh: true,
        share: 0.,
        foliage: MESH_FOLIAGE,
        grow: false,
    };
    /// The mesh model at [`REDUCED_SHARE`] of its triangles, for the middle distance (100-300 m).
    pub const REDUCED: Self =
        Self { share: REDUCED_SHARE, grow: true, trunk_triangles: REDUCED_TRUNK_OF, ..Self::MESH };
    /// A shrub, fern or bramble near the road (`--near-mesh`): the source plant's own geometry, light.
    pub const SHRUB: Self = Self { trunk_triangles: SHRUB_TRUNK, foliage: SHRUB_FOLIAGE, grow: true, ..Self::MESH };
}

/// A shrub's mesh: at most this many triangles of stems and of foliage (about 300-1500 a plant).
pub const SHRUB_TRUNK: usize = 400;
pub const SHRUB_FOLIAGE: usize = 1200;
/// The reduced mesh keeps this share of the full mesh's triangles, per part kind (trunk, foliage): at 0.12 of 15 k and
/// 30 k a scan kept 2.7 k (17.8 k with its twig haze), at 0.10 about 1.6 k, the same at 60-120 m (task 8, Theux 2.6-3.2).
pub const REDUCED_SHARE: f32 = 0.1;
/// The reduced trunk's share is of at most this many triangles (the full trunk's [`MESH_TRUNK`] bole and boughs are lost
/// at 100 m: 600 triangles read the same there).
const REDUCED_TRUNK_OF: usize = 6000;
/// The most a kept foliage quad grows (about its centre) to cover the dropped ones.
const REDUCED_GROWTH: f32 = 2.2;

/// Voxels of foliage that get a pair of crossed quads (4 triangles) each.
pub const FOLIAGE_CLUSTERS: usize = 600;
/// Triangles the merged solid parts are thinned to, at most.
pub const TRUNK_TRIANGLES: usize = 1800;
/// The trunk's flat colour as a fraction of the bark textures' mean.
const TRUNK_SHADE: f64 = 0.7;
/// The detailed method's foliage voxels ([`Method::DETAILED`]).
pub const DETAIL_CLUSTERS: usize = 900;
/// The detailed method's solid triangles, at most: bark and twigs keep their shape, not one lump.
pub const DETAIL_TRUNK: usize = 3000;
/// The detailed method's quads overlap, so crowns read solid where the card's are dense.
/// (Each quad pictures a wider window than its footprint: every point of the crown is covered by several quads.)
pub const DETAIL_REACH: f32 = 2.0;
/// The mesh method's budgets: decimated solids with bark, decimated leaf cards with cut-outs (low-poly showcase models keep
/// all of their geometry, scans thin to this). The trunk's clustering twists slender boles into blades below 15 k (task 8,
/// Theux s 2800 birch at 6 k).
pub const MESH_TRUNK: usize = 15000;
/// Leaf cards kept: 15 k reads as 30 k did at 10 m (task 8, Theux s 2650 and Chevron s 12500); 8 k thinned the crowns, and
/// 5 k grown to cover read as big flakes.
pub const MESH_FOLIAGE: usize = 15000;
/// Side of a cluster's tile in the atlas, texels, and the border of it that is only filler against mip bleed.
const TILE: u32 = 32;
const BORDER: u32 = 2;
/// Tiles are rendered this many times as large across and averaged down.
const SUPERSAMPLE: u32 = 2;
/// Atlas width in tiles.
const COLUMNS: u32 = 32;
/// A cluster's quad as a multiple of its voxel, so twigs cut by a voxel's face are mostly drawn.
const REACH: f32 = 1.3;
/// Triangles of a rendered cluster's chunk (three vertices each, 16-bit indices).
const CHUNK: usize = 20_000;

type V3 = [f32; 3];

/// Triangles of `parts` after [`reduce`]: the part meshes' own sizes.
pub fn triangles(parts: &[ModelPart]) -> usize {
    parts.iter().map(|p| p.indices.len() / 3).sum()
}

/// The near model of `parts` (the unit mesh of a tree `width` by `height` metres) by the classic method: the thinned
/// solids, then the foliage.
pub fn reduce(parts: &[SourcePart], width: f64, height: f64) -> Vec<ModelPart> {
    reduce_with(parts, width, height, Method::CLASSIC)
}

/// The near model by `method` ([`Method::DETAILED`] behind `--near-detail`).
pub fn reduce_with(parts: &[SourcePart], width: f64, height: f64, method: Method) -> Vec<ModelPart> {
    let samplers: Vec<Sampler> = parts.iter().map(Sampler::new).collect();
    let points = || parts.iter().flat_map(|p| p.positions.iter());
    let (mut x, mut z, mut y) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
    for p in points() {
        (x, y, z) =
            ([x[0].min(p[0]), x[1].max(p[0])], [y[0].min(p[1]), y[1].max(p[1])], [z[0].min(p[2]), z[1].max(p[2])]);
    }
    let across = (x[1] - x[0]).max(z[1] - z[0]).max(1e-6);
    let scale = [width as f32 / across, height as f32 / (y[1] - y[0]).max(1e-6), width as f32 / across];
    let solid: Vec<usize> = (0..parts.len()).filter(|&i| !samplers[i].cut_out()).collect();
    let foliage: Vec<usize> = (0..parts.len()).filter(|&i| samplers[i].cut_out()).collect();
    let mut out = Vec::new();
    if method.bark {
        let budget = if method.share > 0. {
            let all: usize = solid.iter().map(|&i| parts[i].indices.len() / 3).sum();
            (all.min(method.trunk_triangles) as f32 * method.share) as usize
        } else {
            method.trunk_triangles
        };
        if let Some(p) = trunk_textured(parts, &solid, scale, budget, method.share > 0.) {
            out.push(p);
        }
    } else if let Some(p) = trunk(parts, &solid, scale) {
        out.push(p);
    }
    if method.mesh {
        let foliage_budget = if method.share > 0. {
            let all: usize = foliage.iter().map(|&i| parts[i].indices.len() / 3).sum();
            (all.min(method.foliage) as f32 * method.share) as usize
        } else {
            method.foliage
        };
        if let Some(p) = mesh_foliage(parts, &foliage, foliage_budget, method.grow) {
            out.push(p);
        }
    } else if let Some(p) = foliage_quads(parts, &samplers, &foliage, scale, method) {
        out.push(p);
    }
    out
}

fn metres(p: V3, scale: V3) -> V3 {
    [p[0] * scale[0], p[1] * scale[1], p[2] * scale[2]]
}

fn centroid(part: &SourcePart, tri: &[u16], scale: V3) -> V3 {
    let mut c = [0.; 3];
    for &i in tri {
        let m = metres(part.positions[i as usize], scale);
        (0..3).for_each(|k| c[k] += m[k] / 3.);
    }
    c
}

fn cell_of(p: V3, cell: f32) -> [i32; 3] {
    p.map(|v| (v / cell).floor() as i32)
}

/// The solid parts as one mesh of about `TRUNK_TRIANGLES`: vertices of one cell of a grid merged, the triangles that
/// collapse dropped, in the mean colour of the parts' textures.
fn trunk(parts: &[SourcePart], solid: &[usize], scale: V3) -> Option<ModelPart> {
    if solid.is_empty() {
        return None;
    }
    let cluster = |cell: f32| {
        let mut ids = HashMap::<[i32; 3], u32>::new();
        let mut sums: Vec<(V3, V3, u32)> = Vec::new();
        let mut seen = HashSet::<[u32; 3]>::new();
        let mut tris = Vec::new();
        for &pi in solid {
            let part = &parts[pi];
            let id: Vec<u32> = part
                .positions
                .iter()
                .zip(&part.normals)
                .map(|(p, n)| {
                    let m = metres(*p, scale);
                    let id = *ids.entry(cell_of(m, cell)).or_insert_with(|| {
                        sums.push(([0.; 3], [0.; 3], 0));
                        (sums.len() - 1) as u32
                    });
                    let s = &mut sums[id as usize];
                    (0..3).for_each(|k| {
                        s.0[k] += m[k];
                        s.1[k] += n[k];
                    });
                    s.2 += 1;
                    id
                })
                .collect();
            for t in part.indices.chunks_exact(3) {
                let tri = [id[t[0] as usize], id[t[1] as usize], id[t[2] as usize]];
                if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
                    continue;
                }
                let mut key = tri;
                key.sort_unstable();
                if seen.insert(key) {
                    tris.push(tri);
                }
            }
        }
        (sums, tris)
    };
    // The smallest cell that leaves no more than the target (the count falls as the cell grows).
    let (mut lo, mut hi) = (0.005f32, 8.);
    for _ in 0..14 {
        let mid = (lo * hi).sqrt();
        if cluster(mid).1.len() > TRUNK_TRIANGLES {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (sums, tris) = cluster(hi);
    let mut used = HashMap::<u32, u16>::new();
    let (mut positions, mut normals, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for tri in tris {
        for id in tri {
            let n = *used.entry(id).or_insert_with(|| {
                let (p, n, count) = sums[id as usize];
                let c = count as f32;
                let len = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
                positions.push([p[0] / c / scale[0], p[1] / c / scale[1], p[2] / c / scale[2]]);
                normals.push(n.map(|v| v / len));
                (positions.len() - 1) as u16
            });
            indices.push(n);
        }
    }
    // Colour: the textures' mean, by triangles.
    let (mut sum, mut weight) = ([0f64; 3], 0f64);
    for &pi in solid {
        let (_, _, texels) = &parts[pi].albedo.clone().unwrap_or((1, 1, vec![90, 70, 50, 255]));
        let n = (texels.len() / 4).max(1) as f64;
        let w = (parts[pi].indices.len() / 3) as f64;
        for k in 0..3 {
            sum[k] += w * texels.chunks_exact(4).map(|t| f64::from(t[k])).sum::<f64>() / n;
        }
        weight += w;
    }
    // Darker than the textures' mean: the cards' trunks carry the bark's relief and the crown's shade.
    let colour = sum.map(|s| (s / weight.max(1.) * TRUNK_SHADE) as u8);
    Some(ModelPart {
        texture: (2, 2, [colour[0], colour[1], colour[2], 255].repeat(4)),
        uvs: vec![[0.5, 0.5]; positions.len()],
        positions,
        normals,
        indices,
    })
}

/// Side of one bark tile in the detailed trunk's atlas (texels): each solid part's texture downscaled into one.
const BARK_TILE: u32 = 256;
/// Tiles across one atlas row.
const BARK_COLUMNS: u32 = 4;
/// The fewest triangles one solid part keeps in the detailed trunk: bark and twigs both keep their shape.
const PART_FLOOR: usize = 64;

/// The solid parts as one mesh of about `budget` triangles with the source's shape and bark: each part thinned by
/// vertex clustering on its own (the budget shared by triangle count, so twigs do not coarsen the trunk), its texture
/// downscaled into one atlas tile whose UVs the merged vertices take. Twigs stay twigs instead of joining one flat lump.
fn trunk_textured(parts: &[SourcePart], solid: &[usize], scale: V3, budget: usize, reduced: bool) -> Option<ModelPart> {
    if solid.is_empty() {
        return None;
    }
    let total: usize = solid.iter().map(|&pi| parts[pi].indices.len() / 3).sum();
    // One part's share of the budget, clustered on its own: positions and normals averaged, the merged vertex taking
    // the first source vertex's UV (averaged UVs smear across a wrap, bark is noise so the slide does not read).
    let cluster_part = |pi: usize, share: usize| {
        let cluster = |cell: f32| {
            let mut ids = HashMap::<[i32; 3], u32>::new();
            let mut sums: Vec<(V3, V3, [f32; 2], u32)> = Vec::new();
            let mut seen = HashSet::<[u32; 3]>::new();
            let mut tris = Vec::new();
            let id: Vec<u32> = parts[pi]
                .positions
                .iter()
                .zip(&parts[pi].normals)
                .zip(&parts[pi].uvs)
                .map(|((p, n), uv)| {
                    let m = metres(*p, scale);
                    let id = *ids.entry(cell_of(m, cell)).or_insert_with(|| {
                        sums.push(([0.; 3], [0.; 3], *uv, 0));
                        (sums.len() - 1) as u32
                    });
                    let s = &mut sums[id as usize];
                    (0..3).for_each(|k| {
                        s.0[k] += m[k];
                        s.1[k] += n[k];
                    });
                    s.3 += 1;
                    id
                })
                .collect();
            for t in parts[pi].indices.chunks_exact(3) {
                let tri = [id[t[0] as usize], id[t[1] as usize], id[t[2] as usize]];
                if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
                    continue;
                }
                let mut key = tri;
                key.sort_unstable();
                if seen.insert(key) {
                    tris.push(tri);
                }
            }
            (sums, tris)
        };
        let (mut lo, mut hi) = (0.005f32, 8.);
        for _ in 0..14 {
            let mid = (lo * hi).sqrt();
            if cluster(mid).1.len() > share {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        cluster(hi)
    };
    // One part's tile, so UVs remap into it below.
    let (atlas, tiles) = bark_atlas(parts, solid);
    let cols = (tiles.len() as u32).clamp(1, BARK_COLUMNS);
    let rows = (tiles.len() as u32).div_ceil(cols).max(1);
    let (mut positions, mut normals, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (n, &pi) in solid.iter().enumerate() {
        let mut share = (budget * (parts[pi].indices.len() / 3) / total.max(1)).max(PART_FLOOR).min(budget);
        if reduced {
            // A reduced trunk keeps the budget's share, not the floor of every twig part.
            share = (budget * (parts[pi].indices.len() / 3) / total.max(1)).max(8);
        }
        let (sums, tris) = cluster_part(pi, share);
        let (col, row) = tiles[n];
        let mut used = HashMap::<u32, u16>::new();
        for tri in tris {
            for id in tri {
                let v = *used.entry(id).or_insert_with(|| {
                    let (p, n, uv, count) = sums[id as usize];
                    let c = count as f32;
                    let len = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
                    positions.push([p[0] / c / scale[0], p[1] / c / scale[1], p[2] / c / scale[2]]);
                    normals.push(n.map(|v| v / len));
                    uvs.push([(col as f32 + uv[0]) / cols as f32, (row as f32 + uv[1]) / rows as f32]);
                    (positions.len() - 1) as u16
                });
                indices.push(v);
            }
        }
    }
    if indices.is_empty() {
        return None;
    }
    Some(ModelPart { texture: (atlas.0, atlas.1, atlas.2), positions, normals, uvs, indices })
}

/// One bark tile's origin, in tiles.
type Tile = (u32, u32);

/// A part's albedo with its cut-out map's alpha where the albedo has none (Poly Haven and `species-trees.py` ship the
/// leaves' alpha apart, the colour map a JPEG): without it the mesh foliage drew its cards as opaque squares.
fn with_cut(part: &SourcePart) -> Image {
    let (w, h, mut texels) = part.albedo.clone().unwrap_or((1, 1, vec![90, 70, 50, 255]));
    if let Some((cw, ch, cut)) = part.cut.as_ref().filter(|_| texels.chunks_exact(4).all(|t| t[3] == 255)) {
        let (w, h, cw, ch) = (w as usize, h as usize, *cw as usize, *ch as usize);
        for (at, t) in texels.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((at % w) * cw / w, (at / w) * ch / h);
            t[3] = cut[(y * cw + x) * 4 + 3];
        }
    }
    (w, h, texels)
}

/// The `solid` parts' albedos downscaled into tiles of one atlas, in `solid`'s order: every part keeps its bark.
/// Returns the atlas and one tile origin per part.
fn bark_atlas(parts: &[SourcePart], solid: &[usize]) -> ((u32, u32, Vec<u8>), Vec<Tile>) {
    let cols = (solid.len() as u32).clamp(1, BARK_COLUMNS);
    let rows = (solid.len() as u32).div_ceil(cols).max(1);
    let (w, h) = (cols * BARK_TILE, rows * BARK_TILE);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mut tiles = Vec::new();
    for (n, &pi) in solid.iter().enumerate() {
        let (tw, th, texels) = &with_cut(&parts[pi]);
        let (tw, th) = (*tw as usize, *th as usize);
        let (col, row) = (n as u32 % cols, n as u32 / cols);
        tiles.push((col, row));
        // Box downscale (or nearest up where the texture is smaller than the tile).
        for y in 0..BARK_TILE as usize {
            for x in 0..BARK_TILE as usize {
                let xa = x * tw / BARK_TILE as usize;
                let ya = y * th / BARK_TILE as usize;
                let (x1, y1) =
                    (((x + 1) * tw / BARK_TILE as usize).max(xa + 1), ((y + 1) * th / BARK_TILE as usize).max(ya + 1));
                let (mut sum, mut count) = ([0u32; 4], 0u32);
                for yy in ya..y1.min(th) {
                    for xx in xa..x1.min(tw) {
                        let t = &texels[(yy * tw + xx) * 4..][..4];
                        (0..4).for_each(|k| sum[k] += u32::from(t[k]));
                        count += 1;
                    }
                }
                let at = (((row * BARK_TILE) as usize + y) * w as usize + (col * BARK_TILE) as usize + x) * 4;
                (0..4).for_each(|k| rgba[at + k] = (sum[k] / count.max(1)) as u8);
            }
        }
    }
    ((w, h, rgba), tiles)
}

/// The foliage parts as their own geometry, decimated to about `budget` triangles by dropping leaf cards: each
/// part keeps a hash share of its quads (two triangles kept or dropped together, so cards stay whole), with the part's
/// texture downscaled into one atlas tile whose UVs the kept vertices take. Orientation, alpha cut-outs and normals are
/// the source's own, so the crown reads as 3D from the moving camera instead of flat voxel pictures.
fn mesh_foliage(parts: &[SourcePart], foliage: &[usize], budget: usize, grow: bool) -> Option<ModelPart> {
    if foliage.is_empty() {
        return None;
    }
    let total: usize = foliage.iter().map(|&pi| parts[pi].indices.len() / 3).sum();
    if total == 0 {
        return None;
    }
    let (atlas, tiles) = bark_atlas(parts, foliage);
    let cols = (tiles.len() as u32).clamp(1, BARK_COLUMNS);
    let rows = (tiles.len() as u32).div_ceil(cols).max(1);
    let (mut positions, mut normals, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (n, &pi) in foliage.iter().enumerate() {
        let part = &parts[pi];
        let tris = part.indices.len() / 3;
        if tris == 0 {
            continue;
        }
        // This part's share of the budget, keeping small parts whole.
        let floor = if grow { 8 } else { 128 };
        let share =
            ((budget as u64 * tris as u64 / total.max(1) as u64) as usize).clamp(floor, budget.max(floor)).min(tris);
        let fraction = share as f64 / tris as f64;
        // A reduced model's kept quads grow to cover the dropped ones.
        let grow = if grow { (1. / fraction as f32).sqrt().min(REDUCED_GROWTH) } else { 1. };
        let (col, row) = tiles[n];
        let mut used = HashMap::<u32, u16>::new();
        // Quads (two triangles) kept or dropped together where the count allows; the last odd triangle alone.
        // Stops before 16-bit indices would overflow (disjoint quads: 2 vertices a triangle).
        let mut tri_at = 0;
        while tri_at < tris {
            if positions.len() >= 60_000 {
                break;
            }
            let take = (tris - tri_at).min(2);
            let keep = fraction >= 1.
                || (hash(((pi as u64) << 32) | (tri_at / 2) as u64) >> 16 & 0xFFFF) as f64 / 65_536. < fraction;
            if keep && grow > 1. {
                // The quad's own vertices, grown about its centre.
                let quad = &part.indices[tri_at * 3..(tri_at + take) * 3];
                let mut own = HashMap::<u16, u16>::new();
                let mut ids: Vec<u16> = quad.to_vec();
                ids.sort_unstable();
                ids.dedup();
                let mut centre = [0f32; 3];
                for &i in &ids {
                    (0..3).for_each(|k| centre[k] += part.positions[i as usize][k] / ids.len() as f32);
                }
                for &i in quad {
                    let v = *own.entry(i).or_insert_with(|| {
                        let p = part.positions[i as usize];
                        positions.push([0, 1, 2].map(|k| centre[k] + (p[k] - centre[k]) * grow));
                        normals.push(part.normals[i as usize]);
                        let uv = part.uvs[i as usize];
                        uvs.push([(col as f32 + uv[0]) / cols as f32, (row as f32 + uv[1]) / rows as f32]);
                        (positions.len() - 1) as u16
                    });
                    indices.push(v);
                }
            } else if keep {
                for t in tri_at..tri_at + take {
                    for &i in &part.indices[t * 3..t * 3 + 3] {
                        let v = *used.entry(i as u32).or_insert_with(|| {
                            positions.push(part.positions[i as usize]);
                            normals.push(part.normals[i as usize]);
                            let uv = part.uvs[i as usize];
                            uvs.push([(col as f32 + uv[0]) / cols as f32, (row as f32 + uv[1]) / rows as f32]);
                            (positions.len() - 1) as u16
                        });
                        indices.push(v);
                    }
                }
            }
            tri_at += take;
        }
    }
    if indices.is_empty() {
        return None;
    }
    Some(ModelPart { texture: (atlas.0, atlas.1, atlas.2), positions, normals, uvs, indices })
}

/// One cluster: its mean position, its triangles' source triangles and their centre.
struct Cluster {
    centre: V3,
    /// `(part, first index)` of each triangle.
    tris: Vec<(usize, usize)>,
}

/// A splitmix64 step, for an angle where the cluster sits on the axis.
fn hash(n: u64) -> u64 {
    let mut z = n.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The foliage parts in voxels: the smallest cell that leaves no more than `method`'s clusters of them.
fn voxels(parts: &[SourcePart], foliage: &[usize], scale: V3, method: Method) -> (Vec<Cluster>, f32) {
    let centres: Vec<(V3, usize, usize)> = foliage
        .iter()
        .flat_map(|&pi| parts[pi].indices.chunks_exact(3).enumerate().map(move |(t, tri)| (pi, t * 3, tri)))
        .map(|(pi, first, tri)| (centroid(&parts[pi], tri, scale), pi, first))
        .collect();
    let count = |cell: f32| centres.iter().map(|(c, ..)| cell_of(*c, cell)).collect::<HashSet<_>>().len();
    let (mut lo, mut hi) = (0.01f32, 40.);
    for _ in 0..16 {
        let mid = (lo * hi).sqrt();
        if count(mid) > method.clusters {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let mut cells = HashMap::<[i32; 3], (V3, Vec<(usize, usize)>)>::new();
    for (c, pi, first) in &centres {
        let e = cells.entry(cell_of(*c, hi)).or_default();
        (0..3).for_each(|k| e.0[k] += c[k]);
        e.1.push((*pi, *first));
    }
    let mut clusters: Vec<_> = cells
        .into_iter()
        .map(|(cell, (sum, tris))| (cell, Cluster { centre: sum.map(|v| v / tris.len() as f32), tris }))
        .collect();
    clusters.sort_by_key(|(cell, _)| *cell);
    (clusters.into_iter().map(|(_, c)| c).collect(), hi)
}

/// The cluster's foliage seen from `dir` (a unit `x, z` pointing out) in a `size` square window `half` metres to a side,
/// averaged down from [`SUPERSAMPLE`]: texels RGBA, coverage as alpha, empty texels the mean colour.
fn view(
    cluster: &Cluster,
    dir: [f32; 2],
    half: f32,
    parts: &[SourcePart],
    samplers: &[Sampler],
    scale: V3,
) -> Vec<[u8; 4]> {
    let lateral = [dir[1], -dir[0]];
    let window = half * TILE as f32 / (TILE - 2 * BORDER) as f32;
    let mut by_part = HashMap::<usize, Vec<usize>>::new();
    for &(pi, first) in &cluster.tris {
        by_part.entry(pi).or_default().push(first);
    }
    let mut pieces: Vec<(SourcePart, usize)> = Vec::new();
    for (&pi, firsts) in &by_part {
        for chunk in firsts.chunks(CHUNK) {
            let src = &parts[pi];
            let mut piece = SourcePart {
                positions: Vec::new(),
                normals: Vec::new(),
                uvs: Vec::new(),
                indices: Vec::new(),
                albedo: None,
                cut: None,
            };
            for &first in chunk {
                for &i in &src.indices[first..first + 3] {
                    let m = metres(src.positions[i as usize], scale);
                    let d = [m[0] - cluster.centre[0], m[1] - cluster.centre[1], m[2] - cluster.centre[2]];
                    piece.indices.push(piece.positions.len() as u16);
                    piece.positions.push([d[0] * lateral[0] + d[2] * lateral[1], d[1], d[0] * dir[0] + d[2] * dir[1]]);
                    piece.normals.push([0., 1., 0.]);
                    piece.uvs.push(src.uvs[i as usize]);
                }
            }
            pieces.push((piece, pi));
        }
    }
    let drawn: Vec<_> = pieces.iter().map(|(p, pi)| (p, &samplers[*pi])).collect();
    let size = TILE * SUPERSAMPLE;
    let big = render(&drawn, 0., (window, -window, window), 1., size);
    let mut tile = vec![[0u8; 4]; (TILE * TILE) as usize];
    let (mut sum, mut covered) = ([0u32; 3], 0u32);
    for y in 0..TILE {
        for x in 0..TILE {
            let (mut rgb, mut n) = ([0u32; 3], 0u32);
            for (dy, dx) in (0..SUPERSAMPLE).flat_map(|dy| (0..SUPERSAMPLE).map(move |dx| (dy, dx))) {
                let t = big[((y * SUPERSAMPLE + dy) * size + x * SUPERSAMPLE + dx) as usize];
                if t[3] != 0 {
                    n += 1;
                    (0..3).for_each(|k| rgb[k] += u32::from(t[k]));
                }
            }
            if n > 0 {
                let t = &mut tile[(y * TILE + x) as usize];
                (0..3).for_each(|k| {
                    t[k] = (rgb[k] / n) as u8;
                    sum[k] += u32::from(t[k]);
                });
                t[3] = (n * 255 / (SUPERSAMPLE * SUPERSAMPLE)) as u8;
                covered += 1;
            }
        }
    }
    let mean = sum.map(|s| (s / covered.max(1)) as u8);
    for t in tile.iter_mut().filter(|t| t[3] == 0) {
        t[..3].copy_from_slice(&mean);
    }
    tile
}

/// A foliage tile's inner shade, like the cards' ([`crate::crown::shade`]) on one tile: darker where the tile is
/// dense, the tile's mean kept, so the near foliage and the cards meet in tone. Only covered texels change.
fn shade_tile(tile: &mut [[u8; 4]], shade: f32) {
    let side = TILE as usize;
    let cover: Vec<f32> = tile.iter().map(|t| f32::from(t[3]) / 255.).collect();
    // The density about each texel: the covered share of a 7x7 box.
    let mut density = vec![0f32; side * side];
    for y in 0..side {
        for x in 0..side {
            let (mut n, mut count) = (0u32, 0u32);
            for yy in y.saturating_sub(3)..(y + 4).min(side) {
                for xx in x.saturating_sub(3)..(x + 4).min(side) {
                    count += 1;
                    n += u32::from(cover[yy * side + xx] > 0.);
                }
            }
            density[y * side + x] = n as f32 / count as f32;
        }
    }
    let gain: Vec<f32> = density.iter().map(|d| 1. - shade * d * d).collect();
    let (mut sum, mut weight) = (0f64, 0f64);
    for (g, c) in gain.iter().zip(&cover) {
        sum += f64::from(g * c);
        weight += f64::from(*c);
    }
    let norm = (weight / sum.max(1e-9)) as f32;
    for (t, g) in tile.iter_mut().zip(&gain) {
        if t[3] != 0 {
            (0..3).for_each(|k| t[k] = (f32::from(t[k]) * g * norm).round().min(255.) as u8);
        }
    }
}

fn foliage_quads(
    parts: &[SourcePart],
    samplers: &[Sampler],
    foliage: &[usize],
    scale: V3,
    method: Method,
) -> Option<ModelPart> {
    if foliage.is_empty() {
        return None;
    }
    let (clusters, cell) = voxels(parts, foliage, scale, method);
    let rows = (clusters.len() as u32).div_ceil(COLUMNS).next_power_of_two();
    let (width, height) = (COLUMNS * TILE, rows * TILE);
    let mut atlas = vec![0u8; (width * height * 4) as usize];
    let (mut positions, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    let half = cell * 0.5 * method.reach;
    for (n, cluster) in clusters.iter().enumerate() {
        let (col, row) = (n as u32 % COLUMNS, n as u32 / COLUMNS);
        let c = cluster.centre;
        let out = (c[0] * c[0] + c[2] * c[2]).sqrt();
        let dir = if out > cell * 0.25 {
            [c[0] / out, c[2] / out]
        } else {
            let a = (hash(n as u64) & 0xFFFF) as f32 / 65_536. * std::f32::consts::TAU;
            [a.cos(), a.sin()]
        };
        let mut tile = view(cluster, dir, half, parts, samplers, scale);
        if method.shade > 0. {
            shade_tile(&mut tile, method.shade);
        }
        for y in 0..TILE {
            let at = (((row * TILE + y) * width + col * TILE) * 4) as usize;
            for (x, t) in tile[(y * TILE) as usize..((y + 1) * TILE) as usize].iter().enumerate() {
                atlas[at + x * 4..at + x * 4 + 4].copy_from_slice(t);
            }
        }
        let (u0, u1) = ((col * TILE + BORDER) as f32 / width as f32, ((col + 1) * TILE - BORDER) as f32 / width as f32);
        let (v0, v1) =
            ((row * TILE + BORDER) as f32 / height as f32, ((row + 1) * TILE - BORDER) as f32 / height as f32);
        // Two quads facing out and across, the same picture on both. Seen from outside the right is `lateral`.
        for facing in [dir, [-dir[1], dir[0]]] {
            let right = [facing[1], -facing[0]];
            let corner = |side: f32, up: f32| {
                [
                    (c[0] + side * half * right[0]) / scale[0],
                    (c[1] + up * half) / scale[1],
                    (c[2] + side * half * right[1]) / scale[2],
                ]
            };
            let first = positions.len() as u16;
            positions.extend([corner(-1., -1.), corner(1., -1.), corner(1., 1.), corner(-1., 1.)]);
            uvs.extend([[u0, v1], [u1, v1], [u1, v0], [u0, v0]]);
            indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
        }
    }
    let normals = vec![[0., 1., 0.]; positions.len()];
    Some(ModelPart { texture: (width, height, atlas) as Image, positions, normals, uvs, indices })
}

/// `parts` as bytes for the cache, under `stamp`.
pub fn to_bytes(stamp: &str, parts: &[ModelPart]) -> Vec<u8> {
    fn floats(out: &mut Vec<u8>, v: impl Iterator<Item = f32>) {
        let v: Vec<f32> = v.collect();
        out.extend((v.len() as u32).to_le_bytes());
        v.iter().for_each(|f| out.extend(f.to_le_bytes()));
    }
    let mut out = Vec::new();
    out.extend((stamp.len() as u32).to_le_bytes());
    out.extend(stamp.as_bytes());
    out.extend((parts.len() as u32).to_le_bytes());
    for p in parts {
        out.extend(p.texture.0.to_le_bytes());
        out.extend(p.texture.1.to_le_bytes());
        out.extend((p.texture.2.len() as u32).to_le_bytes());
        out.extend(&p.texture.2);
        floats(&mut out, p.positions.iter().flatten().copied());
        floats(&mut out, p.normals.iter().flatten().copied());
        floats(&mut out, p.uvs.iter().flatten().copied());
        out.extend((p.indices.len() as u32).to_le_bytes());
        p.indices.iter().for_each(|i| out.extend(i.to_le_bytes()));
    }
    out
}

/// The parts [`to_bytes`] wrote under `stamp`; `None` for another stamp or a damaged file.
pub fn from_bytes(stamp: &str, bytes: &[u8]) -> Option<Vec<ModelPart>> {
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            let (head, tail) = self.0.split_at_checked(n)?;
            self.0 = tail;
            Some(head)
        }
        fn u32(&mut self) -> Option<u32> {
            Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
        }
        fn floats(&mut self) -> Option<Vec<f32>> {
            let n = self.u32()? as usize;
            Some(
                self.take(n.checked_mul(4)?)?
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect(),
            )
        }
    }
    let mut r = Reader(bytes);
    let n = r.u32()? as usize;
    if r.take(n)? != stamp.as_bytes() {
        return None;
    }
    let mut parts = Vec::new();
    for _ in 0..r.u32()? {
        let (w, h, len) = (r.u32()?, r.u32()?, r.u32()? as usize);
        let rgba = r.take(len)?.to_vec();
        let positions = r.floats()?.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        let normals = r.floats()?.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        let uvs = r.floats()?.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
        let n = r.u32()? as usize;
        let indices = r.take(n.checked_mul(2)?)?.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        parts.push(ModelPart { texture: (w, h, rgba), positions, normals, uvs, indices });
    }
    Some(parts)
}

/// A prototype as bytes for the memo ([`crate::memo`]): its atlas and numbers, its parts and its reduced parts.
pub fn prototype_to_bytes(p: &Prototype) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(p.atlas.0.to_le_bytes());
    out.extend(p.atlas.1.to_le_bytes());
    out.extend((p.atlas.2.len() as u64).to_le_bytes());
    out.extend(&p.atlas.2);
    out.extend(p.radius.to_le_bytes());
    out.extend(p.low.to_le_bytes());
    out.extend(p.high.to_le_bytes());
    out.extend(p.width.to_le_bytes());
    out.extend(p.height.to_le_bytes());
    out.extend(p.span.to_le_bytes());
    out.extend((p.lod.cards as u64).to_le_bytes());
    out.extend(p.lod.mesh_range.to_le_bytes());
    for parts in [&p.parts, &p.lod.reduced] {
        let bytes = to_bytes("", parts);
        out.extend((bytes.len() as u64).to_le_bytes());
        out.extend(bytes);
    }
    out
}

/// The prototype [`prototype_to_bytes`] wrote; `None` for a damaged file.
pub fn prototype_from_bytes(bytes: &[u8]) -> Option<Prototype> {
    let mut at = 0usize;
    let mut take = |n: usize| -> Option<&[u8]> {
        let part = bytes.get(at..at.checked_add(n)?)?;
        at += n;
        Some(part)
    };
    let u32_ = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
    let u64_ = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap());
    let f32_ = |b: &[u8]| f32::from_le_bytes(b.try_into().unwrap());
    let f64_ = |b: &[u8]| f64::from_le_bytes(b.try_into().unwrap());
    let (w, h) = (u32_(take(4)?), u32_(take(4)?));
    let len = u64_(take(8)?) as usize;
    let rgba = take(len)?.to_vec();
    let (radius, low, high) = (f32_(take(4)?), f32_(take(4)?), f32_(take(4)?));
    let (width, height, span) = (f64_(take(8)?), f64_(take(8)?), f64_(take(8)?));
    let (cards, mesh_range) = (u64_(take(8)?) as usize, f64_(take(8)?));
    let mut groups = Vec::new();
    for _ in 0..2 {
        let n = u64_(take(8)?) as usize;
        groups.push(from_bytes("", take(n)?)?);
    }
    let reduced = groups.pop()?;
    let parts = groups.pop()?;
    Some(Prototype {
        atlas: (w, h, rgba),
        radius,
        low,
        high,
        width,
        height,
        span,
        parts,
        lod: Lod { cards, reduced, mesh_range },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disc of `n` small quads of a cut-out texture, and a solid pole.
    fn tree() -> Vec<SourcePart> {
        let (mut positions, mut indices) = (Vec::new(), Vec::new());
        for i in 0..400u16 {
            let a = f32::from(i) * 0.7;
            let (x, y) = (a.cos() * (0.2 + f32::from(i % 7) * 0.1), 0.3 + f32::from(i % 40) / 60.);
            let z = a.sin() * (0.2 + f32::from(i % 5) * 0.1);
            let first = positions.len() as u16;
            positions.extend([[x, y, z], [x + 0.05, y, z], [x + 0.05, y + 0.05, z], [x, y + 0.05, z]]);
            indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
        }
        let n = positions.len();
        let leaves = SourcePart {
            positions,
            normals: vec![[0., 0., 1.]; n],
            uvs: vec![[0.25, 0.5]; n],
            indices,
            albedo: Some((1, 1, vec![30, 120, 30, 255])),
            cut: Some((2, 1, vec![255, 255, 255, 255, 255, 255, 255, 0])),
        };
        let pole = SourcePart {
            positions: vec![[0., 0., 0.], [0.05, 0., 0.], [0.05, 0.5, 0.], [0., 0.5, 0.]],
            normals: vec![[0., 0., 1.]; 4],
            uvs: vec![[0.; 2]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            albedo: Some((1, 1, vec![100, 60, 20, 255])),
            cut: None,
        };
        vec![leaves, pole]
    }

    #[test]
    fn a_prototype_reads_back_from_its_bytes_exactly() {
        let parts = reduce(&tree(), 2., 10.);
        let p = Prototype {
            atlas: (2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]),
            radius: 0.5,
            low: -0.25,
            high: 1.75,
            width: 3.5,
            height: 9.25,
            span: 4.,
            parts: parts.clone(),
            lod: Lod { cards: 3, reduced: parts[..1].to_vec(), mesh_range: 12.5 },
        };
        let back = prototype_from_bytes(&prototype_to_bytes(&p)).unwrap();
        assert_eq!(format!("{p:?}"), format!("{back:?}"));
        assert!(prototype_from_bytes(&prototype_to_bytes(&p)[..40]).is_none());
    }

    #[test]
    fn a_tree_is_a_flat_trunk_and_foliage_quads_with_a_picture_each() {
        let parts = reduce(&tree(), 2., 10.);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].texture.2[..3], [70, 42, 14]);
        // The foliage: crossed quads, never more than the clusters, every index in range, a lit tile somewhere.
        let f = &parts[1];
        assert!(f.indices.len() / 12 <= FOLIAGE_CLUSTERS && f.indices.len() >= 12);
        assert!(f.indices.iter().all(|&i| (i as usize) < f.positions.len()));
        assert!(f.texture.2.chunks_exact(4).any(|t| t[3] > 200 && t[1] > t[0]));
    }

    #[test]
    fn the_detailed_tree_keeps_bark_and_denser_shaded_quads() {
        let parts = reduce_with(&tree(), 2., 10., Method::DETAILED);
        assert_eq!(parts.len(), 2);
        // The trunk is a bark atlas, not a flat colour: the pole's orange bark, with UVs into it.
        let t = &parts[0];
        assert!(t.texture.0 >= 256 && t.texture.1 >= 256, "{:?}", (t.texture.0, t.texture.1));
        assert!(t.texture.2.chunks_exact(4).any(|t| t[0] > 90 && t[0] > t[2] && t[3] == 255));
        assert!(t.uvs.iter().any(|uv| uv[0] != 0.5 || uv[1] != 0.5));
        assert!(t.indices.len() / 3 <= DETAIL_TRUNK);
        // The foliage: more quads than the classic count allows, all in range.
        let f = &parts[1];
        assert!(f.indices.len() / 12 <= DETAIL_CLUSTERS);
        assert!(f.indices.iter().all(|&i| (i as usize) < f.positions.len()));
        assert!(f.texture.2.chunks_exact(4).any(|t| t[3] > 200 && t[1] > t[0]));
    }

    #[test]
    fn the_mesh_tree_keeps_its_own_trunk_and_leaf_cards() {
        let parts = reduce_with(&tree(), 2., 10., Method::MESH);
        assert_eq!(parts.len(), 2);
        // The trunk is a bark atlas within budget, the pole's orange bark.
        let t = &parts[0];
        assert!(t.indices.len() / 3 <= MESH_TRUNK);
        assert!(t.texture.2.chunks_exact(4).any(|t| t[0] > 90 && t[3] == 255));
        // The foliage is the source's quads, decimated, not voxel pictures: the same quad corners.
        let f = &parts[1];
        assert!(f.indices.len() / 3 <= MESH_FOLIAGE);
        assert!(f.indices.iter().all(|&i| (i as usize) < f.positions.len()));
        let src = &tree()[0];
        assert!(f.positions.iter().all(|p| src.positions.contains(p)));
        assert!(f.texture.2.chunks_exact(4).any(|t| t[3] == 255));
    }

    #[test]
    fn the_reduced_mesh_keeps_a_share_of_the_triangles_and_grows_the_quads_it_keeps() {
        let (full, reduced) =
            (reduce_with(&tree(), 2., 10., Method::MESH), reduce_with(&tree(), 2., 10., Method::REDUCED));
        assert_eq!(reduced.len(), full.len());
        let (all, kept) = (triangles(&full), triangles(&reduced));
        assert!(kept > 0 && (kept as f32) < 0.3 * all as f32, "{kept} of {all}");
        // The foliage's quads are 0.05 across in the source; the kept ones are bigger, every index in range.
        let f = reduced.last().unwrap();
        assert!(f.indices.iter().all(|&i| (i as usize) < f.positions.len()));
        let width = f.positions[1][0] - f.positions[0][0];
        assert!(width > 0.05 * 1.5, "{width}");
    }

    #[test]
    fn a_shrub_mesh_stays_within_its_budgets_and_keeps_every_index_in_range() {
        let parts = reduce_with(&tree(), 2., 10., Method::SHRUB);
        assert_eq!(parts.len(), 2);
        assert!(triangles(&parts) <= SHRUB_TRUNK + SHRUB_FOLIAGE);
        // 800 leaf triangles fit the foliage budget: kept whole, not grown.
        let f = &parts[1];
        assert_eq!(f.indices.len() / 3, 800);
        assert!(f.indices.iter().all(|&i| (i as usize) < f.positions.len()));
        assert!((f.positions[1][0] - f.positions[0][0] - 0.05).abs() < 1e-6);
    }

    #[test]
    fn the_cache_round_trips_and_a_stamp_guards_it() {
        let parts = reduce(&tree(), 2., 10.);
        let bytes = to_bytes("a", &parts);
        let back = from_bytes("a", &bytes).unwrap();
        assert_eq!(back.len(), parts.len());
        assert_eq!(back[1].positions, parts[1].positions);
        assert_eq!(back[1].texture, parts[1].texture);
        assert!(from_bytes("b", &bytes).is_none());
        assert!(from_bytes("a", &bytes[..bytes.len() - 1]).is_none());
    }
}
