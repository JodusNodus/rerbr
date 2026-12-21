/// Least-squares slope through the origin of `f` over `xs`.
pub fn slope(xs: &[f32], mut f: impl FnMut(f32) -> f32) -> f32 {
    let (sxy, sxx) = xs.iter().fold((0.0, 0.0), |(sxy, sxx), &x| (sxy + x * f(x), sxx + x * x));
    sxy / sxx
}

/// The grid's peak (value, at) of `f` over `xs`.
pub fn peak(xs: impl Iterator<Item = f32>, mut f: impl FnMut(f32) -> f32) -> (f32, f32) {
    xs.map(|x| (f(x), x)).fold((0.0, 0.0), |best, (y, x)| if y > best.0 { (y, x) } else { best })
}

/// `from` to `to` in steps of `step`.
pub fn grid(from: f32, to: f32, step: f32) -> impl Iterator<Item = f32> {
    let n = ((to - from) / step).round() as i32;
    (0..=n).map(move |k| from + k as f32 * step)
}
