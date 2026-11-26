//! A light near model for a tree whose source mesh is millions of triangles, in the writer's [`ModelPart`]s: the solid
//! parts (trunk, branches) merged and thinned by vertex clustering into one flat-coloured part, the cut-out foliage
//! (twigs, leaves) replaced by [`FOLIAGE_CLUSTERS`] pairs of crossed quads, each textured with the foliage of its voxel
//! rendered from outside ([`rbr_btb_writer::trees::render`]) into one atlas.
use rbr_btb_writer::textures::Image;
use rbr_btb_writer::trees::{render, ModelPart, Sampler, SourcePart};
use std::collections::{HashMap, HashSet};

/// Voxels of foliage that get a pair of crossed quads (4 triangles) each.
pub const FOLIAGE_CLUSTERS: usize = 600;
/// Triangles the merged solid parts are thinned to, at most.
pub const TRUNK_TRIANGLES: usize = 1800;
/// The trunk's flat colour as a fraction of the bark textures' mean.
const TRUNK_SHADE: f64 = 0.7;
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

/// The near model of `parts` (the unit mesh of a tree `width` by `height` metres): the thinned solids, then the foliage.
pub fn reduce(parts: &[SourcePart], width: f64, height: f64) -> Vec<ModelPart> {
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
    if let Some(p) = trunk(parts, &solid, scale) {
        out.push(p);
    }
    if let Some(p) = foliage_quads(parts, &samplers, &foliage, scale) {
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

/// The foliage parts in voxels: the smallest cell that leaves no more than [`FOLIAGE_CLUSTERS`] of them.
fn voxels(parts: &[SourcePart], foliage: &[usize], scale: V3) -> (Vec<Cluster>, f32) {
    let centres: Vec<(V3, usize, usize)> = foliage
        .iter()
        .flat_map(|&pi| parts[pi].indices.chunks_exact(3).enumerate().map(move |(t, tri)| (pi, t * 3, tri)))
        .map(|(pi, first, tri)| (centroid(&parts[pi], tri, scale), pi, first))
        .collect();
    let count = |cell: f32| centres.iter().map(|(c, ..)| cell_of(*c, cell)).collect::<HashSet<_>>().len();
    let (mut lo, mut hi) = (0.01f32, 40.);
    for _ in 0..16 {
        let mid = (lo * hi).sqrt();
        if count(mid) > FOLIAGE_CLUSTERS {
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

fn foliage_quads(parts: &[SourcePart], samplers: &[Sampler], foliage: &[usize], scale: V3) -> Option<ModelPart> {
    if foliage.is_empty() {
        return None;
    }
    let (clusters, cell) = voxels(parts, foliage, scale);
    let rows = (clusters.len() as u32).div_ceil(COLUMNS).next_power_of_two();
    let (width, height) = (COLUMNS * TILE, rows * TILE);
    let mut atlas = vec![0u8; (width * height * 4) as usize];
    let (mut positions, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    let half = cell * 0.5 * REACH;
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
        let tile = view(cluster, dir, half, parts, samplers, scale);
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
