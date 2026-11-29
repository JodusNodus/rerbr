//! What lies on and at the foot of a wooded roadside bank: exposed roots on the face, stones on the face and at the foot,
//! fallen branches and the odd log at the foot (`--bank-props`). Drawn only: nothing here collides, so the collision,
//! driveline and pacenotes do not change.
//!
//! Placement is by position, not by order: the 1.6 m world cells within [`REACH`] of the road each roll a hash of their
//! own coordinates, so a piece and the whole stage place the same things. A cell is under the woods' crowns
//! (`litter::Crowns::coverage`), its terrain is a face (slope from [`FACE`]) or a foot (flat, with a face within
//! [`FOOT_REACH`]), and what stands there stays [`EDGE`] metres off the paved edge, its own extent included.
//! Everything is generated, as plain meshes of a few dozen triangles (the library's `dry_branches` and `dead_tree_trunk`
//! are 3000 each: 246 of them were 437 k triangles over 400 m): roots, sticks and logs are tapered tubes that follow the
//! ground, half sunk in it; stones are jittered squashed icosahedra sunk in the face. A texture of one colour per kind.
use crate::litter::Crowns;
use crate::propmodel::{self, Piece};
use rbr_btb_writer::geometry::Triangle;
use std::collections::BTreeSet;

/// The world cells' side, m, and how far from the road they are looked at.
const CELL: f64 = 1.6;
const REACH: f64 = 9.;
/// Nothing stands nearer than this to the paved edge (m), its own extent included.
const EDGE: f64 = 0.5;
/// Slopes (degrees): a face is at least [`FACE`]; a foot is flatter than [`FLAT`] with a slope of [`STEEP`] within [`FOOT_REACH`] m.
const FACE: f64 = 22.;
const FLAT: f64 = 12.;
const STEEP: f64 = 24.;
const FOOT_REACH: f64 = 1.8;
/// Crowns' coverage (grown as the bank paint's) from which a cell is in the woods.
const WOOD: f32 = 0.5;
const WOOD_GROW: f64 = crate::bank::GROW;
/// Chance a cell on a face holds a root fan, or a stone; at a foot sticks, a log, a stone (cumulative thresholds).
const ON_FACE: [f64; 2] = [0.045, 0.085];
const AT_FOOT: [f64; 3] = [0.1, 0.112, 0.15];
/// Root fan: roots, their length (m), radius at the base and tip, segments.
const ROOT_LENGTH: (f64, f64) = (0.9, 2.0);
const ROOT_RADIUS: (f64, f64) = (0.07, 0.13);
const ROOT_TIP: f64 = 0.025;
const SEGMENTS: usize = 4;
/// Metres over which a root or stick comes up out of the ground it starts buried in.
const EMERGE: f64 = 0.8;
/// The colours (sRGB) of the pieces: two bark browns for the roots, dead sticks, a weathered log, two stones.
const COLOURS: [[u8; 3]; 6] = [[11, 7, 4], [16, 11, 6], [10, 8, 6], [13, 10, 7], [30, 26, 20], [24, 22, 16]];
const KINDS: [&str; 6] = ["root", "root", "stick", "log", "stone", "stone"];

/// What the bank props stand on.
pub struct Context<'a> {
    pub ground: &'a dyn Fn(f64, f64) -> Option<f64>,
    /// Metres outside the paved strip (negative on it).
    pub clear: &'a dyn Fn(f64, f64) -> f64,
    pub crowns: &'a Crowns,
}

/// What is laid: the pieces' triangles by kind (see [`COLOURS`]).
#[derive(Default)]
pub struct Drawn {
    pub pieces: Vec<Piece>,
    /// Roots, stick bundles, logs and stones laid.
    pub placed: usize,
    /// Where each was laid: the colour index ([`KINDS`]) and east, north, ground height.
    pub marks: Vec<(usize, [f64; 3])>,
}

/// A hash of a cell and a salt, 0 up to 1 (splitmix64).
fn hash(i: i64, j: i64, salt: u64) -> f64 {
    let mut z = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ salt.wrapping_mul(0x1656_67B1_9E37_79F9);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// The ground's gradient `(de, dn)` at a point (central, 0.75 m either side) and its slope in degrees.
fn slope(ground: &dyn Fn(f64, f64) -> Option<f64>, e: f64, n: f64) -> Option<([f64; 2], f64)> {
    const H: f64 = 0.75;
    let g = [(ground(e + H, n)? - ground(e - H, n)?) / (2. * H), (ground(e, n + H)? - ground(e, n - H)?) / (2. * H)];
    Some((g, g[0].hypot(g[1]).atan().to_degrees()))
}

/// The cells within [`REACH`] of the road's points (one in about 4 m of line), in order.
fn cells(road: &[[f64; 3]]) -> BTreeSet<(i64, i64)> {
    let r = (REACH / CELL).ceil() as i64;
    let mut out = BTreeSet::new();
    let mut last: Option<[f64; 3]> = None;
    for p in road {
        if last.is_some_and(|l| (l[0] - p[0]).hypot(l[1] - p[1]) < 4.) {
            continue;
        }
        last = Some(*p);
        let (ci, cj) = ((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64);
        for i in ci - r..=ci + r {
            for j in cj - r..=cj + r {
                out.insert((i, j));
            }
        }
    }
    out
}

/// The things on and at the foot of the woods' banks along `road`, drawn, none colliding.
pub fn build(road: &[[f64; 3]], ctx: &Context) -> Drawn {
    let mut tris: [Vec<Triangle>; 6] = Default::default();
    let mut placed = 0;
    let mut marks = Vec::new();
    for (i, j) in cells(road) {
        // The roll first: most cells are nothing, and the tests below look the terrain and the road up.
        let roll = hash(i, j, 1);
        if roll >= AT_FOOT[2].max(ON_FACE[1]) {
            continue;
        }
        let e = (i as f64 + hash(i, j, 2)) * CELL;
        let n = (j as f64 + hash(i, j, 3)) * CELL;
        let Some((grad, steep)) = slope(ctx.ground, e, n) else { continue };
        let face = steep >= FACE;
        let foot = !face && steep < FLAT && {
            (0..8).any(|k| {
                let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
                slope(ctx.ground, e + FOOT_REACH * a.cos(), n + FOOT_REACH * a.sin()).is_some_and(|s| s.1 >= STEEP)
            })
        };
        if !(face && roll < ON_FACE[1] || foot && roll < AT_FOOT[2]) {
            continue;
        }
        if ctx.crowns.coverage(e, n, WOOD_GROW) < WOOD {
            continue;
        }
        let cell = (i, j);
        let size = hash(i, j, 5);
        let ok = if face && roll < ON_FACE[0] {
            // Roots fan out down the face.
            let down = (-grad[1]).atan2(-grad[0]);
            let count = 2 + (hash(i, j, 8) * 2.) as u64;
            let colour = usize::from(hash(i, j, 6) > 0.5);
            (0..count).fold(false, |any, r| {
                let salt = 20 + r * 7;
                let heading = down + (hash(i, j, salt) - 0.5) * 2.2;
                let length = ROOT_LENGTH.0 + (ROOT_LENGTH.1 - ROOT_LENGTH.0) * hash(i, j, salt + 1);
                let base = ROOT_RADIUS.0 + (ROOT_RADIUS.1 - ROOT_RADIUS.0) * hash(i, j, salt + 2);
                lay(&mut tris[colour], cell, salt, [e, n], heading, length, (base, ROOT_TIP), 4, ctx) | any
            })
        } else if face || roll >= AT_FOOT[1] {
            stone(&mut tris[4 + usize::from(hash(i, j, 9) > 0.6)], cell, [e, n], 0.14 + 0.26 * size, ctx)
        } else if roll < AT_FOOT[0] {
            // A bundle of dead sticks lying crossed.
            let count = 3 + (hash(i, j, 8) * 3.) as u64;
            (0..count).fold(false, |any, r| {
                let salt = 40 + r * 7;
                let (dx, dy) = ((hash(i, j, salt + 4) - 0.5) * 0.5, (hash(i, j, salt + 5) - 0.5) * 0.5);
                let heading = hash(i, j, salt) * std::f64::consts::PI;
                let length = 0.5 + 0.9 * hash(i, j, salt + 1);
                let radius = 0.012 + 0.014 * hash(i, j, salt + 2);
                lay(&mut tris[2], cell, salt, [e + dx, n + dy], heading, length, (radius, radius * 0.5), 3, ctx) | any
            })
        } else {
            // A log along the contour.
            let heading = (-grad[0]).atan2(grad[1]) + 0.35 * (size - 0.5);
            let radius = 0.07 + 0.08 * hash(i, j, 6);
            lay(&mut tris[3], cell, 60, [e, n], heading, 1.3 + 1.1 * size, (radius, radius * 0.8), 6, ctx)
        };
        if ok {
            placed += 1;
            marks.push((if face && roll < ON_FACE[0] { 0 } else if face || roll >= AT_FOOT[1] { 4 } else if roll < AT_FOOT[0] { 2 } else { 3 }, [e, n, (ctx.ground)(e, n).unwrap_or(0.)]));
        }
    }
    let pieces = tris
        .into_iter()
        .enumerate()
        .filter(|(_, t)| !t.is_empty())
        .map(|(k, triangles)| {
            let c = COLOURS[k];
            Piece {
                key: format!("bank-{}#{k}", KINDS[k]),
                texture: (4, 4, [c[0], c[1], c[2], 255].repeat(16)),
                alpha: false,
                triangles,
            }
        })
        .collect();
    Drawn { pieces, placed, marks }
}

/// A tapered tube of `sides` from `from` along `heading` (radians from east towards north), `length` metres of line, from
/// radius `.0` to `.1`, following the ground half sunk (its axis a third of the radius over it) with a little wander:
/// stops where the paved edge's margin or the terrain's end would be crossed. Whether it was laid (three rings at least).
#[allow(clippy::too_many_arguments)]
fn lay(
    out: &mut Vec<Triangle>,
    cell: (i64, i64),
    salt: u64,
    from: [f64; 2],
    mut heading: f64,
    length: f64,
    radius: (f64, f64),
    sides: usize,
    ctx: &Context,
) -> bool {
    let step = length / SEGMENTS as f64;
    let mut path: Vec<([f64; 3], f64)> = Vec::new();
    let mut p = from;
    for s in 0..=SEGMENTS {
        let r = radius.0 + (radius.1 - radius.0) * s as f64 / SEGMENTS as f64;
        let Some(z) = (ctx.ground)(p[0], p[1]) else { break };
        if (ctx.clear)(p[0], p[1]) < EDGE + r {
            break;
        }
        // The start is buried and the tube comes up out of the ground over its first metre.
        let up = (s as f64 * step / EMERGE).min(1.);
        path.push(([p[0], p[1], z + r * (-1. + 1.33 * up)], r));
        heading += (hash(cell.0, cell.1, salt + 3 + s as u64) - 0.5) * 1.0;
        p = [p[0] + step * heading.cos(), p[1] + step * heading.sin()];
    }
    if path.len() < 3 {
        return false;
    }
    tube(out, &path, sides);
    true
}

/// A stone of about `radius` metres (a squashed, jittered icosahedron, 20 triangles) sunk in the ground at `at`, its
/// lowest ground sample under the stone's bottom. Whether it was laid (clear of the paved edge by its own extent).
fn stone(out: &mut Vec<Triangle>, cell: (i64, i64), at: [f64; 2], radius: f64, ctx: &Context) -> bool {
    if (ctx.clear)(at[0], at[1]) < EDGE + radius * 1.5 {
        return false;
    }
    let mut low = f64::MAX;
    for [dx, dy] in [[0., 0.], [radius, 0.], [-radius, 0.], [0., radius], [0., -radius]] {
        match (ctx.ground)(at[0] + dx, at[1] + dy) {
            Some(z) => low = low.min(z),
            None => return false,
        }
    }
    let squash = 0.55 + 0.25 * hash(cell.0, cell.1, 11);
    let c = [at[0], at[1], low + radius * squash * 0.5];
    let phi = (1. + 5f64.sqrt()) / 2.;
    let base: [[f64; 3]; 12] = [
        [-1., phi, 0.], [1., phi, 0.], [-1., -phi, 0.], [1., -phi, 0.], [0., -1., phi], [0., 1., phi],
        [0., -1., -phi], [0., 1., -phi], [phi, 0., -1.], [phi, 0., 1.], [-phi, 0., -1.], [-phi, 0., 1.],
    ];
    let v: Vec<[f64; 3]> = base
        .iter()
        .enumerate()
        .map(|(k, b)| {
            let b = unit(*b);
            let jitter = 0.75 + 0.5 * hash(cell.0, cell.1, 30 + k as u64);
            [c[0] + b[0] * radius * jitter, c[1] + b[1] * radius * jitter, c[2] + b[2] * radius * jitter * squash]
        })
        .collect();
    const FACES: [[usize; 3]; 20] = [
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for f in FACES {
        let corners = f.map(|k| v[k]);
        let mid = [0, 1, 2].map(|q| (corners[0][q] + corners[1][q] + corners[2][q]) / 3. - c[q]);
        let mut t = propmodel::facing(corners, unit(mid), None);
        t.uv = [[0.5; 2]; 3];
        out.push(t);
    }
    true
}

/// A tube of `sides` along `path` (centre, radius), open at both ends.
fn tube(out: &mut Vec<Triangle>, path: &[([f64; 3], f64)], sides: usize) {
    let rings: Vec<Vec<[f64; 3]>> = (0..path.len())
        .map(|k| {
            let (a, b) = (path[k.saturating_sub(1)].0, path[(k + 1).min(path.len() - 1)].0);
            let d = unit([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
            let u = unit(cross(d, [0., 0., 1.]));
            let v = cross(d, u);
            let (c, r) = path[k];
            (0..sides)
                .map(|s| {
                    let t = (s as f64 + 0.5) * std::f64::consts::TAU / sides as f64;
                    [0, 1, 2].map(|q| c[q] + r * (t.cos() * u[q] + t.sin() * v[q]))
                })
                .collect()
        })
        .collect();
    for (k, pair) in rings.windows(2).enumerate() {
        let axis = [0, 1, 2].map(|q| (path[k].0[q] + path[k + 1].0[q]) / 2.);
        for s in 0..sides {
            let t = (s + 1) % sides;
            let (a, b, c, d) = (pair[0][s], pair[0][t], pair[1][t], pair[1][s]);
            let outward = unit([0, 1, 2].map(|q| (a[q] + b[q] + c[q] + d[q]) / 4. - axis[q]));
            for corners in [[a, b, c], [a, c, d]] {
                let mut tri = propmodel::facing(corners, outward, None);
                tri.uv = [[0.5; 2]; 3];
                out.push(tri);
            }
        }
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let l = v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
    v.map(|x| x / l)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trees::{Kind, TreePlacement};

    /// A road along x at n = 0 (paved to 3 m), a bank rising at 30 degrees from n = 6, woods all over.
    fn run() -> Drawn {
        let road: Vec<[f64; 3]> = (0..100).map(|k| [f64::from(k), 0., 0.]).collect();
        let ground = |_: f64, n: f64| Some(((n - 6.).max(0.)) * 0.577);
        let trees: Vec<TreePlacement> = (0..400)
            .map(|k| TreePlacement {
                e: f64::from(k % 40) * 2.5,
                n: -20. + f64::from(k / 40) * 5.,
                ground_z: 0.,
                height: 20.,
                crown_radius: 3.,
                kind: Kind::Broadleaf,
                fill: false,
                cover: crate::trees::Cover::None,
            })
            .collect();
        let crowns = Crowns::new(&trees);
        build(&road, &Context { ground: &ground, clear: &|_, n: f64| n.abs() - 3., crowns: &crowns })
    }

    #[test]
    fn things_lie_on_the_bank_off_the_paved_edge_and_the_same_every_time() {
        let (a, b) = (run(), run());
        let tris = |d: &Drawn| d.pieces.iter().flat_map(|p| p.triangles.iter().map(|t| t.pos)).collect::<Vec<_>>();
        assert!(a.placed > 5, "{}", a.placed);
        assert_eq!(tris(&a), tris(&b));
        // Roots, sticks, a log and stones all turn up over 100 m of bank and foot.
        assert!(a.pieces.len() >= 4, "{}", a.pieces.len());
        for pos in tris(&a) {
            for p in pos {
                assert!(p[1].abs() - 3. >= EDGE - 0.02, "{p:?}");
            }
        }
    }
}
