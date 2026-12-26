//! The car's own linkage solved as rigid bodies, the reference [`crate::geometry`] is measured against. The upright is a
//! rigid body held by the lower arm (its ball joint at fixed distances from the arm's two pivots), the strut (its axis
//! through the top mount) or the upper arm (the same as the lower), and the steering rod (the outer point at a fixed
//! distance from the rack's end); the wheel centre's height picks the position along the one remaining degree of freedom.
//! Newton's method on the body's translation and rotation, numeric Jacobian. A wheel fixed to one arm (a swing axle, a
//! trailing arm) turns with it about the arm's hinge, in closed form.

use crate::geometry::V3;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Rodrigues' rotation of `v` by the rotation vector `r`.
fn rotate(r: V3, v: V3) -> V3 {
    let th = dot(r, r).sqrt();
    if th < 1e-14 {
        return [
            v[0] + (r[1] * v[2] - r[2] * v[1]),
            v[1] + (r[2] * v[0] - r[0] * v[2]),
            v[2] + (r[0] * v[1] - r[1] * v[0]),
        ];
    }
    let k = [r[0] / th, r[1] / th, r[2] / th];
    let (s, c) = libm::sincos(th);
    let kv = cross(k, v);
    let kd = dot(k, v) * (1.0 - c);
    [v[0] * c + kv[0] * s + k[0] * kd, v[1] * c + kv[1] * s + k[1] * kd, v[2] * c + kv[2] * s + k[2] * kd]
}

/// The points of an axle at rest, in one frame (the vehicle frame). With neither an upper arm nor a strut the wheel is
/// fixed to the lower arm.
#[derive(Clone, Debug)]
pub struct Rest {
    pub lower_pivots: [V3; 2],
    pub lower_joint: V3,
    /// The upper arm (a double wishbone): its pivots and ball joint.
    pub upper: Option<([V3; 2], V3)>,
    /// A strut: its top mount and two points of its axis on the upright.
    pub strut: Option<(V3, [V3; 2])>,
    pub rack_end: V3,
    pub rod_outer: V3,
    /// The steering rod's length.
    pub rod_length: f64,
    pub wheel_centre: V3,
    /// The wheel's axle (a unit vector) at rest.
    pub axle: V3,
}

/// Where the upright and all that is fixed to it went from rest.
struct Motion {
    /// The wheel centre at rest and now.
    from: V3,
    to: V3,
    /// The rotation vector.
    turn: V3,
}

impl Motion {
    fn point(&self, p: V3) -> V3 {
        let r = rotate(self.turn, sub(p, self.from));
        [self.to[0] + r[0], self.to[1] + r[1], self.to[2] + r[2]]
    }
}

/// The axle with the wheel centre `dz` above where `rest` has it, as the rest of the same linkage. `None` if the solve
/// fails.
pub fn moved(rest: &Rest, dz: f64) -> Option<Rest> {
    let m = motion(rest, dz)?;
    Some(Rest {
        lower_joint: m.point(rest.lower_joint),
        upper: rest.upper.map(|(pivots, joint)| (pivots, m.point(joint))),
        strut: rest.strut.map(|(top, axis)| (top, axis.map(|p| m.point(p)))),
        rod_outer: m.point(rest.rod_outer),
        wheel_centre: m.to,
        axle: rotate(m.turn, rest.axle),
        ..rest.clone()
    })
}

/// The wheel centre and axle with the wheel centre `dz` above its rest height, `None` if the solve fails.
pub fn solve(rest: &Rest, dz: f64) -> Option<(V3, V3)> {
    motion(rest, dz).map(|m| (m.to, rotate(m.turn, rest.axle)))
}

/// [`motion`] of a wheel fixed to the lower arm: both turn about the line through the arm's pivots, by the smallest angle
/// that lifts the wheel centre by `dz`.
fn on_the_arm(rest: &Rest, dz: f64) -> Option<Motion> {
    let [a, b] = rest.lower_pivots;
    let line = sub(b, a);
    let axis = line.map(|x| x / dot(line, line).sqrt());
    let d = sub(rest.wheel_centre, a);
    // The centre's height over the hinge: `level cos t + rise sin t = reach cos(t - phase)`.
    let (level, rise) = (d[2] - axis[2] * dot(d, axis), cross(axis, d)[2]);
    let (reach, phase) = (libm::hypot(level, rise), libm::atan2(rise, level));
    let height = (level + dz) / reach;
    if height.is_nan() || height.abs() > 1.0 {
        return None;
    }
    let turn = axis.map(|x| x * (phase - libm::acos(height).copysign(phase)));
    let centre = rotate(turn, d);
    Some(Motion { from: rest.wheel_centre, to: [a[0] + centre[0], a[1] + centre[1], a[2] + centre[2]], turn })
}

/// The solution of the linear equations `rows`, each its coefficients and then its right side (Gaussian elimination with
/// pivoting). `None` where they do not fix it.
pub(crate) fn eliminate<const N: usize, const M: usize>(rows: &mut [[f64; M]; N]) -> Option<[f64; N]> {
    for c in 0..N {
        let p = (c..N).max_by(|&a, &b| rows[a][c].abs().total_cmp(&rows[b][c].abs()))?;
        if rows[p][c].abs() < 1e-12 {
            return None;
        }
        rows.swap(c, p);
        for r in 0..N {
            if r != c {
                let k = rows[r][c] / rows[c][c];
                let pivot_row = rows[c];
                for (x, p) in rows[r].iter_mut().zip(pivot_row).skip(c) {
                    *x -= k * p;
                }
            }
        }
    }
    Some(std::array::from_fn(|c| rows[c][N] / rows[c][c]))
}

/// The upright's motion from rest to the wheel centre `dz` above its rest height, `None` if the solve fails.
fn motion(rest: &Rest, dz: f64) -> Option<Motion> {
    if rest.upper.is_none() && rest.strut.is_none() {
        return on_the_arm(rest, dz);
    }
    let c0 = rest.wheel_centre;
    let place = |q: &[f64; 6], p: V3| {
        let r = rotate([q[3], q[4], q[5]], sub(p, c0));
        [c0[0] + q[0] + r[0], c0[1] + q[1] + r[1], c0[2] + q[2] + r[2]]
    };
    let dist = |a: V3, b: V3| dot(sub(a, b), sub(a, b)).sqrt();
    // The two directions across the strut's axis, fixed in the upright.
    let strut_dirs = rest.strut.map(|(_, [a, b])| {
        let d = sub(b, a);
        let d = [d[0] / dot(d, d).sqrt(), d[1] / dot(d, d).sqrt(), d[2] / dot(d, d).sqrt()];
        let n1 = cross(d, [0.0, 1.0, 0.0]);
        let n1 = [n1[0] / dot(n1, n1).sqrt(), n1[1] / dot(n1, n1).sqrt(), n1[2] / dot(n1, n1).sqrt()];
        (n1, cross(d, n1))
    });
    let resid = |q: &[f64; 6]| -> [f64; 6] {
        let mut f = [0.0; 6];
        let t = place(q, rest.lower_joint);
        for (f, pivot) in f.iter_mut().zip(rest.lower_pivots) {
            *f = dist(t, pivot) - dist(rest.lower_joint, pivot);
        }
        if let (Some((top, pts)), Some((n1, n2))) = (rest.strut, strut_dirs) {
            let base = place(q, pts[0]);
            let o = place(q, [pts[0][0] + n1[0], pts[0][1] + n1[1], pts[0][2] + n1[2]]);
            let o2 = place(q, [pts[0][0] + n2[0], pts[0][1] + n2[1], pts[0][2] + n2[2]]);
            f[2] = dot(sub(top, base), sub(o, base));
            f[3] = dot(sub(top, base), sub(o2, base));
        } else if let Some((piv, joint)) = rest.upper {
            let u = place(q, joint);
            for i in 0..2 {
                f[2 + i] = dist(u, piv[i]) - dist(joint, piv[i]);
            }
        }
        f[4] = dist(place(q, rest.rod_outer), rest.rack_end) - rest.rod_length;
        f[5] = place(q, c0)[2] - (c0[2] + dz);
        f
    };
    let mut q = [0.0, 0.0, dz, 0.0, 0.0, 0.0];
    for _ in 0..60 {
        let f = resid(&q);
        if f.iter().all(|x| x.abs() < 1e-12) {
            break;
        }
        let mut j = [[0.0; 7]; 6];
        for c in 0..6 {
            let mut qp = q;
            qp[c] += 1e-7;
            let fp = resid(&qp);
            for r in 0..6 {
                j[r][c] = (fp[r] - f[r]) / 1e-7;
            }
        }
        for r in 0..6 {
            j[r][6] = -f[r];
        }
        let step = eliminate(&mut j)?;
        for (q, d) in q.iter_mut().zip(step) {
            *q += d;
        }
    }
    if !resid(&q).iter().all(|x| x.abs() < 1e-9) {
        return None;
    }
    Some(Motion { from: c0, to: place(&q, c0), turn: [q[3], q[4], q[5]] })
}
