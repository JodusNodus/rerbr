//! Pack only visual scenery into the viewer's 128 m BTB cells. An object
//! spanning the whole compound defeats frustum and distance culling.
use super::{Mesh, M};
use rbr_btb_writer::{bank::TextureZip, materials, mesh, objects::Objects};
use std::collections::BTreeMap;

pub(super) struct Model {
    pub half_width: f32,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub mesh: Mesh,
}

pub(super) fn write_cards(
    mut models: &mut [Model],
    kind: Kind,
    bank: &mut TextureZip,
    objects: &mut Objects,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<(), String> {
    let prefix = if matches!(kind, Kind::Tuft) { "verge" } else { "tree" };
    while !models.is_empty() {
        let mut height = 0;
        let mut count = 0;
        for model in models.iter() {
            let row = model.height.next_multiple_of(64) + 64;
            if height + row > 4096 && count > 0 {
                break;
            }
            height += row;
            count += 1;
        }
        let (rows, rest) = models.split_at_mut(count);
        models = rest;
        let (width, pixels, mesh) = atlas(rows, height);
        if mesh.positions.is_empty() {
            continue;
        }
        let name = format!(r"yard\{prefix}_{}", names.len());
        let texture = bank.put(rbr_image::encode(true, width, height, pixels), "dds")?;
        materials::section(sections, &name, &texture, true);
        write(&mesh, objects, &name, kind)?;
        names.push(name);
    }
    Ok(())
}

// Stack the plant textures without resampling. Leave a transparent
// gutter top and bottom so adjacent rows don't bleed into the lower mips.
pub(super) fn atlas(rows: &mut [Model], height: u32) -> (u32, Vec<u8>, Mesh) {
    let width = rows.iter().map(|m| m.width).max().unwrap().next_multiple_of(64);
    let mut pixels = vec![0; (width * height * 4) as usize];
    let mut mesh = Mesh::default();
    let mut y = 32;
    for m in rows {
        for (i, line) in m.pixels.chunks_exact(m.width as usize * 4).enumerate() {
            let start = (y as usize + i) * width as usize * 4;
            pixels[start..start + line.len()].copy_from_slice(line);
        }
        mesh.positions.append(&mut m.mesh.positions);
        mesh.normals.append(&mut m.mesh.normals);
        mesh.uvs.extend(
            m.mesh
                .uvs
                .iter()
                .map(|[u, v]| [u * m.width as f32 / width as f32, (y as f32 + v * m.height as f32) / height as f32]),
        );
        y += m.height.next_multiple_of(64) + 64;
    }
    (width, pixels, mesh)
}

#[derive(Clone, Copy)]
pub enum Kind {
    Canopy,
    CanopyDetail,
    Ridge,
    Crown,
    Forks,
    Snag,
    Shrub,
    Tuft,
    Chip,
}

impl Kind {
    // All crossed cards of one plant must appear and disappear together.
    pub(super) const fn vertices(self) -> usize {
        match self {
            Self::Canopy | Self::CanopyDetail | Self::Ridge | Self::Shrub => 24,
            Self::Crown | Self::Tuft => 12,
            Self::Forks => 128 * 3,
            Self::Snag => 130 * 3,
            Self::Chip => 15,
        }
    }

    // stage/btb.rs scales by 1.5 and rounds up to 50 m. The band is
    // measured to the cell centre, so allow for its 91 m half diagonal.
    fn entries(self) -> String {
        let limit = match self {
            Self::Canopy | Self::Ridge | Self::Crown | Self::Snag => "",
            Self::CanopyDetail => "LODOut=133\n",
            Self::Shrub => "LODOut=165\n",
            Self::Forks | Self::Tuft | Self::Chip => "LODOut=100\n",
        };
        format!("LODIn=0\n{limit}Visible=1\nShadowCaster=0\nCollisionModel=-1\n")
    }
}

fn cells(mesh: &Mesh, kind: Kind) -> BTreeMap<(i32, i32), Vec<usize>> {
    let n = kind.vertices();
    assert_eq!(mesh.positions.len() % n, 0);
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (i, p) in mesh.positions.chunks_exact(n).enumerate() {
        // Ridge strips stay at all distances. Group the distant ones by
        // quadrant to avoid hundreds of almost empty cells on the horizon.
        if matches!(kind, Kind::Ridge) && super::landscape::margin(p[0][0], -p[0][2]) >= 300. {
            let quadrant = (100 + i32::from(p[0][0] > 500.), 100 + i32::from(-p[0][2] > 325.));
            groups.entry(quadrant).or_default().push(i * n);
            continue;
        }
        let cell = |axis: usize| (p.iter().map(|v| v[axis]).sum::<f32>() / (n as f32 * 128. * M)).floor() as i32;
        groups.entry((cell(0), cell(2))).or_default().push(i * n);
    }
    groups
}

pub fn write(input: &Mesh, objects: &mut Objects, material: &str, kind: Kind) -> Result<(), String> {
    // Keep an orthogonal cross at every distance. Only the two intermediate
    // views drop away beyond 200 m, so a change of band cannot lose a tree.
    let bands = if matches!(kind, Kind::Canopy) {
        &[Kind::Canopy, Kind::CanopyDetail][..]
    } else {
        std::slice::from_ref(&kind)
    };
    let n = kind.vertices();
    for items in cells(input, kind).values() {
        for group in items.chunks(60_000 / n) {
            for &band in bands {
                let bytes = encode(input, material, band, group);
                objects.add(&bytes, "identity", &band.entries())?;
            }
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
        if matches!(kind, Kind::Chip | Kind::Snag) {
            for i in start..start + n {
                copy(i);
            }
            triangles.extend((base..base + n as u32).step_by(3).map(|i| [i, i + 1, i + 2]));
        } else {
            // Tuft and tree quads are [a,b,c,a,c,d]. Share the
            // two repeated vertices, including normals and UVs.
            let views = (start..start + n).step_by(6).enumerate().filter(|(view, _)| match kind {
                Kind::Canopy => view % 2 == 0,
                Kind::CanopyDetail => view % 2 != 0,
                _ => true,
            });
            for (quad, (_, i)) in views.enumerate() {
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

#[test]
fn distant_canopy_keeps_perpendicular_views_and_nearby_trees_keep_all_four() {
    let mut m = Mesh::default();
    for i in 0..48 {
        m.positions.push([i as f32, 0., 0.]);
        m.normals.push([0., 1., 0.]);
        m.uvs.push([i as f32 / 48., 0.]);
    }
    for (band, first) in [(Kind::Canopy, 0), (Kind::CanopyDetail, 6)] {
        let bytes = encode(&m, "fir", band, &[0, 24]);
        let file = rbr_btb::xfile::parse(&bytes).unwrap();
        let mesh = rbr_btb::xfile::Mesh::decode(file.objects_of_type("Mesh")[0], &file).unwrap();
        assert_eq!(mesh.triangles().len(), 8);
        for (i, t) in mesh.triangles().chunks_exact(2).enumerate() {
            assert_eq!(mesh.uv_sets[0][t[0][0] as usize], m.uvs[first + 12 * i]);
        }
    }
}
