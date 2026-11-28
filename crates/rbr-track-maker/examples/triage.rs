//! Triage of the downloaded Sketchfab vegetation for TM_chevron's November look: for every vegetation folder,
//! which mesh groups it holds, whether they load with our glTF loader, their triangle counts and real heights, their
//! leaf cards' alpha, and a card bake through the stage's own atlas path (`treeset::CARD_STYLE`). One PNG per bake unit
//! plus a `facts.jsonl` of the measurements; `scripts/track-maker/sketchfab-triage.sh` assembles the contact sheet.
//!
//! `cargo run --release --example triage -- OUT_DIR [FOLDER ...]` (`SKETCHFAB` is the assets folder, default
//! `~/rerbr-tracks/assets/sketchfab`). Folders not named bake as whole scenes; the multi-tree packs bake per tree
//! (the gravel pack's autumn variants, the birch and maple packs' LOD0 trees). Props and ground scans are skipped.
use rbr_btb_writer::trees::{self as shared, SourcePart};
use rbr_btb_writer::textures::Image;
use rbr_track_maker::{gltf::Gltf, treeset};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Folders that are props or ground scans, not vegetation: owned by other workers.
const SKIP: &[&str] = &[
    "concrete_road_barrier_photoscanned",
    "european_road_signs",
    "fence_pack_low_poly_game_ready",
    "forest_floor_scan",
    "forest_road_ditch",
    "guardrail_and_terminal",
    "hay_bale",
    "hay_bales",
    "round_straw_bale",
    "log_pile_game_ready_2k_pbr",
    "milestone_marker_stone",
    "mossy_old_tree_log",
    "stone_wall",
    "stump_in_the_meadow_3",
    "traffic__delineator__post_02",
    "utility_pole_2048px2",
    "wooden_gate",
];

/// Folders whose meshes are authored Z-up (the birch pack's showcase parents rotate all but the first tree to
/// Y-up; the first tree's parent is identity, so every tree bakes lying down without this). Units of these folders
/// are rotated `(x, y, z) -> (x, z, -y)` after loading, a proper rotation mapping old +Z to new +Y.
const ZUP_FOLDERS: &[&str] = &["five_birch_trees_pack_lowpoly_lods"];

fn gltf_path(folder: &Path) -> Option<PathBuf> {
    let scene = folder.join("scene.gltf");
    if scene.exists() {
        return Some(scene);
    }
    let mut sources: Vec<PathBuf> = std::fs::read_dir(folder.join("source"))
        .ok()?
        .filter_map(|f| f.ok().map(|f| f.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "gltf"))
        .collect();
    sources.sort();
    sources.into_iter().next()
}

fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_owned()
}

/// The bake units of a folder: (unit name, subtree node or None for the whole scene).
fn units(json: &serde_json::Value, folder: &str) -> Vec<(String, Option<String>)> {
    // Group nodes (with children); mesh-level nodes of a pack bake only one part of a tree.
    let groups: Vec<String> = json["nodes"]
        .as_array()
        .map_or(Vec::new(), |nodes| {
            nodes
                .iter()
                .filter(|n| n.get("children").is_some_and(|c| c.as_array().is_some_and(|c| !c.is_empty())))
                .filter_map(|n| n["name"].as_str().map(str::to_owned))
                .collect()
        });
    if folder == "gravel_rally_tree_pack_27_trees_3_seasons" {
        let mut autumn: Vec<String> = groups.into_iter().filter(|n| n.contains("(autumn)")).collect();
        autumn.sort();
        return autumn.into_iter().map(|n| (sanitize(&n), Some(n))).collect();
    }
    if folder == "five_birch_trees_pack_lowpoly_lods" {
        // The first tree's LOD0 meshes sit directly under `Birch`; the others' under the inner `Birch_N` groups
        // (the `Birch N` groups also hold the far-apart LOD variants, which would shrink the bake to a streak).
        return ["Birch", "Birch_2", "Birch_3", "Birch_4", "Birch_5"]
            .into_iter()
            .map(|n| (sanitize(n), Some(n.to_owned())))
            .collect();
    }
    if folder == "maple_trees_pack_lowpoly_game_ready_lods" {
        let mut lod0: Vec<String> =
            groups.into_iter().filter(|n| n.contains("_LOD0") && !n.contains("Billboard")).collect();
        lod0.sort();
        return lod0.into_iter().map(|n| (sanitize(&n), Some(n))).collect();
    }
    vec![("scene".to_owned(), None)]
}

fn chunk(indices: &[u32], get: &dyn Fn(u32) -> ([f32; 3], [f32; 3], [f32; 2])) -> Vec<SourcePartAlike> {
    let mut out = Vec::new();
    let mut at: HashMap<u32, u16> = HashMap::new();
    let mut current = NewPart::default();
    for tri in indices.chunks_exact(3) {
        let new = tri.iter().filter(|i| !at.contains_key(i)).count();
        if current.positions.len() + new > 65_535 {
            out.push(std::mem::take(&mut current));
            at.clear();
        }
        for &i in tri {
            let n = *at.entry(i).or_insert_with(|| {
                let (p, n, u) = get(i);
                current.positions.push(p);
                current.normals.push(n);
                current.uvs.push(u);
                (current.positions.len() - 1) as u16
            });
            current.indices.push(n);
        }
    }
    if !current.indices.is_empty() {
        out.push(current);
    }
    out.into_iter().map(|c| SourcePartAlike { positions: c.positions, normals: c.normals, uvs: c.uvs, indices: c.indices }).collect()
}

#[derive(Default)]
struct NewPart {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

struct SourcePartAlike {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

/// Albedos over this many texels a side are quartered for the triage bake (see above).
const ALBEDO_MAX: u32 = 2048;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        return Err("triage OUT_DIR [FOLDER ...]".into());
    }
    let out = PathBuf::from(&args[1]);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let base = PathBuf::from(std::env::var("SKETCHFAB").unwrap_or(format!("{home}/rerbr-tracks/assets/sketchfab")));
    let mut folders: Vec<String> = if args.len() > 2 {
        args[2..].to_vec()
    } else {
        let mut all: Vec<String> = std::fs::read_dir(&base)
            .map_err(|e| e.to_string())?
            .filter_map(|f| f.ok())
            .filter(|f| f.path().is_dir())
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .filter(|f| !SKIP.contains(&f.as_str()))
            .collect();
        all.sort();
        all
    };
    folders.retain(|f| !SKIP.contains(&f.as_str()));
    // One folder at a time: a kill loses at most this folder, and only one model's meshes are held at once.
    // Facts append as each folder finishes, so reruns resume where the last run died.
    let mut done = 0;
    for folder in &folders {
        match triage_folder(&base, &out, folder) {
            Ok(facts) => {
                let mut lines: Vec<String> = facts.iter().map(|v| v.to_string()).collect();
                lines.sort();
                use std::io::Write as _;
                let mut file = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(out.join("facts.jsonl"))
                    .map_err(|e| e.to_string())?;
                for line in &lines {
                    writeln!(file, "{line}").map_err(|e| e.to_string())?;
                }
                done += facts.len();
            }
            Err(e) => eprintln!("triage: {e}"),
        }
    }
    eprintln!("triage: {done} units in {}", out.display());
    Ok(())
}

fn triage_folder(base: &Path, out: &Path, folder: &str) -> Result<Vec<serde_json::Value>, String> {
    let dir = base.join(folder);
    let path = gltf_path(&dir).ok_or_else(|| format!("{folder}: no scene.gltf or source/*.gltf"))?;
    let raw = std::fs::read(&path).map_err(|e| format!("{folder}: {e}"))?;
    let json: serde_json::Value = serde_json::from_str(std::str::from_utf8(&raw).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{folder}: {e}"))?;
    let gltf = Gltf::open(&path)?;
    let mut facts = Vec::new();
    for (unit, node) in units(&json, folder) {
        match triage_unit(&gltf, &json, &dir, folder, &unit, node.as_deref(), out) {
            Ok(f) => facts.push(f),
            Err(e) => eprintln!("triage {folder}/{unit}: {e}"),
        }
    }
    Ok(facts)
}

#[allow(clippy::too_many_lines)]
fn triage_unit(
    gltf: &Gltf,
    json: &serde_json::Value,
    dir: &Path,
    folder: &str,
    unit: &str,
    node: Option<&str>,
    out: &Path,
) -> Result<serde_json::Value, String> {
    let mut prims = match node {
        Some(n) => gltf.subtree(n)?,
        None => gltf.scene()?,
    };
    if prims.is_empty() {
        return Err("no meshes".into());
    }
    if ZUP_FOLDERS.contains(&folder) {
        for p in prims.iter_mut() {
            for v in p.positions.iter_mut() {
                *v = [v[0], v[2], -v[1]];
            }
            for n in p.normals.iter_mut() {
                *n = [n[0], n[2], -n[1]];
            }
        }
    }
    let tris: usize = prims.iter().map(|p| p.indices.len() / 3).sum();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &prims {
        for v in &p.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
    }
    // Recentre x/z on the unit's own bbox centre: showcase packs lay their trees apart, so a tree far from its
    // group origin would bake as a streak in the corner of its card. Trees standing at the origin already keep
    // their axis. (The tree-set loader must do the same for pack units.)
    let (cx, cz) = ((lo[0] + hi[0]) / 2., (lo[2] + hi[2]) / 2.);
    for p in prims.iter_mut() {
        for v in &mut p.positions {
            v[0] -= cx;
            v[2] -= cz;
        }
    }
    let height = hi[1] - lo[1];
    let width = (hi[0] - lo[0]).max(hi[2] - lo[2]);
    // Materials actually used, with their alpha story. Giant scan albedos (over [`ALBEDO_MAX`] a side) are
    // box-downscaled for the bake: each 65 k-vertex chunk clones its material's image, so an 8K photo costs
    // gigabytes transiently. Triage judges season and alpha, not full texel detail; the stage path is untouched.
    let mut mats = Vec::new();
    let mut used: Vec<usize> = prims.iter().filter_map(|p| p.material).collect();
    used.sort();
    used.dedup();
    let mut downsized: HashMap<usize, Image> = HashMap::new();
    for &m in &used {
        let mat = &gltf.materials[m];
        let small = mat.albedo.as_ref().and_then(|(w, h, rgba)| {
            if (*w).max(*h) <= ALBEDO_MAX {
                return None;
            }
            let (sw, sh) = ((*w).div_ceil(4), (*h).div_ceil(4));
            let mut out = vec![0u8; (sw * sh * 4) as usize];
            for y in 0..sh {
                for x in 0..sw {
                    let mut sum = [0u32; 4];
                    for dy in 0..4 {
                        for dx in 0..4 {
                            let t = &rgba[((((y * 4 + dy).min(h - 1)) * w + (x * 4 + dx).min(w - 1)) * 4) as usize..][..4];
                            (0..4).for_each(|k| sum[k] += u32::from(t[k]));
                        }
                    }
                    let at = ((y * sw + x) * 4) as usize;
                    (0..4).for_each(|k| out[at + k] = (sum[k] / 16) as u8);
                }
            }
            Some((sw, sh, out))
        });
        let downscaled = small.is_some();
        if let Some(small) = small {
            downsized.insert(m, small);
        }
        let alpha_share = mat.albedo.as_ref().map(|(_, _, rgba)| {
            let total = rgba.len() / 4;
            if total == 0 {
                return 0.;
            }
            rgba.chunks_exact(4).filter(|t| t[3] < 128).count() as f64 / total as f64
        });
        let albedo_dims = mat.albedo.as_ref().map(|(w, h, _)| (*w, *h));
        let alpha_mode = json["materials"][m]["alphaMode"].as_str().unwrap_or("OPAQUE").to_owned();
        mats.push(serde_json::json!({
            "name": mat.name, "alphaMode": alpha_mode,
            "albedo": albedo_dims, "cutout_share": alpha_share,
            "cut_map": mat.cut.is_some(), "downscaled": downscaled,
        }));
    }
    // Image files: present, format by magic bytes, size.
    let mut images = Vec::new();
    for image in json["images"].as_array().map_or(&[][..], Vec::as_slice) {
        if let Some(uri) = image.get("uri").and_then(|u| u.as_str()) {
            if uri.starts_with("data:") {
                images.push(serde_json::json!({"uri": "data:", "status": "embedded-data-uri"}));
                continue;
            }
            let file = dir.join(uri.replace("%20", " "));
            let status = std::fs::read(&file).map(|b| {
                if b.starts_with(&[0xFF, 0xD8]) {
                    format!("jpeg {}k", b.len() / 1024)
                } else if b.starts_with(b"\x89PNG") {
                    format!("png {}k", b.len() / 1024)
                } else {
                    format!("unknown {}k", b.len() / 1024)
                }
            });
            match status {
                Ok(s) => images.push(serde_json::json!({"uri": uri, "status": s})),
                Err(_) => images.push(serde_json::json!({"uri": uri, "status": "MISSING"})),
            }
        } else if image.get("bufferView").is_some() {
            images.push(serde_json::json!({"uri": "bufferView", "status": "embedded"}));
        }
    }
    let khr = raw_has(json, "KHR_texture_transform");
    let missing = images.iter().filter(|i| i["status"] == "MISSING").count();
    // The stage's own card bake: unit-space fit like `treeset::source_parts`, no grade.
    // (A plain loop: the nested `flat_map().collect()` first used here reserved a gigabyte on a bad size hint.)
    let mut parts: Vec<SourcePart> = Vec::new();
    for p in &prims {
        let get = |i: u32| {
            let i = i as usize;
            (
                p.positions[i],
                p.normals.get(i).copied().unwrap_or([0., 0., 1.]),
                p.uvs.get(i).copied().unwrap_or([0., 0.]),
            )
        };
        let mut albedo: Option<Image> = None;
        let mut cut: Option<Image> = None;
        if let Some(m) = p.material {
            if let Some(small) = downsized.get(&m) {
                albedo = Some(small.clone());
            } else {
                albedo = gltf.materials[m].albedo.clone();
                cut = gltf.materials[m].cut.clone();
            }
        }
        for c in chunk(&p.indices, &get) {
            parts.push(SourcePart {
                positions: c.positions,
                normals: c.normals,
                uvs: c.uvs,
                indices: c.indices,
                albedo: albedo.clone(),
                cut: cut.clone(),
            });
        }
    }
    // Fit to the unit space about the origin (the stage's fit).
    let radius = parts
        .iter()
        .flat_map(|p| p.positions.iter())
        .fold(0f32, |r, p| r.max(p[0].abs()).max(p[2].abs()));
    let (low, high) = parts.iter().flat_map(|p| p.positions.iter()).fold((f32::MAX, f32::MIN), |(l, h), p| {
        (l.min(p[1]), h.max(p[1]))
    });
    let fit = 1. / radius.max(1e-9);
    let hfit = 1. / (high - low).max(1e-9);
    let mut fitted = parts;
    for p in &mut fitted {
        for v in &mut p.positions {
            v[0] *= fit;
            v[2] *= fit;
            v[1] = (v[1] - low) * hfit;
        }
    }
    let stem = format!("{folder}__{unit}");
    let bake = if radius > 0. && high > low && tris < 5_000_000 {
        match shared::prototype_styled(&fitted, f64::from(width.max(0.01)), f64::from(height.max(0.01)), 1., false, treeset::CARD_STYLE) {
            Some(proto) => {
                let (w, h, rgba) = &proto.atlas;
                let file = std::fs::File::create(out.join(format!("{stem}.png"))).map_err(|e| e.to_string())?;
                let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), *w, *h);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .and_then(|mut w| w.write_image_data(rgba))
                    .map_err(|e| e.to_string())?;
                format!("{}x{} cards", w, h)
            }
            None => "bake: no extent".to_owned(),
        }
    } else if tris >= 5_000_000 {
        "bake: skipped, too many triangles".to_owned()
    } else {
        "bake: no extent".to_owned()
    };
    let license = dir.join("license.txt").exists();
    Ok(serde_json::json!({
        "folder": folder, "unit": unit, "node": node,
        "triangles": tris, "height_m": height, "width_m": width,
        "lo": lo, "materials": mats, "images": images,
        "khr_texture_transform": khr, "textures_missing": missing,
        "bake": bake, "license_txt": license,
    }))
}

fn raw_has(json: &serde_json::Value, key: &str) -> bool {
    serde_json::to_string(json).is_ok_and(|s| s.contains(key))
}
