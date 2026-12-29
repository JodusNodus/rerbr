//! The collision the game bakes for a stage (`BakedDataContainer`): the triangles the car drives on and hits, and the
//! simple shapes (tree trunks), each with its physical material. The layout and its evidence: `notes/acr.md`,
//! "Collision".
use crate::content::Content;
use crate::frame::{self, collision, transform};
use crate::level::Levels;
use crate::package::{Object, Package};
use crate::props::{floats, words, Props, Value};
use std::sync::Arc;

/// A mesh the car touches, in the stage's world.
pub struct Mesh {
    pub positions: Vec<[f64; 3]>,
    pub indices: Vec<u32>,
    /// The name of its physical material (`PM_SurfaceTarmacSmooth`); empty for none.
    pub surface: Arc<str>,
    /// The object it was made of, where the bake says it.
    pub owner: Arc<str>,
}

/// An upright trunk, post or round thing.
pub struct Capsule {
    /// The ends of its axis, in the stage's world.
    pub ends: [[f64; 3]; 2],
    pub radius: f64,
    pub surface: Arc<str>,
}

/// A box: the corners of one side, around, then those over them.
pub struct Block {
    pub corners: [[f64; 3]; 8],
    pub surface: Arc<str>,
}

#[derive(Default)]
pub struct Baked {
    pub meshes: Vec<Mesh>,
    pub capsules: Vec<Capsule>,
    pub blocks: Vec<Block>,
}

/// The package of the stage's baked data. The level's track object names it, in a blueprint's own layout; the name is in
/// the level's table, and the game's and the mods' bakes all end the same.
fn package_of<'l>(content: &Content, levels: &'l Levels) -> Option<&'l str> {
    let names = &levels.loaded.first()?.package.tables.names;
    names.iter().map(|n| &**n).find(|n| n.ends_with("BakedData") && n.starts_with('/') && content.has(n))
}

/// The name of the actor it was made of, in its level (`PersistentLevel.StaticMeshActor_3`).
fn owner(p: &Props) -> Arc<str> {
    match p.get("Owner") {
        Some(Value::Soft(_, inner)) => inner.rsplit('.').next().unwrap_or_default().into(),
        _ => "".into(),
    }
}

fn surface(p: &Props) -> Arc<str> {
    let path = p.object("PhysMaterial").and_then(Object::package);
    path.map_or("", |p| p.rsplit('/').next().unwrap_or_default()).into()
}

/// The numbers of the colliders that are there with the data `layers` on, of `count` in all.
fn on(p: &Props, map: &str, layers: &[Arc<str>], count: usize) -> Vec<usize> {
    let Some(Value::Map(map)) = p.get(map) else { return Vec::new() };
    let mut out = Vec::new();
    for (key, strides) in map {
        let key = key.text();
        // `None` holds what lies in no layer.
        if key != "None" && !layers.iter().any(|l| **l == *key) {
            continue;
        }
        for stride in strides.structure().map_or(&[][..], |s| s.items("Values")).iter().filter_map(Value::structure) {
            let first = stride.number("Index", 0.) as usize;
            let end = first.saturating_add(stride.number("CollidersNum", 0.) as usize).min(count);
            out.extend(first..end);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The baked collision of the loaded levels.
pub fn read(content: &Content, levels: &Levels) -> Result<Baked, String> {
    let path = package_of(content, levels).ok_or("the stage has no baked collision")?;
    let package = Package::open(content, path)?;
    let at = package.first("BakedDataContainer").ok_or_else(|| format!("{path}: no baked collision in it"))?;
    let data = package.data(at)?;
    let (p, _) = package.props(at, &data)?;
    let mut out = Baked::default();
    let meshes = p.items("BakedMeshCollisionData");
    for at in on(&p, "DataLayerToMeshCollisionDataIndices", &levels.layers, meshes.len()) {
        let Some(m) = meshes[at].structure() else { continue };
        let numbers: Vec<f32> = floats(m.numbers("Positions")).collect();
        let positions: Vec<[f64; 3]> = numbers.chunks_exact(3).map(|p| collision([p[0], p[1], p[2]])).collect();
        let indices: Vec<u32> = words(m.numbers("Indices")).collect();
        if indices.iter().any(|i| *i as usize >= positions.len()) {
            return Err(format!("{path}: triangles outside their mesh"));
        }
        out.meshes.push(Mesh { positions, indices, surface: surface(m), owner: owner(m) });
    }
    let simple = p.items("BakedSimpleCollisionData");
    for at in on(&p, "DataLayerToSimpleCollisionDataIndices", &levels.layers, simple.len()) {
        let Some(s) = simple[at].structure() else { continue };
        for c in s.items("Capsules").iter().filter_map(Value::structure) {
            let at = transform(c.vector("Center", [0.; 3]), c.vector("Rotation", [0.; 3]), [1.; 3]);
            let half = c.number("Length", 0.) / 2.;
            out.capsules.push(Capsule {
                ends: [-half, half].map(|z| frame::world(frame::point(&at, [0., 0., z]))),
                radius: c.number("Radius", 0.) / 100.,
                surface: surface(s),
            });
        }
        for c in s.items("Spheres").iter().filter_map(Value::structure) {
            let at = frame::world(c.vector("Center", [0.; 3]));
            out.capsules.push(Capsule { ends: [at; 2], radius: c.number("Radius", 0.) / 100., surface: surface(s) });
        }
        for b in s.items("Boxes").iter().filter_map(Value::structure) {
            let at = transform(b.vector("Center", [0.; 3]), b.vector("Rotation", [0.; 3]), [1.; 3]);
            let half = ["X", "Y", "Z"].map(|side| b.number(side, 0.) / 2.);
            out.blocks.push(Block {
                corners: std::array::from_fn(|i| {
                    let [x, y] = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]][i % 4];
                    let z = if i < 4 { -1. } else { 1. };
                    frame::world(frame::point(&at, [x * half[0], y * half[1], z * half[2]]))
                }),
                surface: surface(s),
            });
        }
    }
    Ok(out)
}
