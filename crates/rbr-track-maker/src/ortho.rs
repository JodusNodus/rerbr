//! SPW "Orthophotos 2023 Été" (25 cm, CC BY 4.0) as the colour of the drawn ground. The service's ArcGIS MapServer
//! exports any rectangle in EPSG:3812, the stage's own frame, so a cell's world rectangle is exactly the export's
//! bbox. Images are cached as PNG under `<cache>/ortho/<metres per pixel>/<E0>_<N0>_<side>.png`; a cached image is
//! never fetched again.
use std::path::{Path, PathBuf};

/// The credit line the licence asks for.
pub const CREDIT: &str = "Service public de Wallonie (SPW) - Orthophotos 2023 Été (2024-01-26)";

const EXPORT: &str = "https://geoservices.wallonie.be/arcgis/rest/services/IMAGERIE/ORTHO_2023_ETE/MapServer/export";

/// The service refuses sizes over 4096 px.
const MAX_PIXELS: u32 = 4096;

/// A decoded image: width, height, RGBA rows from the top (north).
pub type Image = (u32, u32, Vec<u8>);

/// The export request of the square of `side` metres with south-west corner `(e0, n0)` at `pixels` per side.
pub fn export_url(e0: f64, n0: f64, side: f64, pixels: u32) -> String {
    format!(
        "{EXPORT}?bbox={e0},{n0},{},{}&bboxSR=3812&imageSR=3812&size={pixels},{pixels}&format=png24&f=image",
        e0 + side,
        n0 + side
    )
}

/// Where the image of that rectangle is cached.
pub fn cache_path(cache: &Path, e0: f64, n0: f64, side: f64, pixels: u32) -> PathBuf {
    let size = side / f64::from(pixels);
    cache.join("ortho").join(format!("{size}")).join(format!("{e0}_{n0}_{side}.png"))
}

/// PNG bytes (RGB or RGBA, 8 bit) as RGBA.
pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().map_err(|e| format!("png: {e}"))?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("png: too large")?];
    let info = reader.next_frame(&mut data).map_err(|e| format!("png: {e}"))?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err("png: not 8 bit".into());
    }
    let rgba = match info.color_type {
        png::ColorType::Rgba => data[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => {
            data[..info.buffer_size()].chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect()
        }
        other => return Err(format!("png: unexpected colour type {other:?}")),
    };
    Ok((info.width, info.height, rgba))
}

#[cfg(feature = "fetch")]
fn download(url: &str) -> Result<Vec<u8>, String> {
    let mut response = ureq::get(url)
        .header("User-Agent", "rerbr-track-maker")
        .call()
        .map_err(|e| format!("ortho request failed: {e}"))?;
    let bytes = response.body_mut().read_to_vec().map_err(|e| format!("read ortho body: {e}"))?;
    // An error page is JSON or HTML, not a PNG.
    if !bytes.starts_with(b"\x89PNG") {
        return Err(format!(
            "ortho export returned no image: {}",
            String::from_utf8_lossy(&bytes[..bytes.len().min(200)])
        ));
    }
    Ok(bytes)
}

#[cfg(not(feature = "fetch"))]
fn download(_url: &str) -> Result<Vec<u8>, String> {
    Err("fetching is not built in (feature `fetch`)".into())
}

/// Pixels the service leaves blank where it has no imagery (pure white or black) take the average of the rest, or a
/// grass green if there is none, when they are over 2 % of the image: a far ring's edge fades to a flat colour close to
/// its neighbours, not to white or black. Alpha 0 counts as blank too.
pub fn fill_blank(rgba: &mut [u8]) {
    let blank = |p: &[u8]| p[3] == 0 || p[..3] == [255; 3] || p[..3] == [0; 3];
    let (mut sum, mut kept, mut count) = ([0u64; 3], 0u64, 0u64);
    for p in rgba.chunks_exact(4) {
        count += 1;
        if !blank(p) {
            kept += 1;
            (0..3).for_each(|k| sum[k] += u64::from(p[k]));
        }
    }
    if (count - kept) * 50 <= count {
        return;
    }
    let mean = if kept > 0 { sum.map(|v| (v / kept) as u8) } else { [77, 97, 51] };
    for p in rgba.chunks_exact_mut(4).filter(|p| blank(p)) {
        p.copy_from_slice(&[mean[0], mean[1], mean[2], 255]);
    }
}

/// Bright specks of at most `max_area` m^2 (white bale wrap, a car, a skylight: pixels with every channel over
/// [`SPECK`] and little colour) take the mean of the pixels around them: stretched over a slope or seen along the
/// ground they were white blotches. `per_pixel` is the image's metres per pixel; bigger bright areas (roofs) stay.
pub fn despeckle(width: u32, height: u32, rgba: &mut [u8], per_pixel: f64, max_area: f64) {
    const SPECK: u8 = 195;
    let (w, h) = (width as i64, height as i64);
    let bright = |rgba: &[u8], x: i64, y: i64| {
        let p = &rgba[((y * w + x) * 4) as usize..][..3];
        p.iter().all(|&c| c >= SPECK) && p.iter().max().unwrap() - p.iter().min().unwrap() < 45
    };
    let limit = (max_area / (per_pixel * per_pixel)).max(1.) as usize;
    let mut seen = vec![false; (w * h) as usize];
    for y0 in 0..h {
        for x0 in 0..w {
            if seen[(y0 * w + x0) as usize] || !bright(rgba, x0, y0) {
                continue;
            }
            let mut blob = vec![(x0, y0)];
            seen[(y0 * w + x0) as usize] = true;
            let mut next = 0;
            while next < blob.len() {
                let (x, y) = blob[next];
                next += 1;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if (0..w).contains(&nx)
                        && (0..h).contains(&ny)
                        && !seen[(ny * w + nx) as usize]
                        && bright(rgba, nx, ny)
                    {
                        seen[(ny * w + nx) as usize] = true;
                        blob.push((nx, ny));
                    }
                }
            }
            if blob.len() > limit {
                // Too big (a roof): leave it; flooded whole, so no part of it starts a smaller blob later.
                continue;
            }
            // The mean of the ring two pixels out that is not itself in the blob or bright.
            let mut sum = [0u32; 3];
            let mut n = 0;
            let inside: std::collections::HashSet<_> = blob.iter().copied().collect();
            for &(x, y) in &blob {
                for dy in -3..=3 {
                    for dx in -3..=3 {
                        let (nx, ny) = (x + dx, y + dy);
                        if (0..w).contains(&nx)
                            && (0..h).contains(&ny)
                            && !inside.contains(&(nx, ny))
                            && !bright(rgba, nx, ny)
                        {
                            let p = &rgba[((ny * w + nx) * 4) as usize..];
                            (0..3).for_each(|k| sum[k] += u32::from(p[k]));
                            n += 1;
                        }
                    }
                }
            }
            if n == 0 {
                continue;
            }
            let mean = sum.map(|v| (v / n) as u8);
            for &(x, y) in &blob {
                rgba[((y * w + x) * 4) as usize..][..3].copy_from_slice(&mean);
            }
        }
    }
}

/// The grass green a dry pixel goes to, as multiples of its luminance (R, G, B), at [`GREEN_LEVEL`] of it.
const PASTURE: [f32; 3] = [0.71, 1.15, 0.40];
const GREEN_LEVEL: f32 = 0.8;
/// The leaf-litter brown a cool pixel goes to, as multiples of its luminance (they weigh 1), the darkest lifted by
/// [`LITTER_LIFT`] (shade is darker in the photo than the litter is in November light). The renderer's sun roughly doubles
/// an albedo (a litter of 0.5 luminance showed as cream on the banks), so the litter is dark: the video's is dark brown and olive.
const LITTER: [f32; 3] = [0.92, 0.82, 0.50];
const LITTER_LIFT: f32 = 1.15;
/// Bare brown soil (banks, cuttings: sunlit tan in the summer photo) goes towards leaf litter and darker by this factor.
const SOIL_DARKEN: f32 = 0.4;
/// Green grass (the summer photo's: bright, a blue cast, about 0.86/1.06/0.82 of its luminance at 94/116/89) goes to the
/// video's November pasture under overcast (44/57/30: 0.84/1.09/0.57) at [`GRASS_LEVEL`] of its luminance.
const GRASS: [f32; 3] = [0.84, 1.09, 0.57];
const GRASS_LEVEL: f32 = 0.75;
/// The warm grey gravel a pale pixel goes towards, as multiples of its luminance.
const GRAVEL: [f32; 3] = [1.06, 1.0, 0.88];

/// The near ground's last step, the albedo that makes the render match the video. Against `compare-7` at the same camera (ground
/// within 10 m, outside the road) the render's luma was 2.0 times the video's (non-green ground 94-123 against 25-37, green
/// 53-77 against 27-54): the November overcast ground is dark, and the renderer lifts a dark albedo (ambient and the
/// exposure that follows the centre of the view, `render = about 30 + 0.7 x albedo`), so the albedo goes much lower than the
/// video's luma. Luminance `l` becomes `a + b l` (never under `FLOOR`, never above `l`): grass green by [`DARK_GREEN`], every
/// other pixel (stubble, shoulders, yards, field margins: the grey-beige that passed the classes above) by [`DARK_OTHER`],
/// by how green it is. The blue is cut by [`BLUE`] (a dark albedo under the renderer's grey ambient reads blue).
const DARK_GREEN: (f32, f32) = (16., 0.85);
const DARK_OTHER: (f32, f32) = (16., 0.55);
const DARK_FLOOR: f32 = 24.;
const BLUE: f32 = 0.9;
/// The colour the graded ground keeps (its luminance stays): the green and straw targets above left the near and far
/// fields 50 % more saturated than the reference's (Crequy's fields: chroma 36 at luma 98, ours 55 at 104).
const KEEP: f32 = 0.6;

fn ramp(x: f32, a: f32, b: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The summer photo (2023, a dry summer: straw-coloured pastures and stubble, shade and canopy blue-green) as the stage's
/// November: straw pixels (red near green, green over blue, mid to bright, not brown soil or grey) go to pasture green,
/// shaded and canopy pixels (dark, bluer than a leaf) to leaf-litter brown, each by how much it is one; greys (roads,
/// roofs) stay.
pub fn november(rgba: &mut [u8]) {
    grade(rgba, true);
}

/// [`november`] for the vista and far ring: straw to pasture, pale gravel damped and the dark albedo, but shade and soil
/// kept, since from afar the photo's dark canopy is the forest itself, not the floor under it (litter there bleached whole
/// hillsides).
pub fn november_far(rgba: &mut [u8]) {
    // The forest is read off the photo before the grade (it is dark and teal there, the fields are not).
    let forest: Vec<(f32, f32)> = rgba.chunks_exact(4).map(forest_weights).collect();
    grade(rgba, false);
    for (p, &(wood, conifer)) in rgba.chunks_exact_mut(4).zip(&forest) {
        if wood <= 0. {
            continue;
        }
        let l = 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
        let target = |hue: [f32; 3], luma: f32| hue.map(|h| h * luma);
        let broad = target(FOREST, FOREST_LUMA.0 + FOREST_LUMA.1 * l);
        let dark = target(CONIFER, CONIFER_LUMA.0 + CONIFER_LUMA.1 * l);
        for k in 0..3 {
            let t = broad[k] + (dark[k] - broad[k]) * conifer;
            p[k] = (f32::from(p[k]) + (t - f32::from(p[k])) * wood * FOREST_STRENGTH).round().clamp(0., 255.) as u8;
        }
    }
    let wood: Vec<f32> = forest.iter().map(|&(w, _)| w).collect();
    far_pasture_and_contrast(rgba, &wood);
}

/// Far pastures darker and greener ([`FAR_PASTURE`]), then the far ground calmed ([`calm`]): at 4 m/px the photo is
/// camouflage (lime and blue-grey speckle from hedges, crops, shadow and JPEG), where the video and AC Crequy read a valley side as a few
/// flat field colours and dark woods.
fn far_pasture_and_contrast(rgba: &mut [u8], wood: &[f32]) {
    let side = (rgba.len() as f64 / 4.).sqrt() as usize;
    if side * side * 4 != rgba.len() {
        return;
    }
    for p in rgba.chunks_exact_mut(4) {
        let c = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
        let green = ramp(c[1] / c[0].max(1.), 1.0, 1.1) * ramp(c[1] / c[2].max(1.), 1.1, 1.3);
        let w = green * FAR_PASTURE.0;
        for k in 0..3 {
            p[k] = (c[k] * (1. - w * (1. - FAR_PASTURE.1[k]))).round().clamp(0., 255.) as u8;
        }
    }
    calm(rgba, wood, side);
}

/// The far ground's colour from a blur of [`CALM_RADIUS`] pixels (the hue, which the speckle is), pulled [`CALM_FLAT`] of the
/// way to the palette (olive pasture, ploughed brown, wood: the class by the blurred red over green and the wood weight,
/// itself blurred so woods are soft masses), the luminance the blurred one plus [`CALM_DETAIL`] of the photo's own detail
/// (field edges and tree lines stay, the grain goes).
fn calm(rgba: &mut [u8], wood: &[f32], side: usize) {
    let plane = |k: usize| -> Vec<f32> { rgba.chunks_exact(4).map(|p| f32::from(p[k])).collect() };
    let luma: Vec<f32> = rgba
        .chunks_exact(4)
        .map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
        .collect();
    let [r, g, b] = [0, 1, 2].map(|k| box_blur(&plane(k), side, side, CALM_RADIUS));
    let lb = box_blur(&luma, side, side, CALM_RADIUS);
    let wb: Vec<f32> = box_blur(wood, side, side, CALM_RADIUS + 1).into_iter().map(|w| ramp(w, 0.2, 0.7)).collect();
    for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
        let bl = (0.2126 * r[i] + 0.7152 * g[i] + 0.0722 * b[i]).max(1.);
        let ratio = [r[i] / bl, g[i] / bl, b[i] / bl];
        let brown = ramp(ratio[0] / ratio[1].max(0.1), 0.92, 1.08);
        let mut pal = [0.; 3];
        for k in 0..3 {
            let field = PASTURE_FAR[k] + (PLOUGH[k] - PASTURE_FAR[k]) * brown;
            pal[k] = field + (FOREST[k] - field) * wb[i];
        }
        let l = (lb[i] + CALM_DETAIL * (luma[i] - lb[i])).max(0.) * (1. - (1. - WOOD_DARK) * wb[i]);
        for k in 0..3 {
            let q = ratio[k] + (pal[k] - ratio[k]) * CALM_FLAT;
            p[k] = (q * l).round().clamp(0., 255.) as u8;
        }
    }
}

/// With the ground's materials (`--ground-material`), the vista and far rings' pastures take the near meadow's colour
/// family, so the hills behind a green near field are of the same grass: each pasture pixel (green by the far grade's
/// test) goes [`MEADOW_FAR`] of the way to the local pasture mean's hue mixed [`MEADOW_GLOBAL`] of the way to the
/// material's mean hue, at its luminance times the material's over [`FAR_FIELD`] (the far grade's typical pasture), in
/// the grass field's look ([`FIELD_LOOK`]), keeping the photo's field edges and tree lines. The pasture weight is feathered over [`MEADOW_FEATHER`] metres and the
/// mean taken pasture-weighted over [`MEADOW_MEAN`], so neighbouring parcels of the same grass read as one field with soft
/// variation and their borders as hedges and tree lines, not jumps in ground colour. Where no pasture is near, the
/// material's own mean stands in. The luminance mapping is the old one's, so the fields keep their mean luma.
pub fn far_meadow(rgba: &mut [u8], w: u32, h: u32, meadow: [f32; 3], per_pixel: f64) {
    let (w, h) = (w as usize, h as usize);
    if w * h * 4 != rgba.len() {
        return;
    }
    let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let own = luma(meadow).max(1.);
    let hue = |c: [f32; 3]| {
        let l = luma(c).max(1.);
        [c[0] / l, c[1] / l, c[2] / l]
    };
    let global = hue(meadow);
    let crisp: Vec<f32> = rgba
        .chunks_exact(4)
        .map(|p| {
            let c = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
            ramp(c[1] / c[0].max(1.), 1.0, 1.1) * ramp(c[1] / c[2].max(1.), 1.1, 1.3)
        })
        .collect();
    let feather = ((MEADOW_FEATHER / 2. / per_pixel).round() as usize).max(1);
    let weight = box_blur(&crisp, w, h, feather);
    let mean_r = ((MEADOW_MEAN / 2. / per_pixel).round() as usize).max(1);
    let denom = box_blur(&crisp, w, h, mean_r);
    let mut local: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for k in 0..3 {
        let num: Vec<f32> = rgba.chunks_exact(4).zip(&crisp).map(|(p, w)| f32::from(p[k]) * w).collect();
        let blurred = box_blur(&num, w, h, mean_r);
        local[k] = blurred.into_iter().zip(&denom).map(|(n, d)| n / d.max(1e-3)).collect();
    }
    for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
        let w = (weight[i] * MEADOW_FAR).min(1.);
        if w <= 0. {
            continue;
        }
        let c = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
        let l = luma(c) * own / FAR_FIELD;
        let near = if denom[i] > 1e-3 { hue([local[0][i], local[1][i], local[2][i]]) } else { global };
        for k in 0..3 {
            let h = near[k] + (global[k] - near[k]) * MEADOW_GLOBAL;
            p[k] = (c[k] + (h * l * FIELD_LOOK[k] - c[k]) * w).round().clamp(0., 255.) as u8;
        }
    }
}

/// The grass field's look against the bare meadow ground's, which the far pastures take as the near ground does where no
/// grass stands over it (`far_field` in the renderer's `shader.wgsl`): display values, as its `FIELD_LOOK` reads on screen
/// (Chevron s 7310: bare ground 111,139,81 to 88,111,65), a little less green for the photo's lime.
const FIELD_LOOK: [f32; 3] = [0.80, 0.76, 0.80];
/// [`far_meadow`]'s share and the far grade's pasture luminance it maps to the material's.
const MEADOW_FAR: f32 = 0.9;
const FAR_FIELD: f32 = 110.;
/// [`far_meadow`]'s feather of the pasture weight, metres, and the diameter the local pasture mean is taken over.
const MEADOW_FEATHER: f64 = 16.;
const MEADOW_MEAN: f64 = 48.;
/// How far [`far_meadow`]'s local pasture mean goes towards the material's mean hue (the near field's grass).
const MEADOW_GLOBAL: f32 = 0.5;

const CALM_RADIUS: usize = 3;
const CALM_FLAT: f32 = 0.75;
const CALM_DETAIL: f32 = 0.35;
/// A wood's luminance factor at full weight: the video's woods are the darkest thing on a valley side.
const WOOD_DARK: f32 = 0.7;
const PASTURE_FAR: [f32; 3] = [0.88, 1.09, 0.6];
const PLOUGH: [f32; 3] = [1.2, 0.95, 0.65];

/// How far the far pastures go (strength, per-channel factor at full).
const FAR_PASTURE: (f32, [f32; 3]) = (1., [0.85, 0.9, 0.75]);

/// Separable box blur of a `w` x `h` plane, edges clamped.
pub(crate) fn box_blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let (lines, len) = if horizontal { (h, w) } else { (w, h) };
        let at = |line: usize, i: usize| if horizontal { line * w + i } else { i * w + line };
        let mut out = vec![0.; src.len()];
        for line in 0..lines {
            for i in 0..len {
                let (lo, hi) = (i.saturating_sub(r), (i + r).min(len - 1));
                let sum: f32 = (lo..=hi).map(|j| src[at(line, j)]).sum();
                out[at(line, i)] = sum / (hi - lo + 1) as f32;
            }
        }
        out
    };
    pass(&pass(src, true), false)
}

/// Far woods, November: the summer photo's forest (dark, green-teal: luminance under 65-90, green over red by 1.05-1.2, blue not under red) as
/// the video's dark mixed forest, a warm brown-green (the renderer's haze adds the blue back), conifer (under 45) darker
/// and cooler. Luminance `a + b l` of the graded pixel's, so the photo's mottle stays; the share of the way is
/// [`FOREST_STRENGTH`].
const FOREST: [f32; 3] = [1.1, 1.0, 0.6];
const CONIFER: [f32; 3] = [0.85, 1.0, 0.85];
const FOREST_LUMA: (f32, f32) = (12., 0.6);
const CONIFER_LUMA: (f32, f32) = (8., 0.4);
const FOREST_STRENGTH: f32 = 1.0;

/// How much a photo pixel is forest, and how much of that conifer (0 to 1 each).
pub fn forest_weights(p: &[u8]) -> (f32, f32) {
    let c = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
    let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let wood =
        (1. - ramp(luma, 65., 90.)) * ramp(c[1] / c[0].max(1.), 1.05, 1.2) * ramp(c[2] / c[0].max(1.), 0.95, 1.1);
    (wood, 1. - ramp(luma, 35., 50.))
}

fn grade(rgba: &mut [u8], near: bool) {
    for p in rgba.chunks_exact_mut(4) {
        let c = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
        let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        if hi < 1. {
            continue;
        }
        let chroma = (hi - lo) / hi;
        // Straw: R/G 0.9-1.1 (soil is redder, grass lower), yellow (G over B by 6-12 %), light enough to be sunlit.
        let straw = ramp(c[0] / c[1].max(1.), 0.88, 0.95)
            * (1. - ramp(c[0] / c[1].max(1.), 1.08, 1.18))
            * ramp(c[1] / c[2].max(1.), 1.05, 1.12)
            * ramp(luma, 85., 120.);
        // Cool: bluer than red, with some colour, not sunlit (canopy, shade, a grey-green verge).
        let shade = ramp(c[2] / c[0].max(1.), 1.0, 1.2) * ramp(chroma, 0.06, 0.16) * (1. - ramp(luma, 110., 170.));
        let mut out = c;
        let mix = |out: &mut [f32; 3], target: [f32; 3], w: f32| {
            (0..3).for_each(|k| out[k] += (target[k] - out[k]) * w);
        };
        mix(&mut out, PASTURE.map(|m| m * luma * GREEN_LEVEL), straw);
        // Grass: green over red and blue, after the straw went green (the straw's pasture joins it).
        let green = ramp(out[1] / out[0].max(1.), 1.04, 1.12) * ramp(out[1] / out[2].max(1.), 1.1, 1.25);
        let out_luma = 0.2126 * out[0] + 0.7152 * out[1] + 0.0722 * out[2];
        mix(&mut out, GRASS.map(|m| m * out_luma * GRASS_LEVEL), green);
        let lift = 1. + (LITTER_LIFT - 1.) * (1. - ramp(luma, 60., 150.));
        if near {
            mix(&mut out, LITTER.map(|m| m * luma * lift), shade * 0.75);
        }
        // Soil: warm (R/G 1.05-1.5), some colour, not dark: the November bank is damp leaf litter, darker.
        let soil = ramp(c[0] / c[1].max(1.), 1.04, 1.14)
            * (1. - ramp(c[0] / c[1].max(1.), 1.5, 1.8))
            * ramp(chroma, 0.15, 0.28)
            * ramp(luma, 55., 95.);
        if near {
            mix(&mut out, LITTER.map(|m| m * luma * SOIL_DARKEN), soil * 0.85);
        }
        // Pale, colourless pixels (the road's shoulder, gravel, yards, concrete: sunlit and dry in the photo, 150-190, a
        // cool cast) are damped like the road is, and warmed towards gravel.
        let pale = (1. - ramp(chroma, 0.05, 0.16)) * ramp(luma, 95., 140.);
        mix(&mut out, GRAVEL.map(|m| m * luma), pale * 0.5);
        (0..3).for_each(|k| out[k] *= 1. - (1. - crate::road::DAMP) * pale);
        // The dark albedo for the far rings too: without it their fields read as a pale band under the horizon
        // (piece km 3.8-4.8 against the video, weights 0, 0.6 and 1: 1 matched).
        {
            let l = 0.2126 * out[0] + 0.7152 * out[1] + 0.0722 * out[2];
            let green = ramp(out[1] / out[0].max(1.), 1.0, 1.1) * ramp(out[1] / out[2].max(1.), 1.1, 1.3);
            let curve = |(a, b): (f32, f32)| (a + b * l).max(l.min(DARK_FLOOR));
            let target = curve(DARK_GREEN) * green + curve(DARK_OTHER) * (1. - green);
            let k = (target / l.max(1.)).min(1.);
            (0..3).for_each(|i| out[i] = (out[i] - l) * k * KEEP + l * k);
            out[2] *= BLUE;
        }
        (0..3).for_each(|k| p[k] = out[k].round().clamp(0., 255.) as u8);
    }
}

/// The image of the rectangle, from the cache or else fetched (and cached through a temporary file). Whole metres
/// only, so the cache names are exact.
pub fn load(cache: &Path, e0: f64, n0: f64, side: f64, pixels: u32) -> Result<Image, String> {
    if pixels == 0 || pixels > MAX_PIXELS || side <= 0. || [e0, n0, side].iter().any(|v| v.fract() != 0.) {
        return Err(format!("ortho: bad rectangle {e0},{n0} side {side} at {pixels} px"));
    }
    let path = cache_path(cache, e0, n0, side, pixels);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let bytes = download(&export_url(e0, n0, side, pixels))?;
            let parent = path.parent().ok_or("ortho cache path has no parent")?;
            std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
            let temporary = path.with_extension(format!("png.{}.tmp", std::process::id()));
            std::fs::write(&temporary, &bytes).map_err(|e| format!("write {}: {e}", temporary.display()))?;
            std::fs::rename(&temporary, &path).map_err(|e| format!("cache {}: {e}", path.display()))?;
            bytes
        }
    };
    let image = decode(&bytes)?;
    if image.0 != pixels || image.1 != pixels {
        return Err(format!("ortho: {} is {}x{}, expected {pixels}", path.display(), image.0, image.1));
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_small_white_speck_takes_its_surroundings_and_a_roof_stays() {
        let (w, h) = (40u32, 20u32);
        let mut rgba: Vec<u8> = [60u8, 90, 40, 255].repeat((w * h) as usize);
        let set = |rgba: &mut Vec<u8>, x: u32, y: u32| rgba[((y * w + x) * 4) as usize..][..3].fill(250);
        for (x, y) in [(5, 5), (6, 5), (5, 6), (6, 6)] {
            set(&mut rgba, x, y);
        }
        for y in 4..16 {
            for x in 20..36 {
                set(&mut rgba, x, y);
            }
        }
        despeckle(w, h, &mut rgba, 0.5, 12.);
        assert_eq!(&rgba[((5 * w + 5) * 4) as usize..][..3], &[60, 90, 40]);
        // Every pixel of the roof stays, the far corner of the flood included.
        for (x, y) in [(28, 8), (35, 15), (20, 4)] {
            assert_eq!(&rgba[((y * w + x) * 4) as usize..][..3], &[250, 250, 250]);
        }
    }

    use super::*;

    #[test]
    fn straw_goes_green_grass_darker_shade_brown_and_greys_stay() {
        let mut px = [170u8, 161, 150, 255, 30, 42, 42, 255, 120, 120, 118, 255, 110, 130, 60, 255].to_vec();
        november(&mut px);
        // Straw: green over red over blue.
        assert!(px[1] > px[0] && px[0] > px[2] && px[1] < 161 + 20, "{:?}", &px[..3]);
        // Shade: red over blue now.
        assert!(px[4] > px[6], "{:?}", &px[4..7]);
        // A pale grey (a gravel shoulder, 188) is damped by the road's factor, warmed, and darkened with the rest of the near
        // ground; a mid grey is darker still in proportion.
        let mut pale = [188u8, 188, 187, 255, 120, 120, 118, 255];
        november(&mut pale);
        assert!((30..96).contains(&pale[0]) && pale[0] > pale[2], "{:?}", &pale[..3]);
        assert!((24..76).contains(&pale[4]), "{:?}", &pale[4..7]);
        let mut dark = [60u8, 60, 60, 255];
        november(&mut dark);
        assert!(dark[0] < 60 && dark[0] == dark[1] && dark[2] < dark[1], "{:?}", &dark[..3]);
        // Green grass goes darker and less blue (November pasture under overcast; [`KEEP`] holds its G/B near 1.5).
        let g = &px[12..15];
        assert!(g[1] < 100 && g[1] > g[0] && f32::from(g[1]) / f32::from(g[2]) > 1.4, "{g:?}");
        // Grey-beige stubble (150/140/125) goes darker than green grass of the same luma.
        let mut stubble = [150u8, 140, 125, 255, 105, 135, 90, 255];
        november(&mut stubble);
        assert!(stubble[1] < 100 && stubble[1] < stubble[5] + 2, "{:?} {:?}", &stubble[..3], &stubble[4..7]);
    }

    #[test]
    fn the_export_asks_for_the_rectangle_in_the_stage_frame() {
        let url = export_url(250_000., 100_128., 128., 256);
        assert!(url.contains("bbox=250000,100128,250128,100256&bboxSR=3812&imageSR=3812&size=256,256&format=png24"));
    }

    #[test]
    fn the_cache_path_names_the_resolution_corner_and_side() {
        let path = cache_path(Path::new("/c"), 250_000., 100_128., 128., 256);
        assert_eq!(path, Path::new("/c/ortho/0.5/250000_100128_128.png"));
        assert_eq!(cache_path(Path::new("/c"), 0., 0., 512., 128), Path::new("/c/ortho/4/0_0_512.png"));
    }

    fn png_bytes(rgb: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 2, 2);
        encoder.set_color(if rgb { png::ColorType::Rgb } else { png::ColorType::Rgba });
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(if rgb {
                &[1, 2, 3, 4, 5, 6, 1, 2, 3, 4, 5, 6][..]
            } else {
                &[1, 2, 3, 9, 4, 5, 6, 9, 1, 2, 3, 9, 4, 5, 6, 9][..]
            })
            .unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn a_png_decodes_to_rgba() {
        assert_eq!(decode(&png_bytes(true)).unwrap(), (2, 2, [1, 2, 3, 255, 4, 5, 6, 255].repeat(2)));
        assert_eq!(decode(&png_bytes(false)).unwrap(), (2, 2, [1, 2, 3, 9, 4, 5, 6, 9].repeat(2)));
        assert!(decode(b"nope").is_err());
    }

    #[test]
    fn blank_pixels_take_the_average_of_the_rest_only_when_many() {
        let mut image = [[10, 20, 30, 255].repeat(6), [255, 255, 255, 255].repeat(4)].concat();
        fill_blank(&mut image);
        assert!(image.chunks(4).all(|p| p == [10, 20, 30, 255]));
        let mut mostly: Vec<u8> = [10, 20, 30, 255].repeat(99);
        mostly.extend([0, 0, 0, 255]);
        let before = mostly.clone();
        fill_blank(&mut mostly);
        assert_eq!(mostly, before);
        let mut none = [0, 0, 0, 255].repeat(4);
        fill_blank(&mut none);
        assert_eq!(&none[..4], &[77, 97, 51, 255]);
    }

    #[test]
    fn a_cached_image_loads_offline_and_a_wrong_size_is_refused() {
        let dir = std::env::temp_dir().join(format!("rbr-ortho-{}", std::process::id()));
        let path = cache_path(&dir, 1., 2., 4., 2);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, png_bytes(true)).unwrap();
        assert_eq!(load(&dir, 1., 2., 4., 2).unwrap().2.len(), 16);
        let wrong = cache_path(&dir, 1., 2., 4., 4);
        std::fs::create_dir_all(wrong.parent().unwrap()).unwrap();
        std::fs::write(wrong, png_bytes(true)).unwrap();
        assert!(load(&dir, 1., 2., 4., 4).is_err());
        assert!(load(&dir, 1.5, 2., 4., 2).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "network: SPW's service"]
    fn the_service_returns_a_png_of_the_asked_size() {
        let dir = std::env::temp_dir().join(format!("rbr-ortho-net-{}", std::process::id()));
        let [e, n] = crate::geo::to_lambert(5.75, 50.4);
        let (e, n) = ((e / 128.).floor() * 128., (n / 128.).floor() * 128.);
        let image = load(&dir, e, n, 128., 256).unwrap();
        assert_eq!((image.0, image.1), (256, 256));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
