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

// Read only the four ambientCG maps used here. Centre each scan on the
// track palette, keeping variations between the stones and grass blades.
fn scan(dir: &Path, id: &str, target: [i32; 3]) -> Result<Vec<u8>, String> {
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
        "Asphalt012" => 0,
        "Grass006" => 1,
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

fn soil([x, _, z]: [f32; 3], up: f32) -> f32 {
    let patches = (x / 29. + z / 16.).sin() + (z / 31. - x / 11.).sin();
    (0.24 + 0.085 * patches + 2.45 * (1. - up)).clamp(0., 1.)
}

// Use the renderer's wide second sample and hue variation. Only the
// detail UV scale changes. BTB still sees the same UV0 and surface IDs.
pub fn material(
    bank: &mut TextureZip,
    dir: Option<&Path>,
    id: i32,
    rgb: [i32; 3],
    mesh: &mut Mesh,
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
    let mut extras = materials::Extras::default();
    let texture = if id == 0 {
        bank.put(rbr_formats::dds::rgba8_file(size, size, &pixels), "dds")?
    } else {
        bank.put(rbr_image::encode(false, size, size, pixels.clone()), "dds")?
    };
    if mesh.wear.is_empty() && scan_dir.is_none() {
        return Ok((texture, extras));
    }
    let mut scale = [[1.; 2]; 4];
    let second = match id {
        97 => {
            mesh.wear = mesh.positions.iter().zip(&mesh.normals).map(|(&p, n)| soil(p, n[1])).collect();
            scale[0] = [5.; 2];
            scale[1] = [3.5; 2];
            let dirt = scan(scan_dir.ok_or("soil layer requires a terrain catalogue")?, MAPS[1], [111, 93, 65])?;
            bank.put(rbr_image::encode(false, size, size, dirt), "dds")?
        }
        37 => {
            mesh.wear.resize(mesh.positions.len(), 0.);
            scale[0] = [2.5; 2];
            texture.clone()
        }
        _ => {
            if scan_dir.is_some() {
                scale = [[4.; 2]; 4];
            }
            for texel in pixels.chunks_exact_mut(4) {
                for value in &mut texel[..3] {
                    *value = (*value as f32 * 0.72) as u8;
                }
            }
            bank.put(rbr_image::encode(false, size, size, pixels), "dds")?
        }
    };
    extras.layers = Some(materials::Layers {
        diffuse: bank.put(rbr_btb_writer::textures::flat([1.; 4]), "dds")?,
        mask: String::new(),
        details: [texture.clone(), second, texture.clone(), texture.clone()],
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
