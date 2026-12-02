//! Generate side-by-side comparison images: retail | old stand-in | new stand-in.

use std::path::PathBuf;

use rbr_formats::data::Data;
use rbr_formats::{dat, dds};
use rbr_render::fences::stand_in;
use rbr_render::stage::Image;

fn main() {
    let install = PathBuf::from(std::env::var("RBR_DATA").expect("RBR_DATA"));
    let out = PathBuf::from("/tmp/fence-textures");
    let cmp_dir = out.join("compare");
    std::fs::create_dir_all(&cmp_dir).unwrap();

    let data = Data::new(&install, None);
    let dat_path = data.resolve("Textures\\fence.dat").expect("fence.dat");
    let bytes = std::fs::read(&dat_path).unwrap();
    let entries = dat::parse(&bytes).unwrap();

    let names = [
        "Mb_fence_tile",
        "Mb_fencestolpe",
        "Ar_fence_tile",
        "Ar_fencestolpe",
        "Au_fence_tile",
        "Au_fencestolpe",
        "Br_fence_tile",
        "Br_fencestolpe",
        "Ho_fence_tile",
        "Ho_fencestolpe",
        "Rs_fence_tile",
        "Rs_fencestolpe",
        "Us_fence_tile",
        "Us_fencestolpe",
        "fence_tile01",
        "fence_tile02",
        "fence_tile03",
        "fence_tile04",
        "fence_tile05",
        "fence_tile06",
        "barbed_wire_tile",
        "barbed_wire_stolpe",
        "fence_pole_grey",
        "fence_pole_red",
        "fence_pole_black",
        "fence_pole_blue",
        "signs_road",
    ];

    for name in &names {
        let file = format!("{name}.dds");
        let entry = entries
            .iter()
            .find(|e| !e.is_dir && e.path.rsplit(['/', '\\']).next().is_some_and(|n| n.eq_ignore_ascii_case(&file)));
        let retail = entry.and_then(|e| {
            let data = dat::file_data(&bytes, e)?;
            let d = dds::parse(data).ok()?;
            let level = d.levels().into_iter().next()?;
            let rgba = rbr_render::upscale::decompress(d.format, level.data, level.width, level.height);
            Some((level.width, level.height, rgba))
        });

        // Our new stand-in.
        let Image::Dds(new_bytes) = stand_in(name) else {
            eprintln!("{name}: no stand-in image");
            continue;
        };
        let new_dds = dds::parse(&new_bytes).expect("stand-in parses");
        let new_level = new_dds.levels().into_iter().next().unwrap();
        let new_rgba =
            rbr_render::upscale::decompress(new_dds.format, new_level.data, new_level.width, new_level.height);

        // Save individual textures.
        if let Some((w, h, ref rgba)) = retail {
            let path = out.join("retail").join(format!("{name}.png"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            rbr_render::upscale::write_png(&path, w, h, rgba).unwrap();
        }
        let new_path = out.join("new").join(format!("{name}.png"));
        std::fs::create_dir_all(new_path.parent().unwrap()).unwrap();
        rbr_render::upscale::write_png(&new_path, new_level.width, new_level.height, &new_rgba).unwrap();

        // Side-by-side: retail | old stand-in | new.
        if let Some((rw, rh, ref retail_rgba)) = retail {
            let (old_w, old_h, old_rgba) = old_stand_in(name);
            let scale = 12u32;
            let gap = 8u32;
            let panels: [(&[u8], u32, u32); 3] =
                [(retail_rgba, rw, rh), (&old_rgba, old_w, old_h), (&new_rgba, new_level.width, new_level.height)];
            let total_w: u32 = panels.iter().map(|p| p.1 * scale + gap).sum::<u32>() - gap;
            let total_h = panels.iter().map(|p| p.2 * scale).max().unwrap();
            let mut combined = vec![255u8; (total_w * total_h * 4) as usize];
            for y in 0..total_h {
                for x in 0..total_w {
                    let idx = ((y * total_w + x) * 4) as usize;
                    let c = if ((x / 4) + (y / 4)) % 2 == 0 { 180 } else { 140 };
                    combined[idx..idx + 3].fill(c);
                }
            }
            let mut at = 0;
            for (rgba, w, h) in panels {
                blit_scaled(&mut combined, total_w, rgba, w, h, scale, at);
                at += w * scale + gap;
            }
            let cmp_path = cmp_dir.join(format!("{name}.png"));
            rbr_render::upscale::write_png(&cmp_path, total_w, total_h, &combined).unwrap();
        }
    }

    let start = std::time::Instant::now();
    for name in &names {
        std::hint::black_box(stand_in(name));
    }
    println!("{} stand-ins built in {:?}", names.len(), start.elapsed());
    println!("Saved comparison images to {}/compare/", out.display());
}

/// Blit a texture scaled up by nearest-neighbour into a target buffer.
fn blit_scaled(target: &mut [u8], target_w: u32, src: &[u8], src_w: u32, src_h: u32, scale: u32, offset_x: u32) {
    for sy in 0..src_h {
        for sx in 0..src_w {
            let si = ((sy * src_w + sx) * 4) as usize;
            let (r, g, b, a) = (src[si], src[si + 1], src[si + 2], src[si + 3]);
            for dy in 0..scale {
                for dx in 0..scale {
                    let tx = offset_x + sx * scale + dx;
                    let ty = sy * scale + dy;
                    let ti = ((ty * target_w + tx) * 4) as usize;
                    if ti + 3 < target.len() {
                        // Alpha composite over the checkerboard.
                        let alpha = a as f32 / 255.0;
                        target[ti] = (r as f32 * alpha + target[ti] as f32 * (1.0 - alpha)) as u8;
                        target[ti + 1] = (g as f32 * alpha + target[ti + 1] as f32 * (1.0 - alpha)) as u8;
                        target[ti + 2] = (b as f32 * alpha + target[ti + 2] as f32 * (1.0 - alpha)) as u8;
                        target[ti + 3] = 255;
                    }
                }
            }
        }
    }
}

/// The stand-in main draws today (flat red/white tape, wood post with a red top), as RGBA.
fn old_stand_in(name: &str) -> (u32, u32, Vec<u8>) {
    let lower = name.to_ascii_lowercase();
    let mut px = Vec::new();
    if ["stolpe", "pole", "post"].iter().any(|k| lower.contains(k)) {
        let (w, h) = (16u32, 64u32);
        for y in 0..h {
            let t = y as f32 / (h - 1) as f32;
            for _ in 0..w {
                let rgb: [u8; 3] = if y < 8 {
                    [198, 34, 32]
                } else {
                    std::array::from_fn(|k| {
                        ([124u8, 112, 98][k] as f32 + ([86u8, 78, 68][k] as f32 - [124u8, 112, 98][k] as f32) * t) as u8
                    })
                };
                px.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        (w, h, px)
    } else {
        let (w, h) = (32u32, 16u32);
        for _ in 0..h {
            for x in 0..w {
                px.extend_from_slice(if (11..21).contains(&x) { &[233, 233, 233, 255] } else { &[198, 34, 32, 255] });
            }
        }
        (w, h, px)
    }
}
