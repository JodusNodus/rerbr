//! Seamless ten-metre material tiles. Sample the same field at several
//! scales so the ground retains variation as the fine grain mips out.
fn noise(x: u32, y: u32, period: u32) -> f32 {
    let at = |i: u32, j: u32| {
        let mut h = (i % period).wrapping_mul(0x9e3779b9) ^ (j % period).wrapping_mul(0x85ebca6b);
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
        (h >> 16) as f32 / 32768. - 1.
    };
    let cell = 512 / period;
    let (i, j) = (x / cell, y / cell);
    let mix = |a, b, t| a + (b - a) * ((t % cell) as f32 / cell as f32);
    mix(mix(at(i, j), at(i + 1, j), x), mix(at(i, j + 1), at(i + 1, j + 1), x), y)
}

pub fn tile(id: i32, rgb: [i32; 3]) -> (u32, Vec<u8>) {
    let size = if id == 0 { 128 } else { 512 };
    let mut pixels = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let n = |period| noise(x, y, period);
            let variation = match id {
                17 => 9. * n(8) + 10. * n(64) + 21. * n(256) + 24. * n(512),
                97 => 13. * n(4) + 14. * n(16) + 9. * n(128) + 26. * n(512),
                37 => 4. * n(8) + 6. * n(64) + 15. * n(512),
                _ => 7. * n(512),
            };
            pixels.extend(rgb.map(|v| (v as f32 + variation) as u8));
            pixels.push(255);
        }
    }
    (size, pixels)
}

use super::Mesh;
use rbr_btb_writer::{bank::TextureZip, materials};
use std::path::{Path, PathBuf};

const MAPS: [&str; 4] = ["Grass006", "Ground023", "Gravel032", "Asphalt012"];

pub fn catalogue() -> Option<PathBuf> {
    let dir = Path::new(&std::env::var_os("HOME")?).join("rerbr-tracks/assets/catalogue/terrain");
    MAPS.iter().all(|id| dir.join(id).join("diff.jpg").is_file()).then_some(dir)
}

// Centre each ambientCG scan on the
// track palette, keeping variations between the stones and grass blades.
pub(super) fn scan(dir: &Path, id: &str, target: [i32; 3]) -> Result<Vec<u8>, String> {
    let path = dir.join(id).join("diff.jpg");
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (w, h, rgba) = rbr_image::decode_image(&bytes).ok_or_else(|| format!("cannot decode {id}"))?;
    if (w, h) != (2048, 2048) {
        return Err(format!("expected a 2K tile for {id}"));
    }
    let (_, _, mut pixels) = rbr_image::half(w, h, &rgba);
    let mut mean = [0_i64; 3];
    for texel in pixels.chunks_exact(4) {
        for c in 0..3 {
            mean[c] += texel[c] as i64;
        }
    }
    let mean = mean.map(|sum| (sum / (1024 * 1024)) as i32);
    let chroma = match id {
        "Asphalt012" | "Asphalt021" => 0,
        "Grass006" | "Gravel015" | "Gravel032" => 1,
        _ => 3,
    };
    for texel in pixels.chunks_exact_mut(4) {
        let detail = [0, 1, 2].map(|c| texel[c] as i32 - mean[c]);
        let luma = (detail[0] + 2 * detail[1] + detail[2]) / 4;
        for c in 0..3 {
            let fine = luma + (detail[c] - luma) * chroma / 4;
            texel[c] = (target[c] + fine).clamp(0, 255) as u8;
        }
    }
    Ok(pixels)
}

// Exposed grass dries in patches. Use the same field for standing stems.
pub fn dryness(x: f64, y: f64) -> f64 {
    use super::terrain::{ease, field};
    ease(0.42 + 0.53 * field(x, y, 34., 90) + 0.35 * field(x, y, 11., 91) + 0.2 * field(x, y, 3., 92))
}

// Bucket the actual trees over their root zones. Near a mixed stand the
// nearest crowns blend smoothly, independent of which order we planted them.
#[derive(Default)]
pub struct Floor {
    cells: std::collections::HashMap<(i32, i32), Vec<Root>>,
}

struct Root {
    x: f32,
    z: f32,
    radius: f32,
    broad: bool,
}

impl Floor {
    fn cell(x: f32) -> i32 {
        (x / 12.).floor() as i32
    }

    pub fn tree(&mut self, x: f32, z: f32, height: f32, broad: bool) {
        let radius = height * super::M * if broad { 0.58 } else { 0.39 };
        for i in Self::cell(x - radius)..=Self::cell(x + radius) {
            for j in Self::cell(z - radius)..=Self::cell(z + radius) {
                self.cells.entry((i, j)).or_default().push(Root { x, z, radius, broad });
            }
        }
    }

    pub(super) fn cover(&self, [x, _, z]: [f32; 3]) -> [f32; 2] {
        let mut cover = [0_f32; 2];
        if let Some(roots) = self.cells.get(&(Self::cell(x), Self::cell(z))) {
            for root in roots {
                let r2 = ((x - root.x).powi(2) + (z - root.z).powi(2)) / root.radius.powi(2);
                let shade = super::terrain::ease((1. - r2) as f64) as f32;
                let weight = &mut cover[root.broad as usize];
                *weight = weight.max(shade);
            }
        }
        cover
    }
}

fn soil([x, _, z]: [f32; 3], up: f32) -> f32 {
    let patches = (super::terrain::field(x as f64, -z as f64, 24., 16)
        + super::terrain::field(x as f64, -z as f64, 6., 17)) as f32;
    (0.24 + 0.085 * patches + 2.45 * (1. - up)).clamp(0., 1.)
}

// Only part of the turf carries long grass. Split after smoothing so the
// exposed patches keep the exact same normals, weights and collision.
pub fn cover(mut turf: Mesh) -> [Mesh; 2] {
    turf.edge.resize(turf.positions.len(), 0.);
    let mut parts: [Mesh; 2] = std::array::from_fn(|_| Mesh::default());
    for i in (0..turf.positions.len()).step_by(3) {
        let range = i..i + 3;
        let mean = |axis: usize| turf.positions[range.clone()].iter().map(|p| p[axis] as f64).sum::<f64>() / 3.;
        let (x, y) = (mean(0), -mean(2));
        let patch = super::terrain::field(x, y, 7., 30) + 0.58 * super::terrain::field(x, y, 2., 31);
        let grit = turf.edge[range.clone()].iter().sum::<f32>() / 3.;
        let bare = super::service::clearing(x as f32, y as f32)
            || grit > 0.48
            || patch + 0.75 < 1.55 * grit as f64
            || turf.normals[i][1] < 0.82;
        let part = &mut parts[bare as usize];
        part.positions.extend_from_slice(&turf.positions[range.clone()]);
        part.normals.extend_from_slice(&turf.normals[range.clone()]);
        part.wear.extend_from_slice(&turf.wear[range.clone()]);
        if !turf.dry.is_empty() {
            part.dry.extend_from_slice(&turf.dry[range.clone()]);
        }
        part.edge.extend_from_slice(&turf.edge[range]);
    }
    parts
}

// Both sides of the physical seam use the same loose, soil-stained stones.
pub fn grit(bank: &mut TextureZip, dir: Option<&Path>) -> Result<String, String> {
    let colour = [145, 142, 135];
    let (size, pixels) = if let Some(dir) = dir {
        let map = if dir.join("Gravel015/diff.jpg").is_file() { "Gravel015" } else { MAPS[2] };
        (1024, scan(dir, map, colour)?)
    } else {
        tile(17, colour)
    };
    bank.put(rbr_image::encode(false, size, size, pixels), "dds")
}

// Loose material dragged off the quarry and pad exits. These are the
// junctions on the plan, in SVG units east and south. Leave the brake tests clear.
fn tracked_grit([x, _, z]: [f32; 3]) -> f32 {
    let (x, y) = (x as f64, -z as f64);
    let distance = [(600., 110.), (600., 390.), (318., 103.), (140., 261.), (140., 425.), (28., 530.), (962., 561.)]
        .into_iter()
        .map(|(a, b)| (x - a).hypot(y - b))
        .fold(f64::INFINITY, f64::min);
    let grain = super::terrain::field(x, y, 4., 47);
    (super::terrain::ease((24. - distance) / 18.) * (0.63 + 0.30 * grain)) as f32
}

// Use the renderer's wide second sample and hue variation. Only the
// detail UV scale changes. BTB still sees the same UV0 and surface IDs.
pub fn material(
    bank: &mut TextureZip,
    dir: Option<&Path>,
    grit: &str,
    id: i32,
    rgb: [i32; 3],
    mesh: &mut Mesh,
    floor: &Floor,
) -> Result<(String, materials::Extras), String> {
    let scan_dir = dir.filter(|_| id != 0);
    let (size, mut pixels) = if let Some(dir) = scan_dir {
        let map = match id {
            97 => MAPS[0],
            17 => MAPS[2],
            37 => MAPS[3],
            _ => unreachable!(),
        };
        (1024, scan(dir, map, rgb)?)
    } else {
        tile(id, rgb)
    };
    if id == 97 {
        rbr_btb_writer::roadside::november_grass(&mut pixels, size as usize, 0.53);
    }
    let mut extras = materials::Extras::default();
    let texture = if id == 0 {
        bank.put(rbr_formats::dds::rgba8_file(size, size, &pixels), "dds")?
    } else {
        bank.put(rbr_image::encode(false, size, size, pixels.clone()), "dds")?
    };
    if id == 97 {
        extras.grass = rbr_btb::scene::Grass::Grows(0);
    }
    if id == 0 || (id == 37 && scan_dir.is_none()) {
        return Ok((texture, extras));
    }
    let mut scale = [[1.; 2]; 4];
    let second = match id {
        97 if scan_dir.is_none() => {
            mesh.wear.resize(mesh.positions.len(), 0.);
            texture.clone()
        }
        97 => {
            // Ground023 already has scattered leaves. Expose that layer under
            // broadleaf crowns and keep the greener ground under conifers.
            mesh.wear.clear();
            mesh.dry.clear();
            for (i, (&p, n)) in mesh.positions.iter().zip(&mesh.normals).enumerate() {
                let [needles, leaves] = floor.cover(p);
                let grit = mesh.edge.get(i).copied().unwrap_or_default();
                let bare = soil(p, n[1]);
                let under = 0.41 * needles + 0.98 * leaves;
                let wear = bare + (1. - bare) * under.min(1.) * (1. - grit);
                let meadow = 0.78 * dryness(p[0] as f64, -p[2] as f64) as f32 * (1. - grit) * (1. - wear);
                mesh.wear.push(wear);
                mesh.dry.push(meadow * (1. - needles.max(leaves)));
            }
            scale[0] = [5.; 2];
            scale[1] = [3.5; 2];
            let dirt = scan(scan_dir.ok_or("soil layer requires a terrain catalogue")?, MAPS[1], [111, 93, 65])?;
            bank.put(rbr_image::encode(false, size, size, dirt), "dds")?
        }
        37 => {
            mesh.edge = mesh.positions.iter().copied().map(tracked_grit).collect();
            scale[0] = [2.5; 2];
            if let Some(dir) = scan_dir.filter(|p| p.join("Asphalt021/diff.jpg").is_file()) {
                scale[1] = [0.87; 2];
                mesh.wear = mesh
                    .positions
                    .iter()
                    .map(|&[x, _, z]| {
                        let noise = |size, salt| super::terrain::field(x as f64, -z as f64, size, salt);
                        (0.37 + 0.66 * noise(36., 21) + 0.42 * noise(13., 22)).clamp(0., 0.92) as f32
                    })
                    .collect();
                let worn = scan(dir, "Asphalt021", [115, 111, 103])?;
                bank.put(rbr_image::encode(false, size, size, worn), "dds")?
            } else {
                mesh.wear.resize(mesh.positions.len(), 0.);
                texture.clone()
            }
        }
        17 if scan_dir.is_some() => {
            scale[0] = [4.; 2];
            scale[1] = [3.2; 2];
            let packed = scan(scan_dir.ok_or("packed soil requires a terrain catalogue")?, MAPS[1], [111, 104, 93])?;
            bank.put(rbr_image::encode(false, size, size, packed), "dds")?
        }
        _ => {
            for texel in pixels.chunks_exact_mut(4) {
                for value in &mut texel[..3] {
                    *value = (*value as f32 * 0.62) as u8;
                }
            }
            bank.put(rbr_image::encode(false, size, size, pixels), "dds")?
        }
    };
    scale[2] = [2.2; 2];
    let mut fourth = texture.clone();
    if let Some(dir) = scan_dir.filter(|p| id == 97 && p.join("Grass004/diff.jpg").is_file()) {
        scale[3] = [2.8; 2];
        let mut meadow = scan(dir, "Grass004", [119, 111, 84])?;
        rbr_btb_writer::roadside::november_grass(&mut meadow, size as usize, 0.4);
        fourth = bank.put(rbr_image::encode(false, size, size, meadow), "dds")?;
    } else if id == 97 {
        mesh.dry.clear();
    }
    extras.layers = Some(materials::Layers {
        diffuse: bank.put(rbr_btb_writer::textures::flat([1.; 4]), "dds")?,
        mask: String::new(),
        details: [texture.clone(), second, grit.to_owned(), fourth],
        scale,
        magic: 1.,
        world: None,
        uv: true,
        blend: None,
        height: scan_dir.map(|_| [1., 0.]),
    });
    Ok((texture, extras))
}

#[test]
fn banks_expose_more_soil_than_level_grass() {
    for x in 0..1000 {
        let p = [x as f32, 0., -180.];
        assert!((0. ..0.5).contains(&soil(p, 1.)));
        assert!(soil(p, 0.8) > soil(p, 1.));
        assert_eq!(soil(p, 0.), 1.);
    }
}

#[test]
fn grass_cover_keeps_every_face_and_its_material_weights() {
    let mut turf = Mesh::default();
    for x in 0..100 {
        let x = x as f32;
        turf.face([[x, 0., 0.], [x + 1., 0., 0.], [x, 0., -1.]]);
        turf.wear.extend([x / 100.; 3]);
        turf.dry.extend([1. - x / 100.; 3]);
        if x < 50. {
            turf.edge.extend([1.; 3]);
        }
    }
    let parts = cover(turf);
    let mut found = [false; 100];
    for part in parts {
        assert!(!part.positions.is_empty());
        for i in (0..part.positions.len()).step_by(3) {
            let x = part.positions[i][0] as usize;
            assert!(!found[x]);
            found[x] = true;
            assert_eq!(part.normals[i], [0., 1., 0.]);
            assert_eq!(part.dry[i], 1. - x as f32 / 100.);
            assert_eq!(part.wear[i], x as f32 / 100.);
            assert_eq!(part.edge[i], if x < 50 { 1. } else { 0. });
        }
    }
    assert!(found.into_iter().all(|v| v));
}

#[test]
fn gravel_spills_onto_paving_only_near_the_exits() {
    assert!(tracked_grit([592., 0., -390.]) > 0.25);
    for p in [[460., 0., -240.], [140., 0., -340.], [600., 0., -603.]] {
        assert_eq!(tracked_grit(p), 0.);
    }
}

#[test]
fn canopy_fades_across_cell_boundaries_and_leaves_clearings_alone() {
    let mut floor = Floor::default();
    floor.tree(-0.2, 12., 10., true);
    floor.tree(3., 12., 10., false);
    assert_eq!(floor.cover([-0.2, 0., 12.])[1], 1.);
    assert_eq!(floor.cover([3., 0., 12.])[0], 1.);
    assert_eq!(floor.cover([14., 0., 12.]), [0., 0.]);
    let [pine, leaf] = floor.cover([0.1, 0., 11.9]);
    assert!(pine > 0. && leaf > pine);
}
