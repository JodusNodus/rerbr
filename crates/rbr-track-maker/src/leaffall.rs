//! Fallen leaves painted into the near ground's photo along the road's edges under woods. In November the video's wooded
//! stretches (route 7.5-13.5 km) have a carpet of orange-brown and copper leaves on the verges and banks, bright against the
//! dark road. The summer photo shows the canopy, and [`crate::litter`] and [`crate::bank`] make the floor a dull, even brown.
//! Here, from [`NEAR`] inside the paved edge to [`REACH`] outside it, wherever the woods' crowns reach (`wood`, the weights of
//! [`crate::litter::Crowns::weights`]), mottled patches of leaves are laid over it: world-space noise (so tiles agree) picks
//! the patches, their coverage falls with the distance from the edge, and each leaf gets a copper or brown colour at its own
//! luminance. Drawn photo only.
use crate::verge::Station;

/// Metres inside the paved edge the leaves start (a few drift onto the asphalt's fade) and outside it where they stop.
const NEAR: f64 = 0.3;
const REACH: f64 = 9.;
/// Distance (m) from the edge to which the coverage is full, then fading to nothing at [`REACH`].
const FULL: f64 = 3.;
/// Largest share of the ground the leaves cover.
const COVER: f64 = 0.5;
/// The verge strip beside the asphalt (the first [`STRIP`] metres, fading over the next) is leaf-covered to this share:
/// the photo shows it as bright grass-green, the video's wooded verges as leaves.
const STRIP_COVER: f64 = 0.55;
const STRIP: f64 = 0.8;
/// Luminance (of 255) of a leaf in the photo and the spread of the mottle around it.
const LUMA: f32 = 30.;
const SPREAD: f32 = 0.45;
/// Leaf colours as multiples of the luminance: copper, brown. The first cut (1.5/0.95/0.2, 1.3/0.9/0.3 at cover 0.8) read as
/// uniform orange-red clay on the banks in compare-13; the video's carpet is R/G about 1.3, B/G 0.55, patchy.
const COPPER: [f32; 3] = [1.2, 0.93, 0.55];
const BROWN: [f32; 3] = [1.02, 0.9, 0.62];
/// The strip and the drifts only lie under a real wood: the crowns' weight is passed through this ramp, so the soft
/// edge of a lone tree's or a village row's crown (weight under the first, a verge in the open) leaves none.
const WOOD: (f64, f64) = (0.45, 0.9);

fn hash(mut x: u64) -> f64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ceb9fe1a85ec53);
    x ^= x >> 33;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Value noise (0..1) at world metres `(e, n)` scaled by `freq` per metre.
pub(crate) fn noise(seed: u64, e: f64, n: f64, freq: f64) -> f64 {
    let (x, y) = (e * freq, n * freq);
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (sx, sy) = (fx * fx * (3. - 2. * fx), fy * fy * (3. - 2. * fy));
    let at = |dx: i64, dy: i64| {
        hash(
            seed ^ ((ix as i64 + dx) as u64).wrapping_mul(0x9e3779b97f4a7c15)
                ^ ((iy as i64 + dy) as u64).wrapping_mul(0xd1b54a32d192ed03),
        )
    };
    let (a, b) = (at(0, 0) * (1. - sx) + at(1, 0) * sx, at(0, 1) * (1. - sx) + at(1, 1) * sx);
    a * (1. - sy) + b * sy
}

/// The share of the ground the leaves cover `d` metres outside the paved edge (negative: inside it).
fn cover(d: f64) -> f64 {
    let fade = ((REACH - d) / (REACH - FULL)).clamp(0., 1.);
    let inside = ((d + NEAR) / (NEAR + 0.3)).clamp(0., 1.);
    let strip = STRIP_COVER * (1. - ((d - STRIP) / 1.2).clamp(0., 1.));
    (COVER * fade * fade * (3. - 2. * fade)).max(strip) * (0.5 + 0.5 * inside)
}

/// Slopes (degrees) over which the leaves give way to the bank paint: on a steep face the top-down picture is stretched
/// along the slope, so the leaves' crisp patches would smear into streaks ([`crate::bank`] paints a smooth soil and moss
/// there, the detail layers carry the leaves).
const BANK: (f64, f64) = (10., 24.);

/// Paints the leaves into the `w` x `h` picture of the square `side` metres from `corner` (rows from the north).
#[allow(clippy::too_many_arguments)]
pub fn paint(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    corner: [f64; 2],
    side: f64,
    stations: &[Station],
    wood: Option<&[f32]>,
    ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
) {
    let Some(wood) = wood else { return };
    let per_pixel = side / f64::from(w);
    let top = corner[1] + side;
    let reach = REACH + 12.;
    // The distance of each pixel to the nearest paved edge (metres outside it), where one reaches.
    let mut dist = vec![f32::INFINITY; (w * h) as usize];
    for st in stations {
        let c = st.centre;
        if c[0] < corner[0] - reach || c[0] > corner[0] + side + reach || c[1] < corner[1] - reach || c[1] > top + reach
        {
            continue;
        }
        for (sign, extent, _) in [(1., st.left, st.paint[0]), (-1., st.right, st.paint[1])].into_iter().filter(|e| e.2)
        {
            let mut d = -NEAR;
            while d <= REACH {
                let off = sign * (extent + d);
                let (e, n) = (c[0] + st.normal[0] * off, c[1] + st.normal[1] * off);
                let (x, y) = ((e - corner[0]) / per_pixel, (top - n) / per_pixel);
                for (dx, dy) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
                    let (px, py) = ((x + dx - 0.5).floor(), (y + dy - 0.5).floor());
                    if px >= 0. && py >= 0. && px < f64::from(w) && py < f64::from(h) {
                        let at = (py as u32 * w + px as u32) as usize;
                        dist[at] = dist[at].min(d as f32);
                    }
                }
                d += per_pixel * 0.5;
            }
        }
    }
    for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
        let (d, wd) = (f64::from(dist[i]), f64::from(wood[i]));
        if !d.is_finite() || wd <= 0. {
            continue;
        }
        let (px, py) = (i as u32 % w, i as u32 / w);
        let (e, n) = (corner[0] + (f64::from(px) + 0.5) * per_pixel, top - (f64::from(py) + 0.5) * per_pixel);
        // Patches (a few metres), leaf drifts (about a metre), single leaves (10 cm).
        let m = 0.45 * noise(1, e, n, 0.35) + 0.35 * noise(2, e, n, 1.3) + 0.2 * noise(3, e, n, 7.);
        let slope = match (ground(e + 1., n), ground(e - 1., n), ground(e, n + 1.), ground(e, n - 1.)) {
            (Some(a), Some(b), Some(c), Some(d)) => ((a - b).hypot(c - d) / 2.).atan().to_degrees(),
            _ => 0.,
        };
        let on_bank = ((slope - BANK.0) / (BANK.1 - BANK.0)).clamp(0., 1.);
        let wd = ((wd - WOOD.0) / (WOOD.1 - WOOD.0)).clamp(0., 1.);
        let share = cover(d) * wd * (1. - on_bank * on_bank * (3. - 2. * on_bank));
        // Leaves where the mottle is above its threshold; the threshold rises as the coverage falls.
        let k = ((m - (1. - share)) / 0.08 + 0.5).clamp(0., 1.) as f32;
        if k <= 0. {
            continue;
        }
        let spec = noise(4, e, n, 11.) as f32;
        let tone = noise(5, e, n, 2.2);
        let luma = LUMA * (1. + SPREAD * (2. * spec - 1.)) * (0.85 + 0.3 * noise(6, e, n, 0.8) as f32);
        let hue: [f32; 3] = std::array::from_fn(|c| BROWN[c] + (COPPER[c] - BROWN[c]) * tone as f32);
        for c in 0..3 {
            p[c] = (f32::from(p[c]) + (hue[c] * luma - f32::from(p[c])) * k * 0.92).round().clamp(0., 255.) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_btb_writer::road::Line;

    #[test]
    fn leaves_lie_beside_the_edge_under_woods_mottled_and_not_beyond_or_in_the_open() {
        let road = Line::new(vec![[-20., 50., 0.], [120., 50., 0.]], vec![6., 6.]);
        let shift = Line::new(vec![[-20., 50., 0.], [120., 50., 0.]], vec![0., 0.]);
        let (w, h) = (100, 100);
        let grey = [30u8, 38, 24, 255];
        let mut rgba = grey.repeat((w * h) as usize);
        let wood = vec![1f32; (w * h) as usize];
        paint(&mut rgba, w, h, [0., 0.], 100., &crate::verge::stations(&road, &shift), Some(&wood), &|_, _| Some(0.));
        let px = |e: usize, n: f64| {
            let at = ((100. - n) as usize * w as usize + e) * 4;
            [rgba[at], rgba[at + 1], rgba[at + 2]]
        };
        // Within 2 m of the edge (n 53-55): copper pixels exist and not all pixels are the same.
        let near: Vec<[u8; 3]> = (0..100).flat_map(|e| [54., 54.5].map(|n| px(e, n))).collect();
        let leaves = near.iter().filter(|c| c[0] > c[1]).count();
        assert!(leaves > 15, "{leaves}");
        assert!(near.iter().map(|c| c[0]).max() != near.iter().map(|c| c[0]).filter(|&r| r > 0).min());
        // The road's middle and 20 m out are untouched.
        assert!((0..100).all(|e| px(e, 50.) == [30, 38, 24] && px(e, 80.) == [30, 38, 24]));
        // No woods, no leaves.
        let mut open = grey.repeat((w * h) as usize);
        paint(
            &mut open,
            w,
            h,
            [0., 0.],
            100.,
            &crate::verge::stations(&road, &shift),
            Some(&vec![0f32; (w * h) as usize]),
            &|_, _| Some(0.),
        );
        assert!(open.chunks(4).all(|p| p[..3] == [30, 38, 24]));
    }
}
