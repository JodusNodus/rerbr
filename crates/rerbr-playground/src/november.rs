//! Bake the seasonal palette before atlas packing. Keep the shared summer
//! catalogue intact and leave bark, stems and the alpha gutters alone.
use super::terrain::field;

pub(super) fn deciduous(pixels: &mut [u8], width: u32, slot: usize) {
    // Oak, beech, birch, alder and hornbeam. The three individuals of each
    // species drop their leaves at different rates.
    let [red, green, blue] =
        [[1.13, 0.86, 0.58], [1.29, 0.79, 0.46], [1.16, 1.01, 0.57], [0.87, 0.89, 0.64], [1.07, 0.87, 0.51]][slot / 3];
    let loss = [-0.40, 0.08, 0.46][slot % 3] + [0., -0.14, 0.23, 0.16, -0.04][slot / 3];
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        if p[3] == 0 || p[1] <= p[0] || p[1] <= p[2] {
            continue;
        }
        let (x, y) = ((i % width as usize) as f64, (i / width as usize) as f64);
        // Lose sprays together, with smaller gaps within the surviving masses.
        let patch = field(x, y, 36., 701 + slot as u64);
        if patch + 0.48 * field(x, y, 8., 722) < loss {
            p[3] = 0;
            continue;
        }
        let light = p[1] as f64;
        p[0] = (light * (red + 0.12 * patch)) as u8;
        p[1] = (light * green) as u8;
        p[2] = (light * blue) as u8;
    }
}

pub(super) fn foliage(pixels: &mut [u8], target: [f32; 3]) {
    for p in pixels.chunks_exact_mut(4) {
        if p[3] == 0 || p[1] <= p[2] {
            continue;
        }
        let light = p[1] as f32;
        let mix =
            ((light - p[2] as f32) / light * 2.).min(1.) * ((light - p[0] as f32) / light * 4. + 0.7).clamp(0., 1.);
        for (c, gain) in p[..3].iter_mut().zip(target) {
            *c = (*c as f32 * (1. - mix) + light * gain * mix) as u8;
        }
    }
}

pub(super) const NEEDLES: [f32; 3] = [0.66, 0.84, 0.69];
pub(super) const HEDGE: [f32; 3] = [1.06, 0.81, 0.55];
pub(super) const GRASS: [f32; 3] = [0.99, 0.91, 0.63];

#[test]
fn leaf_loss_varies_without_removing_branches() {
    let mut full = [75, 105, 43, 255, 90, 78, 64, 255].repeat(256 * 128);
    let mut sparse = full.clone();
    deciduous(&mut full, 256, 0);
    deciduous(&mut sparse, 256, 2);
    let count = |p: &[u8]| p.chunks_exact(8).filter(|q| q[3] != 0).count();
    assert!(count(&sparse) > 0 && count(&sparse) < count(&full) / 2);
    assert!(sparse.chunks_exact(8).all(|p| p[4..] == [90, 78, 64, 255]));
}
