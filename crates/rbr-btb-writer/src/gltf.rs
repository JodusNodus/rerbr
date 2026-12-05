//! A minimal glTF 2.0 reader: the Poly Haven tree models (`.gltf` with an external `.bin`, JPEG colour maps, PNG cut-out
//! maps) and the props library's models (`.glb` containers, embedded or PNG colour maps, colour-only materials, vertex
//! colours, node hierarchies). Y up, metres.
//!
//! Two ways in. [`Gltf::primitives`] reads one node's mesh in its own local space (the tree models: a node's own transform
//! is ignored, the buffer is read by byte range so one node's mesh is read without the others'). [`Gltf::scene`] flattens
//! the default scene: every mesh node's primitives with the transforms of its parents applied (TRS or matrix).
//! [`Gltf::primitives_posed`] is the first with the node's own transform applied (Quixel Megascans plants).
//!
//! Only what these files use is read: `KHR_texture_transform` offset and scale (not rotation) on the colour map, one
//! `texCoord` per material, `baseColorFactor`, `COLOR_0`, normalised or float attributes, 8-, 16- and 32-bit indices,
//! triangle lists. Skins, morphs and animations are not applied: a skinned mesh is read in its bind pose, its node's
//! transform ignored (as the specification has it).
use crate::textures::Image;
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
    /// `baseColorFactor` (linear, 1 where the file names none).
    pub factor: [f32; 4],
    /// `alphaMode` is `MASK` or `BLEND`: the colour map's alpha counts.
    pub masked: bool,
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

/// A primitive of [`Gltf::scene`]: in the scene's space (the node transforms applied), `colours` empty without `COLOR_0`.
#[derive(Debug)]
pub struct ScenePrimitive {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colours: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    /// `None`: the default material (white).
    pub material: Option<usize>,
}

pub struct Gltf {
    json: Value,
    dir: PathBuf,
    /// The `.glb`'s binary chunk, the first buffer.
    bin: Option<Vec<u8>>,
    /// Buffers embedded as `data:` URIs, decoded once at [`Gltf::open`].
    embedded: Vec<Option<Vec<u8>>>,
    pub materials: Vec<Material>,
}

type Mat = [f64; 16];

const IDENTITY: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

/// `a * b` of column-major 4x4 matrices.
fn multiply(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|i| (0..4).map(|k| a[k * 4 + i % 4] * b[(i / 4) * 4 + k]).sum())
}

/// A node's local matrix: `matrix`, else translation x rotation (quaternion) x scale.
fn local_matrix(node: &Value) -> Mat {
    let numbers = |key: &str, n: usize| -> Option<Vec<f64>> {
        let a = node.get(key)?.as_array()?;
        (a.len() == n).then(|| a.iter().map(|v| v.as_f64().unwrap_or(0.)).collect())
    };
    if let Some(m) = numbers("matrix", 16) {
        return std::array::from_fn(|i| m[i]);
    }
    let t = numbers("translation", 3).unwrap_or_else(|| vec![0.; 3]);
    let s = numbers("scale", 3).unwrap_or_else(|| vec![1.; 3]);
    let q = numbers("rotation", 4).unwrap_or_else(|| vec![0., 0., 0., 1.]);
    let n = q.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
    let (x, y, z, w) = (q[0] / n, q[1] / n, q[2] / n, q[3] / n);
    let r = [
        [1. - 2. * (y * y + z * z), 2. * (x * y + z * w), 2. * (x * z - y * w)],
        [2. * (x * y - z * w), 1. - 2. * (x * x + z * z), 2. * (y * z + x * w)],
        [2. * (x * z + y * w), 2. * (y * z - x * w), 1. - 2. * (x * x + y * y)],
    ];
    // Column c of the matrix is rotation column c scaled by s[c]; the last column is the translation.
    let mut m = IDENTITY;
    for c in 0..3 {
        for row in 0..3 {
            m[c * 4 + row] = r[c][row] * s[c];
        }
        m[12 + c] = t[c];
    }
    m
}

fn transform_point(m: &Mat, p: [f32; 3]) -> [f32; 3] {
    let p = p.map(f64::from);
    std::array::from_fn(|r| (m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r]) as f32)
}

/// The inverse transpose of `m`'s upper 3x3 (for normals) and that block's determinant.
fn normal_matrix(m: &Mat) -> ([[f64; 3]; 3], f64) {
    let a = |r: usize, c: usize| m[c * 4 + r];
    let cof = |r: usize, c: usize| {
        let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        a(r1, c1) * a(r2, c2) - a(r1, c2) * a(r2, c1)
    };
    let det = a(0, 0) * cof(0, 0) + a(0, 1) * cof(0, 1) + a(0, 2) * cof(0, 2);
    // The cofactor matrix over the determinant is the inverse transpose.
    let inv = if det.abs() < 1e-18 { 0. } else { 1. / det };
    (std::array::from_fn(|r| std::array::from_fn(|c| cof(r, c) * inv)), det)
}

/// `p` moved by `m`: positions and normals transformed (a mirroring transform flips the winding back).
fn pose(p: &mut ScenePrimitive, m: &Mat) {
    let (normal, det) = normal_matrix(m);
    p.positions.iter_mut().for_each(|v| *v = transform_point(m, *v));
    p.normals.iter_mut().for_each(|n| {
        let v = n.map(f64::from);
        let t: [f64; 3] = std::array::from_fn(|r| normal[r][0] * v[0] + normal[r][1] * v[1] + normal[r][2] * v[2]);
        let l = t.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
        *n = t.map(|x| (x / l) as f32);
    });
    if det < 0. {
        p.indices.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
    }
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a Value, String> {
    v.get(key).ok_or_else(|| format!("glTF: no {key}"))
}

fn index(v: &Value, key: &str) -> Result<usize, String> {
    field(v, key)?.as_u64().map(|i| i as usize).ok_or_else(|| format!("glTF: {key} is not an index"))
}

impl Gltf {
    /// Reads `path`'s JSON (a `.glb`'s first chunks) and decodes its materials' textures; no mesh data yet.
    pub fn open(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (json, bin) = split(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
        let dir = path.parent().map(Path::to_owned).unwrap_or_default();
        let mut gltf = Self { json, dir, bin, embedded: Vec::new(), materials: Vec::new() };
        gltf.embedded = gltf.json["buffers"]
            .as_array()
            .map_or(Vec::new(), |buffers| {
                buffers
                    .iter()
                    .map(|b| match b.get("uri").and_then(Value::as_str) {
                        Some(uri) if uri.starts_with("data:") => decode_data_uri(uri).ok(),
                        _ => None,
                    })
                    .collect()
            });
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

    /// The file of a texture's image, `None` for an embedded one.
    fn image_path(&self, texture: usize) -> Result<Option<PathBuf>, String> {
        let source = index(&self.json["textures"][texture], "source")?;
        let image = &self.json["images"][source];
        match image.get("uri").and_then(Value::as_str) {
            Some(uri) if !uri.starts_with("data:") => Ok(Some(self.dir.join(percent_decode(uri)))),
            Some(_) => Err("glTF: data URIs are not read".into()),
            None if image.get("bufferView").is_some() => Ok(None),
            None => Err("glTF: image without uri or bufferView".into()),
        }
    }

    fn material(&self, i: usize) -> Result<Material, String> {
        let m = &self.json["materials"][i];
        let name = m["name"].as_str().unwrap_or("").to_owned();
        let pbr = &m["pbrMetallicRoughness"];
        let factor = std::array::from_fn(|k| pbr["baseColorFactor"][k].as_f64().unwrap_or(1.) as f32);
        let masked = matches!(m["alphaMode"].as_str(), Some("MASK" | "BLEND"));
        let none = |factor, masked| Material { name: name.clone(), albedo: None, cut: None, factor, masked };
        let Some(base) = pbr.get("baseColorTexture") else {
            return Ok(none(factor, masked));
        };
        let texture = index(base, "index")?;
        // An embedded image (`data:` URI) decodes directly; a buffer view reads through `view_bytes` below.
        let source = index(&self.json["textures"][texture], "source")?;
        if let Some(uri) = self.json["images"][source].get("uri").and_then(Value::as_str) {
            if uri.starts_with("data:") {
                let bytes = decode_data_uri(uri)?;
                let albedo = decode_image(&bytes, "embedded data image")?;
                return Ok(Material { name, albedo: Some(albedo), cut: None, factor, masked });
            }
        }
        let Some(path) = self.image_path(texture)? else {
            let view = index(&self.json["images"][index(&self.json["textures"][texture], "source")?], "bufferView")?;
            let albedo = decode_image(&self.view_bytes(view)?, "embedded image")?;
            return Ok(Material { name, albedo: Some(albedo), cut: None, factor, masked });
        };
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let albedo = decode_image(&bytes, &path.display().to_string())?;
        // `<stem>_diff_1k.jpg` names the resolution after its last underscore.
        let resolution = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.rsplit('_').next()).unwrap_or("1k");
        let cut_path = path.with_file_name(format!("{name}_alpha_{resolution}.png"));
        let cut = if cut_path.exists() { Some(decode_alpha(&cut_path)?) } else { None };
        Ok(Material { name, albedo: Some(albedo), cut, factor, masked })
    }

    /// A buffer view's bytes.
    fn view_bytes(&self, view: usize) -> Result<Vec<u8>, String> {
        let v = &self.json["bufferViews"][view];
        self.bytes(v["byteOffset"].as_u64().unwrap_or(0), index(v, "byteLength")?, index(v, "buffer")?)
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
        if let Some(data) = self.embedded.get(buffer).and_then(|b| b.as_ref()) {
            let start = offset as usize;
            return data
                .get(start..start.checked_add(length).ok_or("glTF: range")?)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| "glTF: range outside the embedded buffer".to_owned());
        }
        if let (Some(bin), None) = (&self.bin, self.json["buffers"][buffer].get("uri")) {
            let start = offset as usize;
            return bin
                .get(start..start.checked_add(length).ok_or("glTF: range")?)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| "glTF: range outside the binary chunk".to_owned());
        }
        let uri = field(&self.json["buffers"][buffer], "uri")?.as_str().ok_or("glTF: buffer uri")?;
        if uri.starts_with("data:") {
            return Err("glTF: data URIs are not read".into());
        }
        let path = self.dir.join(percent_decode(uri));
        let mut file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
        let mut out = vec![0u8; length];
        file.read_exact(&mut out).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(out)
    }

    /// An accessor's elements as `(components, values)`: floats, or unsigned integers as floats for indices.
    fn accessor(&self, i: usize) -> Result<(usize, Vec<f64>), String> {
        let a = &self.json["accessors"][i];
        let components = match field(a, "type")?.as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            other => return Err(format!("glTF: accessor type {other:?}")),
        };
        let kind = index(a, "componentType")?;
        let (size, scale) = match kind {
            5126 | 5125 => (4, 1.),
            5123 => (2, 65535.),
            5122 => (2, 32767.),
            5121 => (1, 255.),
            5120 => (1, 127.),
            other => return Err(format!("glTF: component type {other}")),
        };
        let count = index(a, "count")?;
        if a.get("bufferView").is_none() {
            return Ok((components, vec![0.; count * components]));
        }
        let view = &self.json["bufferViews"][index(a, "bufferView")?];
        let stride = view["byteStride"].as_u64().map_or(components * size, |s| s as usize);
        let start = view["byteOffset"].as_u64().unwrap_or(0) + a["byteOffset"].as_u64().unwrap_or(0);
        let length = stride * (count.max(1) - 1) + components * size;
        let raw = self.bytes(start, length, index(view, "buffer")?)?;
        let normalized = a["normalized"].as_bool().unwrap_or(false) && kind != 5126 && kind != 5125;
        let mut out = Vec::with_capacity(count * components);
        for e in 0..count {
            for c in 0..components {
                let at = e * stride + c * size;
                let b = &raw[at..at + size];
                let v = match kind {
                    5126 => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    5125 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    5123 => f64::from(u16::from_le_bytes([b[0], b[1]])),
                    5122 => f64::from(i16::from_le_bytes([b[0], b[1]])),
                    5121 => f64::from(b[0]),
                    _ => f64::from(b[0] as i8),
                };
                out.push(if normalized { (v / scale).max(-1.) } else { v });
            }
        }
        Ok((components, out))
    }

    /// The primitives of the node named `name`, in the node's own space.
    pub fn primitives(&self, name: &str) -> Result<Vec<Primitive>, String> {
        self.node_primitives(name, false)
    }

    /// The same with the node's own transform applied (a Quixel plant's node scales its centimetre mesh to metres and turns
    /// it from Z up to Y up).
    pub fn primitives_posed(&self, name: &str) -> Result<Vec<Primitive>, String> {
        self.node_primitives(name, true)
    }

    fn node_primitives(&self, name: &str, posed: bool) -> Result<Vec<Primitive>, String> {
        let node = self.json["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|n| n["name"] == name)
            .ok_or_else(|| format!("glTF: no node {name}"))?;
        let local = local_matrix(node);
        self.mesh_primitives(node)?
            .into_iter()
            .map(|mut p| {
                if posed {
                    pose(&mut p, &local);
                }
                let material = p.material.ok_or("glTF: no material")?;
                Ok(Primitive { positions: p.positions, normals: p.normals, uvs: p.uvs, indices: p.indices, material })
            })
            .collect()
    }

    /// The primitives of `node`'s mesh, as the file has them.
    fn mesh_primitives(&self, node: &Value) -> Result<Vec<ScenePrimitive>, String> {
        let mesh = &self.json["meshes"][index(node, "mesh")?];
        let mut out = Vec::new();
        for p in field(mesh, "primitives")?.as_array().ok_or("glTF: primitives")? {
            if p["mode"].as_u64().is_some_and(|m| m != 4) {
                return Err("glTF: only triangle lists are read".into());
            }
            let attribute = |key: &str| p["attributes"].get(key).and_then(Value::as_u64).map(|i| i as usize);
            let material = p.get("material").and_then(Value::as_u64).map(|m| m as usize);
            let (offset, scale, set) = material.map_or(([0.; 2], [1.; 2], 0), |m| self.uv_map(m));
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
            let colours = match attribute("COLOR_0") {
                Some(i) => {
                    let (width, v) = self.accessor(i)?;
                    v.chunks_exact(width)
                        .map(|c| [c[0], c[1], c[2], c.get(3).copied().unwrap_or(1.)].map(|x| x as f32))
                        .collect()
                }
                None => Vec::new(),
            };
            let triple = |v: &[f64]| -> Vec<[f32; 3]> {
                v.chunks_exact(3).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).collect()
            };
            out.push(ScenePrimitive {
                positions: triple(&positions),
                normals: triple(&normals),
                uvs: uvs
                    .chunks_exact(2)
                    .map(|c| [offset[0] + scale[0] * c[0] as f32, offset[1] + scale[1] * c[1] as f32])
                    .collect(),
                colours,
                indices,
                material,
            });
        }
        Ok(out)
    }

    /// Every mesh of the default scene in the scene's space: the transforms of a node and its parents applied to its
    /// primitives' positions and normals (a mirroring transform flips the winding back).
    pub fn scene(&self) -> Result<Vec<ScenePrimitive>, String> {
        let nodes = self.json["nodes"].as_array().map_or(&[][..], Vec::as_slice);
        let roots: Vec<usize> = match self.json["scenes"]
            .as_array()
            .and_then(|s| s.get(self.json["scene"].as_u64().unwrap_or(0) as usize))
        {
            Some(scene) => {
                scene["nodes"].as_array().into_iter().flatten().filter_map(|n| n.as_u64()).map(|n| n as usize).collect()
            }
            None => {
                let children: std::collections::HashSet<usize> = nodes
                    .iter()
                    .flat_map(|n| n["children"].as_array().into_iter().flatten().filter_map(|c| c.as_u64()))
                    .map(|c| c as usize)
                    .collect();
                (0..nodes.len()).filter(|i| !children.contains(i)).collect()
            }
        };
        let mut out = Vec::new();
        for root in roots {
            self.walk(root, &IDENTITY, 0, &mut out)?;
        }
        Ok(out)
    }

    /// Every mesh of the subtree rooted at the node named `name`, in that node's space: the transforms of the node
    /// and below it applied to their primitives' positions and normals (a mirroring transform flips the winding back).
    /// Groups like a tree pack's named trees bake as one unit this way.
    pub fn subtree(&self, name: &str) -> Result<Vec<ScenePrimitive>, String> {
        let nodes = self.json["nodes"].as_array().ok_or("glTF: no nodes")?;
        let at = nodes
            .iter()
            .position(|n| n["name"] == name)
            .ok_or_else(|| format!("glTF: no node {name}"))?;
        let mut out = Vec::new();
        self.walk(at, &IDENTITY, 0, &mut out)?;
        Ok(out)
    }

    fn walk(&self, at: usize, parent: &Mat, depth: usize, out: &mut Vec<ScenePrimitive>) -> Result<(), String> {
        let node = self.json["nodes"].get(at).ok_or_else(|| format!("glTF: no node {at}"))?;
        if depth > 64 {
            return Err("glTF: node hierarchy too deep".into());
        }
        let world = multiply(parent, &local_matrix(node));
        if node.get("mesh").is_some() {
            // A skinned mesh is placed by its joints, not its node: read in its bind pose.
            let m = if node.get("skin").is_some() { IDENTITY } else { world };
            for mut p in self.mesh_primitives(node)? {
                pose(&mut p, &m);
                out.push(p);
            }
        }
        for child in node["children"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
            self.walk(child as usize, &world, depth + 1, out)?;
        }
        Ok(())
    }
}

/// The JSON and the binary chunk of a `.glb`, or the JSON of a `.gltf`.
fn split(raw: &[u8]) -> Result<(Value, Option<Vec<u8>>), String> {
    if raw.get(..4) != Some(b"glTF") {
        let text = std::str::from_utf8(raw).map_err(|e| e.to_string())?;
        return Ok((serde_json::from_str(text).map_err(|e| e.to_string())?, None));
    }
    let word = |at: usize| raw.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if word(4) != Some(2) {
        return Err("glb: only version 2 is read".into());
    }
    let (mut json, mut bin, mut at) = (None, None, 12);
    while let (Some(length), Some(kind)) = (word(at), word(at + 4)) {
        let chunk = raw.get(at + 8..at + 8 + length).ok_or("glb: chunk past the end")?;
        match kind {
            0x4E4F_534A => json = Some(serde_json::from_slice(chunk).map_err(|e| e.to_string())?),
            0x004E_4942 if bin.is_none() => bin = Some(chunk.to_vec()),
            _ => {}
        }
        at += 8 + length.next_multiple_of(4);
    }
    Ok((json.ok_or("glb: no JSON chunk")?, bin))
}

/// The bytes of a `data:` URI: base64 after `;base64,`, percent-decoded otherwise. Photoscans embed their buffers
/// and images this way.
fn decode_data_uri(uri: &str) -> Result<Vec<u8>, String> {
    let (_, data) = uri.split_once(',').ok_or("glTF: bad data URI")?;
    if !uri.contains(";base64,") {
        return Ok(percent_decode(data).into_bytes());
    }
    let mut out = Vec::with_capacity(data.len() * 3 / 4);
    let (mut bits, mut n) = (0u32, 0);
    for c in data.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ if c.is_ascii_whitespace() => continue,
            _ => return Err("glTF: bad base64".into()),
        } as u32;
        bits = (bits << 6) | v;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Ok(out)
}

/// `%20`-style escapes of a file URI undone.
fn percent_decode(uri: &str) -> String {
    if !uri.contains('%') {
        return uri.to_owned();
    }
    let b = uri.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        if b[i] == b'%' && hex(i + 1).is_some() && hex(i + 2).is_some() {
            out.push((hex(i + 1).unwrap() * 16 + hex(i + 2).unwrap()) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A JPEG or PNG (by its first bytes) as RGBA texels.
fn decode_image(bytes: &[u8], what: &str) -> Result<Image, String> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return decode_jpeg_bytes(bytes.to_vec(), what);
    }
    crate::textures::decode(bytes).ok_or_else(|| format!("{what}: not a JPEG or PNG"))
}

/// A JPEG's RGBA texels, opaque.
pub fn decode_jpeg(path: &Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    decode_jpeg_bytes(bytes, &path.display().to_string())
}

fn decode_jpeg_bytes(bytes: Vec<u8>, what: &str) -> Result<Image, String> {
    let options =
        zune_core::options::DecoderOptions::default().jpeg_set_out_colorspace(zune_core::colorspace::ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(zune_core::bytestream::ZCursor::new(bytes), options);
    let pixels = decoder.decode().map_err(|e| format!("{what}: {e:?}"))?;
    let (w, h) = decoder.dimensions().ok_or_else(|| format!("{what}: no size"))?;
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

/// Test models for the crates that bake glTF (kept here, by the reader, so every user shares them; behind
/// `test-models` so the helpers never ship: a dependency's own `cfg(test)` does not reach its users).
#[cfg(any(test, feature = "test-models"))]
pub mod tests {
    use super::*;

    #[cfg(test)]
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

    /// A `.glb` of one mesh of one triangle (`corners`, optional `colours`) under `material` (JSON), the nodes `nodes`
    /// (JSON) with node 0 the scene's root.
    pub fn triangle_glb(
        corners: [[f32; 3]; 3],
        colours: Option<[[f32; 4]; 3]>,
        material: &str,
        nodes: &str,
    ) -> Vec<u8> {
        let mut bin: Vec<u8> = corners.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        bin.extend([0, 0, 1, 0, 2, 0, 0, 0]);
        let colour_attribute = if let Some(c) = colours {
            bin.extend(c.iter().flatten().flat_map(|v| v.to_le_bytes()));
            r#","COLOR_0":2"#
        } else {
            ""
        };
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":{nodes},
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0{colour_attribute}}},"indices":1,"material":0}}]}}],
"materials":[{material}],"buffers":[{{"byteLength":{len}}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}},{{"buffer":0,"byteOffset":44,"byteLength":48}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}},{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"}}]}}"#,
            len = bin.len()
        );
        glb(&json, &bin)
    }

    /// A `.glb` container of `json` and the binary chunk `bin`.
    pub fn glb(json: &str, bin: &[u8]) -> Vec<u8> {
        let mut j = json.as_bytes().to_vec();
        while !j.len().is_multiple_of(4) {
            j.push(b' ');
        }
        let mut b = bin.to_vec();
        while !b.len().is_multiple_of(4) {
            b.push(0);
        }
        let total = 12 + 8 + j.len() + 8 + b.len();
        let mut out = b"glTF".to_vec();
        out.extend(2u32.to_le_bytes());
        out.extend((total as u32).to_le_bytes());
        out.extend((j.len() as u32).to_le_bytes());
        out.extend(0x4E4F_534Au32.to_le_bytes());
        out.extend(&j);
        out.extend((b.len() as u32).to_le_bytes());
        out.extend(0x004E_4942u32.to_le_bytes());
        out.extend(&b);
        out
    }

    /// A unique empty folder under the system's temp dir.
    pub fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("models-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(test)]
    const TRI: [[f32; 3]; 3] = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]];

    #[test]
    fn a_glb_reads_its_binary_chunk_and_a_factor_only_material() {
        let dir = temp_dir("glb");
        let file = dir.join("t.glb");
        let material = r#"{"pbrMetallicRoughness":{"baseColorFactor":[0.5,0.25,1,1]},"alphaMode":"MASK"}"#;
        std::fs::write(&file, triangle_glb(TRI, None, material, r#"[{"mesh":0}]"#)).unwrap();
        let gltf = Gltf::open(&file).unwrap();
        assert_eq!(gltf.materials.len(), 1);
        assert!(gltf.materials[0].albedo.is_none() && gltf.materials[0].masked);
        assert_eq!(gltf.materials[0].factor, [0.5, 0.25, 1., 1.]);
        let scene = gltf.scene().unwrap();
        assert_eq!(scene.len(), 1);
        assert_eq!(scene[0].indices, [0, 1, 2]);
        assert_eq!(scene[0].positions[1], [1., 0., 0.]);
        assert!(scene[0].colours.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn vertex_colours_are_read() {
        let dir = temp_dir("colours");
        let file = dir.join("t.glb");
        let colours = [[1., 0., 0., 1.], [0., 1., 0., 1.], [0., 0., 1., 0.5]];
        std::fs::write(&file, triangle_glb(TRI, Some(colours), "{}", r#"[{"mesh":0}]"#)).unwrap();
        let scene = Gltf::open(&file).unwrap().scene().unwrap();
        assert_eq!(scene[0].colours, colours);
        assert_eq!(Gltf::open(&file).unwrap().materials[0].factor, [1.; 4]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn node_transforms_compose_down_the_hierarchy_in_trs_and_matrix_forms() {
        let dir = temp_dir("nodes");
        let file = dir.join("t.glb");
        // Root: translated (10, 0, 0) and scaled x2; its child: turned 90 degrees about Z (the quaternion
        // (0, 0, sin 45, cos 45)) and carrying the mesh. A point (1, 0, 0) turns to (0, 1, 0), doubles, moves.
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let nodes = format!(
            r#"[{{"translation":[10,0,0],"scale":[2,2,2],"children":[1]}},{{"rotation":[0,0,{h},{h}],"mesh":0}}]"#
        );
        std::fs::write(&file, triangle_glb(TRI, None, "{}", &nodes)).unwrap();
        let p = Gltf::open(&file).unwrap().scene().unwrap().remove(0);
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-5);
        assert!(near(p.positions[0], [10., 0., 0.]));
        assert!(near(p.positions[1], [10., 2., 0.]), "{:?}", p.positions[1]);
        assert!(near(p.positions[2], [8., 0., 0.]), "{:?}", p.positions[2]);
        // A rotation and a uniform scale keep the winding and the normal's direction.
        assert_eq!(p.indices, [0, 1, 2]);
        // The same as one column-major matrix, mirrored in x: the winding flips back.
        let nodes = r#"[{"matrix":[-1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1],"mesh":0}]"#;
        std::fs::write(&file, triangle_glb(TRI, None, "{}", nodes)).unwrap();
        let p = Gltf::open(&file).unwrap().scene().unwrap().remove(0);
        assert_eq!(p.positions[1], [-1., 0., 0.]);
        assert_eq!(p.indices, [0, 2, 1]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_nodes_pose_is_applied_to_its_primitives_only_where_asked() {
        let dir = temp_dir("posed");
        let file = dir.join("t.glb");
        // A Quixel plant's node: centimetres to metres (scale 0.01) and Z up to Y up (90 degrees about X: (x, y, z) -> (x, -z, y)).
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let nodes = format!(r#"[{{"name":"plant","scale":[0.01,0.01,0.01],"rotation":[{h},0,0,{h}],"mesh":0}}]"#);
        let tri = [[0., 0., -100.], [100., 0., 0.], [0., 100., 0.]];
        std::fs::write(&file, triangle_glb(tri, None, "{}", &nodes)).unwrap();
        let gltf = Gltf::open(&file).unwrap();
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-5);
        let posed = gltf.primitives_posed("plant").unwrap().remove(0);
        assert!(near(posed.positions[0], [0., 1., 0.]), "{:?}", posed.positions[0]);
        assert!(near(posed.positions[2], [0., 0., 1.]), "{:?}", posed.positions[2]);
        assert_eq!(gltf.primitives("plant").unwrap()[0].positions[0], [0., 0., -100.]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_percent_encoded_uri_names_the_file() {
        assert_eq!(percent_decode("a%20b%2Fc.jpg"), "a b/c.jpg");
        assert_eq!(percent_decode("plain.png"), "plain.png");
        assert_eq!(percent_decode("odd%zz"), "odd%zz");
    }
}
