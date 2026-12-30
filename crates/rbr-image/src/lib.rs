//! Images for the renderer and the stage converters: decoding (JPEG, PNG, BMP and every `.dds` layout the stages and
//! cars use) to RGBA8, and DXT1/DXT5/BC7 `.dds` encoding with mips.

use rbr_formats::dds;
use rbr_formats::le::{u16_at, u32_at};
use rbr_formats::rbz::DEFLATE_MOST;

#[cfg(test)]
#[global_allocator]
static ALLOCATOR: rbr_formats::damage::Capped = rbr_formats::damage::Capped;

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
    let word = |at: usize| u32_at(bytes, at);
    let (height, width) = (word(12)?, word(16)?);
    let fourcc = bytes.get(FOURCC..FOURCC + 4)?;
    let dxgi = if fourcc == b"DX10" { word(HEADER) } else { None };
    let block = match (fourcc, dxgi) {
        (b"ATI1" | b"BC4U", _) | (_, Some(80)) => Some(texpresso::Format::Bc4),
        (b"ATI2" | b"BC5U", _) | (_, Some(83)) => Some(texpresso::Format::Bc5),
        _ => None,
    };
    if let Some(format) = block {
        if ![width, height].iter().all(|side| (1..=dds::MAX_DIMENSION).contains(side)) {
            return None;
        }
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
        compress(format, texpresso::Algorithm::RangeFit, width, height, rgba)
    })
}

/// [`encode`] with alpha, of a picture that is cut out at half of it: leaves, wire. Each level keeps the share of its texels
/// that passes the cut, so that a crown does not thin away with its distance ([`keep_coverage`]). A level that does as it is
/// keeps its alpha: the least that passes would be half clear all over, and a trunk drawn as glass.
pub fn encode_cut(width: u32, height: u32, rgba: Vec<u8>) -> Vec<u8> {
    const CUT: u8 = 127;
    let share = coverage(&rgba, CUT);
    with_mips(true, width, height, rgba, *b"DXT5", |width, height, rgba| {
        let mut level = rgba.to_vec();
        if coverage(&level, CUT) != share {
            keep_coverage(&mut level, share, CUT);
        }
        compress(texpresso::Format::Bc3, texpresso::Algorithm::RangeFit, width, height, &level)
    })
}

/// The share of the texels in `rgba` whose alpha is over `cut`.
pub fn coverage(rgba: &[u8], cut: u8) -> f32 {
    rgba.chunks_exact(4).filter(|t| t[3] > cut).count() as f32 / (rgba.len() / 4) as f32
}

/// Scales the alpha of a mip level so that the `share` of its texels that its picture's first level has passes the test
/// for more than `cut`: the average of a leaf and the gaps about it would fail it.
pub fn keep_coverage(level: &mut [u8], share: f32, cut: u8) {
    let mut texels = [0u32; 256];
    level.chunks_exact(4).for_each(|t| texels[usize::from(t[3])] += 1);
    let passing = |scale: f32| {
        let over = (0u8..=255).zip(texels).filter(|(a, _)| f32::from(*a) * scale > f32::from(cut));
        over.map(|(_, n)| n).sum::<u32>() as f32 / (level.len() / 4) as f32
    };
    let (mut low, mut high) = (0.1f32, 8.0f32);
    for _ in 0..20 {
        let mid = (low + high) * 0.5;
        if passing(mid) < share {
            low = mid;
        } else {
            high = mid;
        }
    }
    level.chunks_exact_mut(4).for_each(|t| t[3] = (f32::from(t[3]) * high).min(255.0) as u8);
}

/// One level of `rgba` as blocks of `format`.
pub fn compress(
    format: texpresso::Format,
    algorithm: texpresso::Algorithm,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let mut blocks = vec![0; format.compressed_size(width, height)];
    format.compress(rgba, width, height, texpresso::Params { algorithm, ..Default::default() }, &mut blocks);
    blocks
}

/// [`encode`] with the cluster-fit search: slower, and it keeps near-grey blocks near-grey (range fit rounds each
/// endpoint channel on its own, which tints a dark smooth grey in blocks). A DXT5 block whose texels share one hue
/// (asphalt: only the light varies) is then refitted by [`hue_refit`], so its endpoints do not drift off that hue; a crack
/// or stain in the block keeps its own colour.
pub fn encode_fine(alpha: bool, width: u32, height: u32, rgba: Vec<u8>) -> Vec<u8> {
    let (format, fourcc) = if alpha { (texpresso::Format::Bc3, *b"DXT5") } else { (texpresso::Format::Bc1, *b"DXT1") };
    with_mips(alpha, width, height, rgba, fourcc, |width, height, rgba| {
        let mut block = compress(format, texpresso::Algorithm::ClusterFit, width, height, rgba);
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
pub fn with_mips(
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
    let mut file = dds_header(fourcc, w0, h0, levels[0].len(), levels.len() as u32, true);
    for block in &levels {
        file.extend_from_slice(block);
    }
    file
}

/// The header of a `.dds` of blocks (`fourcc` `DX10`: BC7, with its extension) whose first of `levels` levels takes
/// `first` bytes. `mipped` sets the flags of a mip chain.
pub fn dds_header(fourcc: [u8; 4], width: u32, height: u32, first: usize, levels: u32, mipped: bool) -> Vec<u8> {
    let mut header = [0u32; 32];
    header[0] = u32::from_le_bytes(*b"DDS ");
    header[1] = 124;
    // Caps, height, width, pixel format and linear size are set; and the mip count.
    header[2] = 0x1 | 0x2 | 0x4 | 0x1000 | 0x8_0000 | if mipped { 0x2_0000 } else { 0 };
    header[3] = height;
    header[4] = width;
    header[5] = first as u32;
    header[7] = levels;
    header[19] = 32;
    header[20] = 0x4;
    header[21] = u32::from_le_bytes(fourcc);
    // Texture; complex, mipmap.
    header[27] = 0x1000 | if mipped { 0x8 | 0x40_0000 } else { 0 };
    let mut file: Vec<u8> = header.iter().flat_map(|w| w.to_le_bytes()).collect();
    if &fourcc == b"DX10" {
        // DXGI_FORMAT_BC7_UNORM, a 2D texture, no flags, one in the array, alpha mode unknown.
        file.extend([98u32, 3, 0, 1, 0].iter().flat_map(|w| w.to_le_bytes()));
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
    // The header's size is not to be trusted with an allocation: the file has to hold its rows deflated.
    let rows = reader.info().raw_row_length().saturating_mul(reader.info().height as usize);
    if rows / DEFLATE_MOST > bytes.len() {
        return Err("image larger than its file can hold".into());
    }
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

/// RGBA8 texels as a PNG file.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(rgba)?;
    Ok(file)
}

/// An uncompressed 24- or 32-bit Windows bitmap's width, height and RGBA texels; `None` for the other layouts.
fn bmp(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let word = |at: usize| u32_at(bytes, at);
    let (offset, width, height) = (word(10)? as usize, word(18)? as i32, word(22)? as i32);
    let (bits, compression) = (u16_at(bytes, 28)?, word(30)?);
    if width <= 0 || height == 0 || compression != 0 || !matches!(bits, 24 | 32) {
        return None;
    }
    let (width, rows) = (width as usize, height.unsigned_abs() as usize);
    let texel = usize::from(bits / 8);
    let stride = (width * texel).div_ceil(4) * 4;
    // Room for the texels the file can hold, not for the size its header states.
    let mut pixels = Vec::with_capacity(bytes.len() / texel * 4);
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

    /// An uncompressed bottom-up bitmap of `width` by `height` texels: its header, then `data`.
    fn bmp_file(width: i32, height: i32, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut file = b"BM".to_vec();
        for word in [54 + data.len() as u32, 0, 54, 40, width as u32, height as u32, 1 | u32::from(bits) << 16] {
            file.extend(word.to_le_bytes());
        }
        file.extend([0; 24]);
        file.extend(data);
        file
    }

    /// An 8-bit PNG whose header states `width` by `height` texels over the packed rows `data`.
    fn png_file(width: u32, height: u32, colour: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(colour);
        let mut writer = encoder.write_header().unwrap();
        writer.write_chunk(png::chunk::IDAT, data).unwrap();
        drop(writer);
        file
    }

    /// A baseline grey JPEG of 8 by 8 texels: one block, all its coefficients 0 (one-code Huffman tables).
    fn jpeg_file() -> Vec<u8> {
        let mut file = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
        file.extend([1; 64]);
        file.extend([0xff, 0xc0, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);
        for table in [0x00, 0x10] {
            file.extend([0xff, 0xc4, 0, 20, table, 1]);
            file.extend([0; 16]);
        }
        file.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, 0x3f, 0xff, 0xd9]);
        file
    }

    #[test]
    fn damaged_files_never_panic() {
        let rgba: Vec<u8> = (0..5 * 6 * 4).map(|i| i as u8 * 2).collect();
        let blocks = |fourcc: [u8; 4], len: usize| {
            let mut file = dds_header(fourcc, 5, 6, len, 1, false);
            file.extend((0..len).map(|i| i as u8));
            file
        };
        let mut plain = dds_header([0; 4], 2, 1, 8, 1, false);
        for (at, value) in [(80, 0x40u32), (88, 32), (92, 0xff0000), (96, 0xff00), (100, 0xff)] {
            plain[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        plain.extend([30, 20, 10, 0, 60, 50, 40, 0]);
        // Two rows of an RGB texel, each after its filter byte, in one stored deflate block.
        let rows = [0x78, 0x01, 1, 8, 0, 0xf7, 0xff, 0, 1, 2, 3, 0, 4, 5, 6, 0, 0x4c, 0, 0x16];
        let files = [
            ("dxt1", encode(false, 5, 6, rgba.clone())),
            ("dxt5", encode(true, 5, 6, rgba.clone())),
            ("bc7", encode_bc7(true, 5, 6, rgba)),
            ("bc4", blocks(*b"BC4U", 32)),
            ("bc5", blocks(*b"BC5U", 64)),
            ("plain dds", plain),
            ("bmp 24", bmp_file(1, 2, 24, &[1, 2, 3, 0, 4, 5, 6, 0])),
            ("bmp 32", bmp_file(1, -2, 32, &[1, 2, 3, 0, 4, 5, 6, 0])),
            ("png", png_file(1, 2, png::ColorType::Rgb, &rows)),
            ("jpeg", jpeg_file()),
        ];
        for (name, file) in files {
            assert!(decode(&file).is_some(), "{name} decodes");
            rbr_formats::damage::never_panics(&file, &[0, 0x7f, 0xff], |b| {
                if let Some((width, height, rgba)) = decode(b) {
                    assert_eq!(rgba.len(), width as usize * height as usize * 4, "{name}");
                }
            });
        }
    }

    #[test]
    fn a_size_the_file_cannot_hold_is_refused_before_its_texels_are_allocated() {
        assert!(decode(&bmp_file(200_000, 200_000, 24, &[])).is_none());
        assert!(decode(&bmp_file(i32::MAX, i32::MIN, 32, &[0; 64])).is_none());
        for colour in [png::ColorType::Rgba, png::ColorType::Grayscale] {
            assert!(decode(&png_file(200_000, 200_000, colour, &[])).is_none());
        }
        for fourcc in [*b"BC4U", *b"BC5U", *b"DXT1", *b"DX10"] {
            assert!(decode(&dds_header(fourcc, u32::MAX, u32::MAX, 0, 1, false)).is_none());
        }
        // Texels of one colour, packed as tightly as deflate can, still decode.
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 4096, 4096);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::One);
        encoder.set_compression(png::Compression::High);
        encoder.write_header().unwrap().write_image_data(&vec![0; 4096 / 8 * 4096]).unwrap();
        assert_eq!(decode(&file).map(|(w, h, _)| (w, h)), Some((4096, 4096)));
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

    /// A DXT5 `.dds` by the cluster-fit search alone, without [`encode_fine`]'s hue refit.
    fn cluster_fit(width: u32, height: u32, rgba: Vec<u8>) -> Vec<u8> {
        with_mips(true, width, height, rgba, *b"DXT5", |width, height, rgba| {
            compress(texpresso::Format::Bc3, texpresso::Algorithm::ClusterFit, width, height, rgba)
        })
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
        let (plain, _) = road_spread(&cluster_fit(64, 64, rgba.clone()));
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
}
