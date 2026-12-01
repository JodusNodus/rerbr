//! A hand-set cover of dirt along a road section ([`crate::look::Look::hand_dirt`]): the texture of one apron, like
//! [`crate::road::dirt_texture`] but kept along the road (a flat profile with ragged ends, so aprons laid every 9 m run
//! on into one strip) and of a kind: mud, gravel or fallen leaves. A DXT5 `.dds`.
use crate::look::DirtKind;
use crate::road::{noise, rnd, smooth};

/// `side` +1 dirt from the left edge, -1 from the right, 0 from both, 2 the middle (as [`crate::look::Dirt::side`]);
/// `strength` 0..1 the coverage; `seed` the apron's own.
pub fn texture(kind: DirtKind, side: f64, strength: f64, seed: u64) -> Vec<u8> {
    const W: u32 = 96;
    const H: u32 = 256;
    let (colour, stone): ([f64; 3], f64) = match kind {
        DirtKind::Mud => ([0.21, 0.15, 0.09], 0.05),
        DirtKind::Gravel => ([0.28, 0.26, 0.22], 0.08),
        DirtKind::Leaves => ([0.26, 0.17, 0.08], 0.06),
    };
    let mut rgba = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let (u, v) = ((f64::from(x) + 0.5) / f64::from(W), (f64::from(y) + 0.5) / f64::from(H));
            let d = match side {
                s if s > 1.5 => (u - 0.5).abs() * 1.4,
                s if s > 0.5 => u,
                s if s < -0.5 => 1. - u,
                _ => u.min(1. - u),
            };
            let t = (v - 0.5) * 2.;
            let along = (-t.powi(4) / 0.3).exp();
            let fan = (-d / 0.45).exp() * along;
            let mottle = noise(seed, u * 7., v * 16., 7, 16) * 0.6 + noise(seed + 1, u * 23., v * 52., 23, 52) * 0.4;
            let cover = 1.6 * strength * fan * (0.3 + 0.7 * smooth(0.25, 0.75, mottle));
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
            for (dst, m) in rgba[o..o + 3].iter_mut().zip(&colour) {
                *dst = ((m + lift).clamp(0., 1.) * 255.).round() as u8;
            }
            rgba[o + 3] = (alpha * 255.).round() as u8;
        }
    }
    rbr_btb_writer::textures::encode(true, W, H, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_makes_a_texture_and_the_edge_side_takes_the_cover() {
        for kind in [DirtKind::Mud, DirtKind::Gravel, DirtKind::Leaves] {
            let a = texture(kind, 1., 0.8, 3);
            assert!(!a.is_empty());
            assert_ne!(a, texture(kind, -1., 0.8, 3));
            assert_ne!(a, texture(kind, 1., 0.2, 3));
        }
    }
}
