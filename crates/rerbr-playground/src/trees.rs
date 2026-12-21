//! Spa Chevron's Poly Haven tree bakes. Each atlas holds four views
//! side by side (track maker a8e4a2972, trees::card_triangles).
use super::{
    scenery::{self, Kind, Model},
    Mesh,
};
use rbr_btb_writer::{bank::TextureZip, objects::Objects};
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

pub struct Forest {
    spa: Vec<Model>,
    spruce: Vec<Model>,
}

const SPRUCE: [&str; 4] = ["spruce_young", "spruce_edge", "spruce_stand", "spruce_old"];

// Group trees by age as well as species. A few outliers break up the skyline.
fn spruce_shape(height: f32, stand: f64) -> usize {
    if height < 10. {
        0
    } else if height > 18. {
        3
    } else if stand > 0.15 {
        2
    } else {
        1
    }
}

impl Forest {
    pub fn load(cache: Option<&Path>) -> Result<Option<Self>, String> {
        let spa = cache.map(Self::load_spa).transpose()?.unwrap_or_default();
        let mut spruce: Vec<_> = super::props::cards(&SPRUCE, 1024, 704)?
            .unwrap_or_default()
            .into_iter()
            .zip([3.9 / 7.5, 6.4 / 15., 5.2 / 19., 7. / 23.])
            .map(|((width, height, pixels), ratio)| Model {
                half_width: ratio * 0.5,
                width,
                height,
                pixels,
                mesh: Mesh::default(),
            })
            .collect();
        for model in &mut spruce {
            super::november::foliage(&mut model.pixels, super::november::NEEDLES);
        }
        Ok((!spa.is_empty() || !spruce.is_empty()).then_some(Self { spa, spruce }))
    }

    fn load_spa(dir: &Path) -> Result<Vec<Model>, String> {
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
            let conifer = key.starts_with("fir_") || key.starts_with("pine_");
            super::november::foliage(
                &mut rgba,
                if conifer { super::november::NEEDLES } else { super::november::HEDGE },
            );
            models.push(Model { half_width, width: w, height: h, pixels: rgba, mesh: Mesh::default() });
        }
        Ok(models)
    }

    pub fn place(&mut self, pos: [f32; 3], height: f32, broadleaf: bool) -> bool {
        let [x, _, z] = pos;
        let seed = x.to_bits().wrapping_mul(0x9e3779b9) ^ z.to_bits().wrapping_mul(0x85ebca6b);
        let stand = super::terrain::field(x as f64, -z as f64, 56., 410);
        let specimen = super::banks::hash((x * 100.) as i64, (z * 100.) as i64, 411);
        let model = if !broadleaf && !self.spruce.is_empty() && (self.spa.is_empty() || specimen < 0.55 + 0.65 * stand)
        {
            &mut self.spruce[spruce_shape(height, stand)]
        } else if self.spa.is_empty() {
            return false;
        } else {
            &mut self.spa[if broadleaf { 6 + seed as usize % 2 } else { seed as usize % 6 }]
        };
        let angle = (seed >> 8) as f32 * (std::f32::consts::PI / 16777216.);
        cards(&mut model.mesh, pos, height * super::M, model.half_width * height * super::M, angle);
        true
    }

    pub fn sapling(&mut self, pos: [f32; 3], height: f32, seed: u64) -> bool {
        if self.spa.len() <= MODELS.len() {
            return false;
        }
        let model = &mut self.spa[MODELS.len() + seed as usize % SAPLINGS.len()];
        cards(&mut model.mesh, pos, height * super::M, model.half_width * height * super::M, seed as f32 * 0.001);
        true
    }

    pub fn shrub(&mut self, pos: [f32; 3], height: f32, seed: u64) -> bool {
        let start = MODELS.len() + SAPLINGS.len();
        if self.spa.len() <= start {
            return false;
        }
        let index = if self.spa.len() > start + SHRUBS.len() && !seed.is_multiple_of(3) {
            SHRUBS.len() + seed as usize % THICK.len()
        } else {
            seed as usize % SHRUBS.len()
        };
        let model = &mut self.spa[start + index];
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
        let mut low = self.spa.split_off(self.spa.len().min(MODELS.len()));
        self.spa.retain(|m| !m.mesh.positions.is_empty());
        // Four 768px Spa rows plus gutters leave exactly one 704px spruce
        // slot. Fill it before starting the second sheet with the other pines.
        let slot = self.spa.len().min(4);
        let mut spruce = self.spruce.into_iter();
        if let Some(first) = spruce.next() {
            self.spa.insert(slot, first);
        }
        self.spa.extend(spruce);
        for (models, kind) in [(&mut self.spa, Kind::Canopy), (&mut low, Kind::Shrub)] {
            scenery::write_cards(models, kind, bank, objects, sections, names)?;
        }
        Ok(())
    }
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
    let (width, pixels, mesh) = scenery::atlas(&mut [row(64, 22), row(128, 33)], 256);
    assert_eq!(width, 128);
    for (i, card) in mesh.uvs.chunks_exact(6).enumerate() {
        let x = (card[0][0] + card[2][0]) * 0.5 * width as f32;
        let y = (card[0][1] + card[2][1]) * 0.5 * 256.;
        assert_eq!(pixels[(y as usize * 128 + x as usize) * 4], if i < 4 { 22 } else { 33 });
    }
    assert_eq!(mesh.positions.len(), 48);
    assert_eq!(pixels[128 * 128 * 4], 0);
}

#[test]
fn spruce_pack_alone_handles_conifers_and_leaves_other_plants_to_fallback() {
    let mut forest = Forest {
        spa: vec![],
        spruce: (0..4)
            .map(|_| Model { half_width: 0.2, width: 4, height: 1, pixels: vec![0; 16], mesh: Mesh::default() })
            .collect(),
    };
    let p = [100., 0., -50.];
    assert!(forest.place(p, 8., false));
    assert!(forest.place(p, 21., false));
    assert_eq!(forest.spruce[0].mesh.positions.len(), 24);
    assert_eq!(forest.spruce[3].mesh.positions.len(), 24);
    assert!(!forest.place(p, 9., true));
    assert!(!forest.sapling(p, 1., 2));
    assert!(!forest.shrub(p, 1., 2));
}
