//! A clipped hedge's section as a real mesh: a long box with a rounded top, one tileable leaf picture
//! ([`crate::hedgeleaf`]) wrapped over its faces. Laid end to end by `hedgeset`, a village's trimmed hedge is one continuous
//! surface (no cards crossing, no seams); the top swells a little along each section and ends at the same height.

use crate::hedgeleaf::{self, Hedge};
use rbr_btb_writer::trees::SourcePart;

/// Picture size, texels: 4 m of a face across (512 texels a metre), 2 m of the profile down, then [`STRIP`] rows of plain
/// colours for the shoots, stems and blades (see [`Swatch`]).
pub const PICTURE: (usize, usize) = (2048, 1152);
/// Rows of the face in the picture; the rest below is the swatch strip.
const FACE_ROWS: usize = 1024;
/// Half-depth of the box at the foot and the profile (share of the height at 1, share of the depth): the sides go up
/// straight, then round over into the top.
const PROFILE: [(f32, f32); 6] = [(1.0, 0.0), (1.0, 0.45), (1.0, 0.86), (0.88, 0.95), (0.55, 0.995), (0.0, 1.0)];
const NORMALS: [(f32, f32); 6] = [(1., 0.), (1., 0.05), (1., 0.1), (0.7, 0.7), (0.3, 0.95), (0., 1.)];
/// Body stations a metre, and a cap's rounding: how far it reaches (m), the shares of its length where stations stand.
const PER_METRE: f32 = 3.;
const CAP_LENGTH: f32 = 0.9;
const CAP_STEPS: [f32; 5] = [0.3, 0.6, 0.82, 0.94, 1.];
/// Share of the depth left at the end of a plain section (sections overlap, so bends round off).
const END_TAPER: f32 = 0.8;
/// How far the face bulges and dents (m) and over how many metres.
const LUMP: f32 = 0.045;

/// Swatch colours in the strip below the face (atlas texels): stem, leaf tip, grass, dry grass.
#[derive(Clone, Copy)]
enum Swatch {
    Stem,
    Leaf,
    Grass,
    Dry,
}

fn swatch_uv(s: Swatch) -> [f32; 2] {
    let i = s as usize;
    [(i as f32 + 0.5) / 4., 0.5 * (PICTURE.1 - FACE_ROWS) as f32 / PICTURE.1 as f32]
}

/// Which ends of a section are rounded off (the row's ends): `.0` the one at -x, `.1` the one at +x.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Caps(pub bool, pub bool);

fn unit(a: u64, b: u64) -> f32 {
    let mut z = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.
}

/// The section of `length` x `height` x `depth` metres in the unit space ([`SourcePart`]: x along in -1..1, y up 0..1, z across)
/// with a picture of its species `seed`, rounded off at the ends `caps` says.
pub fn part(species: &Hedge, seed: usize, length: f32, height: f32, depth: f32, caps: Caps) -> SourcePart {
    let mut rgba = vec![[0u8; 4]; PICTURE.0 * PICTURE.1];
    hedgeleaf::paint_rect(&mut rgba[..PICTURE.0 * FACE_ROWS], PICTURE.0, FACE_ROWS, seed, species, false);
    let strip = |c: [f32; 3]| [c[0] as u8, c[1] as u8, c[2] as u8, 255];
    let swatches = [
        strip([36., 27., 17.]),
        strip([species.accent[0] * 1.15, species.accent[1] * 1.15, species.accent[2] * 1.1]),
        strip([27., 33., 13.]),
        strip([42., 40., 19.]),
    ];
    for y in FACE_ROWS..PICTURE.1 {
        for x in 0..PICTURE.0 {
            rgba[y * PICTURE.0 + x] = swatches[x * 4 / PICTURE.0];
        }
    }
    let texture = (PICTURE.0 as u32, PICTURE.1 as u32, rgba.iter().flatten().copied().collect::<Vec<u8>>());
    let face_v = |m: f32| ((1. - m / 2.).clamp(0., 1.) * FACE_ROWS as f32 + (PICTURE.1 - FACE_ROWS) as f32) / PICTURE.1 as f32;
    // The profile as (z, y) in the unit space, both sides, base to base over the top; v by the metres walked from the middle.
    let half_unit = depth / length;
    let mut ring: Vec<(f32, f32, f32, f32)> = Vec::new(); // z, y (unit), nz, ny
    for (&(d, y), &(nz, ny)) in PROFILE.iter().zip(&NORMALS) {
        ring.push((-d * half_unit, y, -nz, ny));
    }
    for (&(d, y), &(nz, ny)) in PROFILE.iter().zip(&NORMALS).rev().skip(1) {
        ring.push((d * half_unit, y, nz, ny));
    }
    // Metres from the middle of the top along the profile.
    let metres: Vec<f32> = {
        let at = |k: usize| (ring[k].0 * length / 2., ring[k].1 * height);
        let middle = PROFILE.len() - 1;
        let mut walk = vec![0.; ring.len()];
        for k in (0..middle).rev() {
            let (a, b) = (at(k), at(k + 1));
            walk[k] = walk[k + 1] + (a.0 - b.0).hypot(a.1 - b.1);
        }
        for k in middle + 1..ring.len() {
            let (a, b) = (at(k), at(k - 1));
            walk[k] = walk[k - 1] + (a.0 - b.0).hypot(a.1 - b.1);
        }
        walk
    };
    let mut p = SourcePart {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        albedo: Some(texture),
        cut: None,
    };
    // Stations along the section: (t, share of the depth, share of the height). A cap rounds off over CAP_LENGTH metres on
    // an ellipse; a plain end narrows a little so the neighbour's overlap rounds a bend.
    let cap = CAP_LENGTH / length;
    let end_taper = 0.25 / length;
    let lo = if caps.0 { cap } else { end_taper };
    let hi = 1. - if caps.1 { cap } else { end_taper };
    let mut stations: Vec<(f32, f32, f32)> = Vec::new();
    let end = |u: f32, capped: bool| -> (f32, f32) {
        // u: 0 where the end region starts, 1 at the tip.
        if capped {
            let f = (1. - u * u).max(0.).sqrt().max(0.05);
            (f, 1. - 0.45 * (1. - f))
        } else {
            (1. - (1. - END_TAPER) * u * u, 1.)
        }
    };
    if caps.0 {
        for &u in CAP_STEPS.iter().rev() {
            let (f, h) = end(u, true);
            stations.push((cap * (1. - u), f, h));
        }
    } else {
        stations.push((0., end(1., false).0, 1.));
    }
    let body = ((hi - lo) * length * PER_METRE).round().max(1.) as usize;
    stations.extend((0..=body).map(|i| (lo + (hi - lo) * i as f32 / body as f32, 1., 1.)));
    if caps.1 {
        for &u in &CAP_STEPS {
            let (f, h) = end(u, true);
            stations.push((1. - cap * (1. - u), f, h));
        }
    } else {
        stations.push((1., end(1., false).0, 1.));
    }
    let phase: Vec<f32> = (0..6).map(|i| unit(seed as u64 * 31 + 5, i) * std::f32::consts::TAU).collect();
    for &(t, f_depth, f_height) in &stations {
        // The top swells a little over a section and returns to the level at both ends.
        let swell = 1. + 0.03 * (std::f32::consts::PI * t).sin();
        let x = -1. + 2. * t;
        let along = t * length;
        for (k, &(z, y, nz, ny)) in ring.iter().enumerate() {
            // Lumps: the face bulges and dents a few centimetres (more on the top), the foot stays put.
            let side = if k < PROFILE.len() { 0 } else { 3 };
            let wave = 0.5 * (along * 7.3 + phase[side] + y * 5.).sin() + 0.3 * (along * 13.1 + phase[side + 1] - y * 9.).sin()
                + 0.2 * (along * 23. + phase[side + 2] + y * 17.).sin();
            let lump = LUMP * wave * y.min(0.3) / 0.3 * (0.6 + 0.4 * ny);
            let yy = if y > 0.5 { y * swell * f_height } else { y };
            p.positions.push([x, yy + ny * lump / height, z * f_depth + nz * lump * 2. / length]);
            // Half true, half up: foliage is lit as a mass, not as a plank.
            let n = [0., 0.5 * ny + 0.5, 0.5 * nz];
            let l = (n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            p.normals.push([0., n[1] / l, n[2] / l]);
            p.uvs.push([t, face_v(metres[k])]);
        }
    }
    let r = ring.len() as u16;
    for s in 0..stations.len() as u16 - 1 {
        for k in 0..r - 1 {
            let (a, b, c, d) = (s * r + k, s * r + k + 1, (s + 1) * r + k + 1, (s + 1) * r + k);
            p.indices.extend([a, b, c, a, c, d]);
        }
    }
    life(&mut p, seed as u64, length, height, depth, &stations);
    p
}

/// Shoots standing out of the top and the faces (10-30 cm, a few a metre) and grass blades at the foot: thin triangles
/// coloured from the swatch strip.
fn life(p: &mut SourcePart, seed: u64, length: f32, height: f32, depth: f32, stations: &[(f32, f32, f32)]) {
    // Metres -> unit space (x and z span half the length either way).
    let to_unit = |m: [f32; 3]| [m[0] * 2. / length, m[1] / height, m[2] * 2. / length];
    let (first, last) = (stations[0].0, stations[stations.len() - 1].0);
    // A thin triangle is seen from either side and the renderer turns the normal of a back face, so its normal is level (up and
    // down would light one side and black the other): the geometric normal with the height taken out.
    let tri = |p: &mut SourcePart, pts: [[f32; 3]; 3], fallback: [f32; 3], sw: Swatch| {
        let (u, v) = ([0, 1, 2].map(|k| pts[1][k] - pts[0][k]), [0, 1, 2].map(|k| pts[2][k] - pts[0][k]));
        let g = [u[1] * v[2] - u[2] * v[1], u[0] * v[1] - u[1] * v[0]];
        let l = g[0].hypot(g[1]);
        let level = if l > 1e-9 { [g[0] / l, g[1] / l] } else { [0., fallback[2].signum()] };
        let base = p.positions.len() as u16;
        for q in pts {
            p.positions.push(to_unit(q));
            p.normals.push([level[0], 0.0, level[1]]);
            p.uvs.push(swatch_uv(sw));
        }
        p.indices.extend([base, base + 1, base + 2]);
    };
    let along_m = |t: f32| (t - 0.5) * length;
    let top_at = |t: f32| -> (f32, f32) {
        // Depth and height shares at t from the stations (nearest).
        stations.iter().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs())).map_or((1., 1.), |s| (s.1, s.2))
    };
    // Shoots: ~3.5 a metre. Each a tapered stem (two crossed triangles) and a tuft of three leaves at its tip.
    let count = (length * 3.5) as u64;
    for i in 0..count {
        let t = first + (last - first) * unit(seed + 1, i);
        let (fd, fh) = top_at(t);
        // Where on the profile: half on the top, a quarter each on the faces (higher up).
        let pick = unit(seed + 2, i);
        let (side, up) = if pick < 0.5 { (0., 1.) } else { (if pick < 0.75 { -1. } else { 1. }, 0.45 + 0.5 * unit(seed + 3, i)) };
        let (z, y) = if side == 0. {
            ((unit(seed + 4, i) - 0.5) * 0.7 * depth * fd, height * fh * (1. + 0.03 * (std::f32::consts::PI * t).sin()))
        } else {
            (side * 0.5 * depth * fd, height * up * fh)
        };
        let x = along_m(t);
        let len = 0.10 + 0.20 * unit(seed + 5, i);
        // Out along the face's normal, leaning up and a little along the row.
        let out_z = side * 0.8;
        let dir = [(unit(seed + 6, i) - 0.5) * 0.5, (if side == 0. { 1. } else { 0.5 }) + 0.2 * unit(seed + 7, i), out_z];
        let l = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        let d = [dir[0] / l, dir[1] / l, dir[2] / l];
        let base = [x, y - 0.03, z];
        let tip = [x + d[0] * len, y - 0.03 + d[1] * len, z + d[2] * len];
        let n = [0., 1., side];
        let w = 0.012;
        tri(p, [[x - w, base[1], z], [x + w, base[1], z], tip], n, Swatch::Stem);
        tri(p, [[x, base[1], z - w], [x, base[1], z + w], tip], n, Swatch::Stem);
        // The tuft: three small leaves around the tip.
        for j in 0..3u64 {
            let a = (j as f32 + unit(seed + 8, i)) * std::f32::consts::TAU / 3.;
            let r = 0.045 + 0.03 * unit(seed + 9, i * 3 + j);
            let c = [tip[0] + a.cos() * r, tip[1] + 0.02 + a.sin() * r * 0.8, tip[2] + a.sin() * r * 0.6];
            tri(p, [[tip[0] - 0.012, tip[1] - 0.02, tip[2]], [tip[0] + 0.012, tip[1] - 0.02, tip[2]], c], n, Swatch::Leaf);
        }
    }
    // Grass at the foot: tufts of three blades, both faces, every 0.3 m or so.
    let tufts = (length * 3.) as u64;
    for side in [-1f32, 1.] {
        for i in 0..tufts {
            let t = first + (last - first) * (i as f32 + unit(seed + 10 + side as u64, i)) / tufts as f32;
            let (fd, _) = top_at(t);
            let (x, z) = (along_m(t), side * (0.5 * depth * fd + 0.04 * unit(seed + 12, i)));
            let sw = if unit(seed + 13, i) < 0.35 { Swatch::Dry } else { Swatch::Grass };
            for j in 0..3u64 {
                let h = 0.08 + 0.17 * unit(seed + 14, i * 3 + j);
                let lean = (unit(seed + 15, i * 3 + j) - 0.5) * 0.12;
                let (dx, dz) = ((j as f32 - 1.) * 0.025, side * (0.03 + 0.06 * unit(seed + 16, i * 3 + j)));
                tri(
                    p,
                    [[x + dx - 0.008, 0., z], [x + dx + 0.008, 0., z], [x + dx + lean, h, z + dz]],
                    [0., 1., side],
                    sw,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `HEDGE_PICS=dir cargo test -p rbr-track-maker --release dump_pictures -- --ignored`: each species' picture (the face
    /// cropped to its left half and the strip) as `dir/NAME.png`, for looking at.
    #[test]
    #[ignore]
    fn dump_pictures() {
        let Some(dir) = std::env::var_os("HEDGE_PICS") else { return };
        for (name, look) in [("beech", hedgeleaf::BEECH), ("privet", hedgeleaf::PRIVET), ("conifer", hedgeleaf::CONIFER), ("hornbeam", hedgeleaf::HORNBEAM)] {
            let part = part(&look, 0, 4., 1.6, 0.8, Caps(false, false));
            let (w, h, rgba) = part.albedo.unwrap();
            let (cw, ch) = (1024usize, h as usize);
            let mut crop = Vec::new();
            for y in 0..ch {
                crop.extend(rgba[(y * w as usize) * 4..(y * w as usize + cw) * 4].iter().enumerate().map(|(i, &c)| if i % 4 == 3 { c } else { c.saturating_mul(5) }));
            }
            let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
            let mut enc = png::Encoder::new(file, cw as u32, ch as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&crop).unwrap();
        }
    }
}
