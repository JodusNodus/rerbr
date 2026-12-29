//! The game's axes to the stage's. Unreal's world is left handed, x forward, y right, z up, in centimetres; the stage's
//! (`rbr_btb_writer::geometry`) is right handed, z up, in metres: y is mirrored. The baked collision is in the game's
//! physics axes: x, height, y, in metres.

/// A transform of row vectors: the last row is the translation.
pub type Matrix = [[f64; 4]; 4];

pub const IDENTITY: Matrix = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];

/// A point of the game's world in the stage's.
pub fn world(p: [f64; 3]) -> [f64; 3] {
    [p[0] / 100., -p[1] / 100., p[2] / 100.]
}

/// A direction of the game's world in the stage's.
pub fn direction(d: [f64; 3]) -> [f32; 3] {
    [d[0] as f32, -d[1] as f32, d[2] as f32]
}

/// A point of the baked collision in the stage's world.
pub fn collision(p: [f32; 3]) -> [f64; 3] {
    [p[0].into(), -f64::from(p[2]), p[1].into()]
}

/// `a` then `b`.
pub fn then(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}

pub fn point(m: &Matrix, p: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|k| p[0] * m[0][k] + p[1] * m[1][k] + p[2] * m[2][k] + m[3][k])
}

/// A direction turned (and scaled) by `m`, without its translation.
pub fn turn(m: &Matrix, d: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|k| d[0] * m[0][k] + d[1] * m[1][k] + d[2] * m[2][k])
}

/// The volume `m` scales by; negative where it mirrors.
pub fn determinant(m: &Matrix) -> f64 {
    let [a, b, c, _] = m;
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
}

/// The largest of the scales `m` applies along its axes.
pub fn scale(m: &Matrix) -> f64 {
    m[..3].iter().map(|r| (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt()).fold(0., f64::max)
}

/// A component's transform: its scale, then its rotation (pitch, yaw, roll in degrees), then its location.
pub fn transform(location: [f64; 3], rotation: [f64; 3], scale: [f64; 3]) -> Matrix {
    let [(sp, cp), (sy, cy), (sr, cr)] = rotation.map(|d| d.to_radians().sin_cos());
    let rows = [
        [cp * cy, cp * sy, sp],
        [sr * sp * cy - cr * sy, sr * sp * sy + cr * cy, -sr * cp],
        [-(cr * sp * cy + sr * sy), cy * sr - cr * sp * sy, cr * cp],
    ];
    let row = |i: usize| [rows[i][0] * scale[i], rows[i][1] * scale[i], rows[i][2] * scale[i], 0.];
    [row(0), row(1), row(2), [location[0], location[1], location[2], 1.]]
}

/// The transform of a rotation given as a quaternion (`x, y, z, w`).
pub fn quaternion(q: [f64; 4], location: [f64; 3], scale: [f64; 3]) -> Matrix {
    let [x, y, z, w] = q;
    let rows = [
        [1. - 2. * (y * y + z * z), 2. * (x * y + z * w), 2. * (x * z - y * w)],
        [2. * (x * y - z * w), 1. - 2. * (x * x + z * z), 2. * (y * z + x * w)],
        [2. * (x * z + y * w), 2. * (y * z - x * w), 1. - 2. * (x * x + y * y)],
    ];
    let row = |i: usize| [rows[i][0] * scale[i], rows[i][1] * scale[i], rows[i][2] * scale[i], 0.];
    [row(0), row(1), row(2), [location[0], location[1], location[2], 1.]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_yaw_turns_x_towards_y_in_both_forms() {
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9);
        let turned = transform([10., 0., 0.], [0., 90., 0.], [2., 1., 1.]);
        assert!(near(point(&turned, [1., 0., 0.]), [10., 2., 0.]), "{turned:?}");
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let turned = quaternion([0., 0., half, half], [10., 0., 0.], [2., 1., 1.]);
        assert!(near(point(&turned, [1., 0., 0.]), [10., 2., 0.]), "{turned:?}");
    }
}
