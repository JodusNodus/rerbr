//! Stands: the woods' colour and species come in masses, not tree by tree. A deterministic field over the ground (jittered
//! Voronoi cells of [`CELL`] m, domain-warped, a share of them merged into [`BIG_CELL`] m masses) gives every point a
//! stand with a mix (the manifest's `"stand"` tag), a leaf-state weighting and a larch roll. Only which entry a tree takes
//! follows the field; positions are the placements'.

use crate::trees::{Kind, Source, TreePlacement};
use crate::treeset::hash;

/// Cell of a stand's seed (metres): stands come out 30-80 m across.
const CELL: f64 = 55.;
/// Cell of the masses a share of stands join (metres).
const BIG_CELL: f64 = 130.;
/// Share of stands that take their mass's mix.
const JOIN: u64 = 45;
/// How far the warp bends the cell edges (metres).
const WARP: f64 = 14.;
/// Share (of 100) of trees that follow their stand; the rest take their own mix and state, the small variation inside.
pub const FOLLOW: u64 = 85;

/// A stand's colour mix, the manifest's `"stand"` values: (tag, weight, leaf-state weights full/half/bare). Together the
/// mixes give the survey's shares of the November broadleaves: about 48 % full, 10 % half, 42 % bare.
pub const MIXES: [(&str, u64, [u64; 3]); 5] = [
    ("yellow", 46, [6, 1, 3]),
    ("rust", 6, [4, 1, 5]),
    ("brown", 6, [4, 1, 5]),
    ("green", 26, [6, 1, 3]),
    ("bare", 16, [0, 1, 9]),
];

/// What the field says at a point.
#[derive(Clone, Copy)]
pub struct Stand {
    pub mix: usize,
    /// The stand's larch roll in 0..1: its conifers are larch where the roll is under twice the manifest's `larch_share`.
    pub larch_roll: f64,
    /// A stable id of the stand (its seed cell).
    pub id: u64,
}

/// Share (of 100) of the woods' rust and brown stands that turn yellow or green: the video's woods hold almost no rust.
const WOODS_REMAP: u64 = 60;

/// The stand at `(e, n)`; in the woods (`wood`) most rust and brown stands turn yellow or green (open fields keep them).
pub fn at(e: f64, n: f64, wood: bool) -> Stand {
    // A smooth bend of the point keeps the cell edges from being straight Voronoi lines.
    let (we, wn) = (noise(e, n, 41., 1), noise(e, n, 41., 2));
    let (e, n) = (e + WARP * (we - 0.5) * 2., n + WARP * (wn - 0.5) * 2.);
    let small = seed(e, n, CELL, 0);
    let big = seed(e, n, BIG_CELL, 7);
    let from = if (small >> 12) % 100 < JOIN { big } else { small };
    let total: u64 = MIXES.iter().map(|m| m.1).sum();
    let mut pick = (from >> 20) % total;
    let mut mix = 0;
    for (i, m) in MIXES.iter().enumerate() {
        if pick < m.1 {
            mix = i;
            break;
        }
        pick -= m.1;
    }
    if wood && matches!(MIXES[mix].0, "rust" | "brown") && (from >> 28) % 100 < WOODS_REMAP {
        mix = MIXES.iter().position(|m| m.0 == if (from >> 36) & 1 == 0 { "yellow" } else { "green" }).unwrap_or(mix);
    }
    Stand { mix, larch_roll: ((from >> 40) & 0xFFFF) as f64 / 65_536., id: small }
}

/// The nearest jittered seed of the grid of `cell` m (3 x 3 neighbours), its hash salted by `salt`.
fn seed(e: f64, n: f64, cell: f64, salt: u64) -> u64 {
    let (ci, cj) = ((e / cell).floor() as i64, (n / cell).floor() as i64);
    let mut best = (f64::MAX, 0u64);
    for i in ci - 1..=ci + 1 {
        for j in cj - 1..=cj + 1 {
            let h = hash(i as f64 * 7.31 + salt as f64, j as f64 * 3.17 - salt as f64);
            let (je, jn) = ((h & 0xFFFF) as f64 / 65_536., ((h >> 16) & 0xFFFF) as f64 / 65_536.);
            let (se, sn) = ((i as f64 + 0.15 + 0.7 * je) * cell, (j as f64 + 0.15 + 0.7 * jn) * cell);
            let d = (se - e).powi(2) + (sn - n).powi(2);
            if d < best.0 {
                best = (d, h);
            }
        }
    }
    best.1
}

/// Smooth value noise in 0..1 on a grid of `cell` m.
fn noise(e: f64, n: f64, cell: f64, salt: u64) -> f64 {
    let (x, y) = (e / cell, n / cell);
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let s = |t: f64| t * t * (3. - 2. * t);
    let v = |di: f64, dj: f64| {
        (hash((i + di) * 5.13 + salt as f64 * 91., (j + dj) * 2.71) >> 11) as f64 / (1u64 << 53) as f64
    };
    let top = v(0., 0.) + (v(1., 0.) - v(0., 0.)) * s(fx);
    let bottom = v(0., 1.) + (v(1., 1.) - v(0., 1.)) * s(fx);
    top + (bottom - top) * s(fy)
}

/// Furthest a scattered shrub stands from the paved edge (m): beyond it no camera sees the lower trunks.
const SCATTER_REACH: f64 = 45.;
/// Nearest a scattered shrub stands to the paved edge (m).
const SCATTER_CLEAR: f64 = 3.5;
/// Steepest ground (degrees) a scattered shrub stands on.
const SCATTER_SLOPE: f64 = 30.;

/// The yellow and green stands' mid layer, drawn only: young trees and shrubs of 2-8 m a few metres from the canopy trees
/// of the stand, enough to hide most lower trunks from about 20 m. `clear` is the distance from the paved edge. Stands
/// take the `yst` shrub entries; positions come from the trees' own, so the same input gives the same shrubs.
pub fn understorey(
    trees: &[TreePlacement],
    clear: &dyn Fn(f64, f64) -> f64,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
) -> Vec<TreePlacement> {
    let mut out = Vec::new();
    for t in trees.iter().filter(|t| t.kind != Kind::Shrub && t.height >= 7.) {
        let stand = at(t.e, t.n, true);
        let density = match MIXES[stand.mix].0 {
            "yellow" => 1.8,
            "green" => 1.3,
            _ => continue,
        };
        let d = clear(t.e, t.n);
        if !(0. ..=SCATTER_REACH).contains(&d) {
            continue;
        }
        let h = hash(t.e + 0.11, t.n - 0.07);
        let count = (density + ((h >> 8) & 0xFFFF) as f64 / 65_536.).floor() as u32;
        for k in 0..count {
            let g = hash(t.e + 1.3 * f64::from(k + 1), t.n + 0.9 * f64::from(k));
            let unit = |shift: u32| ((g >> shift) & 0xFFFF) as f64 / 65_536.;
            let (angle, r) = (unit(0) * std::f64::consts::TAU, 1.5 + 3. * unit(16));
            let (e, n) = (t.e + r * angle.cos(), t.n + r * angle.sin());
            if clear(e, n) < SCATTER_CLEAR {
                continue;
            }
            let (Some(z), Some(zx), Some(zn)) = (ground(e, n), ground(e + 1., n), ground(e, n + 1.)) else { continue };
            if ((zx - z).hypot(zn - z)).atan().to_degrees() > SCATTER_SLOPE {
                continue;
            }
            let height = 2. + 6. * unit(32).powf(1.6);
            out.push(TreePlacement {
                e,
                n,
                ground_z: z,
                height,
                crown_radius: (0.4 * height).clamp(1., 2.4),
                kind: Kind::Shrub,
                fill: true,
                cover: Default::default(),
                source: Source::Scatter,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stand_is_a_patch_not_a_tree() {
        // Along a line, the mix changes rarely: runs are tens of metres, and every mix turns up.
        let mixes: Vec<usize> = (0..4000).map(|i| at(1000. + f64::from(i) * 1.5, 5000., false).mix).collect();
        let changes = mixes.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes < 4000 / 12, "{changes} changes in 6 km");
        for k in 0..MIXES.len() {
            assert!(mixes.contains(&k), "no stand of mix {k}");
        }
    }

    #[test]
    fn the_field_is_fixed_by_the_position() {
        let a = at(123.4, 567.8, false);
        let b = at(123.4, 567.8, false);
        assert_eq!((a.mix, a.id), (b.mix, b.id));
        assert!((0. ..1.).contains(&a.larch_roll));
    }
}
