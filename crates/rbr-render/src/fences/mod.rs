//! Fences (rbr-recomp `notes/interactive-scenery.md` 3.6): the stage's `.fnc` tape and net lines, drawn from the fence cloth
//! ([`cloth`]) so that a car going through one tears it, pushes it about and leaves it lying.
//!
//! Each line is one stage mesh: its spans as quads between the particle columns (post to post, every layer), its
//! posts as thin four-sided rods from the top particle to the foot (`CFenceRenderer::EmitPosts` 0x604610,
//! `EmitRails` 0x604960, `E90Seg::Emit` 0x606270, `E91EmitStates` 0x607c90). The textures are the `.fnc`'s names
//! in `Textures/fence.dat` (`CFenceRenderer::LoadTextures` 0x6058c0): the span's by the line's material, the post's
//! by its rail material; the uvs are the fence type's (`g_fenceTypes`). Ours: the vertex colour is the `.fnc`
//! post colour blended along the span for the moving cloth too (the game's moving spans are white), the end quads
//! from each post to the first inner column are drawn, the alpha test is the stage objects', and the car's contact
//! shadow (ours, `--enhance contact`) falls on them as on the ground. The game's `RenderShadows` (0x605670,
//! `crate::car_shadow`, the default) lays `car_dpshad2.tga` on the `.col` faces under the car, which hold no fences.
//!
//! Ours (with [`crate::renderer::Enhance::lighting`]'s own light): the vertices carry their normals, the cloth's smooth
//! across each span, the posts' round, and [`FENCE`], so that `shader.wgsl` lights the side seen and the light follows
//! the cloth's folds; a span, thin plastic tape or net or wire strands thinner than a pixel, lets [`THROUGH`] of the
//! light on its other side through. Without it they are lit as before, as facing up. Not the plants' light
//! ([`crate::foliage`], `relight::Ground::on_foliage`).
//!
//! A drive (`--drive`, `--live`) steps the cloth once per frame (one physics step, its own length) with the car's
//! collision body at its pose and the stage's wind; a line out of the frame's view and far from the car goes back to
//! rest (`CFenceHandler::Tic` 0x602240). A jump back starts over from the drive's first frame, so a screenshot shows
//! what the drive did to the fences.

pub mod cloth;

use glam::{Mat4, Vec3};
use rbr_formats::data::Data;
use rbr_formats::{dat, fnc};

use crate::camera::Frustum;
use crate::coords;
use crate::particles::weather::{TrackWeather, Wind};
use crate::playback::{Playback, Sample};
use crate::renderer::{mesh_bounds, Renderer};
use crate::stage::{
    Address, Anchor, Draw, DrawState, Image, Layer, Lod, Mesh, Stage, StageTexture, TextureRef, TextureSet, Vertex,
    OBJECT_ALPHA_REF,
};
use cloth::{CarShape, Fences, Line, TYPES};

/// The post rod's half width, m (`EmitRails`).
const ROD: f32 = 0.015;
/// `specular[0]` of a fence's vertices (`FENCE` in `shader.wgsl`), which the cut-out draws do not use otherwise (the
/// crowns' cards take 0.3, `foliage::TREE_CARD`).
pub(crate) const FENCE: f32 = 0.1;
/// `specular[2]` of a span's vertices: the share of the light on its other side that reaches the side seen (under 0.5,
/// the plants' mark, `foliage::with_plants`).
const THROUGH: f32 = 0.4;

/// Whether `mesh` is a fence line's ([`mesh`]).
pub(crate) fn is_fence(mesh: &Mesh) -> bool {
    mesh.draws.iter().any(|d| d.state.textures[0].is_some_and(|t| t.set == TextureSet::Fence))
}

/// A stage's fences, added to the stage and not yet tied to the renderer's meshes.
pub struct Loaded {
    fences: Fences,
    meshes: Vec<Mesh>,
}

/// Reads the stage's `.fnc` and its textures, and adds a mesh per line, at rest, to `stage` (before the car, whose
/// mesh indices the playback keeps). `None`, reported on stderr, when the stage has no fences.
/// Our procedural textures are used unless `retail` asks for `Textures/fence.dat`'s (development A/B).
pub fn load(data: &Data, stage: &mut Stage, retail: bool) -> Option<Loaded> {
    let path = rbr_formats::stage_files::file_in(&data.install().join("Maps"), &stage.name, "fnc");
    let file =
        match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| fnc::parse(&b).map_err(|e| e.to_string())) {
            Ok(file) => file,
            Err(e) => {
                eprintln!("fences: {}: {e}", path.display());
                return None;
            }
        };
    if file.groups.is_empty() {
        return None;
    }
    let textures = textures(data, &file.textures, retail);
    let fences = Fences::new(&file);
    let meshes: Vec<Mesh> = fences.lines.iter().map(mesh).collect();
    eprintln!(
        "fences: {} lines, {} posts, {}/{} textures",
        fences.lines.len(),
        fences.lines.iter().map(|l| l.posts.len()).sum::<usize>(),
        textures.iter().filter(|t| t.image.is_some()).count(),
        textures.len()
    );
    for (i, texture) in textures.into_iter().enumerate() {
        stage.textures.insert(TextureRef { set: TextureSet::Fence, index: i as u32 }, texture);
    }
    stage.meshes.extend(meshes.iter().cloned());
    stage.meshes.sort_by_key(|mesh| mesh.layer);
    Some(Loaded { fences, meshes })
}

/// The `.fnc`'s texture names (fixed width, NUL padded) as our procedural textures ([`stand_in`]). With `retail`
/// they come from `Textures/fence.dat` (development A/B against ours), a missing one still taking ours.
fn textures(data: &Data, names: &[Vec<u8>], retail: bool) -> Vec<StageTexture> {
    let path = if retail { data.resolve("Textures\\fence.dat") } else { None };
    let bytes = path.as_deref().and_then(|path| std::fs::read(path).ok()).unwrap_or_default();
    let entries = dat::parse(&bytes).unwrap_or_default();
    names
        .iter()
        .map(|name| {
            let name = String::from_utf8_lossy(name.split(|&b| b == 0).next().unwrap_or(&[])).into_owned();
            let file = format!("{name}.dds");
            let image = entries
                .iter()
                .find(|e| !e.is_dir && e.path.rsplit(['/', '\\']).next().is_some_and(|n| n.eq_ignore_ascii_case(&file)))
                .and_then(|e| dat::file_data(&bytes, e))
                .filter(|b| rbr_formats::dds::parse(b).is_ok())
                .map(|b| Image::Dds(b.to_vec()));
            if retail && image.is_none() {
                eprintln!("fences: no texture {file} in fence.dat; ours");
            }
            StageTexture {
                request: format!("Textures\\{file}"),
                image: image.or_else(|| Some(stand_in(&name))),
                glow: None,
            }
        })
        .collect()
}

/// A procedural stand-in for a missing fence texture (ours, drawn in code, never a game file).
///
/// Matches the retail textures' look: per-country tape colours and patterns, wooden posts with grain and a
/// coloured band, safety nets with alpha cut-outs, barbed wire strands. All seeded, deterministic, no
/// dependencies beyond the standard library.
pub fn stand_in(name: &str) -> Image {
    let lower = name.to_ascii_lowercase();
    let bytes = if ["stolpe", "pole", "post", "pillar", "stake"].iter().any(|k| lower.contains(k)) {
        if lower.starts_with("fence_pole_") {
            pole_8x8(&lower)
        } else {
            post_16x64(&lower)
        }
    } else if lower.contains("barbed") {
        barbed_wire_32x8()
    } else if lower == "fence_tile01" || lower == "fence_tile05" {
        net_32x16(&lower)
    } else if lower.starts_with("signs_road") {
        signs_road_512()
    } else {
        tape_32x16(&lower)
    };
    Image::Dds(rbr_formats::dds::with_mips(&bytes).unwrap_or(bytes))
}

/// Seeded pseudo-random in [0, 1), deterministic across platforms.
fn noise(seed: u32) -> f32 {
    let x = seed.wrapping_mul(0x2725_1f3d).wrapping_add(0x6c62_2725);
    let x = x ^ (x >> 15);
    (x & 0x00ff_ffff) as f32 / 0x0100_0000 as f32
}

/// Fabric weave: two interleaved sine waves at different frequencies, plus fine grain.
fn weave(x: u32, y: u32, seed: u32) -> f32 {
    let fx = x as f32;
    let fy = y as f32;
    let w1 = (fx * 0.8 + seed as f32).sin() * 0.03;
    let w2 = (fy * 1.1 + seed as f32 * 0.7).sin() * 0.025;
    let grain = noise(seed.wrapping_add(x * 31 + y * 17)) * 0.04 - 0.02;
    w1 + w2 + grain
}

/// Slight darkening at edges (wear and dirt), stronger at the bottom.
fn wear(y: u32, height: u32) -> f32 {
    let t = y as f32 / height.max(1) as f32;
    let edge = if y == 0 || y + 1 == height { 0.06 } else { 0.0 };
    let dirt = t * t * 0.03;
    edge + dirt
}

/// Tape with semi-transparent top/bottom rows (alpha 153, as retail).
fn tape_alpha(y: u32, height: u32) -> u8 {
    if y == 0 || y + 1 == height {
        153
    } else {
        255
    }
}

/// Mix a base colour by a brightness factor, clamped to u8.
fn shade(base: [u8; 3], factor: f32) -> [u8; 3] {
    base.map(|c| (c as f32 * (1.0 + factor)).clamp(0.0, 255.0).round() as u8)
}

/// How a tape's second colour lies over its first, measured on the retail tiles: the band is `width` texels from
/// `start` along `u = x + slope * y` (period 32), so a vertical band has slope 0 and a diagonal one slope 0.5 to 1.25.
struct Tape {
    a: [u8; 3],
    b: [u8; 3],
    slope: f32,
    start: f32,
    width: f32,
}

/// Share of `b` at a texel, with a texel-wide soft edge.
fn coverage(tape: &Tape, x: u32, y: u32) -> f32 {
    let u = x as f32 + tape.slope * y as f32;
    let d = (u - tape.start + 0.5).rem_euclid(32.0) - 0.5;
    ((d + 0.5).clamp(0.0, 1.0) * (tape.width - d + 0.5).clamp(0.0, 1.0)).max(0.0)
}

/// 32x16 tape (16x16 for the plain colours) with each country's colours and pattern: vertical bands for
/// Mb/Au/Ho/Us, diagonals for Ar/Br/Rs and `fence_tile02`.
fn tape_32x16(name: &str) -> Vec<u8> {
    const YELLOW: [u8; 3] = [255, 245, 8];
    const RED: [u8; 3] = [226, 56, 28];
    const WHITE: [u8; 3] = [242, 240, 242];
    let band = |a, b, start, width| Tape { a, b, slope: 0.0, start, width };
    let diag = |a, b, slope, start, width| Tape { a, b, slope, start, width };
    let solid = |c| Tape { a: c, b: c, slope: 0.0, start: 0.0, width: 0.0 };
    let (tape, plain) = match name {
        n if n.starts_with("ar_") => (diag(YELLOW, RED, 1.0, 16.0, 16.0), false),
        n if n.starts_with("au_") => (band(YELLOW, [28, 176, 30], 8.0, 16.0), false),
        n if n.starts_with("br_") => (diag(WHITE, [60, 160, 62], 1.25, 20.0, 11.0), false),
        n if n.starts_with("ho_") => (band(YELLOW, [255, 214, 8], 8.0, 16.0), false),
        n if n.starts_with("rs_") => (diag([230, 230, 230], RED, 0.5, 9.0, 21.0), false),
        n if n.starts_with("us_") => (band(YELLOW, [58, 58, 60], 8.0, 16.0), false),
        "fence_tile02" => (diag(WHITE, RED, 1.0, 15.0, 16.0), false),
        "fence_tile03" => (solid([68, 118, 222]), true),
        "fence_tile04" => (solid([255, 187, 18]), true),
        "fence_tile06" => (solid([255, 121, 27]), true),
        // Mb and anything new: red with a white middle.
        _ => (band(RED, WHITE, 12.0, 9.0), false),
    };
    let (width, height) = if plain { (16u32, 16u32) } else { (32u32, 16u32) };
    let seed = name.bytes().fold(0u32, |s, b| s.wrapping_mul(31).wrapping_add(b as u32));
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let alpha = tape_alpha(y, height);
        let w = wear(y, height);
        for x in 0..width {
            let t = coverage(&tape, x, y);
            let base = std::array::from_fn(|k| (tape.a[k] as f32 + (tape.b[k] as f32 - tape.a[k] as f32) * t) as u8);
            let rgb = shade(base, weave(x, y, seed) - w);
            pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
        }
    }
    rbr_formats::dds::rgba8_file(width, height, &pixels)
}

/// 32x16 safety net, as the retail tile: a frame two texels thick at top and bottom and one at the sides, with
/// chamfered corners and a half-transparent fringe, round a clear middle (the mesh the span's repeats make).
fn net_32x16(name: &str) -> Vec<u8> {
    let (frame, border) = if name == "fence_tile01" {
        ([231, 101, 41], [189, 73, 8]) // Orange frame, darker border
    } else {
        ([82, 117, 222], [66, 56, 189]) // Blue frame, darker border
    };
    let (width, height) = (32u32, 16u32);
    let seed = name.bytes().fold(0u32, |s, b| s.wrapping_mul(31).wrapping_add(b as u32));
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (dx, dy) = (x.min(width - 1 - x), y.min(height - 1 - y));
            let solid = dx == 0 || dy < 2 || (dy == 2 && dx < 3) || (dy == 3 && dx < 2);
            let alpha = if solid {
                255
            } else if dx < 3 || dy < 4 {
                119
            } else {
                0
            };
            let rgb = shade(if dx == 0 || dy == 0 { border } else { frame }, weave(x, y, seed) * 0.6);
            pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
        }
    }
    rbr_formats::dds::rgba8_file(width, height, &pixels)
}

/// 32x8 barbed wire, as the retail tile: one thick rusty strand (two opaque rows, a fringe either side) with a
/// two-texel barb on each side at x = 7 and 23.
fn barbed_wire_32x8() -> Vec<u8> {
    let (width, height) = (32u32, 8u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let barb = matches!(y, 1 | 6) && matches!(x % 16, 7 | 8);
            let alpha = match y {
                3 | 4 => 255,
                2 | 5 => 119,
                _ if barb => 255,
                _ => 0,
            };
            let base = if y < 4 { [90, 69, 41] } else { [57, 56, 49] };
            let rgb = shade(base, noise(x * 7 + y * 13) * 0.16 - 0.08);
            pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
        }
    }
    rbr_formats::dds::rgba8_file(width, height, &pixels)
}

/// 16x64 wooden post with grain and a coloured band at top.
fn post_16x64(name: &str) -> Vec<u8> {
    const RUST: [u8; 3] = [150, 98, 48];
    let (width, height) = (16u32, 64u32);
    // Band colour and band position per country.
    let (band_color, band_start, band_end, wood_top, wood_bottom) = if name.starts_with("ar_") {
        // Arctic: grey wood, yellow band, white below.
        ([247, 215, 24], 8, 16, [140, 138, 132], [255, 251, 255])
    } else if name.starts_with("au_") {
        ([255, 247, 0], 8, 12, [140, 138, 132], [104, 101, 79])
    } else if name.starts_with("br_") {
        ([239, 239, 231], 8, 12, [156, 142, 115], [123, 109, 66])
    } else if name.starts_with("ho_") {
        // Finland: red post, yellow band, white below.
        ([255, 243, 0], 8, 12, [225, 50, 51], [205, 209, 189])
    } else if name.starts_with("mb_") {
        ([239, 52, 49], 8, 12, [160, 148, 122], [130, 115, 78])
    } else if name.starts_with("rs_") {
        ([231, 231, 231], 8, 12, [156, 142, 115], [123, 109, 66])
    } else if name.starts_with("us_") {
        ([255, 247, 0], 8, 12, [156, 142, 115], [123, 109, 66])
    } else {
        // Default / barbed_wire: dark wood, no bright band.
        ([109, 94, 63], 8, 12, [115, 97, 66], [74, 60, 33])
    };
    let seed = name.bytes().fold(0u32, |s, b| s.wrapping_mul(31).wrapping_add(b as u32));
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let t = y as f32 / (height - 1) as f32;
        let wood = std::array::from_fn(|k| {
            (wood_top[k] as f32 + (wood_bottom[k] as f32 - wood_top[k] as f32) * t).round() as u8
        });
        let in_band = y >= band_start && y < band_end;
        for x in 0..width {
            // Wood grain: vertical streaks + fine noise.
            let grain = (x as f32 * 0.9 + seed as f32 * 0.3).sin() * 0.04
                + noise(seed.wrapping_add(x * 41 + y * 23)) * 0.06
                - 0.03;
            // Each plank column has its own tone, and rust streaks run down the lower half in some of them.
            let column = noise(seed.wrapping_add(x * 977)) - 0.5;
            let rust = if t > 0.45 && !in_band { (t - 0.45) * (column + 0.5) * 0.5 } else { 0.0 };
            let base = if in_band { band_color } else { wood };
            let base =
                std::array::from_fn(|k| (base[k] as f32 + (RUST[k] as f32 - base[k] as f32) * rust).round() as u8);
            let rgb = shade(base, if in_band { grain } else { grain + column * 0.12 });
            pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    rbr_formats::dds::rgba8_file(width, height, &pixels)
}

/// 8x8 solid-colour pole.
fn pole_8x8(name: &str) -> Vec<u8> {
    let color = if name.contains("red") {
        [200, 30, 30]
    } else if name.contains("blue") {
        [60, 60, 180]
    } else if name.contains("black") {
        [30, 30, 30]
    } else {
        // Grey (default).
        [140, 140, 140]
    };
    let seed = name.bytes().fold(0u32, |s, b| s.wrapping_mul(31).wrapping_add(b as u32));
    let (width, height) = (8u32, 8u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let wv = weave(x, y, seed);
            let rgb = shade(color, wv);
            pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    rbr_formats::dds::rgba8_file(width, height, &pixels)
}

/// The road-sign atlas, 512x512 with the retail layout of the part fences use. Fence lines use only the four pole
/// strips at the right (the `TYPES` rows 5 to 12: x 418..508, y 16..374 of 512; stage fence lines take the grey one,
/// 0.961..0.992, as their post texture): black, blue, red, grey, each a 16 texel strip across a 25 texel cell, shaded
/// as a round pole. The sign faces of the retail atlas no fence line reaches, so the rest stays clear.
fn signs_road_512() -> Vec<u8> {
    const SIZE: u32 = 512;
    const STRIPS: [[u8; 3]; 4] = [[44, 44, 52], [64, 56, 150], [172, 52, 50], [130, 134, 126]];
    let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
    for (k, color) in STRIPS.iter().enumerate() {
        let left = 412 + 25 * k as u32;
        for y in 0..384 {
            for x in left..left + 25 {
                let across = ((x - left) as f32 + 0.5) / 25.0;
                let round = 0.12 * (across * std::f32::consts::PI).sin() - 0.06;
                let rgb = shade(*color, round + weave(x, y, k as u32 + 1));
                let at = ((y * SIZE + x) * 4) as usize;
                pixels[at..at + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
    }
    rbr_formats::dds::rgba8_file(SIZE, SIZE, &pixels)
}

/// A stage's fences as the viewer draws them.
pub struct Drawn {
    fences: Fences,
    /// Each line's stage mesh.
    meshes: Vec<usize>,
    /// The car's model-space box, for a car without a collision mesh.
    car: (Vec3, Vec3),
    /// The car's collision body (`c_e_body`, grid 1) in its physics frame, and that mesh's box.
    collision: Option<(Vec<[Vec3; 3]>, Vec3, Vec3)>,
    /// The stage's wind (`track_w.ini`), stepped from the drive's start.
    weather: TrackWeather,
    wind: Wind,
    /// The last frame followed, and its step.
    last: Option<(usize, u32)>,
}

/// Ours: the fences' wind draws (`M9a20`'s random values are the game's own).
const WIND_SEED: u32 = 0x5eed_0090;

impl Drawn {
    /// Ties `loaded` to `stage`'s final mesh list, for a car whose model-space bounds are `car`.
    pub fn new(loaded: Loaded, stage: &Stage, car: (Vec3, Vec3)) -> Option<Drawn> {
        let meshes = loaded.meshes.iter().map(|m| stage.meshes.iter().position(|s| s == m)).collect::<Option<_>>()?;
        let weather = TrackWeather::default();
        Some(Drawn {
            fences: loaded.fences,
            meshes,
            car,
            collision: None,
            weather,
            wind: Wind::new(weather, WIND_SEED),
            last: None,
        })
    }

    /// Takes car `car`'s collision body in place of its box, and stage `stage`'s wind; reported on stderr. The body's
    /// vertices are in the model's axes about the model's origin; `playback`'s model offset puts them on the drawn car
    /// (ours: how the physics places the fence's car grid, `car->Vf30()`, is not traced).
    pub fn with_car_and_wind(mut self, data: &Data, car: &str, stage: &str, playback: &Playback) -> Drawn {
        let offset = playback.model_to_car().w_axis.truncate();
        match collision_faces(data, car) {
            Ok(faces) => {
                let faces: Vec<[Vec3; 3]> = faces.into_iter().map(|f| f.map(|p| p + offset)).collect();
                let points = faces.iter().flatten();
                let lo = points.clone().fold(Vec3::MAX, |lo, &p| lo.min(p));
                let hi = points.fold(Vec3::MIN, |hi, &p| hi.max(p));
                eprintln!("fences: the car is its collision body ({} faces)", faces.len());
                self.collision = Some((faces, lo, hi));
            }
            Err(e) => eprintln!("fences: {car}: {e}; the car is its model's box"),
        }
        if let Some(map) = crate::stage::sky_map(stage) {
            self.weather = TrackWeather::load(map);
        }
        self.wind = Wind::new(self.weather, WIND_SEED);
        self
    }

    /// Follows the drive to its current frame and gives `renderer` the lines that moved. The camera seen through
    /// `views` (one, or a triple screen's three) keeps the lines in its view as they are (ours: the frame's camera for
    /// every step it follows).
    pub fn draw(&mut self, renderer: &mut Renderer, playback: &Playback, views: &[Mat4]) {
        let samples = playback.samples();
        let index = playback.index();
        let (first, mut changed) = match self.last {
            Some((last, step)) if last <= index && samples[last].step == step => (last + 1, Vec::new()),
            _ => {
                self.wind = Wind::new(self.weather, WIND_SEED);
                (0, self.fences.reset())
            }
        };
        let frusta: Vec<Frustum> = views.iter().map(|&view| Frustum::from_view_projection(view)).collect();
        let seen = |lo: Vec3, hi: Vec3| frusta.iter().any(|f| f.intersects_box((lo + hi) * 0.5, (hi - lo) * 0.5));
        let ends: Vec<f64> = playback.frames().map(|(end, _)| end).take(index + 1).collect();
        for i in first..=index {
            let previous = i.checked_sub(1).map(|p| &samples[p]);
            let dt = (ends[i] - i.checked_sub(1).map_or(0.0, |p| ends[p])) as f32;
            // `M8fb0`'s wind, physics (z up) to stage axes as `Tic` swizzles it into `g_fenceWind`.
            let wind = self.wind.step(dt);
            let wind = Vec3::new(wind.x, wind.z, wind.y);
            let (to_stage, faces, lo, hi) = car_frame(&self.collision, self.car, playback, &samples[i]);
            let motion = previous.map_or(Vec3::ZERO, |p| {
                to_stage.w_axis.truncate() - car_frame(&self.collision, self.car, playback, p).0.w_axis.truncate()
            });
            let car = CarShape { to_stage, faces, lo, hi, motion };
            changed.extend(self.fences.step(dt, wind, &car, &seen));
        }
        self.last = Some((index, samples[index].step));
        changed.sort_unstable();
        changed.dedup();
        for line in changed {
            let vertices = vertices(&self.fences.lines[line]);
            let bounds = mesh_bounds(&vertices);
            renderer.set_vertices(self.meshes[line], &vertices, bounds);
        }
    }
}

/// The car's frame to stage at `sample`, and its faces and box in that frame: the collision body in the physics
/// body's frame, else the model's box `model` in the model's.
fn car_frame<'a>(
    collision: &'a Option<(Vec<[Vec3; 3]>, Vec3, Vec3)>,
    model: (Vec3, Vec3),
    playback: &Playback,
    sample: &Sample,
) -> (Mat4, &'a [[Vec3; 3]], Vec3, Vec3) {
    match collision {
        Some((faces, lo, hi)) => (crate::playback::car_to_stage(&sample.car), faces, *lo, *hi),
        None => (coords::physics_to_stage() * playback.model_to_physics(sample), &[], model.0, model.1),
    }
}

/// The faces of car `car`'s collision body (`c_e_body`) as the car loader emits it (`rbr_physics`' `car_meshes`), in
/// the physics body's frame.
fn collision_faces(data: &Data, car: &str) -> Result<Vec<[Vec3; 3]>, String> {
    let model = crate::car::model(data, car).map_err(|e| e.to_string())?;
    let bodies: Vec<rbr_formats::sgc::Collision> = model
        .into_iter()
        .filter_map(|e| match e {
            rbr_formats::sgc::Element::Collision(c) => Some(c),
            _ => None,
        })
        .collect();
    let meshes = rbr_physics::load::car_grids::car_meshes(&bodies).ok_or("no collision body")?;
    let body = meshes.iter().find(|m| m.id == 1).ok_or("no collision body")?;
    let faces: Vec<[Vec3; 3]> = body
        .faces
        .iter()
        .filter_map(|f| {
            let [a, b, c] = [f[0], f[1], f[2]].map(|i| body.vertices.get(i as usize).copied().map(Vec3::from));
            Some([a?, b?, c?])
        })
        .collect();
    if faces.is_empty() {
        return Err("the collision body has no faces".into());
    }
    Ok(faces)
}

/// A line's mesh at its current state: its spans' quads, then its posts' rods, in two draws.
fn mesh(line: &Line) -> Mesh {
    let vertices = vertices(line);
    let quads = vertices.len() / 4;
    let indices: Vec<u32> = (0..quads as u32).flat_map(|q| [0, 1, 2, 2, 1, 3].map(|k| q * 4 + k)).collect();
    let span_indices = span_quads(line) * 6;
    let draw = |range: std::ops::Range<usize>, texture: u32| Draw {
        indices: range,
        state: DrawState {
            textures: [Some(TextureRef { set: TextureSet::Fence, index: texture }), None],
            shadow: None,
            address: [Address::Wrap; 2],
            second_texture: false,
            alpha_ref: Some(OBJECT_ALPHA_REF),
            mip_bias: false,
            ground: false,
            grass: None,
            cull_back: false,
            blend: false,
            depth_test: true,
            depth_write: true,
            shade: None,
            specular: None,
            surface: None,
        },
        lod: Lod::Always,
    };
    let draws = vec![draw(0..span_indices, line.material), draw(span_indices..indices.len(), line.rail_material)]
        .into_iter()
        .filter(|d| !d.indices.is_empty())
        .collect();
    Mesh {
        layer: Layer::Solid,
        anchor: Anchor::World,
        bounds: mesh_bounds(&vertices),
        cell: None,
        vertices,
        indices,
        draws,
        sun_cascades: true,
    }
}

fn span_quads(line: &Line) -> usize {
    let t = TYPES[line.span_type];
    let spans = line.span_segment.iter().flatten().count();
    if t.cols < 3 || t.rows < 2 {
        return 0;
    }
    spans * (t.layers * (t.cols - 1) * (t.rows - 1)) as usize
}

/// A line's vertices: four per quad, spans then posts.
pub fn vertices(line: &Line) -> Vec<Vertex> {
    let mut out = Vec::new();
    let t = TYPES[line.span_type];
    let vertex = |pos: Vec3, normal: Vec3, through: f32, color: u32, uv: [f32; 2]| Vertex {
        position: pos.to_array(),
        color: coords::rgba_from_d3dcolor(color.to_le_bytes()),
        uv0: uv,
        uv1: [0.0; 2],
        uv2: [0.0; 2],
        normal: normal.to_array(),
        specular: [FENCE, 0.0, through],
        occlusion: 0.0,
        sky_dir: 0,
        bounce: [0; 2],
        wet: 0.0,
        edge: 0.0,
    };
    if span_quads(line) > 0 {
        let (cols, rows, layers) = (t.cols as usize, t.rows as usize, t.layers as usize);
        let inner = cols - 2;
        for (i, span) in line.span_segment.iter().enumerate() {
            let Some(span) = *span else { continue };
            let (prev, next) = (&line.segments[line.post_segment[i]], &line.segments[line.post_segment[i + 1]]);
            let span = &line.segments[span];
            let colors = (line.posts[i].color, line.posts[i + 1].color);
            for layer in 0..layers {
                let at = |c: usize, r: usize| {
                    let index = if c == 0 {
                        prev.start + (layer * rows + r).min(prev.count - 1)
                    } else if c == cols - 1 {
                        next.start + (layer * rows + r).min(next.count - 1)
                    } else {
                        span.start + (layer * inner + c - 1) * rows + r
                    };
                    line.particles[index].pos
                };
                let uv = |c: usize, r: usize| {
                    let (u, v) = (c as f32 / (cols - 1) as f32, r as f32 / (rows - 1) as f32);
                    [t.u0 + (t.u1 - t.u0) * u, t.v0 + (t.v1 - t.v0) * v]
                };
                let color = |c: usize| blend(colors.0, colors.1, c as f32 / (cols - 1) as f32);
                // Across the columns and down the rows about each particle.
                let normal = |c: usize, r: usize| {
                    let across = at((c + 1).min(cols - 1), r) - at(c.saturating_sub(1), r);
                    let down = at(c, (r + 1).min(rows - 1)) - at(c, r.saturating_sub(1));
                    across.cross(down).normalize_or_zero()
                };
                for c in 0..cols - 1 {
                    for r in 0..rows - 1 {
                        for (dc, dr) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            let (c, r) = (c + dc, r + dr);
                            out.push(vertex(at(c, r), normal(c, r), THROUGH, color(c), uv(c, r)));
                        }
                    }
                }
            }
        }
    }
    let p = TYPES[line.post_type];
    let sides = [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z, Vec3::X].map(|v| v * ROD);
    for (i, &segment) in line.post_segment.iter().enumerate() {
        let post = &line.segments[segment];
        let top = line.particles[post.start + post.count - 3].pos;
        let foot = line.particles[post.start + post.count - 1].pos;
        let color = line.posts[i].color;
        for k in 0..4 {
            let (u0, u1) = if k % 2 == 0 { (p.u0, p.u1) } else { (p.u1, p.u0) };
            let (n0, n1) = (sides[k] / ROD, sides[k + 1] / ROD);
            out.push(vertex(top + sides[k], n0, 0.0, color, [u0, p.v0]));
            out.push(vertex(foot + sides[k], n0, 0.0, color, [u0, p.v1]));
            out.push(vertex(top + sides[k + 1], n1, 0.0, color, [u1, p.v0]));
            out.push(vertex(foot + sides[k + 1], n1, 0.0, color, [u1, p.v1]));
        }
    }
    out
}

/// Two D3DCOLORs mixed, `t` of the way to `b`.
fn blend(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
    u32::from_le_bytes(std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_formats::fnc::{FncGroup, FncPost};

    fn line(fence_type: u32, post_type: u32) -> Line {
        let posts = (0..3)
            .map(|i| FncPost {
                position: [i as f32 * 3.0, 0.0, 0.0],
                center: [0.0; 3],
                half_extent: [1.0; 3],
                color: 0xff80_8080,
            })
            .collect();
        Line::new(&FncGroup {
            fence_type,
            post_type,
            material: 0,
            rail_material: 1,
            center: [3.0, 0.0, 0.0],
            half_extent: [4.0, 1.0, 1.0],
            posts,
        })
    }

    #[test]
    fn mesh_covers_spans_and_posts() {
        let line = line(0, 4);
        let mesh = mesh(&line);
        // Two spans of 8 quads, three posts of 4 sides.
        assert_eq!(mesh.vertices.len(), (2 * 8 + 3 * 4) * 4);
        assert_eq!(mesh.indices.len(), (2 * 8 + 3 * 4) * 6);
        assert_eq!(mesh.draws.len(), 2);
        assert_eq!(mesh.draws[0].indices, 0..2 * 8 * 6);
        // The tape's first quad starts at the post's top row, 1 m up, u 0 and ends at the next column.
        let v = &mesh.vertices[..4];
        assert_eq!(v[0].position, [0.0, 1.0, 0.0]);
        assert_eq!(v[0].uv0, [0.0, 0.0]);
        assert!((v[1].uv0[0] - 14.0 / 8.0).abs() < 1e-6);
        assert!((v[2].position[1] - 0.926).abs() < 1e-6);
        // The tape at rest faces across the line and lets light through; the posts face out and do not.
        assert!(v.iter().all(|v| v.normal[2].abs() > 0.999 && v.specular == [FENCE, 0.0, THROUGH]));
        // The posts stand 1.1 m.
        let rod = &mesh.vertices[2 * 8 * 4..2 * 8 * 4 + 2];
        assert!((rod[0].position[1] - 1.1).abs() < 1e-6 && rod[1].position[1] == 0.0);
        assert_eq!((rod[0].normal, rod[0].specular), ([1.0, 0.0, 0.0], [FENCE, 0.0, 0.0]));
        assert!(is_fence(&mesh));
        // The vertex count stays when the line is built (the renderer writes into a fixed buffer).
        let mut built = line;
        built.built = true;
        assert_eq!(vertices(&built).len(), mesh.vertices.len());
    }

    #[test]
    fn nets_mesh() {
        let mesh = mesh(&line(2, 5));
        assert_eq!(mesh.vertices.len(), (2 * 8 * 4 + 3 * 4) * 4);
        let mesh = mesh_two_layers();
        assert_eq!(mesh.vertices.len(), (2 * 2 * 8 + 3 * 4) * 4);
    }

    fn mesh_two_layers() -> Mesh {
        mesh(&line(12, 14))
    }

    #[test]
    fn colours_blend() {
        assert_eq!(blend(0xff00_0000, 0xff00_00ff, 0.5), 0xff00_0080);
    }

    #[test]
    fn stand_ins_read_as_textures() {
        // Each kind produces a valid DDS with the right dimensions.
        for (name, size) in [
            ("Mb_fence_tile", (32, 16)),
            ("Mb_fencestolpe", (16, 64)),
            ("fence_pole_red", (8, 8)),
            ("barbed_wire_tile", (32, 8)),
            ("fence_tile01", (32, 16)),
            ("fence_tile03", (16, 16)),
            ("something_new", (32, 16)),
            ("Signs_road", (512, 512)),
        ] {
            let Image::Dds(bytes) = stand_in(name) else { panic!("{name}: no image") };
            let dds = rbr_formats::dds::parse(&bytes).expect("reads");
            assert_eq!((dds.width, dds.height), size, "{name}");
        }
        // The grey pole strip fence lines use (u 0.961..0.992, v 0.031..0.73) is opaque.
        let Image::Dds(bytes) = stand_in("signs_road") else { panic!() };
        let dds = rbr_formats::dds::parse(&bytes).unwrap();
        let top = &dds.levels()[0].data;
        let alpha = |u: f32, v: f32| top[((((v * 512.0) as usize) * 512 + (u * 512.0) as usize) * 4) + 3];
        assert!([0.965, 0.98, 0.99].iter().all(|&u| [0.04, 0.4, 0.72].iter().all(|&v| alpha(u, v) == 255)));
        // Tape has non-zero pixels and some colour variation.
        let Image::Dds(bytes) = stand_in("Mb_fence_tile") else { panic!() };
        let dds = rbr_formats::dds::parse(&bytes).unwrap();
        let top = &dds.levels()[0].data;
        let red = top.chunks_exact(4).filter(|p| p[0] > 150 && p[1] < 80).count();
        let white = top.chunks_exact(4).filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200).count();
        assert!(red > 0, "Mb tape has red bands");
        assert!(white > 0, "Mb tape has white bands");
        // Net has transparent centre.
        let Image::Dds(bytes) = stand_in("fence_tile01") else { panic!() };
        let dds = rbr_formats::dds::parse(&bytes).unwrap();
        let top = &dds.levels()[0].data;
        let transparent = top.chunks_exact(4).filter(|p| p[3] == 0).count();
        assert!(transparent > 0, "net has transparent centre");
        // Barbed wire has transparent pixels.
        let Image::Dds(bytes) = stand_in("barbed_wire_tile") else { panic!() };
        let dds = rbr_formats::dds::parse(&bytes).unwrap();
        let top = &dds.levels()[0].data;
        let transparent = top.chunks_exact(4).filter(|p| p[3] == 0).count();
        assert!(transparent > 0, "barbed wire has transparent gaps");
    }
}
