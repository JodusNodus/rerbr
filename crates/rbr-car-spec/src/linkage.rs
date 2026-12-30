//! Linear systems shared by the solvers for the car’s suspension hardpoints.

/// The solution of the linear equations `rows`, each its coefficients and then its right side (Gaussian elimination with
/// pivoting). `None` where they do not fix it.
pub fn eliminate<const N: usize, const M: usize>(rows: &mut [[f64; M]; N]) -> Option<[f64; N]> {
    assert_eq!(M, N + 1);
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
