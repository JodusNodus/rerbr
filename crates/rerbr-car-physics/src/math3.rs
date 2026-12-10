//! Small 3-vector and quaternion helpers over plain arrays (the crate keeps its own: `rbr-math` is the port's
//! bit-exact math, none of which this physics needs). Vectors are `[f32; 3]`; quaternions `[x, y, z, w]`, the
//! active rotation, as [`rerbr_car_contract::CarPose`] is. Matrices are row-major `m[row][col]`, `world = m·local`.

pub type V3 = [f32; 3];
pub type Quat = [f32; 4];
pub type Mat3 = [[f32; 3]; 3];

pub const ZERO: V3 = [0.0; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn neg(a: V3) -> V3 {
    [-a[0], -a[1], -a[2]]
}
pub fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
pub fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 {
        scale(a, 1.0 / l)
    } else {
        a
    }
}

/// `m·v` for a row-major matrix.
pub fn mul_v(m: &Mat3, v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}
/// `mᵀ·v`.
pub fn mul_t_v(m: &Mat3, v: V3) -> V3 {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
    ]
}
/// `a·b` for row-major matrices.
pub fn mul_m(a: &Mat3, b: &Mat3) -> Mat3 {
    std::array::from_fn(|r| std::array::from_fn(|c| a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c]))
}
pub fn transpose(m: &Mat3) -> Mat3 {
    std::array::from_fn(|r| std::array::from_fn(|c| m[c][r]))
}
/// The matrix with columns `x, y, z` (the images of the basis vectors).
pub fn from_columns(x: V3, y: V3, z: V3) -> Mat3 {
    [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]]
}

/// The rotation matrix of the active quaternion `q`.
pub fn mat_of(q: Quat) -> Mat3 {
    let [x, y, z, w] = q;
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

pub fn normalize(q: Quat) -> Quat {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l > 0.0 {
        [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// The quaternion of a rotation matrix (Shepperd's method, largest diagonal branch).
pub fn quat_of(m: &Mat3) -> Quat {
    let (m00, m01, m02) = (m[0][0], m[0][1], m[0][2]);
    let (m10, m11, m12) = (m[1][0], m[1][1], m[1][2]);
    let (m20, m21, m22) = (m[2][0], m[2][1], m[2][2]);
    let tr = m00 + m11 + m22;
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    normalize(q)
}

/// `a * b`: the rotation that applies `b` then `a`.
pub fn mul_q(a: Quat, b: Quat) -> Quat {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// The quaternion of the rotation by `angle` rad about the unit `axis`.
pub fn axis_angle(axis: V3, angle: f32) -> Quat {
    let (s, c) = (angle * 0.5).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

/// Rotate `v` by the quaternion `q`.
pub fn rotate(q: Quat, v: V3) -> V3 {
    mul_v(&mat_of(q), v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: V3, b: V3) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn quat_and_matrix_agree() {
        let q = axis_angle(norm([1.0, 2.0, 3.0]), 0.7);
        let back = quat_of(&mat_of(q));
        // Same rotation (sign may flip).
        let same = back.iter().zip(q).all(|(a, b)| (*a - b).abs() < 1e-5)
            || back.iter().zip(q).all(|(a, b)| (*a + b).abs() < 1e-5);
        assert!(same, "{back:?} against {q:?}");
        let v = [0.3, -1.0, 2.0];
        assert!(near(rotate(q, v), mul_v(&mat_of(back), v)));
    }

    #[test]
    fn a_quarter_turn_about_z() {
        let q = axis_angle([0.0, 0.0, 1.0], std::f32::consts::FRAC_PI_2);
        assert!(near(rotate(q, [1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));
        assert!(near(rotate(mul_q(q, q), [1.0, 0.0, 0.0]), [-1.0, 0.0, 0.0]));
    }
}
