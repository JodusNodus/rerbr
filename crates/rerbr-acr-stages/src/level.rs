//! A stage's level as the game loads it for one variant: the main level, the levels it streams in, and the cells whose
//! data layers are on; and in them the components that are drawn, with their transforms.
use crate::content::Content;
use crate::frame::{quaternion, then, transform, Matrix, IDENTITY};
use crate::package::{Object, Package};
use crate::props::{Props, Value, Vertex};
use crate::schema::is_a;
use rbr_btb::people::Role;
use rbr_formats::le::Reader;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// A level that is loaded, and where its origin stands in the world.
pub struct Loaded<'a> {
    pub package: Package<'a>,
    pub at: Matrix,
    /// It is there for the variant's data layers alone, not for every variant of the stage.
    pub own: bool,
    /// The level's own object among the package's exports, and the actors it lists.
    root: usize,
    actors: HashSet<usize>,
}

impl<'a> Loaded<'a> {
    fn new(package: Package<'a>, at: Matrix, own: bool) -> Result<Loaded<'a>, String> {
        let root = package.first("Level").ok_or_else(|| format!("{}: no level in it", package.path))?;
        let data = package.data(root)?;
        let (_, end) = package.props(root, &data)?;
        let mut r = after_props(&data, end)?;
        let count = r.u32()? as usize;
        r.require(count, 4)?;
        let mut actors = HashSet::new();
        for _ in 0..count {
            // An export by its number and one; 0 for none, below it for what lies in another package.
            actors.extend(usize::try_from(r.u32()? as i32 - 1).ok());
        }
        Ok(Loaded { package, at, own, root, actors })
    }

    /// Whether the game has the export `at`: it takes the actors the level lists, and the file can hold more, which the
    /// level's author took out.
    pub fn has(&self, mut at: usize) -> bool {
        while let Some(outer) = self.package.exports().get(at).and_then(|e| e.outer).filter(|o| *o != at) {
            if outer == self.root {
                return self.actors.contains(&at);
            }
            at = outer;
        }
        true
    }

    /// The export of `class` the game has.
    pub fn first(&self, class: &str) -> Option<usize> {
        self.of(class).next()
    }

    /// The exports of `class` the game has.
    pub fn of<'b>(&'b self, class: &'b str) -> impl Iterator<Item = usize> + 'b {
        let exports = self.package.exports().iter().enumerate();
        exports.filter(move |(at, e)| e.class_name() == class && self.has(*at)).map(|(at, _)| at)
    }
}

/// What a variant loads.
#[derive(Default)]
pub struct Levels<'a> {
    pub loaded: Vec<Loaded<'a>>,
    /// The names its data layers have in the level (`DataLayer_39BA...`), which the baked collision is listed by.
    pub layers: Vec<Arc<str>>,
}

/// The words after an object's properties: a mark for a unique id, which cooked objects do not have, or its 16 bytes.
pub(crate) fn after_props(data: &[u8], end: usize) -> Result<Reader<'_, String>, String> {
    let mut r = Reader::<String>::at(data, end)?;
    if r.u32()? != 0 {
        r.take(16)?;
    }
    Ok(r)
}

/// Loads the level `path` and what it streams for the data `layers` (the assets' packages).
pub fn load<'a>(content: &'a Content, path: &str, layers: &[String]) -> Result<Levels<'a>, String> {
    let main = Package::open(content, path)?;
    let mut on = Vec::new();
    let mut loaded = Vec::new();
    for (i, export) in main.exports().iter().enumerate() {
        if export.class_name() == "DataLayerInstanceWithAsset" {
            let data = main.data(i)?;
            let (props, _) = main.props(i, &data)?;
            let asset = props.object("DataLayerAsset").and_then(Object::package);
            if asset.is_some_and(|a| layers.iter().any(|l| l.eq_ignore_ascii_case(a))) {
                on.push(export.name.clone());
            }
        }
    }
    let mut open = |asset: &str, at: Matrix, own: bool| -> Result<(), String> {
        // A mod built on one of the game's stages keeps the list of the cells it left out.
        if content.has(asset) {
            loaded.push(Loaded::new(Package::open(content, asset)?, at, own)?);
        }
        Ok(())
    };
    for (i, export) in main.exports().iter().enumerate() {
        match export.class_name() {
            "LevelStreamingAlwaysLoaded" => {
                let data = main.data(i)?;
                let (props, _) = main.props(i, &data)?;
                open(props.text("WorldAsset"), placed(props.structure("LevelTransform")), false)?;
            }
            "WorldPartitionRuntimeLevelStreamingCell" => {
                let data = main.data(i)?;
                let (cell, _) = main.props(i, &data)?;
                let layers = cell.structure("DataLayers").map_or(&[][..], |l| l.items("DataLayers"));
                if !layers.is_empty() && !layers.iter().any(|l| on.iter().any(|o| **o == *l.text())) {
                    continue;
                }
                let own = !layers.is_empty();
                let Some(Object::Export(streaming)) = cell.object("LevelStreaming") else { continue };
                let data = main.data(*streaming)?;
                let (props, _) = main.props(*streaming, &data)?;
                open(props.text("WorldAsset"), placed(props.structure("LevelTransform")), own)?;
            }
            _ => {}
        }
    }
    loaded.insert(0, Loaded::new(main, IDENTITY, false)?);
    Ok(Levels { loaded, layers: on })
}

fn placed(transform: Option<&Props>) -> Matrix {
    let Some(t) = transform else { return IDENTITY };
    let turn = t.get("Rotation").map_or([0., 0., 0., 1.], Value::vector);
    quaternion(turn, t.vector("Translation", [0.; 3]), t.vector("Scale3D", [1.; 3]))
}

/// The bend of a mesh along a spline: the start and end, each with its tangent, and the widths and rolls between them.
#[derive(Clone, Debug)]
pub struct Bend {
    pub position: [[f64; 3]; 2],
    pub tangent: [[f64; 3]; 2],
    pub scale: [[f64; 2]; 2],
    pub roll: [f64; 2],
    pub offset: [[f64; 2]; 2],
    pub up: [f64; 3],
    /// The mesh's axis along the spline: 0 x, 1 y, 2 z.
    pub axis: usize,
}

/// A static mesh drawn at one or many places.
#[derive(Clone, Debug)]
pub struct Mesh {
    /// The mesh's package.
    pub mesh: Arc<str>,
    /// The component's own materials, by the mesh's slots; `None` keeps the mesh's.
    pub materials: Vec<Option<Object>>,
    /// Where it stands, in the game's world.
    pub places: Vec<Matrix>,
    pub bend: Option<Bend>,
    /// The game draws it no farther than this, centimetres; 0 for no limit.
    pub cull: f64,
    /// The number of the level it is in, among [`Levels::loaded`], for materials that lie in it.
    pub level: usize,
}

/// A section of a procedural mesh, its vertices in the game's world.
#[derive(Clone, Debug)]
pub struct Section {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub material: Option<Object>,
    pub at: Matrix,
    pub level: usize,
}

/// A component that is drawn.
#[derive(Clone, Debug)]
pub enum Drawn {
    Mesh(Box<Mesh>),
    Sections(Vec<Section>),
    /// Someone standing there, who looks along the matrix's y axis as every figure of the game.
    Person(Role, Matrix),
}

/// How many components of a kind were left out, and why, for the report.
pub type Skipped = BTreeMap<&'static str, usize>;

/// The transforms of a package's components, each with its parents' applied.
pub(crate) struct Chain<'p, 'a> {
    package: &'p Package<'a>,
    known: std::sync::Mutex<BTreeMap<usize, Matrix>>,
}

impl<'p, 'a> Chain<'p, 'a> {
    pub(crate) fn new(package: &'p Package<'a>) -> Chain<'p, 'a> {
        Chain { package, known: Default::default() }
    }

    /// The transform of the component `at` in its level.
    pub(crate) fn component(&self, at: usize) -> Result<Matrix, String> {
        self.of(at, 0)
    }

    /// The world transform of the component `at`, whose own properties are `props`.
    fn world(&self, at: usize, props: &Props, depth: usize) -> Result<Matrix, String> {
        let own = transform(
            props.vector("RelativeLocation", [0.; 3]),
            props.vector("RelativeRotation", [0.; 3]),
            props.vector("RelativeScale3D", [1.; 3]),
        );
        let parent = match props.object("AttachParent") {
            Some(Object::Export(parent)) => self.of(*parent, depth + 1)?,
            _ => IDENTITY,
        };
        let world = then(&own, &parent);
        self.known.lock().map_err(|e| e.to_string())?.insert(at, world);
        Ok(world)
    }

    fn of(&self, at: usize, depth: usize) -> Result<Matrix, String> {
        if let Some(known) = self.known.lock().map_err(|e| e.to_string())?.get(&at) {
            return Ok(*known);
        }
        if depth > 32 {
            return Err(format!("{}: components attached in a ring", self.package.path));
        }
        let class = self.package.exports().get(at).map_or("", |e| e.class_name());
        // A component of a blueprint's own class is a scene component whose first slots are not known.
        if !is_a(class, "SceneComponent") {
            return Ok(IDENTITY);
        }
        let data = self.package.data(at)?;
        let (props, _) = self.package.props(at, &data)?;
        self.world(at, &props, depth)
    }
}

/// The placements stored after an instanced component's properties.
fn instances(data: &[u8], end: usize) -> Result<Vec<Matrix>, String> {
    let mut r = after_props(data, end)?;
    // The properties a construction script changed (an object, a name and an id each), then the cached bounds where
    // there are any.
    let changed = r.u32()? as usize;
    r.require(changed, 28)?;
    r.take(28 * changed)?;
    if r.u32()? != 0 {
        r.take(56)?;
    }
    // Whether it is cooked, its levels of detail's own data (none), and two marks for the instances.
    let [_, lods, _, _] = r.words::<4>()?;
    if lods != 0 {
        return Err("an instanced component with data of its own for levels of detail".into());
    }
    let [size, count] = r.words::<2>()?;
    r.require(count as usize, size as usize)?;
    let bytes = r.take(size as usize * count as usize)?;
    let number: fn(&[u8]) -> f64 = match size {
        128 => |b| f64::from_le_bytes(std::array::from_fn(|i| b[i])),
        64 => |b| f32::from_le_bytes(std::array::from_fn(|i| b[i])).into(),
        _ => return Err(format!("instances of {size} bytes")),
    };
    let step = size as usize / 16;
    Ok(bytes
        .chunks_exact(size as usize)
        .map(|m| std::array::from_fn(|i| std::array::from_fn(|j| number(&m[(i * 4 + j) * step..]))))
        .collect())
}

fn bend(p: Option<&Props>, component: &Props) -> Option<Bend> {
    let p = p?;
    let pair = |name: &str, default: f64| {
        let [x, y, _] = p.vector(name, [default, default, 0.]);
        [x, y]
    };
    Some(Bend {
        position: [p.vector("StartPos", [0.; 3]), p.vector("EndPos", [0.; 3])],
        tangent: [p.vector("StartTangent", [0.; 3]), p.vector("EndTangent", [0.; 3])],
        scale: [pair("StartScale", 1.), pair("EndScale", 1.)],
        roll: [p.number("StartRoll", 0.), p.number("EndRoll", 0.)],
        offset: [pair("StartOffset", 0.), pair("EndOffset", 0.)],
        up: component.vector("SplineUpDir", [0., 0., 1.]),
        axis: component.number("ForwardAxis", 0.) as usize,
    })
}

/// Whether an actor is drawn: not one of the far copies the game makes of its cells, nor one that is hidden.
fn shown(package: &Package, actor: usize) -> Result<Option<&'static str>, String> {
    let class = package.exports().get(actor).map_or("", |e| e.class_name());
    if is_a(class, "WorldPartitionHLOD") {
        return Ok(Some("far copies"));
    }
    if is_a(class, "Actor") {
        let data = package.data(actor)?;
        let (props, _) = package.props(actor, &data)?;
        if props.bool("bHidden", false) {
            return Ok(Some("hidden actors"));
        }
    }
    Ok(None)
}

/// The component `at` of `package`, drawn or the reason why not; `None` for exports that are nothing drawn.
fn component(
    of: &Loaded,
    chain: &Chain,
    level: usize,
    at: usize,
) -> Result<Option<Result<Drawn, &'static str>>, String> {
    let (package, world) = (&of.package, &of.at);
    let export = &package.exports()[at];
    let class = export.class_name();
    if !is_a(class, "MeshComponent") {
        return Ok(None);
    }
    if !of.has(at) {
        return Ok(Some(Err("components of actors taken out of the level")));
    }
    if let Some(actor) = export.outer {
        if let Some(why) = shown(package, actor)? {
            return Ok(Some(Err(why)));
        }
    }
    let data = package.data(at)?;
    let (props, end) = package.props(at, &data)?;
    if !props.bool("bVisible", true) || props.bool("bHiddenInGame", false) || !props.bool("bRenderInMainPass", true) {
        return Ok(Some(Err("hidden components")));
    }
    // `ERuntimeVirtualTextureMainPassType::Never`: a second copy of the ground, in the materials roads and props take
    // its colour from.
    if !props.items("RuntimeVirtualTextures").is_empty() && props.number("VirtualTextureRenderPassType", 1.) == 0. {
        return Ok(Some(Err("components for a virtual texture only")));
    }
    let placed = then(&chain.world(at, &props, 0)?, world);
    let materials: Vec<Option<Object>> = props.items("OverrideMaterials").iter().map(|m| m.object().cloned()).collect();
    if is_a(class, "ProceduralMeshComponent") {
        let sections = props.items("ProcMeshSections").iter().enumerate().filter_map(|(i, s)| {
            let s = s.structure()?;
            let Some(Value::Vertices(vertices)) = s.get("ProcVertexBuffer") else { return None };
            s.bool("bSectionVisible", true).then(|| Section {
                vertices: vertices.clone(),
                indices: crate::props::words(s.numbers("ProcIndexBuffer")).collect(),
                material: materials.get(i).cloned().flatten(),
                at: placed,
                level,
            })
        });
        return Ok(Some(Ok(Drawn::Sections(sections.collect()))));
    }
    if is_a(class, "CrowdSkeletalMeshComponent") {
        let named =
            |name: &str, part: &str| props.object(name).and_then(Object::package).is_some_and(|p| p.contains(part));
        let role = match named("SkeletalMesh", "Marshal") {
            // The marshals' figures hold the cameras too.
            true if named("AnimClass", "Camera") => Role::Photographer,
            true => Role::Marshal,
            false => Role::Spectator,
        };
        return Ok(Some(Ok(Drawn::Person(role, placed))));
    }
    if !is_a(class, "StaticMeshComponent") {
        return Ok(None);
    }
    // A mesh inside the level is one the game made of others (a far copy, merged water).
    let Some(mesh) = props.object("StaticMesh").and_then(Object::package).cloned() else {
        return Ok(Some(Err("components without an installed mesh")));
    };
    let places = if is_a(class, "InstancedStaticMeshComponent") {
        let own = instances(&data, end).map_err(|e| format!("{}: {}: {e}", package.path, export.name))?;
        own.iter().map(|m| then(m, &placed)).collect()
    } else {
        vec![placed]
    };
    let cull = ["InstanceEndCullDistance", "CachedMaxDrawDistance", "LDMaxDrawDistance"]
        .into_iter()
        .map(|name| props.number(name, 0.))
        .filter(|d| *d > 0.)
        .fold(0., |a: f64, b| if a > 0. { a.min(b) } else { b });
    let bend = is_a(class, "SplineMeshComponent").then(|| bend(props.structure("SplineParams"), &props)).flatten();
    Ok(Some(Ok(Drawn::Mesh(Box::new(Mesh { mesh, materials, places, bend, cull, level })))))
}

/// Calls `take` with every drawn component of the loaded levels, on every core; returns what was left out, and the
/// components that could not be read.
pub fn drawn(
    levels: &Levels,
    take: impl Fn(Drawn) -> Result<(), String> + Sync,
) -> Result<(Skipped, Vec<String>), String> {
    let mut skipped = Skipped::new();
    let mut failed = Vec::new();
    for (level, of) in levels.loaded.iter().enumerate() {
        let chain = Chain::new(&of.package);
        let exports: Vec<usize> = (0..of.package.exports().len()).collect();
        for result in crate::parallel(&exports, |&at| match component(of, &chain, level, at) {
            Ok(Some(Ok(drawn))) => take(drawn).map(|()| None),
            Ok(Some(Err(why))) => Ok(Some(Ok(why))),
            Ok(None) => Ok(None),
            Err(e) => Ok(Some(Err(e))),
        }) {
            match result? {
                Some(Ok(why)) => *skipped.entry(why).or_default() += 1,
                Some(Err(e)) => failed.push(e),
                None => {}
            }
        }
    }
    Ok((skipped, failed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_actor_the_level_does_not_list_is_not_in_it() {
        use crate::testing::{package, words, Install, Object, PLAIN};
        // Two actors in the file, of which the level lists the second (export 2, by its number and one).
        let level = [&PLAIN[..], &words(&[1, 3])].concat();
        let actor = || Object { class: "StaticMeshActor", outer: Some(0), data: PLAIN.to_vec() };
        let file = package(&[Object { class: "Level", outer: None, data: level }, actor(), actor()], &[]);
        let install = Install::new("level");
        install.add("pakchunk0", &[("acr/Content/L.umap", &file)]);
        let content = install.open();
        let loaded = Loaded::new(Package::open(&content, "/Game/L").unwrap(), crate::frame::IDENTITY, false).unwrap();
        assert_eq!(loaded.of("StaticMeshActor").collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn damaged_instances_are_an_error() {
        use crate::testing::{words, PLAIN};
        let place = |x: f32| (0..16).flat_map(|i| if i == 12 { x } else { 0f32 }.to_le_bytes()).collect::<Vec<u8>>();
        // A property a construction script changed lies before them.
        let head = [words(&[1]), vec![9; 28], words(&[0, 1, 0, 0, 0, 64, 2])].concat();
        let data = [PLAIN.to_vec(), head, place(100.), place(250.)].concat();
        let along: Vec<f64> = instances(&data, 2).unwrap().iter().map(|m| m[3][0]).collect();
        assert_eq!(along, [100., 250.]);
        rbr_formats::damage::never_panics(&data, &[0, 0x7f, 0xff], |b| drop(instances(b, 2)));
    }
}
