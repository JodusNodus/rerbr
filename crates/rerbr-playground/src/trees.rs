//! Spa Chevron's Poly Haven tree bakes. Each atlas holds four views
//! side by side (track maker a8e4a2972, trees::card_triangles).
use super::{
    scenery::{self, Kind},
    Mesh,
};
use rbr_btb_writer::{bank::TextureZip, materials, objects::Objects};
use std::path::Path;

const MODELS: [&str; 8] = [
    "fir_tree_01__fir_tree_01_a_LOD0",
    "fir_tree_01__fir_tree_01_b_LOD0",
    "fir_tree_01__fir_tree_01_c_LOD0",
    "pine_tree_01__pine_tree_01_a_LOD0",
    "pine_tree_01__pine_tree_01_b_LOD0",
    "pine_tree_01__pine_tree_01_c_LOD0",
    "tree_small_02__tree_small_02_LOD0",
    "jacaranda_tree__jacaranda_tree_LOD0",
];

pub fn local_cache() -> Option<std::path::PathBuf> {
    let dir = Path::new(&std::env::var_os("HOME")?).join("rerbr-tracks/spa-chevron/cache/trees");
    MODELS.iter().all(|key| ["json", "png"].iter().all(|ext| dir.join(format!("{key}.{ext}")).is_file())).then_some(dir)
}

const SAPLINGS: [&str; 3] = ["fir_sapling__fir_sapling_a", "fir_sapling__fir_sapling_b", "fir_sapling__fir_sapling_c"];

const SHRUBS: [&str; 4] =
    ["shrub_02__shrub_02_a", "shrub_02__shrub_02_b", "shrub_02__shrub_02_c", "shrub_02__shrub_02_d"];

const THICK: [&str; 2] = ["shrub_02__shrub_02_a#bush", "shrub_02__shrub_02_d#bush"];

struct Model {
    half_width: f32,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    mesh: Mesh,
}

pub struct Forest(Vec<Model>);

impl Forest {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let mut models = Vec::new();
        let saplings =
            SAPLINGS.iter().all(|key| ["json", "png"].iter().all(|ext| dir.join(format!("{key}.{ext}")).is_file()));
        let shrubs = saplings
            && SHRUBS.iter().all(|key| ["json", "png"].iter().all(|ext| dir.join(format!("{key}.{ext}")).is_file()));
        let thick = shrubs
            && THICK.iter().all(|key| ["json", "png"].iter().all(|ext| dir.join(format!("{key}.{ext}")).is_file()));
        for key in MODELS
            .into_iter()
            .chain(SAPLINGS.into_iter().filter(|_| saplings))
            .chain(SHRUBS.into_iter().filter(|_| shrubs))
            .chain(THICK.into_iter().filter(|_| thick))
        {
            let read = |ext| {
                let path = dir.join(format!("{key}.{ext}"));
                std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
            };
            let meta: serde_json::Value = serde_json::from_slice(&read("json")?).map_err(|e| format!("{key}: {e}"))?;
            let dim = |k: &str| meta[k].as_f64().filter(|v| *v > 0.).ok_or_else(|| format!("{key}: invalid {k}"));
            let half_width = (dim("radius")? * dim("width")? / dim("height")?) as f32;
            let (w, h, mut rgba) = rbr_image::decode_png(&read("png")?).map_err(|e| format!("{key}: {e}"))?;
            if !w.is_multiple_of(4)
                || !meta["stamp"].as_str().is_some_and(|s| s.contains(" cards4 "))
                || !(0.1..1.2).contains(&half_width)
            {
                return Err(format!("{key}: expected a four-view tree bake"));
            }
            // Spa's dense hedge variants are baked at roughly a quarter
            // of the brightness of its free-standing foliage.
            if THICK.contains(&key) {
                for pixel in rgba.chunks_exact_mut(4) {
                    for (c, gain) in pixel[..3].iter_mut().zip([3.35, 3.8, 3.2]) {
                        *c = (*c as f32 * gain) as u8;
                    }
                }
            }
            models.push(Model { half_width, width: w, height: h, pixels: rgba, mesh: Mesh::default() });
        }
        Ok(Self(models))
    }

    pub fn place(&mut self, pos: [f32; 3], height: f32, broadleaf: bool) {
        let [x, _, z] = pos;
        let seed = x.to_bits().wrapping_mul(0x9e3779b9) ^ z.to_bits().wrapping_mul(0x85ebca6b);
        let index = if broadleaf { 6 + seed as usize % 2 } else { seed as usize % 6 };
        let model = &mut self.0[index];
        let angle = (seed >> 8) as f32 * (std::f32::consts::PI / 16777216.);
        cards(&mut model.mesh, pos, height * super::M, model.half_width * height * super::M, angle);
    }

    pub fn sapling(&mut self, pos: [f32; 3], height: f32, seed: u64) -> bool {
        if self.0.len() == MODELS.len() {
            return false;
        }
        let model = &mut self.0[MODELS.len() + seed as usize % SAPLINGS.len()];
        cards(&mut model.mesh, pos, height * super::M, model.half_width * height * super::M, seed as f32 * 0.001);
        true
    }

    pub fn shrub(&mut self, pos: [f32; 3], height: f32, seed: u64) -> bool {
        let start = MODELS.len() + SAPLINGS.len();
        if self.0.len() <= start {
            return false;
        }
        let index = if self.0.len() > start + SHRUBS.len() && !seed.is_multiple_of(3) {
            SHRUBS.len() + seed as usize % THICK.len()
        } else {
            seed as usize % SHRUBS.len()
        };
        let model = &mut self.0[start + index];
        cards(&mut model.mesh, pos, height * super::M, model.half_width * height * super::M, seed as f32 * 0.001);
        true
    }

    pub fn write(
        mut self,
        bank: &mut TextureZip,
        objects: &mut Objects,
        sections: &mut String,
        names: &mut Vec<String>,
    ) -> Result<(), String> {
        // Keep tall trees and undergrowth in separate distance bands.
        let (trees, low) = self.0.split_at_mut(MODELS.len());
        for (mut models, kind) in [(trees, Kind::Canopy), (low, Kind::Shrub)] {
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
                let name = format!(r"yard\tree_{}", names.len());
                let texture = bank.put(rbr_image::encode(true, width, height, pixels), "dds")?;
                materials::section(sections, &name, &texture, true);
                scenery::write(&mesh, objects, &name, kind)?;
                names.push(name);
            }
        }
        Ok(())
    }
}

// Stack the original four-view strips without resampling. Leave a transparent
// gutter top and bottom so adjacent trees don't bleed into the lower mips.
fn atlas(rows: &mut [Model], height: u32) -> (u32, Vec<u8>, Mesh) {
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

fn cards(mesh: &mut Mesh, [x, base, z]: [f32; 3], height: f32, half: f32, angle: f32) {
    for i in 0..4 {
        let (sin, cos) = (angle + i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        // Bury the base slightly so the trunk meets the bank on slopes.
        let point = |side: f32, v: f32| [x + side * half * cos, base + (0.97 - v) * height, z - side * half * sin];
        let [a, b, c, d] = [point(-1., 1.), point(1., 1.), point(1., 0.), point(-1., 0.)];
        mesh.positions.extend([a, b, c, a, c, d]);
        mesh.normals.extend([[0., 1., 0.]; 6]);
        let u = i as f32 * 0.25;
        mesh.uvs.extend([[u, 1.], [u + 0.25, 1.], [u + 0.25, 0.], [u, 1.], [u + 0.25, 0.], [u, 0.]]);
    }
}

#[test]
fn atlas_views_share_a_trunk_and_stay_inside_their_quarter() {
    let mut mesh = Mesh::default();
    cards(&mut mesh, [10., 3., -20.], 10., 2., 0.38);
    assert_eq!(mesh.positions.len(), 24);
    assert_eq!(mesh.normals.len(), 24);
    assert_eq!(mesh.uvs.len(), 24);
    for i in 0..4 {
        let start = 6 * i;
        let [a, b, c] = [mesh.positions[start], mesh.positions[start + 1], mesh.positions[start + 2]];
        assert!(((a[0] + b[0]) / 2. - 10.).abs() < 1e-5);
        assert!(((a[2] + b[2]) / 2. + 20.).abs() < 1e-5);
        assert!(a[1] < 3. && (c[1] - a[1] - 10.).abs() < 1e-5);
        let u = i as f32 * 0.25;
        assert_eq!(mesh.uvs[start], [u, 1.]);
        assert_eq!(mesh.uvs[start + 2], [u + 0.25, 0.]);
    }
}

#[test]
fn packed_tree_strips_keep_their_pixels_and_uvs() {
    let row = |width: u32, byte: u8| {
        let mut mesh = Mesh::default();
        cards(&mut mesh, [0.; 3], 2., 1., 0.);
        Model { half_width: 0.5, width, height: 64, pixels: vec![byte; width as usize * 64 * 4], mesh }
    };
    let (width, pixels, mesh) = atlas(&mut [row(64, 22), row(128, 33)], 256);
    assert_eq!(width, 128);
    for (i, card) in mesh.uvs.chunks_exact(6).enumerate() {
        let x = (card[0][0] + card[2][0]) * 0.5 * width as f32;
        let y = (card[0][1] + card[2][1]) * 0.5 * 256.;
        assert_eq!(pixels[(y as usize * 128 + x as usize) * 4], if i < 4 { 22 } else { 33 });
    }
    assert_eq!(mesh.positions.len(), 48);
    assert_eq!(pixels[128 * 128 * 4], 0);
}
