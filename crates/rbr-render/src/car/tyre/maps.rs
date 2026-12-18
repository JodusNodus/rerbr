//! A made tyre's maps (ours): for the tread one pitch of the kind's [`Tread`], for the wall half the way round,
//! each a colour map (its alpha the specular strength, as a car face with a normal map takes it, `shader.wgsl`) and a
//! normal map from a height drawn in metres.
//!
//! The tread's map follows its geometry: the tops' rounded edges, their cuts, sipes and studs, the darker floor. The
//! wall carries a rim protector, raised painted lettering ([`MAKER`] and the kind's name), a serrated band and fine
//! rings. The maps are drawn for a tyre of [`BAND_HALF`], [`WALL_ALONG`] and [`WALL_HEIGHT`]; another size stretches
//! them.

use super::letters;
use super::tread::Tread;
use super::Kind;
use rbr_formats::dds;

/// The name on the wall: ours, no maker's.
pub const MAKER: &str = "RERBR";
/// The sizes the maps are drawn for, m: half the tread's band, the wall map's length round the tyre and the wall's
/// height from the bead to the band.
const BAND_HALF: f32 = 0.11;
const WALL_ALONG: f32 = 1.0;
const WALL_HEIGHT: f32 = 0.1;
/// The maps' texels: the tread's pitch by its band, the wall's length by its height.
const TREAD_TEXELS: (usize, usize) = (128, 512);
const WALL_TEXELS: (usize, usize) = (2048, 256);

/// The rubber's colour (sRGB bytes) and specular strength: a tread's top, its floor, and the wall.
const TOP: (f32, f32) = (58.0, 0.2);
const FLOOR: (f32, f32) = (24.0, 0.08);
const WALL: (f32, f32) = (48.0, 0.26);
/// How much bluer than grey the rubber is, of 255: the stages' light is warm, and fresh rubber is not brown.
const COOL: f32 = 5.0;
/// The paint on the lettering: its colour where it holds and its specular strength.
const PAINT: (f32, f32) = (226.0, 0.1);
/// A stud's pin: its colour, specular strength, radius and height, m, and its rubber boss's radius.
const PIN: ([f32; 3], f32) = ([196.0, 198.0, 204.0], 0.95);
const PIN_RADIUS: f32 = 0.0013;
const PIN_HEIGHT: f32 = 0.0009;
const BOSS_RADIUS: f32 = 0.0032;
/// A top's edge: how far it drops and over what width, m.
const EDGE_DROP: f32 = 0.0007;
const EDGE_WIDTH: f32 = 0.0016;
/// A cut's depth in the height map, its half width along the tyre, m, and its lean, m along for each across (to
/// the back on both halves).
const CUT_DEPTH: f32 = 0.0012;
const CUT_HALF: f32 = 0.002;
const CUT_LEAN: f32 = 0.3;
/// A sipe's depth in the height map and its half width, m.
const SIPE_DEPTH: f32 = 0.0007;
const SIPE_HALF: f32 = 0.0004;

/// A map's texels, R, G, B, A each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Map {
    /// The map as a `.dds` with its mip chain.
    pub fn dds(&self) -> Vec<u8> {
        let file = dds::rgba8_file(self.width as u32, self.height as u32, &self.rgba);
        dds::with_mips(&file).unwrap_or(file)
    }
}

/// What is drawn at each texel: the surface's height, m, its colour (sRGB, 0 to 255) and its specular strength.
struct Canvas {
    width: usize,
    height: usize,
    /// A texel's size, m.
    texel: [f32; 2],
    heights: Vec<f32>,
    colours: Vec<[f32; 3]>,
    gloss: Vec<f32>,
}

impl Canvas {
    fn new((width, height): (usize, usize), metres: [f32; 2]) -> Canvas {
        Canvas {
            width,
            height,
            texel: [metres[0] / width as f32, metres[1] / height as f32],
            heights: vec![0.0; width * height],
            colours: vec![[0.0; 3]; width * height],
            gloss: vec![0.0; width * height],
        }
    }

    /// The colour map and the normal map; the height wraps along `u`.
    fn maps(&self) -> [Map; 2] {
        let (w, h) = (self.width, self.height);
        let mut colour = Vec::with_capacity(4 * w * h);
        let mut normal = Vec::with_capacity(4 * w * h);
        let byte = |x: f32| x.round().clamp(0.0, 255.0) as u8;
        for j in 0..h {
            for i in 0..w {
                let at = |i: usize, j: usize| self.heights[j * w + i];
                let dx = (at((i + 1) % w, j) - at((i + w - 1) % w, j)) / (2.0 * self.texel[0]);
                let dy = (at(i, (j + 1).min(h - 1)) - at(i, j.saturating_sub(1))) / (2.0 * self.texel[1]);
                let n = glam::Vec3::new(-dx, -dy, 1.0).normalize();
                normal.extend([byte(127.5 + 127.5 * n.x), byte(127.5 + 127.5 * n.y), byte(127.5 + 127.5 * n.z), 255]);
                let k = j * w + i;
                colour.extend(self.colours[k].map(byte));
                colour.push(byte(255.0 * self.gloss[k]));
            }
        }
        [Map { width: w, height: h, rgba: colour }, Map { width: w, height: h, rgba: normal }]
    }
}

/// The colour and the normal map of one pitch of `tread`: `u` along the pitch, `v` from the band's inner end (0) to
/// its outer (1).
pub fn tread(tread: &Tread) -> [Map; 2] {
    let mut canvas = Canvas::new(TREAD_TEXELS, [tread.pitch, 2.0 * BAND_HALF]);
    let (w, h) = TREAD_TEXELS;
    // A whole count of sipes on the pitch, so the map repeats.
    let sipes = (tread.sipes > 0.0).then(|| tread.pitch / (tread.pitch / tread.sipes).round().max(1.0));
    // A shallow tread is a cut slick: its tops are smoother than a block tread's.
    let (top, top_gloss) = if tread.depth < 0.004 { (TOP.0 - 6.0, TOP.1 + 0.12) } else { TOP };
    for j in 0..h {
        for i in 0..w {
            let (u, v) = ((i as f32 + 0.5) / w as f32, 2.0 * (j as f32 + 0.5) / h as f32 - 1.0);
            let inside = tread.inside(u, v, tread.pitch, BAND_HALF);
            let grain = noise(u * 48.0, v * 160.0, 48, 7) - 0.5;
            let k = j * w + i;
            if inside < 0.0 {
                canvas.heights[k] = -EDGE_DROP;
                let tone = FLOOR.0 + 5.0 * grain;
                canvas.colours[k] = [tone, tone, tone + COOL];
                canvas.gloss[k] = FLOOR.1;
                continue;
            }
            let edge = smooth(inside / EDGE_WIDTH);
            let mut height = -EDGE_DROP * (1.0 - edge) + 0.00005 * grain;
            // The edge is scuffed a little lighter than the top.
            let mut tone = top + 7.0 * (1.0 - edge) + 6.0 * grain;
            let mut gloss = top_gloss;
            if let Some(spacing) = sipes.filter(|_| inside > 0.002) {
                // A sipe runs across the block in a zigzag.
                let zig = 0.0009 * triangle(v * BAND_HALF / 0.005);
                let from_line = (((u * tread.pitch + zig) / spacing).fract() - 0.5).abs() * spacing;
                let cut = 1.0 - smooth((from_line - SIPE_HALF * 0.4) / SIPE_HALF);
                height -= SIPE_DEPTH * cut;
                tone -= 16.0 * cut;
            }
            for [cut_u, cut_v, half] in &tread.cuts {
                let dv = (v - cut_v) * BAND_HALF;
                let du = (u - cut_u - (u - cut_u).round()) * tread.pitch + CUT_LEAN * dv * cut_v.signum();
                let cut = 1.0 - smooth(0.5 + (du.abs() - CUT_HALF).max(dv.abs() - half) / 0.0006);
                height -= CUT_DEPTH * cut;
                tone += (FLOOR.0 - tone) * cut;
                gloss += (FLOOR.1 - gloss) * cut;
            }
            let mut colour = [tone, tone, tone + COOL];
            for [stud_u, stud_v] in &tread.studs {
                let du = (u - stud_u - (u - stud_u).round()) * tread.pitch;
                let r = du.hypot((v - stud_v) * BAND_HALF);
                if r < BOSS_RADIUS {
                    height += 0.0004 * smooth((BOSS_RADIUS - r) / (BOSS_RADIUS - PIN_RADIUS));
                }
                let pin = 1.0 - smooth((r - PIN_RADIUS) / 0.0003);
                height += PIN_HEIGHT * pin;
                colour = std::array::from_fn(|c| colour[c] + (PIN.0[c] - colour[c]) * pin);
                gloss += (PIN.1 - gloss) * pin;
            }
            canvas.heights[k] = height;
            canvas.colours[k] = colour;
            canvas.gloss[k] = gloss;
        }
    }
    canvas.maps()
}

/// The colour and the normal map of `kind`'s wall: `u` half the way round the tyre, `v` from the bead (0) to the
/// tread's band (1), the letters' feet towards the bead.
pub fn wall(kind: Kind) -> [Map; 2] {
    let mut canvas = Canvas::new(WALL_TEXELS, [WALL_ALONG, WALL_HEIGHT]);
    let (w, h) = WALL_TEXELS;
    // A ridge `high` and `wide` about `at`, m.
    let ridge = |y: f32, at: f32, wide: f32, high: f32| high * smooth(1.0 - ((y - at) / (wide / 2.0)).abs());
    // The serrated band's ribs: a whole count round the map.
    let ribs = (WALL_ALONG / 0.0024).round();
    for j in 0..h {
        for i in 0..w {
            let (x, y) = ((i as f32 + 0.5) / w as f32 * WALL_ALONG, (j as f32 + 0.5) / h as f32 * WALL_HEIGHT);
            let k = j * w + i;
            // The rim protector, two fine rings over it, a ring under the shoulder.
            let mut height =
                ridge(y, 0.011, 0.012, 0.0016) + ridge(y, 0.022, 0.0016, 0.0004) + ridge(y, 0.0255, 0.0016, 0.0004)
                    - ridge(y, 0.091, 0.002, 0.0005);
            // The serrated band, in two arcs between the names.
            let band = smooth((y - 0.062) / 0.001) * smooth((0.082 - y) / 0.001);
            let arc = smooth(8.0 - 64.0 * ((x / WALL_ALONG * 2.0).fract() - 0.5).abs());
            let rib = 0.5 + 0.5 * (x / WALL_ALONG * ribs * std::f32::consts::TAU).cos();
            height += 0.0003 * band * arc * rib;
            let scuff = noise(x * 60.0, y * 60.0, 60, 3) - 0.5;
            let grain = noise(x * 700.0, y * 700.0, 700, 5) - 0.5;
            height += 0.00004 * grain;
            let tone = WALL.0 + 6.0 * scuff + 4.0 * grain - 3.0 * band * arc * (1.0 - rib);
            canvas.heights[k] = height;
            canvas.colours[k] = [tone, tone, tone + COOL];
            canvas.gloss[k] = WALL.1 + 0.08 * scuff;
        }
    }
    // The lettering, raised and painted as a rally tyre's is: the maker's name large under the shoulder on one
    // quarter, the kind's small over the rim on the other.
    for (text, middle, foot, cap) in [(MAKER, 0.25, 0.05, 0.032), (kind.name(), 0.75, 0.031, 0.013)] {
        let (segments, width) = letters::line(text, 0.16);
        let (stroke, rise) = (0.1 * cap, 0.0008);
        let left = middle * WALL_ALONG - width * cap / 2.0;
        let columns = ((left - 2.0 * stroke) / canvas.texel[0]) as usize
            ..((left + width * cap + 2.0 * stroke) / canvas.texel[0]) as usize;
        let rows = ((foot - 2.0 * stroke) / canvas.texel[1]) as usize
            ..(((foot + cap + 2.0 * stroke) / canvas.texel[1]) as usize).min(h);
        for j in rows {
            for i in columns.clone() {
                let (x, y) = ((i as f32 + 0.5) * canvas.texel[0], (j as f32 + 0.5) * canvas.texel[1]);
                let from_stroke = letters::distance(&segments, [(x - left) / cap, (y - foot) / cap]) * cap;
                let raised = 1.0 - smooth((from_stroke - stroke) / 0.0005);
                let k = j * w + i % w;
                canvas.heights[k] += rise * raised;
                // Worn thin in patches.
                let held = raised * (0.55 + 0.45 * smooth(2.0 * noise(x * 240.0, y * 240.0, 240, 11) - 0.3));
                for c in &mut canvas.colours[k] {
                    *c += (PAINT.0 - *c) * held;
                }
                canvas.gloss[k] += (PAINT.1 - canvas.gloss[k]) * held;
            }
        }
    }
    canvas.maps()
}

/// 0 below 0, 1 above 1, a smooth step between.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A triangle wave of period 1 from -1 to 1.
fn triangle(t: f32) -> f32 {
    4.0 * (t - (t + 0.5).floor()).abs() - 1.0
}

/// Value noise, 0 to 1, of period `period` along `x`.
fn noise(x: f32, y: f32, period: u32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - x0), smooth(y - y0));
    let corner = |dx: i64, dy: i64| {
        let ix = (x0 as i64 + dx).rem_euclid(i64::from(period.max(1))) as u32;
        let iy = (y0 as i64 + dy) as u32;
        let mut n = ix.wrapping_mul(0x9e37_79b1) ^ iy.wrapping_mul(0x85eb_ca6b) ^ seed.wrapping_mul(0xc2b2_ae35);
        n ^= n >> 15;
        n = n.wrapping_mul(0x2c1b_3c6d);
        n ^= n >> 12;
        (n & 0xffff) as f32 / 65535.0
    };
    let low = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * fx;
    let high = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * fx;
    low + (high - low) * fy
}

#[cfg(test)]
mod tests {
    use super::super::tread;
    use super::*;

    #[test]
    fn the_tread_maps_repeat_along_the_pitch_and_mark_the_floor() {
        for kind in Kind::ALL {
            let design = tread::tread(kind);
            let [colour, normal] = tread(&design);
            assert_eq!((colour.width, colour.height), TREAD_TEXELS);
            assert_eq!(colour.rgba.len(), 4 * TREAD_TEXELS.0 * TREAD_TEXELS.1);
            assert_eq!(normal.rgba.len(), colour.rgba.len());
            // Raised rubber is lighter than the floor.
            let tones: Vec<u8> = colour.rgba.chunks_exact(4).map(|t| t[0]).collect();
            assert!(tones.iter().any(|t| *t < 36) && tones.iter().any(|t| *t > 44), "{kind:?}");
            // The normals are unit and mostly straight up.
            let up = normal.rgba.chunks_exact(4).filter(|t| t[2] > 250).count();
            assert!(up > normal.rgba.len() / 4 / 2, "{kind:?}");
            assert!(dds::parse(&colour.dds()).is_ok() && dds::parse(&normal.dds()).is_ok());
        }
        // Only the snow tyre has bright studs.
        let bright = |kind| tread(&tread::tread(kind))[0].rgba.chunks_exact(4).filter(|t| t[0] > 150).count();
        assert!(bright(Kind::Snow) > 20);
        assert_eq!(bright(Kind::GravelDry), 0);
    }

    #[test]
    fn the_wall_map_holds_raised_letters() {
        let [colour, normal] = wall(Kind::GravelWet);
        assert_eq!((colour.width, colour.height), WALL_TEXELS);
        // The lettering's rows (the kind's, the maker's) have slopes the plain rows over the rings do not.
        let (w, h) = WALL_TEXELS;
        let sloped = |row: usize| (0..w).filter(|i| normal.rgba[4 * (row * w + i)].abs_diff(128) > 12).count();
        assert!(
            sloped(h * 35 / 100) > 40 && sloped(h * 55 / 100) > 20,
            "{} {}",
            sloped(h * 35 / 100),
            sloped(h * 55 / 100)
        );
        assert!(sloped(h * 20 / 100) < 10, "{}", sloped(h * 20 / 100));
        assert_ne!(wall(Kind::Snow)[0], colour);
    }

    #[test]
    fn the_noise_repeats_along_its_period() {
        for k in 0..50 {
            let (x, y) = (k as f32 * 0.37, k as f32 * 0.91);
            assert!((noise(x, y, 16, 1) - noise(x + 16.0, y, 16, 1)).abs() < 1e-4);
            assert!((0.0..=1.0).contains(&noise(x, y, 16, 1)));
        }
    }
}
