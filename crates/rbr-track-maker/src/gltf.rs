//! A minimal glTF 2.0 reader for the Poly Haven tree models (`.gltf` with an external `.bin`, JPEG colour maps, PNG
//! cut-out maps): nodes, their primitives' positions, normals and UVs, indices, and each material's colour map and cut.
//! The buffer is read by byte range, so one node's mesh is read without the others'. Y up, metres.
//!
//! Only what these files use is read: `KHR_texture_transform` offset and scale (not rotation) on the colour map, one
//! `texCoord` per material, float attributes, 16- and 32-bit indices, triangle lists. A node's own transform is ignored:
//! each node is a model in its local space.
use rbr_btb_writer::textures::Image;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// A material's colour map and, where one is named for it, its cut-out.
#[derive(Debug, Clone)]
pub struct Material {
    pub name: String,
    pub albedo: Option<Image>,
    /// A map whose alpha is the cut-out: `textures/<material name>_alpha_<resolution>.png` beside the file, if there is
    /// one (Poly Haven ships the leaves' and twigs' alpha apart, the colour map being JPEG).
    pub cut: Option<Image>,
}

/// One draw of a node's mesh.
#[derive(Debug)]
pub struct Primitive {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// With the colour map's texture transform applied.
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub material: usize,
}

pub struct Gltf {
    json: Value,
    dir: PathBuf,
    pub materials: Vec<Material>,
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a Value, String> {
    v.get(key).ok_or_else(|| format!("glTF: no {key}"))
}

fn index(v: &Value, key: &str) -> Result<usize, String> {
    field(v, key)?.as_u64().map(|i| i as usize).ok_or_else(|| format!("glTF: {key} is not an index"))
}

impl Gltf {
    /// Reads `path`'s JSON and decodes its materials' textures; no mesh data yet.
    pub fn open(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let dir = path.parent().map(Path::to_owned).unwrap_or_default();
        let mut gltf = Self { json, dir, materials: Vec::new() };
        let count = gltf.json["materials"].as_array().map_or(0, Vec::len);
        gltf.materials = (0..count).map(|i| gltf.material(i)).collect::<Result<_, _>>()?;
        Ok(gltf)
    }

    /// The names of the nodes that have a mesh.
    pub fn nodes(&self) -> Vec<String> {
        self.json["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|n| n.get("mesh").is_some())
            .map(|n| n["name"].as_str().unwrap_or("").to_owned())
            .collect()
    }

    fn image_path(&self, texture: usize) -> Result<PathBuf, String> {
        let source = index(&self.json["textures"][texture], "source")?;
        let uri = field(&self.json["images"][source], "uri")?.as_str().ok_or("glTF: image uri")?;
        Ok(self.dir.join(uri))
    }

    fn material(&self, i: usize) -> Result<Material, String> {
        let m = &self.json["materials"][i];
        let name = m["name"].as_str().unwrap_or("").to_owned();
        let Some(base) = m["pbrMetallicRoughness"].get("baseColorTexture") else {
            return Ok(Material { name, albedo: None, cut: None });
        };
        let path = self.image_path(index(base, "index")?)?;
        let albedo = decode_jpeg(&path)?;
        // `<stem>_diff_1k.jpg` names the resolution after its last underscore.
        let resolution = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.rsplit('_').next()).unwrap_or("1k");
        let cut_path = path.with_file_name(format!("{name}_alpha_{resolution}.png"));
        let cut = if cut_path.exists() { Some(decode_alpha(&cut_path)?) } else { None };
        Ok(Material { name, albedo: Some(albedo), cut })
    }

    /// The `KHR_texture_transform` `(offset, scale)` of a material's colour map, and its UV set.
    fn uv_map(&self, material: usize) -> ([f32; 2], [f32; 2], usize) {
        let base = &self.json["materials"][material]["pbrMetallicRoughness"]["baseColorTexture"];
        let transform = &base["extensions"]["KHR_texture_transform"];
        let pair = |key: &str, default: f32| {
            let v = &transform[key];
            [0, 1].map(|k| v[k].as_f64().map_or(default, |x| x as f32))
        };
        (pair("offset", 0.), pair("scale", 1.), base["texCoord"].as_u64().unwrap_or(0) as usize)
    }

    fn bytes(&self, offset: u64, length: usize, buffer: usize) -> Result<Vec<u8>, String> {
        let uri = field(&self.json["buffers"][buffer], "uri")?.as_str().ok_or("glTF: buffer uri")?;
        let path = self.dir.join(uri);
        let mut file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
        let mut out = vec![0u8; length];
        file.read_exact(&mut out).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(out)
    }

    /// An accessor's elements as `(components, values)`: floats, or unsigned integers as floats for indices.
    fn accessor(&self, i: usize) -> Result<(usize, Vec<f64>), String> {
        let a = &self.json["accessors"][i];
        let view = &self.json["bufferViews"][index(a, "bufferView")?];
        let components = match field(a, "type")?.as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            other => return Err(format!("glTF: accessor type {other:?}")),
        };
        let size = match index(a, "componentType")? {
            5126 | 5125 => 4,
            5123 => 2,
            other => return Err(format!("glTF: component type {other}")),
        };
        let count = index(a, "count")?;
        let stride = view["byteStride"].as_u64().map_or(components * size, |s| s as usize);
        let start = view["byteOffset"].as_u64().unwrap_or(0) + a["byteOffset"].as_u64().unwrap_or(0);
        let length = stride * (count.max(1) - 1) + components * size;
        let raw = self.bytes(start, length, index(view, "buffer")?)?;
        let mut out = Vec::with_capacity(count * components);
        for e in 0..count {
            for c in 0..components {
                let at = e * stride + c * size;
                let b = &raw[at..at + size];
                out.push(match (index(a, "componentType")?, size) {
                    (5126, _) => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    (5125, _) => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    _ => f64::from(u16::from_le_bytes([b[0], b[1]])),
                });
            }
        }
        Ok((components, out))
    }

    /// The primitives of the node named `name`.
    pub fn primitives(&self, name: &str) -> Result<Vec<Primitive>, String> {
        let node = self.json["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|n| n["name"] == name)
            .ok_or_else(|| format!("glTF: no node {name}"))?;
        let mesh = &self.json["meshes"][index(node, "mesh")?];
        let mut out = Vec::new();
        for p in field(mesh, "primitives")?.as_array().ok_or("glTF: primitives")? {
            if p["mode"].as_u64().is_some_and(|m| m != 4) {
                return Err("glTF: only triangle lists are read".into());
            }
            let attribute = |key: &str| p["attributes"].get(key).and_then(Value::as_u64).map(|i| i as usize);
            let material = index(p, "material")?;
            let (offset, scale, set) = self.uv_map(material);
            let (_, positions) = self.accessor(attribute("POSITION").ok_or("glTF: no POSITION")?)?;
            let n = positions.len() / 3;
            let normals = match attribute("NORMAL") {
                Some(i) => self.accessor(i)?.1,
                None => [0., 0., 1.].repeat(n).into_iter().collect(),
            };
            let uvs = match attribute(&format!("TEXCOORD_{set}")) {
                Some(i) => self.accessor(i)?.1,
                None => vec![0.; n * 2],
            };
            let indices = match p.get("indices").and_then(Value::as_u64) {
                Some(i) => self.accessor(i as usize)?.1.into_iter().map(|v| v as u32).collect(),
                None => (0..n as u32).collect(),
            };
            let triple = |v: &[f64]| -> Vec<[f32; 3]> {
                v.chunks_exact(3).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).collect()
            };
            out.push(Primitive {
                positions: triple(&positions),
                normals: triple(&normals),
                uvs: uvs
                    .chunks_exact(2)
                    .map(|c| [offset[0] + scale[0] * c[0] as f32, offset[1] + scale[1] * c[1] as f32])
                    .collect(),
                indices,
                material,
            });
        }
        Ok(out)
    }
}

/// A JPEG's RGBA texels, opaque.
pub fn decode_jpeg(path: &Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let options =
        zune_core::options::DecoderOptions::default().jpeg_set_out_colorspace(zune_core::colorspace::ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(zune_core::bytestream::ZCursor::new(bytes), options);
    let pixels = decoder.decode().map_err(|e| format!("{}: {e:?}", path.display()))?;
    let (w, h) = decoder.dimensions().ok_or_else(|| format!("{}: no size", path.display()))?;
    Ok((w as u32, h as u32, pixels))
}

/// A grey or colour PNG, 8 or 16 bits, as RGBA white with the first channel as alpha (white is opaque).
pub fn decode_alpha(path: &Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| format!("{}: {e}", path.display()))?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("png: size")?];
    let info = reader.next_frame(&mut data).map_err(|e| format!("{}: {e}", path.display()))?;
    let channels = info.color_type.samples();
    let rgba = data[..info.buffer_size()].chunks_exact(channels).flat_map(|t| [255, 255, 255, t[0]]).collect();
    Ok((info.width, info.height, rgba))
}

/// An 8-bit RGBA PNG's texels (the cache's atlas).
pub fn decode_rgba_png(path: &Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().map_err(|e| e.to_string())?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("png: size")?];
    let info = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!("{}: not 8-bit RGBA", path.display()));
    }
    data.truncate(info.buffer_size());
    Ok((info.width, info.height, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASSETS: &str = "/home/thomas/rerbr-tracks/assets/polyhaven";

    #[test]
    fn the_installed_tree_models_read() {
        let mut seen = 0;
        for (file, nodes, cut) in [
            ("fir_tree_01/fir_tree_01_1k.gltf", 3, "fir_tree_01_twig"),
            ("tree_small_02/tree_small_02_1k.gltf", 1, "tree_small_02_leaves"),
        ] {
            let path = Path::new(ASSETS).join(file);
            if !path.exists() {
                eprintln!("skipped: {} is not installed", path.display());
                continue;
            }
            let gltf = Gltf::open(&path).unwrap();
            assert_eq!(gltf.nodes().len(), nodes);
            let material = gltf.materials.iter().find(|m| m.name == cut).expect("the cut-out material");
            assert!(material.cut.as_ref().is_some_and(|c| c.2.chunks_exact(4).any(|t| t[3] < 128)));
            // The smallest node's mesh: in range, triangles, finite.
            let last = gltf.nodes().pop().unwrap();
            let primitives = gltf.primitives(&last).unwrap();
            assert!(!primitives.is_empty());
            for p in &primitives {
                assert_eq!(p.positions.len(), p.normals.len());
                assert_eq!(p.positions.len(), p.uvs.len());
                assert_eq!(p.indices.len() % 3, 0);
                assert!(p.indices.iter().all(|&i| (i as usize) < p.positions.len()));
                assert!(p.positions.iter().flatten().all(|v| v.is_finite()));
            }
            seen += 1;
        }
        eprintln!("{seen} models read");
    }
}
