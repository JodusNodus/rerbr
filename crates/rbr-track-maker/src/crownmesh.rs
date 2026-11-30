//! Light, shade and gaps in a broadleaf's mesh crown. The near and reduced meshes lay the source's leaf cards evenly over
//! the whole crown, all with the same picture: at 20-100 m a uniform wall of leaf texture, no lit side against a dark inside,
//! no sky between clumps. Here each leaf card (a connected group of triangles) takes a tone by where it stands in the crown
//! (higher and further out: lighter; low and inside: darker; a clump noise on top), by pointing its UVs at one of
//! [`BANDS`] copies of the foliage atlas stacked one over another, each at its own gain and a hue that is warmer when lit and
//! cooler in shade. Cards in the noise's hollows are dropped (sky shows through, the outline breaks). No triangle is added.

use crate::treeset::{blob, leafy};
use rbr_btb_writer::trees::{ModelPart, Prototype};
use std::collections::HashMap;

/// Copies of the atlas, darkest first.
pub const BANDS: usize = 4;
/// The share of the leaf cards in each band, darkest first.
const SHARE: [f32; BANDS] = [0.22, 0.30, 0.28, 0.20];
/// Each band's gain on the colour before the mean is brought back to 1, and its (red, green, blue) hue.
const GAIN: [f32; BANDS] = [0.55, 0.8, 1.1, 1.5];
const HUE: [[f32; 3]; BANDS] = [[0.92, 1., 1.1], [0.97, 1., 1.04], [1.03, 1., 0.95], [1.07, 1.02, 0.84]];
/// Cards whose clump noise is under this are left out; the rim of the crown loses more ([`RIM_GAP`] at its edge).
const GAP: f32 = 0.31;
const RIM_GAP: f32 = 0.2;
/// Noise cells as shares of the crown's width: clumps, and the breaks inside them.
const CLUMP: f32 = 0.3;
const BREAK: f32 = 0.11;

/// Whether `part` is cut-out foliage (leaves with clear texels), as [`crate::treeset::thinned`] tells it from bark.
fn foliage(part: &ModelPart) -> bool {
    let texels = part.texture.2.chunks_exact(4);
    let leaves = texels.clone().filter(|t| t[3] != 0 && leafy(t)).count();
    let opaque = texels.clone().filter(|t| t[3] != 0).count();
    texels.clone().any(|t| t[3] == 0) && leaves * 2 > opaque && !part.indices.is_empty()
}

/// `p` with its mesh foliage (near and reduced) toned and gapped; `salt` picks the noise, `gaps` leaves cards out.
pub fn toned(mut p: Prototype, salt: u64, gaps: bool) -> Prototype {
    for (i, part) in p.parts.iter_mut().chain(p.lod.reduced.iter_mut()).enumerate() {
        if foliage(part) {
            tone(part, salt + i as u64, gaps);
        }
    }
    p
}

/// A group of triangles that share vertices (a leaf card).
fn groups(part: &ModelPart) -> Vec<Vec<usize>> {
    let tris = part.indices.len() / 3;
    let mut parent: Vec<usize> = (0..tris).collect();
    fn find(parent: &mut [usize], mut a: usize) -> usize {
        while parent[a] != a {
            parent[a] = parent[parent[a]];
            a = parent[a];
        }
        a
    }
    let mut owner: HashMap<u16, usize> = HashMap::new();
    for t in 0..tris {
        for &v in &part.indices[t * 3..t * 3 + 3] {
            match owner.get(&v) {
                Some(&o) => {
                    let (a, b) = (find(&mut parent, o), find(&mut parent, t));
                    parent[a] = b;
                }
                None => {
                    owner.insert(v, t);
                }
            }
        }
    }
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    for t in 0..tris {
        let r = find(&mut parent, t);
        by_root.entry(r).or_default().push(t);
    }
    let mut out: Vec<Vec<usize>> = by_root.into_values().collect();
    out.sort_by_key(|g| g[0]);
    // A group that is a whole surface and not a card (more than a few triangles) goes triangle by triangle.
    out.into_iter().flat_map(|g| if g.len() > 4 { g.into_iter().map(|t| vec![t]).collect() } else { vec![g] }).collect()
}

fn tone(part: &mut ModelPart, salt: u64, gaps: bool) {
    let cards = groups(part);
    let centre = |g: &[usize]| {
        let mut c = [0f32; 3];
        let mut n = 0.;
        for &t in g {
            for &v in &part.indices[t * 3..t * 3 + 3] {
                (0..3).for_each(|k| c[k] += part.positions[usize::from(v)][k]);
                n += 1.;
            }
        }
        c.map(|x| x / n)
    };
    let centres: Vec<[f32; 3]> = cards.iter().map(|g| centre(g)).collect();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &part.positions {
        (0..3).for_each(|k| {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        });
    }
    let width = (hi[0] - lo[0]).max(hi[2] - lo[2]).max(1e-3);
    let height = (hi[1] - lo[1]).max(1e-3);
    let mid = [(lo[0] + hi[0]) / 2., (lo[2] + hi[2]) / 2.];
    let s = salt.wrapping_mul(0x9E37_79B9) ^ 0x51;
    // Per card: its clump noise, how far out it stands (0 axis, 1 rim) and its light.
    let info: Vec<(f32, f32, f32)> = centres
        .iter()
        .map(|c| {
            let (x, z) = ((c[0] - mid[0]) / width, (c[2] - mid[1]) / width);
            let y = (c[1] - lo[1]) / height;
            let rim = ((x * x + z * z).sqrt() * 2.).min(1.);
            let big = 0.6 * blob(x * 0.8 + z * 0.6 + 5., y * height / width, CLUMP, s)
                + 0.4 * blob(z * 0.8 - x * 0.6 + 9., y * height / width + 3., CLUMP * 0.7, s + 1);
            let small = blob(x + y, z - y, BREAK, s + 2);
            let n = 0.7 * big + 0.3 * small;
            let light = 0.5 * y + 0.3 * rim + 0.7 * (n - 0.5);
            (n, rim, light)
        })
        .collect();
    let kept: Vec<bool> =
        info.iter().map(|&(n, rim, _)| !gaps || n >= GAP + RIM_GAP * ((rim - 0.6) / 0.4).clamp(0., 1.)).collect();
    // Bands by rank of the light among the cards that stay.
    let mut order: Vec<usize> = (0..cards.len()).filter(|&i| kept[i]).collect();
    order.sort_by(|&a, &b| info[a].2.total_cmp(&info[b].2));
    let mut band = vec![0usize; cards.len()];
    let total = order.len().max(1) as f32;
    for (rank, &i) in order.iter().enumerate() {
        let q = (rank as f32 + 0.5) / total;
        let mut edge = 0.;
        band[i] = (0..BANDS)
            .find(|&b| {
                edge += SHARE[b];
                q < edge
            })
            .unwrap_or(BANDS - 1);
    }
    // The gains keep the mean (over the cards) as it was.
    let mean: f32 = order.iter().map(|&i| GAIN[band[i]]).sum::<f32>() / total;
    let norm = if order.is_empty() { 1. } else { 1. / mean };
    let (w, h, rgba) = &part.texture;
    let mut stacked = Vec::with_capacity(rgba.len() * BANDS);
    for b in 0..BANDS {
        for texel in rgba.chunks_exact(4) {
            let mut t = [texel[0], texel[1], texel[2], texel[3]];
            if t[3] != 0 {
                (0..3).for_each(|k| t[k] = (f32::from(t[k]) * GAIN[b] * norm * HUE[b][k]).round().min(255.) as u8);
            }
            stacked.extend_from_slice(&t);
        }
    }
    part.texture = (*w, *h * BANDS as u32, stacked);
    // New vertices per (old vertex, band), the kept cards only.
    let mut map: HashMap<(u16, usize), u16> = HashMap::new();
    let (mut positions, mut normals, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (card, group) in cards.iter().enumerate() {
        if !kept[card] {
            continue;
        }
        for &t in group {
            for &v in &part.indices[t * 3..t * 3 + 3] {
                let new = *map.entry((v, band[card])).or_insert_with(|| {
                    let i = usize::from(v);
                    positions.push(part.positions[i]);
                    normals.push(part.normals[i]);
                    uvs.push([part.uvs[i][0], (part.uvs[i][1] + band[card] as f32) / BANDS as f32]);
                    (positions.len() - 1) as u16
                });
                indices.push(new);
            }
        }
    }
    if positions.len() > usize::from(u16::MAX) {
        return;
    }
    (part.positions, part.normals, part.uvs, part.indices) = (positions, normals, uvs, indices);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` disjoint leaf quads on a line of 3 m, with a 4 x 4 leaf texture with one clear texel.
    fn quads(n: usize) -> ModelPart {
        let (mut positions, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
        for q in 0..n {
            let (x, y, z) = ((q % 20) as f32 * 0.4, (q / 20) as f32 * 0.3, ((q * 7) % 13) as f32 * 0.3);
            let base = positions.len() as u16;
            positions.extend([[x, y, z], [x + 0.2, y, z], [x + 0.2, y + 0.2, z], [x, y + 0.2, z]]);
            uvs.extend([[0., 0.], [1., 0.], [1., 1.], [0., 1.]]);
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        let mut texture = [[60u8, 120, 30, 255]; 16];
        texture[5][3] = 0;
        ModelPart {
            texture: (4, 4, texture.concat()),
            normals: vec![[0., 1., 0.]; positions.len()],
            positions,
            uvs,
            indices,
        }
    }

    #[test]
    fn cards_take_bands_that_keep_the_mean_and_the_uvs_point_into_their_copy() {
        let mut part = quads(400);
        assert!(foliage(&part));
        tone(&mut part, 3, false);
        assert_eq!(part.texture.1, 4 * BANDS as u32);
        assert_eq!(part.indices.len(), 400 * 6);
        let mut seen = [0usize; BANDS];
        for q in 0..400 {
            let vs: Vec<f32> =
                (0..6).map(|k| part.uvs[usize::from(part.indices[q * 6 + k])][1] * BANDS as f32).collect();
            let low = vs.iter().cloned().fold(f32::MAX, f32::min);
            let b = low.floor() as usize;
            // all the corners of the quad are in one band's copy
            assert!(vs.iter().all(|&v| v >= b as f32 - 1e-4 && v <= b as f32 + 1. + 1e-4), "{vs:?}");
            seen[b] += 1;
        }
        assert!(seen.iter().all(|&n| n > 400 / 10), "{seen:?}");
        // the mean gain over the cards is 1: the texels of each band's copy average to the source's, weighted by cards
        let rows = part.texture.2.len() / BANDS;
        let mean: f32 =
            (0..BANDS).map(|b| f32::from(part.texture.2[b * rows + 1]) * seen[b] as f32).sum::<f32>() / 400.;
        assert!((mean - 120.).abs() < 6., "{mean}");
        // the clear texel stays clear in every copy
        assert!((0..BANDS).all(|b| part.texture.2[b * rows + 5 * 4 + 3] == 0));
    }

    #[test]
    fn hollows_drop_cards_and_the_rest_keep_their_triangles_whole() {
        let mut part = quads(400);
        tone(&mut part, 7, true);
        let kept = part.indices.len() / 6;
        assert!(kept < 400 && kept > 400 * 6 / 10, "{kept}");
        assert_eq!(part.indices.len() % 6, 0);
        assert!(part.indices.iter().all(|&i| usize::from(i) < part.positions.len()));
        assert_eq!(part.positions.len(), part.uvs.len());
    }
}
