//! Loading the stage characters: the `.lbs` `(2, 14)` items and `(2, 15)` groups, their load scripts, the models and
//! clips the scripts name, and the meshes added to the stage (rbr-recomp `notes/stage-characters.md`, sections 1 and 2).

use super::anim::{Clip, Skeleton, Skin};
use super::figures::Kind;
use super::random;
use super::script::{Host, Lua, Value};
use crate::stage::{
    Address, Anchor, Bounds, Draw, DrawState, FaceRole, Image, Layer, Lod, Mesh, Shade, Stage, StageTexture,
    TextureRef, TextureSet, Vertex,
};
use glam::Vec3;
use rbr_formats::data::Data;
use rbr_formats::lua::{self, Chunk};
use rbr_formats::{dds, exe_data, ini, lbs, rbz, sga, sgc, sgs};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// `E01FrontendName` (0x43cd60): the `.data` table of script folders, one per ten maps (`"arctic"` for 10-19).
const RALLY_FOLDERS: u32 = 0x007C_03DC;
/// The table's last rally entry (`rallyschool`, maps 70-79); the entries after it are not folders.
const RALLY_FOLDER_LAST: u32 = 7;

/// Lighting of the character faces (ours: the `Texture` shader the models name is not traced). Lit like the car by
/// the section's ambient and sun, without a highlight.
pub(super) const SHADE: Shade = Shade {
    ka: 1.0,
    kd: 0.8,
    ks: 0.0,
    m: 0.3,
    fresnel_min: 0.0,
    fresnel_max: 0.0,
    kf: 0.0,
    role: FaceRole::Body,
    glow: None,
    glow_kind: 0,
    dirt: None,
    grime: 0,
    finish: None,
};
/// Alpha test of faces with an opacity map (ours, as the object lanes').
pub(super) const ALPHA_REF: u8 = 60;

/// What a load script asked for (`app:LoadCharacter`, `app:LoadAnimation`, `app:AddAnimationToCharacter`).
#[derive(Debug, Default)]
struct Requests {
    model: Option<[String; 3]>,
    animations: HashMap<String, String>,
    added: Vec<String>,
    unknown: BTreeSet<String>,
}

/// `LuaRandom` and the `app` calls during a load script. `LuaRandom(a, b)` is the exe's ([`random::Lua`]).
struct LoadHost<'a> {
    random: &'a mut random::Lua,
    /// [`Options::birdstrike`].
    birdstrike: bool,
    requests: Requests,
}

impl Host for LoadHost<'_> {
    fn call(&mut self, function: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        let text = |i: usize| args.get(i).and_then(Value::text).unwrap_or_default();
        match function {
            "LuaRandom" => {
                // `tolua_getnumber` to int (`_ftol`, truncation).
                let lo = args.first().and_then(Value::number).unwrap_or(1.0) as i32;
                let hi = args.get(1).and_then(Value::number).unwrap_or(1.0) as i32;
                let value = self.random.range(lo, hi);
                if self.birdstrike && (lo, hi) == (1, 200) {
                    return Ok(vec![Value::Number(1.0)]);
                }
                return Ok(vec![Value::Number(f64::from(value))]);
            }
            "app:LoadCharacter" | "app:LoadCharacterNoCull" => self.requests.model = Some([text(0), text(1), text(2)]),
            "app:LoadAnimation" => {
                self.requests.animations.insert(text(1), text(0));
            }
            "app:AddAnimationToCharacter" => self.requests.added.push(text(1)),
            other => {
                self.requests.unknown.insert(other.to_owned());
            }
        }
        Ok(Vec::new())
    }
}

/// A loaded model: its node tree and its skinned meshes.
#[derive(Debug)]
pub struct Model {
    pub skeleton: Skeleton,
    pub meshes: Vec<ModelMesh>,
}

/// One skinned mesh of a model: the rest vertices and skin, and the stage mesh it is drawn with (its positions
/// replaced every frame).
#[derive(Debug)]
pub struct ModelMesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub weights: Vec<sgs::SkinWeight>,
    pub skin: Skin,
    /// The skeleton node named as the mesh's own node (`Driver` for the driver), which unskinned vertices follow.
    pub node: Option<usize>,
    pub template: Mesh,
    /// When it draws (ours: a crowd figure's near and far meshes, [`super::figures`]); `Always` for the retail ones.
    pub lod: Lod,
}

/// One placed character.
#[derive(Debug, Clone)]
pub struct Spawn {
    pub id: u32,
    pub key: String,
    pub load: String,
    pub run: Option<String>,
    pub position: Vec3,
    pub degrees: Vec3,
    pub scale: f32,
    pub model: usize,
    /// Clip indices in `AddAnimationToCharacter` order.
    pub clips: Vec<usize>,
    pub role: Role,
}

/// How the stage's items fared.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub items: usize,
    pub spawned: usize,
    /// Items left out by their random group (`PickRand`, kind 1).
    pub other_variant: usize,
    /// Items whose `Load` returned other than 0 (`load_birdstrike` 199 times in 200).
    pub declined: usize,
    /// Items whose person (spectator, photographer, marshal) one of our figures stands in for ([`person`]; the
    /// retail model not loaded).
    pub people: usize,
    /// Characters of the scripted events: bird strikes (the car-flip spectators are our crowd's).
    pub scripted: usize,
    /// Items that failed to load, with the reason.
    pub failed: BTreeMap<String, usize>,
    /// Host functions the scripts called that are not modelled.
    pub unknown_calls: BTreeSet<String>,
}

/// Everything the runtime needs.
pub struct Loaded {
    pub models: Vec<Model>,
    pub clips: Vec<Clip>,
    pub spawns: Vec<Spawn>,
    pub runs: HashMap<String, Chunk>,
    pub report: Report,
    /// The stage's visibility cells.
    pub cells: Vec<super::cells::Cell>,
    /// The hand-placed people our figures stand in for ([`super::crowd`]).
    pub(super) people: Vec<Person>,
}

/// A `(2, 14)` item whose model is a person: where the stage's author put it, its turn (the model's front made ours,
/// [`person`]) and what it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Person {
    pub id: u32,
    pub kind: Kind,
    pub position: Vec3,
    pub degrees: Vec3,
    /// Turned toward the road instead of as the item (its load script missing: the items stand unturned, 0 degrees,
    /// on 125-Sardian).
    pub face_road: bool,
}

impl Loaded {
    /// Nothing loaded (ours: where the retail scripts are missing).
    pub(super) fn empty() -> Loaded {
        Loaded {
            models: Vec::new(),
            clips: Vec::new(),
            spawns: Vec::new(),
            runs: HashMap::new(),
            report: Report::default(),
            cells: Vec::new(),
            people: Vec::new(),
        }
    }
}

/// The scripts archive (the 1.02 patch's when present, else the retail one patched as 1.02), by lowercase path.
pub(super) struct Scripts {
    files: HashMap<String, Vec<u8>>,
    parsed: HashMap<String, Option<Arc<Chunk>>>,
}

impl Scripts {
    pub(super) fn open(data: &Data) -> Result<Scripts, String> {
        let path =
            data.resolve("Scripts.rbz").or_else(|| data.resolve("Root/Scripts.rbz")).ok_or("Scripts.rbz: not found")?;
        let mut zip = rbz::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut files = HashMap::new();
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().map_err(|e| e.to_string())?.to_ascii_lowercase();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            files.insert(name.replace('\\', "/"), bytes);
        }
        // The 1.02 patch's one script change: the `1a` can loads the `1b` model (the retail disc has both).
        if let Some(bytes) = files.get_mut("scripts/load_sp_redbull_can1a.lua") {
            *bytes = String::from_utf8_lossy(bytes).replace("REDBULL_CAN1a_01", "REDBULL_CAN1b_01").into_bytes();
        }
        Ok(Scripts { files, parsed: HashMap::new() })
    }

    /// Adds the `.lua` files of `dir` as `scripts/<file>`, over the archive's: a community stage's own scripts
    /// (RallySimFans's `AnimationPath`, `<stage folder>/CustomData/Scripts`; ours, RSF's lookup is not traced).
    fn overlay(&mut self, dir: &Path) {
        for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_ascii_lowercase) else { continue };
            if let (true, Ok(bytes)) = (name.ends_with(".lua"), std::fs::read(&path)) {
                self.files.insert(format!("scripts/{name}"), bytes);
            }
        }
    }

    /// `E01ResolveA` (0x43cdd0): `scripts/<folder>/<file>` when it exists, else `scripts/<file>`. Only the item path's
    /// file name counts (`CArchivePath::m_file`), so `.../SCRIPTS/NEW/X.LUA` reads `scripts/x.lua` too.
    fn resolve(&self, folder: &str, item_path: &str) -> Option<String> {
        let file = item_path.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
        let candidates = [format!("scripts/{folder}/{file}"), format!("scripts/{file}")];
        candidates.into_iter().find(|p| self.files.contains_key(p))
    }

    pub(super) fn chunk(&mut self, path: &str) -> Option<Arc<Chunk>> {
        if let Some(parsed) = self.parsed.get(path) {
            return parsed.clone();
        }
        let parsed = self.files.get(path).and_then(|bytes| lua::parse(bytes).ok()).map(Arc::new);
        self.parsed.insert(path.to_owned(), parsed.clone());
        parsed
    }
}

/// The rally's script folder for map `map`, from the 1.02 exe's table (`exe_data`). Empty when the entry is missing.
fn rally_folder(map: u32) -> String {
    let index = map / 10;
    if index > RALLY_FOLDER_LAST {
        return String::new();
    }
    exe_data::u32(RALLY_FOLDERS + 4 * index).and_then(exe_data::c_str).unwrap_or_default()
}

/// Load options (ours, for checks and captures).
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// `load_birdstrike.lua`'s `LuaRandom(1, 200)` returns 1, so every bird-strike item loads (the draw is still
    /// made, so the other draws stay the game's).
    pub birdstrike: bool,
    /// The race start's `time(NULL)` that seeds `rand()` and `LuaRandom` ([`random`]; ours: a fixed default).
    pub seed: u32,
    /// A snow stage: our crowd without the figures in summer clothes (ours, [`super::figures`]).
    pub winter: bool,
}

/// Loads the characters of stage `name` and adds their meshes and textures to `stage`: the stage's items, then the
/// characters the exe loads itself (the car-flip spectators, [`Role`]; the rescue helicopter is ours, [`crate::rescue`]).
pub fn load(data: &Data, name: &str, stage: &mut Stage, options: Options) -> Result<Loaded, String> {
    let lbs_path = rbr_formats::stage_files::file_in(&data.install().join("Maps"), name, "lbs");
    let bytes = std::fs::read(&lbs_path).map_err(|e| format!("{}: {e}", lbs_path.display()))?;
    let parsed = lbs::parse(&bytes).map_err(|e| format!("{}: {e}", lbs_path.display()))?;
    let (mut items, mut groups) = (Vec::new(), Vec::new());
    for chunk in &parsed.chunks {
        match chunk {
            lbs::Chunk::AnimationObjects(objects) => items.extend(objects.items.iter().cloned()),
            lbs::Chunk::ContainerObjects(containers) => groups.extend(containers.items.iter().map(|c| c.dwords)),
            _ => {}
        }
    }
    let map = crate::stage::sky_map(name).unwrap_or(0);
    let mut scripts = Scripts::open(data)?;
    if let Some(folder) = rbr_formats::stage_files::folder(name) {
        if let Some(path) = rbr_formats::rsf::open(folder).ok().and_then(|s| s.animation_path) {
            scripts
                .overlay(&rbr_formats::stage_files::in_dir(folder, &path).unwrap_or(folder.join(path)).join("Scripts"));
        }
    }
    let mut loader = Loader {
        folder: rally_folder(map),
        scripts,
        crt: random::CrtRand::srand(options.seed),
        random: random::Lua::new(options.seed),
        lua: Lua::new(),
        assets: Assets::new(data, stage),
        options,
        loaded: Loaded {
            models: Vec::new(),
            clips: Vec::new(),
            spawns: Vec::new(),
            runs: HashMap::new(),
            report: Report::default(),
            cells: super::cells::cells(&parsed),
            people: Vec::new(),
        },
    };
    // `PickRand` (0x445c70): each group's `{id, kind, rand() % count}`.
    let picks: HashMap<u32, (u32, u32)> =
        groups.iter().map(|&[id, kind, count]| (id, (kind, loader.crt.draw() as u32 % count.max(1)))).collect();
    // Ours: `rootpath` is set by the exe (its value is not traced); the scripts' paths are install-relative with it
    // empty. `startup.lua` defines `true` and `false` (Lua 4.0 has no booleans).
    loader.lua.set_global("rootpath", Value::Str(String::new()));
    loader.lua.set_global("true", Value::Number(1.0));
    loader.lua.set_global("false", Value::Number(0.0));

    for item in &items {
        loader.loaded.report.items += 1;
        let [id, variant, group] = item.dwords;
        // The stage loader (0x445eb0), before each item's load: an item of a kind-2 group draws `LuaRandom` without
        // repeats in its group.
        match picks.get(&group) {
            Some(&(2, _)) => loader.random.select(group),
            _ => loader.random.clear(),
        }
        // An item loads when its group is missing, not kind 1, or picked this variant.
        if let Some(&(kind, pick)) = picks.get(&group) {
            if kind == 1 && variant != pick {
                loader.loaded.report.other_variant += 1;
                continue;
            }
        }
        let load_name = String::from_utf8_lossy(item.material_a).into_owned();
        let run_name = String::from_utf8_lossy(item.material_b).into_owned();
        let [position, degrees, ..] = item.vectors;
        let placed = (Vec3::from(position), Vec3::from(degrees));
        if loader.spawn(id, &load_name, &run_name, placed, Role::Stage) {
            let run = loader.loaded.spawns.last().and_then(|s| s.run.as_deref());
            if run.is_some_and(|r| r.ends_with(BIRDSTRIKE)) {
                loader.loaded.report.scripted += 1;
            }
        }
    }
    // `E03CarFlipInit` (0x445380)'s five car-flip spectators are our crowd's ([`super::crowd`]).
    stage.textures.extend(loader.assets.textures);
    Ok(loader.loaded)
}

/// Which of our figures stands in for a load script's model (or a missing script's name) when it is a person: a
/// spectator, a photographer or a marshal (`Sgs\<rally>_spectator_00.sgs`, `_media_`, `_marshal_`, the RSF stages'
/// `male*.sgs`: the countdown marshal, the finish walkers, the time card writer); `None` for an animal, a prop or a
/// set piece's crashed driver. With it, the model's front against the item's turn about y, degrees: the
/// `*_flip.sgs` models face the other way (of the 1.02 stages' people within 12 m of the driveline, 241 of 242
/// `_flip` ones face away from it at the item's turn, 1254 of 1279 others toward it).
pub(super) fn person(model: &str) -> Option<(Kind, f32)> {
    let file = model.rsplit(['/', '\\']).next().unwrap_or(model).to_ascii_lowercase();
    let kind = if file.contains("marshal") || file.starts_with("male") {
        Kind::Marshal
    } else if file.contains("media") {
        Kind::Media
    } else if file.contains("spectator") {
        Kind::Spectator
    } else {
        return None;
    };
    Some((kind, if file.contains("_flip") { 180.0 } else { 0.0 }))
}

/// The run script of the stage's bird-strike items.
pub const BIRDSTRIKE: &str = "run_birdstrike.lua";

/// The maps `E03CarFlipInit` loads no flip spectators on: the `i32`s from 0x72ace0 to 0x72ad34 of the exe.
const NO_FLIP_MAPS: (u32, u32) = (0x0072_ACE0, 0x0072_AD34);

pub(super) fn no_flip_map(map: u32) -> bool {
    (NO_FLIP_MAPS.0..NO_FLIP_MAPS.1).step_by(4).any(|at| exe_data::u32(at) == Some(map))
}

/// What a character is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A stage `(2, 14)` item.
    Stage,
    /// Car-flip spectator `n` of five (`load_car_flip<n + 1>.lua`, impl +0xcc + 4n).
    Flip(usize),
}

/// The state of one load.
struct Loader<'a> {
    folder: String,
    scripts: Scripts,
    crt: random::CrtRand,
    random: random::Lua,
    lua: Lua,
    assets: Assets<'a>,
    options: Options,
    loaded: Loaded,
}

impl Loader<'_> {
    /// Runs one load script and spawns its character (`E03AnimImpl::LoadAnim`, 0x445090); false when it is
    /// declined or fails (counted in the report).
    fn spawn(&mut self, id: u32, load_name: &str, run_name: &str, placed: (Vec3, Vec3), role: Role) -> bool {
        match self.try_spawn(id, load_name, run_name, placed, role) {
            Ok(Some(spawn)) => {
                self.loaded.spawns.push(spawn);
                self.loaded.report.spawned += 1;
                true
            }
            Ok(None) => false,
            Err(reason) => {
                *self.loaded.report.failed.entry(reason).or_default() += 1;
                false
            }
        }
    }

    fn try_spawn(
        &mut self,
        id: u32,
        load_name: &str,
        run_name: &str,
        (position, degrees): (Vec3, Vec3),
        role: Role,
    ) -> Result<Option<Spawn>, String> {
        let Some(load_path) = self.scripts.resolve(&self.folder, load_name) else {
            // Ours: a missing load script whose own name is a person's (RSF's `Generic Objects` spectators, not
            // installed with the stage) is our figure too, its `Load` not run.
            if let Some((kind, _)) = person(load_name).filter(|_| role == Role::Stage) {
                self.loaded.report.people += 1;
                self.loaded.people.push(Person { id, kind, position, degrees, face_road: true });
                return Ok(None);
            }
            return Err(format!("no load script {load_name}"));
        };
        let run_path = self.scripts.resolve(&self.folder, run_name);
        let chunk = self.scripts.chunk(&load_path).ok_or_else(|| format!("{load_path} does not parse"))?;
        let birdstrike = self.options.birdstrike;
        let mut host = LoadHost { random: &mut self.random, birdstrike, requests: Requests::default() };
        self.lua.run(&chunk, &mut host).map_err(|e| format!("{load_path}: {e}"))?;
        let key = format!("{}_{id}", self.lua.global("name").and_then(Value::text).unwrap_or_default());
        let result = match self.lua.call("Load", &[Value::Str(key.clone())], &mut host) {
            Some(Ok(values)) => values.first().and_then(Value::number),
            Some(Err(e)) => return Err(format!("{load_path}: {e}")),
            None => None,
        };
        let requests = host.requests;
        self.loaded.report.unknown_calls.extend(requests.unknown.iter().cloned());
        if result != Some(0.0) {
            self.loaded.report.declined += 1;
            return Ok(None);
        }
        // Ours: a person is one of our figures where the item stands ([`super::crowd`]); the script has drawn its
        // numbers, so the other items' picks stay the game's.
        if let Some((kind, front)) = requests.model.as_ref().and_then(|m| person(&m[0])).filter(|_| role == Role::Stage)
        {
            self.loaded.report.people += 1;
            self.loaded.people.push(Person {
                id,
                kind,
                position,
                degrees: degrees + Vec3::Y * front,
                face_road: false,
            });
            return Ok(None);
        }
        let scale = self.lua.global("scale").and_then(Value::number).unwrap_or(1.0) as f32;
        let model_paths = requests.model.ok_or_else(|| format!("{load_path}: no model"))?;
        let model = self.assets.model(&model_paths, &mut self.loaded.models)?;
        let mut clips = Vec::new();
        for clip_name in &requests.added {
            let Some(sga_path) = requests.animations.get(clip_name) else { continue };
            match self.assets.clip(model, sga_path, &self.loaded.models, &mut self.loaded.clips) {
                Ok(clip) => clips.push(clip),
                Err(e) => *self.loaded.report.failed.entry(e).or_default() += 1,
            }
        }
        if clips.is_empty() {
            return Err(format!("{load_path}: no clip"));
        }
        if let Some(run_path) = &run_path {
            if let Some(chunk) = self.scripts.chunk(run_path) {
                self.loaded.runs.entry(run_path.clone()).or_insert_with(|| (*chunk).clone());
            }
        }
        Ok(Some(Spawn {
            id,
            key,
            load: load_path,
            run: run_path.filter(|p| self.loaded.runs.contains_key(p)),
            position,
            degrees,
            scale,
            model,
            clips,
            role,
        }))
    }
}

/// The parts of a skinned or static model mesh that its drawn mesh takes.
#[derive(Clone, Copy)]
struct Geometry<'m> {
    /// The mesh's node name: its section of the model's `.ini`.
    name: &'m str,
    vertices: &'m [sgc::Vertex],
    uvs: &'m [[f32; 2]],
    triangles: &'m [[u16; 3]],
    faces: &'m [sgc::Face],
}

impl<'m> Geometry<'m> {
    fn of(
        name: &'m str,
        vertices: &'m [sgc::Vertex],
        uvs: &'m [[f32; 2]],
        triangles: &'m [[u16; 3]],
        faces: &'m [sgc::Face],
    ) -> Geometry<'m> {
        Geometry { name, vertices, uvs, triangles, faces }
    }
}

/// A static mesh of a character model as a mesh skinned whole to its node: the rest
/// vertices are placed as the car loader places a part ([`crate::coords::part_to_car`]) and follow the node's pose
/// from its bind matrix in the node table. Ours: how LocoMotion moves a static mesh with its node is not traced.
fn rigid(skeleton: &Skeleton, table: &sgs::Hierarchy, mesh: &sgc::Mesh, template: Mesh) -> ModelMesh {
    let place = crate::coords::part_to_car(mesh.node.world, mesh.node.transform.words());
    let node = skeleton.find(&mesh.node.name);
    let bind = node.map_or(place, |n| crate::coords::affine(table.nodes[n].world));
    let weight =
        sgs::SkinWeight { weights: [1.0, 0.0, 0.0, 0.0], offsets: [0, sgs::NO_BONE, sgs::NO_BONE, sgs::NO_BONE] };
    ModelMesh {
        positions: mesh.vertices.iter().map(|v| place.transform_point3(Vec3::from(v.position))).collect(),
        normals: mesh
            .vertices
            .iter()
            .map(|v| place.transform_vector3(Vec3::from(v.normal)).normalize_or_zero())
            .collect(),
        weights: vec![weight; mesh.vertices.len()],
        skin: Skin { nodes: vec![node], inverse_bind: vec![bind.inverse()], missing: usize::from(node.is_none()) },
        node,
        template,
        lod: Lod::Always,
    }
}

/// Model, clip and texture caches.
pub(super) struct Assets<'a> {
    data: &'a Data,
    models: HashMap<String, usize>,
    clips: HashMap<(usize, String), usize>,
    texture_keys: HashMap<String, TextureRef>,
    pub(super) textures: BTreeMap<TextureRef, StageTexture>,
    /// The first character texture index free in the stage the textures go to: the stage characters and the crew
    /// load separately, and a shared index would replace the other's texture.
    first_texture: u32,
}

impl<'a> Assets<'a> {
    pub(super) fn new(data: &'a Data, stage: &Stage) -> Assets<'a> {
        let taken = stage.textures.keys().filter(|key| key.set == TextureSet::Character);
        Assets {
            data,
            models: HashMap::new(),
            clips: HashMap::new(),
            texture_keys: HashMap::new(),
            textures: BTreeMap::new(),
            first_texture: taken.map(|key| key.index + 1).max().unwrap_or(0),
        }
    }

    fn read(&self, dos_path: &str) -> Result<Vec<u8>, String> {
        let path = self.data.resolve(dos_path).ok_or_else(|| format!("{dos_path}: not found"))?;
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn ini(&self, dos_path: &str) -> Result<Vec<ini::Section>, String> {
        let bytes = self.read(dos_path)?;
        ini::parse(&String::from_utf8_lossy(&bytes)).map_err(|e| format!("{dos_path}: line {}: {}", e.line, e.message))
    }

    /// A model `[sgs, ini, shaders ini]`, loaded once.
    pub(super) fn model(&mut self, paths: &[String; 3], models: &mut Vec<Model>) -> Result<usize, String> {
        let key = paths[0].to_ascii_lowercase();
        if let Some(&index) = self.models.get(&key) {
            return Ok(index);
        }
        let bytes = self.read(&paths[0])?;
        let parsed = sgs::parse(&bytes).map_err(|e| format!("{}: {e}", paths[0]))?;
        let table = parsed
            .elements
            .iter()
            .find_map(|e| if let sgs::Element::Hierarchy(h) = e { Some(h) } else { None })
            .ok_or_else(|| format!("{}: no node table", paths[0]))?;
        let skeleton = Skeleton::new(table);
        let faces = self.ini(&paths[1]).unwrap_or_default();
        let materials = self.ini(&paths[2]).unwrap_or_default();
        let mut meshes = Vec::new();
        for element in &parsed.elements {
            match element {
                sgs::Element::SkinnedMesh(mesh) => {
                    let geometry =
                        Geometry::of(&mesh.node.name, &mesh.vertices, &mesh.uvs, &mesh.triangles, &mesh.faces);
                    let template = self.template(geometry, &faces, &materials);
                    meshes.push(ModelMesh {
                        positions: mesh.vertices.iter().map(|v| Vec3::from(v.position)).collect(),
                        normals: mesh.vertices.iter().map(|v| Vec3::from(v.normal)).collect(),
                        weights: mesh.skin.weights.clone(),
                        skin: Skin::bind(&skeleton, &mesh.skin),
                        node: skeleton.find(&mesh.node.name),
                        template,
                        lod: Lod::Always,
                    });
                }
                sgs::Element::StaticMesh(mesh) => {
                    let geometry =
                        Geometry::of(&mesh.node.name, &mesh.vertices, &mesh.uvs, &mesh.triangles, &mesh.faces);
                    let template = self.template(geometry, &faces, &materials);
                    meshes.push(rigid(&skeleton, table, mesh, template));
                }
                _ => {}
            }
        }
        if meshes.is_empty() {
            return Err(format!("{}: no mesh", paths[0]));
        }
        models.push(Model { skeleton, meshes });
        self.models.insert(key, models.len() - 1);
        Ok(models.len() - 1)
    }

    /// An `.sga` bound to a model's tree, loaded once per model.
    pub(super) fn clip(
        &mut self,
        model: usize,
        dos_path: &str,
        models: &[Model],
        clips: &mut Vec<Clip>,
    ) -> Result<usize, String> {
        let key = (model, dos_path.to_ascii_lowercase());
        if let Some(&index) = self.clips.get(&key) {
            return Ok(index);
        }
        let bytes = self.read(dos_path)?;
        let elements = sga::parse(&bytes).map_err(|e| format!("{dos_path}: {e}"))?;
        clips.push(Clip::bind(&models[model].skeleton, &elements));
        self.clips.insert(key, clips.len() - 1);
        Ok(clips.len() - 1)
    }

    /// The mesh drawn for a model mesh: its vertices with texture coordinates (positions set each frame), one draw
    /// per face with the texture its material names (`FaceBlock<N>_Material` in the mesh's section of the model's
    /// `.ini`, else its first section; the `<material>_diffuse_bitmap` file in `SGS/textures`).
    fn template(&mut self, mesh: Geometry<'_>, faces: &[ini::Section], materials: &[ini::Section]) -> Mesh {
        let block = faces.iter().find(|s| s.name == mesh.name).or(faces.first());
        let mut indices = Vec::new();
        let mut draws = Vec::new();
        for (n, face) in mesh.faces.iter().enumerate() {
            let material = block
                .and_then(|s| s.get(&format!("FaceBlock{n}_Material")))
                .map(str::to_owned)
                .unwrap_or_else(|| face.name.clone());
            let section = materials.iter().find(|s| s.name == material);
            let opacity = section.and_then(|s| s.get("OpacityChannel")).is_some_and(|v| v.eq_ignore_ascii_case("true"));
            let file = materials
                .iter()
                .find(|s| s.name == format!("{material}_diffuse_bitmap"))
                .and_then(|s| s.get("Filename"))
                .map(|f| f.trim().to_owned());
            let texture = file.map(|f| self.texture(&f));
            let start = face.start_index as usize / 3;
            let Some(triangles) = mesh.triangles.get(start..start + face.prim_count as usize) else { continue };
            let first = indices.len();
            for tri in triangles {
                if tri.iter().all(|&i| usize::from(i) < mesh.vertices.len()) {
                    indices.extend(tri.map(u32::from));
                }
            }
            if indices.len() > first {
                draws.push(Draw {
                    indices: first..indices.len(),
                    state: draw_state(texture, opacity),
                    lod: Lod::Always,
                });
            }
        }
        let vertices = mesh
            .vertices
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let uv = mesh.uvs.get(i).copied().unwrap_or([0.0; 2]);
                Vertex {
                    position: v.position,
                    color: [255, 255, 255, 255],
                    uv0: uv,
                    uv1: uv,
                    uv2: [0.0; 2],
                    normal: v.normal,
                    specular: [0.0; 3],
                    occlusion: 0.0,
                    sky_dir: 0,
                    bounce: [0; 2],
                    wet: 0.0,
                    edge: 0.0,
                }
            })
            .collect();
        Mesh {
            layer: Layer::Solid,
            anchor: Anchor::World,
            bounds: Some(Bounds { center: Vec3::ZERO, half_extent: Vec3::ONE }),
            cell: None,
            vertices,
            indices,
            draws,
            sun_cascades: true,
        }
    }

    /// A texture of `SGS/textures`, loaded once; a missing one keeps its key with no image (drawn plain).
    fn texture(&mut self, file: &str) -> TextureRef {
        let request = format!("SGS\\textures\\{file}");
        if let Some(&key) = self.texture_keys.get(&request.to_ascii_lowercase()) {
            return key;
        }
        let key = TextureRef { set: TextureSet::Character, index: self.first_texture + self.texture_keys.len() as u32 };
        let image = self.read(&request).ok().filter(|bytes| dds::parse(bytes).is_ok()).map(Image::Dds);
        self.texture_keys.insert(request.to_ascii_lowercase(), key);
        self.textures.insert(key, StageTexture { request, image, glow: None });
        key
    }

    /// A texture of one colour under `name` (ours, not a game file), made once.
    pub(super) fn plain(&mut self, name: &str, colour: [u8; 4]) -> TextureRef {
        self.ours(name, Image::Solid(colour))
    }

    /// A texture of ours (not a game file) under `name`, made once (no file read): the crowd's images.
    pub(super) fn ours(&mut self, name: &str, image: Image) -> TextureRef {
        if let Some(&key) = self.texture_keys.get(&format!("ours:{name}")) {
            return key;
        }
        let key = TextureRef { set: TextureSet::Character, index: self.first_texture + self.texture_keys.len() as u32 };
        self.texture_keys.insert(format!("ours:{name}"), key);
        self.textures.insert(key, StageTexture { request: name.to_owned(), image: Some(image), glow: None });
        key
    }
}

fn draw_state(texture: Option<TextureRef>, opacity: bool) -> DrawState {
    DrawState {
        textures: [texture, None],
        address: [Address::Wrap; 2],
        second_texture: false,
        alpha_ref: opacity.then_some(ALPHA_REF),
        mip_bias: false,
        ground: false,
        grass: None,
        cull_back: !opacity,
        blend: false,
        depth_test: true,
        depth_write: true,
        shade: Some(SHADE),
        specular: None,
        surface: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_by_their_model_or_script() {
        assert_eq!(person("Sgs\\ho_marshal_02.sgs"), Some((Kind::Marshal, 0.0)));
        assert_eq!(person("Sgs\\us_media_02_flip.sgs"), Some((Kind::Media, 180.0)));
        assert_eq!(person("Sgs\\male_01.sgs"), Some((Kind::Marshal, 0.0)));
        assert_eq!(person("MAPS/GENERIC OBJECTS/SCRIPTS/load_spectator_standard_01.lua"), Some((Kind::Spectator, 0.0)));
        assert_eq!(person("Sgs\\deer_01.sgs"), None);
        assert_eq!(person("Sgs\\crashdriver_male_0.sgs"), None);
    }
}
