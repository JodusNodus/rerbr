//! BTB texture writing: separate opacity maps merged into the diffuse's alpha, flat textures. Decoding and encoding are
//! `rbr_image`'s.

use rbr_formats::dds;
use rbr_image::{encode, Image};

/// The colour (`None`: `factor` all over, at the opacity map's size) with the opacity map's red channel, resampled to
/// the colour's size, as its alpha: a DXT5 `.dds` with its mip chain.
pub fn merge(color: Option<Image>, factor: [f32; 4], opacity: &Image) -> Vec<u8> {
    let (width, height, mut rgba) = color.unwrap_or_else(|| {
        let texel = factor.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        (opacity.0, opacity.1, texel.repeat((opacity.0 * opacity.1) as usize))
    });
    let (ow, oh, o) = opacity;
    for y in 0..height {
        let oy = (u64::from(y) * u64::from(*oh) / u64::from(height)) as u32;
        for x in 0..width {
            let ox = (u64::from(x) * u64::from(*ow) / u64::from(width)) as u32;
            rgba[((y * width + x) * 4 + 3) as usize] = o[((oy * ow + ox) * 4) as usize];
        }
    }
    encode(true, width, height, rgba)
}

/// A flat 4x4 texture of `color` (RGBA, 0..1).
pub fn flat(color: [f32; 4]) -> Vec<u8> {
    let texel = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    dds::rgba8_file(4, 4, &texel.repeat(16))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_image::decode;

    #[test]
    fn the_opacity_becomes_the_alpha() {
        // A 4x4 opacity map, clear on the left half, over an 8x8 grey colour.
        let opacity: Vec<u8> =
            (0..16).flat_map(|i| if i % 4 < 2 { [0, 0, 0, 255] } else { [255, 0, 0, 255] }).collect();
        let file = merge(Some((8, 8, vec![128; 256])), [1.0; 4], &(4, 4, opacity));
        let dds = dds::parse(&file).unwrap();
        assert_eq!((dds.width, dds.height, dds.format, dds.mip_count), (8, 8, dds::Format::Dxt5, 4));
        let (_, _, rgba) = decode(&file).unwrap();
        assert_eq!((rgba[3], rgba[7 * 4 + 3], rgba[1]), (0, 255, 128));
    }
}
