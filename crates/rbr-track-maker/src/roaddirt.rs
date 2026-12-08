//! A hand-set cover of dirt along a road section ([`crate::look::Look::hand_dirt`]): the texture of one apron, like
//! [`crate::road::dirt_texture`] but kept along the road (a flat profile with ragged ends, so aprons laid every 9 m run
//! on into one strip) and of a kind: mud, gravel or fallen leaves. A DXT5 `.dds`, cluster-fit with its hue refit
//! (a smooth warm-brown field: range fit tints dark blocks).
use crate::look::DirtKind;
use crate::road::{noise, rnd, smooth};

/// `side` +1 dirt from the left edge, -1 from the right, 0 from both, 2 the middle (as [`crate::look::Dirt::side`]);
/// `strength` 0..1 the coverage; `seed` the apron's own.
///
/// Mud reads as mud on tarmac (Crequy's `*terre*` road segments): a light full-width brown wash with darker
/// bands over the wheel tracks and the strip between them, fine along-road tread ribs in the bands, thinning
/// into clean tarmac in patchy stretches. Its colour is about 0.75x the road's luma, warm (R/G ~1.3, B/G ~0.67),
/// never the dark rust the old flat coat read as. Leaves keep the edge-fan profile, gravel lies as a band ([`gravel`]).
pub fn texture(kind: DirtKind, side: f64, strength: f64, seed: u64) -> Vec<u8> {
    const W: u32 = 96;
    const H: u32 = 256;
    if kind == DirtKind::Gravel {
        return gravel(side, strength, seed, 2 * W, 2 * H);
    }
    let (colour, stone): ([f64; 3], f64) = match kind {
        // About 0.75x the road's rendered luma: the dirt layer takes the section's full gain while the road
        // texture is stored 2x with its light divided back, so the bytes sit well under the road's.
        DirtKind::Mud => ([0.27, 0.21, 0.14], 0.06),
        // Wet soil and leaf mould: darker than the lane. At (0.105, 0.09, 0.066) its closed band along the edge drew
        // as a black outline, a kerb either side of the lane (Theux 1345-1390 m beside Street View).
        DirtKind::Soil => ([0.17, 0.14, 0.10], 0.03),
        _ => ([0.26, 0.17, 0.08], 0.06),
    };
    let mut rgba = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let (u, v) = ((f64::from(x) + 0.5) / f64::from(W), (f64::from(y) + 0.5) / f64::from(H));
            let t = (v - 0.5) * 2.;
            let along = (-t.powi(4) / 0.3).exp();
            // Broad low-frequency mottle shapes the alpha; a fine grain only tones the colour, so no flat
            // patch with an outline can form (a DXT5 block would edge it).
            let broad = noise(seed, u * 5., v * 9., 5, 9) * 0.6 + noise(seed + 1, u * 11., v * 21., 11, 21) * 0.4;
            let fine = noise(seed + 4, u * 48., v * 96., 48, 96);
            let cover = if kind == DirtKind::Mud {
                mud_cover(u, v, side, strength, seed, along, broad)
            } else if kind == DirtKind::Soil {
                soil_cover(u, v, side, strength, seed, along, broad)
            } else {
                1.6 * strength * fan(1. - u, side) * along * (0.3 + 0.7 * smooth(0.25, 0.75, broad))
            };
            // A floor under the wash: fully clear texels would tip the material into an alpha-tested cutout.
            let alpha = (0.04 + 0.96 * (cover * 1.3).clamp(0., 1.)).clamp(0., 1.);
            let agg = rnd(seed + 2, i64::from(x), i64::from(y));
            let lift = match kind {
                // Bits of leaf in the soil, in clumps of texels.
                DirtKind::Soil if agg > 0.93 => stone * (1. + 2. * rnd(seed + 3, i64::from(x), i64::from(y))),
                DirtKind::Leaves => (rnd(seed + 3, i64::from(x / 3), i64::from(y / 3)) - 0.5) * 2. * stone * 1.4,
                _ if agg > 0.972 => stone,
                _ if agg < 0.028 => -stone * 0.8,
                _ => 0.,
            };
            let o = ((y * W + x) * 4) as usize;
            let tone = 0.92 + 0.16 * fine;
            for (dst, m) in rgba[o..o + 3].iter_mut().zip(&colour) {
                *dst = ((m * tone + lift).clamp(0., 1.) * 255.).round() as u8;
            }
            rgba[o + 3] = (alpha * 255.).round() as u8;
        }
    }
    rbr_image::encode_fine(true, W, H, rgba)
}

/// Loose chippings at the side they lie at (the middle's strip likewise): single grey-brown stones (a texel of twice the
/// other covers' size, about 2 cm), over
/// a faint dusty film, thick at the edge and thinning into the lane along a broken, gappy inner edge. The amount sets
/// both: 0.2 a sparse scatter at the very edge, 0.5 a broken band, 0.7 a dense one (Wanne s 292-500, Chevron s 3475).
/// The old fan in the road's own grey drew nothing at 0.3, an even pale band read as a cream kerb.
fn gravel(side: f64, strength: f64, seed: u64, w: u32, h: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let amount = strength.clamp(0., 1.);
    let reach = GRAVEL_REACH.0 + GRAVEL_REACH.1 * amount;
    for y in 0..h {
        for x in 0..w {
            let (u, v) = ((f64::from(x) + 0.5) / f64::from(w), (f64::from(y) + 0.5) / f64::from(h));
            let t = ((v - 0.5) * 2.).abs() + 0.15 * (noise(seed + 5, u * 7., 0.5, 7, 1) - 0.5);
            let along = smooth(1.0, 0.72, t);
            // The apron's u runs from the road's right edge to its left ([`crate::look`]'s `cover`).
            let d = match side {
                s if s > 1.5 => (u - 0.5).abs(),
                s if s > 0.5 => 1. - u,
                s if s < -0.5 => u,
                _ => u.min(1. - u),
            };
            // Gaps along the edge and a ragged inner edge: the reach itself wanders by half.
            let gaps = smooth(0.25, 0.55, noise(seed + 6, u * 3., v * 7., 3, 7));
            let ragged = reach * (0.6 + 0.9 * noise(seed + 7, u * 9., v * 18., 9, 18));
            let lies = along * gaps * (-d / ragged.max(1e-3)).exp();
            // The share of texels with a stone: a scatter at 0.2, nearly closed at 0.7.
            let density = (0.15 + 1.1 * amount) * lies;
            let (cx, cy) = (i64::from(x), i64::from(y));
            let stone = rnd(seed + 2, cx, cy) < density;
            let (tone, alpha) = if stone {
                let k = rnd(seed + 3, cx, cy);
                // Mostly the stone's grey-brown, some darker, a few pale.
                (
                    if k < 0.2 {
                        0.65
                    } else if k > 0.9 {
                        1.25
                    } else {
                        0.85 + 0.3 * k
                    },
                    0.95,
                )
            } else {
                // The fines between them: a thin dusty film.
                (0.8, 0.3 * lies * (0.5 + amount))
            };
            let alpha = (0.04 + 0.96 * alpha).clamp(0.04, 1.);
            let o = ((y * w + x) * 4) as usize;
            for (dst, m) in rgba[o..o + 3].iter_mut().zip(&GRAVEL) {
                *dst = ((m * tone).clamp(0., 1.) * 255.).round() as u8;
            }
            rgba[o + 3] = (alpha * 255.).round() as u8;
        }
    }
    rbr_image::encode_fine(true, w, h, rgba)
}

/// The chippings' colour, grey-brown (lit by the section's gain like the road, whose texture is stored 2x with its light
/// divided back: about 1.2x the road's rendered luma; [0.42 0.40 0.355] read cream), and how far in they reach, a share
/// of the width: `.0 + .1 x amount` (0.2: about 0.25 m of a 4 m lane, 0.7: 0.55 m), the e-folding of their density.
const GRAVEL: [f64; 3] = [0.345, 0.33, 0.3];
const GRAVEL_REACH: (f64, f64) = (0.035, 0.12);

/// How far in from the edge it lies at (the middle's strip likewise) gravel and leaves reach, a share of the road's
/// width: the cover falls to a third there. With 0.45 the cover at the far edge was still a tenth and at the middle a
/// third of the edge's: gravel "on both sides" at 0.3 turned a whole lane beige (Theux route 1525-1625).
const REACH: f64 = 0.16;

/// Gravel's and leaves' cover across the road, 1 at the side they lie at.
pub(crate) fn fan(u: f64, side: f64) -> f64 {
    let d = match side {
        s if s > 1.5 => (u - 0.5).abs() * 1.4,
        s if s > 0.5 => u,
        s if s < -0.5 => 1. - u,
        _ => u.min(1. - u),
    };
    (-d / REACH).exp()
}

/// Mud's cover 0..~1.4: a light full-width wash, darker bands over the wheel tracks (u 0.30/0.70) with fine
/// tread ribs along the road, and the strip between them; patchy stretches thin into clean tarmac. The rim
/// fades out (it belongs to the shoulder and edge code), and `side` 2 (the middle) strengthens the strip.
fn mud_cover(u: f64, v: f64, side: f64, strength: f64, seed: u64, along: f64, broad: f64) -> f64 {
    let e = u.min(1. - u);
    let rim = smooth(0.0, 0.07, e);
    let bands = [0.30, 0.70].map(|c| (-((u - c) / 0.10).powi(2)).exp()).iter().fold(0f64, |a, &b| a.max(b));
    let middle_bias = if side > 1.5 { 1.6 } else { 1.0 };
    let middle = (-((u - 0.5) / 0.18).powi(2)).exp() * 0.5 * middle_bias;
    let tread = 0.82 + 0.18 * (u * 260. + 3. * noise(seed + 9, u * 30., v * 12., 30, 12)).sin();
    let patch = smooth(0.30, 0.62, noise(seed + 7, u * 2., 0.5, 2, 1) * 0.5 + broad * 0.5);
    let wash = 0.08 + 0.30 * broad;
    strength * along * rim * patch * (wash + 0.85 * bands * tread + middle)
}

/// Soil's cover 0..~1: closed along the edge it lies at (`side` as [`fan`]'s; the apron's u runs from the road's right
/// edge to its left) over a ragged band of 5 % of the width plus 14 % x `strength`, a broken strip down the middle from
/// strength 0.3 (the middle alone with `side` 2), and a thin film between; the wheel paths stay the lane's.
fn soil_cover(u: f64, v: f64, side: f64, strength: f64, seed: u64, along: f64, broad: f64) -> f64 {
    let d = match side {
        s if s > 1.5 => f64::INFINITY,
        s if s > 0.5 => 1. - u,
        s if s < -0.5 => u,
        _ => u.min(1. - u),
    };
    let reach = (0.05 + 0.14 * strength) * (0.3 + 1.4 * noise(seed + 7, u * 3., v * 14., 3, 14));
    // Thick at the very edge, thinning inwards to nothing: no outline.
    let edge = smooth(reach, 0., d).powf(1.5) * 1.25;
    let width = 0.04 + 0.07 * strength;
    let strip = (-((u - 0.5) / width).powi(2)).exp()
        * smooth(0.35, 0.6, noise(seed + 8, 0.5, v * 6., 1, 6) * 0.6 + broad * 0.4)
        * if side > 1.5 { 1. } else { smooth(0.3, 0.6, strength) * 0.6 };
    along * (edge.max(strip) + 0.12 * strength * broad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_makes_a_texture_and_sides_shape_it() {
        // Soil closes the edge, leaves the wheel paths and (when strong) lies down the middle.
        let soil = |u: f64, strength: f64| soil_cover(u, 0.5, 0., strength, 3, 1., 0.9);
        assert!(
            soil(0.01, 0.6) > 0.9 && soil(0.3, 0.6) < 0.1 && soil(0.5, 0.2) < 0.1,
            "{} {}",
            soil(0.01, 0.6),
            soil(0.3, 0.6)
        );
        for kind in [DirtKind::Mud, DirtKind::Gravel, DirtKind::Leaves, DirtKind::Soil] {
            let a = texture(kind, 1., 0.8, 3);
            assert!(!a.is_empty());
            assert_ne!(a, texture(kind, 1., 0.2, 3));
        }
        // Gravel and leaves fan from the edge; mud sits in the wheel tracks either way.
        assert_ne!(texture(DirtKind::Gravel, 1., 0.8, 3), texture(DirtKind::Gravel, -1., 0.8, 3));
        assert_eq!(texture(DirtKind::Mud, 1., 0.8, 3), texture(DirtKind::Mud, -1., 0.8, 3));
        // Gravel on both sides leaves the lane's middle clear, on one side the other half.
        assert!(fan(0.02, 0.) > 0.85 && fan(0.5, 0.) < 0.05 && fan(0.6, 1.) < 0.03 && fan(0.5, 2.) == 1.);
        assert_ne!(
            texture(DirtKind::Mud, 2., 0.8, 3),
            texture(DirtKind::Mud, 0., 0.8, 3),
            "the middle strengthens the strip"
        );
    }
}
