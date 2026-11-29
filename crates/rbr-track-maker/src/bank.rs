//! Banks painted into the near ground's photo. The summer photo, from above, shows a roadside bank as the pale grey-beige
//! of its bare shoulder and stubble (luminance 100 and a neutral cast on the first banks of TM_chevron); the renderer's
//! sun, nearly face-on to a tilted face, doubles it to frost. The video's open banks are dark green grass (44/57/30)
//! and its wooded ones dark brown leaf litter and earth.
//! Each pixel on a slope from [`SLOPE`].0 to [`SLOPE`].1 degrees goes by how steep it is towards a hue ([`GRASS`], and
//! [`EARTH`] under the woods' crowns, grown by [`GROW`]) times its own luminance, compressed softly towards [`LUMA`] (open)
//! or [`LUMA_WOOD`]: a dark pixel stays dark (a floor would lift the shade under trees to a pale slab) and the photo's
//! own mottle stays.
const SLOPE: (f64, f64) = (7., 20.);
const GRASS: [f32; 3] = [1.0, 0.96, 0.58];
const EARTH: [f32; 3] = [1.0, 0.95, 0.35];
/// Luminance (of 255) a bright pixel levels off at: `max * tanh(luma / max)`, never below [`FLOOR`].
const LUMA_WOOD: f32 = 24.;
const FLOOR: f32 = 6.;
/// Under the woods the bank is a floor of leaf litter and fern, not the photo's canopy: its luminance (of 255) is
/// [`WOOD_LUMA`] times a three-scale noise (litter flecks 0.2 m, drifts 0.6 m, mounds 1.8 m, world-space so the tiles
/// agree) over [`WOOD_MOTTLE`], with fern and moss patches (5 m noise) of [`FERN`] hue where the litter is [`EARTH`], and
/// the photo's own shade adds a little. Open banks (pasture) keep the grass hue with a grass mottle of [`GRASS_MOTTLE`].
const WOOD_LUMA: f32 = 14.;
const WOOD_MOTTLE: (f32, f32) = (0.35, 1.6);
const FERN: [f32; 3] = [0.9, 1.03, 0.45];
const GRASS_MOTTLE: (f32, f32) = (0.6, 1.0);
const OPEN_LUMA: f32 = 13.;
const STRENGTH: f32 = 1.0;
/// Metres the crowns are taken wider for the banks: a cut's face lies under the edge of the trees on its top.
pub const GROW: f64 = 4.;

use crate::rock::noise;

fn smooth(t: f64) -> f32 {
    let t = t.clamp(0., 1.) as f32;
    t * t * (3. - 2. * t)
}

/// Paints the banks into the `w` pixel wide picture of the square `side` metres from `corner` (east, north of its south-west
/// corner; rows from the north), the slope from `ground` heights a metre either side of each pixel; `wood` is the crowns'
/// coverage of each pixel (0 to 1).
pub fn paint(
    rgba: &mut [u8],
    w: u32,
    corner: [f64; 2],
    side: f64,
    ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    wood: Option<&[f32]>,
) {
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
    for (idx, p) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = (
            corner[0] + ((idx as u32 % w) as f64 + 0.5) * per_pixel,
            top - ((idx as u32 / w) as f64 + 0.5) * per_pixel,
        );
        let (Some(a), Some(b), Some(c), Some(d)) = (at(x - 1., y), at(x + 1., y), at(x, y - 1.), at(x, y + 1.)) else {
            continue;
        };
        let slope = ((b - a).hypot(d - c) / 2.).atan().to_degrees();
        let weight = smooth((slope - SLOPE.0) / (SLOPE.1 - SLOPE.0)) * STRENGTH;
        if weight <= 0. {
            continue;
        }
        let q = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
        let k = wood.map_or(0., |m| m[idx]);
        let luma = 0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2];
        let top = OPEN_LUMA + (LUMA_WOOD - OPEN_LUMA) * k;
        let luma = (top * (luma / top).tanh()).max(FLOOR);
        // Mottle: the photo's luminance (compressed to 0..1 of `top`) a little, the world noise mostly.
        let t = 0.3 * noise(x, y, 1.8, 11) + 0.4 * noise(x, y, 0.6, 12) + 0.3 * noise(x, y, 0.2, 13);
        let t = ((t - 0.5) * 2.2 + 0.5).clamp(0., 1.);
        let fern = smooth(f64::from(noise(x, y, 5., 14) - 0.45) / 0.2);
        let wood_luma = WOOD_LUMA * (WOOD_MOTTLE.0 + (WOOD_MOTTLE.1 - WOOD_MOTTLE.0) * t) * (0.75 + 0.25 * luma / top);
        let open_luma = luma * (GRASS_MOTTLE.0 + (GRASS_MOTTLE.1 - GRASS_MOTTLE.0) * t);
        let luma = open_luma + (wood_luma - open_luma) * k;
        for i in 0..3 {
            let wood_hue = EARTH[i] + (FERN[i] - EARTH[i]) * fern;
            let hue = GRASS[i] + (wood_hue - GRASS[i]) * k;
            p[i] = (q[i] + (hue * luma - q[i]) * weight).round().clamp(0., 255.) as u8;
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
        paint(&mut rgba, 40, [0., 0.], 40., &ground, None);
        assert_eq!(rgba[5 * 4], 200);
        assert!(rgba[30 * 4 + 1] < 100, "{}", rgba[30 * 4 + 1]);
    }

    #[test]
    fn under_trees_a_bank_goes_brown_and_a_dark_pixel_stays_dark() {
        let ground = |e: f64, _: f64| Some((e - 20.).max(0.));
        let mut open = [200u8, 200, 200, 255].repeat(40 * 40);
        let mut wooded = open.clone();
        let mut shade = [10u8, 10, 10, 255].repeat(40 * 40);
        paint(&mut open, 40, [0., 0.], 40., &ground, None);
        paint(&mut wooded, 40, [0., 0.], 40., &ground, Some(&[1.; 40 * 40]));
        paint(&mut shade, 40, [0., 0.], 40., &ground, Some(&[1.; 40 * 40]));
        let at = 30 * 4;
        assert!(open[at + 1] > open[at + 2], "{:?}", &open[at..at + 3]);
        // Litter is warm on the whole (fern patches may run green); the open bank (13) is now about as dark as the wooded one.
        let mean = |px: &[u8], c: usize| (30..38).map(|e| f32::from(px[e * 4 + c])).sum::<f32>() / 8.;
        assert!(mean(&wooded, 0) > 1.7 * mean(&wooded, 2), "{:?}", &wooded[at..at + 3]);
        assert!(mean(&wooded, 1) < mean(&open, 1) + 8.);
        assert!(shade[at + 1] <= 26, "{}", shade[at + 1]);
    }
}
