//! Where a placed model stands: the one rule the editor's preview and the build's bake share, so what is
//! placed is what the stage gets. Heights are not stored in the edits: the ground under a box is the mean of its
//! centre and its four corners, and the model stands a little sunk ([`SINK`]) so on a slope its high side settles
//! instead of hovering.

/// The prop-frame axes of a yaw: `(right, forward)` in east, north.
pub fn axes(yaw: f64) -> ([f64; 2], [f64; 2]) {
    let a = yaw.to_radians();
    ([a.cos(), -a.sin()], [a.sin(), a.cos()])
}

/// The box's corners on the ground at `(e, n)`, `scale` times the model's size.
pub fn corners(size: [f64; 3], e: f64, n: f64, yaw: f64, scale: f64) -> [[f64; 2]; 4] {
    let (r, f) = axes(yaw);
    let (hx, hy) = (size[0] * scale / 2., size[1] * scale / 2.);
    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
        .map(|(sx, sy)| [e + r[0] * hx * sx + f[0] * hy * sy, n + r[1] * hx * sx + f[1] * hy * sy])
}

/// How far under the mean ground a model stands, metres: on a slope the wheels of a car sink a little into the high
/// side and hover over the low one by about as much (the lowest corner alone buries the high side).
pub const SINK: f64 = 0.05;

/// The height a model stands at: the mean ground under its box's corners and centre, less [`SINK`]. `None` where the
/// ground is missing under any of the five probes.
pub fn footing(
    size: [f64; 3],
    e: f64,
    n: f64,
    yaw: f64,
    scale: f64,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
) -> Option<f64> {
    let mut sum = ground(e, n)?;
    for c in corners(size, e, n, yaw, scale) {
        sum += ground(c[0], c[1])?;
    }
    Some(sum / 5. - SINK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_foot_rests_on_the_mean_ground_less_the_sink() {
        // Flat ground at 50: the foot is 5 cm under.
        let flat = |_: f64, _: f64| Some(50.0);
        assert_eq!(footing([2.0, 2.0, 1.0], 100.0, 200.0, 30.0, 1.0, &flat), Some(49.95));
        // Corners at e = 99 and 101, the ground 49.9 and 50.1: the mean 50, less the sink.
        let slope = |e: f64, _: f64| Some(49.9 + (e - 99.0) * 0.1);
        let z = footing([2.0, 2.0, 1.0], 100.0, 200.0, 0.0, 1.0, &slope).unwrap();
        assert!((z - 49.95).abs() < 1e-9, "{z}");
        // A missing probe under any corner is no footing.
        let hole = |e: f64, _: f64| (e < 100.5).then_some(50.0);
        assert_eq!(footing([2.0, 2.0, 1.0], 100.0, 200.0, 0.0, 1.0, &hole), None);
    }
}
