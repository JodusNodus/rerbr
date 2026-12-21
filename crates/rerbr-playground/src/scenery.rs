//! Pack only visual scenery into the viewer's 128 m BTB cells. An object
//! spanning the whole compound defeats frustum and distance culling.
use super::{Mesh, M};
use rbr_btb_writer::{mesh, objects::Objects};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub enum Kind {
    Canopy,
    Shrub,
    Tuft,
    Chip,
}

impl Kind {
    // All crossed cards of one plant must appear and disappear together.
    fn vertices(self) -> usize {
        match self {
            Self::Canopy | Self::Shrub => 24,
            Self::Tuft => 12,
            Self::Chip => 15,
        }
    }

    // stage/btb.rs scales by 1.5 and rounds up to 50 m. The band is
    // measured to the cell centre, so allow for its 91 m half diagonal.
    fn entries(self) -> String {
        let limit = match self {
            Self::Canopy => "",
            Self::Shrub => "LODOut=165\n",
            Self::Tuft | Self::Chip => "LODOut=100\n",
        };
        format!("LODIn=0\n{limit}Visible=1\nShadowCaster=0\nCollisionModel=-1\n")
    }
}

fn cells(mesh: &Mesh, kind: Kind) -> BTreeMap<(i32, i32), Vec<usize>> {
    let n = kind.vertices();
    assert_eq!(mesh.positions.len() % n, 0);
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (i, p) in mesh.positions.chunks_exact(n).enumerate() {
        let cell = |axis: usize| (p.iter().map(|v| v[axis]).sum::<f32>() / (n as f32 * 128. * M)).floor() as i32;
        groups.entry((cell(0), cell(2))).or_default().push(i * n);
    }
    groups
}

pub fn write(input: &Mesh, objects: &mut Objects, material: &str, kind: Kind) -> Result<(), String> {
    let entries = kind.entries();
    let n = kind.vertices();
    for items in cells(input, kind).values() {
        for group in items.chunks(60_000 / n) {
            let bytes = encode(input, material, kind, group);
            objects.add(&bytes, "identity", &entries)?;
        }
    }
    Ok(())
}

fn encode(input: &Mesh, material: &str, kind: Kind, group: &[usize]) -> Vec<u8> {
    let n = kind.vertices();
    let mut out = Mesh::default();
    let mut triangles = Vec::new();
    for &start in group {
        let base = out.positions.len() as u32;
        let mut copy = |i: usize| {
            let p = input.positions[i].map(|x| x / M);
            out.positions.push(p);
            out.normals.push(input.normals[i]);
            out.uvs.push(input.uvs.get(i).copied().unwrap_or([p[0] / 10., p[2] / 10.]));
        };
        if matches!(kind, Kind::Chip) {
            for i in start..start + n {
                copy(i);
            }
            triangles.extend((base..base + n as u32).step_by(3).map(|i| [i, i + 1, i + 2]));
        } else {
            // Tuft and tree quads are [a,b,c,a,c,d]. Share the
            // two repeated vertices, including normals and UVs.
            for (quad, i) in (start..start + n).step_by(6).enumerate() {
                let a = base + quad as u32 * 4;
                for j in [i, i + 1, i + 2, i + 5] {
                    copy(j);
                }
                triangles.extend([[a, a + 1, a + 2], [a, a + 2, a + 3]]);
            }
        }
    }
    mesh::write(&mesh::XMesh {
        positions: &out.positions,
        normals: &out.normals,
        uvs: &out.uvs,
        uvs2: None,
        more: &[],
        triangles: &triangles,
        material,
    })
}

#[test]
fn cells_keep_crossed_cards_whole_across_boundaries() {
    let mut m = Mesh::default();
    for x in [-0.1, 0.1, 1., 128. * M + 0.1] {
        for z in [0., 1.] {
            for [u, v] in [[0., 0.], [1., 0.], [1., 1.], [0., 0.], [1., 1.], [0., 1.]] {
                m.positions.push([x + u - 0.5, v, z]);
                m.normals.push([0., 1., 0.]);
                m.uvs.push([u, v]);
            }
        }
    }
    let bins = cells(&m, Kind::Tuft);
    assert_eq!(bins[&(-1, 0)], [0]);
    assert_eq!(bins[&(0, 0)], [12, 24]);
    assert_eq!(bins[&(1, 0)], [36]);
    let bytes = encode(&m, "tuft", Kind::Tuft, &bins[&(0, 0)]);
    let file = rbr_btb::xfile::parse(&bytes).unwrap();
    let mesh = rbr_btb::xfile::Mesh::decode(file.objects_of_type("Mesh")[0], &file).unwrap();
    assert_eq!(mesh.positions.len(), 16);
    let indices = mesh.triangles();
    assert_eq!(indices.len(), 8);
    for (i, index) in indices.into_iter().flatten().enumerate() {
        assert_eq!(mesh.positions[index as usize], m.positions[12 + i].map(|x| x / M));
        assert_eq!(mesh.uv_sets[0][index as usize], m.uvs[12 + i]);
    }
}
