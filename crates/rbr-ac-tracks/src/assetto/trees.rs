//! CSP's tree lists: `extension/*.ini` `[TREES]` names lists (`LIST_<n>`, in `extension/trees`) of `tree:` lines, each
//! a `.bin` zip holding a `tree.ini`, LOD meshes and their textures. A tree is far too heavy to draw: 17,000 stand
//! along Mulholland, 3,000 oaks of 10,000 triangles within 300 m of Roure. Each is drawn as [`CARDS`] crossed vertical
//! cards, each card the tree's most detailed LOD rendered from one side (`rbr_btb_writer::trees`).
//!
//! The mesh format (`.mesh`, little endian) is undocumented, read from the files: a version word (1), a flag byte and
//! the texture names (`u32` count, each a `u32` hash, a `u32` length and the name), then parts of an albedo and a normal
//! texture index, `u32` index count and `u16` indices, `u32` vertex count and 44-byte vertices (position, normal, UV,
//! 12 bytes unread), and a 12 byte trailer. Positions are the tree scaled into `x, z` in -1..1 and `y` in 0..1;
//! `tree.ini` `WIDTH` is its full width and `HEIGHT` its height, in metres at a `size` of 1.
use rbr_btb_writer::textures;
use rbr_btb_writer::trees::{self as shared, Placed, Prototype, SourcePart};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

/// One placed tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    /// The `.bin` file name.
    pub bin: String,
    /// AC's `x, y, z` (y up).
    pub position: [f64; 3],
    /// Multiplies the tree's metres.
    pub size: f64,
    /// Multiplies its width only.
    pub width: f64,
    /// Turn about the vertical, radians.
    pub angle: f64,
}

impl Tree {
    /// The tree in the stage's frame (`x` east, `y` north, `z` up: AC's `x, -z, y`).
    pub fn placed(&self) -> Placed<'_> {
        let [x, y, z] = self.position;
        Placed { model: &self.bin, position: [x, -z, y], size: self.size, width: self.width, angle: self.angle }
    }
}

/// A random number in `0..1` from `seed` (SplitMix64).
fn unit(seed: u64) -> f64 {
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// The numbers after `=` on a `configure:` line, e.g. `size variance = 1.5, 0.8`.
fn pair(value: &str) -> Option<[f64; 2]> {
    let mut numbers = value.split(',').map(|v| v.trim().parse::<f64>().ok());
    let (a, b) = (numbers.next()??, numbers.next()??);
    Some([a.min(b), a.max(b)])
}

/// The trees of one list. `configure:` lines set the random `size` and `angle` ranges of the trees that follow; a tree
/// without a `size` takes one of the range, at random but the same on every run.
pub fn parse_list(text: &str) -> Vec<Tree> {
    let (mut size, mut angle) = ([1.; 2], [0., 360.]);
    let mut trees = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("configure:") {
            let Some((key, value)) = rest.split(';').next().unwrap_or("").split_once('=') else { continue };
            match key.trim() {
                "size variance" => size = pair(value).unwrap_or(size),
                "angle variance" => angle = pair(value).unwrap_or(angle),
                _ => {}
            }
            continue;
        }
        let Some(rest) = line.strip_prefix("tree:") else { continue };
        let mut fields = rest.split(';').map(str::trim);
        let Some(bin) = fields.next().filter(|b| !b.is_empty()) else { continue };
        let (mut position, mut explicit, mut width, mut turn) = (None, None, 1., None);
        for field in fields.filter(|f| !f.is_empty()) {
            let (key, value) = field.split_once('=').map_or(("pos", field), |(k, v)| (k.trim(), v.trim()));
            let number = || value.parse::<f64>().ok();
            match key {
                "pos" => {
                    let p: Vec<f64> = value.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                    position = p.try_into().ok().filter(|p: &[f64; 3]| p.iter().all(|v| v.is_finite()));
                }
                "size" => explicit = number(),
                "width" => width = number().unwrap_or(1.),
                "angle" => turn = number().map(f64::to_radians),
                _ => {}
            }
        }
        let Some(position) = position else { continue };
        let seed = position.iter().fold(trees.len() as u64, |s, v| s.rotate_left(21) ^ v.to_bits());
        let (random, spin) = (unit(seed), unit(seed ^ 0x5851_f42d_4c95_7f2d));
        trees.push(Tree {
            bin: bin.to_owned(),
            position,
            size: explicit.unwrap_or(size[0] + (size[1] - size[0]) * random),
            width,
            angle: turn.unwrap_or((angle[0] + (angle[1] - angle[0]) * spin).to_radians()),
        });
    }
    trees
}

/// The trees of every `[TREES]` list of the track's `extension` folder.
pub fn read(root: &Path) -> Vec<Tree> {
    let mut trees = Vec::new();
    for text in super::csp::inis(root) {
        let mut in_trees = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_trees = line.to_uppercase().starts_with("[TREES]");
            } else if let Some((key, value)) = line.split_once('=').filter(|_| in_trees) {
                if !key.trim().to_uppercase().starts_with("LIST_") {
                    continue;
                }
                let file = value.split(';').next().unwrap_or("").trim();
                let path = ["extension/trees", "extension"]
                    .iter()
                    .find_map(|dir| super::stage::source_path(root, &format!("{dir}/{file}")).ok());
                if let Some(text) = path.and_then(|p| std::fs::read(p).ok()) {
                    trees.extend(parse_list(&String::from_utf8_lossy(&text)));
                }
            }
        }
    }
    trees
}

/// One draw of a tree mesh: its textures and its geometry.
struct Part {
    albedo: usize,
    normal: usize,
    indices: Vec<u16>,
    vertices: Vec<([f32; 3], [f32; 2])>,
    normals: Vec<[f32; 3]>,
}

struct TreeMesh {
    textures: Vec<String>,
    parts: Vec<Part>,
}

fn parse_mesh(data: &[u8]) -> Option<TreeMesh> {
    let mut at = 0;
    let word = |at: &mut usize| {
        let v = u32::from_le_bytes(data.get(*at..*at + 4)?.try_into().ok()?);
        *at += 4;
        Some(v)
    };
    (word(&mut at)? == 1).then_some(())?;
    at += 1;
    let mut names = Vec::new();
    for _ in 0..word(&mut at)? {
        word(&mut at)?;
        let length = word(&mut at)? as usize;
        names.push(String::from_utf8_lossy(data.get(at..at + length)?).into_owned());
        at += length;
    }
    let mut parts = Vec::new();
    // The trailer is 12 bytes: no part is that short.
    while data.len().saturating_sub(at) > 12 {
        let (albedo, normal) = (word(&mut at)? as usize, word(&mut at)? as usize);
        let count = word(&mut at)? as usize;
        let indices: Vec<u16> =
            data.get(at..at + count * 2)?.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        at += count * 2;
        let count = word(&mut at)? as usize;
        let floats = |at: usize, n: usize| -> Option<Vec<f32>> {
            data.get(at..at + n * 4)
                .map(|b| b.chunks_exact(4).map(|f| f32::from_le_bytes([f[0], f[1], f[2], f[3]])).collect())
        };
        let mut vertices = Vec::with_capacity(count);
        let mut normals = Vec::with_capacity(count);
        for i in 0..count {
            let v = floats(at + i * 44, 11)?;
            vertices.push(([v[0], v[1], v[2]], [v[6], v[7]]));
            normals.push([v[3], v[4], v[5]]);
        }
        at += count * 44;
        if albedo >= names.len() || normal >= names.len() || !indices.len().is_multiple_of(3) {
            return None;
        }
        if indices.iter().any(|&i| i as usize >= vertices.len()) {
            return None;
        }
        parts.push(Part { albedo, normal, indices, vertices, normals });
    }
    Some(TreeMesh { textures: names, parts })
}

/// The cards and model of the tree in the `.bin` file at `path`: its first (most detailed) LOD.
pub fn prototype(path: &Path) -> Result<Prototype, String> {
    let mut zip =
        zip::ZipArchive::new(std::fs::File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        files.insert(file.name().map_err(|e| e.to_string())?.to_lowercase(), bytes);
    }
    let ini = String::from_utf8_lossy(files.get("tree.ini").ok_or("no tree.ini")?).into_owned();
    let sections = rbr_formats::ini::parse(&ini).map_err(|e| e.to_string())?;
    let value = |section: &str, key: &str| {
        sections.iter().find(|s| s.name.eq_ignore_ascii_case(section)).and_then(|s| s.get(key)).map(str::trim)
    };
    let number = |key: &str| value("BASIC", key).and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0.);
    let (width, height) = number("WIDTH").zip(number("HEIGHT")).ok_or("tree.ini has no WIDTH and HEIGHT")?;
    let model = value("LOD_0", "MODEL").ok_or("tree.ini has no LOD_0 MODEL")?;
    let mesh =
        files.get(&model.to_lowercase()).and_then(|d| parse_mesh(d)).ok_or_else(|| format!("unreadable {model}"))?;
    // `BRIGHTNESS` is the lighting's gain on the albedo as `ksDiffuse` is a material's (0.2 to 0.3 for most; Roure's oak
    // has 0.95 for a leaf albedo of 0.07). The pictures are lit by ReRBR as an ordinary texture is: relative to 0.3.
    let brightness =
        (value("SHADING", "BRIGHTNESS").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.3) / 0.3).clamp(0.5, 4.);
    let image = |name: &String| files.get(&name.to_lowercase()).and_then(|b| textures::decode(b));
    let parts: Vec<_> = mesh
        .parts
        .iter()
        .map(|p| SourcePart {
            positions: p.vertices.iter().map(|v| v.0).collect(),
            normals: p.normals.clone(),
            uvs: p.vertices.iter().map(|v| v.1).collect(),
            indices: p.indices.clone(),
            albedo: image(&mesh.textures[p.albedo]),
            cut: image(&mesh.textures[p.normal]),
        })
        .collect();
    shared::prototype(&parts, width, height, brightness).ok_or_else(|| format!("{model} has no extent"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_takes_configured_ranges_and_explicit_sizes() {
        let text = "configure: size variance = 1.5, 0.8\t;\nconfigure: angle variance = 0, 90\n\n\
                    tree: a.bin; pos=1, 2, 3; \ntree:b.bin;4,5,6;size=3.5;width=0.5\ntree: c.bin; no position\n";
        let trees = parse_list(text);
        assert_eq!(trees.len(), 2);
        assert_eq!((trees[0].bin.as_str(), trees[0].position), ("a.bin", [1., 2., 3.]));
        assert!((0.8..=1.5).contains(&trees[0].size));
        assert!((0. ..=std::f64::consts::FRAC_PI_2).contains(&trees[0].angle));
        assert_eq!((trees[1].size, trees[1].width, trees[1].position), (3.5, 0.5, [4., 5., 6.]));
        assert_eq!(parse_list(text), trees.to_vec(), "the same on every run");
    }

    fn mesh_bytes(vertices: &[([f32; 3], [f32; 2])], indices: &[u16]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(1u32.to_le_bytes());
        out.push(1);
        out.extend(2u32.to_le_bytes());
        for name in ["a.png", "n.png"] {
            out.extend(0u32.to_le_bytes());
            out.extend((name.len() as u32).to_le_bytes());
            out.extend(name.as_bytes());
        }
        out.extend([0u32, 1, indices.len() as u32].iter().flat_map(|w| w.to_le_bytes()));
        out.extend(indices.iter().flat_map(|i| i.to_le_bytes()));
        out.extend((vertices.len() as u32).to_le_bytes());
        for (p, uv) in vertices {
            let v = [p[0], p[1], p[2], 0., 1., 0., uv[0], uv[1], 0., 0., 0.];
            out.extend(v.iter().flat_map(|f| f.to_le_bytes()));
        }
        out.extend([0u8; 12]);
        out
    }

    #[test]
    fn a_mesh_reads() {
        // A quad in the x-y plane over the left half of the box.
        let quad =
            [([-1., 0., 0.], [0., 1.]), ([0., 0., 0.], [1., 1.]), ([0., 1., 0.], [1., 0.]), ([-1., 1., 0.], [0., 0.])];
        let bytes = mesh_bytes(&quad, &[0, 1, 2, 0, 2, 3]);
        let mesh = parse_mesh(&bytes).unwrap();
        assert_eq!((mesh.textures.len(), mesh.parts.len(), mesh.parts[0].vertices.len()), (2, 1, 4));
        assert!(parse_mesh(&bytes[..bytes.len() - 20]).is_none());
    }
}
