//! Banks painted into the near ground's photo. The summer photo, from above, shows a roadside bank as the pale grey-beige
//! of its bare shoulder and stubble (luminance 100 and a neutral cast on the first banks of TM_chevron); the renderer's
//! sun, nearly face-on to a tilted face, doubles it to frost. The video's banks are dark grass and earth (44/57/30).
//! Each pixel on a slope from [`SLOPE`].0 to [`SLOPE`].1 degrees goes towards [`GRASS`] times its own luminance, held
//! within [`LUMA`] (of 255), by how steep it is.
const SLOPE: (f64, f64) = (7., 20.);
const GRASS: [f32; 3] = [0.9, 1.0, 0.6];
const LUMA: (f32, f32) = (34., 58.);
const STRENGTH: f32 = 0.9;

fn smooth(t: f64) -> f32 {
    let t = t.clamp(0., 1.) as f32;
    t * t * (3. - 2. * t)
}

/// Paints the banks into the `w` pixel wide picture of the square `side` metres from `corner` (east, north of its south-west
/// corner; rows from the north), the slope from `ground` heights a metre either side of each pixel.
pub fn paint(rgba: &mut [u8], w: u32, corner: [f64; 2], side: f64, ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync)) {
    let per_pixel = side / f64::from(w);
    let top = corner[1] + side;
    // Heights on a 1 m lattice, one metre of margin.
    let n = side.ceil() as i64 + 3;
    let lattice: Vec<Option<f64>> = (0..n * n)
        .map(|k| ground(corner[0].floor() + (k % n - 1) as f64, corner[1].floor() + (k / n - 1) as f64))
        .collect();
    let at = |x: f64, y: f64| {
        let (i, j) = ((x.floor() - corner[0].floor()) as i64 + 1, (y.floor() - corner[1].floor()) as i64 + 1);
        if (0..n).contains(&i) && (0..n).contains(&j) {
            lattice[(j * n + i) as usize]
        } else {
            None
        }
    };
    for (k, p) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) =
            (corner[0] + ((k as u32 % w) as f64 + 0.5) * per_pixel, top - ((k as u32 / w) as f64 + 0.5) * per_pixel);
        let (Some(a), Some(b), Some(c), Some(d)) = (at(x - 1., y), at(x + 1., y), at(x, y - 1.), at(x, y + 1.)) else {
            continue;
        };
        let slope = ((b - a).hypot(d - c) / 2.).atan().to_degrees();
        let weight = smooth((slope - SLOPE.0) / (SLOPE.1 - SLOPE.0)) * STRENGTH;
        if weight <= 0. {
            continue;
        }
        let q = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
        let luma = (0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2]).clamp(LUMA.0, LUMA.1);
        for i in 0..3 {
            p[i] = (q[i] + (GRASS[i] * luma - q[i]) * weight).round().clamp(0., 255.) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steep_bank_goes_dark_and_flat_ground_stays() {
        // A 1 m pixel picture of 40 m: flat for e < 20, then a 45 degree rise.
        let ground = |e: f64, _: f64| Some((e - 20.).max(0.));
        let mut rgba = [200u8, 200, 200, 255].repeat(40 * 40);
        paint(&mut rgba, 40, [0., 0.], 40., &ground);
        assert_eq!(rgba[5 * 4], 200);
        assert!(rgba[30 * 4 + 1] < 100, "{}", rgba[30 * 4 + 1]);
    }
}
