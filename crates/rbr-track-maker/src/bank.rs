//! Banks painted into the near ground's photo. The summer photo, from above, shows a roadside bank as the pale grey-beige
//! of its bare shoulder and stubble (luminance 100 and a neutral cast on the first banks of TM_chevron); the renderer's
//! sun, nearly face-on to a tilted face, doubles it to frost. The video's open banks are dark green grass (44/57/30)
//! and its wooded ones dark brown leaf litter and earth.
//! Each pixel on a slope from [`SLOPE`].0 to [`SLOPE`].1 degrees goes by how steep it is towards a hue ([`GRASS`], and
//! [`SOIL`] under the woods' crowns, grown by [`GROW`]) times its own luminance, compressed softly towards [`LUMA`] (open)
//! or [`LUMA_WOOD`]: a dark pixel stays dark (a floor would lift the shade under trees to a pale slab) and the photo's
//! own mottle stays.
const SLOPE: (f64, f64) = (7., 20.);
const GRASS: [f32; 3] = [1.0, 0.96, 0.58];
/// Luminance (of 255) a bright pixel levels off at: `max * tanh(luma / max)`.
const LUMA_WOOD: f32 = 24.;
/// Under the woods the bank is a floor of leaf litter and fern, not the photo's canopy: its luminance (of 255) is
/// [`WOOD_LUMA`] times a three-scale noise (litter flecks 0.2 m, drifts 0.6 m, mounds 1.8 m, world-space so the tiles
/// agree) over [`WOOD_MOTTLE`], with fern and moss patches (5 m noise) of [`FERN`] hue where the litter is [`SOIL`], and
/// the photo's own shade adds a little. Open banks (pasture) keep the grass hue with a grass mottle of [`GRASS_MOTTLE`].
const WOOD_LUMA: f32 = 19.;
const WOOD_MOTTLE: (f32, f32) = (0.75, 1.25);
/// Soil and moss hues under the crowns (multiples of the luminance). The picture keeps only these smooth, low-frequency
/// colours (patches of 1.5 to 4 m): a bank is the top-down photo stretched along its slope, so any finer pattern smears,
/// and the vertical-plane photos of the detail layers (`bank_soil`, leaf litter) carry the rest.
const SOIL: [f32; 3] = [0.93, 0.9, 0.76];
const FERN: [f32; 3] = [0.86, 0.97, 0.5];
/// Moss is patches (5 m noise over this threshold), more on faces turned north (down-slope direction, -1 to 1) and under
/// the crowns, less on the sunny side: the threshold moves by [`MOSS_ASPECT`] and [`MOSS_SHADE`].
const MOSS_AT: f64 = 0.7;
const MOSS_ASPECT: f64 = 0.09;
const MOSS_SHADE: f64 = 0.04;
/// How much of the moss hue a patch takes at its fullest: the rest stays the soil's.
const MOSS_MAX: f32 = 0.85;
/// The bank's foot under the crowns: a band this wide (m) where roots, shade and litter pile up, taken to [`FOOT_LUMA`]
/// of the pixel's luminance in a [`FOOT_HUE`] brown.
const FOOT: f64 = 0.9;
const FOOT_LUMA: f32 = 0.55;
const FOOT_HUE: [f32; 3] = [1.0, 0.86, 0.5];
/// Slopes (degrees) a pixel is a bank at, and a foot pixel is flatter than.
const FOOT_STEEP: f64 = 16.;
const FOOT_FLAT: f64 = 10.;
const GRASS_MOTTLE: (f32, f32) = (0.7, 1.0);
const OPEN_LUMA: f32 = 22.;
const STRENGTH: f32 = 1.0;
/// Metres the crowns are taken wider for the banks: a cut's face lies under the edge of the trees on its top.
pub const GROW: f64 = 4.;

use crate::maths::smoothstep_unit_f32 as smooth;
use crate::rock::noise;

/// A steep face (its share from [`FACE`].0 to .1 degrees) lies under the woods where their crowns taken [`FACE_GROW`] m
/// wider cover it: a cut's face runs from the road up to the trees on its top, and its lower part, further than [`GROW`]
/// from them, drew as a slab of meadow grass below the litter (Chevron route 10.2 km left, 9.09 km left).
pub const FACE: (f64, f64) = (27., 37.);
pub const FACE_GROW: f64 = 12.;
/// A face's slope is also taken over this many metres down its fall line (`build`'s ground classes).
pub const FACE_SPAN: f64 = 3.;
/// The ground's class turns this many degrees before the picture and the grass do: at the rule's edge a triangle kept its
/// lawn where the grass had gone (flat green triangles on the face, Chevron route 10.22 km left); litter under grass is hidden.
pub const CLASS_LEAD: f64 = 6.;

/// The woods' weight of a point on a slope of `degrees`: `near` (the crowns' coverage as on flat ground) and, on a steep
/// face, at least `wide` (their coverage taken [`FACE_GROW`] wider).
pub fn on_face(near: f32, wide: f32, degrees: f64) -> f32 {
    near.max(wide * face_share(degrees))
}

/// How much of a slope of `degrees` is a face ([`FACE`].0 to .1 degrees, smooth).
pub fn face_share(degrees: f64) -> f32 {
    smooth((degrees - FACE.0) / (FACE.1 - FACE.0))
}

/// [`on_face`] over a picture: `near` and `wide` are the crowns' weights of its pixels, `slopes` from [`slopes`].
pub fn on_faces(near: Option<Vec<f32>>, wide: Option<&[f32]>, slopes: &[(f64, f64)]) -> Option<Vec<f32>> {
    let Some(wide) = wide else { return near };
    let mut wood = near.unwrap_or_else(|| vec![0.; wide.len()]);
    for ((k, &far), slope) in wood.iter_mut().zip(wide).zip(slopes) {
        *k = on_face(*k, far, slope.0);
    }
    Some(wood)
}

/// The slope of each pixel of the `w` pixel wide picture of `pixels` pixels, of the square `side` metres from `corner`
/// (east, north of its south-west corner; rows from the north): degrees (-1 for no ground) and how far the face looks
/// north (-1 to 1), from `ground` heights a metre either side.
pub fn slopes(
    w: u32,
    pixels: usize,
    corner: [f64; 2],
    side: f64,
    ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
) -> Vec<(f64, f64)> {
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
    let slope_at = |idx: usize| {
        let (x, y) = (
            corner[0] + ((idx as u32 % w) as f64 + 0.5) * per_pixel,
            top - ((idx as u32 / w) as f64 + 0.5) * per_pixel,
        );
        let (a, b, c, d) = (at(x - 1., y)?, at(x + 1., y)?, at(x, y - 1.)?, at(x, y + 1.)?);
        let g = (b - a).hypot(d - c);
        // The face looks down the slope: north when the ground falls towards +n.
        let north = if g > 1e-6 { (c - d) / g } else { 0. };
        Some(((g / 2.).atan().to_degrees(), north))
    };
    (0..pixels).map(|i| slope_at(i).unwrap_or((-1., 0.))).collect()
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
    let both = slopes(w, rgba.len() / 4, corner, side, ground);
    let slopes: Vec<f64> = both.iter().map(|b| b.0).collect();
    // Under the crowns, flat pixels within FOOT metres of a steep one are the bank's foot.
    let reach = (FOOT / per_pixel).ceil() as i64;
    let rows = (slopes.len() / w as usize) as i64;
    let foot = |idx: usize| -> f32 {
        let (px, py) = ((idx as u32 % w) as i64, (idx as u32 / w) as i64);
        if !(0. ..FOOT_FLAT).contains(&slopes[idx]) {
            return 0.;
        }
        let mut near = f64::INFINITY;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (qx, qy) = (px + dx, py + dy);
                if qx >= 0
                    && qy >= 0
                    && qx < i64::from(w)
                    && qy < rows
                    && slopes[(qy * i64::from(w) + qx) as usize] >= FOOT_STEEP
                {
                    near = near.min((dx as f64).hypot(dy as f64) * per_pixel);
                }
            }
        }
        1. - smooth(near / FOOT)
    };
    for (idx, p) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = (
            corner[0] + ((idx as u32 % w) as f64 + 0.5) * per_pixel,
            top - ((idx as u32 / w) as f64 + 0.5) * per_pixel,
        );
        let k = wood.map_or(0., |m| m[idx]);
        let slope = slopes[idx];
        if slope < 0. {
            continue;
        }
        if k > 0.05 {
            let f = foot(idx) * k;
            if f > 0. {
                let q = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
                let luma = 0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2];
                for i in 0..3 {
                    p[i] = (q[i] + (FOOT_HUE[i] * luma * FOOT_LUMA - q[i]) * f).round().clamp(0., 255.) as u8;
                }
            }
        }
        let weight = smooth((slope - SLOPE.0) / (SLOPE.1 - SLOPE.0)) * STRENGTH;
        if weight <= 0. {
            continue;
        }
        let q = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
        let top = OPEN_LUMA + (LUMA_WOOD - OPEN_LUMA) * k;
        // Smooth patches only (1.5 to 3 m): the picture is stretched along a steep face, so the photo's own luminance and
        // any finer noise smeared into streaks.
        let patch = 0.6 * noise(x, y, 3., 15) + 0.4 * noise(x, y, 1.5, 16);
        let patch = ((patch - 0.5) * 1.8 + 0.5).clamp(0., 1.);
        let at = MOSS_AT - MOSS_ASPECT * both[idx].1 - MOSS_SHADE * f64::from(k);
        let fern = smooth((f64::from(noise(x, y, 4., 14)) - at) / 0.15) * MOSS_MAX;
        let wood_luma = WOOD_LUMA * (WOOD_MOTTLE.0 + (WOOD_MOTTLE.1 - WOOD_MOTTLE.0) * patch);
        let open_luma = 0.85 * top * (GRASS_MOTTLE.0 + (GRASS_MOTTLE.1 - GRASS_MOTTLE.0) * patch);
        let luma = open_luma + (wood_luma - open_luma) * k;
        for i in 0..3 {
            let wood_hue = SOIL[i] + (FERN[i] - SOIL[i]) * fern;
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
        // Warm but near neutral in the picture: the renderer warms it (about x1.16 red, x.875 blue) into olive-brown,
        // and a redder picture read rust (I5).
        let warmth = mean(&wooded, 0) / mean(&wooded, 2);
        assert!((1.05..1.4).contains(&warmth), "{warmth} {:?}", &wooded[at..at + 3]);
        assert!(mean(&wooded, 1) < mean(&open, 1) + 14.);
        assert!(shade[at + 1] <= 26, "{}", shade[at + 1]);
    }

    #[test]
    fn a_steep_face_takes_the_wider_crowns_and_flat_ground_does_not() {
        assert_eq!(on_face(0.2, 1., 10.), 0.2);
        assert_eq!(on_face(0.2, 1., 40.), 1.);
        assert_eq!(on_face(0.9, 0.5, 40.), 0.9);
        assert_eq!((face_share(FACE.0), face_share(FACE.1)), (0., 1.));
        let ground = |e: f64, _: f64| Some((e - 20.).max(0.));
        let steep = slopes(40, 40 * 40, [0., 0.], 40., &ground);
        let wood = on_faces(None, Some(&[1.; 40 * 40]), &steep).unwrap();
        assert_eq!((wood[5], wood[30]), (0., 1.));
        assert_eq!(on_faces(Some(vec![0.5; 4]), None, &steep[..4]), Some(vec![0.5; 4]));
    }
}
