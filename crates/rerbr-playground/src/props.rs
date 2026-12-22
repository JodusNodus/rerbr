//! Original roadside props from rerbr-tracks' scripts/stage-props. Batch the catalogue's
//! embedded GLBs directly. One shared texture and one object per small site.
mod power;

use super::{verges::Ground, M};
use rbr_btb_writer::{bank::TextureZip, materials, mesh, objects::Objects};
use std::path::{Path, PathBuf};

pub(super) type Placement = (&'static str, f32, f32, f32);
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

const FIELD: &[Placement] = &[
    ("be_wire", 208.8, 144., 180.),
    ("be_wire", 204.3, 146.6, 60.),
    ("be_wire", 201.3, 151.8, 60.),
    ("be_wire", 198.3, 157., 60.),
    ("farm_grazer", 222., 153., -14.),
    ("farm_calf", 225.8, 154.6, 19.),
    ("farm_cow", 237., 151.5, 158.),
    ("farm_red", 232., 164., 55.),
    ("farm_feeder", 246., 153., 0.),
    ("farm_tractor", 208., 162., 49.),
];

const SERVICE: &[Placement] =
    &[("marshal_orange", 837.8, 584.6, -21.), ("fan_wave", 831.3, 584.8, 22.), ("be_blocks", 850.3, 588., -4.)];

const TIMBER: &[Placement] = &[
    ("be_logs_a", 623., 96., 3.),
    ("be_logs_b", 626.6, 96.4, -3.),
    ("forest_stack", 630.1, 96., -5.),
    ("be_logs_a", 638., 95., 68.),
    ("be_logs_b", 642., 93.4, 71.),
];

// Board faces look back up each approach. Group only neighbouring boards
// together because the renderer culls the whole group from its centre.
const WAYFINDING: &[&[Placement]] = &[
    &[("park_entry", 853., 593., 72.), ("park_map", 869., 592., 32.), ("park_service", 835., 592., 69.)],
    &[("park_brake", 96., 613., -72.), ("park_gravel", 96., 569., -72.)],
    &[("park_ahead", 116., 481., -73.), ("park_right", 157., 481., -73.)],
    &[("park_jump", 229., 459., -105.), ("park_rough", 314., 526., -75.)],
    &[("park_crest", 563., 482., -73.)],
    &[("park_cross", 752., 459., -105.)],
    &[("park_drift", 544., 316., 39.), ("park_left", 580., 346., 42.)],
    &[("park_sealed", 129., 431., 42.)],
    &[("park_loose", 151., 211., 18.)],
    &[("park_quarry", 587., 99., -106.)],
];

pub(super) fn sites(dir: &Path, bends: &mut Vec<Vec<Placement>>) -> Vec<Vec<Placement>> {
    let available = |key| path(dir, key).is_file();
    let mut groups: Vec<_> = SITES.iter().map(|s| s.to_vec()).collect();
    if TIMBER.iter().all(|p| available(p.0)) {
        groups[0] = TIMBER.to_vec();
    }
    groups[1].extend(FIELD.iter().filter(|p| available(p.0)));
    groups[2].extend(SERVICE.iter().filter(|p| available(p.0)));
    if available("be_rail") {
        // Short run protecting the logging bay, with a gap at the access.
        groups[0].extend((0..5).map(|i| ("be_rail", 625. + 6. * i as f32, 101., 0.)));
    }
    if available("be_chevron_left") && available("be_chevron_right") {
        for mut group in bends.drain(..) {
            group.retain(|p| p.0 != "be_bends" || available(p.0));
            if !group.is_empty() {
                groups.push(group);
            }
        }
    }
    for site in WAYFINDING {
        let boards: Vec<_> = site.iter().copied().filter(|p| available(p.0)).collect();
        if !boards.is_empty() {
            groups.push(boards);
        }
    }
    groups
}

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
        || WAYFINDING
            .iter()
            .flat_map(|group| group.iter())
            .any(|&(_, a, b, _)| (x - a).abs() < 4.5 && (y - b).abs() < 4.5)
        || [(632., 96., 14., 5.), (224., 154., 36., 20.), (825., 581., 6., 4.), (571., 493., 8., 5.)]
            .iter()
            .any(|&(a, b, w, d)| ((x - a) / w).powi(2) + ((y - b) / d).powi(2) < 1.)
}

const SLOT: usize = 512;
const COLS: usize = 6;
const SIDE: usize = SLOT * COLS;
const CAPACITY: usize = COLS * COLS - 1;

#[derive(Default)]
struct Batch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    triangles: Vec<[u32; 3]>,
}

// Reserve the last square on each page for the cable colours.
fn tile(slot: usize) -> Result<(usize, usize, usize), String> {
    if slot >= CAPACITY {
        return Err("model exceeds prop page".into());
    }
    Ok((slot % COLS * SLOT, slot / COLS * SLOT, SLOT))
}

pub(super) fn texture(glb: &gltf::Gltf) -> Result<rbr_image::Image, String> {
    let primitive = glb.meshes().next().and_then(|m| m.primitives().next()).ok_or("missing mesh")?;
    embedded(glb, &primitive)
}

fn embedded(glb: &gltf::Gltf, primitive: &gltf::Primitive) -> Result<rbr_image::Image, String> {
    rbr_image::decode_image(image_bytes(glb, primitive)?).ok_or("invalid prop image".into())
}

fn image_bytes<'a>(glb: &'a gltf::Gltf, primitive: &gltf::Primitive) -> Result<&'a [u8], String> {
    let blob = glb.blob.as_deref().ok_or("missing GLB buffer")?;
    let image =
        primitive.material().pbr_metallic_roughness().base_color_texture().ok_or("missing texture")?.texture().source();
    let gltf::image::Source::View { view, .. } = image.source() else { return Err("expected embedded image".into()) };
    let bytes = blob.get(view.offset()..view.offset() + view.length()).ok_or("invalid image range")?;
    Ok(bytes)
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

fn read(glb: &gltf::Gltf, slot: usize, atlas: &mut [u8]) -> Result<Batch, String> {
    let blob = glb.blob.as_deref().ok_or("missing GLB buffer")?;
    let mut batch = Batch::default();
    for (i, primitive) in glb.meshes().next().ok_or("missing mesh")?.primitives().enumerate() {
        let (x, y, limit) = tile(slot + i)?;
        let reader = primitive.reader(|_| Some(blob));
        let (mut w, mut h, mut pixels) = embedded(glb, &primitive)?;
        while w > limit as u32 || h > limit as u32 {
            (w, h, pixels) = rbr_image::half(w, h, &pixels);
        }
        for (row, line) in pixels.chunks_exact(w as usize * 4).enumerate() {
            let start = 4 * ((row + y) * SIDE + x);
            atlas[start..start + line.len()].copy_from_slice(line);
        }
        let base = batch.positions.len() as u32;
        let indices: Vec<_> = reader.read_indices().ok_or("missing indices")?.into_u32().collect();
        batch.positions.extend(reader.read_positions().ok_or("missing positions")?);
        batch.normals.extend(reader.read_normals().ok_or("missing normals")?);
        batch.uvs.extend(reader.read_tex_coords(0).ok_or("missing UVs")?.into_f32().map(|[u, v]| {
            let coord = |a: usize, t: f32, d: u32| (a as f32 + (t * d as f32).clamp(0.5, d as f32 - 0.5)) / SIDE as f32;
            [coord(x, u, w), coord(y, v, h)]
        }));
        // Facing south reflects glTF +Z. Reverse winding to keep geometric normals outward.
        batch.triangles.extend(indices.chunks_exact(3).map(|t| [base + t[0], base + t[2], base + t[1]]));
    }
    Ok(batch)
}

struct Frame {
    origin: [f32; 3],
    sin: f32,
    cos: f32,
    grade: f32,
}

impl Frame {
    fn new(ground: &Ground, (key, x, y, angle): Placement) -> Result<Self, String> {
        let (sin, cos) = angle.to_radians().sin_cos();
        let h = ground.at(x, -y).ok_or_else(|| format!("{key} off turf at {x},{y}"))? / M - 0.045;
        // Fit the four-metre spans to their shared endpoints. Shearing along
        // local X keeps the posts vertical and the rail joints flush.
        let (h, grade) = if matches!(key, "be_rail" | "be_wire") {
            let end = |d: f32| {
                ground
                    .at(x + d * M * cos, -y + d * M * sin)
                    .map(|v| v / M - 0.045)
                    .ok_or_else(|| format!("{key} end off turf at {x},{y}"))
            };
            let (a, b) = (end(-2.)?, end(2.)?);
            ((a + b) * 0.5, (b - a) * 0.25)
        } else {
            (h, 0.)
        };
        Ok(Self { origin: [x / M, h, -y / M], sin, cos, grade })
    }

    fn rotate(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        [x * self.cos + z * self.sin, y, x * self.sin - z * self.cos]
    }

    fn point(&self, p: [f32; 3]) -> [f32; 3] {
        let mut d = self.rotate(p);
        d[1] += self.grade * p[0];
        std::array::from_fn(|i| self.origin[i] + d[i])
    }
}

impl Batch {
    fn place(&mut self, model: &Self, frame: &Frame) {
        let base = self.positions.len() as u32;
        self.positions.extend(model.positions.iter().map(|&p| frame.point(p)));
        self.normals.extend(model.normals.iter().map(|&[x, y, z]| {
            // Inverse transpose of the span shear.
            let v = frame.rotate([x - frame.grade * y, y, z]);
            let len = v[0].hypot(v[1]).hypot(v[2]).max(1e-8);
            v.map(|c| c / len)
        }));
        self.uvs.extend_from_slice(&model.uvs);
        self.triangles.extend(model.triangles.iter().map(|t| t.map(|i| i + base)));
    }
}

pub fn write(
    dir: &Path,
    sites: &[Vec<Placement>],
    ground: &Ground,
    bank: &mut TextureZip,
    objects: &mut Objects,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<(), String> {
    let mut pages: Vec<Vec<u8>> = Vec::new();
    let mut slot = CAPACITY;
    // Sign variants have different UVs into the same embedded PNG.
    let mut shared = std::collections::BTreeMap::<Vec<u8>, (usize, usize)>::new();
    let mut models = std::collections::BTreeMap::new();
    for site in sites {
        let mut batches = std::collections::BTreeMap::<usize, Batch>::new();
        let mut line = power::Line::default();
        for &placement in site {
            let key = placement.0;
            if let std::collections::btree_map::Entry::Vacant(entry) = models.entry(key) {
                let glb = gltf::Gltf::open(path(dir, key)).map_err(|e| format!("{key}: {e}"))?;
                let mesh = glb.meshes().next().ok_or("missing mesh")?;
                let count = mesh.primitives().count();
                let image = if count == 1 && key.starts_with("park_") {
                    Some(image_bytes(&glb, &mesh.primitives().next().unwrap())?)
                } else {
                    None
                };
                if let Some(&(page, previous)) = image.and_then(|png| shared.get(png)) {
                    entry.insert((page, read(&glb, previous, &mut pages[page])?));
                } else {
                    if slot + count > CAPACITY {
                        let mut atlas = vec![0; SIDE * SIDE * 4];
                        power::swatch(&mut atlas);
                        pages.push(atlas);
                        slot = 0;
                    }
                    let page = pages.len() - 1;
                    let model = read(&glb, slot, &mut pages[page]).map_err(|e| format!("{key}: {e}"))?;
                    // Keep sunlit galvanized steel and concrete below sign-white.
                    if matches!(key, "be_rail" | "be_blocks") {
                        let (x, y, size) = tile(slot)?;
                        for row in y..y + size {
                            let start = 4 * (row * SIDE + x);
                            for pixel in pages[page][start..start + size * 4].chunks_exact_mut(4) {
                                for channel in &mut pixel[..3] {
                                    *channel = (*channel as f32 * 0.82) as u8;
                                }
                            }
                        }
                    }
                    entry.insert((page, model));
                    if let Some(png) = image {
                        shared.insert(png.to_vec(), (page, slot));
                    }
                    slot += count;
                }
            }
            let (page, model) = &models[key];
            let batch = batches.entry(*page).or_default();
            let frame = Frame::new(ground, placement)?;
            batch.place(model, &frame);
            line.attach(key, model, &frame, batch)?;
        }
        for (page, batch) in batches {
            let material = format!(r"yard\roadside_{page}");
            let bytes = mesh::write(&mesh::XMesh {
                positions: &batch.positions,
                normals: &batch.normals,
                uvs: &batch.uvs,
                uvs2: None,
                more: &[],
                triangles: &batch.triangles,
                material: &material,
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
    }
    println!("Roadside models: {}, atlas pages: {}", models.len(), pages.len());
    for (page, atlas) in pages.into_iter().enumerate() {
        let material = format!(r"yard\roadside_{page}");
        let texture = bank.put(rbr_image::encode(false, SIDE as u32, SIDE as u32, atlas), "dds")?;
        materials::section(sections, &material, &texture, false);
        names.push(material);
    }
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
        let m = read(&gltf::Gltf::open(path(&dir, key)).unwrap(), slot, &mut atlas).unwrap();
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

#[test]
fn catalogue_scenery_stays_on_turf_and_keeps_all_materials() {
    let Some(dir) = library() else { return };
    let plan = super::plan::build();
    let grass = super::Mesh::flat(&plan.grass);
    let ground = Ground::new(&grass);
    let mut bends = super::signs::bends(&plan, &ground);
    let groups = sites(&dir, &mut bends);
    let mut atlas = vec![0; SIDE * SIDE * 4];
    let mut models = std::collections::BTreeMap::new();
    for &placement @ (key, ..) in groups.iter().flatten() {
        let model = models.entry(key).or_insert_with(|| {
            let glb = gltf::Gltf::open(path(&dir, key)).unwrap();
            let m = read(&glb, 0, &mut atlas).unwrap();
            let indices: usize = glb.meshes().next().unwrap().primitives().map(|p| p.indices().unwrap().count()).sum();
            assert_eq!(m.triangles.len() * 3, indices, "{key}");
            m
        });
        if placement.2 >= 650. {
            continue;
        } // The supply line continues beyond the plan.
        let frame = Frame::new(&ground, placement).unwrap();
        for &p in &model.positions {
            let [x, _, z] = frame.point(p);
            assert!(ground.at(x * M, z * M).is_some(), "{key} at {},{}", x * M, -z * M);
        }
    }
    assert_eq!(groups.iter().chain(&bends).flatten().filter(|p| p.0.starts_with("be_chevron")).count(), 24);
}

#[test]
fn adjacent_rail_spans_meet_on_changing_grades() {
    let mut land = super::Mesh::default();
    for (a, b, h) in [(0., 6., 0.), (6., 12., 1.)] {
        let p = [a, h, -6.];
        let q = [b, 1., -6.];
        let r = [b, 1., 0.];
        land.face([p, q, r]);
        land.face([p, r, [a, h, 0.]]);
    }
    let ground = Ground::new(&land);
    let span = |x| Frame::new(&ground, ("be_rail", x, 3., 0.)).unwrap();
    let a = span(3.).point([2., 0.6, 0.]);
    let b = span(9.).point([-2., 0.6, 0.]);
    assert!(a.into_iter().zip(b).all(|(u, v)| (u - v).abs() < 1e-5));
}
