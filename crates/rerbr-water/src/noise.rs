//! Deterministic noise for the map's relief and patches: integer hashes and value noise over the ground plane, seeded
//! by the stage, plain `f32` arithmetic in a fixed order (the physics and the viewer build the same map).

/// An integer hash of three words (a murmur3-style finaliser over their mix).
pub(crate) fn hash(a: u32, b: u32, c: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77) ^ c.wrapping_mul(0xc2b2_ae3d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    h
}

/// A hash as a value in [0, 1).
pub(crate) fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

pub(crate) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value noise seeded by a stage.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Noise {
    pub seed: u32,
}

impl Noise {
    /// Value noise at `(x, y)` metres with features of `scale` metres, 0 to 1, its own field per `salt`: the lattice's
    /// hashed values blended with the quintic fade.
    pub fn value(self, x: f32, y: f32, scale: f32, salt: u32) -> f32 {
        let (gx, gy) = (x / scale, y / scale);
        let (fx, fy) = (gx.floor(), gy.floor());
        let (tx, ty) = (gx - fx, gy - fy);
        let (ix, iy) = (fx as i32 as u32, fy as i32 as u32);
        let seed = self.seed ^ salt.wrapping_mul(0x27d4_eb2f);
        let at = |dx: u32, dy: u32| unit(hash(ix.wrapping_add(dx), iy.wrapping_add(dy), seed));
        let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let (u, v) = (fade(tx), fade(ty));
        let top = at(0, 0) + (at(1, 0) - at(0, 0)) * u;
        let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * u;
        top + (bottom - top) * v
    }

    /// Signed fractal noise, about -1 to 1: octaves of `scales` metres weighted by `weights` (summing to 1).
    pub fn fbm(self, x: f32, y: f32, scales: &[f32], weights: &[f32], salt: u32) -> f32 {
        scales
            .iter()
            .zip(weights)
            .enumerate()
            .map(|(i, (&s, &w))| w * (2.0 * self.value(x, y, s, salt.wrapping_add(i as u32)) - 1.0))
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_noise_is_continuous_in_range_and_seeded() {
        let n = Noise { seed: 7 };
        let mut last = n.value(0.0, 0.0, 4.0, 1);
        for i in 1..400 {
            let v = n.value(i as f32 * 0.05, 0.3, 4.0, 1);
            assert!((0.0..=1.0).contains(&v) && (v - last).abs() < 0.1);
            last = v;
        }
        assert_ne!(n.value(1.3, 2.7, 4.0, 1), Noise { seed: 8 }.value(1.3, 2.7, 4.0, 1));
        assert_ne!(n.value(1.3, 2.7, 4.0, 1), n.value(1.3, 2.7, 4.0, 2));
    }
}
