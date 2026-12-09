//! An Assetto Corsa car's exterior as the model folder of an NGP car (`Cars/<name>/`: `.sgc`, `.ini`, `_shaders.ini`,
//! textures), so the renderer draws it as any community car. The same job as `rbr_dirt_rally::car_pack`, whose writer
//! this uses: the template car's model keeps its collision hulls, helper nodes, cameras and settings, the body and the
//! wheels are the KN5's.
//!
//! KN5 frame = the data's: x left, y up, z forward, right handed (the R2's `tire_lf` at x +0.75, the engine at z +1 to +2).
//! The model's: z mirrored (front at -z), x left. Part names are the car's (`tire_lf`, `INT_Seats`, `EXT_Door_L_Glass`).
use crate::car::AcCar;
use crate::geometry::Params;
use crate::material::{self, Constants, Gloss, Maps};
use crate::protection;
use crate::source::{CarData, Prefer};
use crate::text::Ini;
use rbr_ac_tracks::assetto::kn5::{self, Material, Mesh};
use rbr_car_model::{self as car_pack, Face, Piece, Source, Style, Template};
use rbr_image::{decode, encode_bc7};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Options {
    /// The car's folder (`content/cars/<car>`).
    pub car: PathBuf,
    /// The template car's model `.sgc`.
    pub template: PathBuf,
    /// The skin's folder name under `skins/`; the first by name without it.
    pub skin: Option<String>,
    /// The model folder's name; the car folder's without it.
    pub name: Option<String>,
    /// Set from another thread to stop the conversion between textures: it fails with `cancelled`.
    pub cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

pub struct Report {
    pub model: PathBuf,
    pub notes: Vec<String>,
    /// Where the KN5's wheels are against the car's data.
    pub fit: WheelFit,
}

/// The KN5's tyre hubs against `suspensions.ini`, metres: (mesh, data) for the front and rear track, the wheelbase.
#[derive(Clone, Copy, Debug)]
pub struct WheelFit {
    pub track: [(f32, f64); 2],
    pub wheelbase: (f32, f64),
}

/// A face block's most vertices: pieces hold 16-bit indices.
const FACE_VERTICES: usize = 30_000;
/// A texture's longest side kept, texels (the KN5's body maps are 4096).
const MAX_SIDE: u32 = 2048;
/// An occlusion atlas's longest side kept: it is smooth, and every material that shares it is a copy.
const AO_SIDE: u32 = 1024;
/// The opacity of glass whose texture has none, of 255.
const PLAIN_GLASS: u8 = 90;

/// A cabin part with fewer triangles than this is left out of the copy seen from outside (`e_internal`).
const SMALL_CABIN_PART: usize = 500;
/// How far the renderer moves the cockpit eye back from `Cam_internal`'s `Pos` (`rbr-render`'s `views::COCKPIT_BACK`).
const COCKPIT_BACK: f32 = 0.5;

/// The driver's eye in the KN5's frame: `car.ini`'s `[GRAPHICS] DRIVEREYES`.
fn data_eye(car: &Path) -> Option<[f32; 3]> {
    let data = CarData::open(car, Prefer::Archive).ok()?;
    let e = Ini::parse(&data.text("car.ini")?).vec3("GRAPHICS", "DRIVEREYES")?;
    Some(e.map(|v| v as f32))
}

fn flip_z(n: [f32; 3]) -> [f32; 3] {
    [n[0], n[1], -n[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| a[k] - b[k])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt().max(1e-12);
    a.map(|v| v / l)
}

/// The steering wheel's node: its hub and axes in the model's frame, `z` the column toward the driver.
struct Column {
    hub: [f32; 3],
    axes: [[f32; 3]; 3],
}

impl Column {
    /// A vector in the node's axes.
    fn local(&self, v: [f32; 3]) -> [f32; 3] {
        self.axes.map(|a| dot(v, a))
    }
}

/// The wheel's hub (the box's centre) and its column: the thinnest direction of its vertices, toward the car's rear.
fn steering_frame(model: &kn5::Model, meshes: &[usize], point: impl Fn([f32; 3]) -> [f32; 3]) -> Option<Column> {
    let points: Vec<[f32; 3]> =
        meshes.iter().flat_map(|&i| model.meshes[i].vertices.iter().map(|v| point(v.position))).collect();
    if points.is_empty() {
        return None;
    }
    let (lo, hi) = points.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| {
        (std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k])))
    });
    let hub: [f32; 3] = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
    let mean: [f32; 3] = std::array::from_fn(|k| points.iter().map(|p| p[k]).sum::<f32>() / points.len() as f32);
    let mut cov = [[0.0f64; 3]; 3];
    for p in &points {
        let d = sub(*p, mean);
        for (a, row) in cov.iter_mut().enumerate() {
            for (b, c) in row.iter_mut().enumerate() {
                *c += f64::from(d[a]) * f64::from(d[b]);
            }
        }
    }
    // Power iteration on (trace I - covariance): its largest direction is the covariance's smallest.
    let trace = cov[0][0] + cov[1][1] + cov[2][2];
    let mut v = [0.3f64, 0.2, 0.9];
    for _ in 0..200 {
        let next: [f64; 3] = std::array::from_fn(|a| trace * v[a] - (0..3).map(|b| cov[a][b] * v[b]).sum::<f64>());
        let l = next.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-300);
        v = next.map(|x| x / l);
    }
    let mut z = unit(v.map(|x| x as f32));
    if z[2] < 0.0 {
        z = z.map(|x| -x);
    }
    let x = unit(cross([0.0, 1.0, 0.0], z));
    let y = cross(z, x);
    Some(Column { hub, axes: [x, y, z] })
}

/// The car's highest level of detail: the folder's largest `.kn5` that is not the collider, the co-driver or a `_lod_`.
pub fn kn5_path(car: &Path) -> Result<PathBuf, String> {
    let mut found: Vec<(u64, PathBuf)> = fs::read_dir(car)
        .map_err(|e| format!("{}: {e}", car.display()))?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.ends_with(".kn5") && !(n.starts_with("collider") || n.starts_with("codriver") || n.contains("_lod_"))
        })
        .map(|e| (e.metadata().map_or(0, |m| m.len()), e.path()))
        .collect();
    found.sort();
    found.pop().map(|f| f.1).ok_or_else(|| format!("{}: no car .kn5", car.display()))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Drop,
    Body,
    /// A window of the body: its slot (`f`, `b`, `lf`, `lb`, `rf`, `rb`) is chosen by place.
    Window,
    Wheel,
    /// The cabin: dash, seats, door cards, pedals, levers (`i_internal` and, seen through the windows, `e_internal`).
    Interior,
    /// The steering wheel, which turns about its column (`i_steeringwheel`, `e_steeringwheel`).
    Steering,
}

/// What a mesh is (by name, flags and place), before the wheels are found.
fn kind_of(m: &Mesh, b: &Bounds, material: &Material) -> Kind {
    if m.helper || !(m.active && m.visible && m.renderable) || degenerate(b) || m.name.to_lowercase().contains("blur") {
        Kind::Drop
    } else if steering(m) {
        Kind::Steering
    } else if interior(m) {
        Kind::Interior
    } else if dropped(m) {
        Kind::Drop
    } else if glass_like(m, material) && !lens(m) {
        Kind::Window
    } else {
        Kind::Body
    }
}

/// The projected area (m²) of the car's outline seen from the front: the exterior meshes of the best LOD (body, glass
/// and tyres; not the cabin, the crew, helpers or shadows) on the plane across the car (AC's `x` and `y`), with the
/// bounding box's area `width x height`, so the fill factor is measurable. 1 cm cells (`rbr_car_spec::derive::Outline`).
pub fn frontal_area(car: &Path) -> Result<(f64, f64), String> {
    let model = kn5::read(&kn5_path(car)?, true, false, &kn5::IDENTITY)?;
    if protection::protected(&model.meshes) {
        return Err("the model is protected (scrambled normals), its outline is still true but not used".into());
    }
    let mut outline = rbr_car_spec::derive::Outline::new([-1.6, -0.1], [1.6, 3.0], 0.01);
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for m in &model.meshes {
        if !matches!(kind_of(m, &bounds(m), &model.materials[m.material]), Kind::Body | Kind::Window) {
            continue;
        }
        let p = |i: u32| {
            let v = m.vertices[i as usize].position;
            [f64::from(v[0]), f64::from(v[1])]
        };
        for t in &m.triangles {
            let tri = [p(t[0]), p(t[1]), p(t[2])];
            for q in tri {
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
            outline.add(tri);
        }
    }
    if lo[0] > hi[0] {
        return Err("no exterior mesh".into());
    }
    Ok((outline.area(), (hi[0] - lo[0]) * (hi[1] - lo[1])))
}

fn has(name: &str, parts: &[&str]) -> bool {
    parts.iter().any(|p| name.contains(p))
}

/// Parts that are not the exterior's: the cockpit, the driver, the inner structures, the emissive lamp cards and the
/// shadow planes.
fn dropped(mesh: &Mesh) -> bool {
    let n = mesh.name.to_lowercase();
    mesh.helper
        || !(mesh.active && mesh.visible && mesh.renderable)
        || n.starts_with("int_")
        || n.starts_with("rt_")
        || n.starts_with("light_")
        || n.ends_with("_int")
        || n.contains("_int_")
        || has(
            &n,
            &[
                "cockpit",
                "steer",
                "seat",
                "shifter",
                "handbrake",
                "pedal",
                "copilot",
                "driver",
                "helmet",
                "hud",
                "needle",
                "digi_",
                "led_",
                "lcd",
                "dials",
                "shadow",
                "damage",
            ],
        )
}

/// The steering wheel: `STEER_*` (R2) or `INT_Steer_*` (Yaris) but not its column.
fn steering(mesh: &Mesh) -> bool {
    let n = mesh.name.to_lowercase();
    (n.starts_with("steer") || n.starts_with("int_steer") || n.starts_with("st_wheel"))
        && !has(&n, &["shaft", "spring", "needle", "led_"])
}

/// The cabin's parts, by name (`INT_*`, `COCKPIT_*`, `seat`, `pedal_*`, `*_door_l_int`), not the glass copies, the
/// instruments' cards and needles, the crew's models or the undersides of the exterior panels (`hood_int`).
fn interior(mesh: &Mesh) -> bool {
    let n = mesh.name.to_lowercase();
    !has(
        &n,
        &[
            "trunk", "bumper", "fender", "hood", "mirror", "glass", "needle", "digi_", "led_", "lcd", "screen",
            "copilot", "driver", "helmet", "shadow", "damage",
        ],
    ) && (n.starts_with("int_")
        || has(&n, &["cockpit", "seat", "shifter", "handbrake", "hbrake", "pedal", "_int", "_hud"]))
}

/// An exterior part that shows in the cockpit's view: the bonnet, the wings, the mirrors, the wipers, the doors, ahead
/// of the eye (`i_body`).
fn seen_from_cockpit(mesh: &Mesh, eye_z: f32) -> bool {
    let n = mesh.name.to_lowercase();
    has(&n, &["hood", "bonnet", "mirror", "wiper", "whiper", "fender", "door", "wing"])
        && !has(&n, &["trunk", "int", "glass"])
        && centre(&bounds(mesh))[2] > eye_z - 0.1
}

fn glass_like(mesh: &Mesh, material: &Material) -> bool {
    let n = mesh.name.to_lowercase();
    let m = material.name.to_lowercase();
    material.blend == 1 && (has(&n, &["window", "glass"]) || has(&m, &["window", "glass"]))
}

fn lens(mesh: &Mesh) -> bool {
    has(&mesh.name.to_lowercase(), &["light", "lens", "blink", "fog", "tl_", "hl_", "brake"])
}

type Bounds = ([f32; 3], [f32; 3]);

fn bounds(mesh: &Mesh) -> Bounds {
    let mut b = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &mesh.vertices {
        for k in 0..3 {
            b.0[k] = b.0[k].min(v.position[k]);
            b.1[k] = b.1[k].max(v.position[k]);
        }
    }
    b
}

fn centre(b: &Bounds) -> [f32; 3] {
    std::array::from_fn(|k| (b.0[k] + b.1[k]) / 2.0)
}

/// A wheel: its tyre's centre, radius, corner (`lf`, `rf`, `lb`, `rb`) and the meshes that turn with it.
struct Wheel {
    corner: &'static str,
    hub: [f32; 3],
    meshes: Vec<usize>,
}

const CORNERS: [&str; 4] = ["lf", "rf", "lb", "rb"];

/// A mesh as the wheel finder sees it: its name and its box.
struct Part<'a> {
    name: &'a str,
    bounds: Bounds,
}

/// A mesh with no extent (the alternative wheel sets a car hides by scaling their node to nothing).
fn degenerate(b: &Bounds) -> bool {
    (0..3).all(|k| b.1[k] - b.0[k] < 0.02)
}

/// The tyres of a car, by place and size, not by name (AC cars name them `tire_lf`, `TYRE_LF_MESH`, `x0_tyre_fl_SUB0`,
/// `wheel_lf`, `WHEEL_RR_004`...). A tyre is a part whose box is `2 * radius` high and deep (0.85 to 1.25 times: the
/// car's data radius) and narrower than that, at a wheel's place (`|x|` over a quarter of the track: not the spare in the
/// boot). Parts at one corner (left or right by `x`, front or rear by `z` against the middle of the candidates) that are
/// as tall as the tallest there and about its centre are its tyre (a tyre of two meshes, `_SUB0` and `_SUB1`): the
/// wheel's hub is their box's centre. Gives `[lf, rf, lb, rb]`, or what is missing.
fn find_wheels(parts: &[(usize, Part)], radius: f32, track: f32) -> Result<Vec<Wheel>, String> {
    let size = |b: &Bounds, k: usize| b.1[k] - b.0[k];
    let (lo, hi) = (1.7 * radius, 2.5 * radius);
    let tyre_like = |p: &Part| {
        let b = &p.bounds;
        let n = p.name.to_lowercase();
        (lo..=hi).contains(&size(b, 1))
            && (lo..=hi).contains(&size(b, 2))
            && size(b, 0) < 1.6 * radius
            && centre(b)[0].abs() > track / 4.0
            && !has(&n, &["shadow", "dirt", "blur", "collider"])
    };
    let found: Vec<&(usize, Part)> = parts.iter().filter(|(_, p)| tyre_like(p)).collect();
    let (zlo, zhi) = found
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), (_, p)| (l.min(centre(&p.bounds)[2]), h.max(centre(&p.bounds)[2])));
    let middle = (zlo + zhi) / 2.0;
    let mut wheels = Vec::new();
    for corner in CORNERS {
        let here: Vec<&&(usize, Part)> = found
            .iter()
            .filter(|(_, p)| {
                let c = centre(&p.bounds);
                (c[0] > 0.0) == corner.starts_with('l') && (c[2] > middle) == corner.ends_with('f')
            })
            .collect();
        let tallest = here.iter().max_by(|a, b| size(&a.1.bounds, 1).total_cmp(&size(&b.1.bounds, 1)));
        let Some(tallest) = tallest else {
            return Err(format!(
                "no tyre at {corner} (radius {radius:.3} m, track {track:.3} m; parts of tyre size: {:?})",
                found.iter().map(|(_, p)| p.name).collect::<Vec<_>>()
            ));
        };
        let (top, c) = (size(&tallest.1.bounds, 1), centre(&tallest.1.bounds));
        let meshes: Vec<&&(usize, Part)> = here
            .into_iter()
            .filter(|(_, p)| {
                let d = sub(centre(&p.bounds), c);
                size(&p.bounds, 1) >= 0.9 * top && dot(d, d).sqrt() < 0.4 * radius
            })
            .collect();
        let union = meshes.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(l, h), (_, p)| {
            (std::array::from_fn(|k| l[k].min(p.bounds.0[k])), std::array::from_fn(|k| h[k].max(p.bounds.1[k])))
        });
        wheels.push(Wheel { corner, hub: centre(&union), meshes: meshes.iter().map(|(i, _)| *i).collect() });
    }
    Ok(wheels)
}

/// Whether the mesh's triangles wind counter-clockwise about its own normals in the KN5's frame (the renderer's
/// mirrored output then flips them, as `car_pack` does for DiRT's).
fn counter_clockwise(mesh: &Mesh) -> bool {
    let mut sum = 0.0f64;
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.vertices[i as usize]);
        let u: [f32; 3] = std::array::from_fn(|k| b.position[k] - a.position[k]);
        let w: [f32; 3] = std::array::from_fn(|k| c.position[k] - a.position[k]);
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let vn: [f32; 3] = std::array::from_fn(|k| a.normal[k] + b.normal[k] + c.normal[k]);
        sum += f64::from(n[0] * vn[0] + n[1] * vn[1] + n[2] * vn[2]);
    }
    sum >= 0.0
}

/// The texture a sampler names, taken from the skin if the skin has one of that name, else the KN5's.
struct Textures<'a> {
    model: &'a kn5::Model,
    skin: BTreeMap<String, PathBuf>,
}

impl Textures<'_> {
    fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        match self.skin.get(name) {
            Some(path) => fs::read(path).ok(),
            None => self.model.textures.get(name).cloned(),
        }
    }

    fn overridden(&self, name: &str) -> bool {
        self.skin.contains_key(name)
    }
}

fn skin_files(car: &Path, skin: Option<&str>) -> Result<BTreeMap<String, PathBuf>, String> {
    let skins = car.join("skins");
    let dir = match skin {
        Some(s) => skins.join(s),
        None => {
            let mut names: Vec<PathBuf> = fs::read_dir(&skins)
                .map_err(|e| format!("{}: {e}", skins.display()))?
                .flatten()
                .map(|e| e.path())
                .collect();
            names.sort();
            names.into_iter().find(|p| p.is_dir()).ok_or_else(|| format!("{}: no skin", skins.display()))?
        }
    };
    let mut out = BTreeMap::new();
    for e in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if !matches!(name.as_str(), "preview.jpg" | "livery.png")
            && [".dds", ".png", ".jpg"].iter().any(|x| name.ends_with(x))
        {
            out.insert(name, e.path());
        }
    }
    Ok(out)
}

/// The face blocks of `meshes` through `point`: grouped by material style, at most [`FACE_VERTICES`] vertices each.
fn faces(
    model: &kn5::Model,
    meshes: &[usize],
    styles: &BTreeMap<usize, Style>,
    point: impl Fn([f32; 3]) -> [f32; 3],
    normal: impl Fn([f32; 3]) -> [f32; 3],
) -> Vec<Face> {
    let mut open: BTreeMap<String, Face> = BTreeMap::new();
    let mut out: Vec<Face> = Vec::new();
    for &i in meshes {
        let mesh = &model.meshes[i];
        let Some(style) = styles.get(&mesh.material) else { continue };
        let material = style.material();
        if open.get(&material).is_some_and(|f| f.positions.len() + mesh.vertices.len() > FACE_VERTICES) {
            out.extend(open.remove(&material));
        }
        let face = open.entry(material.clone()).or_insert_with(|| Face {
            shader: style.shader,
            material,
            positions: Vec::new(),
            normals: Vec::new(),
            uv: Vec::new(),
            triangles: Vec::new(),
        });
        let base = face.positions.len() as u32;
        face.positions.extend(mesh.vertices.iter().map(|v| point(v.position)));
        face.normals.extend(mesh.vertices.iter().map(|v| normal(v.normal)));
        face.uv.extend(mesh.vertices.iter().map(|v| v.uv));
        // The z mirror turns counter-clockwise fronts into the renderer's clockwise ones; a mesh wound the other way
        // keeps its order.
        let flip = counter_clockwise(mesh);
        face.triangles.extend(mesh.triangles.iter().map(|t| {
            if flip {
                [t[0] + base, t[2] + base, t[1] + base]
            } else {
                t.map(|i| i + base)
            }
        }));
    }
    out.extend(open.into_values());
    out.retain(|f| !f.triangles.is_empty());
    out
}

fn stem(name: &str) -> String {
    let s = name.rsplit_once('.').map_or(name, |(s, _)| s);
    s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect()
}

/// One AC material's share of a texture key: where its triangles lie in the texture, what it does to the texels there.
struct Owner {
    material: usize,
    /// The colour the texel is multiplied by (gamma space, as AC lights it): `ksAmbient`/`ksDiffuse`'s share and, where the
    /// diffuse is an occlusion map, the detail texture's mean colour.
    tint: [f32; 3],
    gloss: Gloss,
    constants: Constants,
    /// The `txMaps` texture (the skin's where it has one).
    maps: Option<String>,
}

/// What to write for a texture key: its diffuse, and the materials that share it.
struct Bake {
    diffuse: String,
    opacity: bool,
    /// The diffuse is an occlusion map (`int_ao.dds`), not a picture: written at [`AO_SIDE`] at most.
    occlusion: bool,
    owners: Vec<Owner>,
}

type Written = BTreeMap<String, Bake>;

/// The flat normal map every material that takes a specular alpha binds (the renderer reads the alpha as the specular only
/// with a normal map), written once.
const FLAT_NORMAL: &str = "acflat_nm.dds";

/// A material whose diffuse texture is only an occlusion map (`int_ao.dds`, `ext_ao.dds`, also its `txMaps`): the colour
/// is its detail texture's (`txDetail`, tiled), which the converted texture takes as its mean colour.
fn occlusion_diffuse(material: &Material, diffuse: &str) -> bool {
    diffuse.to_lowercase().contains("_ao.")
        || material.textures.get("txMaps").is_some_and(|m| m == diffuse && material.shader.contains("MultiMap"))
}

/// The mean colour of a texture's texels, 0 to 1 each, `None` if it does not decode.
fn mean_colour(bytes: &[u8]) -> Option<[f32; 3]> {
    let (w, h, rgba) = decode(bytes)?;
    let n = (w * h) as f64;
    let sum = rgba.chunks_exact(4).fold([0f64; 3], |s, p| std::array::from_fn(|k| s[k] + f64::from(p[k])));
    Some(sum.map(|v| (v / n / 255.0) as f32))
}

/// The mean of a texture's channel `c`, 0 to 1.
fn mean_channel(bytes: &[u8], c: usize) -> Option<f32> {
    mean_colour(bytes).map(|m| m[c])
}

fn styles(
    model: &kn5::Model,
    textures: &Textures,
    used: &BTreeSet<usize>,
    glass: &BTreeSet<usize>,
    cabin: &BTreeSet<usize>,
) -> (BTreeMap<usize, Style>, Written, BTreeMap<String, String>) {
    let mut styles = BTreeMap::new();
    let mut written = Written::new();
    let mut normals: BTreeMap<String, String> = BTreeMap::new();
    let mut keys: BTreeMap<(String, String, bool, &'static str), String> = BTreeMap::new();
    for &m in used {
        let material: &Material = &model.materials[m];
        let Some(diffuse) = material.textures.get("txDiffuse").filter(|d| textures.bytes(d).is_some()) else {
            continue;
        };
        let name = material.name.to_lowercase();
        let opacity = material.blend == 1 || material.alpha_test || glass.contains(&m);
        let tyre = has(&name, &["tire", "tyre"]) || material.shader == "ksTyres";
        let paint = !opacity && textures.overridden(diffuse);
        let shader = if opacity {
            "CarGlass"
        } else if tyre {
            "CarTire"
        } else if paint {
            "CarPaint"
        } else {
            "CarTextureNoDirt"
        };
        let textured = !opacity && !tyre;
        let occlusion = textured && !paint && occlusion_diffuse(material, diffuse);
        let constants = Constants::of(material);
        // The map of the sharpness, as the mean of its green: an occlusion map says nothing of it.
        let maps = material.textures.get("txMaps").filter(|t| textures.bytes(t).is_some()).cloned();
        let sharpness = maps
            .as_ref()
            .filter(|t| *t != diffuse)
            .and_then(|t| mean_channel(&textures.bytes(t)?, 1))
            .map_or(1.0, |g| g.max(0.3));
        let (gloss, finish) = if textured {
            material::finish(&constants, paint, cabin.contains(&m), &format!("m{m}"), sharpness)
        } else {
            (Gloss::Flat, None)
        };
        let normal = material
            .textures
            .get("txNormal")
            .filter(|n| !n.contains("flat") && textures.bytes(n).is_some())
            .cloned()
            .filter(|_| !opacity || shader == "CarGlass");
        // A texel's alpha is the specular only with a normal map: a flat one for a material that has none.
        let flat = textured && normal.is_none() && gloss != Gloss::Flat;
        let id = (
            diffuse.clone(),
            normal.clone().unwrap_or_else(|| if flat { FLAT_NORMAL.into() } else { String::new() }),
            opacity,
            shader,
        );
        let next = keys.len();
        let key = keys.entry(id).or_insert_with(|| format!("ac{next}_{}", stem(diffuse))).clone();
        let mut style = Style::new(shader, key.clone(), Source::Made);
        style.opacity = opacity;
        style.finish = finish;
        if let Some(n) = &normal {
            let file = format!("{key}_nm.dds");
            style = style.with_normal(Source::Livery(file.clone()));
            normals.insert(file, n.clone());
        } else if flat {
            style = style.with_normal(Source::Livery(FLAT_NORMAL.into()));
            normals.insert(FLAT_NORMAL.into(), String::new());
        }
        let mut tint = [material::brightness(&constants); 3];
        if occlusion && material.property("useDetail", 1.0) > 0.0 {
            let detail = material.textures.get("txDetail").and_then(|d| mean_colour(&textures.bytes(d)?));
            if let Some(d) = detail {
                tint = std::array::from_fn(|k| tint[k] * d[k]);
            }
        }
        if !textured || paint {
            tint = [1.0; 3];
        }
        let bake = written.entry(key).or_insert_with(|| Bake {
            diffuse: diffuse.clone(),
            opacity,
            occlusion: textured && occlusion_diffuse(material, diffuse),
            owners: Vec::new(),
        });
        bake.owners.push(Owner { material: m, tint, gloss, constants, maps: maps.filter(|_| textured) });
        styles.insert(m, style);
    }
    (styles, written, normals)
}

/// A texture decoded, at most `side` a side.
fn decoded(bytes: &[u8], side: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let (mut w, mut h, mut rgba) = decode(bytes).ok_or("texture does not decode")?;
    while w.max(h) > side {
        (w, h, rgba) = rbr_image::half(w, h, &rgba);
    }
    Ok((w, h, rgba))
}

/// A texture as the renderer's `.dds`: decoded, at most [`MAX_SIDE`] a side, the alpha as `alpha` says.
fn dds(bytes: &[u8], alpha: impl Fn(&[u8]) -> Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    let (w, h, mut rgba) = decoded(bytes, MAX_SIDE)?;
    let a = alpha(&rgba);
    let has_alpha = a.is_some();
    if let Some(a) = a {
        rgba.chunks_exact_mut(4).zip(a).for_each(|(p, a)| p[3] = a);
    }
    Ok(encode_bc7(has_alpha, w, h, rgba))
}

/// Which owner each texel of a `w` x `h` texture belongs to: the owner whose triangles cover it in the first UVs, else
/// (a few texels' dilation for the filtering, then) the first. `triangles[o]` are owner `o`'s UV triangles.
fn owners_of(w: u32, h: u32, triangles: &[Vec<[[f32; 2]; 3]>]) -> Vec<u16> {
    const NONE: u16 = u16::MAX;
    let (wf, hf) = (w as f32, h as f32);
    let mut map = vec![NONE; (w * h) as usize];
    for (o, tris) in triangles.iter().enumerate() {
        for t in tris {
            // A tiled triangle is moved into the first tile.
            let (du, dv) = (
                t.iter().map(|p| p[0]).fold(f32::MAX, f32::min).floor(),
                t.iter().map(|p| p[1]).fold(f32::MAX, f32::min).floor(),
            );
            let p: [[f32; 2]; 3] = t.map(|q| [(q[0] - du) * wf, (q[1] - dv) * hf]);
            let lo = |k: usize| p.iter().map(|q| q[k]).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
            let hi = |k: usize, n: u32| {
                (p.iter().map(|q| q[k]).fold(f32::MIN, f32::max).ceil() as i64).clamp(0, i64::from(n) - 1) as u32
            };
            let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
            if area.abs() < 1e-9 {
                continue;
            }
            for y in lo(1)..=hi(1, h) {
                for x in lo(0)..=hi(0, w) {
                    let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let edge =
                        |a: [f32; 2], b: [f32; 2]| ((b[0] - a[0]) * (cy - a[1]) - (b[1] - a[1]) * (cx - a[0])) / area;
                    let (w0, w1, w2) = (edge(p[1], p[2]), edge(p[2], p[0]), edge(p[0], p[1]));
                    // Half a texel of slack, so thin triangles and borders cover their texels.
                    let slack = 0.5 / area.abs().sqrt().max(1.0);
                    if w0 >= -slack && w1 >= -slack && w2 >= -slack {
                        map[(y * w + x) as usize] = o as u16;
                    }
                }
            }
        }
    }
    for _ in 0..3 {
        let before = map.clone();
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if before[i] != NONE {
                    continue;
                }
                let near = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)];
                if let Some(o) = near
                    .iter()
                    .filter(|&&(a, b)| a < w && b < h)
                    .map(|&(a, b)| before[(b * w + a) as usize])
                    .find(|&o| o != NONE)
                {
                    map[i] = o;
                }
            }
        }
    }
    map.iter_mut().for_each(|o| *o = if *o == NONE { 0 } else { *o });
    map
}

/// The texture of a key with owners: the diffuse tinted and with the specular alpha of the owner each texel belongs to.
fn baked(textures: &Textures, bake: &Bake, triangles: &[Vec<[[f32; 2]; 3]>]) -> Result<Vec<u8>, String> {
    let bytes = textures.bytes(&bake.diffuse).ok_or_else(|| format!("no texture {}", bake.diffuse))?;
    let (w, h, mut rgba) = decoded(&bytes, if bake.occlusion { AO_SIDE } else { MAX_SIDE })?;
    let owner = owners_of(w, h, triangles);
    let maps: Vec<Option<(u32, u32, Vec<u8>)>> =
        bake.owners.iter().map(|o| o.maps.as_ref().and_then(|m| decode(&textures.bytes(m)?))).collect();
    for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
        let o = usize::from(owner[i]);
        let look = &bake.owners[o];
        for (c, t) in p.iter_mut().zip(look.tint) {
            *c = (f32::from(*c) * t).round().min(255.0) as u8;
        }
        let sample = maps[o].as_ref().map_or(Maps::NONE, |(mw, mh, m)| {
            let (x, y) = ((i as u32 % w) * mw / w, (i as u32 / w) * mh / h);
            let t = &m[((y * mw + x) * 4) as usize..][..4];
            Maps {
                specular: f32::from(t[0]) / 255.0,
                sharpness: f32::from(t[1]) / 255.0,
                reflection: f32::from(t[2]) / 255.0,
            }
        });
        p[3] = material::alpha(look.gloss, &look.constants, sample);
    }
    Ok(encode_bc7(true, w, h, rgba))
}

/// The model's `.sgc`, `.ini`, `_shaders.ini` and textures under `<out>/Cars/<name>/`.
pub fn convert(car: &AcCar, options: &Options, out: &Path) -> Result<Report, String> {
    let folder_name =
        options.car.canonicalize().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
    let name = options.name.clone().or(folder_name).ok_or("the car has no name")?;
    let kn5 = kn5_path(&options.car)?;
    let model = kn5::read(&kn5, true, true, &kn5::IDENTITY)?;
    if protection::protected(&model.meshes) {
        return Err("the author protected this model against use outside Assetto Corsa (its vertex normals and UVs are scrambled)".into());
    }
    let skin = skin_files(&options.car, options.skin.as_deref())?;
    let textures = Textures { model: &model, skin };
    let template = Template::read(&options.template)?;
    let mut notes = vec![format!("{}: {} meshes", kn5.display(), model.meshes.len())];

    // What each mesh is.
    let boxes: Vec<Bounds> = model.meshes.iter().map(bounds).collect();
    let mut kinds: Vec<Kind> =
        model.meshes.iter().zip(&boxes).map(|(m, b)| kind_of(m, b, &model.materials[m.material])).collect();
    let candidates: Vec<(usize, Part)> = (0..kinds.len())
        .filter(|&i| kinds[i] == Kind::Body)
        .map(|i| (i, Part { name: &model.meshes[i].name, bounds: boxes[i] }))
        .collect();
    let radius = (car.tyre_front.radius + car.tyre_rear.radius) as f32 / 2.0;
    let track = car.front.track.min(car.rear.track) as f32;
    let mut wheels = find_wheels(&candidates, radius, track)?;
    // What turns with a tyre: the rim, disc, bolts (not the caliper), near its centre.
    for w in &mut wheels {
        let (c, radius) = (w.hub, radius);
        let tyres = std::mem::take(&mut w.meshes);
        w.meshes = (0..kinds.len())
            .filter(|&i| {
                let n = model.meshes[i].name.to_lowercase();
                let (ci, bi) = (centre(&boxes[i]), &boxes[i]);
                let near = (0..3).map(|k| (ci[k] - c[k]).powi(2)).sum::<f32>().sqrt() < 0.75 * radius;
                let small = (0..3).all(|k| bi.1[k] - bi.0[k] < 2.1 * radius);
                tyres.contains(&i)
                    || (kinds[i] == Kind::Body && near && small && !has(&n, &["caliper", "pad", "suspension"]))
            })
            .collect();
    }
    for w in &wheels {
        w.meshes.iter().for_each(|&i| kinds[i] = Kind::Wheel);
    }

    // The frame: the KN5's wheel centres' mean on the pack's (`geometry::Params`: the rear axle at z 0, the front at
    // -wheelbase, the hubs at ground + radius), the body between them as the DiRT conversion does.
    let ground = Params::default().ground_z as f32;
    let targets: Vec<[f32; 3]> = wheels
        .iter()
        .map(|w| {
            let (axle, radius, front) = if w.corner.ends_with('f') {
                (&car.front, car.tyre_front.radius, true)
            } else {
                (&car.rear, car.tyre_rear.radius, false)
            };
            let side = if w.corner.starts_with('l') { 1.0 } else { -1.0 };
            [side * axle.track as f32 / 2.0, ground + radius as f32, if front { -car.wheelbase as f32 } else { 0.0 }]
        })
        .collect();
    let mean = |v: &mut dyn Iterator<Item = f32>| v.sum::<f32>() / 4.0;
    let (z_kn5, y_kn5) = (mean(&mut wheels.iter().map(|w| w.hub[2])), mean(&mut wheels.iter().map(|w| w.hub[1])));
    let (z_pack, y_pack) = (mean(&mut targets.iter().map(|t| t[2])), mean(&mut targets.iter().map(|t| t[1])));
    let front_z = wheels.iter().filter(|w| w.corner.ends_with('f')).map(|w| w.hub[2]).sum::<f32>() / 2.0;
    let rear_z = wheels.iter().filter(|w| w.corner.ends_with('b')).map(|w| w.hub[2]).sum::<f32>() / 2.0;
    let track = |end: char| {
        let hubs: Vec<f32> = wheels.iter().filter(|w| w.corner.ends_with(end)).map(|w| w.hub[0].abs() * 2.0).collect();
        hubs.iter().sum::<f32>() / hubs.len() as f32
    };
    let fit = WheelFit {
        track: [(track('f'), car.front.track), (track('b'), car.rear.track)],
        wheelbase: (front_z - rear_z, car.wheelbase),
    };
    notes.push(format!(
        "tracks front/rear: mesh {:.3}/{:.3} m, data {:.3}/{:.3} m",
        fit.track[0].0, fit.track[1].0, fit.track[0].1, fit.track[1].1
    ));
    notes.push(format!(
        "wheelbase: mesh {:.3} m, data {:.3} m; hubs y: mesh {:.3} m, pack {:.3} m; template {:.3} m ({:.3} to {:.3})",
        front_z - rear_z,
        car.wheelbase,
        y_kn5,
        y_pack,
        template.hubs[0][2] - template.hubs[2][2],
        template.hubs[0][1],
        template.hubs[2][1]
    ));
    let body_point = |p: [f32; 3]| [p[0], p[1] - y_kn5 + y_pack, -(p[2] - z_kn5) + z_pack];

    // Windows by place, the rest of the body, the wheels.
    let window_slot = |i: usize| {
        let c = centre(&boxes[i]);
        let side = if c[0].abs() < 0.3 {
            ""
        } else if c[0] > 0.0 {
            "l"
        } else {
            "r"
        };
        let end = if c[2] > (front_z + rear_z) / 2.0 { "f" } else { "b" };
        format!("e_window_{side}{end}")
    };
    let mut windows: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for i in (0..kinds.len()).filter(|&i| kinds[i] == Kind::Window) {
        windows.entry(window_slot(i)).or_default().push(i);
    }
    let body: Vec<usize> = (0..kinds.len()).filter(|&i| kinds[i] == Kind::Body).collect();
    let used: BTreeSet<usize> =
        (0..kinds.len()).filter(|&i| kinds[i] != Kind::Drop).map(|i| model.meshes[i].material).collect();
    let glass: BTreeSet<usize> =
        (0..kinds.len()).filter(|&i| kinds[i] == Kind::Window).map(|i| model.meshes[i].material).collect();
    let cabin_materials: BTreeSet<usize> = (0..kinds.len())
        .filter(|&i| matches!(kinds[i], Kind::Interior | Kind::Steering))
        .map(|i| model.meshes[i].material)
        .collect();
    let (styles, written, normals) = styles(&model, &textures, &used, &glass, &cabin_materials);

    let mut pieces: Vec<Piece> = Vec::new();
    for (w, target) in wheels.iter().zip(&targets) {
        let local = |p: [f32; 3]| [p[0] - w.hub[0], p[1] - w.hub[1], -(p[2] - w.hub[2])];
        let f = faces(&model, &w.meshes, &styles, local, flip_z);
        for class in ["tarmac", "gravel", "snow"] {
            pieces.push(Piece {
                name: format!("e_wheel_{class}_{}", w.corner),
                at: *target,
                axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                faces: f.clone(),
            });
        }
    }
    for (slot, meshes) in &windows {
        pieces.push(Piece::upright(slot.clone(), faces(&model, meshes, &styles, body_point, flip_z)));
    }
    pieces.extend(car_pack::split("e_body", faces(&model, &body, &styles, body_point, flip_z)));

    // The cockpit: the cabin for both sets, the exterior parts seen over the dash, the wheel at its hub and along its
    // column, the eye from the car's data.
    let eye = data_eye(&options.car);
    let eye_z = eye.map_or(0.0, |e| e[2]);
    let cabin = |all: bool| -> Vec<Face> {
        let meshes: Vec<usize> = (0..kinds.len())
            .filter(|&i| kinds[i] == Kind::Interior && (all || model.meshes[i].triangle_count >= SMALL_CABIN_PART))
            .collect();
        faces(&model, &meshes, &styles, body_point, flip_z)
    };
    pieces.extend(car_pack::split("i_internal", cabin(true)));
    pieces.extend(car_pack::split("e_internal", cabin(false)));
    let near: Vec<usize> = body.iter().copied().filter(|&i| seen_from_cockpit(&model.meshes[i], eye_z)).collect();
    pieces.extend(car_pack::split("i_body", faces(&model, &near, &styles, body_point, flip_z)));
    let wheel: Vec<usize> = (0..kinds.len()).filter(|&i| kinds[i] == Kind::Steering).collect();
    if let Some(frame) = steering_frame(&model, &wheel, body_point) {
        for name in ["i_steeringwheel", "e_steeringwheel"] {
            let local = |p: [f32; 3]| frame.local(sub(body_point(p), frame.hub));
            let rotated = |n: [f32; 3]| frame.local(flip_z(n));
            pieces.push(Piece {
                name: name.into(),
                at: frame.hub,
                axes: frame.axes,
                faces: faces(&model, &wheel, &styles, local, rotated),
            });
        }
    } else {
        notes.push("no steering wheel mesh: the template's stays".into());
    }
    let eyes: BTreeMap<&str, [f32; 3]> = eye
        .map(|e| {
            ("Cam_internal", {
                let p = body_point(e);
                [p[0], p[1], p[2] - COCKPIT_BACK]
            })
        })
        .into_iter()
        .collect();
    pieces.retain(|p| !p.faces.is_empty());

    // Files.
    let folder = out.join("Cars").join(&name);
    let tex = folder.join("textures");
    fs::create_dir_all(&tex).map_err(|e| format!("{}: {e}", tex.display()))?;
    let put = |path: PathBuf, bytes: &[u8]| fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()));
    let used_keys: BTreeSet<&str> = pieces.iter().flat_map(|p| p.faces.iter().map(|f| f.material.as_str())).collect();
    let used_styles: BTreeMap<String, &Style> =
        styles.values().map(|s| (s.material(), s)).filter(|(m, _)| used_keys.contains(m.as_str())).collect();
    let stopped = || options.cancel.as_ref().is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed));
    for style in used_styles.values() {
        if stopped() {
            return Err("cancelled".into());
        }
        let bake = &written[&style.key];
        let file = tex.join(car_pack::file(&style.key));
        if file.exists() {
            continue;
        }
        let bytes = if bake.opacity {
            let bytes = textures.bytes(&bake.diffuse).ok_or_else(|| format!("no texture {}", bake.diffuse))?;
            let alpha = |rgba: &[u8]| {
                let a: Vec<u8> = rgba.chunks_exact(4).map(|p| p[3]).collect();
                Some(if a.iter().all(|&v| v > 250) { vec![PLAIN_GLASS; a.len()] } else { a })
            };
            dds(&bytes, alpha)
        } else if bake.owners.iter().all(|o| o.gloss == Gloss::Flat && o.tint == [1.0; 3]) && !bake.occlusion {
            // Tyres and the like: the texture as it is, alpha 255.
            let bytes = textures.bytes(&bake.diffuse).ok_or_else(|| format!("no texture {}", bake.diffuse))?;
            dds(&bytes, |rgba| Some(vec![255; rgba.len() / 4]))
        } else {
            let triangles: Vec<Vec<[[f32; 2]; 3]>> = bake
                .owners
                .iter()
                .map(|o| {
                    (0..kinds.len())
                        .filter(|&i| kinds[i] != Kind::Drop && model.meshes[i].material == o.material)
                        .flat_map(|i| {
                            let m = &model.meshes[i];
                            m.triangles.iter().map(|t| t.map(|v| m.vertices[v as usize].uv))
                        })
                        .collect()
                })
                .collect();
            baked(&textures, bake, &triangles)
        };
        put(file, &bytes.map_err(|e| format!("{}: {e}", bake.diffuse))?)?;
    }
    for (file, source) in &normals {
        if stopped() {
            return Err("cancelled".into());
        }
        let path = tex.join(format!("dr_{file}"));
        if file == FLAT_NORMAL {
            put(path, &encode_bc7(false, 4, 4, [128u8, 128, 255, 255].repeat(16)))?;
            continue;
        }
        let Some(bytes) = textures.bytes(source) else { continue };
        put(path, &dds(&bytes, |_| None).map_err(|e| format!("{source}: {e}"))?)?;
    }
    let model_path = folder.join(format!("{name}.sgc"));
    put(model_path.clone(), &car_pack::sgc_file(&template.sgc, &pieces)?)?;
    put(folder.join(format!("{name}.ini")), car_pack::ini_file(&template.ini, &pieces, &eyes).as_bytes())?;
    put(folder.join(format!("{name}_shaders.ini")), car_pack::shaders_file(&name, &used_styles, false).as_bytes())?;
    for suffix in ["_settings.ini", "_shader_settings_clear.ini", "_shader_settings_overcast.ini"] {
        let from = template.folder.join(format!("{}{suffix}", template.name));
        let text = fs::read(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        put(folder.join(format!("{name}{suffix}")), &text)?;
    }
    notes.push(format!(
        "{} pieces: {}",
        pieces.len(),
        pieces
            .iter()
            .map(|p| format!("{}({})", p.name, p.faces.iter().map(|f| f.triangles.len()).sum::<usize>()))
            .collect::<Vec<_>>()
            .join(" ")
    ));
    Ok(Report { model: model_path, notes, fit })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part with a box of `size` about `c`.
    fn part(name: &str, c: [f32; 3], size: [f32; 3]) -> Part<'_> {
        Part {
            name,
            bounds: (std::array::from_fn(|k| c[k] - size[k] / 2.0), std::array::from_fn(|k| c[k] + size[k] / 2.0)),
        }
    }

    const R: f32 = 0.32;
    const TYRE: [f32; 3] = [0.22, 0.64, 0.64];

    /// A car: four tyres at the corners under names that say nothing, a rim each, a spare in the boot, a body.
    fn car() -> Vec<(usize, Part<'static>)> {
        let corners = [("a", 0.75, 1.25), ("b", -0.75, 1.25), ("c", 0.75, -1.25), ("d", -0.75, -1.25)];
        let mut parts = Vec::new();
        for (name, x, z) in corners {
            let rim: &'static str = Box::leak(format!("rim_{name}").into_boxed_str());
            let tyre: &'static str = Box::leak(format!("WHEEL_{name}_SUB0").into_boxed_str());
            parts.push(part(tyre, [x, R, z], TYRE));
            parts.push(part(rim, [x, R, z], [0.2, 0.46, 0.46]));
        }
        parts.push(part("spare_wheel", [0.0, 0.5, -1.9], TYRE));
        parts.push(part("body", [0.0, 0.6, 0.0], [1.8, 1.0, 4.2]));
        parts.into_iter().enumerate().collect()
    }

    #[test]
    fn tyres_are_found_by_place_and_size_not_by_name() {
        let parts = car();
        let wheels = find_wheels(&parts, R, 1.5).unwrap();
        let corners: Vec<&str> = wheels.iter().map(|w| w.corner).collect();
        assert_eq!(corners, ["lf", "rf", "lb", "rb"]);
        assert_eq!(wheels[0].hub, [0.75, R, 1.25]);
        assert_eq!(wheels[3].hub, [-0.75, R, -1.25]);
        // One tyre mesh each (the rim is smaller, the spare is in the middle).
        assert!(wheels.iter().all(|w| w.meshes.len() == 1 && parts[w.meshes[0]].1.name.starts_with("WHEEL")));
    }

    #[test]
    fn a_tyre_of_two_meshes_is_one_wheel_and_the_hub_is_their_box() {
        let mut parts = car();
        let n = parts.len();
        parts.push((n, part("WHEEL_a_SUB1", [0.75, R, 1.25], [0.2, 0.66, 0.66])));
        let wheels = find_wheels(&parts, R, 1.5).unwrap();
        assert_eq!(wheels[0].meshes.len(), 2);
        assert_eq!(wheels[0].hub, [0.75, R, 1.25]);
    }

    #[test]
    fn hidden_alternatives_and_blur_are_not_tyres() {
        let mut parts = car();
        let n = parts.len();
        parts.push((n, part("tyre_blur_a", [0.75, R, 1.25], TYRE)));
        parts.push((n + 1, part("shadow_tyre", [0.75, R, 1.25], TYRE)));
        let wheels = find_wheels(&parts, R, 1.5).unwrap();
        assert!(wheels.iter().all(|w| w.meshes.len() == 1));
        assert!(degenerate(&part("x", [0.77, 0.28, 1.23], [0.0, 0.0, 0.0]).bounds));
        assert!(!degenerate(&part("x", [0.77, 0.28, 1.23], TYRE).bounds));
    }

    #[test]
    fn a_missing_tyre_names_its_corner() {
        let mut parts = car();
        parts.retain(|(_, p)| p.name != "WHEEL_d_SUB0");
        let e = find_wheels(&parts, R, 1.5).map(|_| ()).unwrap_err();
        assert!(e.contains("no tyre at rb"), "{e}");
    }

    /// With the player's install (`AC_ROOT`) and a template model (`AC_TEMPLATE`, else the added Fiesta R2 2019): the
    /// cars whose tyres the name rules missed or found five or more of now convert, the four wheels at the data's
    /// track (within 12 cm: the meshes differ from the data by up to 10 cm) and wheelbase (within 8 cm).
    #[test]
    fn cars_with_odd_tyre_names_convert() {
        let Ok(root) = std::env::var("AC_ROOT") else { return };
        let home = std::env::var("HOME").unwrap_or_default();
        let template = std::env::var("AC_TEMPLATE")
            .unwrap_or_else(|_| format!("{home}/.local/share/rerbr/cars/Cars/Fiesta_R2_2019/Fiesta_R2_2019.sgc"));
        if !Path::new(&template).exists() {
            return;
        }
        let out = std::env::temp_dir().join(format!("acmodel-test-{}", std::process::id()));
        for name in [
            "asg_skoda_fabia_wrc_2005",
            "iku_peugeot_206_wrc",
            "citroen_xsara_rally",
            "ks_audi_sport_quattro_rally",
            "ford_escort_mk2_rally_spec",
            "rl_volkswagen_polo_wrc_2015",
            "rl_lancia_delta_s4",
        ] {
            let dir = Path::new(&root).join("content/cars").join(name);
            let Ok(data) = CarData::open(&dir, Prefer::Archive) else { continue };
            let car = AcCar::read(name, &data).unwrap();
            let options = Options {
                car: dir,
                template: template.clone().into(),
                skin: None,
                name: Some(name.into()),
                cancel: None,
            };
            let report = convert(&car, &options, &out).unwrap_or_else(|e| panic!("{name}: {e}"));
            for (mesh, data) in report.fit.track {
                assert!((f64::from(mesh) - data).abs() < 0.12, "{name}: track {:?}", report.fit);
            }
            assert!(
                (f64::from(report.fit.wheelbase.0) - report.fit.wheelbase.1).abs() < 0.08,
                "{name}: {:?}",
                report.fit
            );
        }
        // A protected model is refused, nothing written.
        let dir = Path::new(&root).join("content/cars/rfc_alpine_a110_rally_rgt");
        if let Ok(data) = CarData::open(&dir, Prefer::Archive) {
            let car = AcCar::read("rfc_alpine_a110_rally_rgt", &data).unwrap();
            let options = Options { car: dir, template: template.into(), skin: None, name: None, cancel: None };
            let e = convert(&car, &options, &out).map(|_| ()).unwrap_err();
            assert!(e.contains("protected"), "{e}");
        }
        std::fs::remove_dir_all(&out).ok();
    }
}
