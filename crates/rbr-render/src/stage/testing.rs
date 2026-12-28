//! The meshes the tests write by hand: one draw of all their triangles, at every distance.

use super::{Draw, DrawState, Lod, Mesh, Vertex};
use glam::Vec3;

pub(crate) fn mesh(vertices: Vec<Vertex>, indices: Vec<u32>, state: DrawState) -> Mesh {
    let draws = vec![Draw { indices: 0..indices.len(), state, lod: Lod::Always }];
    Mesh { vertices, indices, draws, ..Default::default() }
}

/// The two triangles through `corners` in turn.
pub(crate) fn quad(corners: [Vertex; 4], state: DrawState) -> Mesh {
    mesh(corners.to_vec(), vec![0, 1, 2, 0, 2, 3], state)
}

/// `triangles` sharing no vertex, each vertex with `normal`.
pub(crate) fn flat(triangles: &[[Vec3; 3]], normal: Vec3, state: DrawState) -> Mesh {
    let vertex = |&p: &Vec3| Vertex { position: p.into(), normal: normal.into(), ..Default::default() };
    let vertices: Vec<Vertex> = triangles.iter().flatten().map(vertex).collect();
    let indices = (0..vertices.len() as u32).collect();
    mesh(vertices, indices, state)
}
