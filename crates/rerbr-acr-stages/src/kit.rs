//! A stage mod in the form its author's tools build it from (`acrxs/stage-ir` of ACR Extra Stages): what an installer
//! turns into the game's own files on the player's computer. The kit holds the course, the ground and where things stand;
//! the things and the ground's materials are the game's. It is read in place, and nothing in it is run. The form and its
//! evidence: `notes/acr.md`, "Kits".
use crate::collision::{Baked, Mesh as Collider};
use crate::course::{Call, Course};
use crate::frame::{point, world, Matrix, IDENTITY};
use crate::level::{Drawn, Mesh, Section};
use crate::package::Object;
use crate::props::Vertex;
use rbr_btb::people::Role;
use rbr_btb_writer::convert::Material;
use rbr_btb_writer::geometry::{cross, length, sub, Triangle};
use rbr_btb_writer::gltf::{Gltf, ScenePrimitive};
use rbr_btb_writer::road::Line;
use rbr_formats::dds::Format;
use rbr_formats::ini;
use rbr_formats::le::u32_at;
use rbr_image::Image;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The form's name in its files.
const SCHEMA: &str = "acrxs/stage-ir";

/// Where the pictures of a kit's `work` folder are.
const ART: &str = "dr2/menu-art/frontend/streamed_textures/loading";
/// The header of a `.tpk`: its width, height and data's size are the words at 44, 48 and 56.
const TPK_HEADER: usize = 64;

/// A stage's kit in a folder of mods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kit {
    /// The package of the level its installer makes.
    pub level: String,
    /// The kit's folder, `{root}` in the paths it names.
    root: PathBuf,
    /// The folder with the stage's own files.
    stage: PathBuf,
    /// What the tool that builds the level is called with.
    args: Vec<String>,
    /// Its picture for the game's menus ([`picture`](Kit::picture)).
    art: Option<PathBuf>,
}

/// What the kit asks its installer to build.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Spec {
    stage: String,
    level: String,
    #[serde(default)]
    stage_build_args: Vec<String>,
    #[serde(default)]
    menu: Menu,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Menu {
    art: Option<String>,
}

#[derive(Deserialize)]
struct Stage {
    schema: String,
    centreline: Vec<[f64; 3]>,
    /// One for each point of the centre line.
    gates: Vec<Gate>,
    timing: Vec<Timing>,
    pacenotes: Pacenotes,
    collision: Collision,
}

#[derive(Deserialize)]
struct Gate {
    distance: f64,
    width: f64,
}

#[derive(Deserialize)]
struct Timing {
    #[serde(rename = "type")]
    kind: String,
    distance: f64,
}

#[derive(Default, Deserialize)]
struct Pacenotes {
    #[serde(default)]
    rows: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    start_m: f64,
    tokens: Vec<String>,
}

#[derive(Deserialize)]
struct Collision {
    file: String,
    meshes: Vec<Surface>,
}

/// The ground of one code: the name of its material in the `.glb`, and the game's physical material.
#[derive(Deserialize)]
struct Surface {
    gltf_material: String,
    acr_physical_material: String,
}

#[derive(Deserialize)]
struct Plants {
    layers: Vec<Layer>,
}

/// One mesh of the game's with its places: `x y z`, the ground's normal, the turn in degrees, and the scale across and
/// up; or `x y z`, the mesh's three axes and the scale along each.
#[derive(Deserialize)]
struct Layer {
    mesh: Option<Arc<str>>,
    material: Option<Arc<str>>,
    #[serde(default)]
    mesh_bounds_cm: Vec<f64>,
    centre_footprint: Option<bool>,
    #[serde(default)]
    end_cull_cm: f64,
    instances: Vec<Vec<f64>>,
}

#[derive(Deserialize)]
struct Props {
    props: Vec<Prop>,
}

#[derive(Deserialize)]
struct Prop {
    mesh: Arc<str>,
    origin: [f64; 3],
    axis_x: [f64; 3],
    axis_y: [f64; 3],
    scale: [f64; 3],
}

#[derive(Deserialize)]
struct People {
    actors: Vec<Actor>,
}

#[derive(Deserialize)]
struct Actor {
    /// The actor of the level it is built on that is moved here; its name starts with its class.
    actor: String,
    /// It is put out of sight.
    #[serde(default)]
    park: bool,
    #[serde(flatten)]
    at: Stand,
    /// The people of a crowd, instead of its own place.
    #[serde(default)]
    elements: Vec<Stand>,
}

/// Where someone stands; nowhere where they are put out of sight.
#[derive(Clone, Copy, Deserialize)]
struct Stand {
    position: Option<[f64; 3]>,
    axis_x: Option<[f64; 3]>,
}

/// The arches and boards the kit brings itself: one mesh with a texture of its own.
#[derive(Deserialize)]
struct Banners {
    texture: String,
    pos: Vec<[f64; 3]>,
    nrm: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<usize>,
}

fn json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let text = std::fs::read(path).map_err(|e| failed(&e))?;
    serde_json::from_slice(&text).map_err(|e| failed(&e))
}

/// The meshes of a `.glb` with the names of their materials.
fn scene(path: &Path) -> Result<Vec<(String, ScenePrimitive)>, String> {
    let file = Gltf::open(path)?;
    let parts = file.scene()?.into_iter().map(|p| {
        if p.indices.iter().any(|i| *i as usize >= p.positions.len()) {
            return Err(format!("{}: a triangle without its corners", path.display()));
        }
        let name = p.material.and_then(|m| file.materials.get(m)).map(|m| m.name.clone());
        Ok((name.unwrap_or_default(), p))
    });
    parts.collect()
}

/// The kits in the folder and the folders in it.
pub fn find(folder: &Path, out: &mut Vec<Kit>) {
    let entries = |folder: &Path| -> Vec<PathBuf> {
        let mut all: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
        all.sort();
        all
    };
    let work = folder.join("work");
    for path in entries(&work.join("acr")).iter().filter(|p| p.is_dir()).flat_map(|p| entries(p)) {
        // The folders beside the specs hold other `.json` files.
        let Some(spec) = path.extension().filter(|e| *e == "json").and_then(|_| json::<Spec>(&path).ok()) else {
            continue;
        };
        let stage = work.join("ir").join(&spec.stage);
        if stage.join("stage.json").is_file() {
            let art = spec.menu.art.map(|name| work.join(ART).join(name + ".tpk")).filter(|p| p.is_file());
            out.push(Kit { level: spec.level, root: folder.into(), stage, args: spec.stage_build_args, art });
        }
    }
    entries(folder).iter().filter(|p| p.is_dir()).for_each(|p| find(p, out));
}

/// The picture of a `.tpk`, DiRT Rally 2.0's streamed texture, of BC1 blocks (the only kind the kits have).
fn tpk(file: &[u8]) -> Option<Image> {
    let [width, height, size] = [44, 48, 56].map(|at| u32_at(file, at));
    let (width, height, blocks) = (width?, height?, file.get(TPK_HEADER..)?);
    let bc1 = u64::from(width.div_ceil(4)) * u64::from(height.div_ceil(4)) * 8;
    let whole = bc1 > 0 && bc1 == u64::from(size?) && bc1 == blocks.len() as u64;
    whole.then(|| (width, height, rbr_image::dds_level_rgba(Format::Dxt1, blocks, width, height)))
}

/// A point of the kit (metres, x east, y up, z south) in the game's world.
fn placed(p: [f64; 3]) -> [f64; 3] {
    [p[0] * 100., p[2] * 100., p[1] * 100.]
}

/// A direction of the kit's in the game's axes.
fn turned(d: [f64; 3]) -> [f64; 3] {
    [d[0], d[2], d[1]]
}

fn unit(d: [f64; 3]) -> [f64; 3] {
    let l = length(d).max(1e-9);
    d.map(|v| v / l)
}

/// The placement at `origin` whose axes, the game's, are `axes`, each scaled.
fn matrix(axes: [[f64; 3]; 3], scale: [f64; 3], origin: [f64; 3]) -> Matrix {
    let row = |k: usize| [axes[k][0] * scale[k], axes[k][1] * scale[k], axes[k][2] * scale[k], 0.];
    [row(0), row(1), row(2), [origin[0], origin[1], origin[2], 1.]]
}

/// Standing upright at the kit's `origin`, the x axis along its `x`.
fn upright(s: &Stand) -> Option<Matrix> {
    let [x, y, _] = turned(s.axis_x?);
    let x = unit([x, y, 0.]);
    Some(matrix([x, [-x[1], x[0], 0.], [0., 0., 1.]], [1.; 3], placed(s.position?)))
}

/// One place of a [`Layer`]; `None` for a list of another length.
fn instance(v: &[f64], middle: [f64; 2]) -> Option<Matrix> {
    let axis = |at: usize| turned([v[at], v[at + 1], v[at + 2]]);
    match v.len() {
        8 | 9 => {
            let up = unit(axis(3));
            let (s, c) = v[6].to_radians().sin_cos();
            // The turned x axis, laid along the ground.
            let along = c * up[0] + s * up[1];
            let x = unit([c - along * up[0], s - along * up[1], -along * up[2]]);
            let y = cross(up, x);
            let at = matrix([x, y, up], [v[7], v[7], v[v.len() - 1]], placed([v[0], v[1], v[2]]));
            // The mesh stands with the middle of its foot there, not with its origin.
            let origin = point(&at, [-middle[0], -middle[1], 0.]);
            Some([at[0], at[1], at[2], [origin[0], origin[1], origin[2], 1.]])
        }
        15 => Some(matrix([axis(3), axis(6), axis(9)], [v[12], v[13], v[14]], placed([v[0], v[1], v[2]]))),
        _ => None,
    }
}

/// The settings of the build tool, a `.toml` of plain tables.
struct Settings(Vec<ini::Section>);

impl Settings {
    /// The value of `key`, whose text and lists are written as JSON's; what follows it on the line is a comment.
    fn get(&self, table: &str, key: &str) -> Option<serde_json::Value> {
        let text = ini::section(&self.0, table)?.get(key)?;
        serde_json::Deserializer::from_str(text).into_iter().next()?.ok()
    }

    fn number(&self, table: &str, key: &str, default: f64) -> f64 {
        self.get(table, key).and_then(|v| v.as_f64()).unwrap_or(default)
    }

    fn list(&self, table: &str, key: &str) -> Vec<String> {
        let list = self.get(table, key);
        let items = list.as_ref().and_then(|v| v.as_array()).into_iter().flatten();
        items.filter_map(|v| v.as_str().map(str::to_owned)).collect()
    }

    /// The material `name` of the ground's: the game's own, over the plain colours it is drawn in without.
    fn material(&self, name: &str) -> Option<Object> {
        ["textured", "materials"]
            .iter()
            .filter_map(|table| self.get(table, name)?.as_str().map(str::to_owned))
            .find(|path| path.starts_with("/Game/"))
            .map(|path| Object::Package(path.as_str().into()))
    }

    /// A vertex colour, written red first.
    fn colour(&self, name: &str) -> [u8; 4] {
        let list = self.get("textured", name);
        let value = |k: usize| list.as_ref()?.get(k)?.as_f64();
        std::array::from_fn(|k| value(k).unwrap_or(0.) as u8)
    }
}

/// The road's centre line in the game's world for the coordinates of its mesh.
struct Strip {
    /// Points and the directions of travel there, unit and smoothed over the corners.
    points: Vec<[f64; 2]>,
    along: Vec<[f64; 2]>,
    /// Metres along it, and the road's width there.
    at: Vec<f64>,
    width: Vec<f64>,
}

/// A point beside the road: metres along it, metres to the left of travel, the road's width.
#[derive(Clone, Copy, Debug)]
struct Beside {
    at: f64,
    left: f64,
    width: f64,
}

impl Strip {
    fn new(line: &Line) -> Strip {
        let points: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
        let n = points.len();
        let along = (0..n).map(|i| {
            let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
        });
        Strip { along: along.collect(), at: line.at.clone(), width: line.width.clone(), points }
    }

    fn nearest(&self, p: [f64; 2]) -> usize {
        let off = |q: &[f64; 2]| (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2);
        (0..self.points.len()).min_by(|a, b| off(&self.points[*a]).total_cmp(&off(&self.points[*b]))).unwrap_or(0)
    }

    /// Where `p` lies by the stretch of the road about its point `near`: between the lines across the road at two points in a
    /// row, so that what lies outside a corner is not drawn out of the one point that is nearest to it.
    fn beside(&self, p: [f64; 2], near: usize) -> Beside {
        const REACH: usize = 6;
        let ahead = |i: usize| {
            let d = [p[0] - self.points[i][0], p[1] - self.points[i][1]];
            (d[0] * self.along[i][0] + d[1] * self.along[i][1], self.along[i][0] * d[1] - self.along[i][1] * d[0])
        };
        let last = self.points.len() - 1;
        let between = (near.saturating_sub(REACH)..(near + REACH).min(last)).filter_map(|i| {
            let ((a, left), (b, next)) = (ahead(i), ahead(i + 1));
            let t = a / (a - b).max(1e-9);
            let mix = |a: f64, b: f64| a + (b - a) * t;
            (a >= 0. && b < 0.).then(|| Beside {
                at: mix(self.at[i], self.at[i + 1]),
                left: mix(left, next),
                width: mix(self.width[i], self.width[i + 1]),
            })
        });
        let best = between.min_by(|a, b| a.left.abs().total_cmp(&b.left.abs()));
        best.unwrap_or_else(|| Beside { at: self.at[near], left: ahead(near).1, width: self.width[near] })
    }
}

/// The road's coordinates as the kit's tool lays them: the first in metres across and along, the second from one side of the
/// road to the other.
struct Laying {
    strip: Strip,
    across: f64,
    along: f64,
    side: f64,
    /// Past this many metres from the course it is another road, laid out on the plan.
    follow: f64,
    /// How far from the middle of the second coordinates the road's sides are, and metres along it.
    edge: f64,
    length: f64,
}

impl Laying {
    fn new(line: &Line, s: &Settings) -> Laying {
        let number = |key: &str, default: f64| s.number("textured", key, default);
        Laying {
            strip: Strip::new(line),
            across: number("road_uv0_across_m", 2.),
            along: number("road_uv0_along_m", 3.6),
            // The first coordinate grows to the left where the kit turns it as the game's own roads have it.
            side: if number("road_uv_mirror", 0.) != 0. { 1. } else { -1. },
            follow: number("road_follow_max_m", 15.),
            edge: Some(number("road_uv1_edge", 0.)).filter(|e| *e > 0.).unwrap_or(0.5),
            length: number("road_uv1_along_m", 7.),
        }
    }

    /// The first and second coordinates of a triangle's corners, given on the stage's plan.
    fn on(&self, corners: [[f64; 2]; 3]) -> [[[f32; 2]; 2]; 3] {
        let middle = [0, 1].map(|k| corners.iter().map(|c| c[k]).sum::<f64>() / 3.);
        let near = self.strip.nearest(middle);
        let beside = corners.map(|c| self.strip.beside(c, near));
        let far = beside.iter().any(|b| b.left.abs() > self.follow);
        std::array::from_fn(|k| {
            let (b, [x, y]) = (beside[k], corners[k]);
            let uv = if far {
                [[x / self.across, y / self.along], [0.5, y / self.length]]
            } else {
                let half = (b.left / (b.width / 2.).max(0.1)).clamp(-1., 1.);
                [
                    [self.side * b.left / self.across, b.at / self.along],
                    [0.5 + self.side * half * self.edge, b.at / self.length],
                ]
            };
            uv.map(|uv| uv.map(|v| v as f32))
        })
    }
}

/// The normal at every place of the drawn ground, the mean of the faces about it, whichever mesh they are of.
fn normals<'a>(parts: impl Iterator<Item = &'a ScenePrimitive>) -> HashMap<[u32; 3], [f64; 3]> {
    let mut out = HashMap::<[u32; 3], [f64; 3]>::new();
    for part in parts {
        for t in part.indices.chunks_exact(3) {
            let p = [0, 1, 2].map(|k| part.positions[t[k] as usize]);
            let [a, b, c] = p.map(|p| p.map(f64::from));
            let face = cross(sub(b, a), sub(c, a));
            for p in p {
                let sum = out.entry(p.map(f32::to_bits)).or_default();
                (0..3).for_each(|k| sum[k] += face[k]);
            }
        }
    }
    out
}

/// What the kit's stage is made of.
pub struct Contents {
    pub course: Course,
    pub collision: Baked,
    pub drawn: Vec<Drawn>,
    /// What the kit draws with a texture of its own.
    pub own: Vec<(Material, Vec<Triangle>)>,
}

impl Kit {
    /// The file the build tool is given with `flag`.
    fn file(&self, flag: &str) -> Option<PathBuf> {
        let at = self.args.iter().position(|a| a == flag)?;
        let rest = self.args.get(at + 1)?.strip_prefix("{root}")?.replace('\\', "/");
        Some(self.root.join(rest.trim_start_matches('/')))
    }

    /// Its picture for the game's menus, if it has one: width, height and RGBA texels.
    pub fn picture(&self) -> Option<Result<Image, String>> {
        let path = self.art.as_ref()?;
        let bytes = std::fs::read(path).map_err(|e| e.to_string());
        Some(bytes.and_then(|b| tpk(&b).ok_or("not a BC1 .tpk".into())).map_err(|e| format!("{}: {e}", path.display())))
    }

    /// Reads the whole stage.
    pub fn read(&self) -> Result<Contents, String> {
        let stage: Stage = json(&self.stage.join("stage.json"))?;
        if stage.schema != SCHEMA {
            return Err(format!("{}: {}, not {SCHEMA}", self.stage.display(), stage.schema));
        }
        let course = course(&stage)?;
        let parts = scene(&self.stage.join(&stage.collision.file))?;
        let settings = match self.file("--visuals") {
            Some(path) => Settings(ini::read(&path)?),
            None => Settings(Vec::new()),
        };
        let mut drawn = vec![Drawn::Sections(self.ground(&parts, &course.line, &settings)?)];
        if let Some(path) = self.file("--grass") {
            drawn.extend(json::<Plants>(&path)?.layers.into_iter().filter_map(plants));
        }
        if let Some(path) = self.file("--props") {
            drawn.extend(json::<Props>(&path)?.props.into_iter().map(prop));
        }
        if let Some(path) = self.file("--people") {
            drawn.extend(json::<People>(&path)?.actors.iter().flat_map(people));
        }
        Ok(Contents { collision: collision(&stage, parts), course, drawn, own: self.banners()? })
    }

    /// The drawn ground: the road, what lies about it, and the far hills.
    fn ground(
        &self,
        parts: &[(String, ScenePrimitive)],
        line: &Line,
        settings: &Settings,
    ) -> Result<Vec<Section>, String> {
        let (road, hidden) = (settings.list("road", "surfaces"), settings.list("ground", "hide_codes"));
        let far = self.stage.join("render/vista.glb");
        let far = if far.is_file() { scene(&far)? } else { Vec::new() };
        let near = || parts.iter().filter(|(code, _)| !hidden.contains(code));
        let normals = normals(near().chain(&far).map(|(_, p)| p));
        let laying = Laying::new(line, settings);
        let section = |part: &ScenePrimitive, material: &str, laid: bool| {
            let triangles: Vec<&[u32]> = part.indices.chunks_exact(3).collect();
            let colour = settings.colour(if laid { "road_color" } else { "terrain_color" });
            let vertices = crate::parallel(&triangles, |t| {
                let p = [0, 1, 2].map(|k| part.positions[t[k] as usize]);
                let uv = if laid { laying.on(p.map(|p| [p[0].into(), (-p[2]).into()])) } else { Default::default() };
                [0, 1, 2].map(|k| Vertex {
                    position: placed(p[k].map(f64::from)).map(|v| v as f32),
                    normal: turned(unit(normals[&p[k].map(f32::to_bits)])).map(|v| v as f32),
                    colour,
                    uv: [uv[k][0], uv[k][1], [0.; 2], [0.; 2]],
                })
            });
            Section {
                indices: (0..3 * vertices.len() as u32).collect(),
                vertices: vertices.into_iter().flatten().collect(),
                material: settings.material(material),
                at: IDENTITY,
                level: 0,
            }
        };
        let near = near().map(|(code, part)| {
            let laid = road.contains(code);
            section(part, if laid { "road" } else { "terrain" }, laid)
        });
        Ok(near.chain(far.iter().map(|(_, part)| section(part, "vista", false))).collect())
    }

    /// The arches and boards with the kit's own texture.
    fn banners(&self) -> Result<Vec<(Material, Vec<Triangle>)>, String> {
        let path = self.stage.join("render/banners.json");
        if !path.is_file() {
            return Ok(Vec::new());
        }
        let b: Banners = json(&path)?;
        let texture = self.stage.join(&b.texture);
        let dds = std::fs::read(&texture).map_err(|e| format!("{}: {e}", texture.display()))?;
        let whole = |t: &&[usize]| t.iter().all(|i| *i < b.pos.len() && *i < b.nrm.len() && *i < b.uv.len());
        let triangles = b.idx.chunks_exact(3).filter(whole).map(|t| {
            let of = |t: [usize; 3]| {
                let pos = t.map(|i| world(placed(b.pos[i])));
                let normal = t.map(|i| [b.nrm[i][0], -b.nrm[i][2], b.nrm[i][1]]);
                Triangle { pos, uv: t.map(|i| b.uv[i]), normal, material: None }
            };
            // Written in either order: clockwise seen from the side the normals point to, as the stage's meshes are.
            let own = of([t[0], t[1], t[2]]);
            let up = own.normal.iter().fold([0.; 3], |s, n| std::array::from_fn(|k| s[k] + f64::from(n[k])));
            let out = rbr_btb_writer::geometry::dot(own.normal(), up) > 0.;
            if out {
                of([t[0], t[2], t[1]])
            } else {
                own
            }
        });
        let material =
            Material { name: "banners".into(), dds: Some(dds.into()), measured: true, ..Material::default() };
        Ok(vec![(material, triangles.collect())])
    }
}

fn course(stage: &Stage) -> Result<Course, String> {
    let (points, gates) = (&stage.centreline, &stage.gates);
    if points.len() < 2 || points.len() != gates.len() {
        return Err(format!("{} points on the centre line and {} gates", points.len(), gates.len()));
    }
    let line = Line::new(points.iter().map(|p| world(placed(*p))).collect(), gates.iter().map(|g| g.width).collect());
    // The kit measures by its gates' own distances.
    let along = |d: f64| {
        let next = gates.partition_point(|g| g.distance < d).clamp(1, gates.len() - 1);
        let (a, b) = (gates[next - 1].distance, gates[next].distance);
        let t = ((d - a) / (b - a).max(1e-9)).clamp(0., 1.);
        line.at[next - 1] + (line.at[next] - line.at[next - 1]) * t
    };
    let of = |kind: &str| stage.timing.iter().find(|t| t.kind == kind).map(|t| along(t.distance));
    let (Some(start), Some(finish)) = (of("start"), of("finish")) else {
        return Err("the stage has no start and finish".into());
    };
    let between = stage.timing.iter().map(|t| along(t.distance));
    let splits = between.filter(|at| *at > start && *at < finish).collect();
    let call =
        |r: &Row| Call { at: along(r.start_m) - start, tokens: r.tokens.iter().map(|t| t.as_str().into()).collect() };
    let calls = stage.pacenotes.rows.iter().map(call).collect();
    Ok(Course { start, finish, splits, calls, line })
}

fn collision(stage: &Stage, parts: Vec<(String, ScenePrimitive)>) -> Baked {
    let surface = |code: &str| {
        let own = stage.collision.meshes.iter().find(|m| m.gltf_material == code);
        own.map_or("", |m| m.acr_physical_material.as_str()).into()
    };
    let meshes = parts.into_iter().map(|(code, part)| Collider {
        positions: part.positions.iter().map(|p| world(placed(p.map(f64::from)))).collect(),
        // Counter-clockwise from above, as the game's.
        indices: part.indices,
        surface: surface(&code),
        owner: code.as_str().into(),
    });
    Baked { meshes: meshes.collect(), ..Baked::default() }
}

fn drawn(mesh: Arc<str>, material: Option<Arc<str>>, places: Vec<Matrix>, cull: f64) -> Drawn {
    let materials = material.into_iter().map(|m| Some(Object::Package(m))).collect();
    Drawn::Mesh(Box::new(Mesh { mesh, materials, places, bend: None, cull, level: 0 }))
}

fn plants(layer: Layer) -> Option<Drawn> {
    let middle = match layer.mesh_bounds_cm[..] {
        [x, y, ..] if layer.centre_footprint != Some(false) => [x, y],
        _ => [0.; 2],
    };
    let places = layer.instances.iter().filter_map(|v| instance(v, middle)).collect();
    // Without a mesh of its own it keeps the one of the level the kit builds on.
    Some(drawn(layer.mesh?, layer.material, places, layer.end_cull_cm))
}

fn prop(p: Prop) -> Drawn {
    let (x, y) = (unit(turned(p.axis_x)), unit(turned(p.axis_y)));
    drawn(p.mesh, None, vec![matrix([x, y, cross(x, y)], p.scale, placed(p.origin))], 0.)
}

fn people(a: &Actor) -> Vec<Drawn> {
    let role = if a.actor.contains("Marshal") {
        Role::Marshal
    } else if a.actor.contains("Crowd") {
        Role::Spectator
    } else {
        return Vec::new();
    };
    let stands = if a.elements.is_empty() { std::slice::from_ref(&a.at) } else { &a.elements };
    stands.iter().filter(|_| !a.park).filter_map(upright).map(|at| Drawn::Person(role, at)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A road that runs east and turns north at 100 m, in points of 2 m.
    fn corner() -> Line {
        let east = (0..=50).map(|i| [f64::from(i) * 2., 0., 0.]);
        let north = (1..=50).map(|i| [100., f64::from(i) * 2., 0.]);
        let points: Vec<[f64; 3]> = east.chain(north).collect();
        let width = vec![6.; points.len()];
        Line::new(points, width)
    }

    #[test]
    fn the_road_outside_a_corner_is_not_drawn_out_of_one_point() {
        let strip = Strip::new(&corner());
        // Around the outside of the corner, to the right of travel: each step moves on along the road.
        let around: Vec<Beside> = (0..=9)
            .map(|i| (f64::from(i) * 10f64).to_radians().sin_cos())
            .map(|(s, c)| [100. + 3. * s, -3. * c])
            .map(|p| strip.beside(p, strip.nearest(p)))
            .collect();
        assert!(around.windows(2).all(|w| w[1].at > w[0].at + 0.05), "{around:?}");
        assert!(around.iter().all(|b| b.left < -2. && b.width == 6.));
    }

    #[test]
    fn a_plant_stands_on_its_slope_with_the_middle_of_its_foot_at_its_place() {
        let r = std::f64::consts::FRAC_1_SQRT_2;
        // On a slope that rises to the west, turned by a quarter; the mesh's foot is 10 cm off its origin.
        let m = instance(&[1., 2., -3., r, r, 0., 90., 2., 3.], [10., 0.]).unwrap();
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(near(point(&m, [10., 0., 0.]), placed([1., 2., -3.])));
        let up = sub(point(&m, [10., 0., 1.]), point(&m, [10., 0., 0.]));
        assert!(near(up, [3. * r, 0., 3. * r]), "{up:?}");
    }

    #[test]
    fn a_kit_is_found_by_the_level_its_installer_makes() {
        let folder = std::env::temp_dir().join(format!("acr-kit-{}", std::process::id()));
        let kit = folder.join("Installer/kit");
        let art = format!("work/{ART}");
        for part in ["work/acr/specs", "work/ir/hill", &art] {
            std::fs::create_dir_all(kit.join(part)).unwrap();
        }
        let spec = r#"{ "Stage": "hill", "Level": "/Game/Hill", "Menu": { "Art": "hill" },
            "StageBuildArgs": ["--grass", "{root}\\work\\g.json"] }"#;
        std::fs::write(kit.join("work/acr/specs/hill.json"), spec).unwrap();
        std::fs::write(kit.join("work/acr/specs/other.json"), "[1]").unwrap();
        std::fs::write(kit.join("work/ir/hill/stage.json"), "{}").unwrap();
        let art = kit.join(art).join("hill.tpk");
        std::fs::write(&art, "").unwrap();
        let mut found = Vec::new();
        find(&folder, &mut found);
        std::fs::remove_dir_all(&folder).unwrap();
        let [one] = &found[..] else { panic!("{found:?}") };
        assert_eq!((one.level.as_str(), one.file("--grass")), ("/Game/Hill", Some(kit.join("work/g.json"))));
        assert_eq!((one.file("--props"), one.art.as_ref()), (None, Some(&art)));
    }

    #[test]
    fn a_menu_picture_is_read_only_when_whole() {
        let mut file = vec![0; TPK_HEADER];
        for (at, word) in [(44, 8u32), (48, 4), (56, 16)] {
            file[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        // Two blocks of one colour each: red, then blue.
        file.extend([0x00, 0xf8, 0x00, 0xf8, 0, 0, 0, 0, 0x1f, 0x00, 0x1f, 0x00, 0, 0, 0, 0]);
        let (width, height, rgba) = tpk(&file).unwrap();
        assert_eq!(
            (width, height, &rgba[..4], &rgba[4 * 7..4 * 8]),
            (8, 4, &[255, 0, 0, 255][..], &[0, 0, 255, 255][..])
        );
        for cut in 0..file.len() {
            assert!(tpk(&file[..cut]).is_none(), "{cut}");
        }
    }

    #[test]
    fn a_setting_ends_before_its_comment() {
        let text = "[road]\nsurfaces = [\"A\", \"B\"]   # as the stage\n[textured]\nedge = 0.25 # of 1\nroad = \"/Game/R\"  # x\n";
        let s = Settings(ini::sections(text));
        assert_eq!(s.list("road", "surfaces"), ["A", "B"]);
        assert_eq!(s.number("textured", "edge", 0.), 0.25);
        assert!(matches!(s.material("road"), Some(Object::Package(p)) if &*p == "/Game/R"));
    }
}
