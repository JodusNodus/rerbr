//! Small numeric helpers the modules share.

/// The smoothstep of `x` between `a` (0) and `b` (1), clamped.
pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The smoothstep of `t` from 0 to 1, the arithmetic done in `f32` after the clamp.
pub fn smoothstep_unit_f32(t: f64) -> f32 {
    let t = t.clamp(0., 1.) as f32;
    t * t * (3. - 2. * t)
}

/// The `q` quantile (0..1, nearest rank) of `values`, which it sorts; panics when empty.
pub fn quantile(values: &mut [f64], q: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    values[((values.len() - 1) as f64 * q).round() as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothstep_runs_from_zero_to_one_and_the_median_is_the_middle() {
        assert_eq!((smoothstep(1., 3., 0.), smoothstep(1., 3., 2.), smoothstep(1., 3., 9.)), (0., 0.5, 1.));
        assert_eq!(smoothstep_unit_f32(0.5), 0.5);
        assert_eq!(quantile(&mut [3., 1., 2., 5.], 0.5), 3.);
        assert_eq!(quantile(&mut [3., 1., 2.], 1.), 3.);
    }
}
