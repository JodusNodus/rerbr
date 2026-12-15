//! The car model writer the converters of other games' cars share (`rbr-dirt-rally`, `rbr-ac-cars`): pieces of a
//! mesh with their materials, written over a template car's model and ini (`Cars/<name>/<name>.sgc`, `.ini`,
//! `_shaders.ini`). The template keeps its collision hulls, helper nodes, points, cameras and shader settings.
use rbr_formats::sgc;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The smallest and largest of each coordinate of `points` (`MAX` and `MIN` for none).
pub fn bounds<const N: usize>(points: &[[f32; N]]) -> ([f32; N], [f32; N]) {
    points.iter().fold(([f32::MAX; N], [f32::MIN; N]), |(lo, hi), p| {
        (std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k])))
    })
}

/// `N` whitespace-separated numbers, nothing else.
pub fn numbers<const N: usize>(text: &str) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    let mut words = text.split_whitespace();
    for slot in &mut out {
        *slot = words.next()?.parse().ok()?;
    }
    words.next().is_none().then_some(out)
}

/// What a material draws as: the shader class, the material key (the faces of a key share its texture) and the texture
/// with its other maps.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub shader: &'static str,
    pub key: String,
    pub texture: Source,
    /// The texture's alpha is the faces' opacity (the glass, the lenses), not the specular.
    pub opacity: bool,
    /// The UVs' repeats (the carbon weave's `CarbonUVRepeat`).
    pub repeat: f32,
    pub maps: Maps,
    /// The interior material's DiRT constants ([`Finish`]): its faces are a material of their own on the key's texture.
    pub finish: Option<Finish>,
}

impl Style {
    pub fn new(shader: &'static str, key: impl Into<String>, texture: Source) -> Style {
        Style { shader, key: key.into(), texture, opacity: false, repeat: 1.0, maps: Maps::default(), finish: None }
    }

    /// The material its faces are: the key, with the finish's slug where it has one (`int_main_shiny_painted_metal`).
    pub fn material(&self) -> String {
        self.finish.as_ref().map_or_else(|| self.key.clone(), |finish| format!("{}_{}", self.key, finish.slug))
    }

    pub fn with_normal(self, normal: Source) -> Style {
        Style { maps: Maps { normal: Some(normal), ..self.maps }, ..self }
    }
}

/// An interior material's shading constants as the renderer's cabin reads them (the `Finish*` keys of the shaders file),
/// from DiRT's `interior.fx`, `interior_flock.fx` and `interior_carbon.fx`.
#[derive(Clone, Debug, PartialEq)]
pub struct Finish {
    /// The DiRT material id as a name part (`shiny_painted_metal`).
    pub slug: String,
    /// The interior's `plain`, `flock`, `carbon`; the exterior's `exterior` and `gated` (the lights' pod: the reflection
    /// follows the lit albedo). The renderer gives an interior kind the cabin's light, which the outside's copy of the
    /// cabin (`e_internal`) has not.
    pub kind: &'static str,
    /// `FresnelMin`, `FresnelMax`, `FresnelPower`.
    pub fresnel: [f32; 3],
    /// `EnvironmentColour` and the cube's blur (1 the soft cube); none without a `TICEnvironmentMap`.
    pub environment: Option<[f32; 4]>,
    /// `PhongPower`, `PhongScale`, `PhongColour`.
    pub phong: [f32; 5],
    /// The suede's `NoiseSize`.
    pub noise: Option<f32>,
    /// The exterior's gain on the face's specular before it saturates (`FinishSpecular`): DiRT's 2 times the reference the
    /// specular was written with. None for the interior (the reader takes 1).
    pub specular: Option<f32>,
    /// The carbon's `CarbonSpecularStrength`, `CarbonSpecularPower`, `CarbonFibreGlobalSpecularFalloffPower`.
    pub carbon: Option<[f32; 3]>,
}

impl Finish {
    /// The shaders file's keys, one line each.
    fn lines(&self) -> String {
        let list = |v: &[f32]| v.iter().map(f32::to_string).collect::<Vec<_>>().join(" ");
        let mut out = format!("Finish = {}\nFinishFresnel = {}\n", self.kind, list(&self.fresnel));
        if let Some(environment) = &self.environment {
            out += &format!("FinishEnvironment = {}\n", list(environment));
        }
        out += &format!("FinishPhong = {}\n", list(&self.phong));
        if let Some(gain) = self.specular {
            out += &format!("FinishSpecular = {gain}\n");
        }
        if let Some(noise) = self.noise {
            out += &format!("FinishNoise = {noise}\n");
        }
        if let Some(carbon) = &self.carbon {
            out += &format!("FinishCarbon = {}\n", list(carbon));
        }
        out
    }
}

/// A material's other maps, on its texture's own UVs (`car_maps`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Maps {
    pub normal: Option<Source>,
    /// The normal map's panels carry a damage crumple, which the car does not take undamaged (`car_maps::normal`).
    pub crumpled: bool,
    /// The normal slot holds a direction map instead (the carbon's `TCarbonVectorMap`, `car_maps::direction`).
    pub direction: bool,
    /// The map and channel of the baked occlusion, and how much of it the colour takes.
    pub occlusion: Option<(Source, usize, f32)>,
    /// The map and channel of the specular, and the specular of the finish that reflects in full.
    pub specular: Option<(Source, usize, f32)>,
    /// The backlight by night (the interior's `TEmissiveMap`: the dials' and lamps' `_on` maps), written as the texture's
    /// glow map (`<file>_glow.dds`, `rbr-render`'s car textures).
    pub emissive: Option<Source>,
    /// The grime on a windscreen's inside (`TDustMap`), laid over its texture (`car_maps::windscreen`).
    pub dust: Option<Source>,
}

/// Where a texture comes from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// A texture of the livery's main file, by its name (`cme_main.tga`).
    Livery(String),
    /// A texture of the livery's file for a tyre class (`tm`, `gr`, `sn`).
    LiveryClass(&'static str, String),
    /// A texture of the class's generic file (`car_gen_main_high`, `car_gen_tm_high`).
    Generic(&'static str, String),
    /// A texture of the car's interior file (`cars/interiors/models/cme/int_cme.pssg`).
    Interior(String),
    /// A working display's own texture, which the gauges make and write (`gauges::Display::texture`).
    Made,
}

impl Source {
    /// Whether a livery's file holds it (a skin's texture).
    pub fn of_livery(&self) -> bool {
        matches!(self, Source::Livery(_) | Source::LiveryClass(..))
    }

    /// The file a map is written as, once whatever reads it: `dr_<name>.dds`, with the file's class where the name is a
    /// class file's (`dr_cme_wheel_nm_tm.dds`, `dr_tread_nm_gr.dds`).
    pub fn file(&self) -> String {
        let (name, class) = match self {
            Source::Livery(name) | Source::Interior(name) => (name.as_str(), "main"),
            Source::LiveryClass(class, name) | Source::Generic(class, name) => (name.as_str(), *class),
            Source::Made => ("made", "main"),
        };
        let stem = stem(name);
        if class == "main" {
            format!("dr_{stem}.dds")
        } else {
            format!("dr_{stem}_{class}.dds")
        }
    }
}

/// A texture's name without its extension, in lower case (`int_405_main.TGA`: `int_405_main`).
pub fn stem(texture: &str) -> String {
    texture.rsplit_once('.').map_or(texture, |(stem, _)| stem).to_ascii_lowercase()
}

/// The file a material's texture is written as: `dr_<key>.dds`.
pub fn file(key: &str) -> String {
    format!("dr_{key}.dds")
}

/// A mesh of the output before it is written: vertices in the part's own space and the node's place.
pub struct Piece {
    pub name: String,
    /// The node's translation in the template's frame.
    pub at: [f32; 3],
    /// The node's axes in the template's frame (its columns), [`UPRIGHT`] for a part modelled in the car's.
    pub axes: [[f32; 3]; 3],
    pub faces: Vec<Face>,
}

impl Piece {
    /// A piece modelled in the car's frame.
    pub fn upright(name: impl Into<String>, faces: Vec<Face>) -> Piece {
        Piece { name: name.into(), at: [0.0; 3], axes: UPRIGHT, faces }
    }
}

/// The car's own axes.
pub const UPRIGHT: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The triangles of one shader class and material key.
#[derive(Clone)]
pub struct Face {
    pub shader: &'static str,
    pub material: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
}

/// DiRT's wheel suffixes and the RBR's, in the wheel order of the renderer.
pub const SIDES: [(&str, &str); 4] = [("fl", "lf"), ("fr", "rf"), ("bl", "lb"), ("br", "rb")];
/// A part's vertex limit: the triangle indices are 16 bits.
const MAX_VERTICES: usize = 60_000;
/// A lamp part's switch box and whether it is the lit part, by the names the renderer gives lamps (`e_light_lf_lit`:
/// `light_lf`, lit; `e_light_brake_lb`: `brake_lb`, unlit; a second set's or a pod's the side's: `e_light_rig_lf_lit`:
/// `light_lf`).
pub fn lamp(part: &str) -> Option<(String, bool)> {
    let rest = part.strip_prefix("e_light_")?;
    let (rest, lit) = rest.strip_suffix("_lit").map_or((rest, false), |rest| (rest, true));
    let rest = ["2_", "rig_"].iter().find_map(|set| rest.strip_prefix(set)).unwrap_or(rest);
    let named = rest.starts_with("brake_") || rest.starts_with("reverse_");
    Some((if named { rest.to_owned() } else { format!("light_{rest}") }, lit))
}

/// `faces` as pieces of at most `MAX_VERTICES` vertices each, named `name`, `name2`, ...
pub fn split(name: &str, mut faces: Vec<Face>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    while !faces.is_empty() {
        let mut take = Vec::new();
        let mut vertices = 0;
        while let Some(face) = faces.first() {
            if !take.is_empty() && vertices + face.positions.len() > MAX_VERTICES {
                break;
            }
            vertices += face.positions.len();
            take.push(faces.remove(0));
        }
        let name = if out.is_empty() { name.to_owned() } else { format!("{name}{}", out.len() + 1) };
        out.push(Piece::upright(name, take));
    }
    out
}

fn le_f32(out: &mut Vec<u8>, values: &[f32]) {
    out.extend(values.iter().flat_map(|v| v.to_le_bytes()));
}

fn cstr(out: &mut Vec<u8>, s: &str) {
    out.extend(s.as_bytes());
    out.push(0);
}

/// A kind-0 subtype-1 record body: node header, bounds, streams, triangles and faces, no morph lists.
fn mesh_body(piece: &Piece, id: i32, parent: i32) -> Result<Vec<u8>, String> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut faces: Vec<(&Face, u32, u32)> = Vec::new();
    for face in &piece.faces {
        let base = positions.len() as u32;
        let first = triangles.len() as u32;
        positions.extend(&face.positions);
        normals.extend(&face.normals);
        uv.extend(&face.uv);
        triangles.extend(face.triangles.iter().map(|t| t.map(|i| i + base)));
        faces.push((face, base, first));
    }
    if positions.len() > 65_535 {
        return Err(format!("{}: {} vertices", piece.name, positions.len()));
    }
    let (lo, hi) = bounds(&positions);
    let (centre, half): ([f32; 3], [f32; 3]) =
        (std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0), std::array::from_fn(|k| (hi[k] - lo[k]) / 2.0));

    let mut b = Vec::new();
    cstr(&mut b, &piece.name);
    b.extend(id.to_le_bytes());
    b.extend(parent.to_le_bytes());
    le_f32(&mut b, &[0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0]);
    let (a, t) = (piece.axes, piece.at);
    le_f32(
        &mut b,
        &[a[0][0], a[1][0], a[2][0], t[0], a[0][1], a[1][1], a[2][1], t[1], a[0][2], a[1][2], a[2][2], t[2]],
    );
    le_f32(&mut b, &centre);
    le_f32(&mut b, &half);
    b.extend((positions.len() as i32).to_le_bytes());
    b.extend(7u32.to_le_bytes());
    for (p, n) in positions.iter().zip(&normals) {
        le_f32(&mut b, p);
        le_f32(&mut b, n);
    }
    for t in &uv {
        le_f32(&mut b, t);
    }
    b.extend((triangles.len() as i32).to_le_bytes());
    for t in &triangles {
        b.extend(t.iter().flat_map(|&i| (i as u16).to_le_bytes()));
    }
    b.extend((faces.len() as i32).to_le_bytes());
    for (face, base, first) in faces {
        cstr(&mut b, &material_name(&face.material));
        let used = face.positions.len() as u32;
        for word in [face.triangles.len() as u32, base, used, first * 3] {
            b.extend(word.to_le_bytes());
        }
    }
    b.extend(0u32.to_le_bytes());
    Ok(b)
}

/// The material's name as the model and the ini write it.
pub fn material_name(key: &str) -> String {
    format!("dr::{key}")
}

fn record(out: &mut Vec<u8>, kind: u32, subtype: u32, body: &[u8]) {
    for word in [12, kind, subtype, 1, body.len() as u32] {
        out.extend(word.to_le_bytes());
    }
    out.extend(body);
}

/// The nodes the crew sits and reaches by: the seats, the shifter and the handbrake (`rbr-render`'s `characters/incar`).
const CREW: [&str; 6] = [
    "D_driver_use",
    "D_codriver_use",
    "D_hand R_gear",
    "D_hand R_gear p",
    "D_hand R_handbrake",
    "D_hand R_handbrake p",
];

/// A helper node's `body` with its place mirrored across the car's middle: the translation's x and the world matrix's.
fn mirrored(body: &[u8]) -> Option<Vec<u8>> {
    let name = body.iter().position(|&b| b == 0)?;
    // The name, the id and the parent, then 14 words of transform and the 3x4 world matrix, row by row.
    let transform = name + 1 + 8;
    let mut out = body.to_vec();
    for at in [transform, transform + 14 * 4 + 3 * 4] {
        let x = f32::from_le_bytes(out.get(at..at + 4)?.try_into().ok()?);
        out[at..at + 4].copy_from_slice(&(-x).to_le_bytes());
    }
    Some(out)
}

/// The template's records but its meshes, then ours. The crew's nodes follow the steering wheel to its side of the car.
pub fn sgc_file(template: &[u8], pieces: &[Piece]) -> Result<Vec<u8>, String> {
    let mut out = sgc::BANNER.to_vec();
    let elements = sgc::parse(template).map_err(|e| format!("template model: {e}"))?;
    let root = elements
        .iter()
        .find_map(|e| match e {
            sgc::Element::Node(n) if n.parent == -1 => Some(n.id),
            _ => None,
        })
        .ok_or("the template model has no root node")?;
    let seat = elements.iter().find_map(|e| match e {
        sgc::Element::Node(n) if n.name == "D_driver_use" => Some(n.world[0][3]),
        _ => None,
    });
    let hub = pieces.iter().find(|p| p.name == "i_steeringwheel").map(|p| p.at[0]);
    let flip = seat.zip(hub).is_some_and(|(seat, hub)| seat * hub < 0.0);
    for rec in sgc::records(template).map_err(|e| format!("template model: {e}"))? {
        if rec.kind == sgc::KIND_GEOMETRY {
            continue;
        }
        let named = |name: &str| rec.body.strip_prefix(name.as_bytes()).is_some_and(|rest| rest.first() == Some(&0));
        let crew = flip && rec.kind == sgc::KIND_HELPER && CREW.iter().any(|n| named(n));
        let body = if crew { mirrored(rec.body) } else { None };
        record(&mut out, rec.kind, rec.subtype, body.as_deref().unwrap_or(rec.body));
    }
    for (i, piece) in pieces.iter().enumerate() {
        record(&mut out, sgc::KIND_GEOMETRY, sgc::SUBTYPE_STATIC, &mesh_body(piece, 1000 + i as i32, root)?);
    }
    Ok(out)
}

/// The part sections of the output ini and, before them, the template's cameras, points and planes, the cameras
/// moved to `eyes` (the look keeps its direction and its length).
pub fn ini_file(template: &str, pieces: &[Piece], eyes: &BTreeMap<&str, [f32; 3]>) -> String {
    let mut out = String::new();
    let keep = |name: &str| ["cam_", "point_", "plane_"].iter().any(|p| name.to_ascii_lowercase().starts_with(p));
    let value = |section: &str, key: &str| {
        let mut inside = false;
        template.lines().find_map(|line| {
            let line = line.trim();
            match line.strip_prefix('[').and_then(|l| l.split(']').next()) {
                Some(name) => inside = name.eq_ignore_ascii_case(section),
                None if inside => {
                    let (k, v) = line.split_once('=')?;
                    return k.trim().eq_ignore_ascii_case(key).then(|| numbers::<3>(v)).flatten();
                }
                None => {}
            }
            None
        })
    };
    let (mut kept, mut section) = (false, String::new());
    for line in template.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(name) = line.trim().strip_prefix('[').and_then(|l| l.split(']').next()) {
            kept = keep(name);
            section = name.to_owned();
        }
        if !kept {
            continue;
        }
        let key = line.split_once('=').map(|(k, _)| k.trim().to_ascii_lowercase());
        let eye = eyes.iter().find(|(s, _)| s.eq_ignore_ascii_case(&section)).map(|(_, e)| *e);
        let moved = match (eye, key.as_deref()) {
            (Some(eye), Some("pos")) => Some(eye),
            (Some(eye), Some("target")) => value(&section, "Pos")
                .zip(value(&section, "Target"))
                .map(|(pos, target)| std::array::from_fn(|k| eye[k] + target[k] - pos[k])),
            _ => None,
        };
        match (moved, line.split_once('=')) {
            (Some(v), Some((k, _))) => out += &format!("{}= {:.6} {:.6} {:.6}\n", k, v[0], v[1], v[2]),
            _ => {
                out += line;
                out.push('\n');
            }
        }
    }
    for piece in pieces {
        out += &match lamp(&piece.name) {
            Some((switch, lit)) => {
                format!(
                    "\n[{}]\nSwitch = true\nSwitchBox = {switch}\nPredicate = {}\n",
                    piece.name,
                    ["off", "on"][lit as usize]
                )
            }
            None => format!("\n[{}]\nSwitch = false\nSwitchBox = light\nPredicate = NotUsed\n", piece.name),
        };
        for (i, face) in piece.faces.iter().enumerate() {
            out += &format!(
                "FaceBlock{i}_Shader = {}\nFaceBlock{i}_Material = {}\n",
                face.shader,
                material_name(&face.material)
            );
        }
    }
    out
}

/// The body's mud mask, on the body atlas's UVs (`car_dirt`).
pub const DIRT_FILE: &str = "dr_dirt.dds";

/// `<name>_shaders.ini`: every material by its key with its texture, and its normal map as the
/// `[<material>_bump_bitmap]` section the renderer's cars read (`rbr_formats::car_parts::bump_path`).
/// With `dirt`, the body's mud mask ([`DIRT_FILE`]) is the texture the renderer's `Dirt` friendly name finds.
pub fn shaders_file(name: &str, styles: &BTreeMap<String, &Style>, dirt: bool) -> String {
    let mut out = String::from(
        "[Default Material]\nAmbient=0.500000 0.500000 0.500000\nDiffuse=0.500000 0.500000 0.500000\n\
         Specular=0.500000 0.500000 0.500000\nShininess=0.000000\nShineStrenth=0.000000\nTransparency=0.000000\n\
         Requirements=0\nDiffuseChannel=false\nOpacityChannel=false\nReflectionChannel=false\n\
         BumpChannel=false\nSelfIllumunationChannel=false\nSpecularColorChannel=false\n\n[TSDefault]\n",
    );
    let normal = |style: &Style| style.maps.normal.as_ref().map(Source::file);
    let files: BTreeSet<String> = styles
        .values()
        .flat_map(|style| [Some(file(&style.key)), normal(style)])
        .chain([dirt.then(|| DIRT_FILE.to_owned())])
        .flatten()
        .collect();
    for f in &files {
        out += &format!("{f} = cars\\{name}\\textures\\{f}\n");
    }
    out += "\n[TextureSets]\nTextureSet0 = TSDefault\n\n[Textures]\n";
    for (i, f) in files.iter().enumerate() {
        out += &format!("Texture{i} = {f}\n");
    }
    if dirt {
        out +=
            &format!("\n[{DIRT_FILE}]\nCreateCopy = false\nFriendlyName = Dirt\nGlossMap = false\nNoMipMaps = false\n");
    }
    for (material, style) in styles {
        let m = material_name(material);
        let bitmap = |kind: &str, f: &str, mono: bool| {
            format!(
                "\n[{m}_{kind}_bitmap]\nFilename={f}\nAmount=1.000000\nAlphaAsMono={mono}\nAlphaAsRGB=false\n\
                 TileU=1.000000\nTileV=1.000000\nOffsetU=0.000000\nOffsetV=0.000000\nWrapU=3\nWrapV=3\n"
            )
        };
        out += &bitmap("diffuse", &file(&style.key), false);
        if style.opacity {
            out += &bitmap("opacity", &file(&style.key), true);
        }
        if let Some(normal) = normal(style) {
            out += &bitmap("bump", &normal, false);
        }
        out += &format!(
            "\n[{m}]\nAmbient=0.500000 0.500000 0.500000\nDiffuse=0.500000 0.500000 0.500000\n\
             Specular=0.900000 0.900000 0.900000\nShininess=0.100000\nShineStrength=0.300000\nTransparency=0.000000\n\
             Requirements=33808\nDiffuseChannel=true\nDiffuseType=Bitmap\nOpacityChannel={}\n{}\
             ReflectionChannel=false\nSelfIlluminationChannel=false\nBumpChannel={}\nSpecularColorChannel=false\n",
            style.opacity,
            if style.opacity { "OpacityType=Bitmap\n" } else { "" },
            style.maps.normal.is_some(),
        );
        if let Some(finish) = &style.finish {
            out += &finish.lines();
        }
    }
    out
}

/// A template's wheel nodes closer than this, m, are at one point: a class the model left stacked.
const STACKED: f32 = 0.2;

/// The template car's model and ini, and its wheels' hubs at rest.
pub struct Template {
    pub folder: PathBuf,
    pub name: String,
    pub sgc: Vec<u8>,
    pub ini: String,
    /// The wheels' hubs at rest in the order lf, rf, lb, rb.
    pub hubs: [[f32; 3]; 4],
}

impl Template {
    pub fn read(model: &Path) -> Result<Template, String> {
        let name = model.file_stem().and_then(|n| n.to_str()).ok_or("the template's model has no name")?.to_owned();
        let folder = model.parent().ok_or("the template's model has no folder")?;
        let read = |suffix: &str| {
            let path = folder.join(format!("{name}{suffix}"));
            fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
        };
        let sgc = read(".sgc")?;
        let model = sgc::parse(&sgc).map_err(|e| format!("template model: {e}"))?;
        let worlds = sgc::chained_worlds(&model);
        let hub = |class: &str, side: &str| {
            let name = format!("e_wheel_{class}_{side}");
            model.iter().find_map(|e| match e {
                sgc::Element::Mesh(m) if m.node.name == name => {
                    worlds.get(&m.node.id).map(|w| [w[0][3], w[1][3], w[2][3]])
                }
                _ => None,
            })
        };
        // Where the renderer draws the wheels at rest (`rbr-render`'s `car::wheels`): the first class whose four are
        // apart; RSF's Polo WRC 2016, i20s and others stack the tarmac ones at one point.
        let apart = |hubs: &[[f32; 3]; 4]| {
            (0..4).all(|i| {
                (i + 1..4).all(|j| (0..3).map(|a| (hubs[i][a] - hubs[j][a]).powi(2)).sum::<f32>() > STACKED.powi(2))
            })
        };
        let hubs = ["tarmac", "gravel", "snow"]
            .into_iter()
            .filter_map(|class| {
                let [lf, rf, lb, rb] = SIDES.map(|(_, side)| hub(class, side));
                Some([lf?, rf?, lb?, rb?])
            })
            .find(apart)
            .ok_or("the template has no four wheels apart (e_wheel_tarmac_lf ...)")?;
        let ini = String::from_utf8_lossy(&read(".ini")?).into_owned();
        Ok(Template { folder: folder.to_owned(), name, sgc, ini, hubs })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle(material: &str) -> Face {
        Face {
            shader: "CarPaint",
            material: material.to_owned(),
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uv: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            triangles: vec![[0, 1, 2]],
        }
    }

    #[test]
    fn a_written_mesh_reads_back_with_its_faces() {
        let piece = Piece {
            name: "e_body".into(),
            at: [0.5, 0.25, -1.0],
            axes: UPRIGHT,
            faces: vec![triangle("paint"), triangle("glass")],
        };
        let mut file = sgc::BANNER.to_vec();
        record(&mut file, sgc::KIND_GEOMETRY, sgc::SUBTYPE_STATIC, &mesh_body(&piece, 7, -1).unwrap());
        let elements = sgc::parse(&file).unwrap();
        let [sgc::Element::Mesh(mesh)] = elements.as_slice() else { panic!("one mesh") };
        assert_eq!(
            (mesh.node.name.as_str(), mesh.node.id, mesh.vertices.len(), mesh.triangles.len()),
            ("e_body", 7, 6, 2)
        );
        assert_eq!(mesh.node.world[1][3], 0.25);
        let faces: Vec<_> =
            mesh.faces.iter().map(|f| (f.name.as_str(), f.prim_count, f.min_vertex, f.start_index)).collect();
        assert_eq!(faces, [("dr::paint", 1, 0, 0), ("dr::glass", 1, 3, 3)]);
        assert_eq!(mesh.triangles[1], [3, 4, 5]);
    }

    #[test]
    fn a_helper_node_mirrors_across_the_middle() {
        let mut body = b"D_driver_use\0".to_vec();
        let words = [0.3, 0.1, -1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0]
            .into_iter()
            .chain([1.0, 0.0, 0.0, 0.3, 0.0, 1.0, 0.0, 0.1, 0.0, 0.0, 1.0, -1.0]);
        body.extend([98i32, 1].iter().flat_map(|v| v.to_le_bytes()));
        body.extend(words.flat_map(f32::to_le_bytes));
        let mut file = sgc::BANNER.to_vec();
        record(&mut file, sgc::KIND_HELPER, 13, &mirrored(&body).unwrap());
        let elements = sgc::parse(&file).unwrap();
        let [sgc::Element::Node(node)] = elements.as_slice() else { panic!("one node") };
        assert_eq!(
            (node.transform.words()[..3].to_vec(), node.world[0][3], node.world[1][3]),
            (vec![-0.3, 0.1, -1.0], -0.3, 0.1)
        );
    }

    #[test]
    fn faces_over_the_vertex_limit_make_more_pieces() {
        let face = |n: usize| Face { positions: vec![[0.0; 3]; n], ..triangle("paint") };
        let pieces = split("i_internal", vec![face(40_000), face(40_000), face(100)]);
        let named: Vec<_> = pieces.iter().map(|p| (p.name.as_str(), p.faces.len())).collect();
        assert_eq!(named, [("i_internal", 1), ("i_internal2", 2)]);
        assert!(split("e_body", Vec::new()).is_empty());
    }
}
