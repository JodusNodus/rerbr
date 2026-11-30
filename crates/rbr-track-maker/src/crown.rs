//! The look of a tree card's crown, done on the baked atlas (RGBA, a few views side by side) after the cache: finer
//! leaves ([`finer`]), light and shade by height and depth into the crown ([`shade`]) and the colour of empty texels
//! taken from the leaves next to them ([`bleed`]).

/// Views side by side in an atlas of `w` by `h` texels: one square view, two (a small plant) or the four of a tree.
fn views(w: usize, h: usize) -> usize {
    if w == h {
        1
    } else if w == 2 * h {
        2
    } else {
        4
    }
}

/// The mean of `v` over the box of `r` texels about each texel (an integral image; the box is cut at the edges).
fn box_mean(v: &[f32], (w, h): (usize, usize), r: usize) -> Vec<f32> {
    let mut sum = vec![0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0f64;
        for x in 0..w {
            row += f64::from(v[y * w + x]);
            sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let total =
                sum[y1 * (w + 1) + x1] - sum[y0 * (w + 1) + x1] - sum[y1 * (w + 1) + x0] + sum[y0 * (w + 1) + x0];
            out[y * w + x] = (total / ((y1 - y0) * (x1 - x0)) as f64) as f32;
        }
    }
    out
}

/// Where a view's crown is: the rows from its first covered row to the last at which the crown is dense, and the columns
/// it spans there, as `(top, bottom, left, right)` (right and bottom exclusive); `None` for an empty view.
fn crown(
    cover: &[f32],
    density: &[f32],
    w: usize,
    (x0, x1): (usize, usize),
    h: usize,
) -> Option<(usize, usize, usize, usize)> {
    let row = |y: usize, f: &dyn Fn(usize) -> bool| (x0..x1).any(|x| f(y * w + x));
    let top = (0..h).find(|&y| row(y, &|i| cover[i] > 0.))?;
    let bottom = (top..h).rev().find(|&y| row(y, &|i| density[i] > 0.2))? + 1;
    let left = (x0..x1).find(|&x| (top..bottom).any(|y| cover[y * w + x] > 0.))?;
    let right = (x0..x1).rev().find(|&x| (top..bottom).any(|y| cover[y * w + x] > 0.))? + 1;
    Some((top, bottom, left, right))
}

/// Leaves `factor` times finer: the crown's dense middle, shrunk by `factor`, tiled over the crown's box and cut to the
/// crown's own silhouette (so its outline and big gaps stay); the trunk below is as it was. A leaf of a small model scaled up
/// to a 25 m tree is 20 cm across and reads as confetti: the video's foliage has no leaves at that range.
pub fn finer(rgba: &mut [u8], w: usize, factor: usize) {
    let h = rgba.len() / 4 / w;
    let n = views(w, h);
    let side = w / n;
    let cover: Vec<f32> = rgba.chunks_exact(4).map(|t| f32::from(t[3]) / 255.).collect();
    let density = box_mean(&cover, (w, h), (h / 24).max(3));
    let near = box_mean(&cover, (w, h), 2);
    let source = rgba.to_vec();
    for v in 0..n {
        let Some((top, bottom, left, right)) = crown(&cover, &density, w, (v * side, (v + 1) * side), h) else {
            continue;
        };
        let (cw, ch) = (right - left, bottom - top);
        // The dense middle: the central half, in whole multiples of `factor`.
        let (mw, mh) = ((cw / 2 / factor) * factor, (ch / 2 / factor) * factor);
        if mw < 4 * factor || mh < 4 * factor {
            continue;
        }
        let (mx, my) = (left + (cw - mw) / 2, top + (ch - mh) / 2);
        // Alpha-weighted box shrink of the middle.
        let (tw, th) = (mw / factor, mh / factor);
        let mut tile = vec![[0f32; 4]; tw * th];
        for ty in 0..th {
            for tx in 0..tw {
                let (mut rgb, mut a) = ([0f32; 3], 0f32);
                for (dy, dx) in (0..factor).flat_map(|dy| (0..factor).map(move |dx| (dy, dx))) {
                    let i = ((my + ty * factor + dy) * w + mx + tx * factor + dx) * 4;
                    let t = &source[i..i + 4];
                    let wt = f32::from(t[3]);
                    (0..3).for_each(|k| rgb[k] += f32::from(t[k]) * wt);
                    a += wt;
                }
                tile[ty * tw + tx] =
                    if a > 0. { [rgb[0] / a, rgb[1] / a, rgb[2] / a, a / (factor * factor) as f32] } else { [0.; 4] };
            }
        }
        for y in top..bottom {
            for x in left..right {
                let i = y * w + x;
                // The silhouette: kept where the picture had leaves within a few texels, softly.
                let keep = ((near[i] - 0.05) / 0.25).clamp(0., 1.);
                let t = tile[((y - top) % th) * tw + (x - left) % tw];
                let out = &mut rgba[i * 4..i * 4 + 4];
                if keep > 0. && t[3] > 0. {
                    (0..3).for_each(|k| out[k] = t[k].round() as u8);
                    out[3] = (t[3] * keep).round().min(255.) as u8;
                } else {
                    out[3] = 0;
                }
            }
        }
    }
}

/// Light and shade of a crown: lighter at the top and at the edges, darker down and inside (by `depth`, the density of
/// leaves about a texel, and by height), the mean over the covered texels unchanged. The trunk below the crown is held at
/// the crown's lowest gain.
pub fn shade(rgba: &mut [u8], w: usize, top_gain: f32, bottom_gain: f32, inner: f32) {
    let h = rgba.len() / 4 / w;
    let n = views(w, h);
    let side = w / n;
    let cover: Vec<f32> = rgba.chunks_exact(4).map(|t| f32::from(t[3]) / 255.).collect();
    let density = box_mean(&cover, (w, h), (h / 24).max(3));
    let mut gain = vec![1f32; w * h];
    for v in 0..n {
        let Some((top, bottom, ..)) = crown(&cover, &density, w, (v * side, (v + 1) * side), h) else { continue };
        for y in 0..h {
            let t = (y.saturating_sub(top) as f32 / (bottom - top).max(1) as f32).clamp(0., 1.);
            let by_height = top_gain + (bottom_gain - top_gain) * t;
            for x in v * side..(v + 1) * side {
                let d = density[y * w + x].clamp(0., 1.);
                gain[y * w + x] = by_height * (1. - inner * d * d);
            }
        }
    }
    let (mut sum, mut weight) = (0f64, 0f64);
    for (g, c) in gain.iter().zip(&cover) {
        sum += f64::from(g * c);
        weight += f64::from(*c);
    }
    let norm = (weight / sum.max(1e-9)) as f32;
    for (texel, g) in rgba.chunks_exact_mut(4).zip(&gain) {
        if texel[3] != 0 {
            (0..3).for_each(|k| texel[k] = (f32::from(texel[k]) * g * norm).round().min(255.) as u8);
        }
    }
}

/// Where [`clumped`] leaves the leaves out: the noise threshold inside the crown, and what the rim adds at the outline.
const CARD_GAP: f32 = 0.2;
const CARD_RIM_GAP: f32 = 0.13;
/// How strongly the open air above a leaf texel lights it, and the shade of a clump's underside.
const CARD_LIT: f32 = 0.6;
/// A crown's clumps, gaps and lit sides, cut into a baked broadleaf view (bark texels stay). The model's leaves lie as an even
/// sheet over the whole crown, a wall at 50 m. Value noise of three scales (`seed` picks it) lays out clumps; a leaf texel
/// goes where the noise is under a threshold that is low inside the crown (sky shows through holes of 5-15 % of the crown's
/// width) and high near its outline (bites, a ragged silhouette). The leaves are then lit by clump (a texel with open air
/// above it is lit, one with leaves above and none below is its clump's underside) and the tone drifts in broad patches, value
/// and a little hue. The mean over the covered texels is kept.
pub fn clumped(rgba: &mut [u8], w: usize, seed: u64, leafy: &dyn Fn(&[u8]) -> bool) {
    let h = rgba.len() / 4 / w;
    let n = views(w, h);
    let side = w / n;
    let cover: Vec<f32> = rgba.chunks_exact(4).map(|t| f32::from(t[3]) / 255.).collect();
    let density = box_mean(&cover, (w, h), (h / 24).max(3));
    let boxes: Vec<Option<(usize, usize, usize, usize)>> =
        (0..n).map(|v| crown(&cover, &density, w, (v * side, (v + 1) * side), h)).collect();
    // Holes.
    for (v, found) in boxes.iter().enumerate() {
        let Some(&(top, bottom, left, right)) = found.as_ref() else { continue };
        let (cw, ch) = ((right - left) as f32, (bottom - top) as f32);
        let s = seed * 16 + v as u64;
        let edge = box_mean(&cover, (w, h), ((cw * 0.045) as usize).max(2));
        for y in top..bottom {
            for x in left..right {
                let i = y * w + x;
                if rgba[i * 4 + 3] == 0 || !leafy(&rgba[i * 4..i * 4 + 4]) {
                    continue;
                }
                let (fx, fy) = (x as f32, y as f32);
                let c = 0.55 * crate::treeset::blob(fx, fy, cw * 0.2, s)
                    + 0.3 * crate::treeset::blob(fx, fy, cw * 0.09, s + 1)
                    + 0.15 * crate::treeset::blob(fx, fy, cw * 0.04, s + 2);
                let rim = ((1. - edge[i]) * 2.).clamp(0., 1.);
                let rel = (fy - top as f32) / ch;
                // The foot of the crown (the trunk's top) stays whole.
                let gap = if rel > 0.88 { 0. } else { CARD_GAP + CARD_RIM_GAP * rim };
                if c < gap {
                    rgba[i * 4 + 3] = 0;
                }
            }
        }
    }
    // Light by clump.
    let cover2: Vec<f32> = rgba.chunks_exact(4).map(|t| f32::from(t[3]) / 255.).collect();
    let mut gain = vec![1f32; w * h];
    for (v, found) in boxes.iter().enumerate() {
        let Some(&(top, bottom, left, right)) = found.as_ref() else { continue };
        let (cw, ch) = ((right - left) as f32, (bottom - top) as f32);
        let k = ((ch * 0.05) as usize).max(2);
        let near = box_mean(&cover2, (w, h), k);
        let s = seed * 16 + v as u64 + 9;
        for y in top..bottom {
            for x in left..right {
                let i = y * w + x;
                if cover2[i] == 0. {
                    continue;
                }
                let up = near[y.saturating_sub(k) * w + x];
                let down = near[(y + k).min(h - 1) * w + x];
                let lit = (1. + CARD_LIT * (down - up)).clamp(0.55, 1.5);
                let tone = 0.82 + 0.36 * crate::treeset::blob(x as f32, y as f32, cw * 0.4, s);
                gain[i] = lit * tone;
            }
        }
    }
    let (mut sum, mut weight) = (0f64, 0f64);
    for (g, c) in gain.iter().zip(&cover2) {
        sum += f64::from(g * c);
        weight += f64::from(*c);
    }
    let norm = (weight / sum.max(1e-9)) as f32;
    for (i, texel) in rgba.chunks_exact_mut(4).enumerate() {
        if texel[3] == 0 {
            continue;
        }
        let g = gain[i] * norm;
        // Lit leaves a little warmer, shaded ones cooler.
        let warm = (g - 1.).clamp(-0.5, 0.5) * 0.12;
        let tint = [1. + warm, 1., 1. - warm * 1.6];
        (0..3).for_each(|c| texel[c] = (f32::from(texel[c]) * g * tint[c]).round().min(255.) as u8);
    }
}

/// The colour of every empty texel taken from the covered ones about it (up to `reach` texels, a pass of the eight
/// neighbours each), so a mipmap or a stretched edge blends leaf colour with leaf colour and not with the picture's mean.
/// Empty texels farther out keep what they have.
pub fn bleed(rgba: &mut [u8], w: usize, reach: usize) {
    let h = rgba.len() / 4 / w;
    let mut known: Vec<bool> = rgba.chunks_exact(4).map(|t| t[3] != 0).collect();
    for _ in 0..reach {
        let mut grown = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if known[y * w + x] {
                    continue;
                }
                let (mut sum, mut count) = ([0u32; 3], 0u32);
                for yy in y.saturating_sub(1)..(y + 2).min(h) {
                    for xx in x.saturating_sub(1)..(x + 2).min(w) {
                        if known[yy * w + xx] {
                            let t = &rgba[(yy * w + xx) * 4..];
                            (0..3).for_each(|k| sum[k] += u32::from(t[k]));
                            count += 1;
                        }
                    }
                }
                if let Some(c) = sum.iter().map(|s| s.checked_div(count)).collect::<Option<Vec<_>>>() {
                    grown.push((y * w + x, [c[0], c[1], c[2]]));
                }
            }
        }
        if grown.is_empty() {
            break;
        }
        for (i, c) in grown {
            (0..3).for_each(|k| rgba[i * 4 + k] = c[k] as u8);
            known[i] = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One view 64 square, a block of leaves in the middle over an empty (mean-grey) field.
    fn block() -> Vec<u8> {
        let mut rgba = vec![[90u8, 90, 90, 0]; 64 * 64];
        for y in 8..56 {
            for x in 12..52 {
                rgba[y * 64 + x] = [if (x / 4 + y / 4) % 2 == 0 { 200 } else { 20 }, 100, 30, 255];
            }
        }
        rgba.concat()
    }

    #[test]
    fn finer_halves_the_leaves_and_keeps_the_silhouette() {
        let mut a = block();
        let before: Vec<u8> = a.chunks_exact(4).map(|t| t[3]).collect();
        finer(&mut a, 64, 2);
        let after: Vec<u8> = a.chunks_exact(4).map(|t| t[3]).collect();
        assert!(before.iter().filter(|&&a| a != 0).count().abs_diff(after.iter().filter(|&&a| a != 0).count()) < 400);
        // Checks of 4 texels became checks of 2: the red channel flips every 2 texels along a row in the middle.
        let flips = |a: &[u8]| (20..44).filter(|&x| a[(32 * 64 + x) * 4] != a[(32 * 64 + x + 1) * 4]).count();
        assert!(flips(&a) >= 2 * flips(&block()) - 1, "{} {}", flips(&a), flips(&block()));
        assert_eq!(a[3], 0);
    }

    #[test]
    fn shade_keeps_the_mean_and_darkens_the_inside() {
        let mut a = block();
        let mean = |a: &[u8]| {
            let c: Vec<_> = a.chunks_exact(4).filter(|t| t[3] != 0).collect();
            c.iter().map(|t| f64::from(t[1])).sum::<f64>() / c.len() as f64
        };
        let before = mean(&a);
        shade(&mut a, 64, 1.2, 0.8, 0.4);
        assert!((mean(&a) - before).abs() < 1.5, "{} {before}", mean(&a));
        let g = |x: usize, y: usize| a[(y * 64 + x) * 4 + 1];
        assert!(g(32, 10) > g(32, 50), "{} {}", g(32, 10), g(32, 50));
    }

    #[test]
    fn bleed_fills_the_empty_texels_beside_leaves_with_their_colour() {
        let mut a = block();
        bleed(&mut a, 64, 3);
        assert_eq!(&a[(32 * 64 + 10) * 4..][..4], &[a[(32 * 64 + 10) * 4], 100, 30, 0]);
        // Far from the block: unchanged.
        assert_eq!(&a[..3], &[90, 90, 90]);
    }
}
