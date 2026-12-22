//! Original deciduous GLBs from rerbr-tracks' scripts/stage-props/woodland.py. Place the
//! two silhouette quads everywhere, and their solid wood along the road.
use super::{
    banks::hash,
    props,
    scenery::{self, Kind},
    surface::dryness,
    terrain::field,
    Mesh, M,
};
use rbr_btb_writer::{bank::TextureZip, materials, objects::Objects};
use std::path::Path;

const SPECIES: [&str; 6] = ["oak", "beech", "birch", "alder", "hornbeam", "snag"];
const WIDTH: usize = 3840;
const HEIGHT: usize = 4064;
const CARDS: usize = Kind::Crown.vertices();
const LIVING: usize = 15;

pub struct Woodland {
    models: Vec<Mesh>,
    pixels: Vec<u8>,
    crowns: Mesh,
    forks: Mesh,
    snags: Mesh,
}

// Three variants per row. The snags use only the last 64 pixels of height.
fn model(file: &Path, slot: usize, atlas: &mut [u8]) -> Result<Mesh, String> {
    let glb = gltf::Gltf::open(file).map_err(|e| e.to_string())?;
    let blob = glb.blob.as_deref().ok_or("missing GLB buffer")?;
    let primitive = glb.meshes().next().and_then(|m| m.primitives().next()).ok_or("missing tree geometry")?;
    let (w, h, mut pixels) = props::texture(&glb)?;
    let living = slot < LIVING;
    if w != 1280 || h != if living { 800 } else { 64 } {
        return Err("unexpected tree texture dimensions".into());
    }
    if living {
        super::november::deciduous(&mut pixels, w, slot);
    }
    let (x, y) = (slot % 3 * 1280, slot / 3 * 800);
    for (j, row) in pixels.chunks_exact(4 * w as usize).enumerate() {
        let start = 4 * ((j + y) * WIDTH + x);
        atlas[start..start + row.len()].copy_from_slice(row);
    }
    let reader = primitive.reader(|_| Some(blob));
    let points: Vec<_> = reader.read_positions().ok_or("missing positions")?.collect();
    let normals: Vec<_> = reader.read_normals().ok_or("missing normals")?.collect();
    let uv: Vec<_> = reader.read_tex_coords(0).ok_or("missing UVs")?.into_f32().collect();
    let indices: Vec<_> = reader.read_indices().ok_or("missing indices")?.into_u32().collect();
    let expected = if living { CARDS + Kind::Forks.vertices() } else { Kind::Snag.vertices() };
    if indices.len() != expected
        || points.len() != normals.len()
        || points.len() != uv.len()
        || indices.iter().any(|&i| i as usize >= points.len())
        || living && indices.chunks_exact(6).any(|q| q[0] != q[3] || q[2] != q[4])
    {
        return Err("unexpected woodland mesh layout".into());
    }
    let height = points.iter().map(|p| p[1]).fold(0., f32::max);
    if height <= 0. {
        return Err("invalid tree height".into());
    }
    let mut mesh = Mesh::default();
    for (j, index) in indices.into_iter().enumerate() {
        let i = index as usize;
        let card = living && j < CARDS;
        mesh.positions.push(points[i].map(|v| v / height));
        mesh.normals.push(if card { [0., 1., 0.] } else { normals[i] });
        let [u, v] = uv[i];
        mesh.uvs.push([(x as f32 + u * w as f32) / WIDTH as f32, (y as f32 + v * h as f32) / HEIGHT as f32]);
    }
    Ok(mesh)
}

fn species(x: f64, y: f64, roll: f64) -> usize {
    if roll < 0.022 {
        return 5;
    }
    if dryness(x, y) < 0.26 && roll < 0.72 {
        return 3;
    }
    let stand = field(x, y, 46., 390) + 0.66 * (roll - 0.5);
    if stand < -0.5 {
        2
    } else if stand < 0. {
        1
    } else if stand < 0.48 {
        0
    } else {
        4
    }
}

impl Woodland {
    pub fn load() -> Result<Option<Self>, String> {
        let Some(dir) = props::root() else { return Ok(None) };
        let paths: Vec<_> = SPECIES
            .iter()
            .flat_map(|key| (1..=3).map(move |i| format!("tree_{key}_{i}")))
            .map(|key| props::path(&dir, &key))
            .collect();
        if paths.iter().any(|p| !p.is_file()) {
            return Ok(None);
        }
        let mut pixels = vec![0; WIDTH * HEIGHT * 4];
        let models = paths
            .iter()
            .enumerate()
            .map(|(i, p)| model(p, i, &mut pixels).map_err(|e| format!("{}: {e}", p.display())))
            .collect::<Result<_, _>>()?;
        Ok(Some(Self { models, pixels, crowns: Mesh::default(), forks: Mesh::default(), snags: Mesh::default() }))
    }

    pub fn place(&mut self, [x, h, z]: [f32; 3], height: f32, close: bool) {
        let rand = |salt| hash((x * 100.) as i64, (z * 100.) as i64, salt);
        let kind = species(x as f64, -z as f64, rand(391));
        let slot = 3 * kind + (3. * rand(392)) as usize;
        let src = &self.models[slot];
        let (sin, cos) = (std::f32::consts::TAU * rand(393) as f32).sin_cos();
        let rotate = |[a, b, c]: [f32; 3]| [a * cos - c * sin, b, c * cos + a * sin];
        let size = height * M * [1., 1.09, 1., 0.93, 0.84, 0.46][kind];
        let add = |dst: &mut Mesh, range: std::ops::Range<usize>| {
            for i in range {
                let [a, b, c] = rotate(src.positions[i]);
                dst.positions.push([x + a * size, h + (b - 0.035) * size, z + c * size]);
                dst.normals.push(rotate(src.normals[i]));
                dst.uvs.push(src.uvs[i]);
            }
        };
        if slot >= LIVING {
            add(&mut self.snags, 0..src.positions.len());
        } else {
            add(&mut self.crowns, 0..CARDS);
            if close {
                add(&mut self.forks, CARDS..src.positions.len());
            }
        }
    }

    pub fn write(
        self,
        bank: &mut TextureZip,
        objects: &mut Objects,
        sections: &mut String,
        names: &mut Vec<String>,
    ) -> Result<(), String> {
        let name = String::from(r"yard\woodland");
        let texture = bank.put(rbr_image::encode(true, WIDTH as u32, HEIGHT as u32, self.pixels), "dds")?;
        materials::section(sections, &name, &texture, true);
        for (mesh, kind) in [(self.crowns, Kind::Crown), (self.forks, Kind::Forks), (self.snags, Kind::Snag)] {
            scenery::write(&mesh, objects, &name, kind)?;
        }
        names.push(name);
        Ok(())
    }
}

#[test]
fn alder_prefers_wet_soil_and_all_species_occur() {
    let mut seen = [false; SPECIES.len()];
    for x in (0..1000).step_by(20) {
        for y in (0..650).step_by(20) {
            let i = species(x as f64, y as f64, hash(x, y, 391));
            seen[i] = true;
            if SPECIES[i] == "alder" {
                assert!(dryness(x as f64, y as f64) < 0.26)
            }
        }
    }
    assert!(seen.into_iter().all(|present| present));
}

#[test]
fn distant_trees_keep_the_same_silhouette_without_solid_forks() {
    let mut stand = Woodland {
        pixels: vec![],
        crowns: Mesh::default(),
        forks: Mesh::default(),
        snags: Mesh::default(),
        models: (0..18)
            .map(|i| {
                let n = if i < LIVING { CARDS + Kind::Forks.vertices() } else { Kind::Snag.vertices() };
                Mesh {
                    positions: vec![[0.2, 0.5, 0.]; n],
                    normals: vec![[0., 1., 0.]; n],
                    uvs: vec![[0.3, 0.8]; n],
                    ..Mesh::default()
                }
            })
            .collect(),
    };
    for close in [true, false] {
        stand.place([90., 0., -210.], 10., close);
    }
    assert_eq!(stand.crowns.positions.len(), 2 * CARDS);
    assert_eq!(stand.crowns.positions[..CARDS], stand.crowns.positions[CARDS..]);
    assert_eq!(stand.forks.positions.len(), Kind::Forks.vertices());
    assert_eq!(stand.crowns.positions[0], stand.forks.positions[0]);
}
