//! The vista's ground colour (`terrain_track_vista_d4.fx`), baked into one texture per material.
//!
//! The shader draws the distant hills as the near terrain's three layers (`TDiffuseSpecMap1..3`: earth, bush, rock) blended
//! by `TlargeBlendMap` (a 1024 map on the large map's uv: red the first layer, blue the second, green the third, by eye against the reference) and
//! multiplied by `TlargeColourMap` (times 2, like `ColourMapScale`). The large colour map alone is a grey-blue tint, not
//! the ground's colour. Seen from the road the layers' own detail is far below a pixel, so each layer is taken at its mean
//! colour and the result keeps the colour map's light and dark.
use crate::material::Material;
use crate::texture::Library;

/// The mean colour of an image's RGB, 0 to 1.
fn mean(px: &[u8]) -> [f32; 3] {
    let mut sum = [0f64; 3];
    for p in px.chunks_exact(4) {
        (0..3).for_each(|k| sum[k] += f64::from(p[k]));
    }
    let n = (px.len() / 4).max(1) as f64;
    std::array::from_fn(|k| (sum[k] / n / 255.) as f32)
}

/// The vista's baked ground as a DDS the size of its large colour map; `None` unless every map it needs is real.
pub fn diffuse(m: &Material, library: &mut Library) -> Option<Vec<u8>> {
    let mut get = |input: &str| {
        let t = library.get(m.textures.get(input)?).filter(|t| !t.is_placeholder())?;
        Some((t.width as usize, t.height as usize, t.rgba()))
    };
    let (w, h, colour) = get("TlargeColourMap")?;
    let (mw, mh, blend) = get("TlargeBlendMap")?;
    let layers: [[f32; 3]; 3] =
        [mean(&get("TDiffuseSpecMap1")?.2), mean(&get("TDiffuseSpecMap2")?.2), mean(&get("TDiffuseSpecMap3")?.2)];
    // DiRT Rally 2.0's array areas (New Zealand, Poland, Argentina, Scotland) paint the first layer as black (0.4 to 0.7 of the
    // map's texels); every other map holds a layer in each texel (none under 20 in the sum of its channels).
    let array = blend.chunks_exact(4).filter(|p| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) < 20).count()
        > blend.len() / 4 / 5;
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let b = &blend[((y * mh / h) * mw + x * mw / w) * 4..];
            let weights = if array {
                // The map is black where the first layer lies, red the
                // second and green the third (by eye against the layers: lush grass over the green, the black ground
                // earth; with DiRT Rally's reading the black went black).
                let (r, g) = (f32::from(b[0]), f32::from(b[1]));
                [(255. - r - g - f32::from(b[2])).max(0.), r, g]
            } else if u32::from(b[0]) + u32::from(b[1]) + u32::from(b[2]) < 20 {
                // Black (within the array test's threshold) is the first layer here too: Spain's vista_inner lies
                // half on black texels of a map that is black only 3% overall, and they baked to holes of ground 0.
                [255., 0., 0.]
            } else {
                // Red is the first layer, blue the second, green the third.
                [f32::from(b[0]), f32::from(b[2]), f32::from(b[1])]
            };
            let total = weights.iter().sum::<f32>().max(1.);
            let c = &colour[(y * w + x) * 4..];
            for k in 0..3 {
                let ground: f32 = (0..3).map(|l| weights[l] / total * layers[l][k]).sum();
                out.push(((ground * f32::from(c[k]) / 255. * 2.).clamp(0., 1.) * 255.).round() as u8);
            }
            out.push(255);
        }
    }
    Some(rbr_image::encode_bc7(false, w as u32, h as u32, out))
}
