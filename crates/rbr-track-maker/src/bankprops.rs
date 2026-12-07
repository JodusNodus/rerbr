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
use crate::propmodel::Piece;
use crate::trees::{Kind, TreePlacement};
use rbr_btb_writer::geometry::Triangle;
use rbr_image::Image;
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
/// Chance a cell on a face holds a stone; at a foot branches, a log, a stone (cumulative thresholds).
const ON_FACE: f64 = 0.04;
const AT_FOOT: [f64; 3] = [0.1, 0.112, 0.15];
/// Trees from which roots are laid: height (m) and the slope (degrees) their trunk stands on.
const TRUNK_HEIGHT: f64 = 8.;
const TRUNK_SLOPE: f64 = 20.;
/// Roots: their length (m) and the radius at the tip.
const ROOT_LENGTH: (f64, f64) = (0.9, 2.4);
const ROOT_TIP: f64 = 0.03;
const SEGMENTS: usize = 4;
/// Metres over which a tube comes up out of the ground it starts buried in.
const EMERGE: f64 = 0.8;
/// The pictures (see [`texture`]): the base colours (sRGB, dark: the renderer lifts them) of root, branch and log bark,
/// the cut end, stone and moss. The bark's rows run to [`BARK_V`] of the picture, the cut end's picture from [`CUT_V`].
const BARK: [[f64; 3]; 3] = [[22., 17., 13.], [27., 22., 17.], [28., 22., 17.]];
const CUT: [f64; 3] = [14., 10., 7.];
const STONE: [f64; 3] = [27., 25., 22.];
const MOSS: [f64; 3] = [16., 19., 10.];
const BARK_V: f32 = 0.75;
const CUT_V: f64 = 0.75;
const CUT_CENTRE: [f32; 2] = [0.5, 0.875];
const KINDS: [&str; 4] = ["root", "branch", "log", "stone"];

/// What the bank props stand on.
pub struct Context<'a> {
    pub ground: &'a dyn Fn(f64, f64) -> Option<f64>,
    /// Metres outside the paved strip (negative on it).
    pub clear: &'a dyn Fn(f64, f64) -> f64,
    pub crowns: &'a Crowns,
    /// The trees of the stage: the roots on a face start at the trunks of those standing on it.
    pub trees: &'a [TreePlacement],
}

/// What is laid: the pieces' triangles by kind (see [`KINDS`]).
#[derive(Default)]
pub struct Drawn {
    pub pieces: Vec<Piece>,
    /// Roots, branch bundles, logs and stones laid.
    pub placed: usize,
    /// Where each was laid: the kind index ([`KINDS`]) and east, north, ground height.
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
    let mut tris: [Vec<Triangle>; 4] = Default::default();
    let mut placed = 0;
    let mut marks = Vec::new();
    let cells = cells(road);
    for t in ctx.trees {
        if t.kind == Kind::Shrub || t.fill || t.height < TRUNK_HEIGHT || t.crown_radius <= 0. {
            continue;
        }
        if !cells.contains(&((t.e / CELL).floor() as i64, (t.n / CELL).floor() as i64)) {
            continue;
        }
        if trunk_roots(&mut tris[0], t, ctx) {
            placed += 1;
            marks.push((0, [t.e, t.n, (ctx.ground)(t.e, t.n).unwrap_or(0.)]));
        }
    }
    for (i, j) in cells {
        // The roll first: most cells are nothing, and the tests below look the terrain and the road up.
        let roll = hash(i, j, 1);
        if roll >= AT_FOOT[2].max(ON_FACE) {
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
        if !(face && roll < ON_FACE || foot && roll < AT_FOOT[2]) {
            continue;
        }
        // A face is in the woods as far from the crowns as the bank's paint takes it.
        if ctx.crowns.coverage(e, n, if face { crate::bank::FACE_GROW } else { WOOD_GROW }) < WOOD {
            continue;
        }
        let cell = (i, j);
        let size = hash(i, j, 5);
        let (kind, ok) = if face || roll >= AT_FOOT[1] {
            (3, stone(&mut tris[3], cell, [e, n], 0.12 + 0.28 * size * size, ctx))
        } else if roll < AT_FOOT[0] {
            (1, branches(&mut tris[1], cell, [e, n], ctx))
        } else {
            // A log along the contour, a cut end at each end.
            let heading = (-grad[0]).atan2(grad[1]) + 0.35 * (size - 0.5);
            let radius = 0.07 + 0.08 * hash(i, j, 6);
            (
                2,
                lay(
                    &mut tris[2],
                    Tube {
                        cell,
                        salt: 60,
                        from: [e, n],
                        heading,
                        length: 1.3 + 1.1 * size,
                        radius: (radius, radius * 0.8),
                        sides: 8,
                        buried: 0.35,
                        caps: true,
                        wander: 0.3,
                    },
                    ctx,
                ),
            )
        };
        if ok {
            placed += 1;
            marks.push((kind, [e, n, (ctx.ground)(e, n).unwrap_or(0.)]));
        }
    }
    let pieces = tris
        .into_iter()
        .enumerate()
        .filter(|(_, t)| !t.is_empty())
        .map(|(k, triangles)| Piece {
            key: format!("bank-{}#v4", KINDS[k]),
            texture: texture(k),
            alpha: false,
            triangles,
        })
        .collect();
    Drawn { pieces, placed, marks }
}

/// The roots of the broad tree `t` standing on a face (or at its foot): 3-5 tapered roots from the trunk, down the slope and
/// across it, lying on the ground. Whether any was laid.
fn trunk_roots(out: &mut Vec<Triangle>, t: &TreePlacement, ctx: &Context) -> bool {
    let Some((grad, steep)) = slope(ctx.ground, t.e, t.n) else { return false };
    if steep < TRUNK_SLOPE || (ctx.clear)(t.e, t.n) > REACH || ctx.crowns.coverage(t.e, t.n, WOOD_GROW) < WOOD {
        return false;
    }
    let (i, j) = ((t.e * 8.).round() as i64, (t.n * 8.).round() as i64);
    let down = (-grad[1]).atan2(-grad[0]);
    let trunk = (t.height * 0.007).clamp(0.1, 0.22);
    let count = 3 + (hash(i, j, 8) * 3.) as u64;
    (0..count).fold(false, |any, r| {
        let salt = 20 + r * 9;
        let heading = down + (hash(i, j, salt) - 0.5) * 2.8;
        let length = ROOT_LENGTH.0 + (ROOT_LENGTH.1 - ROOT_LENGTH.0) * hash(i, j, salt + 1);
        let base = (trunk * (0.7 + 0.4 * hash(i, j, salt + 2))).max(0.07);
        let from = [t.e + trunk * 0.8 * heading.cos(), t.n + trunk * 0.8 * heading.sin()];
        let tube = Tube {
            cell: (i, j),
            salt,
            from,
            heading,
            length,
            radius: (base, ROOT_TIP),
            sides: 5,
            buried: 0.55,
            caps: false,
            wander: 0.6,
        };
        lay(out, tube, ctx) | any
    })
}

/// Two to four dead branches lying crossed, each with a side twig.
fn branches(out: &mut Vec<Triangle>, cell: (i64, i64), at: [f64; 2], ctx: &Context) -> bool {
    let (i, j) = cell;
    let count = 2 + (hash(i, j, 8) * 3.) as u64;
    (0..count).fold(false, |any, r| {
        let salt = 40 + r * 11;
        let from = [at[0] + (hash(i, j, salt + 4) - 0.5) * 0.6, at[1] + (hash(i, j, salt + 5) - 0.5) * 0.6];
        let heading = hash(i, j, salt) * std::f64::consts::PI;
        let length = 0.7 + 1.1 * hash(i, j, salt + 1);
        let radius = 0.028 + 0.03 * hash(i, j, salt + 2);
        let main = Tube {
            cell,
            salt,
            from,
            heading,
            length,
            radius: (radius, radius * 0.4),
            sides: 5,
            buried: 0.7,
            caps: false,
            wander: 0.5,
        };
        let ok = lay(out, main, ctx);
        // A twig leaves the branch's middle at an angle.
        let side = (hash(i, j, salt + 6) - 0.5) * 2.2 + heading.signum() * 0.9;
        let mid = [from[0] + 0.45 * length * heading.cos(), from[1] + 0.45 * length * heading.sin()];
        let twig = Tube {
            salt: salt + 100,
            from: mid,
            heading: heading + side,
            length: length * 0.45,
            radius: (radius * 0.5, radius * 0.2),
            sides: 4,
            ..main
        };
        lay(out, twig, ctx);
        ok | any
    })
}

/// One tube's make: where it starts, its heading (radians from east towards north), its metres of line, its radius at both
/// ends, its sides, how buried it starts (0 on the ground's top, 1 right under), whether its ends are capped and how much
/// it wanders.
#[derive(Clone, Copy)]
struct Tube {
    cell: (i64, i64),
    salt: u64,
    from: [f64; 2],
    heading: f64,
    length: f64,
    radius: (f64, f64),
    sides: usize,
    buried: f64,
    caps: bool,
    wander: f64,
}

/// A tapered tube following the ground, half sunk (its axis a third of the radius over it) with a little wander: stops
/// where the paved edge's margin or the terrain's end would be crossed. Whether it was laid (three rings at least).
fn lay(out: &mut Vec<Triangle>, tube: Tube, ctx: &Context) -> bool {
    let Tube { cell, salt, from, mut heading, length, radius, sides, buried, caps, wander } = tube;
    let step = length / SEGMENTS as f64;
    let mut path: Vec<([f64; 3], f64)> = Vec::new();
    let mut p = from;
    for s in 0..=SEGMENTS {
        let r = radius.0 + (radius.1 - radius.0) * s as f64 / SEGMENTS as f64;
        let Some(z) = (ctx.ground)(p[0], p[1]) else { break };
        if (ctx.clear)(p[0], p[1]) < EDGE + r {
            break;
        }
        // The start is buried and the tube comes up out of the ground over its first stretch.
        let up = (s as f64 * step / EMERGE).min(1.);
        let depth = buried * (1. - up);
        path.push(([p[0], p[1], z + r * (0.33 * up - depth - 0.15 * (1. - up))], r));
        heading += (hash(cell.0, cell.1, salt + 3 + s as u64) - 0.5) * wander;
        p = [p[0] + step * heading.cos(), p[1] + step * heading.sin()];
    }
    if path.len() < 3 {
        return false;
    }
    tube_mesh(out, &path, sides, caps);
    true
}

/// A stone of about `radius` metres (a squashed, jittered icosahedron split once, 80 triangles) sunk in the ground at
/// `at`, its middle a quarter of its height over the mean ground under it. Whether it was laid (clear of the paved edge by its own extent).
fn stone(out: &mut Vec<Triangle>, cell: (i64, i64), at: [f64; 2], radius: f64, ctx: &Context) -> bool {
    if (ctx.clear)(at[0], at[1]) < EDGE + radius * 1.5 {
        return false;
    }
    let mut sum = 0.;
    for [dx, dy] in [[0., 0.], [radius, 0.], [-radius, 0.], [0., radius], [0., -radius]] {
        match (ctx.ground)(at[0] + dx, at[1] + dy) {
            Some(z) => sum += z,
            None => return false,
        }
    }
    let squash = 0.5 + 0.25 * hash(cell.0, cell.1, 11);
    let c = [at[0], at[1], sum / 5. + radius * squash * 0.25];
    let phi = (1. + 5f64.sqrt()) / 2.;
    let base: [[f64; 3]; 12] = [
        [-1., phi, 0.],
        [1., phi, 0.],
        [-1., -phi, 0.],
        [1., -phi, 0.],
        [0., -1., phi],
        [0., 1., phi],
        [0., -1., -phi],
        [0., 1., -phi],
        [phi, 0., -1.],
        [phi, 0., 1.],
        [-phi, 0., -1.],
        [-phi, 0., 1.],
    ];
    const FACES: [[usize; 3]; 20] = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    // The unit directions of the vertices (a shape's own roughness: each direction's radius is hashed from the direction).
    let dir = |d: [f64; 3]| unit(d);
    let point = |d: [f64; 3]| {
        let d = dir(d);
        let key = ((d[0] * 997.) as i64, (d[1] * 991. + d[2] * 983.) as i64);
        let r = radius * (0.72 + 0.5 * hash(cell.0 ^ key.0, cell.1 ^ key.1, 31));
        [c[0] + d[0] * r, c[1] + d[1] * r, c[2] + d[2] * r * squash]
    };
    let shift = [0.5 + (hash(cell.0, cell.1, 12) - 0.5) * 0.2, 0.5 + (hash(cell.0, cell.1, 13) - 0.5) * 0.2];
    for f in FACES {
        let v = f.map(|k| unit(base[k]));
        let m = [
            unit([v[0][0] + v[1][0], v[0][1] + v[1][1], v[0][2] + v[1][2]]),
            unit([v[1][0] + v[2][0], v[1][1] + v[2][1], v[1][2] + v[2][2]]),
            unit([v[2][0] + v[0][0], v[2][1] + v[0][1], v[2][2] + v[0][2]]),
        ];
        for t in [[v[0], m[0], m[2]], [m[0], v[1], m[1]], [m[2], m[1], v[2]], [m[0], m[1], m[2]]] {
            let corners = t.map(point);
            let mid = [0, 1, 2].map(|q| (corners[0][q] + corners[1][q] + corners[2][q]) / 3. - c[q]);
            // Each triangle's picture is the plane its normal faces most (no stretching on the sides).
            let nrm = unit(cross(
                [0, 1, 2].map(|q| corners[1][q] - corners[0][q]),
                [0, 1, 2].map(|q| corners[2][q] - corners[0][q]),
            ));
            let axis = (0..3).max_by(|&a, &b| nrm[a].abs().total_cmp(&nrm[b].abs())).unwrap_or(2);
            let (x, y) = match axis {
                0 => (1, 2),
                1 => (0, 2),
                _ => (0, 1),
            };
            let scale = 1. / (3.2 * radius);
            let corner = |k: usize| Corner {
                pos: corners[k],
                uv: [
                    (shift[0] + (corners[k][x] - c[x]) * scale) as f32,
                    (shift[1] + (corners[k][y] - c[y]) * scale) as f32,
                ],
                normal: unit([0, 1, 2].map(|q| corners[k][q] - c[q])),
            };
            out.push(corner_tri([corner(0), corner(1), corner(2)], unit(mid)));
        }
    }
    true
}

/// A tube of `sides` along `path` (centre, radius), open at both ends or closed with a cut face: u runs round, v along.
fn tube_mesh(out: &mut Vec<Triangle>, path: &[([f64; 3], f64)], sides: usize, caps: bool) {
    let rings: Vec<Vec<[f64; 3]>> = (0..path.len())
        .map(|k| {
            let (a, b) = (path[k.saturating_sub(1)].0, path[(k + 1).min(path.len() - 1)].0);
            let d = unit([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
            let u = unit(cross(d, [0., 0., 1.]));
            let v = cross(d, u);
            let (c, r) = path[k];
            (0..sides)
                .map(|s| {
                    let t = s as f64 * std::f64::consts::TAU / sides as f64;
                    [0, 1, 2].map(|q| c[q] + r * (t.cos() * u[q] + t.sin() * v[q]))
                })
                .collect()
        })
        .collect();
    let last = path.len() - 1;
    // The bark's picture runs over the first [`BARK_V`] of v, once along each tube.
    let mut along = vec![0.; path.len()];
    for k in 1..path.len() {
        along[k] = along[k - 1] + (0..3).map(|q| (path[k].0[q] - path[k - 1].0[q]).powi(2)).sum::<f64>().sqrt();
    }
    let total = along[last].max(1e-6);
    let bark_v = |k: usize| (along[k] / total) as f32 * BARK_V;
    for k in 0..rings.len() - 1 {
        for s in 0..sides {
            let t = (s + 1) % sides;
            let normal = |ring: usize, idx: usize| unit([0, 1, 2].map(|q| rings[ring][idx][q] - path[ring].0[q]));
            let (iu1, iu2) = (s as f32 / sides as f32 * 0.98 + 0.01, (s + 1) as f32 / sides as f32 * 0.98 + 0.01);
            let c = |ring: usize, idx: usize, u: f32| Corner {
                pos: rings[ring][idx],
                uv: [u, bark_v(ring)],
                normal: normal(ring, idx),
            };
            let (a, b, cc, d) = (c(k, s, iu1), c(k, t, iu2), c(k + 1, t, iu2), c(k + 1, s, iu1));
            let outward =
                unit([0, 1, 2].map(|q| {
                    (a.pos[q] + b.pos[q] + cc.pos[q] + d.pos[q]) / 4. - (path[k].0[q] + path[k + 1].0[q]) / 2.
                }));
            out.push(corner_tri([a, b, cc], outward));
            out.push(corner_tri([a, cc, d], outward));
        }
    }
    if caps {
        for (ring, sign) in [(0, -1.), (last, 1.)] {
            let near = if ring == 0 { 1 } else { last - 1 };
            let axis = unit([0, 1, 2].map(|q| sign * (path[ring].0[q] - path[near].0[q])));
            let centre = Corner { pos: path[ring].0, uv: CUT_CENTRE, normal: axis };
            for s in 0..sides {
                let t = (s + 1) % sides;
                let rim = |idx: usize| {
                    let a = idx as f64 * std::f64::consts::TAU / sides as f64;
                    Corner {
                        pos: rings[ring][idx],
                        uv: [CUT_CENTRE[0] + 0.4 * a.cos() as f32, CUT_CENTRE[1] + 0.1 * a.sin() as f32],
                        normal: axis,
                    }
                };
                out.push(corner_tri([centre, rim(s), rim(t)], axis));
            }
        }
    }
}

/// A mesh corner: position, picture coordinate, normal.
#[derive(Clone, Copy)]
struct Corner {
    pos: [f64; 3],
    uv: [f32; 2],
    normal: [f64; 3],
}

/// The triangle of three corners wound to face `outward`, each corner keeping its picture and normal.
fn corner_tri(c: [Corner; 3], outward: [f64; 3]) -> Triangle {
    let n = cross([0, 1, 2].map(|q| c[1].pos[q] - c[0].pos[q]), [0, 1, 2].map(|q| c[2].pos[q] - c[0].pos[q]));
    let c = if n.iter().zip(outward).map(|(a, b)| a * b).sum::<f64>() < 0. { [c[0], c[2], c[1]] } else { c };
    Triangle {
        pos: c.map(|k| k.pos),
        uv: c.map(|k| k.uv),
        normal: c.map(|k| k.normal.map(|x| x as f32)),
        material: None,
    }
}

/// The picture of a kind (`KINDS`): the bark's furrows run along v (one picture per tube, over [`BARK_V`] of the height)
/// with the cut end's rings in the rest; the stone's moss and grey. Colours are dark: the renderer lifts and warms albedo.
fn texture(kind: usize) -> Image {
    const SIZE: u32 = 64;
    let noise = |x: f64, y: f64, seed: u64| -> f64 {
        let (xi, yi) = (x.floor(), y.floor());
        let (fx, fy) = (x - xi, y - yi);
        let (fx, fy) = (fx * fx * (3. - 2. * fx), fy * fy * (3. - 2. * fy));
        let at = |dx: f64, dy: f64| hash((xi + dx) as i64, (yi + dy) as i64, seed);
        let top = at(0., 0.) * (1. - fx) + at(1., 0.) * fx;
        let bottom = at(0., 1.) * (1. - fx) + at(1., 1.) * fx;
        top * (1. - fy) + bottom * fy
    };
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for py in 0..SIZE {
        for px in 0..SIZE {
            let (u, v) = (f64::from(px) / f64::from(SIZE), f64::from(py) / f64::from(SIZE));
            let c: [f64; 3] = match kind {
                3 => {
                    // Stone: dark grey with lichen speckle and moss in patches (tileable by wrapping the lattice).
                    let (x, y) = (u * 8., v * 8.);
                    let grain = 0.7 + 0.6 * noise(x * 3., y * 3., 5);
                    let moss = ((noise(x, y, 6) - 0.5) * 3.5 + 0.5).clamp(0., 1.) * 0.5;
                    let grey = [STONE[0] * grain, STONE[1] * grain, STONE[2] * grain];
                    [0, 1, 2].map(|q| grey[q] * (1. - moss) + MOSS[q] * (0.8 + 0.4 * grain) * moss)
                }
                _ => {
                    if kind == 2 && v >= CUT_V {
                        // The cut end: dark wood with rings.
                        let d = ((u - CUT_CENTRE[0] as f64) / 0.4).hypot((v - CUT_CENTRE[1] as f64) / 0.1);
                        let ring = 0.75 + 0.25 * (d * 22. + noise(u * 9., v * 9., 8) * 3.).sin();
                        [CUT[0] * ring, CUT[1] * ring, CUT[2] * ring]
                    } else {
                        // Bark: ridges along the length (u fast, v slow), darker in the furrows.
                        let furrow = noise(u * 24., v * 3.5, 3) * 0.7 + noise(u * 48., v * 9., 4) * 0.3;
                        let tone = 0.55 + 0.9 * furrow;
                        let b = BARK[kind.min(2)];
                        let lichen =
                            if kind == 0 { 0. } else { ((noise(u * 6., v * 3., 7) - 0.62) * 4.).clamp(0., 0.45) };
                        [0, 1, 2].map(|q| b[q] * tone * (1. - lichen) + MOSS[q] * lichen)
                    }
                }
            };
            rgba.extend(c.map(|x| x.round().clamp(0., 255.) as u8));
            rgba.push(255);
        }
    }
    (SIZE, SIZE, rgba)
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
                species: Default::default(),
                source: crate::trees::Source::Lidar,
                hand_kind: false,
                leaves: None,
            })
            .collect();
        let crowns = Crowns::new(&trees);
        build(&road, &Context { ground: &ground, clear: &|_, n: f64| n.abs() - 3., crowns: &crowns, trees: &trees })
    }

    #[test]
    fn things_lie_on_the_bank_off_the_paved_edge_and_the_same_every_time() {
        let (a, b) = (run(), run());
        let tris = |d: &Drawn| d.pieces.iter().flat_map(|p| p.triangles.iter().map(|t| t.pos)).collect::<Vec<_>>();
        assert!(a.placed > 5, "{}", a.placed);
        assert_eq!(tris(&a), tris(&b));
        // Roots, branches and stones turn up over 100 m of bank and foot (a log is one cell in 80).
        assert!(a.pieces.len() >= 3, "{:?}", a.pieces.iter().map(|p| p.key.clone()).collect::<Vec<_>>());
        for pos in tris(&a) {
            for p in pos {
                assert!(p[1].abs() - 3. >= EDGE - 0.02, "{p:?}");
            }
        }
    }
}
