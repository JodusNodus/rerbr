//! A clipped hedge's section as a real mesh: a long box with a rounded top, one tileable leaf picture
//! ([`crate::hedgeleaf`]) wrapped over its faces. Laid end to end by `hedgeset`, a village's trimmed hedge is one continuous
//! surface (no cards crossing, no seams); the top swells a little along each section and ends at the same height.

use crate::hedgeleaf::{self, Hedge};
use rbr_btb_writer::trees::SourcePart;

/// The face's picture, texels: 4 m of a face across (512 texels a metre), 2 m of the profile down.
const FACE: (usize, usize) = (2048, 1024);
/// The leafy tufts below it: 8 x 2 cells of [`hedgeleaf::CELL`] texels, alpha-cut; the last cell is the swatches' (no tuft).
const FRINGE: (usize, usize) = (2048, 512);
/// The whole picture: the face over the tufts.
pub const PICTURE: (usize, usize) = (FACE.0, FACE.1 + FRINGE.1);
/// Half-depth of the box at the foot and the profile (share of the height at 1, share of the depth): the sides go up
/// straight, then round over into the top.
const PROFILE: [(f32, f32); 6] = [(1.0, 0.0), (1.0, 0.45), (1.0, 0.86), (0.88, 0.95), (0.55, 0.995), (0.0, 1.0)];
const NORMALS: [(f32, f32); 6] = [(1., 0.), (1., 0.05), (1., 0.1), (0.7, 0.7), (0.3, 0.95), (0., 1.)];
/// Body stations a metre, and a cap's rounding: how far it reaches (m), the shares of its length where stations stand.
const PER_METRE: f32 = 4.;
const CAP_LENGTH: f32 = 0.9;
const CAP_STEPS: [f32; 5] = [0.3, 0.6, 0.82, 0.94, 1.];
/// Share of the depth left at the end of a plain section (sections overlap, so bends round off).
const END_TAPER: f32 = 0.8;
/// Share of the section's height the hull itself reaches: the tufts standing on it make the rest of the crown.
const HULL_TOP: f32 = 0.9;
/// How far the face bulges and dents (m), and how much more a rough hedge's (at `shag` 1: billows of leaf, not a cut face).
const LUMP: f32 = 0.07;
const ROUGH_LUMP: f32 = 1.5;
/// Bare sprigs and crowns a metre over a rough hedge's top, at least (at `shag` 1).
const SPRIGS: f32 = 1.2;

/// How a section's height, depth and lean wander along it: slow sines of 1-3 m (zero over the first 0.8 m of a plain end, so
/// neighbours meet; a capped end rounds off by itself).
struct Shape {
    phase: [f32; 8],
    length: f32,
    caps: Caps,
    /// The species' [`Hedge::shag`]: how much rougher than a clipped hedge.
    shag: f32,
}

impl Shape {
    fn new(seed: usize, length: f32, caps: Caps, shag: f32) -> Self {
        Self {
            phase: std::array::from_fn(|i| unit(seed as u64 * 31 + 5, i as u64) * std::f32::consts::TAU),
            length,
            caps,
            shag,
        }
    }

    /// Height factor, depth factor and the top's lean across (m) at `t` (0..1 along the section).
    fn at(&self, t: f32) -> (f32, f32, f32) {
        let along = t * self.length;
        let ramp = |d: f32, capped: bool| if capped { 1. } else { (d / 0.8).clamp(0., 1.) };
        let (a, b) = (ramp(along, self.caps.0), ramp(self.length - along, self.caps.1));
        let e = a.min(b);
        let e = e * e * (3. - 2. * e) * (1. + 0.2 * self.shag);
        // A shaggy hedge's top swings further than a clipped one's, but in short ragged steps (a third of a metre to a metre)
        // more than long swells: slopes of 2-3 m read as a run of ridges.
        let rough = 1. + 1. * self.shag;
        let w = |period: f32, p: f32| (along * std::f32::consts::TAU / period + self.phase[p as usize]).sin();
        let step = unit(self.phase[0].to_bits() as u64, (along * 3.).round() as u64 + 900) * 2. - 1.;
        // Rounded billows (|sin|: domes with sharp gaps) of 0.65-1.85 m over the steps: a flail-cut or grown hedge's top is
        // masses of leaf, and steps alone read as a cut wall (v49).
        let billow = (0.5 * w(1.3, 6.).abs() + 0.3 * w(2.3, 7.).abs() + 0.2 * w(3.7, 1.).abs()) * 2. - 1.;
        let fine = self.shag * (0.04 * w(0.9, 6.) + 0.08 * billow + 0.1 * step);
        (
            1. + e * (rough * (0.06 * w(1.2, 0.) + 0.03 * w(2.1, 1.) + 0.015 * w(3.3, 2.)) + fine),
            1. + e * (0.10 * w(1.6, 3.) + 0.06 * w(0.9, 4.)),
            e * 0.06 * w(2.6, 5.),
        )
    }
}

/// Where a shoot, a leaf tip or a blade takes its colour: a plain block of the picture's lowest rows (the foot of the face,
/// hidden by the grass), [`SWATCH`] texels each.
#[derive(Clone, Copy)]
enum Swatch {
    Stem,
    Leaf,
    Grass,
    Dry,
}

fn swatch_uv(s: Swatch) -> [f32; 2] {
    let i = s as usize;
    let (x, y) = swatch_origin();
    [(x as f32 + SWATCH * i as f32 + SWATCH / 2.) / PICTURE.0 as f32, (y as f32 + SWATCH / 2.) / PICTURE.1 as f32]
}

const SWATCH: f32 = 48.;

/// Top left texel of the swatch row: the middle of the tuft sheet's last cell.
fn swatch_origin() -> (usize, usize) {
    let c = hedgeleaf::CELL;
    (FRINGE.0 - c + (c - 4 * SWATCH as usize) / 2, PICTURE.1 - c + (c - SWATCH as usize) / 2)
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

/// A species' picture: the face (opaque, tiles sideways) over the sheet of alpha-cut tufts, of photographed `leaves` if given.
pub fn picture(species: &Hedge, seed: usize, leaves: Option<&hedgeleaf::Leaves>) -> Vec<[u8; 4]> {
    let mut rgba = vec![[0u8; 4]; PICTURE.0 * PICTURE.1];
    hedgeleaf::paint_rect(&mut rgba[..FACE.0 * FACE.1], FACE.0, FACE.1, seed, species, false, leaves);
    hedgeleaf::paint_fringe(&mut rgba[FACE.0 * FACE.1..], FRINGE.0, FRINGE.1, seed, species, leaves);
    // The swatches: stem, leaf tip, grass, dry grass (atlas texels, as the leaves').
    let colours = [
        [52., 40., 25.],
        [species.accent[0] * 1.25, species.accent[1] * 1.25, species.accent[2] * 1.2],
        [30., 38., 15.],
        [46., 43., 21.],
    ];
    let (x0, y0) = swatch_origin();
    for (i, c) in colours.iter().enumerate() {
        for y in y0..y0 + SWATCH as usize {
            for x in x0 + i * SWATCH as usize..x0 + (i + 1) * SWATCH as usize {
                rgba[y * PICTURE.0 + x] = [c[0] as u8, c[1] as u8, c[2] as u8, 255];
            }
        }
    }
    rgba
}

/// The section of `length` x `height` x `depth` metres in the unit space ([`SourcePart`]: x along in -1..1, y up 0..1, z across)
/// wearing `pic` ([`picture`]), of the form `shape` (its own lumps, bulges and tufts), rounded off at the ends `caps` says,
/// as rough as `shag` ([`Hedge::shag`]: a field hedge's tufts are more, bigger and lean further out), with `crowns` bare
/// twig crowns a metre standing out of the top (a rough hedge's picture only: [`hedgeleaf::CROWN_FROM`]).
#[allow(clippy::too_many_arguments)]
pub fn part(
    pic: &[[u8; 4]],
    shape: usize,
    length: f32,
    height: f32,
    depth: f32,
    caps: Caps,
    shag: f32,
    crowns: f32,
) -> SourcePart {
    let seed = shape;
    let texture = (PICTURE.0 as u32, PICTURE.1 as u32, pic.iter().flatten().copied().collect::<Vec<u8>>());
    // The game reads v down the picture from its first row (the card renderer and the viewer alike): the top of the profile is row 0.
    let face_v = |m: f32| (m / 2.).clamp(0., 1.) * FACE.1 as f32 / PICTURE.1 as f32;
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
    let shape = Shape::new(seed, length, caps, shag);
    let phase: Vec<f32> = (0..6).map(|i| unit(seed as u64 * 31 + 5, i) * std::f32::consts::TAU).collect();
    for &(t, f_depth, f_height) in &stations {
        let (h_mul, d_mul, lean) = shape.at(t);
        let x = -1. + 2. * t;
        let along = t * length;
        for (k, &(z, y, nz, ny)) in ring.iter().enumerate() {
            // Lumps: the face bulges and dents a few centimetres (more on the top), the foot stays put.
            let side = if k < PROFILE.len() { 0 } else { 3 };
            let wave = 0.5 * (along * 7.3 + phase[side] + y * 5.).sin()
                + 0.3 * (along * 13.1 + phase[side + 1] - y * 9.).sin()
                + 0.2 * (along * 23. + phase[side + 2] + y * 17.).sin();
            let lump = LUMP * (1. + ROUGH_LUMP * shag) * wave * y.min(0.3) / 0.3 * (0.6 + 0.4 * ny);
            let yy = y * (1. + (h_mul * f_height * HULL_TOP - 1.) * ((y - 0.3) / 0.4).clamp(0., 1.));
            p.positions.push([
                x,
                yy + ny * lump / height,
                z * f_depth * d_mul + (nz * lump + lean * y * y) * 2. / length,
            ]);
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
    life(&mut p, seed as u64, [length, height, depth], &stations, &shape);
    fringe(&mut p, seed as u64, [length, height, depth], &stations, &shape, crowns);
    p
}

/// Shoots standing out of the top and the faces (10-30 cm, a few a metre) and grass blades at the foot: thin triangles
/// coloured from spots of the face picture ([`Swatch`]).
fn life(p: &mut SourcePart, seed: u64, [length, height, depth]: [f32; 3], stations: &[(f32, f32, f32)], shape: &Shape) {
    // Metres -> unit space (x and z span half the length either way).
    let to_unit = |m: [f32; 3]| [m[0] * 2. / length, m[1] / height, m[2] * 2. / length];
    let (first, last) = (stations[0].0, stations[stations.len() - 1].0);
    // A thin triangle's normal is straight up: with the face's own (level) normal the sun, low in November, leaves one side black.
    let tri = |p: &mut SourcePart, pts: [[f32; 3]; 3], sw: Swatch| {
        let base = p.positions.len() as u16;
        for q in pts {
            p.positions.push(to_unit(q));
            p.normals.push([0., 1., 0.]);
            p.uvs.push(swatch_uv(sw));
        }
        p.indices.extend([base, base + 1, base + 2]);
    };
    let along_m = |t: f32| (t - 0.5) * length;
    let top_at = |t: f32| -> (f32, f32) {
        // Depth and height shares at t from the stations (nearest).
        let (_, fd, fh) = nearest(stations, t);
        let (hm, dm, _) = shape.at(t);
        (fd * dm, fh * hm * HULL_TOP)
    };
    // Shoots: ~3.5 a metre. Each a tapered stem (two crossed triangles) and a tuft of three leaves at its tip.
    let count = (length * 3.5) as u64;
    for i in 0..count {
        let t = first + (last - first) * unit(seed + 1, i);
        let (fd, fh) = top_at(t);
        // Where on the profile: half on the top, a quarter each on the faces (higher up).
        let pick = unit(seed + 2, i);
        let (side, up) =
            if pick < 0.5 { (0., 1.) } else { (if pick < 0.75 { -1. } else { 1. }, 0.45 + 0.5 * unit(seed + 3, i)) };
        let (z, y) = if side == 0. {
            ((unit(seed + 4, i) - 0.5) * 0.7 * depth * fd, height * fh)
        } else {
            (side * 0.5 * depth * fd, height * up * fh)
        };
        let x = along_m(t);
        let len = 0.10 + 0.20 * unit(seed + 5, i);
        // Out along the face's normal, leaning up and a little along the row.
        let out_z = side * 0.8;
        let dir =
            [(unit(seed + 6, i) - 0.5) * 0.5, (if side == 0. { 1. } else { 0.5 }) + 0.2 * unit(seed + 7, i), out_z];
        let l = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        let d = [dir[0] / l, dir[1] / l, dir[2] / l];
        let base = [x, y - 0.03, z];
        let tip = [x + d[0] * len, y - 0.03 + d[1] * len, z + d[2] * len];
        let w = 0.012;
        tri(p, [[x - w, base[1], z], [x + w, base[1], z], tip], Swatch::Stem);
        tri(p, [[x, base[1], z - w], [x, base[1], z + w], tip], Swatch::Stem);
        // The tuft: three small leaves around the tip.
        for j in 0..3u64 {
            let a = (j as f32 + unit(seed + 8, i)) * std::f32::consts::TAU / 3.;
            let r = 0.022 + 0.02 * unit(seed + 9, i * 3 + j);
            let c = [tip[0] + a.cos() * r, tip[1] + 0.02 + a.sin() * r * 0.8, tip[2] + a.sin() * r * 0.6];
            tri(p, [[tip[0] - 0.012, tip[1] - 0.02, tip[2]], [tip[0] + 0.012, tip[1] - 0.02, tip[2]], c], Swatch::Leaf);
        }
    }
    // Grass at the foot: tufts of two blades, both faces, every 0.5 m or so.
    let tufts = (length * 2.) as u64;
    for side in [-1f32, 1.] {
        for i in 0..tufts {
            let t = first + (last - first) * (i as f32 + unit(seed + 10 + side as u64, i)) / tufts as f32;
            let (fd, _) = top_at(t);
            let (x, z) = (along_m(t), side * (0.5 * depth * fd + 0.04 * unit(seed + 12, i)));
            let sw = if unit(seed + 13, i) < 0.35 { Swatch::Dry } else { Swatch::Grass };
            for j in 0..2u64 {
                let h = 0.08 + 0.17 * unit(seed + 14, i * 3 + j);
                let lean = (unit(seed + 15, i * 3 + j) - 0.5) * 0.12;
                let (dx, dz) = ((j as f32 - 0.5) * 0.04, side * (0.03 + 0.06 * unit(seed + 16, i * 3 + j)));
                tri(p, [[x + dx - 0.008, 0., z], [x + dx + 0.008, 0., z], [x + dx + lean, h, z + dz]], sw);
            }
        }
    }
}

/// Quads with ids from this on take a crown cell of the sheet.
const CROWN_ID: u64 = 1 << 40;

fn nearest(stations: &[(f32, f32, f32)], t: f32) -> (f32, f32, f32) {
    stations.iter().copied().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs())).unwrap_or((t, 1., 1.))
}

/// Quads of the picture's alpha-cut tufts ([`hedgeleaf::paint_fringe`]) standing out of the top and the faces and at the
/// foot: the silhouette's leafy edge. Some across the row (seen along the road), some along it, some leaning out of the
/// faces; sized and spaced by hash, bigger where the row grows taller, smaller towards a capped end.
fn fringe(
    p: &mut SourcePart,
    seed: u64,
    [length, height, depth]: [f32; 3],
    stations: &[(f32, f32, f32)],
    shape: &Shape,
    crowns: f32,
) {
    let to_unit = |m: [f32; 3]| [m[0] * 2. / length, m[1] / height, m[2] * 2. / length];
    let (first, last) = (stations[0].0, stations[stations.len() - 1].0);
    let cells_across = FRINGE.0 / hedgeleaf::CELL;
    let cells = cells_across * (FRINGE.1 / hedgeleaf::CELL) - 1;
    // A rough hedge's sheet: leafy tufts first, bare crowns after.
    let tufts = if shape.shag > 0. { hedgeleaf::CROWN_FROM } else { cells };
    let inset = 3.;
    let quad = |p: &mut SourcePart,
                id: u64,
                base: [f32; 3],
                dir: [f32; 3],
                out: [f32; 2],
                tilt: f32,
                w: f32,
                h: f32,
                lift: f32| {
        let (from, to) = if id >= CROWN_ID { (tufts, cells) } else { (0, tufts) };
        let cell = from + (unit(id, 90) * (to - from) as f32) as usize % (to - from).max(1);
        let (cx, cy) = ((cell % cells_across) as f32, (cell / cells_across) as f32);
        let c = hedgeleaf::CELL as f32;
        let (u0, u1) = ((cx * c + inset) / PICTURE.0 as f32, ((cx + 1.) * c - inset) / PICTURE.0 as f32);
        let y0 = FACE.1 as f32 + cy * c;
        let (v_top, v_bottom) = ((y0 + inset) / PICTURE.1 as f32, (y0 + c - inset) / PICTURE.1 as f32);
        let flip = unit(id, 91) < 0.5;
        let up = [out[0] * tilt.sin(), tilt.cos(), out[1] * tilt.sin()];
        let corner = |side: f32, rise: f32| {
            [
                base[0] + dir[0] * side * w / 2. + up[0] * rise * h,
                base[1] + dir[1] * side * w / 2. + up[1] * rise * h,
                base[2] + dir[2] * side * w / 2. + up[2] * rise * h,
            ]
        };
        let first_index = p.positions.len() as u16;
        for (side, rise, u, v) in
            [(-1., 0., u0, v_bottom), (1., 0., u1, v_bottom), (1., 1., u1, v_top), (-1., 1., u0, v_top)]
        {
            let u = if flip { u0 + u1 - u } else { u };
            p.positions.push(to_unit(corner(side, rise)));
            // Lit as the face it leans out of (`lift` how much of it is up), the colour's own shading kept.
            let n = [out[0] * (1. - lift), lift, out[1] * (1. - lift)];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            p.normals.push([n[0] / l, n[1] / l, n[2] / l]);
            p.uvs.push([u, v]);
        }
        let i = first_index;
        p.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    };
    let along_m = |t: f32| (t - 0.5) * length;
    let place = |t: f32| {
        let (_, fd, fh) = nearest(stations, t);
        let (hm, dm, lean) = shape.at(t);
        (fd * dm, fh * hm * HULL_TOP, lean)
    };
    let rough = 1. + shape.shag;
    let per = |rate: f32| (length * rate * rough) as u64;
    let jit = |t: u64, n: u64, k: u64| unit(seed * 1000 + t, n * 131 + k);
    // 1: on the top, along the row, leaning out to either side.
    for i in 0..per(9.) {
        let t = first + (last - first) * (i as f32 + jit(1, i, 0)) / per(9.) as f32;
        let (fd, fh, lean) = place(t);
        let big = if jit(1, i, 1) < 0.15 { 1.3 } else { 1. };
        let size = (0.8 + 0.7 * jit(1, i, 2)) * big * (1. + 0.6 * shape.shag);
        let side = if jit(1, i, 3) < 0.5 { -1. } else { 1. };
        let yaw = (jit(1, i, 7) - 0.5) * 1.4;
        let z = (jit(1, i, 4) - 0.5) * 0.6 * depth * fd + lean;
        quad(
            p,
            i * 7 + 1,
            [along_m(t), height * fh - 0.07 * size, z],
            [yaw.cos(), 0.3 * (jit(1, i, 5) - 0.5), yaw.sin()],
            [-yaw.sin() * side, yaw.cos() * side],
            0.1 + 0.45 * jit(1, i, 6),
            0.45 * size,
            0.42 * size,
            0.8,
        );
    }
    // 2: on the top, across the row, leaning out along it.
    for i in 0..per(2.5) {
        let t = first + (last - first) * (i as f32 + jit(2, i, 0)) / per(2.5) as f32;
        let (fd, fh, lean) = place(t);
        let size = 0.8 + 0.7 * jit(2, i, 2);
        let along = if jit(2, i, 3) < 0.5 { -1. } else { 1. };
        let z = (jit(2, i, 4) - 0.5) * 0.4 * depth * fd + lean;
        quad(
            p,
            i * 7 + 2,
            [along_m(t), height * fh - 0.07 * size, z],
            [0., 0.2 * (jit(2, i, 5) - 0.5), 1.],
            [along, 0.],
            0.2 + 0.35 * jit(2, i, 6),
            0.4 * size,
            0.38 * size,
            0.8,
        );
    }
    // 3: out of the upper faces, leaning over: the bulges.
    for side in [-1f32, 1.] {
        let n = per(0.35 * (1. + 6. * shape.shag));
        for i in 0..n {
            let t = first + (last - first) * (i as f32 + jit(3, i, side as u64 + 1)) / n as f32;
            let (fd, fh, lean) = place(t);
            let up = 0.6 + 0.4 * jit(3, i, 12);
            let size = 0.6 + 0.6 * jit(3, i, 13);
            let z = side * (0.5 * depth * fd * 0.97 - 0.05) + lean * up * up;
            quad(
                p,
                i * 7 + 3 + side as u64,
                [along_m(t), height * fh * up, z],
                [1., 0.3 * (jit(3, i, 14) - 0.5), 0.],
                [0., side],
                0.25 + 0.25 * jit(3, i, 15),
                (0.34 + 0.12 * shape.shag) * size,
                (0.28 + 0.1 * shape.shag) * size,
                0.55,
            );
        }
    }
    // 5: bare crowns over the top, standing up and leaning a little out: a field hedge let grow.
    // A rough hedge always has some bare sprigs and crowns standing over its top.
    let n = (length * crowns.max(SPRIGS * shape.shag)) as u64;
    for i in 0..n {
        let t = first + (last - first) * (i as f32 + jit(5, i, 0)) / n.max(1) as f32;
        let (fd, fh, lean) = place(t);
        let size = 1.1 + 0.8 * jit(5, i, 1);
        let yaw = (jit(5, i, 2) - 0.5) * 1.2;
        let side = if jit(5, i, 3) < 0.5 { -1. } else { 1. };
        quad(
            p,
            CROWN_ID + i,
            [along_m(t), height * fh - 0.12 * size, (jit(5, i, 4) - 0.5) * 0.5 * depth * fd + lean],
            [yaw.cos(), 0., yaw.sin()],
            [-yaw.sin() * side, yaw.cos() * side],
            0.05 + 0.25 * jit(5, i, 5),
            size,
            size,
            0.7,
        );
    }
    // 4: at the foot, small, standing up: breaks the straight line of the bottom and the dark gap under the face.
    for side in [-1f32, 1.] {
        let n = per(1.2);
        for i in 0..n {
            let t = first + (last - first) * (i as f32 + jit(4, i, side as u64 + 1)) / n as f32;
            let (fd, _, _) = place(t);
            let size = 0.5 + 0.5 * jit(4, i, 23);
            let z = side * (0.5 * depth * fd * 0.95 + 0.04 * jit(4, i, 24));
            quad(
                p,
                i * 7 + 5 + side as u64,
                [along_m(t), 0.02 + 0.2 * jit(4, i, 25), z],
                [1., 0., 0.],
                [0., side],
                0.1 + 0.3 * jit(4, i, 26),
                0.4 * size,
                0.28 * size,
                0.5,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `HEDGE_PICS=dir cargo test -p rbr-track-maker --release dump_pictures -- --ignored`: each species' picture (the face
    /// cropped to its left half) as `dir/NAME.png`, for looking at.
    #[test]
    #[ignore]
    fn dump_pictures() {
        let Some(dir) = std::env::var_os("HEDGE_PICS") else { return };
        // `HEDGE_LEAVES=path/leaves.json` paints them with its photographed leaves.
        let leaves = std::env::var_os("HEDGE_LEAVES")
            .map(|f| crate::hedgeset::load_leaves(std::path::Path::new(&f)).unwrap())
            .unwrap_or_default();
        for (name, look) in [
            ("beech", hedgeleaf::BEECH),
            ("privet", hedgeleaf::PRIVET),
            ("conifer", hedgeleaf::CONIFER),
            ("hornbeam", hedgeleaf::HORNBEAM),
            ("lane", hedgeleaf::LANE),
            ("twig", hedgeleaf::TWIG),
        ] {
            let photo = if matches!(name, "lane" | "twig") { "field" } else { name };
            let pic = picture(&look, 0, leaves.get(photo).map(|(l, _)| l));
            // The tufts over a sky grey, brightened as the renderer's gain brightens them, under the face's left half.
            let (cw, ch) = (1024usize, FACE.1 + FRINGE.1);
            let mut crop = Vec::new();
            for y in 0..ch {
                for x in 0..cw {
                    let t = pic[y * PICTURE.0 + if y >= FACE.1 { x * 2 } else { x }];
                    let a = f32::from(t[3]) / 255.;
                    crop.extend(
                        (0..3).map(|i| (f32::from(t[i]) * 5. * a + [190., 195., 205.][i] * (1. - a)).min(255.) as u8),
                    );
                    crop.push(255);
                }
            }
            let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
            let mut enc = png::Encoder::new(file, cw as u32, ch as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&crop).unwrap();
        }
    }
}
