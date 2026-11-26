//! The road's surface texture: a CC0 asphalt photo (`--road-texture DIR`) tinted to the road's colour in the orthophoto,
//! its two edges ragged and fading into the verge.
use std::f64::consts::TAU;
use std::path::Path;

/// What the orthophoto's road colour is scaled by: the photos are summer and sunlit, the stage runs on a damp November
/// day, when asphalt is a good third darker.
pub const DAMP: f32 = 0.65;

/// The median of `values`, per channel, `None` for none.
pub fn median(values: &[[f32; 3]]) -> Option<[f32; 3]> {
    if values.is_empty() {
        return None;
    }
    Some([0, 1, 2].map(|k| {
        let mut v: Vec<f32> = values.iter().map(|c| c[k]).collect();
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    }))
}

/// The texture's source file in `dir`: the first `.jpg` or `.png` with `diff` in its name.
pub(crate) fn find_diffuse(dir: &Path) -> Result<std::path::PathBuf, String> {
    let mut found: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            name.contains("diff") && (name.ends_with(".jpg") || name.ends_with(".png"))
        })
        .collect();
    found.sort();
    found.into_iter().next().ok_or_else(|| format!("{}: no *diff*.jpg or .png", dir.display()))
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// How far in `u`, per side, the road's edge wanders along the road: sines of whole turns over the texture's height, so
/// it tiles.
fn wander(side: usize, v: f64) -> f64 {
    const TERMS: [(f64, f64); 5] = [(1., 0.012), (2., 0.010), (3., 0.008), (5., 0.006), (9., 0.004)];
    TERMS.iter().enumerate().map(|(i, (k, a))| a * (TAU * k * v + (i + 2 * side * 3 + 1) as f64 * 1.7).sin()).sum()
}

/// Texels darker than [`CRACK_FLOOR`] of the mean brightness keep a quarter of the difference: the photo's long
/// crack runs along v, so tiled along the road it would be one endless line in a wheel track.
const CRACK_FLOOR: f64 = 0.75;

fn soften_cracks(rgba: &mut [u8]) {
    let luma = |t: &[u8]| (0.2126 * f64::from(t[0]) + 0.7152 * f64::from(t[1]) + 0.0722 * f64::from(t[2])) / 255.;
    let mean = rgba.chunks_exact(4).map(luma).sum::<f64>() / (rgba.len() / 4).max(1) as f64;
    let floor = CRACK_FLOOR * mean;
    for t in rgba.chunks_exact_mut(4) {
        let l = luma(t);
        if l < floor {
            let gain = (floor - (floor - l) * 0.25) / l.max(1e-3);
            for c in &mut t[..3] {
                *c = (f64::from(*c) * gain).round().min(255.) as u8;
            }
        }
    }
}

/// The road's texture from the photo in `dir`, its mean colour moved to `target` (sRGB 0..1), the texture's width the
/// road's: each edge (the outer 15 %) darkens and breaks up into the verge, as alpha. A DXT5 `.dds`.
pub fn texture(dir: &Path, target: [f32; 3]) -> Result<Vec<u8>, String> {
    let file = find_diffuse(dir)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (w, h, mut rgba) =
        rbr_btb_writer::textures::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))?;
    soften_cracks(&mut rgba);
    let texels = (w * h) as f64;
    let mean = [0, 1, 2].map(|k| rgba.chunks_exact(4).map(|t| f64::from(t[k])).sum::<f64>() / texels / 255.);
    let gain = [0, 1, 2].map(|k| (f64::from(target[k]) / mean[k].max(1e-3)).clamp(0.25, 3.));
    for (i, t) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % w) as f64, (i as u32 / w) as f64);
        let (u, v) = ((x + 0.5) / f64::from(w), (y + 0.5) / f64::from(h));
        let side = usize::from(u > 0.5);
        let e = u.min(1. - u) + wander(side, v);
        let worn = 1. - smooth(0.02, 0.15, e);
        let alpha = smooth(0.0, 0.05, e);
        for k in 0..3 {
            // Darker towards the verge, and a little warmer: dirt and moss over the tar.
            let c = f64::from(t[k]) / 255. * gain[k];
            let c = c * (1. - 0.45 * worn) + [0.10, 0.09, 0.05][k] * 0.5 * worn;
            t[k] = (c.clamp(0., 1.) * 255.).round() as u8;
        }
        t[3] = (alpha * 255.).round() as u8;
    }
    Ok(rbr_btb_writer::textures::encode(true, w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_is_per_channel() {
        assert_eq!(median(&[[1., 5., 3.], [2., 1., 3.], [9., 2., 3.]]), Some([2., 2., 3.]));
        assert_eq!(median(&[]), None);
    }

    #[test]
    fn a_crack_is_lifted_towards_the_mean() {
        let mut rgba = [[100u8, 100, 100, 255]; 9].concat();
        rgba[..3].copy_from_slice(&[20, 20, 20]);
        soften_cracks(&mut rgba);
        assert!((50..62).contains(&rgba[0]), "{}", rgba[0]);
        assert_eq!(&rgba[4..8], &[100, 100, 100, 255]);
    }

    #[test]
    fn the_edge_wander_tiles() {
        for side in 0..2 {
            assert!((wander(side, 0.) - wander(side, 1.)).abs() < 1e-9);
        }
    }
}
