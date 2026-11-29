//! A leaf-off crown's twig haze (tree-set half-leafed and bare entries, near and reduced meshes): thinning the leaf cards
//! leaves a crown of scattered leaves with nothing to hang on. Fine dark twigs are grown from the source's own branches to
//! the crown's leaf cards (the dropped ones too, so the haze fills the silhouette the leaves had), forking at the tips,
//! where the leaves that stayed hang.

use crate::treeset::{hash, leafy};
use rbr_btb_writer::trees::ModelPart;

type V3 = [f32; 3];

/// Side (texels) of the twig part's flat texture: no bark atlas is this small, so the part is told apart (it is no trunk).
pub const TILE: u32 = 4;

/// Twig polylines at a `twigs` of 1: half end at a kept leaf card, half at a dropped one.
const POLYLINES: f32 = 150.;
/// Width (m) of a twig's base and its fork's base; the tips taper to half.
const TWIG_WIDTH: f32 = 0.05;
const FORK_WIDTH: f32 = 0.03;
/// Fork length against the polyline's, with its limits (m).
const FORK_SHARE: f32 = 0.3;
const FORK_LENGTH: (f32, f32) = (0.25, 0.9);
/// Bark colour of the twigs when the model has none, and its darkening against the bark's mean.
const BARK: [u8; 3] = [70, 58, 46];
const DARKEN: f32 = 0.85;
/// A leaf card closer than this (m) to the bark needs no twig.
const MIN_REACH: f32 = 0.12;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn unit(a: V3) -> V3 {
    let l = len(a).max(1e-6);
    a.map(|v| v / l)
}

/// A foliage part: cut-out (some texels clear) and mostly leaf. A scan's twig cards (opaque, with a cut-out) stay bark.
fn is_foliage(part: &ModelPart) -> bool {
    let texels = part.texture.2.chunks_exact(4);
    let opaque = texels.clone().filter(|t| t[3] != 0).count();
    let leaves = texels.clone().filter(|t| t[3] != 0 && leafy(t)).count();
    texels.clone().any(|t| t[3] == 0) && leaves * 2 > opaque
}

fn centroids(part: &ModelPart) -> impl Iterator<Item = V3> + '_ {
    part.indices.chunks_exact(3).map(|t| {
        let at = |i: u16| part.positions[usize::from(i)];
        let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
        [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.)
    })
}

/// `parts` (a model's, before the leaves were thinned; `kept`: the same after) with a twig part appended: `twigs` scales the
/// count, `thick` the widths (a reduced model's twigs read from further). `width` and `height` are the tree's metres.
pub fn add(parts: &mut Vec<ModelPart>, full: &[ModelPart], width: f64, height: f64, twigs: f32, thick: f32, salt: f64) {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in full.iter().flat_map(|p| p.positions.iter()) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if full.is_empty() || lo[0] > hi[0] {
        return;
    }
    // The metres of a source unit, as the near model's scale.
    let across = (hi[0] - lo[0]).max(hi[2] - lo[2]).max(1e-6);
    let scale = [width as f32 / across, height as f32 / (hi[1] - lo[1]).max(1e-6), width as f32 / across];
    let metres = |p: V3| [p[0] * scale[0], p[1] * scale[1], p[2] * scale[2]];
    let (bark, leaves): (Vec<&ModelPart>, Vec<&ModelPart>) = full.iter().partition(|p| !is_foliage(p));
    let bark_points: Vec<V3> = bark.iter().flat_map(|p| p.positions.iter().map(|&q| metres(q))).collect();
    let all: Vec<V3> = leaves.iter().flat_map(|p| centroids(p)).map(metres).collect();
    let kept: Vec<V3> = parts.iter().filter(|p| is_foliage(p)).flat_map(|p| centroids(p)).map(metres).collect();
    if bark_points.is_empty() || all.is_empty() {
        return;
    }
    // The twigs' colour: the bark's mean, darker.
    let (mut sum, mut n) = ([0f32; 3], 0f32);
    for t in bark.iter().flat_map(|p| p.texture.2.chunks_exact(4)).filter(|t| t[3] != 0) {
        (0..3).for_each(|k| sum[k] += f32::from(t[k]));
        n += 1.;
    }
    let mut colour = if n > 0. { [0, 1, 2].map(|k| (sum[k] / n * DARKEN) as u8) } else { BARK };
    // Not a leaf to the grade ([`crate::treeset`]'s leafy): red above green.
    colour[1] = colour[1].min(colour[0].saturating_sub(2));
    let mut part = ModelPart {
        texture: (TILE, TILE, [colour[0], colour[1], colour[2], 255].repeat((TILE * TILE) as usize)),
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
    };
    // The trunk's axis through the crown's lowest card.
    let axis = {
        let low = all.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let n = bark_points.len() as f32;
        let c = bark_points.iter().fold([0f32; 2], |c, p| [c[0] + p[0] / n, c[1] + p[2] / n]);
        [c[0], low, c[1]]
    };
    let rnd = |a: f64, b: f64| ((hash(a + salt, b) >> 24) & 0xFFFF) as f32 / 65_536.;
    let count = (POLYLINES * twigs).round() as usize;
    let mut ribbon = |a: V3, b: V3, w: f32| {
        // Two crossed ribbons along a to b, tapering to half, double-sided: the renderer culls no faces.
        let d = unit(sub(b, a));
        let side = if d[1].abs() > 0.95 { [1., 0., 0.] } else { [0., 1., 0.] };
        let n1 = unit(cross(d, side));
        let n2 = unit(cross(d, n1));
        for n in [n1, n2] {
            let base = part.positions.len() as u16;
            for (p, half) in [(a, w / 2.), (b, w / 4.)] {
                for s in [-1., 1.] {
                    let q = [0, 1, 2].map(|k| p[k] + s * half * n[k]);
                    part.positions.push([q[0] / scale[0], q[1] / scale[1], q[2] / scale[2]]);
                    part.normals.push([0., 1., 0.]);
                    part.uvs.push([0.5, 0.5]);
                }
            }
            part.indices.extend([0, 1, 2, 2, 1, 3].map(|i| base + i));
        }
    };
    for i in 0..count {
        let pool = if i % 2 == 0 && !kept.is_empty() { &kept } else { &all };
        let h = hash(i as f64 + salt, 0.5);
        let end = pool[(h >> 16) as usize % pool.len()];
        // The limb's foot: the bark nearest the point half way from the card to the trunk's axis, so a twig is a branch
        // through the crown, not a stub from the nearest shard.
        let towards = [(end[0] + axis[0]) / 2., (end[1] + axis[1]) / 2., (end[2] + axis[2]) / 2.];
        let start = *bark_points
            .iter()
            .min_by(|a, b| len(sub(**a, towards)).total_cmp(&len(sub(**b, towards))))
            .unwrap_or(&end);
        let reach = len(sub(end, start));
        if reach < MIN_REACH {
            continue;
        }
        let jitter = |k: f64| {
            let r = |s: f64| (rnd(i as f64 + k, s) - 0.5) * 0.22 * reach;
            [r(1.), r(2.) * 0.6, r(3.)]
        };
        let way = |t: f32, k: f64| {
            let j = jitter(k);
            [0, 1, 2].map(|c| start[c] + (end[c] - start[c]) * t + j[c])
        };
        let (mid, near) = (way(0.5, 0.1), way(0.8, 0.7));
        ribbon(start, mid, TWIG_WIDTH * thick);
        ribbon(mid, near, TWIG_WIDTH * thick * 0.75);
        ribbon(near, end, TWIG_WIDTH * thick * 0.55);
        let fork = (reach * FORK_SHARE).clamp(FORK_LENGTH.0, FORK_LENGTH.1);
        for (f, from) in [(0., end), (1., end), (2., mid)] {
            let dir = unit([rnd(i as f64, f + 3.) - 0.5, rnd(i as f64, f + 4.) * 0.5 - 0.1, rnd(i as f64, f + 5.) - 0.5]);
            ribbon(from, [0, 1, 2].map(|k| from[k] + dir[k] * fork), FORK_WIDTH * thick);
        }
    }
    if !part.indices.is_empty() {
        parts.push(part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads the local tree cache"]
    fn probe() {
        let dir = std::path::Path::new(&std::env::var("HOME").unwrap()).join("rerbr-tracks/spa-chevron/cache/trees");
        let name = &std::env::var("PROBE").unwrap();
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let n = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        let stamp = String::from_utf8_lossy(&bytes[4..4 + n]).to_string();
        let full = crate::treemodel::from_bytes(&stamp, &bytes).unwrap();
        let mut parts = full.clone();
        for p in &full {
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for v in &p.positions {
                for k in 0..3 {
                    lo[k] = lo[k].min(v[k]);
                    hi[k] = hi[k].max(v[k]);
                }
            }
            let (mut leaf, mut opaque) = (0, 0);
            for t in p.texture.2.chunks_exact(4).filter(|t| t[3] != 0) {
                opaque += 1;
                leaf += usize::from(t[1] >= t[0] || (t[0].max(t[1]).max(t[2]) - t[0].min(t[1]).min(t[2])) as f32 > 0.4 * f32::from(t[0].max(t[1]).max(t[2])));
            }
            eprintln!("part {}x{} tris {} leafshare {:.2} {lo:?} {hi:?}", p.texture.0, p.texture.1, p.indices.len() / 3, leaf as f32 / opaque.max(1) as f32);
        }
        add(&mut parts, &full, 5.82, 12.6, 1., 1., 7.);
        let p = parts.last().unwrap();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in &p.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        eprintln!("twigs {} tris {lo:?} {hi:?}", p.indices.len() / 3);
    }
}
