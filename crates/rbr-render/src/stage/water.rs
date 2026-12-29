//! The current and the ripple texture for flowing water (`water.wgsl`), shared by retail and BTB.

use super::{Mesh, Vertex};
use crate::particles::sim::Rng;
use glam::{Mat2, Vec2, Vec3, Vec3Swizzles, Vec4};
use std::collections::HashMap;

/// Each layer's scroll in stage metres per second. The speed limit is a guess for nearly collapsed UVs.
fn flow([a, b, c]: [Vertex; 3]) -> (Vec4, f32) {
    let edges = |at: fn(Vertex) -> Vec2| Mat2::from_cols(at(b) - at(a), at(c) - at(a));
    let world = edges(|v| Vec3::from(v.position).xz());
    let velocity = |uv: Mat2, scroll: Vec2| {
        if uv.determinant().abs() < 1e-12 {
            return Vec2::ZERO;
        }
        (world * (uv.inverse() * scroll)).clamp_length_max(3.0)
    };
    let first = velocity(edges(|v| v.uv0.into()), a.uv2.into());
    let scroll = Vec2::new(a.specular[0], a.specular[1]);
    let second = if scroll == Vec2::ZERO { first } else { velocity(edges(|v| v.uv1.into()), scroll) };
    (Vec4::from((first, second)), world.determinant().abs())
}

/// Convert the two scrolls once, averaging by area at coincident corners even across mesh boundaries. Using
/// each triangle's own UV derivatives split the reflection along every edge where the river bends.
pub(super) fn currents(meshes: &mut [Mesh]) {
    let mut sums = HashMap::<_, (Vec4, f32)>::new();
    let key = |v: &Vertex| v.position.map(f32::to_bits);
    for mesh in meshes.iter() {
        for draw in mesh.draws.iter().filter(|d| d.state.flowing_water()) {
            for tri in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                let corners = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize]);
                let (velocity, area) = flow(corners);
                for corner in &corners {
                    let (sum, weight) = sums.entry(key(corner)).or_default();
                    *sum += velocity * area;
                    *weight += area;
                }
            }
        }
    }
    if sums.is_empty() {
        return;
    }
    for mesh in meshes {
        for draw in mesh.draws.iter().filter(|d| d.state.flowing_water()) {
            for &i in &mesh.indices[draw.indices.clone()] {
                let v = &mut mesh.vertices[i as usize];
                let (sum, weight) = sums[&key(v)];
                let velocity = sum / weight.max(f32::MIN_POSITIVE);
                v.uv2 = [velocity.x, velocity.y];
                v.specular = [velocity.z, velocity.w, 0.0];
            }
        }
    }
}

/// A tile of surface slopes. Whole wave counts along both axes make it seamless. Sum the derivatives
/// directly, with more long waves than short ones. The spectrum and strengths are guesses. Green and
/// alpha have independent endpoints in DXT5, so the two slopes filter independently down the mip chain.
pub(super) fn ripples() -> Vec<u8> {
    const SIDE: usize = 256;
    let mut rng = Rng::new(109);
    let mut slopes = vec![Vec2::ZERO; SIDE * SIDE];
    for _ in 0..48 {
        let direction = Vec2::from_angle(std::f32::consts::TAU * rng.unit());
        let count = (direction * (5.0 + 29.0 * rng.unit().powi(2))).round();
        let phase = rng.unit();
        let wave: [Vec2; SIDE] = std::array::from_fn(|i| {
            count.normalize() * (std::f32::consts::TAU * (phase + i as f32 / SIDE as f32)).cos()
        });
        for (y, row) in slopes.chunks_exact_mut(SIDE).enumerate() {
            for (x, slope) in row.iter_mut().enumerate() {
                let i = x as i32 * count.x as i32 + y as i32 * count.y as i32;
                *slope += wave[i.rem_euclid(SIDE as i32) as usize];
            }
        }
    }
    let encode = |s: f32| (128.0 + 11.0 * s).clamp(1.0, 255.0) as u8;
    let pixels = slopes.into_iter().flat_map(|s| [0, encode(s.x), 0, encode(s.y)]).collect();
    rbr_image::encode(true, SIDE as u32, SIDE as u32, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::{mesh::water_state, testing::flat};

    #[test]
    fn neighbouring_pieces_of_a_bend_share_a_current_even_with_split_vertices() {
        let mut pieces = [[Vec3::ZERO, Vec3::X, Vec3::Z], [Vec3::X, Vec3::X + Vec3::Z, Vec3::Z]]
            .map(|tri| flat(&[tri], Vec3::Y, water_state()));
        for (i, piece) in pieces.iter_mut().enumerate() {
            for v in &mut piece.vertices {
                let [x, _, z] = v.position;
                v.uv0 = if i == 0 { [x, z] } else { [z, -x] };
                v.uv2 = [1.0, 0.0];
            }
        }
        currents(&mut pieces);
        let join = pieces[0].vertices[1];
        assert_eq!(join.uv2, pieces[1].vertices[0].uv2);
        assert!(join.uv2[0] > 0.0 && join.uv2[1] > 0.0);
        assert_eq!(join.uv2, join.specular[..2]);
    }

    #[test]
    fn a_collapsed_layer_does_not_spoil_the_other_current() {
        let vs = [Vec3::ZERO, Vec3::X, Vec3::Z].map(|p| Vertex {
            position: p.into(),
            uv2: [1.0, 0.0],
            uv1: [p.z, p.x],
            specular: [0.5, 0.0, 0.0],
            ..Default::default()
        });
        let (v, _) = flow(vs);
        assert_eq!(v, Vec4::new(0.0, 0.0, 0.0, 0.5));
    }
}
