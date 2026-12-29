//! A ford's collision describes the bed. The surface the wheels cut is the stage's flowing water mesh, even in
//! dry weather. Group neighbouring triangles for quick rejection on the way to a crossing.

use crate::particles::{ground::barycentric, sim::to_stage};
use crate::stage::Mesh;
use glam::{Vec2, Vec3, Vec3Swizzles};
use std::sync::Arc;

type Triangle = [[f32; 3]; 3];

#[derive(Debug)]
struct Patch {
    min: Vec2,
    max: Vec2,
    triangles: Vec<Triangle>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Rivers(Arc<[Patch]>);

pub(crate) fn surface(meshes: &[Mesh]) -> Rivers {
    let mut patches = Vec::new();
    for mesh in meshes {
        for draw in mesh.draws.iter().filter(|d| d.state.flowing_water()) {
            let Some(indices) = mesh.indices.get(draw.indices.clone()) else { continue };
            for block in indices.chunks(3 * 64) {
                let mut min = Vec2::splat(f32::INFINITY);
                let mut max = -min;
                let mut triangles = Vec::new();
                for indices in block.chunks_exact(3) {
                    let [Some(a), Some(b), Some(c)] = [0, 1, 2].map(|i| mesh.vertices.get(indices[i] as usize)) else {
                        continue;
                    };
                    let face = [a, b, c];
                    if face.iter().all(|v| v.color[3] == 0) {
                        continue;
                    }
                    triangles.push(face.map(|v| {
                        let point = to_stage(Vec3::from(v.position));
                        min = min.min(point.xy());
                        max = max.max(point.xy());
                        point.to_array()
                    }));
                }
                if !triangles.is_empty() {
                    patches.push(Patch { min, max, triangles });
                }
            }
        }
    }
    Rivers(patches.into())
}

impl Rivers {
    /// Depth over the patch in the physics frame. Ignore water below a bridge or far above a road in a tunnel.
    pub(super) fn depth(&self, [x, y, z]: [f32; 3]) -> Option<f32> {
        let point = Vec2::new(x, y);
        for patch in self.0.iter() {
            if point.cmplt(patch.min).any() || point.cmpgt(patch.max).any() {
                continue;
            }
            for &t in &patch.triangles {
                if let Some([a, b, c]) = barycentric(t, x, y) {
                    let depth = a * t[0][2] + b * t[1][2] + c * t[2][2] - z;
                    // A metre is a guessed limit on the wading depth.
                    if depth > 0.0 && depth <= 1.0 {
                        return Some(depth);
                    }
                }
            }
        }
        None
    }
}
