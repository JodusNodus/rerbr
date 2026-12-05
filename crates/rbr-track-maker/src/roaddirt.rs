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
/// never the dark rust the old flat coat read as. Gravel and leaves keep the edge-fan profile.
pub fn texture(kind: DirtKind, side: f64, strength: f64, seed: u64) -> Vec<u8> {
    const W: u32 = 96;
    const H: u32 = 256;
    let (colour, stone): ([f64; 3], f64) = match kind {
        // About 0.75x the road's rendered luma: the dirt layer takes the section's full gain while the road
        // texture is stored 2x with its light divided back, so the bytes sit well under the road's.
        DirtKind::Mud => ([0.27, 0.21, 0.14], 0.06),
        DirtKind::Gravel => ([0.33, 0.305, 0.26], 0.10),
        DirtKind::Leaves => ([0.26, 0.17, 0.08], 0.06),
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
            } else {
                1.6 * strength * fan(u, side) * along * (0.3 + 0.7 * smooth(0.25, 0.75, broad))
            };
            // A floor under the wash: fully clear texels would tip the material into an alpha-tested cutout.
            let alpha = (0.04 + 0.96 * (cover * 1.3).clamp(0., 1.)).clamp(0., 1.);
            let agg = rnd(seed + 2, i64::from(x), i64::from(y));
            let lift = match kind {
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
    rbr_btb_writer::textures::encode_fine(true, W, H, rgba)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_makes_a_texture_and_sides_shape_it() {
        for kind in [DirtKind::Mud, DirtKind::Gravel, DirtKind::Leaves] {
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
