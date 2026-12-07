//! A leaf-off crown's twig haze (tree-set half-leafed and bare entries, near and reduced meshes): thinning the leaf cards
//! leaves a crown of scattered leaves with nothing to hang on. Fine dark twigs are grown from the source's own branches to
//! the crown's leaf cards (the dropped ones too, so the haze fills the silhouette the leaves had), forking at the tips,
//! where the leaves that stayed hang.

use crate::treeset::{hash, leafy};
use rbr_btb_writer::trees::ModelPart;

type V3 = [f32; 3];

/// Side (texels) of the twig part's flat texture: no bark atlas is this small, so the part is told apart (it is no trunk).
pub const TILE: u32 = 4;

/// Branchlets at a `twigs` of 1: half end at a kept leaf card, half at a dropped one.
const POLYLINES: f32 = 110.;
/// A branchlet's length (m), width at its base (m), and ribbons; its bend up and aside (shares of its length).
const BRANCHLET: (f32, f32) = (1., 2.);
const BRANCHLET_WIDTH: f32 = 0.05;
const SEGMENTS: usize = 3;
const BEND_UP: f32 = 0.08;
const BEND_SIDE: f32 = 0.12;
/// A branchlet's foot this near (m) the bark is joined to it.
const JOIN: f32 = 1.5;
/// The short twigs forking off a branchlet: length (m) and base width (m); the tips taper to 0.3 of it.
const TWIG: (f32, f32) = (0.2, 0.5);
const TWIG_WIDTH: f32 = 0.028;
/// Tufts at a `twigs` of 1: fans of fine twigs sprung from a crown card's place, the haze that fills the dome.
const TUFTS: f32 = 300.;
/// A tuft's twigs, their length (m) and width (m).
const TUFT_TWIGS: usize = 6;
const TUFT_LEN: (f32, f32) = (0.6, 1.4);
const TUFT_WIDTH: f32 = 0.035;
/// Pieces of a near crown's tuft twig.
const NEAR_PIECES: usize = 3;
/// A near crown's share of the tufts.
const NEAR_TUFTS: f32 = 0.45;
/// Triangles of a branchlet: its join, its segments and its four forks, each a crossed ribbon.
const BRANCHLET_TRIANGLES: usize = 4 * (1 + SEGMENTS + 4);

/// A twig ribbon's normal: out along the crown's flank, and up.
const TWIG_FLANK: f32 = 0.9;
const TWIG_UP: f32 = 0.25;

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
pub(crate) fn is_foliage(part: &ModelPart) -> bool {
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
/// count, `thick` the widths (a reduced model's twigs read from further), `tone` is their final colour (not graded again: red
/// above green, so it is no leaf). `width` and `height` are the tree's metres. Past `budget` triangles the branchlets and
/// tufts are fewer and wider (by the square root of the cut), so the haze keeps about its cover with fewer twigs.
#[allow(clippy::too_many_arguments)]
pub fn add(
    parts: &mut Vec<ModelPart>,
    full: &[ModelPart],
    width: f64,
    height: f64,
    twigs: f32,
    thick: f32,
    tone: [u8; 3],
    salt: f64,
    budget: usize,
) {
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
    let mut all: Vec<V3> = leaves.iter().flat_map(|p| centroids(p)).map(metres).collect();
    // A model of bare wood only (a scan with no leaf cards) hangs its twigs on its own limbs' faces in the upper half (a trunk's foot sprouts none).
    if all.is_empty() {
        let crown = lo[1] * scale[1] + 0.5 * height as f32;
        all = bark.iter().flat_map(|p| centroids(p)).map(metres).filter(|p| p[1] >= crown).collect();
        if all.is_empty() {
            return;
        }
    }
    let kept: Vec<V3> = parts.iter().filter(|p| is_foliage(p)).flat_map(centroids).map(metres).collect();
    if bark_points.is_empty() || all.is_empty() {
        return;
    }
    let mut part = ModelPart {
        texture: (TILE, TILE, [tone[0], tone[1], tone[2], 255].repeat((TILE * TILE) as usize)),
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
    };
    // The trunk's axis: the lowest bark's mean, at the crown's lowest card.
    let axis = {
        let low = all.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let floor = bark_points.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let foot: Vec<&V3> = bark_points.iter().filter(|p| p[1] < floor + 0.25 * (low - floor).max(1.)).collect();
        let n = foot.len().max(1) as f32;
        let c = foot.iter().fold([0f32; 2], |c, p| [c[0] + p[0] / n, c[1] + p[2] / n]);
        [c[0], low, c[1]]
    };
    let rnd = |a: f64, b: f64| ((hash(a + salt, b) >> 24) & 0xFFFF) as f32 / 65_536.;
    // A near crown's tufts are fewer: dense, they ball up into a nest seen from under the crown; its branchlets carry the
    // structure. A near crown's tuft twig is a zigzag of more pieces.
    let near = thick < 1.5;
    let pieces = if near { NEAR_PIECES } else { 2 };
    let (count, tufts) = (POLYLINES * twigs, TUFTS * twigs * if near { NEAR_TUFTS } else { 1. });
    let wanted = count * BRANCHLET_TRIANGLES as f32 + tufts * (TUFT_TWIGS * pieces * 2) as f32;
    let cut = (budget as f32 / wanted.max(1.)).min(1.);
    let (count, tufts, thick) = ((count * cut).round() as usize, (tufts * cut).round() as usize, thick / cut.sqrt());
    // Outward from the axis in the plan, a unit vector.
    let outward = |p: V3| {
        let (x, z) = (p[0] - axis[0], p[2] - axis[2]);
        let l = x.hypot(z).max(1e-3);
        [x / l, z / l]
    };
    let mut ribbon = |pts: &[V3], w: f32, crossed: bool| {
        // Two crossed ribbons along the chain `pts` (a strip, two vertices a joint), tapering to half, double-sided: the
        // renderer culls no faces.
        if part.positions.len() + 8 * pts.len() > usize::from(u16::MAX) {
            return;
        }
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let d = unit(sub(b, a));
        let side = if d[1].abs() > 0.95 { [1., 0., 0.] } else { [0., 1., 0.] };
        // Lit as the crown's flank (out and a little up): a straight-up normal took the whole sky and sun, and the twigs read
        // cream up close.
        let flank = outward(a);
        let normal = [flank[0] * TWIG_FLANK, TWIG_UP, flank[1] * TWIG_FLANK];
        let n1 = unit(cross(d, side));
        let n2 = unit(cross(d, n1));
        for n in [n1, n2].into_iter().take(if crossed { 2 } else { 1 }) {
            let base = part.positions.len() as u16;
            for (j, p) in pts.iter().enumerate() {
                let half = w / 2. * (1. - 0.5 * j as f32 / (pts.len() - 1) as f32);
                for s in [-1., 1.] {
                    let q = [0, 1, 2].map(|k| p[k] + s * half * n[k]);
                    part.positions.push([q[0] / scale[0], q[1] / scale[1], q[2] / scale[2]]);
                    part.normals.push(normal);
                    part.uvs.push([0.5, 0.5]);
                }
                if j > 0 {
                    let i = base + 2 * (j as u16 - 1);
                    part.indices.extend([0, 1, 2, 2, 1, 3].map(|k| i + k));
                }
            }
        }
    };
    for i in 0..count {
        let pool = if i % 2 == 0 && !kept.is_empty() { &kept } else { &all };
        let h = hash(i as f64 + salt, 0.5);
        let tip = pool[(h >> 16) as usize % pool.len()];
        let r = |k: f64| rnd(i as f64, k);
        let out = outward(tip);
        // A branchlet 1-2 m long growing out and up to the card: its foot lies inward and below the tip.
        let reach = BRANCHLET.0 + (BRANCHLET.1 - BRANCHLET.0) * r(1.);
        let grow = unit([out[0] * 0.85, 0.35, out[1] * 0.85]);
        let foot = [0, 1, 2].map(|k| tip[k] - grow[k] * reach);
        // Joined to the bark where it is near; the crown's limbs are the model's own.
        if let Some(&bark) = bark_points.iter().min_by(|a, b| len(sub(**a, foot)).total_cmp(&len(sub(**b, foot)))) {
            if len(sub(bark, foot)) < JOIN && len(sub(bark, foot)) > 0.05 {
                ribbon(&[bark, foot], BRANCHLET_WIDTH * thick, true);
            }
        }
        // The curve foot -> tip, bent up and jittered, as SEGMENTS ribbons.
        let side = unit(cross(grow, [0., 1., 0.]));
        let at = |t: f32| {
            let bend = (std::f32::consts::PI * t).sin();
            let sway = (r(2.) - 0.5) * 2. * BEND_SIDE * reach * bend * (1. + t * (r(3.) - 0.5));
            [0, 1, 2].map(|k| {
                foot[k] + (tip[k] - foot[k]) * t + side[k] * sway + if k == 1 { BEND_UP * reach * bend } else { 0. }
            })
        };
        let mut points = vec![foot];
        let mut width = BRANCHLET_WIDTH * thick;
        for n in 1..=SEGMENTS {
            let t = n as f32 / SEGMENTS as f32;
            let p = at(t);
            // Never inward: a segment keeps the radial gain of the whole branchlet.
            let q = if outward(p)[0] * out[0] + outward(p)[1] * out[1] < 0.
                || len(sub(p, axis)) < len(sub(*points.last().unwrap(), axis)) - 0.05
            {
                let l = *points.last().unwrap();
                [l[0] + out[0] * reach / SEGMENTS as f32, l[1] + 0.05, l[2] + out[1] * reach / SEGMENTS as f32]
            } else {
                p
            };
            ribbon(&[*points.last().unwrap(), q], width, true);
            points.push(q);
            width *= 0.85;
        }
        // Short twigs fork off the last third of the branchlet and at its tip, out and up, one ribbon each.
        let forks: [(usize, f32); 4] = [(SEGMENTS - 2, -1.), (SEGMENTS - 1, 1.), (SEGMENTS, 1.), (SEGMENTS, -1.)];
        for (f, (n, turn)) in forks.into_iter().enumerate() {
            let from = points[n];
            let len_m = TWIG.0 + (TWIG.1 - TWIG.0) * r(10. + f as f64);
            let angle = turn * (0.6 + 0.5 * r(20. + f as f64));
            let dir = [0, 1, 2].map(|k| grow[k] * angle.cos() + side[k] * angle.sin() + if k == 1 { 0.25 } else { 0. });
            let dir = unit(dir);
            let end = [0, 1, 2].map(|k| from[k] + dir[k] * len_m + if k == 1 { 0.04 * len_m } else { 0. });
            ribbon(&[from, end], TWIG_WIDTH * thick * 0.8, true);
        }
    }
    // Tufts: from the places of the crown's cards (dropped ones too), twigs out in every direction, kinked once: a dome of fine
    // twigs through the crown's volume, no thick limb among them.
    for i in 0..tufts {
        let h = hash(i as f64 + salt, 7.5);
        let root = all[(h >> 16) as usize % all.len()];
        let r = |k: f64| rnd(i as f64 + 5000., k);
        let out = outward(root);
        for j in 0..TUFT_TWIGS {
            let q = |k: f64| r(k + 4. * j as f64);
            let (a, b) = (q(40.) * std::f32::consts::TAU, q(41.) * 2. - 1.);
            let flat = (1. - b * b).sqrt();
            let mut dir = unit([a.cos() * flat + out[0] * 0.5, b * 0.7 + 0.2, a.sin() * flat + out[1] * 0.5]);
            let length = TUFT_LEN.0 + (TUFT_LEN.1 - TUFT_LEN.0) * q(42.);
            // A twig is a zigzag of short pieces, each turning, not a straight spoke.
            let mut chain = vec![root];
            for k in 0..pieces {
                let step = length / pieces as f32 * if k == 0 { 1.2 } else { 1. };
                let from = chain[chain.len() - 1];
                chain.push([0, 1, 2].map(|c| from[c] + dir[c] * step));
                let turn = |n: f64| (q(43. + n + 3. * k as f64) - 0.5) * 1.1;
                dir = unit([dir[0] + turn(0.), dir[1] + 0.1 + turn(1.) * 0.5, dir[2] + turn(2.)]);
            }
            ribbon(&chain, TUFT_WIDTH * thick, false);
        }
    }
    if !part.indices.is_empty() {
        parts.push(part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(texels: [u8; 4], clear: bool, positions: Vec<V3>) -> ModelPart {
        let mut rgba = texels.repeat(4);
        if clear {
            rgba[3] = 0;
        }
        let n = positions.len();
        ModelPart {
            texture: (2, 2, rgba),
            normals: vec![[0., 1., 0.]; n],
            uvs: vec![[0.5, 0.5]; n],
            indices: (0..n as u16).collect(),
            positions,
        }
    }

    #[test]
    fn leaf_cards_grow_twigs_from_the_bark_and_a_wood_only_model_grows_them_from_its_upper_limbs() {
        let bark = part([90, 70, 50, 255], false, vec![[0., 0., 0.], [0.1, 0.5, 0.], [0., 0.5, 0.1]]);
        let leaves = part([60, 120, 30, 255], true, vec![[0.8, 1., 0.], [0.9, 1., 0.1], [0.8, 0.9, 0.1]]);
        let full = vec![bark.clone(), leaves];
        let mut parts = full.clone();
        add(&mut parts, &full, 6., 12., 1., 1., [100, 90, 78], 1., usize::MAX);
        let twigs = parts.last().unwrap();
        assert_eq!(parts.len(), 3);
        assert_eq!(twigs.texture.0, TILE);
        assert!(twigs.indices.len() > 100 && twigs.indices.iter().all(|&i| usize::from(i) < twigs.positions.len()));
        let mut bare = vec![bark.clone()];
        add(&mut bare, &[bark], 6., 12., 1., 1., [100, 90, 78], 1., usize::MAX);
        assert_eq!(bare.len(), 2);
    }

    #[test]
    fn a_haze_past_its_budget_keeps_within_it_with_fewer_wider_twigs() {
        let bark = part([90, 70, 50, 255], false, vec![[0., 0., 0.], [0.1, 0.5, 0.], [0., 0.5, 0.1]]);
        let leaves = part([60, 120, 30, 255], true, vec![[0.8, 1., 0.], [0.9, 1., 0.1], [0.8, 0.9, 0.1]]);
        let full = vec![bark, leaves];
        let haze = |budget| {
            let mut parts = full.clone();
            add(&mut parts, &full, 6., 12., 1., 1., [100, 90, 78], 1., budget);
            parts.pop().unwrap()
        };
        let (all, cut) = (haze(usize::MAX), haze(1000));
        assert!(
            all.indices.len() / 3 > 4000 && cut.indices.len() / 3 <= 1000,
            "{} {}",
            all.indices.len(),
            cut.indices.len()
        );
        // A branchlet's first ribbon is wider by the square root of the cut.
        let across = |p: &ModelPart| super::len(sub(p.positions[1], p.positions[0]));
        assert!(across(&cut) > 1.5 * across(&all), "{} {}", across(&cut), across(&all));
    }
}
