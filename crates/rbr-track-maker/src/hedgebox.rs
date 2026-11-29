//! A clipped hedge's section as a real mesh: a long box with a rounded top, one tileable leaf picture
//! ([`crate::hedgeleaf`]) wrapped over its faces. Laid end to end by `hedgeset`, a village's trimmed hedge is one continuous
//! surface (no cards crossing, no seams); the top swells a little along each section and ends at the same height.

use crate::hedgeleaf::{self, Hedge};
use rbr_btb_writer::trees::SourcePart;

/// Picture size, texels: 4 m of a face across, 2 m of the profile (base to the middle of the top) down.
pub const PICTURE: (usize, usize) = (1024, 512);
const STATIONS: usize = 12;
/// Half-depth of the box at the foot and the profile (share of the height at 1, share of the depth): the sides go up
/// straight, then round over into the top.
const PROFILE: [(f32, f32); 5] = [(1.0, 0.0), (1.0, 0.86), (0.88, 0.95), (0.55, 0.995), (0.0, 1.0)];

/// The section of `length` x `height` x `depth` metres in the unit space ([`SourcePart`]: x along in -1..1, y up 0..1, z across)
/// with a picture of its species `seed`.
pub fn part(species: &Hedge, seed: usize, length: f32, height: f32, depth: f32) -> SourcePart {
    let mut rgba = vec![[0u8; 4]; PICTURE.0 * PICTURE.1];
    hedgeleaf::paint_rect(&mut rgba, PICTURE.0, PICTURE.1, seed, species, false);
    let texture = (PICTURE.0 as u32, PICTURE.1 as u32, rgba.iter().flatten().copied().collect::<Vec<u8>>());
    // The profile as (z, y) in the unit space, both sides, base to base over the top; v by the metres walked from the middle.
    let half_unit = depth / length;
    let mut ring: Vec<(f32, f32, f32, f32)> = Vec::new(); // z, y (unit), nz, ny
    let normals = [(1., 0.), (1., 0.1), (0.7, 0.7), (0.3, 0.95), (0., 1.)];
    for (&(d, y), &(nz, ny)) in PROFILE.iter().zip(&normals) {
        ring.push((-d * half_unit, y, -nz, ny));
    }
    for (&(d, y), &(nz, ny)) in PROFILE.iter().zip(&normals).rev().skip(1) {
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
    for s in 0..STATIONS {
        let t = s as f32 / (STATIONS - 1) as f32;
        // The top swells half a decimetre over a section and returns to the level at both ends.
        let swell = 1. + 0.03 * (std::f32::consts::PI * t).sin();
        let x = -1. + 2. * t;
        for (k, &(z, y, nz, ny)) in ring.iter().enumerate() {
            p.positions.push([x, if y > 0.5 { y * swell } else { y }, z]);
            // Half true, half up: foliage is lit as a mass, not as a plank.
            let n = [0., 0.5 * ny + 0.5, 0.5 * nz];
            let l = (n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            p.normals.push([0., n[1] / l, n[2] / l]);
            p.uvs.push([t, (1. - metres[k] / 2.).clamp(0., 1.)]);
        }
    }
    let r = ring.len() as u16;
    for s in 0..STATIONS as u16 - 1 {
        for k in 0..r - 1 {
            let (a, b, c, d) = (s * r + k, s * r + k + 1, (s + 1) * r + k + 1, (s + 1) * r + k);
            p.indices.extend([a, b, c, a, c, d]);
        }
    }
    p
}
