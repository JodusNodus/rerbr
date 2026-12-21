//! Original roadside props from scripts/stage-props. Use its single-primitive,
//! embedded GLBs directly. One shared texture and one object per small site.
mod power;

use super::{verges::Ground, M};
use rbr_btb_writer::{bank::TextureZip, materials, mesh, objects::Objects};
use std::path::{Path, PathBuf};

type Placement = (&'static str, f32, f32, f32);
// Plan east and south, then degrees from facing south towards east.
const SITES: &[&[Placement]] = &[
    &[
        ("forest_stack", 624., 96., 3.),
        ("forest_stack", 627., 96.6, -2.),
        ("forest_stack", 630.2, 96.2, -4.),
        ("forest_stack", 638., 95., 68.),
        ("forest_stack", 643., 93.4, 71.),
    ],
    &[
        ("pasture_rails", 214.19, 144., 180.),
        ("pasture_rails", 218.96, 144., 180.),
        ("pasture_rails", 223.73, 144., 180.),
        ("pasture_gate", 229.25, 144., 180.),
        ("pasture_rails", 234.77, 144., 180.),
        ("pasture_rails", 239.54, 144., 180.),
        ("pasture_rails", 244.31, 144., 180.),
        ("pasture_rails", 249.08, 144., 180.),
        ("pasture_rails", 253.85, 144., 180.),
        ("spring_trough", 239., 145.8, 177.),
    ],
    &[
        ("crowd_rail", 830., 586., 1.),
        ("crowd_rail", 833.6, 586., -1.),
        ("tyre_bundle", 858., 585., -22.),
        ("tyre_bundle", 859.2, 584.6, 12.),
        ("tyre_bundle", 859., 583.4, 4.),
    ],
    &[
        ("forest_table", 573., 493., 166.),
        ("forest_table", 568., 492., 197.),
        ("crowd_rail", 582., 489., 178.),
        ("crowd_rail", 585.5, 489., 182.),
    ],
    power::SUPPLY,
];

pub(super) fn root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("RERBR_PLAYGROUND_PROPS") {
        return Some(dir.into());
    }
    Some(PathBuf::from(std::env::var_os("HOME")?).join("rerbr-tracks/assets/rerbr"))
}

pub fn library() -> Option<PathBuf> {
    let dir = root()?;
    if std::env::var_os("RERBR_PLAYGROUND_PROPS").is_some() {
        return Some(dir);
    }

    SITES.iter().flat_map(|s| s.iter()).all(|&(key, ..)| path(&dir, key).is_file()).then_some(dir)
}

pub(super) fn path(dir: &Path, key: &str) -> PathBuf {
    dir.join(key).join(format!("{key}.glb"))
}

// Leave the small verge plants around the feet of the equipment.
pub fn clearing(x: f32, y: f32) -> bool {
    power::corridor(x, y)
        || [(632., 96., 14., 5.), (234., 145., 25., 6.), (825., 581., 6., 4.), (571., 493., 8., 5.)]
            .iter()
            .any(|&(a, b, w, d)| ((x - a) / w).powi(2) + ((y - b) / d).powi(2) < 1.)
}

const SLOT: usize = 768;
const SIDE: usize = SLOT * 3;

#[derive(Default)]
struct Batch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    triangles: Vec<[u32; 3]>,
}

// Share the last square between two smaller maps and the cable colour.
fn tile(slot: usize) -> Result<(usize, usize, usize), String> {
    match slot {
        0..=7 => Ok((slot % 3 * SLOT, slot / 3 * SLOT, SLOT)),
        8..=9 => Ok((2 * SLOT + (slot - 8) * SLOT / 2, 2 * SLOT, SLOT / 2)),
        _ => Err("Playground prop atlas full".into()),
    }
}

pub(super) fn texture(glb: &gltf::Gltf) -> Result<rbr_image::Image, String> {
    let blob = glb.blob.as_deref().ok_or("missing GLB buffer")?;
    let primitive = glb.meshes().next().and_then(|m| m.primitives().next()).ok_or("missing mesh")?;
    let image =
        primitive.material().pbr_metallic_roughness().base_color_texture().ok_or("missing texture")?.texture().source();
    let gltf::image::Source::View { view, .. } = image.source() else { return Err("expected embedded PNG".into()) };
    let png = blob.get(view.offset()..view.offset() + view.length()).ok_or("invalid image range")?;
    rbr_image::decode_png(png).map_err(|e| e.to_string())
}

pub fn plants(keys: &[&str]) -> Result<Option<Vec<rbr_image::Image>>, String> {
    cards(keys, 512, 256)
}

pub fn cards(keys: &[&str], width: u32, height: u32) -> Result<Option<Vec<rbr_image::Image>>, String> {
    let Some(dir) = root() else { return Ok(None) };
    if !keys.iter().all(|key| path(&dir, key).is_file()) {
        return Ok(None);
    }
    let mut images = Vec::new();
    for key in keys {
        let glb = gltf::Gltf::open(path(&dir, key)).map_err(|e| format!("{key}: {e}"))?;
        let image = texture(&glb)?;
        if image.0 != width || image.1 != height {
            return Err(format!("{key}: expected {width} × {height} plant texture"));
        }
        images.push(image);
    }
    Ok(Some(images))
}

fn read(file: &Path, slot: usize, atlas: &mut [u8]) -> Result<Batch, String> {
    let (x, y, limit) = tile(slot)?;
    let glb = gltf::Gltf::open(file).map_err(|e| e.to_string())?;
    let blob = glb.blob.as_deref().ok_or("missing GLB buffer")?;
    let primitive = glb.meshes().next().and_then(|m| m.primitives().next()).ok_or("missing mesh")?;
    let reader = primitive.reader(|_| Some(blob));
    let (mut w, mut h, mut pixels) = texture(&glb)?;
    while w > limit as u32 || h > limit as u32 {
        (w, h, pixels) = rbr_image::half(w, h, &pixels);
    }
    for (row, line) in pixels.chunks_exact(w as usize * 4).enumerate() {
        let start = 4 * ((row + y) * SIDE + x);
        atlas[start..start + line.len()].copy_from_slice(line);
    }
    let indices: Vec<_> = reader.read_indices().ok_or("missing indices")?.into_u32().collect();
    Ok(Batch {
        positions: reader.read_positions().ok_or("missing positions")?.collect(),
        normals: reader.read_normals().ok_or("missing normals")?.collect(),
        uvs: reader
            .read_tex_coords(0)
            .ok_or("missing UVs")?
            .into_f32()
            .map(|[u, v]| [(x as f32 + u * w as f32) / SIDE as f32, (y as f32 + v * h as f32) / SIDE as f32])
            .collect(),
        // Facing south reflects glTF +Z. Reverse winding to keep geometric normals outward.
        triangles: indices.chunks_exact(3).map(|t| [t[0], t[2], t[1]]).collect(),
    })
}

struct Frame {
    origin: [f32; 3],
    sin: f32,
    cos: f32,
}

impl Frame {
    fn new(ground: &Ground, (key, x, y, angle): Placement) -> Result<Self, String> {
        let (sin, cos) = angle.to_radians().sin_cos();
        let h = ground.at(x, -y).ok_or_else(|| format!("{key} off turf at {x},{y}"))? / M - 0.045;
        Ok(Self { origin: [x / M, h, -y / M], sin, cos })
    }

    fn rotate(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        [x * self.cos + z * self.sin, y, x * self.sin - z * self.cos]
    }

    fn point(&self, p: [f32; 3]) -> [f32; 3] {
        let d = self.rotate(p);
        std::array::from_fn(|i| self.origin[i] + d[i])
    }
}

impl Batch {
    fn place(&mut self, model: &Self, frame: &Frame) {
        let base = self.positions.len() as u32;
        self.positions.extend(model.positions.iter().map(|&p| frame.point(p)));
        self.normals.extend(model.normals.iter().map(|&p| frame.rotate(p)));
        self.uvs.extend_from_slice(&model.uvs);
        self.triangles.extend(model.triangles.iter().map(|t| t.map(|i| i + base)));
    }
}

pub fn write(
    dir: &Path,
    ground: &Ground,
    bank: &mut TextureZip,
    objects: &mut Objects,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<(), String> {
    let mut atlas = vec![0; SIDE * SIDE * 4];
    power::swatch(&mut atlas);
    let mut models = std::collections::BTreeMap::new();
    let material = r"yard\roadside";
    for site in SITES {
        let mut batch = Batch::default();
        let mut line = power::Line::default();
        for &placement in *site {
            let key = placement.0;
            let slot = models.len();
            if let std::collections::btree_map::Entry::Vacant(entry) = models.entry(key) {
                entry.insert(read(&path(dir, key), slot, &mut atlas).map_err(|e| format!("{key}: {e}"))?);
            }
            let frame = Frame::new(ground, placement)?;
            batch.place(&models[key], &frame);
            line.attach(key, &models[key], &frame, &mut batch)?;
        }
        let bytes = mesh::write(&mesh::XMesh {
            positions: &batch.positions,
            normals: &batch.normals,
            uvs: &batch.uvs,
            uvs2: None,
            more: &[],
            triangles: &batch.triangles,
            material,
        });
        // LOD distance is measured from the group centre. Allow for the
        // supply line's longer footprint, including the woodland approach.
        let reach = if site[0].0 == "line_transformer" { 230 } else { 165 };
        objects.add(
            &bytes,
            "identity",
            &format!("LODIn=0\nLODOut={reach}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\n"),
        )?;
    }
    let texture = bank.put(rbr_image::encode(false, SIDE as u32, SIDE as u32, atlas), "dds")?;
    materials::section(sections, material, &texture, false);
    names.push(material.into());
    Ok(())
}

#[test]
fn sites_leave_room_beside_the_road() {
    use geo::{Buffer, Contains, Point};
    let plan = super::plan::build();
    // Reserve 2.2 m for the model radius and 2.5 m for the road setback.
    let margin = 4.7 * super::UNITS_PER_METRE;
    let roads = [plan.gravel.buffer(margin), plan.tarmac.buffer(margin)];
    for &(key, x, y, _) in SITES.iter().flat_map(|site| site.iter()) {
        assert!(!roads.iter().any(|road| road.contains(&Point::new(x as f64, y as f64))), "{key} at {x},{y}");
    }
}

#[test]
fn catalogue_models_fit_the_atlas_and_stay_inside_the_setback() {
    // The local GLBs are optional, just like the Spa tree cache.
    let Some(dir) = library() else { return };
    let keys = SITES.iter().flat_map(|site| site.iter().map(|p| p.0)).collect::<std::collections::BTreeSet<_>>();
    let mut atlas = vec![0; SIDE * SIDE * 4];
    for (slot, key) in keys.into_iter().enumerate() {
        let m = read(&path(&dir, key), slot, &mut atlas).unwrap();
        assert!(!m.triangles.is_empty());
        assert_eq!(m.positions.len(), m.normals.len());
        assert_eq!(m.positions.len(), m.uvs.len());
        for [x, _, z] in m.positions {
            assert!(x.hypot(z) < 2.2, "{key} extends into the road setback");
        }
        for [u, v] in m.uvs {
            let (x, y, size) = tile(slot).unwrap();
            assert!((x..x + size).contains(&((u * SIDE as f32) as usize)));
            assert!((y..y + size).contains(&((v * SIDE as f32) as usize)));
        }
    }
}
