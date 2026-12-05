//! The road's wear (`surface.wear` of the road look): repaired patches with a sealed seam, trenches, cracks and
//! crazing in the wheel tracks, a crumbling edge with gravel and soil. Everything is a function of the texel, over the
//! long texture's own grid ([`SIDE`] across, [`LONG`] widths along, about 1 cm a texel), so the diffuse and the normal
//! map read the same cracks.
use crate::road::{noise, rnd, smooth, LONG, SIDE};

/// What the wear does to one texel.
#[derive(Clone, Copy, Default)]
pub struct Texel {
    /// A crack or a seam, 0..1: darkens the diffuse and cuts the normal map.
    pub groove: f32,
    /// The brightness of a repair (1: the plain road).
    pub shade: f32,
    /// How much the photo's grain is smoothed over (a fresh patch is finer than the old road).
    pub smooth: f32,
}

pub struct Wear {
    texels: Vec<Texel>,
}

/// What a stretch of road carries per repeat of the long texture. Real lanes are mostly plain, then a patched stretch,
/// now and then a trench: the variants differ in seed and in how many repairs they hold.
struct Profile {
    trenches: usize,
    squares: usize,
    utility: bool,
    cracks: usize,
    /// Long sealed cracks (3 cm wide, tens of metres) that read from the driver's seat.
    sealed: usize,
    /// Old, nearly road-toned fills (no dark new asphalt).
    faded: bool,
}

/// The number of wear variants ([`Wear::generate`] takes 0..VARIANTS).
pub const VARIANTS: usize = 6;
/// The new road's variant: no repairs, no cracks.
pub const NEW: usize = 4;
/// An unpaved lane's: loose stone, nothing of asphalt on it ([`crate::road::texture_long_pixels`] draws it apart). The
/// road look's unpaved stretches (grip gravel or dirt) take it.
pub const UNPAVED: usize = 5;

/// Shares of the road (in 1/20) that take each variant when a stretch does not name one: plain A, plain B, patched,
/// trench; the new road (no repairs, no cracks: a resurfaced main road) only where a stretch names it, the unpaved
/// lane where the stretch is one.
const SHARES: [usize; VARIANTS] = [7, 6, 4, 3, 0, 0];

/// How uneven each variant's asphalt is, a factor on the pavement's roughness (`--road-rough`): the road feels as it looks.
/// Over the terrain's own 3 m/km that is about 3.2 (worn), 3.8 (patched) and 4.9 m/km (rough) with the field at 1.
pub const UNEVEN: [f64; VARIANTS] = [1., 1.5, 2.5, 4., 0.8, 4.];

/// The variant for the stretch starting at route metre `from`: a fixed draw, so a rebuilt piece keeps its roads.
pub fn variant_at(from: f64) -> usize {
    let mut k = (rnd(90, from.round() as i64, 0) * 20.) as usize;
    SHARES
        .iter()
        .position(|n| {
            let hit = k < *n;
            k = k.saturating_sub(*n);
            hit
        })
        .unwrap_or(0)
}

fn profile(variant: usize) -> Profile {
    // The road look's conditions name these (fresh, worn, patched, rough): each has to read as itself from the driver's
    // seat. Sound asphalt with a few hairline cracks; an old road crazed and sealed along its wheel tracks; dark new
    // fills and a cut across; trenches, repairs and cracks all over.
    match variant {
        0 => Profile { trenches: 0, squares: 1, utility: false, cracks: 6, sealed: 0, faded: true },
        1 => Profile { trenches: 0, squares: 3, utility: false, cracks: 30, sealed: 5, faded: true },
        2 => Profile { trenches: 0, squares: 5, utility: true, cracks: 30, sealed: 3, faded: false },
        3 => Profile { trenches: 2, squares: 4, utility: true, cracks: 44, sealed: 5, faded: false },
        _ => Profile { trenches: 0, squares: 0, utility: false, cracks: 0, sealed: 0, faded: true },
    }
}

const LONGF: f64 = LONG as f64;

/// A repair as the Belgian road crews cut it: a rectangle or a trench strip with straight saw-cut sides, a little
/// off the road's axis, filled with newer asphalt (darker, smoother) or, on old ones, nearly the road's own tone.
struct Patch {
    u: f64,
    v: f64,
    hu: f64,
    hv: f64,
    /// The rectangle's turn off the road's axis, radians.
    angle: f64,
    /// The fill's brightness (1: the plain road).
    shade: f64,
    /// How much of the road's grain the fill loses.
    smooth: f32,
    seed: u64,
}

/// Fresh asphalt fills among the repairs, and the clear space (in road widths) a lane repair keeps from the centre line.
const FRESH_SHARE: f64 = 0.5;
const CENTRE_CLEAR: f64 = 0.05;

fn patches(variant: usize) -> Vec<Patch> {
    let mut out = Vec::new();
    let pr = profile(variant);
    let base = 1000 * variant as u64;
    // 0-2 trenches along the road, 3-7 cut squares, 8 an across-the-road utility cut.
    for i in (0..pr.trenches as i64).chain(3..3 + pr.squares as i64).chain(pr.utility.then_some(8)) {
        let r = |j| rnd(61 + base, i, j);
        let (hu, hv, angle) = match i {
            0..=2 => (0.05 + 0.025 * r(2), 0.6 + 1.1 * r(3), (r(4) - 0.5) * 0.03),
            3..=7 => (0.09 + 0.14 * r(2), 0.12 + 0.3 * r(3), (r(4) - 0.5) * 0.12),
            _ => (0.42 + 0.06 * r(2), 0.035 + 0.01 * r(3), (r(4) - 0.5) * 0.06),
        };
        let fresh = r(5) < FRESH_SHARE && !pr.faded;
        // Along-road repairs sit in one lane, off the centre line (the paint is drawn over the whole road): only the cut
        // across the road spans it.
        let lane = |r0: f64, r1: f64| {
            let side = if r1 < 0.5 { -1. } else { 1. };
            0.5 + side * (hu + CENTRE_CLEAR + r0 * (0.42 - hu - CENTRE_CLEAR).max(0.))
        };
        out.push(Patch {
            u: if i == 8 { 0.5 } else { lane(r(0), r(8)) },
            v: r(1) * LONGF,
            hu,
            hv,
            angle,
            // New asphalt is clearly darker than the road it mends (Street View, Chevron s 1050 and 1300: dark sealed
            // patches and repair strips on pale old asphalt); at 0.9-0.99 no repair read from the driver's seat.
            shade: if fresh {
                0.74 + 0.08 * r(6)
            } else if pr.faded {
                // Old repairs: a shade off the road either way.
                if r(7) < 0.5 {
                    0.9 + 0.04 * r(6)
                } else {
                    1.05 + 0.05 * r(6)
                }
            } else {
                0.86 + 0.06 * r(6)
            },
            smooth: if fresh { 0.85 } else { 0.5 },
            seed: 100 + base + i as u64,
        });
    }
    out
}

/// A crack's path, a random walk of texels with branches, drawn into `groove` (`depth` 0 a crack, 1 a branch, 2 a wide
/// sealed crack without branches).
fn walk(groove: &mut [f32], seed: u64, from: (f64, f64), angle: f64, len: usize, strength: f32, depth: u32) {
    let wide = depth == 2;
    let (w, h) = (SIDE as usize, (SIDE * LONG) as usize);
    let (mut x, mut y, mut a) = (from.0, from.1, angle);
    for step in 0..len {
        if step % 3 == 0 {
            a += (rnd(seed, step as i64, 1) - 0.5) * 0.45;
        }
        x += a.sin();
        y += a.cos();
        if !(1. ..(w - 1) as f64).contains(&x) {
            return;
        }
        let taper = ((len - step) as f32 / 12.).min(1.) * (step as f32 / 6.).min(1.);
        let (xi, yi) = (x as usize, (y.rem_euclid(h as f64)) as usize);
        let brush: &[(isize, isize, f32)] = if wide {
            &[(0, 0, 1.0), (1, 0, 0.8), (-1, 0, 0.6), (0, 1, 0.5)]
        } else {
            &[(0, 0, 1.0), (1, 0, 0.3), (0, 1, 0.3)]
        };
        for &(dx, dy, k) in brush {
            let o = ((yi + h).wrapping_add_signed(dy) % h) * w + (xi as isize + dx) as usize;
            groove[o] = groove[o].max(strength * taper * k);
        }
        if depth == 0 && rnd(seed, step as i64, 2) < 0.012 {
            let side = if rnd(seed, step as i64, 3) < 0.5 { 0.9 } else { -0.9 };
            walk(groove, seed.wrapping_add(step as u64 * 31 + 7), (x, y), a + side, len / 4 + 6, strength * 0.7, 1);
        }
    }
}

impl Wear {
    pub fn generate(variant: usize) -> Wear {
        let (pr, base) = (profile(variant), 1000 * variant as u64);
        let (w, h) = (SIDE as usize, (SIDE * LONG) as usize);
        let mut groove = vec![0f32; w * h];
        let wf = f64::from(SIDE);
        // Cracks: mostly along the road beside the wheel tracks and the edges, some across.
        for i in 0..pr.cracks as i64 {
            let r = |j| rnd(62 + base, i, j);
            let along = i * 5 < pr.cracks as i64 * 4;
            let near = [0.06, 0.12, 0.3, 0.7, 0.88, 0.94][(r(0) * 6.) as usize % 6];
            let u = if along { near + (r(1) - 0.5) * 0.14 } else { 0.1 + 0.8 * r(1) };
            let angle = if along { (r(2) - 0.5) * 0.5 } else { std::f64::consts::FRAC_PI_2 + (r(2) - 0.5) * 1.1 };
            let len = if along { 80 + (r(3) * 520.) as usize } else { 50 + (r(3) * 260.) as usize };
            walk(
                &mut groove,
                700 + base + i as u64,
                (u * wf, r(4) * h as f64),
                angle,
                len,
                (0.25 + 0.4 * r(5)) as f32,
                0,
            );
        }
        // Sealed cracks: long, nearly along the road, by the wheel tracks and the edges.
        for i in 0..pr.sealed as i64 {
            let r = |j| rnd(63 + base, i, j);
            let u = [0.12, 0.2, 0.5, 0.8, 0.88][(r(0) * 5.) as usize % 5] + (r(1) - 0.5) * 0.08;
            walk(
                &mut groove,
                800 + base + i as u64,
                (u * wf, r(4) * h as f64),
                (r(2) - 0.5) * 0.12,
                1200 + (r(3) * 1400.) as usize,
                0.55,
                2,
            );
        }
        let ps = patches(variant);
        let long = i64::from(LONG);
        let mut texels = vec![Texel { groove: 0., shade: 1., smooth: 0. }; w * h];
        for y in 0..h {
            let v = (y as f64 + 0.5) / wf;
            for x in 0..w {
                let u = (x as f64 + 0.5) / wf;
                let o = y * w + x;
                // Cracks come in stretches: the road is calm where this is low.
                let density = smooth(0.4, 0.7, noise(70 + base, v * 1.5, 0., long * 3 / 2, 1));
                let mut t = Texel { groove: groove[o] * (0.4 + 0.6 * density as f32), shade: 1., smooth: 0. };
                for p in &ps {
                    let dv = (v - p.v + LONGF / 2.).rem_euclid(LONGF) - LONGF / 2.;
                    let du = u - p.u;
                    if du.abs() > p.hu + 0.05 || dv.abs() > p.hv + 0.05 {
                        continue;
                    }
                    let (sin, cos) = p.angle.sin_cos();
                    let (pu, pv) = (du * cos + dv * sin, dv * cos - du * sin);
                    // Distance inside the straight saw cut (negative outside), the hand-cut sides a hair uneven.
                    let d = (p.hu - pu.abs()).min(p.hv - pv.abs())
                        + 0.0015 * (noise(p.seed, u * 60., v * 60., 60, long * 60) - 0.5)
                        + 0.05 * (noise(p.seed + 5, u * 7., v * 7., 7, long * 7) - 0.5);
                    // The fill's edge is soft (a few centimetres), so no outline reads at driving distance.
                    let w = smooth(-0.012, 0.016, d) as f32;
                    if w > 0. {
                        t.shade *= 1. + (p.shade as f32 - 1.) * w;
                        t.smooth = t.smooth.max(p.smooth * w);
                    }
                    // The bitumen seam: a faint dark line just outside the cut, in short broken runs.
                    let run = noise(p.seed + 9, u * 25., v * 25., 25, long * 25) > 0.35;
                    if (-0.006..0.0).contains(&d) && run {
                        t.groove = t.groove.max(0.2);
                    }
                }
                // The edge's own crack, a few centimetres in, broken into runs.
                let side = usize::from(u > 0.5);
                let e = u.min(1. - u);
                let line = 0.07 + 0.035 * (noise(66 + side as u64, v * 14., 0., long * 14, 1) - 0.5) * 2.;
                let cracks = variant != UNPAVED && noise(67 + side as u64, v * 10., 0., long * 10, 1) > 0.72;
                if (e - line).abs() < 0.0022 && cracks {
                    t.groove = t.groove.max(0.5);
                }
                texels[o] = t;
            }
        }
        Wear { texels }
    }

    pub fn at(&self, x: u32, y: u32) -> Texel {
        self.texels[(y * SIDE + x) as usize]
    }
}

/// The edge of a worn road: `e` the plain distance from it as a share of the width, moved in by a crumbled fringe of
/// small bites (at most [`BITE`] of it) on a straight line, and the loose gravel and soil (0..1) lying there. With bites
/// of 0.05 over metres the edge read as a scalloped wavy line (user: "rough but straighter").
pub fn edge(side: usize, u: f64, v: f64, e: f64, long: i64) -> (f64, f64) {
    const BITE: f64 = 0.015;
    let s = side as u64 * 11;
    let big = smooth(0.5, 0.82, noise(80 + s, v * 4., side as f64 * 3.1, long * 4, 5));
    let mid = noise(81 + s, v * 24., u * 30., long * 24, 30) - 0.5;
    let fine = noise(82 + s, u * 140., v * 140., 140, long * 140) - 0.5;
    let shifted = e - BITE * big - 0.012 * mid - 0.008 * fine;
    let gravel = (1. - smooth(0.0, 0.075, shifted)) * (0.55 + 0.45 * noise(83 + s, v * 9., u * 9., long * 9, 9));
    (shifted, gravel.clamp(0., 1.))
}

/// The mud at the road's rim and the shoulder's (`road::shoulder_texture`), and how far the grit band darkens toward
/// the rim. With the darker mud (0.06, 0.047, 0.032) and 0.55 the chamfer and the shoulder's rim drew a near-black line
/// 0.3-0.5 m wide along the edge that read as a gap under a raised slab: the road seemed to float (s 5315 close view).
pub const MUD: [f64; 3] = [0.125, 0.10, 0.07];
const EDGE_DIM: f64 = 0.12;

/// The colour of the loose edge at a texel: soil, stones (road-toned, brown or dark) and mud flecks, mixed over `c` by
/// `gravel`. The last few centimetres (`shifted` under 0.03) are the darkest and earthiest, toward the verge's soil, so
/// the road reads as asphalt, a broken dark edge, then ground, with no light band between.
pub fn gravel_colour(c: [f64; 3], gravel: f64, x: u32, y: u32, shifted: f64) -> [f64; 3] {
    let (a, b) = (rnd(84, i64::from(x / 2), i64::from(y / 2)), rnd(85, i64::from(x), i64::from(y)));
    let (kind, fleck) = (rnd(86, i64::from(x / 3), i64::from(y / 3)), rnd(87, i64::from(x / 2), i64::from(y / 2)));
    let rim = 1. - smooth(0.0, 0.03, shifted);
    // The band darkens toward the edge, so the road ends in a darker broken line rather than a tan strip ([`EDGE_DIM`]).
    let dim = 1. - EDGE_DIM * (1. - smooth(0.0, 0.09, shifted));
    let band = 1. - smooth(0.03, 0.08, shifted);
    let soil = [0.14, 0.115, 0.08];
    let mud = MUD;
    let is_stone = a < 0.04 + 0.2 * gravel * gravel;
    let stone = 0.13 + 0.09 * b;
    let fleck_share = 0.08 * band + if rim > 0.3 { 0.05 + 0.1 * rim } else { 0. };
    let target = if fleck < fleck_share {
        mud.map(|m| m * (0.7 + 0.6 * b))
    } else if is_stone {
        match kind {
            k if k < 0.45 => [stone * 1.02, stone, stone * 0.9],
            k if k < 0.8 => [0.15, 0.115, 0.075].map(|s| s * (0.6 + 0.8 * b)),
            _ => [0.07, 0.06, 0.045].map(|s| s * (0.7 + 0.6 * b)),
        }
    } else {
        let k = 0.7 + 0.6 * b;
        let toward_mud = 0.3 * rim;
        std::array::from_fn(|i| (soil[i] * (1. - toward_mud) + mud[i] * toward_mud) * k)
    };
    // Soil right at the rim, stones scattered on the asphalt a little further in.
    let mix = (gravel * if is_stone { 0.9 } else { 1.0 } * (1. - 0.3 * smooth(0.04, 0.08, shifted)))
        .max(0.9 * rim)
        .clamp(0., 1.);
    std::array::from_fn(|i| c[i] * (1. - mix) + target[i] * dim * mix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wear_has_cracks_patches_and_stays_mostly_plain() {
        for variant in 0..NEW {
            let w = Wear::generate(variant);
            let n = w.texels.len() as f64;
            let cracked = w.texels.iter().filter(|t| t.groove > 0.3).count() as f64 / n;
            let patched = w.texels.iter().filter(|t| t.shade != 1.).count() as f64 / n;
            assert!((0.002..0.08).contains(&cracked), "cracks {variant} {cracked}");
            assert!((0.003..0.25).contains(&patched), "patches {variant} {patched}");
        }
        // The new road keeps only the edge's own crack.
        let w = Wear::generate(NEW);
        let cracked = w.texels.iter().filter(|t| t.groove > 0.3).count() as f64 / w.texels.len() as f64;
        assert!(cracked < 0.004 && w.texels.iter().all(|t| t.shade == 1.), "new {cracked}");
        // An unpaved lane has nothing of asphalt.
        assert!(Wear::generate(UNPAVED).texels.iter().all(|t| t.groove == 0. && t.shade == 1. && t.smooth == 0.));
    }

    #[test]
    fn only_the_trench_variant_has_a_trench_and_all_variants_are_drawn() {
        let draws: Vec<usize> = (0..400).map(|i| variant_at(f64::from(i) * 250.)).collect();
        for v in 0..NEW {
            assert!(draws.contains(&v), "variant {v}");
        }
        assert!(!draws.contains(&NEW) && !draws.contains(&UNPAVED));
        assert!(draws.iter().filter(|v| **v == 3).count() < 100);
    }

    #[test]
    fn the_edge_loses_ground_and_collects_gravel() {
        let (e, gravel) = edge(0, 0.01, 0.3, 0.01, 8);
        assert!(e < 0.01 && gravel > 0.3, "{e} {gravel}");
        assert!(edge(0, 0.3, 0.3, 0.3, 8).1 == 0.);
    }

    #[test]
    fn the_edge_grit_darkens_toward_the_rim_but_not_to_black() {
        let asphalt = [0.3, 0.3, 0.3];
        let mean = |shifted: f64| {
            let sum: f64 = (0..40u32)
                .flat_map(|x| (0..40u32).map(move |y| (x, y)))
                .map(|(x, y)| gravel_colour(asphalt, 0.8, x, y, shifted)[1])
                .sum();
            sum / 1600.
        };
        let (rim, mid, inner) = (mean(0.005), mean(0.05), mean(0.07));
        // A darker broken line, not a black one: a near-black rim read as a gap under a raised slab.
        assert!(rim < 0.9 * mid && rim > 0.06 && mid < inner && inner < asphalt[1], "{rim} {mid} {inner}");
    }
}
