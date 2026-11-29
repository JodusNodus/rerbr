//! Source image decoding, opacity merging and BTB texture encoding.
//! Separate opacity maps are merged into diffuse alpha and encoded as DXT5 with mipmaps.

use rbr_formats::dds;

/// An image as RGBA8 texels.
pub type Image = (u32, u32, Vec<u8>);

/// `DDS_PIXELFORMAT` four-character code at this offset; a DX10 header's DXGI format at 128.
const FOURCC: usize = 84;
const HEADER: usize = 128;

/// The top level of a PNG, JPEG or `.dds` file (DXT1/3/5, plain texels, legacy channel-mask layouts, BC4, BC5 and DX10 BC7) as RGBA8; BC4 and BC5
/// keep their channels in red (and green).
pub fn decode(bytes: &[u8]) -> Option<Image> {
    if bytes.get(..4) != Some(b"DDS ") {
        return rbr_btb::scene::decode_image(bytes);
    }
    let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (height, width) = (word(12)?, word(16)?);
    let fourcc = bytes.get(FOURCC..FOURCC + 4)?;
    let dxgi = if fourcc == b"DX10" { word(HEADER) } else { None };
    let block = match (fourcc, dxgi) {
        (b"ATI1" | b"BC4U", _) | (_, Some(80)) => Some(texpresso::Format::Bc4),
        (b"ATI2" | b"BC5U", _) | (_, Some(83)) => Some(texpresso::Format::Bc5),
        _ => None,
    };
    if let Some(format) = block {
        let start = HEADER + if dxgi.is_some() { 20 } else { 0 };
        let size = format.compressed_size(width as usize, height as usize);
        let data = bytes.get(start..start + size)?;
        let mut rgba = vec![0; (width * height * 4) as usize];
        format.decompress(data, width as usize, height as usize, &mut rgba);
        return Some((width, height, rgba));
    }
    let Ok(file) = dds::parse(bytes) else { return legacy_dds(bytes) };
    let level = file.levels().into_iter().next()?;
    let format = match file.format {
        dds::Format::Rgba8 => return Some((file.width, file.height, level.data.to_vec())),
        dds::Format::Bc7 => return bc7(level.data, file.width, file.height).map(|t| (file.width, file.height, t)),
        dds::Format::Dxt1 => texpresso::Format::Bc1,
        dds::Format::Dxt3 => texpresso::Format::Bc2,
        dds::Format::Dxt5 => texpresso::Format::Bc3,
    };
    let mut rgba = vec![0; (file.width * file.height * 4) as usize];
    format.decompress(level.data, file.width as usize, file.height as usize, &mut rgba);
    Some((file.width, file.height, rgba))
}

/// Uncompressed legacy DDS with channel masks, including X8R8G8B8 (no alpha mask),
/// BGR24, RGB565, luminance and alpha-only formats. Rows can carry pitch padding.
pub fn legacy_dds(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if data.get(..4)? != b"DDS " || data.len() < 128 {
        return None;
    }
    let word = |at| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let (w, h, bits) = (word(16), word(12), word(88));
    if word(84) != 0 || !matches!(bits, 8 | 16 | 24 | 32) || w == 0 || h == 0 || w > 32768 || h > 32768 {
        return None;
    }
    let bytes = (bits / 8) as usize;
    let stride = w as usize * bytes;
    let pitch = if word(8) & 8 != 0 { (word(20) as usize).max(stride) } else { stride };
    data.get(128..128 + pitch * h as usize)?;
    let flags = word(80);
    let masks = [word(92), word(96), word(100), word(104)];
    let channel = |p: u32, mask: u32, default: u8| {
        if mask == 0 {
            return default;
        }
        let shift = mask.trailing_zeros();
        (((p & mask) >> shift) as u64 * 255 / (mask >> shift) as u64) as u8
    };
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h as usize {
        for x in 0..w as usize {
            let at = 128 + y * pitch + x * bytes;
            let mut raw = [0; 4];
            raw[..bytes].copy_from_slice(&data[at..at + bytes]);
            let p = u32::from_le_bytes(raw);
            let luminance = channel(p, masks[0], 0);
            if flags & 0x20000 != 0 {
                rgba.extend([luminance, luminance, luminance, channel(p, masks[3], 255)]);
            } else if flags & 2 != 0 && flags & 0x40 == 0 {
                rgba.extend([
                    255,
                    255,
                    255,
                    channel(p, if masks[3] == 0 { (1u64 << bits).wrapping_sub(1) as u32 } else { masks[3] }, 255),
                ]);
            } else {
                rgba.extend([luminance, channel(p, masks[1], 0), channel(p, masks[2], 0), channel(p, masks[3], 255)]);
            }
        }
    }
    Some((w, h, rgba))
}

/// BC7 blocks as RGBA8 (bcdec).
fn bc7(data: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    let bw = w.div_ceil(4);
    let data = data.get(..bw * h.div_ceil(4) * 16)?;
    let mut out = vec![0u8; w * h * 4];
    let mut texels = [0u8; 64];
    for (k, block) in data.chunks_exact(16).enumerate() {
        bcdec_rs::bc7(block, &mut texels, 16);
        let (bx, by) = (k % bw * 4, k / bw * 4);
        for row in 0..4.min(h - by) {
            let n = 4.min(w - bx) * 4;
            out[((by + row) * w + bx) * 4..][..n].copy_from_slice(&texels[row * 16..][..n]);
        }
    }
    Some(out)
}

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

/// A DXT5 (`alpha`, else DXT1) `.dds` of `rgba` with its mip chain, each level the 2x2 box filter of the one above.
/// Without `alpha` the alpha is ignored: DXT1 would otherwise turn texels under half alpha into transparent black.
pub fn encode(alpha: bool, width: u32, height: u32, rgba: Vec<u8>) -> Vec<u8> {
    encode_with(texpresso::Algorithm::RangeFit, alpha, width, height, rgba)
}

/// [`encode`] with the cluster-fit search: slower, and it keeps near-grey blocks near-grey (range fit rounds each
/// endpoint channel on its own, which tints a dark smooth grey in blocks). A DXT5 block whose texels share one hue
/// (asphalt: only the light varies) is then refitted by [`hue_refit`], so its endpoints do not drift off that hue; a crack
/// or stain in the block keeps its own colour.
pub fn encode_fine(alpha: bool, width: u32, height: u32, rgba: Vec<u8>) -> Vec<u8> {
    let (format, fourcc) = if alpha { (texpresso::Format::Bc3, *b"DXT5") } else { (texpresso::Format::Bc1, *b"DXT1") };
    with_mips(alpha, width, height, rgba, fourcc, |width, height, rgba| {
        let mut block = vec![0; format.compressed_size(width as usize, height as usize)];
        let params = texpresso::Params { algorithm: texpresso::Algorithm::ClusterFit, ..Default::default() };
        format.compress(rgba, width as usize, height as usize, params, &mut block);
        if alpha {
            hue_refit(rgba, width as usize, height as usize, &mut block);
        }
        block
    })
}

/// How heavily a palette colour's drift off its block's hue weighs against a texel's light error (both in 8-bit levels).
const HUE_WEIGHT: f32 = 12.;

fn expand565(c: u16) -> [f32; 3] {
    let (r, g, b) = ((c >> 11) as u32 & 31, (c >> 5) as u32 & 63, c as u32 & 31);
    [((r << 3) | (r >> 2)) as f32, ((g << 2) | (g >> 4)) as f32, ((b << 3) | (b >> 2)) as f32]
}

fn light(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// The DXT5 colour half of each block in `blocks` (16 bytes a block, colour from byte 8) refitted on the block's mean
/// hue (its opaque texels): the 5:6:5 endpoints are chosen among the grid points nearest the block's light range on
/// that hue line, by the cost of the light error plus [`HUE_WEIGHT`] times the chroma error (a texel's offset from the
/// hue line against its palette colour's), and replace the encoder's if cheaper. A one-hue texel pays for a palette
/// colour that drifts off the hue; a crack or stain in the block keeps its own colour. A smooth dark grey is otherwise
/// stored as endpoints whose channels round apart, a tint per block.
fn hue_refit(rgba: &[u8], width: usize, height: usize, blocks: &mut [u8]) {
    let per_row = width.div_ceil(4);
    for (n, block) in blocks.chunks_exact_mut(16).enumerate() {
        let (bx, by) = ((n % per_row) * 4, (n / per_row) * 4);
        if bx + 4 > width || by + 4 > height {
            continue;
        }
        let texels: Vec<[f32; 3]> = (0..16)
            .map(|i| {
                let o = ((by + i / 4) * width + bx + i % 4) * 4;
                [rgba[o] as f32, rgba[o + 1] as f32, rgba[o + 2] as f32]
            })
            .collect();
        // Transparent texels (alpha under 250) do not count towards the hue or the cost: the alpha half stays as it is
        // and they only take the nearest palette index.
        let opaque: Vec<bool> = (0..16).map(|i| rgba[((by + i / 4) * width + bx + i % 4) * 4 + 3] >= 250).collect();
        if !opaque.iter().any(|o| *o) {
            continue;
        }
        let lights: Vec<f32> = texels.iter().map(|t| light(*t)).collect();
        let total: f32 = lights.iter().zip(&opaque).filter(|e| *e.1).map(|e| e.0).sum();
        if total < 16. {
            continue;
        }
        let sum: [f32; 3] = std::array::from_fn(|k| texels.iter().zip(&opaque).filter(|e| *e.1).map(|e| e.0[k]).sum());
        let hue = sum.map(|v| v / total);
        let off = |c: [f32; 3]| {
            let l = light(c);
            [c[0] - l * hue[0], c[1] - l * hue[1], c[2] - l * hue[2]]
        };
        let offs: Vec<[f32; 3]> = texels.iter().map(|t| off(*t)).collect();
        // Light error plus HUE_WEIGHT times the chroma error (the texel's offset from the block hue line against the
        // palette colour's): a one-hue texel (offset about 0) pays for any palette colour it lands on that drifts, a
        // crack or stain keeps its own colour.
        let cost = |palette: &[[f32; 3]; 4]| -> f32 {
            let po: Vec<[f32; 3]> = palette.iter().map(|q| off(*q)).collect();
            let lq: Vec<f32> = palette.iter().map(|q| light(*q)).collect();
            lights
                .iter()
                .zip(&offs)
                .zip(&opaque)
                .filter(|e| *e.1)
                .map(|((l, o), _)| {
                    (0..4)
                        .map(|k| {
                            (l - lq[k]).powi(2) + HUE_WEIGHT * (0..3).map(|i| (o[i] - po[k][i]).powi(2)).sum::<f32>()
                        })
                        .fold(f32::MAX, f32::min)
                })
                .sum()
        };
        let palette_of = |c0: u16, c1: u16| {
            let (a, b) = (expand565(c0), expand565(c1));
            [
                a,
                b,
                std::array::from_fn(|k| ((2. * a[k] + b[k]) / 3.).floor()),
                std::array::from_fn(|k| ((a[k] + 2. * b[k]) / 3.).floor()),
            ]
        };
        let current = palette_of(u16::from_le_bytes([block[8], block[9]]), u16::from_le_bytes([block[10], block[11]]));
        let mut best = (cost(&current), None);
        // Grid points near one light on the hue line, the few with the least drift.
        let near = |target: f32| -> Vec<u16> {
            let mut found = Vec::<(f32, u16)>::new();
            for step in -10..=10 {
                let l = target + step as f32;
                let ideal = hue.map(|h| h * l);
                let r5 = [(ideal[0] / 8.).floor(), (ideal[0] / 8.).ceil()];
                let g6 = [(ideal[1] / 4.).floor(), (ideal[1] / 4.).ceil()];
                let b5 = [(ideal[2] / 8.).floor(), (ideal[2] / 8.).ceil()];
                for r in r5 {
                    for g in g6 {
                        for b in b5 {
                            let code = ((r.clamp(0., 31.) as u16) << 11)
                                | ((g.clamp(0., 63.) as u16) << 5)
                                | b.clamp(0., 31.) as u16;
                            let q = expand565(code);
                            let d = off(q).iter().map(|d| d * d).sum::<f32>();
                            found.push((HUE_WEIGHT * d + (light(q) - target).powi(2), code));
                        }
                    }
                }
            }
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            found.dedup_by_key(|f| f.1);
            found.into_iter().take(12).map(|f| f.1).collect()
        };
        let (lo, hi) = lights
            .iter()
            .zip(&opaque)
            .filter(|e| *e.1)
            .fold((f32::MAX, 0f32), |(lo, hi), (l, _)| (lo.min(*l), hi.max(*l)));
        for c0 in near(hi) {
            for c1 in near(lo) {
                if c0 == c1 {
                    continue;
                }
                let (c0, c1) = if c0 > c1 { (c0, c1) } else { (c1, c0) };
                let c = cost(&palette_of(c0, c1));
                if c < best.0 {
                    best = (c, Some((c0, c1)));
                }
            }
        }
        if let Some((c0, c1)) = best.1 {
            let palette = palette_of(c0, c1);
            let mut indices = 0u32;
            for (i, (l, o)) in lights.iter().zip(&offs).enumerate() {
                let k = (0..4)
                    .min_by(|a, b| {
                        let f = |k: usize| {
                            let q = off(palette[k]);
                            (l - light(palette[k])).powi(2)
                                + HUE_WEIGHT * (0..3).map(|i| (o[i] - q[i]).powi(2)).sum::<f32>()
                        };
                        f(*a).total_cmp(&f(*b))
                    })
                    .unwrap_or(0);
                indices |= (k as u32) << (2 * i);
            }
            block[8..10].copy_from_slice(&c0.to_le_bytes());
            block[10..12].copy_from_slice(&c1.to_le_bytes());
            block[12..16].copy_from_slice(&indices.to_le_bytes());
        }
    }
}

fn encode_with(algorithm: texpresso::Algorithm, alpha: bool, width: u32, height: u32, rgba: Vec<u8>) -> Vec<u8> {
    let format = if alpha { texpresso::Format::Bc3 } else { texpresso::Format::Bc1 };
    let fourcc = if alpha { *b"DXT5" } else { *b"DXT1" };
    with_mips(alpha, width, height, rgba, fourcc, |width, height, rgba| {
        let mut block = vec![0; format.compressed_size(width as usize, height as usize)];
        let params = texpresso::Params { algorithm, ..Default::default() };
        format.compress(rgba, width as usize, height as usize, params, &mut block);
        block
    })
}

/// A BC7 `.dds` (DX10 header, `BC7_UNORM`) of `rgba` with its mip chain, as [`encode`] makes them: for the baked
/// colour textures, where DXT1's 5:6:5 endpoints tint smooth near-grey ground magenta and green (a quarter of the
/// texels of a warm grey ground more than 4/255 off in hue, against none here). Twice DXT1's size, DXT5's.
pub fn encode_bc7(alpha: bool, width: u32, height: u32, rgba: Vec<u8>) -> Vec<u8> {
    let settings = if alpha {
        intel_tex_2::bc7::alpha_very_fast_settings()
    } else {
        intel_tex_2::bc7::opaque_very_fast_settings()
    };
    with_mips(alpha, width, height, rgba, *b"DX10", |width, height, rgba| bc7_level(&settings, width, height, rgba))
}

/// One BC7 level: the encoder takes whole blocks, so a level of less is padded with its edge texels; strips of block
/// rows (16 or more each) are encoded on threads of their own.
fn bc7_level(settings: &intel_tex_2::bc7::EncodeSettings, width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let (w, h) = (width.next_multiple_of(4) as usize, height.next_multiple_of(4) as usize);
    let row = |y: usize| {
        let row = &rgba[y.min(height as usize - 1) * width as usize * 4..][..width as usize * 4];
        row.iter().chain(row[row.len() - 4..].iter().cycle().take((w - width as usize) * 4))
    };
    let padded: std::borrow::Cow<[u8]> = if (w, h) == (width as usize, height as usize) {
        rgba.into()
    } else {
        (0..h).flat_map(row).copied().collect::<Vec<_>>().into()
    };
    let mut out = vec![0; intel_tex_2::bc7::calc_output_size(w as u32, h as u32)];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(h / 64).max(1);
    let strip = (h / 4).div_ceil(threads).max(1) * 4;
    std::thread::scope(|scope| {
        for (i, blocks) in out.chunks_mut(strip / 4 * (w / 4) * 16).enumerate() {
            let rows = blocks.len() / ((w / 4) * 16) * 4;
            let data = &padded[i * strip * w * 4..][..rows * w * 4];
            scope.spawn(move || {
                let surface =
                    intel_tex_2::RgbaSurface { data, width: w as u32, height: rows as u32, stride: w as u32 * 4 };
                intel_tex_2::bc7::compress_blocks_into(settings, &surface, blocks);
            });
        }
    });
    out
}

/// A `.dds` of `rgba` and its box-filtered mip chain, each level made by `level` (`fourcc` `DX10`: a BC7 one).
fn with_mips(
    alpha: bool,
    mut width: u32,
    mut height: u32,
    mut rgba: Vec<u8>,
    fourcc: [u8; 4],
    level: impl Fn(u32, u32, &[u8]) -> Vec<u8>,
) -> Vec<u8> {
    if !alpha {
        rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    }
    let (w0, h0) = (width, height);
    let mut levels = Vec::new();
    loop {
        levels.push(level(width, height, &rgba));
        if width == 1 && height == 1 {
            break;
        }
        (width, height, rgba) = half(width, height, &rgba);
    }
    let mut header = [0u32; 32];
    header[0] = u32::from_le_bytes(*b"DDS ");
    header[1] = 124;
    // Caps, height, width, pixel format, mip count and linear size are set.
    header[2] = 0x1 | 0x2 | 0x4 | 0x1000 | 0x2_0000 | 0x8_0000;
    header[3] = h0;
    header[4] = w0;
    header[5] = levels[0].len() as u32;
    header[7] = levels.len() as u32;
    header[19] = 32;
    header[20] = 0x4;
    header[21] = u32::from_le_bytes(fourcc);
    // Texture, complex, mipmap.
    header[27] = 0x1000 | 0x8 | 0x40_0000;
    let mut file: Vec<u8> = header.iter().flat_map(|w| w.to_le_bytes()).collect();
    if &fourcc == b"DX10" {
        // DXGI_FORMAT_BC7_UNORM, a 2D texture, no flags, one in the array, alpha mode unknown.
        file.extend([98u32, 3, 0, 1, 0].iter().flat_map(|w| w.to_le_bytes()));
    }
    for block in &levels {
        file.extend_from_slice(block);
    }
    file
}

/// The 2x2 box filter of `rgba`: the next mip level.
pub fn half(width: u32, height: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let texel =
        |x: u32, y: u32, c: usize| u32::from(rgba[((y.min(height - 1) * width + x.min(width - 1)) * 4) as usize + c]);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let sum = texel(2 * x, 2 * y, c)
                    + texel(2 * x + 1, 2 * y, c)
                    + texel(2 * x, 2 * y + 1, c)
                    + texel(2 * x + 1, 2 * y + 1, c);
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    (w, h, out)
}

/// A flat 4x4 texture of `color` (RGBA, 0..1).
pub fn flat(color: [f32; 4]) -> Vec<u8> {
    let texel = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    dds::rgba8_file(4, 4, &texel.repeat(16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_xrgb_decodes_channel_masks_and_ignores_unused_alpha() {
        let mut data = vec![0; 136];
        data[..4].copy_from_slice(b"DDS ");
        for (at, value) in [(12, 1u32), (16, 2), (80, 0x40), (88, 32), (92, 0xff0000), (96, 0xff00), (100, 0xff)] {
            data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        data[128..].copy_from_slice(&[30, 20, 10, 0, 60, 50, 40, 0]);
        assert_eq!(legacy_dds(&data).unwrap().2, [10, 20, 30, 255, 40, 50, 60, 255]);
        assert!(legacy_dds(&data[..135]).is_none());
        assert_eq!(decode(&data).unwrap().2, [10, 20, 30, 255, 40, 50, 60, 255], "decode reads it too");
    }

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

    #[test]
    fn the_fine_encode_keeps_road_texels_on_their_hue_beside_cracks_and_stains() {
        // Warm grey road with dark cracks (same hue, half the light) and some brown stained blocks: the
        // road and crack texels stay within 2 % of the road's hue, the stains keep their colour.
        let stain = |i: usize| (((i / 64) / 4) * 16 + (i % 64) / 4).is_multiple_of(7);
        let rgba: Vec<u8> = (0..64 * 64)
            .flat_map(|i| {
                let l = 50. + 30. * (((i * 7919) % 101) as f32 / 101.) * if i % 5 == 0 { 0.5 } else { 1. };
                if stain(i) {
                    [(l * 1.5) as u8, (l * 0.9) as u8, (l * 0.4) as u8, 255]
                } else {
                    [(l * 1.06) as u8, (l * 0.99) as u8, (l * 0.88) as u8, 255]
                }
            })
            .collect();
        let ratio = |t: &[u8]| t[2] as f32 / (0.299 * t[0] as f32 + 0.587 * t[1] as f32 + 0.114 * t[2] as f32 + 1.);
        let road_spread = |dds: &[u8]| {
            let (_, _, back) = decode(dds).unwrap();
            let road: Vec<f32> =
                back.chunks_exact(4).enumerate().filter(|(i, _)| !stain(*i)).map(|(_, t)| ratio(t)).collect();
            let m = road.iter().sum::<f32>() / road.len() as f32;
            ((road.iter().map(|v| (v - m).powi(2)).sum::<f32>() / road.len() as f32).sqrt(), m)
        };
        let (plain, _) = road_spread(&encode_with(texpresso::Algorithm::ClusterFit, true, 64, 64, rgba.clone()));
        let (fine, m) = road_spread(&encode_fine(true, 64, 64, rgba.clone()));
        assert!(fine < 0.75 * plain, "{fine} against {plain}");
        let (_, _, back) = decode(&encode_fine(true, 64, 64, rgba)).unwrap();
        let stained = back.chunks_exact(4).enumerate().filter(|(i, _)| stain(*i)).map(|(_, t)| ratio(t)).sum::<f32>()
            / back.chunks_exact(4).enumerate().filter(|(i, _)| stain(*i)).count() as f32;
        assert!(stained < m - 0.1, "{stained} {m}");
    }

    #[test]
    fn the_fine_encode_keeps_a_dark_warm_grey_on_its_hue() {
        // One hue (warm grey), only the light varies, dark: the refit's blocks stay within 2 % of it.
        let rgba: Vec<u8> = (0..64 * 64)
            .flat_map(|i| {
                let l = 40. + 30. * (((i * 7919) % 101) as f32 / 101.);
                [(l * 1.06) as u8, (l * 0.99) as u8, (l * 0.88) as u8, 255]
            })
            .collect();
        let (_, _, back) = decode(&encode_fine(true, 64, 64, rgba)).unwrap();
        let spread = |data: &[u8]| {
            let r: Vec<f32> = data
                .chunks_exact(4)
                .map(|t| t[2] as f32 / (0.299 * t[0] as f32 + 0.587 * t[1] as f32 + 0.114 * t[2] as f32 + 1.))
                .collect();
            let m = r.iter().sum::<f32>() / r.len() as f32;
            (r.iter().map(|v| (v - m).powi(2)).sum::<f32>() / r.len() as f32).sqrt()
        };
        assert!(spread(&back) < 0.02, "{}", spread(&back));
    }

    #[test]
    fn the_fine_encode_refits_blocks_with_transparent_texels_on_their_opaque_ones() {
        // The same warm grey, every texel of the left quarter of each row of blocks cut away (alpha 0, any colour):
        // the opaque texels stay on the hue and the alpha stays as it was.
        let clear = |i: usize| (i % 64).is_multiple_of(4) && (i / 64).is_multiple_of(2);
        let rgba: Vec<u8> = (0..64 * 64)
            .flat_map(|i| {
                let l = 40. + 30. * (((i * 7919) % 101) as f32 / 101.);
                if clear(i) {
                    [200, 20, 20, 0]
                } else {
                    [(l * 1.06) as u8, (l * 0.99) as u8, (l * 0.88) as u8, 255]
                }
            })
            .collect();
        let (_, _, back) = decode(&encode_fine(true, 64, 64, rgba)).unwrap();
        let ratio = |t: &[u8]| t[2] as f32 / (0.299 * t[0] as f32 + 0.587 * t[1] as f32 + 0.114 * t[2] as f32 + 1.);
        let kept: Vec<f32> =
            back.chunks_exact(4).enumerate().filter(|(i, _)| !clear(*i)).map(|(_, t)| ratio(t)).collect();
        let m = kept.iter().sum::<f32>() / kept.len() as f32;
        let spread = (kept.iter().map(|v| (v - m).powi(2)).sum::<f32>() / kept.len() as f32).sqrt();
        assert!(spread < 0.02, "{spread}");
        assert!(back.chunks_exact(4).enumerate().all(|(i, t)| (t[3] == 0) == clear(i)));
    }

    #[test]
    fn bc7_keeps_a_warm_grey_ground_grey_where_dxt1_tints_it() {
        // A smooth warm grey ramp over 37 x 21 texels (neither a multiple of 4: padded levels, the whole chain).
        let (w, h) = (37u32, 21u32);
        let rgba: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let g = 100.0 + 50.0 * ((i % w) as f32 / w as f32) + 10.0 * ((i / w) as f32 / h as f32);
                [(g * 1.06) as u8, g as u8, (g * 0.9) as u8, 255]
            })
            .collect();
        let hue = |t: &[u8]| [i32::from(t[0]) - i32::from(t[1]), i32::from(t[2]) - i32::from(t[1])];
        let worst = |file: &[u8]| {
            let (dw, dh, out) = decode(file).unwrap();
            assert_eq!((dw, dh), (w, h));
            rgba.chunks(4)
                .zip(out.chunks(4))
                .map(|(a, b)| (0..2).map(|k| (hue(a)[k] - hue(b)[k]).abs()).max().unwrap())
                .max()
                .unwrap()
        };
        let file = encode_bc7(false, w, h, rgba.clone());
        let dds = dds::parse(&file).unwrap();
        assert_eq!((dds.format, dds.mip_count, dds.levels().len()), (dds::Format::Bc7, 6, 6));
        assert!(worst(&file) <= 2, "BC7 hue off by {}", worst(&file));
        assert!(worst(&encode(false, w, h, rgba.clone())) > worst(&file), "DXT1 is the worse here");
    }

    #[test]
    fn an_opaque_encode_keeps_the_colour_under_zero_alpha() {
        // An AC detail mask in the diffuse's alpha must not become DXT1's transparent black.
        let (_, _, rgba) = decode(&encode(false, 4, 4, [200, 100, 50, 0].repeat(16))).unwrap();
        assert!(rgba.chunks(4).all(|t| t[3] == 255 && t[0] > 190), "{rgba:?}");
    }

    #[test]
    fn a_bc7_block_of_one_colour() {
        // Mode 6 (bit 6 set), both endpoints (127, 0, 127, 127) with p-bits 1: every texel (255, 1, 255, 255).
        let mut value: u128 = 1 << 6;
        let mut at = 7;
        for c in [127u128, 0, 127, 127] {
            value |= (c | c << 7) << at;
            at += 14;
        }
        value |= 0b11 << at;
        let texels = bc7(&value.to_le_bytes(), 4, 4).unwrap();
        assert!(texels.chunks(4).all(|t| t == [255, 1, 255, 255]), "{texels:?}");
    }
}
