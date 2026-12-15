//! Models their authors protected against use outside Assetto Corsa. A protected KN5 stores each vertex with a random sign
//! on every normal component and `x` or `1 - x` on every UV coordinate (positions, indices and tangents are plain), so
//! half of a mesh's triangles wind with their vertex normals and half against, where an ordinary car's wind one way
//! (Alpine A110 Rally RGT, Clio Rally3, Puma Rally1, 22B, Impreza WRC S12, Evo IV Bandit and two Porsches, 2026-12-09:
//! 100% of the ordinary cars' triangles are consistent, under 5% of their files' are not). The conversion does not undo
//! it: it refuses the model.
use rbr_ac_tracks::assetto::kn5::Mesh;

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

/// Whether the mesh's vertex normals disagree with its winding both ways on many triangles (at least 20 and a fifth
/// of those that agree or disagree clearly each way).
fn winds_both_ways(mesh: &Mesh) -> bool {
    let (mut with, mut against) = (0usize, 0usize);
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.vertices[i as usize].position);
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
        let face = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let n: [f32; 3] = std::array::from_fn(|k| t.iter().map(|&i| mesh.vertices[i as usize].normal[k]).sum());
        let d = dot(face, n);
        if d.abs() < 0.2 * dot(face, face).sqrt() * dot(n, n).sqrt() {
            continue;
        }
        if d > 0.0 {
            with += 1;
        } else {
            against += 1;
        }
    }
    with.min(against) >= 20 && with.min(against) * 5 >= with + against
}

/// The share of the triangles that sit in meshes winding both ways above which a file counts as protected.
const PROTECTED_SHARE: f64 = 0.3;

/// Whether the meshes are a protected model: at least [`PROTECTED_SHARE`] of their triangles are in meshes that wind both
/// ways. A few such meshes (double-sided parts) are in ordinary cars (under 5%); the protected cars' are 90% and up.
pub fn protected(meshes: &[Mesh]) -> bool {
    let both: usize = meshes.iter().filter(|m| winds_both_ways(m)).map(|m| m.triangles.len()).sum();
    let all: usize = meshes.iter().map(|m| m.triangles.len()).sum();
    both as f64 > PROTECTED_SHARE * all as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_ac_tracks::assetto::kn5::Vertex;

    /// A `n` x `n` grid of quads wound to face -y, its vertex normals `normal` (shared indices).
    fn grid(n: usize, mut normal: impl FnMut(usize) -> [f32; 3]) -> Mesh {
        let vertices: Vec<Vertex> = (0..(n + 1) * (n + 1))
            .map(|i| Vertex {
                position: [(i % (n + 1)) as f32, 0.0, (i / (n + 1)) as f32],
                normal: normal(i),
                uv: [0.0, 0.0],
            })
            .collect();
        let at = |x: usize, z: usize| (z * (n + 1) + x) as u32;
        let mut triangles = Vec::new();
        for z in 0..n {
            for x in 0..n {
                triangles.push([at(x, z), at(x + 1, z), at(x, z + 1)]);
                triangles.push([at(x + 1, z), at(x + 1, z + 1), at(x, z + 1)]);
            }
        }
        Mesh {
            name: "grid".into(),
            helper: false,
            active: true,
            visible: true,
            renderable: true,
            material: 0,
            lod_in: 0.0,
            lod_out: 0.0,
            triangle_count: triangles.len(),
            vertices,
            triangles,
        }
    }

    #[test]
    fn normals_that_agree_with_the_winding_are_not_protected() {
        assert!(!protected(&[grid(8, |_| [0.0, -1.0, 0.0])]));
        // All against: a flipped mesh, not a protected one.
        assert!(!protected(&[grid(8, |_| [0.0, 1.0, 0.0])]));
    }

    #[test]
    fn a_random_sign_per_vertex_is_protected() {
        let mut bits = 0x2545_f491_u32;
        let mut next = move || {
            bits ^= bits << 13;
            bits ^= bits >> 17;
            bits ^= bits << 5;
            bits & 1 == 1
        };
        let signed = grid(8, |_| [0.0, if next() { -1.0 } else { 1.0 }, 0.0]);
        assert!(protected(&[signed]));
    }

    #[test]
    fn a_few_two_sided_meshes_in_a_car_do_not_make_it_protected() {
        let mut flip = false;
        let two_sided = grid(8, |i| {
            flip ^= i % 2 == 0;
            [0.0, if flip { -1.0 } else { 1.0 }, 0.0]
        });
        let car = grid(40, |_| [0.0, -1.0, 0.0]);
        assert!(winds_both_ways(&two_sided));
        assert!(!protected(&[car, two_sided]));
    }
}
