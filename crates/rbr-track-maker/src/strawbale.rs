//! Straw bales' shapes, for [`crate::rallyart`]'s straw: a round bale with a worn rim that sags where it lies, a big
//! square bale with rounded edges. Pure: a frame in, triangles out.
use crate::deck::P;
use rbr_btb_writer::geometry::Triangle;

/// A bale's faces by picture.
#[derive(Default)]
pub struct Bale {
    /// The rolled or long faces ([`crate::rallyart::straw_round`], [`crate::rallyart::straw_square`]).
    pub side: Vec<Triangle>,
    /// The end faces ([`crate::rallyart::straw_end`], [`crate::rallyart::straw_cut`]).
    pub end: Vec<Triangle>,
}

/// A corner: its place, its picture coordinates and its normal.
type Corner = (P, [f32; 2], P);

fn add(a: P, b: P, k: f64) -> P {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

/// The quad `a b c d` (round it) in the mesh's winding (as [`crate::deck::quad`]), each corner with its own normal.
fn quad(out: &mut Vec<Triangle>, c: [Corner; 4]) {
    let (u, v) = (add(c[1].0, c[0].0, -1.), add(c[2].0, c[0].0, -1.));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let outward = add(add(c[0].2, c[1].2, 1.), c[2].2, 1.);
    let flip = n[0] * outward[0] + n[1] * outward[1] + n[2] * outward[2] > 0.;
    for k in [[0, 1, 2], [0, 2, 3]] {
        let k = if flip { [k[0], k[2], k[1]] } else { k };
        // A corner pair that meets (a fan's middle) leaves no triangle.
        if k.iter().any(|&i| k.iter().any(|&j| i != j && c[i].0 == c[j].0)) {
            continue;
        }
        let unit = |n: P| {
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
            [(n[0] / l) as f32, (n[1] / l) as f32, (n[2] / l) as f32]
        };
        out.push(Triangle {
            pos: k.map(|i| c[i].0),
            uv: k.map(|i| c[i].1),
            normal: k.map(|i| unit(c[i].2)),
            material: None,
        });
    }
}

/// Segments round a bale.
const ROUND: usize = 16;
/// How far the rim is worn in, and over what length of the bale (m).
const RIM: (f64, f64) = (0.06, 0.09);
/// A lying bale's flat under it, as a share of its radius from the middle.
const SAG: f64 = 0.92;

/// A round bale about `centre`, `radius` by `length` along `axis`; `u` and `v` are the other two unit directions.
/// `turn` (0 to 1) turns it about its axis and shapes its bulges, so two bales are not twins. A bale whose axis lies
/// flat sags on the ground.
pub fn round(centre: P, axis: P, u: P, v: P, radius: f64, length: f64, turn: f64) -> Bale {
    let mut bale = Bale::default();
    let lying = axis[2].abs() < 0.5;
    let floor = centre[2] - radius * SAG;
    let tau = std::f64::consts::TAU;
    // The radial direction and the bale's radius there: two shallow bulges round it.
    let radial = |k: usize| {
        let t = tau * (k as f64 / ROUND as f64 + turn);
        let bulge = 1. + 0.025 * (2. * t + turn * 40.).sin() + 0.015 * (5. * t + turn * 17.).cos();
        (add(add([0.; 3], u, t.cos()), v, t.sin()), bulge)
    };
    let at = |k: usize, along: f64, inset: f64| -> P {
        let (dir, bulge) = radial(k);
        let p = add(add(centre, axis, along), dir, (radius - inset) * bulge);
        if lying {
            [p[0], p[1], p[2].max(floor)]
        } else {
            p
        }
    };
    let half = length / 2.;
    // Along the bale: the rim's slope, the body, the other rim. The picture runs three times round the bale.
    let rows = [(-half, RIM.0, -0.6), (-half + RIM.1, 0., 0.), (half - RIM.1, 0., 0.), (half, RIM.0, 0.6)];
    for k in 0..ROUND {
        let corner = |k: usize, row: (f64, f64, f64)| -> Corner {
            let (dir, _) = radial(k);
            let uv = [3. * k as f32 / ROUND as f32, ((row.0 + half) / length) as f32];
            (at(k % ROUND, row.0, row.1), uv, add(dir, axis, row.2))
        };
        for w in rows.windows(2) {
            // `k + 1` unwrapped for the picture, wrapped for the place (`at`).
            quad(&mut bale.side, [corner(k, w[0]), corner(k + 1, w[0]), corner(k + 1, w[1]), corner(k, w[1])]);
        }
        for side in [-1., 1.] {
            let middle = add(centre, axis, side * half);
            let rim = |k: usize| -> Corner {
                let t = tau * (k as f64 / ROUND as f64 + turn);
                let reach = 0.5 * (radius - RIM.0) / radius;
                let uv = [0.5 + (reach * t.cos()) as f32, 0.5 + (reach * t.sin()) as f32];
                (at(k % ROUND, side * half, RIM.0), uv, add([0.; 3], axis, side))
            };
            let hub: Corner =
                (if lying { [middle[0], middle[1], middle[2].max(floor)] } else { middle }, [0.5; 2], rim(0).2);
            quad(&mut bale.end, [hub, rim(k), rim(k + 1), hub]);
        }
    }
    bale
}

/// A square bale's edge is rounded this far (m).
const EDGE: f64 = 0.07;

/// A big square bale on `foot`: `half` its half extents along `r` (its length) and `f`, `high` its height. The twines
/// run along its length.
pub fn square(foot: P, r: [f64; 2], f: [f64; 2], half: [f64; 2], high: f64) -> Bale {
    let mut bale = Bale::default();
    let (r, f, up) = ([r[0], r[1], 0.], [f[0], f[1], 0.], [0., 0., 1.]);
    // The section across the bale, from the foot round over the top: (along f, up, normal along f, normal up).
    let (w, e) = (half[1], EDGE);
    let section = [
        (-w, -0.1, -1., 0.),
        (-w, high - e, -1., 0.),
        (-w + e, high, 0., 1.),
        (w - e, high, 0., 1.),
        (w, high - e, 1., 0.),
        (w, -0.1, 1., 0.),
    ];
    // The picture's v by the way round the section, its u a repeat every 1.2 m of length.
    let way: Vec<f64> = section
        .iter()
        .scan((0., section[0]), |(sum, last), p| {
            *sum += (p.0 - last.0).hypot(p.1 - last.1);
            *last = *p;
            Some(*sum)
        })
        .collect();
    let total = way[way.len() - 1];
    let corner = |i: usize, side: f64| -> Corner {
        let s = section[i];
        let p = add(add(add(foot, r, side * half[0]), f, s.0), up, s.1);
        let uv = [(side * half[0] / 1.2) as f32, (way[i] / total) as f32];
        (p, uv, add(add([0.; 3], f, s.2), up, s.3))
    };
    for i in 0..section.len() - 1 {
        quad(&mut bale.side, [corner(i, -1.), corner(i + 1, -1.), corner(i + 1, 1.), corner(i, 1.)]);
    }
    for side in [-1., 1.] {
        let cap = |i: usize| -> Corner {
            let s = section[i];
            let uv = [(0.5 + s.0 / 1.2) as f32, (1. - s.1 / 1.2) as f32];
            (corner(i, side).0, uv, add([0.; 3], r, side))
        };
        for i in 1..section.len() - 1 {
            quad(&mut bale.end, [cap(0), cap(i), cap(i + 1), cap(0)]);
        }
    }
    bale
}

#[cfg(test)]
mod tests {
    use super::*;

    const X: P = [1., 0., 0.];
    const Y: P = [0., 1., 0.];
    const Z: P = [0., 0., 1.];

    fn faces_out(tris: &[Triangle], centre: P) {
        for t in tris {
            let mid: P = std::array::from_fn(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - centre[k]);
            for n in t.normal {
                let dot: f64 = (0..3).map(|k| f64::from(n[k]) * mid[k]).sum();
                assert!(dot > -1e-6, "a normal points into the bale: {n:?} at {mid:?}");
                let l: f32 = n.iter().map(|v| v * v).sum::<f32>().sqrt();
                assert!((l - 1.).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn a_standing_round_bale_is_closed_round_and_its_size() {
        let b = round([0., 0., 0.6], Z, X, Y, 0.6, 1.2, 0.3);
        assert_eq!(b.side.len(), ROUND * 3 * 2);
        assert_eq!(b.end.len(), ROUND * 2);
        faces_out(&b.side, [0., 0., 0.6]);
        faces_out(&b.end, [0., 0., 0.6]);
        let all: Vec<P> = b.side.iter().chain(&b.end).flat_map(|t| t.pos).collect();
        let (lo, hi) =
            (all.iter().map(|p| p[2]).fold(f64::MAX, f64::min), all.iter().map(|p| p[2]).fold(f64::MIN, f64::max));
        assert!((lo - 0.).abs() < 1e-9 && (hi - 1.2).abs() < 1e-9, "{lo} {hi}");
        let reach = all.iter().map(|p| p[0].hypot(p[1])).fold(0., f64::max);
        assert!((0.58..0.64).contains(&reach), "{reach}");
    }

    #[test]
    fn a_lying_round_bale_sags_flat_on_the_ground() {
        let b = round([0., 0., 0.6], X, Y, Z, 0.6, 1.2, 0.);
        let low = b.side.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MAX, f64::min);
        assert!((low - (0.6 - 0.6 * SAG)).abs() < 1e-9, "{low}");
        let flat = b.side.iter().flat_map(|t| t.pos).filter(|p| (p[2] - low).abs() < 1e-9).count();
        assert!(flat > 12, "{flat} corners on the flat");
    }

    #[test]
    fn two_bales_are_not_twins() {
        let (a, b) = (round([0.; 3], Z, X, Y, 0.6, 1.2, 0.1), round([0.; 3], Z, X, Y, 0.6, 1.2, 0.7));
        assert_ne!(a.side[0].pos, b.side[0].pos);
    }

    #[test]
    fn a_square_bale_is_its_size_with_rounded_edges() {
        let b = square([0., 0., 10.], [1., 0.], [0., 1.], [1.2, 0.6], 0.9);
        faces_out(&b.side, [0., 0., 10.4]);
        faces_out(&b.end, [0., 0., 10.4]);
        let all: Vec<P> = b.side.iter().chain(&b.end).flat_map(|t| t.pos).collect();
        let span = |k: usize| {
            (all.iter().map(|p| p[k]).fold(f64::MAX, f64::min), all.iter().map(|p| p[k]).fold(f64::MIN, f64::max))
        };
        assert_eq!(span(0), (-1.2, 1.2));
        assert_eq!(span(1), (-0.6, 0.6));
        assert_eq!(span(2), (9.9, 10.9));
        // No corner at the full width and the full height at once.
        assert!(all.iter().all(|p| !(p[1].abs() > 0.59 && p[2] > 10.89)));
        assert_eq!(b.end.len(), 2 * 4);
    }
}
