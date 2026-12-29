//! KN5 v5/v6 reader. Format references, not copied code:
//! RFloEng/AC_to_SVJ/kn5_reader.py and gro-ove/actools/AcTools/Kn5File/Kn5Basic.cs.
//! Keeps the original AC/Direct3D frame, UVs and winding. Parent transforms are baked into vertices;
//! markers retain their composed transforms. No car-specific axis change or mesh filtering.

use rbr_btb_writer::geometry::face_normal;
use rbr_formats::le;
use std::collections::BTreeMap;
use std::path::Path;

pub type Matrix = [f32; 16];
pub const IDENTITY: Matrix = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

#[derive(Debug, Default)]
pub struct Material {
    pub name: String,
    pub shader: String,
    pub blend: u8,
    pub alpha_test: bool,
    pub properties: BTreeMap<String, f32>,
    /// The two-component value that follows a property's scalar; per-axis detail multipliers live here.
    pub pairs: BTreeMap<String, [f32; 2]>,
    pub textures: BTreeMap<String, String>,
}

impl Material {
    pub fn property(&self, key: &str, default: f32) -> f32 {
        self.properties.get(key).copied().unwrap_or(default)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[derive(Debug)]
pub struct Mesh {
    pub name: String,
    pub helper: bool,
    pub active: bool,
    pub visible: bool,
    pub renderable: bool,
    pub material: usize,
    pub lod_in: f32,
    pub lod_out: f32,
    pub triangle_count: usize,
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Debug)]
pub struct Model {
    pub version: u32,
    /// Windows texture names are case insensitive. Empty entries can refer to a different KN5.
    pub textures: BTreeMap<String, Vec<u8>>,
    pub materials: Vec<Material>,
    pub meshes: Vec<Mesh>,
    pub markers: BTreeMap<String, Matrix>,
    pub dropped_triangles: usize,
    pub repaired_uvs: usize,
    pub repaired_normals: usize,
}

pub fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| (0..4).map(|k| a[i / 4 * 4 + k] * b[k * 4 + i % 4]).sum())
}

pub fn point(m: &Matrix, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| p[0] * m[i] + p[1] * m[4 + i] + p[2] * m[8 + i] + m[12 + i])
}

fn determinant(m: &Matrix) -> f32 {
    m[0] * (m[5] * m[10] - m[6] * m[9]) - m[1] * (m[4] * m[10] - m[6] * m[8]) + m[2] * (m[4] * m[9] - m[5] * m[8])
}

fn normal(m: &Matrix, n: [f32; 3]) -> [f32; 3] {
    // Cofactor matrix / determinant is the inverse transpose, for a row-vector normal.
    let cof = [
        m[5] * m[10] - m[6] * m[9],
        m[6] * m[8] - m[4] * m[10],
        m[4] * m[9] - m[5] * m[8],
        m[2] * m[9] - m[1] * m[10],
        m[0] * m[10] - m[2] * m[8],
        m[1] * m[8] - m[0] * m[9],
        m[1] * m[6] - m[2] * m[5],
        m[2] * m[4] - m[0] * m[6],
        m[0] * m[5] - m[1] * m[4],
    ];
    let sign = determinant(m).signum();
    let q: [f32; 3] = std::array::from_fn(|i| sign * (n[0] * cof[i] + n[1] * cof[3 + i] + n[2] * cof[6 + i]));
    let length = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > 1e-10 {
        q.map(|v| v / length)
    } else {
        n
    }
}

/// Models.ini rotations in degrees, X then Y then Z, followed by translation.
pub fn placement(position: [f32; 3], rotation: [f32; 3]) -> Matrix {
    let [x, y, z] = rotation.map(f32::to_radians);
    let (sx, cx) = x.sin_cos();
    let (sy, cy) = y.sin_cos();
    let (sz, cz) = z.sin_cos();
    let rx = [1., 0., 0., 0., 0., cx, sx, 0., 0., -sx, cx, 0., 0., 0., 0., 1.];
    let ry = [cy, 0., -sy, 0., 0., 1., 0., 0., sy, 0., cy, 0., 0., 0., 0., 1.];
    let rz = [cz, sz, 0., 0., -sz, cz, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    let mut out = multiply(&multiply(&rx, &ry), &rz);
    out[12..15].copy_from_slice(&position);
    out
}

type Reader<'a> = le::Reader<'a, String>;

/// The next float, which has to be a number.
fn float(r: &mut Reader<'_>) -> Result<f32, String> {
    let v = r.f32()?;
    if !v.is_finite() {
        return Err(format!("non-finite KN5 float at {}", r.pos() - 4));
    }
    Ok(v)
}

fn vector<const N: usize>(r: &mut Reader<'_>) -> Result<[f32; N], String> {
    let mut v = [0.; N];
    for item in &mut v {
        *item = float(r)?;
    }
    Ok(v)
}

/// A count of records of at least `stride` bytes, which have to fit in what remains.
fn count(r: &mut Reader<'_>, stride: usize) -> Result<usize, String> {
    let n = r.u32()? as usize;
    if n > r.remaining() / stride {
        return Err(format!("invalid KN5 count {n} at {}", r.pos() - 4));
    }
    Ok(n)
}

fn string(r: &mut Reader<'_>) -> Result<String, String> {
    let n = count(r, 1)?;
    if n > 65_536 {
        return Err("KN5 string too long".into());
    }
    Ok(String::from_utf8_lossy(r.take(n)?).into_owned())
}

fn node(
    r: &mut Reader<'_>,
    model: &mut Model,
    parent: &Matrix,
    active: bool,
    geometry: bool,
    depth: usize,
    helper: bool,
) -> Result<(), String> {
    if depth > 128 {
        return Err("KN5 node hierarchy too deep".into());
    }
    let kind = r.u32()?;
    let name = string(r)?;
    let helper = helper || name.starts_with("AC_");
    let children = count(r, 13)?;
    let active = r.u8()? != 0 && active;
    let mut transform = *parent;
    match kind {
        1 => {
            transform = multiply(&vector::<16>(r)?, parent);
            // Timing/spawn helpers commonly have Active=0 to hide their debug meshes.
            // Their transforms still define the course.
            if name.starts_with("AC_") {
                model.markers.insert(name, transform);
            }
        }
        2 => {
            r.u8()?; // casts shadows
            let visible = r.u8()? != 0;
            r.u8()?; // transparent
            let vertex_count = count(r, 44)?;
            let mut vertices = Vec::new();
            let mut bad_normals = Vec::new();
            if geometry {
                vertices.reserve(vertex_count);
                for _ in 0..vertex_count {
                    let p = r.f32s::<3>()?;
                    let n = r.f32s::<3>()?;
                    let mut uv = r.f32s::<2>()?;
                    if !uv.iter().all(|v| v.is_finite()) {
                        model.repaired_uvs += 1;
                        for v in &mut uv {
                            if !v.is_finite() {
                                *v = 0.;
                            }
                        }
                    }
                    let normal = if n.iter().all(|v| v.is_finite()) && n.iter().map(|v| v * v).sum::<f32>() > 1e-12 {
                        normal(&transform, n)
                    } else {
                        bad_normals.push(vertices.len());
                        model.repaired_normals += 1;
                        [0.; 3]
                    };
                    r.take(12)?;
                    vertices.push(Vertex { position: point(&transform, p), normal, uv });
                }
            } else {
                r.take(vertex_count * 44)?;
            }
            let index_count = count(r, 2)?;
            if index_count % 3 != 0 {
                return Err(format!("mesh {name}: incomplete triangle"));
            }
            let mut triangles = Vec::new();
            if geometry {
                triangles.reserve(index_count / 3);
                for _ in 0..index_count / 3 {
                    let mut t = [0; 3];
                    for index in &mut t {
                        *index = u32::from(r.u16()?);
                        if *index as usize >= vertex_count {
                            return Err(format!("mesh {name}: index out of bounds"));
                        }
                    }
                    if determinant(&transform) < 0. {
                        t.swap(1, 2);
                    }
                    if t.iter().any(|&i| !vertices[i as usize].position.iter().all(|v| v.is_finite())) {
                        model.dropped_triangles += 1;
                    } else {
                        triangles.push(t);
                    }
                }
            } else {
                r.take(index_count * 2)?;
            }
            let material = r.u32()? as usize;
            if material >= model.materials.len() {
                return Err(format!("mesh {name}: invalid material {material}"));
            }
            r.u32()?; // layer
            let lod_in = float(r)?;
            let lod_out = float(r)?;
            r.take(16)?; // bounding sphere
            let renderable = r.u8()? != 0;
            if !bad_normals.is_empty() {
                let mut sum = vec![[0.; 3]; vertices.len()];
                for t in &triangles {
                    let n = face_normal(t.map(|i| vertices[i as usize].position));
                    for &i in t {
                        for (s, n) in sum[i as usize].iter_mut().zip(n) {
                            *s += n;
                        }
                    }
                }
                for i in bad_normals {
                    let length = sum[i].iter().map(|v| v * v).sum::<f32>().sqrt();
                    vertices[i].normal = if length > 1e-10 { sum[i].map(|v| v / length) } else { [0., 1., 0.] };
                }
            }
            model.meshes.push(Mesh {
                name,
                helper,
                active,
                visible,
                renderable,
                material,
                lod_in,
                lod_out,
                triangle_count: index_count / 3,
                vertices,
                triangles,
            });
        }
        3 => {
            // Skinned meshes are animated people and props; they are read past and not drawn or collided.
            r.take(3)?; // casts shadows, visible, transparent
            for _ in 0..count(r, 68)? {
                string(r)?;
                r.take(64)?; // bone matrix
            }
            let vertices = count(r, 76)?;
            r.take(vertices * 76)?;
            let indices = count(r, 2)?;
            r.take(indices * 2 + 4 + 12)?; // material, then layer and level of detail
        }
        _ => {
            return Err(format!(
                "unsupported KN5 node type {kind} ({name}); protected/new-format files are not supported"
            ))
        }
    }
    for _ in 0..children {
        node(r, model, &transform, active, geometry, depth + 1, helper)?;
    }
    Ok(())
}

pub fn read(path: &Path, geometry: bool, textures: bool, transform: &Matrix) -> Result<Model, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&data, geometry, textures, transform).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(data: &[u8], geometry: bool, textures: bool, transform: &Matrix) -> Result<Model, String> {
    let mut r = Reader::new(data);
    if r.take(6)? != b"sc6969" {
        return Err("not an ordinary KN5 file; protected files are not supported".into());
    }
    let version = r.u32()?;
    if !matches!(version, 5 | 6) {
        return Err(format!("unsupported KN5 version {version}, expected 5 or 6"));
    }
    if version == 6 {
        r.u32()?;
    }
    let mut model = Model {
        version,
        textures: BTreeMap::new(),
        materials: Vec::new(),
        meshes: Vec::new(),
        markers: BTreeMap::new(),
        dropped_triangles: 0,
        repaired_uvs: 0,
        repaired_normals: 0,
    };
    for _ in 0..count(&mut r, 12)? {
        r.u32()?; // active flag; a length follows even when inactive (AcTools reader/writer).
        let name = string(&mut r)?.to_lowercase();
        let n = count(&mut r, 1)?;
        let data = r.take(n)?;
        if textures && !data.is_empty() {
            model.textures.insert(name, data.to_vec());
        }
    }
    for _ in 0..count(&mut r, 18)? {
        let name = string(&mut r)?;
        let shader = string(&mut r)?;
        let blend = r.u8()?;
        let alpha_test = r.u8()? != 0;
        r.u32()?; // depth mode
        let mut material = Material { name, shader, blend, alpha_test, ..Material::default() };
        for _ in 0..count(&mut r, 44)? {
            let name = string(&mut r)?;
            let value = float(&mut r)?;
            material.pairs.insert(name.clone(), r.f32s()?);
            r.take(28)?;
            material.properties.insert(name, value);
        }
        for _ in 0..count(&mut r, 12)? {
            let sampler = string(&mut r)?;
            r.u32()?;
            material.textures.insert(sampler, string(&mut r)?.to_lowercase());
        }
        model.materials.push(material);
    }
    node(&mut r, &mut model, transform, true, geometry, 0, false)?;
    // Custom Shaders Patch tools append per-mesh data (e.g. vertex AO) after the node tree. It is not geometry.
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transforms_compose_child_before_parent_and_normals_use_inverse_transpose() {
        let a = placement([2., 0., 0.], [0.; 3]);
        let b = placement([0., 0., 3.], [0., 90., 0.]);
        let q = point(&multiply(&a, &b), [0.; 3]);
        assert!(q.iter().zip([0., 0., 1.]).all(|(a, b)| (a - b).abs() < 1e-5));
        let mut scale = IDENTITY;
        scale[0] = 2.;
        let n = normal(&scale, [1., 1., 0.]);
        assert!((n[1] / n[0] - 2.).abs() < 1e-5);
    }
    #[test]
    fn data_after_the_node_tree_is_ignored() {
        let mut data = b"sc6969\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0".to_vec(); // no textures or materials
        data.extend([1, 0, 0, 0, 1, 0, 0, 0, b'a', 0, 0, 0, 0, 1]); // one transform node
        data.extend(IDENTITY.iter().flat_map(|v| v.to_le_bytes()));
        assert!(parse(&data, true, true, &IDENTITY).unwrap().meshes.is_empty());
        data.extend(b"ver.mesh");
        assert!(parse(&data, true, true, &IDENTITY).unwrap().meshes.is_empty());
    }
    #[test]
    fn skinned_meshes_are_read_past() {
        let node = |data: &mut Vec<u8>, kind: u8, name: &[u8], children: u8| {
            data.extend([kind, 0, 0, 0, name.len() as u8, 0, 0, 0]);
            data.extend(name);
            data.extend([children, 0, 0, 0, 1]);
        };
        let mut data = b"sc6969\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0".to_vec();
        node(&mut data, 1, b"root", 2);
        data.extend(IDENTITY.iter().flat_map(|v| v.to_le_bytes()));
        node(&mut data, 3, b"person", 0);
        data.extend([0, 1, 0]); // flags
        data.extend([1, 0, 0, 0, 1, 0, 0, 0, b'b']); // one bone named "b"
        data.extend([0; 64]); // its matrix
        data.extend([1, 0, 0, 0]); // one vertex
        data.extend([0; 76]);
        data.extend([3, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // three indices
        data.extend([0; 4 + 12]); // material, layer and level of detail
        node(&mut data, 1, b"AC_AB_START", 0);
        data.extend(IDENTITY.iter().flat_map(|v| v.to_le_bytes()));
        let model = parse(&data, true, true, &IDENTITY).unwrap();
        assert!(model.meshes.is_empty() && model.markers.contains_key("AC_AB_START"));
        rbr_formats::damage::never_panics(&data, &[0, 0x7f, 0xff], |b| drop(parse(b, true, true, &IDENTITY)));
    }
    #[test]
    fn damaged_files_never_panic() {
        use crate::fixture::{floats, node, string, word};
        let mut data = b"sc6969".to_vec();
        word(&mut data, 5);
        word(&mut data, 1); // one texture of three bytes
        word(&mut data, 1);
        string(&mut data, "a.dds");
        string(&mut data, "abc");
        word(&mut data, 1); // one material with one property and one texture slot
        string(&mut data, "road");
        string(&mut data, "ksPerPixel");
        data.extend([0; 6]);
        word(&mut data, 1);
        string(&mut data, "ksDiffuse");
        data.extend([0; 40]);
        word(&mut data, 1);
        string(&mut data, "txDiffuse");
        word(&mut data, 0);
        string(&mut data, "a.dds");
        node(&mut data, 2, "road", 0);
        data.extend([0, 1, 0]);
        word(&mut data, 3);
        for (x, z) in [(0., 0.), (1., 0.), (0., 1.)] {
            floats(&mut data, &[x, 0., z, 0., 0., 0., 0., 0., 1., 0., 0.]);
        }
        word(&mut data, 3);
        data.extend([0, 0, 2, 0, 1, 0]);
        data.extend([0; 32]); // material, layer, level of detail and bounds
        data.push(1);
        let model = parse(&data, true, true, &IDENTITY).unwrap();
        assert_eq!((model.meshes[0].triangles.len(), model.repaired_normals), (1, 3));
        for geometry in [true, false] {
            rbr_formats::damage::never_panics(&data, &[0, 0x7f, 0xff], |b| {
                drop(parse(b, geometry, true, &IDENTITY));
            });
        }
    }
    #[test]
    fn truncated_and_protected_files_return_errors() {
        for data in [b"sc6969".as_slice(), b"encrypted", b"sc6969\x06\0\0\0"] {
            assert!(parse(data, true, true, &IDENTITY).is_err());
        }
    }
}
