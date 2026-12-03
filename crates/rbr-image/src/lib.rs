//! Images for the renderer and the stage converters: decoding (JPEG, PNG, BMP and every `.dds` layout the stages and
//! cars use) to RGBA8, and DXT1/DXT5/BC7 `.dds` encoding with mips.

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
        return decode_image(bytes);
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
    Some((file.width, file.height, dds_level_rgba(file.format, level.data, file.width, file.height)))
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

/// A `.dds` level of `format`, `width` by `height` texels, as RGBA8: plain texels as they are, DXT1/3/5 (texpresso)
/// and BC7 (bcdec) blocks decoded.
pub fn dds_level_rgba(format: dds::Format, data: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut rgba = vec![0; w * h * 4];
    match format {
        dds::Format::Rgba8 => return data.to_vec(),
        dds::Format::Bc7 => {
            let across = w.div_ceil(4);
            let mut texels = [0u8; 64];
            for (k, block) in data.chunks_exact(16).take(across * h.div_ceil(4)).enumerate() {
                bcdec_rs::bc7(block, &mut texels, 16);
                let (x, y) = (k % across * 4, k / across * 4);
                for row in 0..4.min(h - y) {
                    let n = 4.min(w - x) * 4;
                    rgba[((y + row) * w + x) * 4..][..n].copy_from_slice(&texels[row * 16..][..n]);
                }
            }
        }
        dds::Format::Dxt1 => texpresso::Format::Bc1.decompress(data, w, h, &mut rgba),
        dds::Format::Dxt3 => texpresso::Format::Bc2.decompress(data, w, h, &mut rgba),
        dds::Format::Dxt5 => texpresso::Format::Bc3.decompress(data, w, h, &mut rgba),
    }
    rgba
}

/// A DXT5 (`alpha`, else DXT1) `.dds` of `rgba` with its mip chain, each level the 2x2 box filter of the one above.
/// Without `alpha` the alpha is ignored: DXT1 would otherwise turn texels under half alpha into transparent black.
pub fn encode(alpha: bool, width: u32, height: u32, rgba: Vec<u8>) -> Vec<u8> {
    let format = if alpha { texpresso::Format::Bc3 } else { texpresso::Format::Bc1 };
    let fourcc = if alpha { *b"DXT5" } else { *b"DXT1" };
    with_mips(alpha, width, height, rgba, fourcc, |width, height, rgba| {
        let mut block = vec![0; format.compressed_size(width as usize, height as usize)];
        let params = texpresso::Params { algorithm: texpresso::Algorithm::RangeFit, ..Default::default() };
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

/// A `.jpg`, `.png` or `.bmp` file's width, height and RGBA texels; `None` for another file or one that does not decode.
pub fn decode_image(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    match bytes.get(..4)? {
        [0xff, 0xd8, ..] => {
            let options = zune_core::options::DecoderOptions::default()
                .jpeg_set_out_colorspace(zune_core::colorspace::ColorSpace::RGBA);
            let mut decoder =
                zune_jpeg::JpegDecoder::new_with_options(zune_core::bytestream::ZCursor::new(bytes), options);
            let pixels = decoder.decode().ok()?;
            let (width, height) = decoder.dimensions()?;
            Some((width as u32, height as u32, pixels))
        }
        [0x89, b'P', b'N', b'G'] => decode_png(bytes).ok(),
        [b'B', b'M', ..] => bmp(bytes),
        _ => None,
    }
}

/// A PNG's width, height and RGBA texels; an image without alpha reads as opaque.
pub fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), Box<dyn std::error::Error>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("image too large")?];
    let info = reader.next_frame(&mut buffer)?;
    let pixels: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buffer[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => {
            buffer[..info.buffer_size()].chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect()
        }
        png::ColorType::GrayscaleAlpha => {
            buffer[..info.buffer_size()].chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect()
        }
        png::ColorType::Grayscale => buffer[..info.buffer_size()].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        // `normalize_to_color8` expands palettes.
        png::ColorType::Indexed => return Err("indexed PNG after expansion".into()),
    };
    Ok((info.width, info.height, pixels))
}

/// An uncompressed 24- or 32-bit Windows bitmap's width, height and RGBA texels; `None` for the other layouts.
fn bmp(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let (offset, width, height) = (u32_at(10)? as usize, u32_at(18)? as i32, u32_at(22)? as i32);
    let (bits, compression) = (u16_at(28)?, u32_at(30)?);
    if width <= 0 || height == 0 || compression != 0 || !matches!(bits, 24 | 32) {
        return None;
    }
    let (width, rows) = (width as usize, height.unsigned_abs() as usize);
    let texel = usize::from(bits / 8);
    let stride = (width * texel).div_ceil(4) * 4;
    let mut pixels = Vec::with_capacity(width * rows * 4);
    for y in 0..rows {
        // Bottom-up unless the height is negative.
        let row = if height > 0 { rows - 1 - y } else { y };
        let start = offset + row * stride;
        let line = bytes.get(start..start + width * texel)?;
        pixels.extend(line.chunks_exact(texel).flat_map(|p| [p[2], p[1], p[0], 255]));
    }
    Some((width as u32, rows as u32, pixels))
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
    fn a_bc7_level_decompresses() {
        // Mode 6 (bit 6 set), both endpoints (127, 0, 127, 127) with p-bits 1: every texel (255, 1, 255, 255); a 6 by
        // 5 level takes its 2 by 2 blocks' texels within it.
        let mut value: u128 = 1 << 6;
        let mut at = 7;
        for c in [127u128, 0, 127, 127] {
            value |= (c | c << 7) << at;
            at += 14;
        }
        value |= 0b11 << at;
        let data = value.to_le_bytes().repeat(4);
        let texels = dds_level_rgba(dds::Format::Bc7, &data, 6, 5);
        assert!(texels.len() == 6 * 5 * 4 && texels.chunks(4).all(|t| t == [255, 1, 255, 255]));
    }
}
