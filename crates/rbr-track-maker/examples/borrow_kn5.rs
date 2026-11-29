//! Borrowing from an Assetto Corsa KN5 (local study and extraction only; nothing it writes goes in git).
//! `borrow_kn5 tex FILE.kn5 OUT_DIR NAME...` writes the named textures as stored (matched case-insensitively);
//! `borrow_kn5 mesh FILE.kn5 OUT.gltf MATERIAL TEXTURE_FILE [MAX_MESHES]` writes the meshes of one material as a glTF
//! (metres, y up, one node per KN5 mesh recentred on its own bounds centre at the ground, texture by file name);
//! `borrow_kn5 props FILE.kn5 MATERIAL` prints the material's shader properties and textures.
use rbr_ac_tracks::assetto::kn5;
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mode = a.get(1).map(String::as_str).unwrap_or("");
    let model = kn5::read(Path::new(&a[2]), mode != "tex" || true, true, &kn5::IDENTITY).expect("read");
    match mode {
        "tex" => {
            std::fs::create_dir_all(&a[3]).unwrap();
            for want in &a[4..] {
                let w = want.to_lowercase();
                match model.textures.iter().find(|(k, _)| k.to_lowercase() == w) {
                    Some((k, v)) => {
                        std::fs::write(Path::new(&a[3]).join(k), v).unwrap();
                        println!("{k} {} bytes", v.len());
                    }
                    None => println!("{want} MISSING"),
                }
            }
        }
        "props" => {
            for m in model.materials.iter().filter(|m| m.name == a[3]) {
                println!("{} {} blend {} at {}", m.name, m.shader, m.blend, m.alpha_test);
                println!("{:?}\n{:?}\n{:?}", m.properties, m.pairs, m.textures);
            }
        }
        "mesh" => {
            let mat = model.materials.iter().position(|m| m.name == a[4]).expect("material");
            let max: usize = a.get(6).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
            let (mut pos, mut nor, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            let mut nodes = Vec::new();
            let (mut prims, mut first) = (Vec::new(), 0usize);
            for me in model.meshes.iter().filter(|m| m.material == mat).take(max) {
                let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                for v in &me.vertices {
                    for k in 0..3 {
                        lo[k] = lo[k].min(v.position[k]);
                        hi[k] = hi[k].max(v.position[k]);
                    }
                }
                let c = [(lo[0] + hi[0]) / 2., lo[1], (lo[2] + hi[2]) / 2.];
                if prims.len() < 6 {
                    println!(
                        "{}: {} tris, size {:.2} x {:.2} x {:.2} m",
                        me.name,
                        me.triangles.len(),
                        hi[0] - lo[0],
                        hi[1] - lo[1],
                        hi[2] - lo[2]
                    );
                }
                let base = (pos.len() / 3) as u32;
                for v in &me.vertices {
                    pos.extend([v.position[0] - c[0], v.position[1] - c[1], v.position[2] - c[2]]);
                    nor.extend(v.normal);
                    uv.extend(v.uv);
                }
                let start = idx.len();
                for t in &me.triangles {
                    idx.extend([base + t[0], base + t[1], base + t[2]]);
                }
                prims.push((start, idx.len() - start, me.name.clone()));
                first += 1;
            }
            let _ = first;
            let mut bin = Vec::new();
            for f in pos.iter().chain(nor.iter()).chain(uv.iter()) {
                bin.extend(f.to_le_bytes());
            }
            let ioff = bin.len();
            for i in &idx {
                bin.extend(i.to_le_bytes());
            }
            let (np, nv) = (pos.len() / 3, pos.len() / 3);
            let mut views = vec![
                format!("{{\"buffer\":0,\"byteOffset\":0,\"byteLength\":{}}}", np * 12),
                format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}}}", np * 12, np * 12),
                format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}}}", np * 24, nv * 8),
            ];
            let mut acc = vec![
                format!("{{\"bufferView\":0,\"componentType\":5126,\"count\":{np},\"type\":\"VEC3\",\"min\":[-1000,-1000,-1000],\"max\":[1000,1000,1000]}}"),
                format!("{{\"bufferView\":1,\"componentType\":5126,\"count\":{np},\"type\":\"VEC3\"}}"),
                format!("{{\"bufferView\":2,\"componentType\":5126,\"count\":{nv},\"type\":\"VEC2\"}}"),
            ];
            let mut meshes = Vec::new();
            for (k, (s, n, name)) in prims.iter().enumerate() {
                views.push(format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}}}", ioff + s * 4, n * 4));
                acc.push(format!(
                    "{{\"bufferView\":{},\"componentType\":5125,\"count\":{n},\"type\":\"SCALAR\"}}",
                    3 + k
                ));
                meshes.push(format!(
                    "{{\"name\":\"{name}\",\"primitives\":[{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2}},\"indices\":{},\"material\":0}}]}}",
                    3 + k
                ));
                nodes.push(format!("{{\"name\":\"{name}\",\"mesh\":{k}}}"));
            }
            let bin_name = Path::new(&a[3]).with_extension("bin");
            let json = format!(
                "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":[{}],\"meshes\":[{}],\"materials\":[{{\"name\":\"{}\",\"alphaMode\":\"MASK\",\"alphaCutoff\":0.4,\"doubleSided\":true,\"pbrMetallicRoughness\":{{\"baseColorTexture\":{{\"index\":0}},\"metallicFactor\":0,\"roughnessFactor\":1}}}}],\"textures\":[{{\"source\":0}}],\"images\":[{{\"uri\":\"{}\"}}],\"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[{{\"uri\":\"{}\",\"byteLength\":{}}}]}}",
                (0..prims.len()).map(|i| i.to_string()).collect::<Vec<_>>().join(","),
                nodes.join(","),
                meshes.join(","),
                a[4],
                a[5],
                acc.join(","),
                views.join(","),
                bin_name.file_name().unwrap().to_str().unwrap(),
                bin.len()
            );
            std::fs::write(&a[3], json).unwrap();
            std::fs::write(bin_name, bin).unwrap();
            println!("{} meshes, {} triangles", prims.len(), idx.len() / 3);
        }
        _ => eprintln!("modes: tex | props | mesh"),
    }
}
