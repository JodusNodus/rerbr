//! What the car drives on and hits, from the stage's baked collision, as the stage's collision triangles.
use crate::collision::{Baked, Block, Capsule};
use crate::surface;
use rbr_btb_writer::corridor::Corridor;
use rbr_btb_writer::geometry::{cross, dot, length, sub, Grid, Triangle};
use rbr_btb_writer::road::{project, Line};

/// A collider under other ground by more than this is not there for the driver, metres.
const BURIED: f64 = 3.;
/// ... unless it lies this near the course's own height, by the road: a tunnel's.
const TUNNEL: f64 = 6.;
/// The share of a collider's points that must be buried, and how many of them are looked at.
const MOSTLY: f64 = 0.99;
const SAMPLES: usize = 64;
/// The sides of a trunk or a post.
const SIDES: usize = 6;

/// A triangle of the stage's collision, wound as the stage's meshes are (clockwise seen from outside).
fn triangle(pos: [[f64; 3]; 3], id: u8) -> Triangle {
    Triangle { pos, uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: Some(id.into()) }
}

/// The closed solid between two rings of corners.
fn between(low: &[[f64; 3]], high: &[[f64; 3]], id: u8, out: &mut Vec<Triangle>) {
    let n = low.len();
    let middle = low.iter().chain(high).fold([0.; 3], |s, p| std::array::from_fn(|k| s[k] + p[k] / (2 * n) as f64));
    let mut face = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        let normal = cross(sub(b, a), sub(c, a));
        if length(normal) > 1e-9 {
            // Outside is away from the middle: the solid is convex.
            out.push(triangle(if dot(normal, sub(a, middle)) > 0. { [a, c, b] } else { [a, b, c] }, id));
        }
    };
    for i in 0..n {
        let j = (i + 1) % n;
        face(low[i], low[j], high[j]);
        face(low[i], high[j], high[i]);
        if i > 0 && j > 0 {
            face(low[0], low[i], low[j]);
            face(high[0], high[i], high[j]);
        }
    }
}

fn trunk(c: &Capsule, out: &mut Vec<Triangle>) {
    let along = sub(c.ends[1], c.ends[0]);
    let unit = |v: [f64; 3]| {
        let l = length(v).max(1e-9);
        v.map(|x| x / l)
    };
    let axis = if length(along) > 1e-6 { unit(along) } else { [0., 0., 1.] };
    let side = unit(cross(axis, if axis[0].abs() < 0.9 { [1., 0., 0.] } else { [0., 1., 0.] }));
    let other = cross(axis, side);
    // The round ends are cut flat at their tips; the corners keep the round side's radius at the sides' middles.
    let r = c.radius / (std::f64::consts::PI / SIDES as f64).cos();
    let ring = |end: [f64; 3], tip: f64| -> Vec<[f64; 3]> {
        (0..SIDES)
            .map(|i| (std::f64::consts::TAU * i as f64 / SIDES as f64).sin_cos())
            .map(|(s, t)| std::array::from_fn(|k| end[k] + axis[k] * tip + r * (side[k] * t + other[k] * s)))
            .collect()
    };
    between(&ring(c.ends[0], -c.radius), &ring(c.ends[1], c.radius), surface::id(&c.surface), out);
}

fn block(b: &Block, out: &mut Vec<Triangle>) {
    between(&b.corners[..4], &b.corners[4..], surface::id(&b.surface), out);
}

/// Whether the collider `points` belong to lies under other ground: a stage built on one of the game's keeps that one's
/// roads in its bake, under its own hills.
fn buried(points: &[[f64; 3]], own: usize, ground: &Grid, line: &Line) -> bool {
    let step = points.len().div_ceil(SAMPLES).max(1);
    let mut under = 0;
    let mut seen = 0;
    for p in points.iter().step_by(step) {
        seen += 1;
        let covered = ground.hits(p[0], p[1]).iter().any(|(z, t)| {
            z - p[2] > BURIED && t.material.map(|m| m as usize) != Some(own) && t.normal()[2].abs() > 0.3
        });
        if !covered {
            continue;
        }
        let (at, off) = project(line, *p);
        if off < TUNNEL && (line.sample(at).0[2] - p[2]).abs() < TUNNEL {
            return false;
        }
        under += 1;
    }
    f64::from(under) >= MOSTLY * f64::from(seen)
}

pub struct Solid {
    pub triangles: Vec<Triangle>,
    /// The colliders left out, by the rule of [`buried`].
    pub buried: usize,
}

/// The collision within `reach` metres of the course.
pub fn read(baked: &Baked, line: &Line, reach: f64) -> Solid {
    let near = Corridor::new(line, reach, 25.);
    // While the buried ones are looked for, a triangle's material is its collider's number.
    let numbered: Vec<usize> = (0..baked.meshes.len()).collect();
    let found = crate::parallel(&numbered, |&own| {
        let m = &baked.meshes[own];
        let corners = m.indices.chunks_exact(3).map(|t| [t[0], t[2], t[1]].map(|i| m.positions[i as usize]));
        corners
            .filter(|pos| near.contains(pos))
            .map(|pos| Triangle { material: Some(own as u32), ..triangle(pos, 0) })
            .collect::<Vec<_>>()
    });
    let stands: Vec<bool> = baked.meshes.iter().map(|m| surface::stands(surface::id(&m.surface))).collect();
    let floors = found.iter().zip(&stands).filter(|(_, stands)| !**stands).flat_map(|(t, _)| t);
    let ground = Grid::new(floors.collect(), 4.);
    let gone = crate::parallel(&numbered, |&own| {
        let points: Vec<[f64; 3]> = found[own].iter().map(|t| t.pos[0]).collect();
        !points.is_empty() && buried(&points, own, &ground, line)
    });
    drop(ground);
    let mut out = Solid { triangles: Vec::new(), buried: gone.iter().filter(|g| **g).count() };
    for ((triangles, gone), mesh) in found.into_iter().zip(gone).zip(&baked.meshes) {
        if !gone {
            let id = u32::from(surface::id(&mesh.surface));
            out.triangles.extend(triangles.into_iter().map(|t| Triangle { material: Some(id), ..t }));
        }
    }
    baked.capsules.iter().filter(|c| near.contains(&c.ends)).for_each(|c| trunk(c, &mut out.triangles));
    baked.blocks.iter().filter(|b| near.contains(&b.corners)).for_each(|b| block(b, &mut out.triangles));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trunk_is_closed_and_faces_out() {
        let mut out = Vec::new();
        trunk(&Capsule { ends: [[5., 5., 0.5], [5., 5., 3.5]], radius: 0.5, surface: "PM_WallWood".into() }, &mut out);
        // Clockwise seen from outside: the normals of the corners' order point in, and the volume comes out negative.
        let volume: f64 = out.iter().map(|t| dot(t.pos[0], cross(t.pos[1], t.pos[2])) / 6.).sum();
        assert!((-4.0..-3.0).contains(&volume), "{volume}");
    }

    #[test]
    fn a_road_under_a_hill_is_left_out_and_one_in_a_tunnel_stays() {
        let flat = |z: f64, y: f64| {
            let p = [[0., y - 5., z], [100., y - 5., z], [100., y + 5., z], [0., y + 5., z]];
            crate::collision::Mesh {
                positions: p.to_vec(),
                indices: vec![0, 1, 2, 0, 2, 3],
                surface: "PM_SurfaceTarmacSmooth".into(),
                owner: "".into(),
            }
        };
        let line = Line::new((0..=20).map(|i| [f64::from(i) * 5., 0., 0.]).collect(), vec![6.; 21]);
        let meshes = vec![flat(0., 0.), flat(20., 0.), flat(-30., 0.)];
        let solid = read(&Baked { meshes, ..Baked::default() }, &line, 50.);
        assert_eq!((solid.buried, solid.triangles.len()), (1, 4));
        assert!(solid.triangles.iter().all(|t| t.pos[0][2] >= 0.));
    }
}
