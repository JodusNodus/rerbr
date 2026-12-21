//! A made tyre's triangles (ours): the carcass lathed from its [`Section`] (the walls, and under the tread the
//! grooves' floor), and on the floor each pitch's pieces ([`Tread`]) as raised tops with walls down to it.
//!
//! The wall's uv runs round the tyre ([`WALL_REPEATS`] times its map, reading clockwise from outside) and from the
//! rim's edge (0; under it where the rim covers the bead) to the band (1); the tread's is the pitch along `u` and the band across `v` (0 its inner end, 1 its
//! outer), the map one pitch.

use super::section::Section;
use super::shell::Fit;
use super::tread::{Tread, STUD};
use super::{TyreMesh, TyreVertex};
use glam::{Vec2, Vec3};
use std::f32::consts::TAU;

/// The carcass's facets round the tyre, and the most a piece's top spans round it without a split.
const RING: usize = 96;
/// The wall map's repeats round the tyre.
pub const WALL_REPEATS: f32 = 2.0;
/// Spans across the floor.
const FLOOR_STEPS: usize = 16;
/// The most of `v` one span of a piece's top covers, on the crown and (past [`SHOULDER`]) round the shoulder.
const CROWN_SPAN: f32 = 0.3;
const SHOULDER_SPAN: f32 = 0.06;
const SHOULDER: f32 = 0.78;
/// A wall lower than this, m, is not made; the walls' feet go this far under the floor.
const NO_WALL: f32 = 2e-4;
const SUNK: f32 = 5e-4;
/// How open the floor, a wall's top and its foot are (`TyreVertex::open`).
const FLOOR_OPEN: f32 = 0.4;
const WALL_OPEN: [f32; 2] = [0.85, 0.3];
/// The share of the shoulder's wrap over which the grooves come up to the wall: under the rest they are at their
/// depth, so a block that ends short of the band's end ends in a step.
const TAPER: f32 = 0.5;
/// A stud's sides.
const STUD_SIDES: usize = 6;

/// The tyre's frame in the car: round the axle from the top (`angle` 0) towards the front.
struct Frame {
    centre: Vec3,
    axle: Vec3,
    up: Vec3,
    front: Vec3,
}

impl Frame {
    fn point(&self, p: Vec2, angle: f32) -> Vec3 {
        let (sin, cos) = angle.sin_cos();
        self.centre + self.axle * p.x + (self.up * cos + self.front * sin) * p.y
    }

    fn normal(&self, n: Vec2, angle: f32) -> Vec3 {
        let (sin, cos) = angle.sin_cos();
        self.axle * n.x + (self.up * cos + self.front * sin) * n.y
    }
}

/// The tyre of `tread` on the modelled tyre's `fit`, in the car's model space (front `-z`, up `+y`).
pub fn build(fit: &Fit, tread: &Tread) -> TyreMesh {
    let section = Section::new(fit, &tread.shape);
    let up = (Vec3::Y - fit.axle * fit.axle.dot(Vec3::Y)).normalize_or(Vec3::Y);
    let side = fit.axle.cross(up);
    // Left-handed space: seen from outside, clockwise from the top is along `axle x up`.
    let front = if side.dot(Vec3::NEG_Z) < 0.0 { -side } else { side };
    let clockwise = if front == side { 1.0 } else { -1.0 };
    let frame = Frame { centre: fit.centre, axle: fit.axle, up, front };
    let pitches = (TAU * fit.radius / tread.pitch).round().max(8.0);
    let taper = (TAPER * tread.shape.wrap).max(0.003);
    let depth = |v: f32| {
        let t = ((1.0 - v.abs()) * section.band_half() / taper).clamp(0.0, 1.0);
        tread.depth * t * t * (3.0 - 2.0 * t)
    };

    let mut out = Builder::default();
    // The walls: outer from the bead to the band, inner from the band to the bead.
    let [band_out, band_in] = section.band();
    let length = section.length();
    let shown = section.reach(fit.rim_radius);
    for (stops, share) in [
        (section.stops(0.0, band_out), Box::new(|l: f32| (l - shown) / (band_out - shown)) as Box<dyn Fn(f32) -> f32>),
        (section.stops(band_in, length), Box::new(|l: f32| (length - l - shown) / (length - band_in - shown))),
    ] {
        let rows: Vec<Vec<u32>> = (0..=RING)
            .map(|k| {
                let turn = k as f32 / RING as f32;
                stops
                    .iter()
                    .map(|&l| {
                        let (p, n) = section.at(l);
                        out.vertex(&frame, p, n, turn * TAU, [clockwise * turn * WALL_REPEATS, share(l)], 1.0)
                    })
                    .collect()
            })
            .collect();
        out.grid(&rows, false);
    }
    // The floor under the tread.
    let rows: Vec<Vec<u32>> = (0..=RING)
        .map(|k| {
            let turn = k as f32 / RING as f32;
            (0..=FLOOR_STEPS)
                .map(|j| {
                    let v = 1.0 - 2.0 * j as f32 / FLOOR_STEPS as f32;
                    let (p, n) = section.at(section.band_at(v));
                    let open = 1.0 + (FLOOR_OPEN - 1.0) * depth(v) / tread.depth;
                    out.vertex(&frame, p - n * depth(v), n, turn * TAU, [turn * pitches, (v + 1.0) / 2.0], open)
                })
                .collect()
        })
        .collect();
    out.grid(&rows, true);

    // The pieces, pitch by pitch.
    let step = TAU / pitches;
    for block in &tread.blocks {
        let stations = split(&block.stations);
        let span = stations.iter().map(|s| s[2] - s[1]).fold(0.0, f32::max);
        let along = ((span * step / (TAU / RING as f32)).ceil() as usize).max(1);
        for pitch in 0..pitches as usize {
            // The top, and under each of its points the foot.
            let mut tops: Vec<Vec<u32>> = Vec::new();
            let mut feet: Vec<Vec<(Vec3, [f32; 2])>> = Vec::new();
            for [v, u0, u1] in &stations {
                let (p, n) = section.at(section.band_at(*v));
                let foot = p - n * (depth(*v) + SUNK);
                let (mut top, mut under) = (Vec::new(), Vec::new());
                for i in 0..=along {
                    let u = pitch as f32 + u0 + (u1 - u0) * i as f32 / along as f32;
                    let uv = [u, (v + 1.0) / 2.0];
                    top.push(out.vertex(&frame, p, n, u * step, uv, 1.0));
                    under.push((frame.point(foot, u * step), uv));
                }
                tops.push(top);
                feet.push(under);
            }
            out.grid(&tops, true);
            let last = stations.len() - 1;
            let middle: Vec<Vec3> =
                tops.iter().map(|top| (out.position(top[0]) + out.position(top[along])) / 2.0).collect();
            // The walls along the piece, each span facing away from the piece's middle there.
            if !block.ring {
                for j in 0..last {
                    if depth(stations[j][0]).max(depth(stations[j + 1][0])) < NO_WALL {
                        continue;
                    }
                    let inside = (middle[j] + middle[j + 1]) / 2.0;
                    for i in [0, along] {
                        out.wall([tops[j][i], tops[j + 1][i]], [feet[j][i], feet[j + 1][i]], inside);
                    }
                }
            }
            // The walls at its ends.
            for (j, next) in [(0, 1), (last, last - 1)] {
                if depth(stations[j][0]) < NO_WALL {
                    continue;
                }
                let inside = middle[next];
                for i in 0..along {
                    out.wall([tops[j][i], tops[j][i + 1]], [feet[j][i], feet[j][i + 1]], inside);
                }
            }
        }
    }
    // The studs' pins, standing out of their blocks; each takes the pin's texel of the tread's map.
    for pitch in 0..pitches as usize {
        for [u, v] in &tread.studs {
            let (p, n) = section.at(section.band_at(*v));
            let angle = (pitch as f32 + u) * step;
            out.stud(frame.point(p, angle), frame.normal(n, angle), frame.axle, [*u, (v + 1.0) / 2.0]);
        }
    }
    out.finish()
}

/// `stations` with spans no wider than the crown's and the shoulders' most.
fn split(stations: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut out = vec![stations[0]];
    for pair in stations.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let most = if a[0].abs().max(b[0].abs()) > SHOULDER { SHOULDER_SPAN } else { CROWN_SPAN };
        let steps = (((b[0] - a[0]) / most).ceil() as usize).max(1);
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]);
        }
    }
    out
}

#[derive(Default)]
struct Builder {
    vertices: Vec<TyreVertex>,
    wall: Vec<u32>,
    tread: Vec<u32>,
}

impl Builder {
    fn vertex(&mut self, frame: &Frame, p: Vec2, n: Vec2, angle: f32, uv: [f32; 2], open: f32) -> u32 {
        self.vertices.push(TyreVertex { position: frame.point(p, angle), normal: frame.normal(n, angle), uv, open });
        self.vertices.len() as u32 - 1
    }

    fn position(&self, vertex: u32) -> Vec3 {
        self.vertices[vertex as usize].position
    }

    /// The quads between the rows of a grid of vertices.
    fn grid(&mut self, rows: &[Vec<u32>], tread: bool) {
        let indices = if tread { &mut self.tread } else { &mut self.wall };
        for pair in rows.windows(2) {
            for j in 0..pair[0].len() - 1 {
                let (a, b, c, d) = (pair[0][j], pair[1][j], pair[0][j + 1], pair[1][j + 1]);
                indices.extend([a, b, c, b, d, c]);
            }
        }
    }

    /// A flat wall from two top vertices down to their feet, facing away from `inside`.
    fn wall(&mut self, top: [u32; 2], feet: [(Vec3, [f32; 2]); 2], inside: Vec3) {
        let [a, b] = top.map(|v| self.vertices[v as usize]);
        let mut normal = (b.position - a.position).cross(feet[0].0 - a.position).normalize_or_zero();
        let centre = (a.position + b.position + feet[0].0 + feet[1].0) / 4.0;
        if normal.dot(centre - inside) < 0.0 {
            normal = -normal;
        }
        let base = self.vertices.len() as u32;
        for (position, uv, open) in [
            (a.position, a.uv, WALL_OPEN[0]),
            (b.position, b.uv, WALL_OPEN[0]),
            (feet[0].0, feet[0].1, WALL_OPEN[1]),
            (feet[1].0, feet[1].1, WALL_OPEN[1]),
        ] {
            self.vertices.push(TyreVertex { position, normal, uv, open });
        }
        self.tread.extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
    }

    /// A stud's pin ([`STUD`]) out of the surface at `foot` along `normal`: a cone's stump and its flat tip.
    fn stud(&mut self, foot: Vec3, normal: Vec3, axle: Vec3, uv: [f32; 2]) {
        let [wide, narrow, height] = STUD;
        let across = normal.cross(axle).normalize_or(Vec3::X);
        let along = normal.cross(across);
        let base = self.vertices.len() as u32;
        let sides = STUD_SIDES as u32;
        for k in 0..STUD_SIDES {
            let (sin, cos) = (TAU * k as f32 / STUD_SIDES as f32).sin_cos();
            let out = across * cos + along * sin;
            let side = (out + normal * 0.2).normalize();
            let tip = foot + normal * height + out * narrow;
            self.vertices.push(TyreVertex { position: foot - normal * SUNK + out * wide, normal: side, uv, open: 1.0 });
            self.vertices.push(TyreVertex { position: tip, normal: side, uv, open: 1.0 });
            self.vertices.push(TyreVertex { position: tip, normal, uv, open: 1.0 });
        }
        for k in 0..sides {
            let (a, b) = (base + 3 * k, base + 3 * ((k + 1) % sides));
            self.tread.extend([a, b, a + 1, b, b + 1, a + 1]);
            if k >= 1 && k + 1 < sides {
                self.tread.extend([base + 2, a + 2, b + 2]);
            }
        }
    }

    /// The mesh, every triangle wound along its vertices' normals: the front face the car's opaque draws show
    /// (every installed tyre drawn one-sided winds so; the Escort Cosworth's front ones, drawn two-sided, do not).
    fn finish(mut self) -> TyreMesh {
        let wall = 0..self.wall.len();
        let tread = self.wall.len()..self.wall.len() + self.tread.len();
        let mut indices = self.wall;
        indices.append(&mut self.tread);
        for triangle in indices.chunks_exact_mut(3) {
            let [a, b, c] = [triangle[0], triangle[1], triangle[2]].map(|i| self.vertices[i as usize]);
            let along = (b.position - a.position).cross(c.position - a.position).dot(a.normal + b.normal + c.normal);
            if along < 0.0 {
                triangle.swap(1, 2);
            }
        }
        TyreMesh { vertices: self.vertices, indices, wall, tread }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tread::tread;
    use super::super::Kind;
    use super::*;

    fn fit(axle: Vec3) -> Fit {
        Fit {
            centre: Vec3::new(0.75 * axle.x, 0.3, -1.2),
            axle,
            radius: 0.32,
            width: 0.22,
            bead_radius: 0.2,
            rim_radius: 0.2,
            beads: [0.09, -0.09],
        }
    }

    #[test]
    fn every_kind_is_a_closed_tyre_of_the_fit_wound_outwards() {
        for kind in Kind::ALL {
            let fit = fit(Vec3::X);
            let mesh = build(&fit, &tread(kind));
            assert_eq!(mesh.wall.end, mesh.tread.start);
            assert_eq!(mesh.tread.end, mesh.indices.len());
            assert!(
                mesh.indices.len().is_multiple_of(3) && mesh.indices.len() / 3 < 40_000,
                "{kind:?}: {}",
                mesh.indices.len() / 3
            );
            let (mut radius, mut low, mut high) = (0.0f32, f32::MAX, f32::MIN);
            for v in &mesh.vertices {
                let d = v.position - fit.centre;
                let along = d.dot(fit.axle);
                radius = radius.max((d - fit.axle * along).length());
                (low, high) = (low.min(along), high.max(along));
                assert!((v.normal.length() - 1.0).abs() < 1e-3, "{kind:?}");
                assert!((0.0..=1.0).contains(&v.open));
            }
            // The studs stand out of the tread.
            let out = if tread(kind).studs.is_empty() { 0.0 } else { STUD[2] };
            assert!((radius - 0.32 - out).abs() < 5e-4, "{kind:?}: radius {radius}");
            assert!((high - 0.11).abs() < 1e-3 && (low + 0.11).abs() < 1e-3, "{kind:?}: {low} to {high}");
            // Outwards: each triangle's cross product along its normals, and away from the tyre's inside (the ring
            // through the middle of the section).
            for t in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize]);
                let cross = (b.position - a.position).cross(c.position - a.position);
                assert!(cross.dot(a.normal + b.normal + c.normal) >= 0.0, "{kind:?}");
            }
        }
    }

    #[test]
    fn the_tops_face_out_and_the_right_wheel_mirrors_the_left() {
        let left = build(&fit(Vec3::X), &tread(Kind::TarmacWet));
        let right = build(&fit(Vec3::NEG_X), &tread(Kind::TarmacWet));
        assert_eq!(left.vertices.len(), right.vertices.len());
        for (l, r) in left.vertices.iter().zip(&right.vertices) {
            let mirrored = Vec3::new(-r.position.x, r.position.y, r.position.z);
            assert!(l.position.distance(mirrored) < 1e-5);
        }
        // A vertex at the tread's radius faces away from the axle.
        let fit = fit(Vec3::X);
        for v in left.vertices.iter().filter(|v| v.open == 1.0) {
            let d = v.position - fit.centre;
            let radial = d - fit.axle * d.dot(fit.axle);
            if radial.length() > fit.radius - 0.002 {
                assert!(v.normal.dot(radial) > 0.0);
            }
        }
    }
}
