//! Library models (glTF or GLB, the props library's `props-index.json`) as stage meshes and colliders.
//!
//! Frame. A model is read from its glTF scene (node transforms applied, [`rbr_btb_writer::gltf::Gltf::scene`]), scaled by the
//! index's `unit` (metres per model unit) and turned into the *prop frame*: `x` to the model's own right, `y` forward
//! (the way its front faces), `z` up, metres, the box's centre at `x = y = 0` and its lowest point at `z = 0`.
//! glTF has +Y up and the front of an asset towards +Z, so the model's right is -X: prop `(x, y, z)` = glTF
//! `(-x, z, y)`, a proper rotation (no mirroring, the winding stays).
//!
//! Placement. `yaw` is the compass heading the front faces, degrees clockwise from north: at 0 the front looks north
//! (+n) and the model's right is east (+e); at 90 the front looks east and its right is south. The foot rests on the
//! mean ground under its box (corners and centre), a few centimetres sunk ([`SINK`]), so on a slope a car's high side wheels
//! are partly buried and its low side hover by as much.
//!
//! Textures. A material with a colour map keeps it (its `baseColorFactor` multiplied in, alpha kept only for `MASK` and
//! `BLEND`), capped at 1024 texels. A material with only a `baseColorFactor` and a model with `COLOR_0` get a palette:
//! one texel cell per distinct (triangle) colour in a small per-model texture, the triangles unshared, so the stage
//! writer sees a plain textured mesh. Vertex colours are ignored where a colour map exists (rock AO).
//!
//! Nothing is decimated here: the library's index points at the `lo/` copies where Poly Haven's originals are heavy.
use rbr_btb_writer::assembly::{mesh, Builder};
use rbr_btb_writer::bank::TextureZip;
use rbr_btb_writer::geometry::{Triangle, SCENERY_CELL};
use rbr_btb_writer::gltf::{Gltf, ScenePrimitive};
use rbr_btb_writer::materials;
use rbr_btb_writer::objects::Objects;
use rbr_image::Image;
use rbr_stage_edits::Index;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Textures are capped at this many texels a side.
pub const TEXTURE_CAP: u32 = 1024;
/// A model's collider stands only within this many metres of the driveline (as the props').
pub const COLLIDE_REACH: f64 = crate::lines::COLLIDE_REACH;
/// Palette texels a colour cell is wide: a colour survives bilinear sampling at its centre.
const CELL: u32 = 4;
/// Most colour cells of a palette (the colours are merged coarser beyond it).
const CELLS: usize = 256;
/// Metres within which a placed model is drawn.
pub const DRAW_REACH: f64 = 400.;

/// One draw of a model: a texture and the triangles that use it, in the prop frame.
#[derive(Debug, Clone)]
pub struct Part {
    pub texture: Image,
    /// The texture's alpha cuts the shape out.
    pub alpha: bool,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// A model in the prop frame (see the module docs).
#[derive(Debug, Clone)]
pub struct Baked {
    pub parts: Vec<Part>,
    /// Width across the front, depth along it, height, metres, at `scale` 1.
    pub size: [f64; 3],
}

impl Baked {
    pub fn triangles(&self) -> usize {
        self.parts.iter().map(|p| p.indices.len() / 3).sum()
    }
}

fn srgb(linear: f32) -> u8 {
    let c = linear.clamp(0., 1.);
    let v = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1. / 2.4) - 0.055 };
    (v * 255. + 0.5) as u8
}

/// `image` halved until it fits [`TEXTURE_CAP`].
fn capped(mut image: Image) -> Image {
    while image.0.max(image.1) > TEXTURE_CAP {
        image = rbr_image::half(image.0, image.1, &image.2);
    }
    image
}

/// A prop-frame vector of a glTF one.
fn frame(v: [f32; 3]) -> [f32; 3] {
    [-v[0], v[2], v[1]]
}

/// The file `path` as a baked model, its units scaled by `unit` to metres.
pub fn bake(path: &Path, unit: f64) -> Result<Baked, String> {
    let gltf = Gltf::open(path)?;
    let scene = gltf.scene()?;
    let unit = unit as f32;
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    let prims: Vec<(&ScenePrimitive, Vec<[f32; 3]>)> = scene
        .iter()
        .filter(|p| !p.indices.is_empty())
        .map(|p| {
            let v: Vec<[f32; 3]> = p.positions.iter().map(|&q| frame(q).map(|c| c * unit)).collect();
            for q in &v {
                for k in 0..3 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
            (p, v)
        })
        .collect();
    if prims.is_empty() || lo.iter().chain(&hi).any(|v| !v.is_finite()) {
        return Err("no triangles".into());
    }
    let shift = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2., lo[2]];
    // Textured materials keep their map, one part each; the rest share one palette part.
    let mut textured: BTreeMap<usize, Part> = BTreeMap::new();
    let mut flat = Flat::default();
    for (p, positions) in &prims {
        let positions: Vec<[f32; 3]> =
            positions.iter().map(|q| [q[0] - shift[0], q[1] - shift[1], q[2] - shift[2]]).collect();
        let normals: Vec<[f32; 3]> = p.normals.iter().map(|&n| frame(n)).collect();
        let material = p.material.and_then(|m| gltf.materials.get(m).map(|mat| (m, mat)));
        match material {
            Some((m, mat)) if mat.albedo.is_some() => {
                let part = textured.entry(m).or_insert_with(|| {
                    let (w, h, mut rgba) = capped(mat.albedo.clone().unwrap());
                    let alpha = mat.masked && rgba.chunks_exact(4).any(|t| t[3] < 250);
                    for t in rgba.chunks_exact_mut(4) {
                        (0..3).for_each(|k| t[k] = (f32::from(t[k]) * mat.factor[k]).min(255.) as u8);
                        t[3] = if alpha { (f32::from(t[3]) * mat.factor[3]) as u8 } else { 255 };
                    }
                    Part {
                        texture: (w, h, rgba),
                        alpha,
                        positions: vec![],
                        normals: vec![],
                        uvs: vec![],
                        indices: vec![],
                    }
                });
                let base = part.positions.len() as u32;
                part.positions.extend(&positions);
                part.normals.extend(&normals);
                part.uvs.extend(&p.uvs);
                part.indices.extend(p.indices.iter().map(|i| i + base));
            }
            other => {
                let factor = other.map_or([1.; 4], |(_, m)| m.factor);
                for t in p.indices.chunks_exact(3) {
                    let c = |k: usize| -> f32 {
                        if p.colours.is_empty() {
                            1.
                        } else {
                            t.iter().map(|&i| p.colours[i as usize][k]).sum::<f32>() / 3.
                        }
                    };
                    let colour = [0, 1, 2].map(|k| srgb(factor[k] * c(k)));
                    flat.triangle(colour, t.iter().map(|&i| (positions[i as usize], normals[i as usize])));
                }
            }
        }
    }
    let mut parts: Vec<Part> = textured.into_values().collect();
    parts.extend(flat.finish());
    let size = [0, 1, 2].map(|k| f64::from(hi[k] - lo[k]));
    Ok(Baked { parts, size })
}

/// Colour-only triangles gathered for a palette.
#[derive(Default)]
struct Flat {
    colours: Vec<[u8; 3]>,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
}

impl Flat {
    fn triangle(&mut self, colour: [u8; 3], corners: impl Iterator<Item = ([f32; 3], [f32; 3])>) {
        self.colours.push(colour);
        for (p, n) in corners {
            self.positions.push(p);
            self.normals.push(n);
        }
    }

    fn finish(self) -> Option<Part> {
        if self.colours.is_empty() {
            return None;
        }
        // The finest quantisation that leaves at most CELLS colours.
        let mut step = 1u32;
        let (cells, of) = loop {
            let mut cells: Vec<[u8; 3]> = Vec::new();
            let mut of = HashMap::<[u8; 3], usize>::new();
            let mut ids = Vec::with_capacity(self.colours.len());
            for c in &self.colours {
                let q = c.map(|v| ((u32::from(v) / step * step + step / 2).min(255)) as u8);
                let key = if step == 1 { *c } else { q };
                let id = *of.entry(key).or_insert_with(|| {
                    cells.push(key);
                    cells.len() - 1
                });
                ids.push(id);
            }
            if cells.len() <= CELLS {
                break (cells, ids);
            }
            step *= 2;
        };
        let width = cells.len() as u32 * CELL;
        let mut rgba = Vec::with_capacity((width * CELL * 4) as usize);
        for _ in 0..CELL {
            for c in &cells {
                for _ in 0..CELL {
                    rgba.extend([c[0], c[1], c[2], 255]);
                }
            }
        }
        let uvs = of
            .iter()
            .flat_map(|&id| {
                let u = (id as u32 * CELL + CELL / 2) as f32 / width as f32;
                [[u, 0.5]; 3]
            })
            .collect();
        let n = self.positions.len() as u32;
        Some(Part {
            texture: (width, CELL, rgba),
            alpha: false,
            positions: self.positions,
            normals: self.normals,
            uvs,
            indices: (0..n).collect(),
        })
    }
}

/// The library: the index and the models baked from it so far.
pub struct Models {
    index: Index,
    folder: PathBuf,
    baked: std::cell::RefCell<HashMap<String, Result<std::rc::Rc<Baked>, String>>>,
}

impl Models {
    /// Reads the index file at `path` (a library's `props-index.json`). A symlinked index (a pack mirroring the library
    /// links it beside itself) resolves its models from the library it points into.
    pub fn open(path: &Path) -> Result<Self, String> {
        let index = Index::load(path)?;
        let path = match path.is_symlink() {
            true => std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?,
            false => path.to_owned(),
        };
        Ok(Self::new(index, &path))
    }

    pub fn new(index: Index, index_path: &Path) -> Self {
        Self { index, folder: index_path.parent().unwrap_or(Path::new(".")).to_owned(), baked: Default::default() }
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    /// The model `id` baked at its index `unit` (once; a failure is remembered too).
    pub fn get(&self, id: &str) -> Result<std::rc::Rc<Baked>, String> {
        if let Some(done) = self.baked.borrow().get(id) {
            return done.clone();
        }
        let result = self
            .index
            .get(id)
            .ok_or_else(|| format!("{id}: not in the props index"))
            .and_then(|m| bake(&self.folder.join(&m.path), m.unit).map_err(|e| format!("{id}: {e}")))
            .map(std::rc::Rc::new);
        self.baked.borrow_mut().insert(id.to_owned(), result.clone());
        result
    }
}

/// One model to place: `yaw` degrees clockwise from north (where its front faces), `scale` over the index's size,
/// `lift` metres above its footing (a bale on the row below), `collides` false where the caller gives its own collider.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub id: String,
    pub e: f64,
    pub n: f64,
    pub yaw: f64,
    pub scale: f64,
    pub lift: f64,
    pub collides: bool,
}

impl Placed {
    /// On its footing, colliding as its index entry says.
    pub fn new(id: &str, e: f64, n: f64, yaw: f64, scale: f64) -> Placed {
        Placed { id: id.to_owned(), e, n, yaw, scale, lift: 0., collides: true }
    }
}

/// What the models stand on, as for [`crate::props::Context`].
pub struct Context<'a> {
    pub ground: &'a dyn Fn(f64, f64) -> Option<f64>,
    /// Metres outside the paved strip (negative on it).
    pub clear: &'a dyn Fn(f64, f64) -> f64,
    /// Metres to the driveline.
    pub reach: &'a dyn Fn(f64, f64) -> f64,
    /// The collision surface id.
    pub wall: u32,
}

/// The triangles that share a texture, in the stage's frame.
#[derive(Clone, Debug)]
pub struct Piece {
    /// `<model id>#<part>`: the same for every instance.
    pub key: String,
    pub texture: Image,
    pub alpha: bool,
    pub triangles: Vec<Triangle>,
}

/// A used model's credit for `tm-build.json`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Credit {
    pub id: String,
    pub licence: String,
    pub credit: String,
    pub url: String,
}

#[derive(Default)]
pub struct Drawn {
    pub pieces: Vec<Piece>,
    pub collision: Vec<Triangle>,
    pub credits: Vec<Credit>,
    /// Models drawn.
    pub placed: usize,
    /// `(id, why)` of what was left out.
    pub skipped: Vec<(String, String)>,
}

impl Drawn {
    pub fn triangles(&self) -> usize {
        self.pieces.iter().map(|p| p.triangles.len()).sum()
    }
}

/// The shared seating rule ([`rbr_stage_edits::seating`]): the editor's preview and this bake stand a model the
/// same way.
pub use rbr_stage_edits::seating::{axes, corners, footing, SINK};

fn unit_vector(v: [f64; 3]) -> [f64; 3] {
    let l = v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
    v.map(|x| x / l)
}

/// A triangle of `corners`, wound so its face looks along `outward`.
pub(crate) fn facing(corners: [[f64; 3]; 3], outward: [f64; 3], material: Option<u32>) -> Triangle {
    let [a, b, c] = corners;
    let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let flip = n[0] * outward[0] + n[1] * outward[1] + n[2] * outward[2] < 0.;
    let pos = if flip { [a, c, b] } else { [a, b, c] };
    let normal = unit_vector(outward).map(|x| x as f32);
    Triangle { pos, uv: [[0.; 2]; 3], normal: [normal; 3], material }
}

/// The collider: the model's box (`size` times `scale`) from its foot up, as a closed prism.
fn collider(out: &mut Vec<Triangle>, ring: [[f64; 2]; 4], middle: [f64; 2], (z, height): (f64, f64), wall: u32) {
    let ([e, n], low, high) = (middle, z - 0.1, z + height);
    let at = |c: [f64; 2], h: f64| [c[0], c[1], h];
    for i in 0..4 {
        let j = (i + 1) % 4;
        let mid = [(ring[i][0] + ring[j][0]) / 2. - e, (ring[i][1] + ring[j][1]) / 2. - n, 0.];
        let (a, b, c, d) = (at(ring[i], low), at(ring[j], low), at(ring[j], high), at(ring[i], high));
        out.push(facing([a, b, c], mid, Some(wall)));
        out.push(facing([a, c, d], mid, Some(wall)));
    }
    let top = ring.map(|c| at(c, high));
    out.push(facing([top[0], top[1], top[2]], [0., 0., 1.], Some(wall)));
    out.push(facing([top[0], top[2], top[3]], [0., 0., 1.], Some(wall)));
}

/// `placed` models drawn and, within [`COLLIDE_REACH`] of the driveline and off the paved strip, given a box collider
/// (when the library says they collide). A model the library or the terrain cannot supply is left out and listed.
pub fn draw(models: &Models, placed: &[Placed], ctx: &Context) -> Drawn {
    let mut d = Drawn::default();
    let mut pieces: BTreeMap<String, Piece> = BTreeMap::new();
    let mut credits = std::collections::BTreeSet::new();
    for p in placed {
        let baked = match models.get(&p.id) {
            Ok(b) => b,
            Err(e) => {
                d.skipped.push((p.id.clone(), e));
                continue;
            }
        };
        let info = models.index().get(&p.id).expect("baked from the index").clone();
        let Some(z) = footing(baked.size, p.e, p.n, p.yaw, p.scale, ctx.ground).map(|z| z + p.lift) else {
            d.skipped.push((p.id.clone(), format!("no terrain at {:.0}, {:.0}", p.e, p.n)));
            continue;
        };
        let (r, f) = axes(p.yaw);
        let to_world = |v: [f32; 3]| {
            let (x, y) = (f64::from(v[0]) * p.scale, f64::from(v[1]) * p.scale);
            [p.e + r[0] * x + f[0] * y, p.n + r[1] * x + f[1] * y, z + f64::from(v[2]) * p.scale]
        };
        let turn = |v: [f32; 3]| {
            let (x, y) = (f64::from(v[0]), f64::from(v[1]));
            [(r[0] * x + f[0] * y) as f32, (r[1] * x + f[1] * y) as f32, v[2]]
        };
        for (k, part) in baked.parts.iter().enumerate() {
            let piece = pieces.entry(format!("{}#{k}", p.id)).or_insert_with(|| Piece {
                key: format!("{}#{k}", p.id),
                texture: part.texture.clone(),
                alpha: part.alpha,
                triangles: Vec::new(),
            });
            for t in part.indices.chunks_exact(3) {
                let i = |k: usize| t[k] as usize;
                piece.triangles.push(Triangle {
                    pos: [0, 1, 2].map(|k| to_world(part.positions[i(k)])),
                    uv: [0, 1, 2].map(|k| part.uvs[i(k)]),
                    normal: [0, 1, 2].map(|k| turn(part.normals[i(k)])),
                    material: None,
                });
            }
        }
        let ring = corners(baked.size, p.e, p.n, p.yaw, p.scale);
        if info.collides
            && p.collides
            && (ctx.reach)(p.e, p.n) <= COLLIDE_REACH
            && ring.iter().all(|c| (ctx.clear)(c[0], c[1]) >= 0.)
        {
            collider(&mut d.collision, ring, [p.e, p.n], (z, baked.size[2] * p.scale), ctx.wall);
        }
        credits.insert(Credit { id: info.id, licence: info.licence, credit: info.credit, url: info.url });
        d.placed += 1;
    }
    d.pieces = pieces.into_values().collect();
    d.credits = credits.into_iter().collect();
    d
}

/// Multiplies the textures' colour of the pieces of model `id` (every instance shares them) by `tint`, alpha kept;
/// whether any piece is that model's.
pub fn tint(pieces: &mut [Piece], id: &str, tint: [f64; 3]) -> bool {
    let prefix = format!("{id}#");
    let mut any = false;
    for piece in pieces.iter_mut().filter(|p| p.key.starts_with(&prefix)) {
        for t in piece.texture.2.chunks_exact_mut(4) {
            for k in 0..3 {
                t[k] = (f64::from(t[k]) * tint[k]).round().clamp(0., 255.) as u8;
            }
        }
        any = true;
    }
    any
}

/// The texture of `piece` as a DXT `.dds` with mips (a palette's cells are one 4x4 block each, so they stay exact). The
/// bank props' (`bank-` keys) are dark and smooth: DXT1's 5:6:5 endpoints (steps of 8, 4 and 8 levels) tint them teal and
/// maroon, so they are BC7.
fn dds(piece: &Piece) -> Vec<u8> {
    let (w, h, rgba) = piece.texture.clone();
    if piece.key.starts_with("bank-") {
        return rbr_image::encode_bc7(piece.alpha, w, h, rgba);
    }
    rbr_image::encode(piece.alpha, w, h, rgba)
}

/// Writes the pieces as meshes, one per scenery cell and texture; the triangles written. `names` lists the stage's
/// materials, `sections` is `materials.ini`.
pub fn write(
    pieces: &[Piece],
    origin: [f64; 2],
    objects: &mut Objects,
    bank: &mut TextureZip,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<usize, String> {
    let mut written = 0;
    for piece in pieces.iter().filter(|p| !p.triangles.is_empty()) {
        let file = bank.put(dds(piece), "dds")?;
        let name = format!("tm\\pm_{}{}", file.trim_end_matches(".dds"), if piece.alpha { "a" } else { "" });
        if !names.contains(&name) {
            materials::section(sections, &name, &file, piece.alpha);
            names.push(name.clone());
        }
        let mut cells = BTreeMap::<(i64, i64), Builder>::new();
        for t in &piece.triangles {
            let cell =
                |k: usize| (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - origin[k]) / SCENERY_CELL).floor() as i64;
            cells.entry((cell(0), cell(1))).or_default().add(t, None, origin, true);
        }
        let entries = format!("LODIn=0\nLODOut={DRAW_REACH}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\n");
        for builder in cells.values() {
            mesh(objects, builder, &name, "identity", &entries)?;
            written += builder.triangles.len();
        }
    }
    Ok(written)
}

/// The props index: `explicit` (`--props-index`), else `$RBR_PROPS_INDEX`, else `props-index.json` in the parent of
/// `--tree-models`.
pub fn index_path(explicit: Option<&Path>, tree_models: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return Ok(path.to_owned());
    }
    match std::env::var_os("RBR_PROPS_INDEX") {
        Some(path) => Ok(PathBuf::from(path)),
        None => tree_models.and_then(Path::parent).map(|p| p.join("props-index.json")).ok_or_else(|| {
            "library model props need --props-index FILE, RBR_PROPS_INDEX or --tree-models DIR (DIR/../props-index.json)"
                .to_owned()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_btb_writer::gltf::tests::{temp_dir, triangle_glb};
    use rbr_stage_edits::Model;

    /// A triangle: base along glTF x (-1 to 1) at z = 0, apex at (0, 1, 2): the front is +Z, the right -X.
    const ARROW: [[f32; 3]; 3] = [[-1., 0., 0.], [1., 0., 0.], [0., 1., 2.]];

    fn library(dir: &Path, colours: Option<[[f32; 4]; 3]>, material: &str, collides: bool, unit: f64) -> Models {
        std::fs::write(dir.join("arrow.glb"), triangle_glb(ARROW, colours, material, r#"[{"mesh":0}]"#)).unwrap();
        let model = Model {
            id: "t/arrow".into(),
            name: "Arrow".into(),
            category: "misc".into(),
            path: "arrow.glb".into(),
            unit,
            size: [0.; 3],
            collides,
            licence: "CC0 1.0".into(),
            credit: "Test".into(),
            url: String::new(),
        };
        Models::new(
            Index { version: rbr_stage_edits::INDEX_VERSION, models: vec![model] },
            &dir.join("props-index.json"),
        )
    }

    fn at(e: f64, n: f64, yaw: f64) -> Placed {
        Placed::new("t/arrow", e, n, yaw, 1.)
    }

    fn flat_context<'a>(
        clear: &'a dyn Fn(f64, f64) -> f64,
        ground: &'a dyn Fn(f64, f64) -> Option<f64>,
    ) -> Context<'a> {
        Context { ground, clear, reach: &|_, _| 3., wall: 7 }
    }

    /// The apex (the front, 1 m up) and the base's first corner (the model's right, 1 m back).
    fn apex_and_right(d: &Drawn) -> ([f64; 3], [f64; 3]) {
        let t = &d.pieces[0].triangles[0];
        (t.pos[2], t.pos[0])
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_index_finds_the_models_in_the_library_it_points_into() {
        let dir = temp_dir("linked");
        let models = library(&dir, None, "{}", true, 1.);
        std::fs::write(dir.join("props-index.json"), serde_json::to_string(models.index()).unwrap()).unwrap();
        let pack = dir.join("pack");
        std::fs::create_dir(&pack).unwrap();
        std::os::unix::fs::symlink(dir.join("props-index.json"), pack.join("props-index.json")).unwrap();
        // Through the link the model is baked from the library's folder, not the pack's (which has no arrow.glb).
        assert!(Models::open(&pack.join("props-index.json")).unwrap().get("t/arrow").is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_front_faces_the_yaw_clockwise_from_north_and_the_right_is_its_right_hand() {
        let dir = temp_dir("yaw");
        let models = library(&dir, None, "{}", true, 1.);
        let (clear, ground) = (|_: f64, _: f64| 5., |_: f64, _: f64| Some(50.));
        let ctx = flat_context(&clear, &ground);
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-6);
        let size = models.get("t/arrow").unwrap().size;
        assert_eq!(size, [2., 2., 1.]);
        for (yaw, front, right) in [
            (0., [100., 201.], [101., 199.]),
            (90., [101., 200.], [99., 199.]),
            (180., [100., 199.], [99., 201.]),
            (270., [99., 200.], [101., 201.]),
        ] {
            let d = draw(&models, &[at(100., 200., yaw)], &ctx);
            let (apex, base) = apex_and_right(&d);
            // The apex is 1 m ahead of the box's middle and 1 m up; the base corner 1 m behind and to the right.
            assert!(near(apex, [front[0], front[1], 51. - SINK]), "yaw {yaw}: {apex:?}");
            assert!(near(base, [right[0], right[1], 50. - SINK]), "yaw {yaw}: {base:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_foot_rests_on_the_mean_ground_and_the_box_collides_only_off_the_paved_strip() {
        let dir = temp_dir("collide");
        let models = library(&dir, None, "{}", true, 1.);
        let slope = |e: f64, _: f64| Some(50. + 0.1 * (e - 100.));
        let off = |_: f64, _: f64| 5.;
        let d = draw(&models, &[at(100., 200., 0.)], &flat_context(&off, &slope));
        // Corners lie at e = 99 and 101, the ground 49.9 and 50.1: the mean 50, less the sink.
        assert!((d.pieces[0].triangles[0].pos[0][2] - (50. - SINK)).abs() < 1e-9);
        // 10 collision triangles of a closed prism (four sides, a top), all on the wall surface, 1 m high and 0.1 below the foot.
        assert_eq!(d.collision.len(), 10);
        assert!(d.collision.iter().all(|t| t.material == Some(7)));
        let top = d.collision.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MIN, f64::max);
        assert!((top - (51. - SINK)).abs() < 1e-9);
        // Half the box on the paved strip: drawn, no collision. Far from the road: the same.
        let half = |e: f64, _: f64| e - 100.;
        let d = draw(&models, &[at(100., 200., 0.)], &flat_context(&half, &slope));
        assert!(d.collision.is_empty() && d.placed == 1);
        let mut far = flat_context(&off, &slope);
        far.reach = &|_, _| 40.;
        assert!(draw(&models, &[at(100., 200., 0.)], &far).collision.is_empty());
        // No terrain: left out and listed.
        let none = |_: f64, _: f64| None;
        let d = draw(&models, &[at(100., 200., 0.)], &flat_context(&off, &none));
        assert!(d.placed == 0 && d.skipped.len() == 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_colour_only_material_with_vertex_colours_becomes_a_palette_and_the_unit_scales() {
        let dir = temp_dir("palette");
        let colours = [[1., 0., 0., 1.], [1., 0., 0., 1.], [1., 0., 0., 1.]];
        let material = r#"{"pbrMetallicRoughness":{"baseColorFactor":[0.5,1,1,1]}}"#;
        let models = library(&dir, Some(colours), material, true, 2.);
        let baked = models.get("t/arrow").unwrap();
        assert_eq!(baked.size, [4., 4., 2.]);
        assert_eq!(baked.parts.len(), 1);
        let part = &baked.parts[0];
        // One colour: one cell of 4 x 4 texels, linear 0.5 x 1 = 0.5 is sRGB 188, red 1 x 0 = 0.
        assert_eq!((part.texture.0, part.texture.1), (4, 4));
        assert_eq!(part.texture.2[..4], [188, 0, 0, 255]);
        assert!(part.uvs.iter().all(|uv| uv[0] > 0. && uv[0] < 1.));
        assert_eq!(baked.triangles(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_tint_multiplies_the_colour_of_its_models_pieces_only() {
        let piece = |key: &str| Piece {
            key: key.into(),
            texture: (1, 1, vec![200, 100, 40, 128]),
            alpha: true,
            triangles: Vec::new(),
        };
        let mut pieces = vec![piece("t/logs#0"), piece("t/logs#1"), piece("t/logs_big#0")];
        assert!(tint(&mut pieces, "t/logs", [0.5, 1.5, 2.]));
        assert_eq!(pieces[0].texture.2, [100, 150, 80, 128]);
        assert_eq!(pieces[1].texture.2, pieces[0].texture.2);
        assert_eq!(pieces[2].texture.2, [200, 100, 40, 128]);
        assert!(!tint(&mut pieces, "t/bench", [0.5; 3]));
    }

    #[test]
    fn an_unknown_model_is_listed_not_drawn() {
        let dir = temp_dir("unknown");
        let models = library(&dir, None, "{}", true, 1.);
        let (clear, ground) = (|_: f64, _: f64| 5., |_: f64, _: f64| Some(50.));
        let ghost = Placed { id: "t/ghost".into(), ..at(0., 0., 0.) };
        let d = draw(&models, &[ghost, at(0., 0., 0.)], &flat_context(&clear, &ground));
        assert_eq!((d.placed, d.skipped.len(), d.credits.len()), (1, 1, 1));
        assert!(d.skipped[0].1.contains("not in the props index"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
