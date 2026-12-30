//! What is drawn: the levels' ground sections and static meshes as the stage's triangles and instances, with their
//! materials.
use crate::content::Content;
use crate::frame::{determinant, direction, point, scale, turn, world, Matrix};
use crate::layer::Details;
use crate::level::{self, Bend, Drawn, Levels, Section};
use crate::look::{Look, Mapping};
use crate::mesh::{self, Level, StaticMesh};
use crate::mixture::{Mixture, Spread};
use crate::package::{Object, Package};
use rbr_btb::people::{Figure, Role};
use rbr_btb_writer::assembly::Corners;
use rbr_btb_writer::control::Control;
use rbr_btb_writer::convert::{prop_range, Instanced, Material, Model, Placed, PROP_REACH};
use rbr_btb_writer::geometry::Triangle;
use rbr_btb_writer::road::Line;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

/// The side of the tiles the ground is written in, metres: one draw a tile, not one a scenery cell (`notes/btb.md`).
const GROUND_CELL: f64 = 512.;
/// A model of `t` triangles is drawn no farther than this over the square root of `t` where it stands
/// [`MANY`] times or more, or has a coarser level to follow.
const COST: f64 = 60_000.;
const MANY: usize = 16;
/// A model is kept this many times as far as the game keeps it: past that the game shows a tree by the picture of the
/// side it is seen from, and we by a card that is the same from everywhere. A guess.
const PATIENCE: f64 = 2.;
/// The renderer draws an object half as far again as a stage asks (`rbr_render::stage::btb`'s `REACH`): the game's own
/// distances are divided by it.
const REACH: f64 = 1.5;
/// The steps of the course the props' distance to it is measured from, metres.
const STEP: f64 = 25.;

#[derive(Default)]
pub struct Scenery {
    pub materials: Vec<Material>,
    pub drawn: Vec<Triangle>,
    /// The paint and coordinates of the first drawn triangles, those of the mixed materials
    /// ([`crate::mixture`]).
    pub layer: Vec<Corners>,
    pub instanced: Instanced,
    pub people: Vec<Figure>,
}

/// Someone standing at `at`, their feet at its origin.
fn figure(role: Role, at: &Matrix) -> Figure {
    let [u, v, _] = direction(unit(turn(at, [0., 1., 0.]))).map(f64::from);
    Figure { role, position: world(point(at, [0.; 3])), facing: [u, v] }
}

/// A material as a component names it: one inside a level by the level's number, else by its package.
type Named = (Option<usize>, Object);

fn named(object: &Object, level: usize) -> Named {
    (matches!(object, Object::Export(_)).then_some(level), object.clone())
}

/// The materials in use, each drawn over one range a material of the stage.
struct Palette {
    looks: Vec<Look>,
    of: HashMap<Named, usize>,
    /// By look, range and whether the models drawn as instances use it: those have no layers of their own.
    slots: BTreeMap<(usize, u64, u64, bool), u32>,
    materials: Vec<Material>,
}

/// The look of what has no material.
const NONE: usize = 0;

impl Palette {
    fn new(content: &Content, levels: &Levels, used: Vec<Named>) -> Result<Palette, String> {
        let read = crate::parallel(&used, |(level, object)| {
            let package = levels.loaded.get(level.unwrap_or(0)).map(|l| &l.package);
            crate::material::read(content, package, object).map(|m| Look::of(&m))
        });
        let mut looks = vec![Look::of(&crate::material::Material::default())];
        let mut of = HashMap::new();
        for (name, look) in used.into_iter().zip(read) {
            of.insert(name, looks.len());
            looks.push(look?);
        }
        Ok(Palette { looks, of, slots: BTreeMap::new(), materials: Vec::new() })
    }

    fn look(&self, object: Option<&Object>, level: usize) -> usize {
        object.and_then(|o| self.of.get(&named(o, level))).copied().unwrap_or(NONE)
    }

    /// The stage's material of `look`, drawn from `from` metres to `to`; 0 for as far as is seen.
    fn slot(&mut self, look: usize, from: f64, to: f64, cell: f64, instanced: bool) -> u32 {
        *self.slots.entry((look, from as u64, to as u64, instanced)).or_insert_with(|| {
            self.materials.push(Material {
                name: format!("{look}@{from}-{to}"),
                transparent: self.looks[look].transparent,
                one_sided: self.looks[look].one_sided,
                measured: true,
                water: self.looks[look].water,
                range: (to > 0.).then_some(to),
                lod_in: from,
                cell,
                ..Material::default()
            });
            self.materials.len() as u32 - 1
        })
    }

    /// The materials with their textures, each look's read once. `spread`: the ground and the coordinates the looks of the
    /// mixed materials cover.
    fn finish(
        mut self,
        content: &Content,
        spread: &HashMap<usize, Spread>,
        control: &Control,
    ) -> Result<Vec<Material>, String> {
        let mut used: Vec<usize> = self.slots.keys().map(|(look, ..)| *look).collect();
        used.dedup();
        let looks = || used.iter().map(|&at| &self.looks[at]);
        let grounds = looks().filter_map(|l| l.ground.as_ref()).flat_map(|g| g.layers());
        let mixed = looks().filter_map(|l| l.mixture.as_ref()).flat_map(|m| m.layers());
        let details = Details::read(content, grounds.chain(mixed), control);
        let read = crate::parallel(&used, |&at| -> Result<Material, String> {
            control.check()?;
            let look = &self.looks[at];
            let failed = |e: String| control.say(&format!("a texture is not drawn: {e}"));
            if let Some(ground) = &look.ground {
                match ground.read(content, &details) {
                    Ok((dds, layers)) => {
                        return Ok(Material { dds: Some(dds), layers: Some(layers), ..Material::default() });
                    }
                    Err(e) => failed(e),
                }
            }
            let mixed = look.mixture.as_ref().and_then(|mixture| {
                let none = Spread::default();
                mixture.read(content, &details, spread.get(&at).unwrap_or(&none)).map_err(failed).ok()
            });
            let (picture, layers) = mixed.map_or((None, None), |(picture, layers)| (picture, Some(layers)));
            if picture.is_some() {
                return Ok(Material { dds: picture, layers, ..Material::default() });
            }
            let colour = look.dds(content).unwrap_or_else(|e| {
                failed(e);
                None
            });
            let normal = look.normal_dds(content).unwrap_or_else(|e| {
                failed(e);
                None
            });
            let dds = colour.unwrap_or_else(|| rbr_btb_writer::textures::flat(look.flat));
            Ok(Material { dds: Some(dds.into()), normal: normal.map(Arc::new), layers, ..Material::default() })
        });
        let maps: BTreeMap<usize, Result<Material, String>> = used.into_iter().zip(read).collect();
        for ((look, ..), slot) in &self.slots {
            let maps = maps[look].as_ref().map_err(String::clone)?;
            let material = &mut self.materials[*slot as usize];
            material.dds = maps.dds.clone();
            material.normal = maps.normal.clone();
            material.layers = maps.layers.clone();
        }
        Ok(self.materials)
    }
}

/// `uv`: the mesh's first and second coordinates there.
fn mapped(mapping: Mapping, uv: [[f32; 2]; 2], at: [f64; 3]) -> [f32; 2] {
    let placed =
        |uv: [f32; 2], scale: [f32; 2], offset: [f32; 2]| [uv[0] * scale[0] + offset[0], uv[1] * scale[1] + offset[1]];
    match mapping {
        Mapping::Mesh { scale, offset } => placed(uv[0], scale, offset),
        Mapping::Second { scale, offset } => placed(uv[1], scale, offset),
        Mapping::Plan(size) => [at[0], -at[1]].map(|v| (v / f64::from(size)) as f32),
    }
}

/// The corners of a triangle of the game's in the stage's winding, which is the other one seen in the game's mirrored
/// world; a mirrored placement has turned it already.
fn wound(t: &[u32], mirrored: bool) -> [usize; 3] {
    if mirrored { [t[0], t[1], t[2]] } else { [t[0], t[2], t[1]] }.map(|i| i as usize)
}

/// The triangles of one material, with their corners' paint and coordinates where it is a mixed one.
#[derive(Default)]
struct Faces {
    triangles: Vec<Triangle>,
    corners: Vec<Corners>,
}

/// A vertex as it is drawn: its place and normal on the stage, its coordinates and its paint.
struct Corner {
    pos: [f64; 3],
    normal: [f32; 3],
    uv: [[f32; 2]; 2],
    colour: [u8; 4],
}

impl Faces {
    fn new(look: &Look, slot: u32, corners: impl Iterator<Item = [Corner; 3]>) -> Faces {
        let mut out = Faces::default();
        for c in corners {
            if let Some(mixture) = &look.mixture {
                out.corners.push(Corners {
                    uv: c.each_ref().map(|c| c.uv[0]),
                    weights: c.each_ref().map(|c| mixture.weights(c.colour)),
                });
            }
            out.triangles.push(Triangle {
                pos: c.each_ref().map(|c| c.pos),
                uv: c.each_ref().map(|c| mapped(look.mapping, c.uv, c.pos)),
                normal: c.each_ref().map(|c| c.normal),
                material: Some(slot),
            });
        }
        out
    }

    /// Adds what the triangles cover, and with `places` where they lie.
    fn spread(&self, over: &mut Spread, places: bool) {
        use rbr_btb_writer::geometry::{cross, length, sub};
        for (t, c) in self.triangles.iter().zip(&self.corners) {
            let side = |k: usize| [0, 1].map(|i| f64::from(c.uv[k][i] - c.uv[0][i]));
            let ([a, b], [d, e]) = (side(1), side(2));
            let area = length(cross(sub(t.pos[1], t.pos[0]), sub(t.pos[2], t.pos[0])));
            over.covered[0] += area;
            over.covered[1] += (a * e - b * d).abs();
            if places {
                over.places.push(([0, 1].map(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.), area));
            }
        }
    }
}

fn section(s: &Section, look: &Look, slot: u32) -> Faces {
    let mirrored = determinant(&s.at) < 0.;
    let corner = |i: usize| {
        let v = &s.vertices[i];
        Corner {
            pos: world(point(&s.at, v.position.map(f64::from))),
            normal: direction(unit(turn(&s.at, v.normal.map(f64::from)))),
            uv: [v.uv[0], v.uv[1]],
            colour: v.colour,
        }
    };
    let whole = s.indices.chunks_exact(3).filter(|t| t.iter().all(|i| (*i as usize) < s.vertices.len()));
    Faces::new(look, slot, whole.map(|t| wound(t, mirrored).map(corner)))
}

fn unit(d: [f64; 3]) -> [f64; 3] {
    let l = rbr_btb_writer::geometry::length(d);
    if l > 1e-9 {
        d.map(|v| v / l)
    } else {
        [0., 0., 1.]
    }
}

/// The transform of the slice of a bent mesh at `t` of its length (0 to 1), its axes in the mesh's own order.
fn slice(b: &Bend, t: f64) -> Matrix {
    use rbr_btb_writer::geometry::{cross, dot};
    let ([a, d], [u, v]) = (b.position, b.tangent);
    let (t2, t3) = (t * t, t * t * t);
    let on =
        |h: [f64; 4]| -> [f64; 3] { std::array::from_fn(|k| h[0] * a[k] + h[1] * u[k] + h[2] * d[k] + h[3] * v[k]) };
    let at = on([2. * t3 - 3. * t2 + 1., t3 - 2. * t2 + t, 3. * t2 - 2. * t3, t3 - t2]);
    let along = unit(on([6. * t2 - 6. * t, 3. * t2 - 4. * t + 1., 6. * t - 6. * t2, 3. * t2 - 2. * t]));
    let mix = |p: [f64; 2]| p[0] + (p[1] - p[0]) * t;
    let up = if dot(b.up, along).abs() > 0.9999 { [1., 0., 0.] } else { b.up };
    let (x, (s, c)) = (unit(cross(up, along)), mix(b.roll).sin_cos());
    let y = unit(cross(along, x));
    let at: [f64; 3] = std::array::from_fn(|k| {
        at[k] + mix([b.offset[0][0], b.offset[1][0]]) * x[k] + mix([b.offset[0][1], b.offset[1][1]]) * y[k]
    });
    let (wide, high) = (mix([b.scale[0][0], b.scale[1][0]]), mix([b.scale[0][1], b.scale[1][1]]));
    let across = std::array::from_fn(|k| (c * x[k] - s * y[k]) * wide);
    let upward = std::array::from_fn(|k| (c * y[k] + s * x[k]) * high);
    let row = |v: [f64; 3]| [v[0], v[1], v[2], 0.];
    let mut m = [[0., 0., 0., 1.]; 4];
    m[b.axis] = row(along);
    m[(b.axis + 1) % 3] = row(across);
    m[(b.axis + 2) % 3] = row(upward);
    m[3] = [at[0], at[1], at[2], 1.];
    m
}

/// A static mesh with what its placements need of it.
struct Shape {
    mesh: StaticMesh,
    /// Its longest side, metres, and its extent along each axis, centimetres.
    side: f64,
    extent: [[f64; 2]; 3],
    /// The middle of its extent, centimetres.
    middle: [f64; 3],
}

impl Shape {
    fn new(mesh: StaticMesh) -> Shape {
        let mut extent = [[f64::MAX, f64::MIN]; 3];
        for p in mesh.levels.first().map_or(&[][..], |l| &l.positions) {
            for k in 0..3 {
                extent[k] = [extent[k][0].min(p[k].into()), extent[k][1].max(p[k].into())];
            }
        }
        let side = extent.iter().map(|[a, b]| (b - a).max(0.)).fold(0., f64::max) / 100.;
        let middle = extent.map(|[a, b]| if a < b { (a + b) / 2. } else { 0. });
        Shape { mesh, side, extent, middle }
    }
}

fn triangles(level: &Level) -> usize {
    level.sections.iter().map(|s| s.triangles).sum()
}

/// The placements of a mesh with the same materials over the same reach, mirrored or not.
struct Group {
    shape: Arc<Shape>,
    /// The look of each of the mesh's material slots.
    looks: Vec<usize>,
    reach: f64,
    /// How near its nearest placement comes to the course, metres.
    near: f64,
    /// The largest scale of its placements.
    scale: f64,
    mirrored: bool,
    places: Vec<Matrix>,
    bend: Option<Bend>,
}

/// From and to where each level of a mesh is drawn, metres: those seen from the course.
fn spans(group: &Group, palette: &Palette) -> Vec<(usize, f64, f64)> {
    let levels = &group.shape.mesh.levels;
    let shown = |l: &Level| {
        let looks = l.sections.iter().map(|s| group.looks.get(s.material).copied().unwrap_or(NONE));
        !l.sections.is_empty() && looks.into_iter().all(|at| !palette.looks[at].hidden)
    };
    let usable: Vec<usize> = (0..levels.len()).filter(|&i| shown(&levels[i])).collect();
    let mut out = Vec::new();
    let mut from = 0.;
    for (n, &at) in usable.iter().enumerate() {
        let next = usable.get(n + 1);
        let change = next.and_then(|next| group.shape.mesh.sizes.change(at, *next));
        let cost = COST / (triangles(&levels[at]).max(1) as f64).sqrt();
        let to = match change {
            Some(far) => group.reach.min(prop_range(far * group.scale * PATIENCE / REACH)),
            None if next.is_none() && group.places.len() < MANY => group.reach,
            None => group.reach.min(prop_range(cost)),
        };
        if to > from {
            if to * REACH >= group.near {
                out.push((at, from, to));
            }
            from = to;
        }
    }
    out
}

/// The `.xform` of a placement `m` of a model written about its own origin: `m` between the BTB mesh's axes, which are
/// the game's x, z and -y ([`world`], and height second).
fn xform(m: &Matrix) -> [f32; 16] {
    const AXES: [(usize, f64); 3] = [(0, 1.), (2, 1.), (1, -1.)];
    std::array::from_fn(|n| match (n / 4, n % 4) {
        (3, 3) => 1.,
        (_, 3) => 0.,
        (3, j) => (AXES[j].1 * m[3][AXES[j].0] / 100.) as f32,
        (i, j) => (AXES[i].1 * AXES[j].1 * m[AXES[i].0][AXES[j].0]) as f32,
    })
}

/// The triangles of a mesh's level about its own origin, or placed at `at`, bent along `bend`.
fn placed(
    shape: &Shape,
    level: &Level,
    section: &mesh::Section,
    look: &Look,
    mirrored: bool,
    at: Option<(&Matrix, Option<&Bend>)>,
    slot: u32,
) -> Faces {
    let place = |i: usize| -> ([f64; 3], [f32; 3]) {
        let p = level.positions[i].map(f64::from);
        let n = level.normals.get(i).map_or([0., 0., 1.], |n| n.map(f64::from));
        match at {
            None => (world(p), direction(n)),
            Some((m, None)) => (world(point(m, p)), direction(unit(turn(m, n)))),
            Some((m, Some(bend))) => {
                let [low, high] = shape.extent[bend.axis];
                let along = slice(bend, (p[bend.axis] - low) / (high - low).max(1e-6));
                let mut across = p;
                across[bend.axis] = 0.;
                (world(point(m, point(&along, across))), direction(unit(turn(m, turn(&along, n)))))
            }
        }
    };
    let corner = |i: usize| {
        let (pos, normal) = place(i);
        let uv = level.uv.get(i).copied().unwrap_or_default();
        // A mesh without paint counts as painted white, one without second coordinates has the first twice.
        let colour = level.colours.get(i).copied().unwrap_or([255; 4]);
        Corner { pos, normal, uv: [uv, level.uv2.get(i).copied().unwrap_or(uv)], colour }
    };
    Faces::new(look, slot, level.triangles(section).chunks_exact(3).map(|t| wound(t, mirrored).map(corner)))
}

/// The plan distance to the course, near enough for a draw range.
struct Course(Vec<[f64; 2]>);

impl Course {
    fn new(line: &Line) -> Course {
        let steps = (line.length() / STEP).ceil().max(1.) as usize;
        Course((0..=steps).map(|i| line.sample(i as f64 * STEP).0).map(|p| [p[0], p[1]]).collect())
    }

    fn off(&self, p: [f64; 3]) -> f64 {
        let d2 = self.0.iter().map(|q| (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).fold(f64::MAX, f64::min);
        (d2.sqrt() - STEP / 2.).max(0.)
    }
}

/// Everything the loaded levels draw.
pub fn drawn(levels: &Levels, control: &Control) -> Result<Vec<Drawn>, String> {
    let found = Mutex::new(Vec::new());
    let (skipped, failed) = level::drawn(levels, |d| {
        control.check()?;
        found.lock().map_err(|e| e.to_string())?.push(d);
        Ok(())
    })?;
    let list: Vec<String> = skipped.iter().map(|(why, n)| format!("{n} {why}")).collect();
    control.say(&format!("left out: {}", list.join(", ")));
    failed.iter().take(5).for_each(|e| control.say(&format!("not drawn: {e}")));
    found.into_inner().map_err(|e| e.to_string())
}

/// What is `drawn` of the `levels`, each thing within its own range of the course.
pub fn read(
    content: &Content,
    levels: &Levels,
    drawn: Vec<Drawn>,
    line: &Line,
    control: &Control,
) -> Result<Scenery, String> {
    let mut out = Scenery::default();
    let (mut sections, mut meshes) = (Vec::new(), Vec::new());
    for d in drawn {
        match d {
            Drawn::Sections(s) => sections.extend(s),
            Drawn::Mesh(m) => meshes.push(m),
            Drawn::Person(role, at) => out.people.push(figure(role, &at)),
        }
    }
    control.say(&format!("{} ground sections, {} placed components", sections.len(), meshes.len()));

    // Every mesh once.
    let mut paths: Vec<Arc<str>> = meshes.iter().map(|m| m.mesh.clone()).collect();
    paths.sort_unstable();
    paths.dedup();
    let read = crate::parallel(&paths, |path| {
        control.check()?;
        mesh::read(&Package::open(content, path)?).map(|m| Arc::new(Shape::new(m)))
    });
    let mut shapes = HashMap::new();
    for (path, shape) in paths.into_iter().zip(read) {
        match shape {
            Ok(shape) => drop(shapes.insert(path, shape)),
            Err(e) => control.say(&format!("not drawn: {e}")),
        }
    }
    control.check()?;

    let mut used: Vec<Named> = sections.iter().filter_map(|s| s.material.as_ref().map(|m| named(m, s.level))).collect();
    for m in &meshes {
        used.extend(m.materials.iter().flatten().map(|o| named(o, m.level)));
    }
    used.extend(shapes.values().flat_map(|s| s.mesh.materials.iter().flatten()).map(|o| named(o, 0)));
    let mut seen = std::collections::HashSet::new();
    used.retain(|n| seen.insert(n.clone()));
    let mut palette = Palette::new(content, levels, used)?;

    // The mixed ones are drawn first, with their paint.
    let mut mixed = Faces::default();
    let mut spread = HashMap::<usize, Spread>::new();
    let mut draw = |own: usize, look: &Look, mut faces: Faces| {
        if faces.corners.is_empty() {
            return out.drawn.append(&mut faces.triangles);
        }
        let meets = look.mixture.as_ref().is_some_and(Mixture::meets_terrain);
        faces.spread(spread.entry(own).or_default(), meets);
        mixed.triangles.append(&mut faces.triangles);
        mixed.corners.append(&mut faces.corners);
    };
    let mut ground = 0;
    for s in &sections {
        let look = palette.look(s.material.as_ref(), s.level);
        let slot = palette.slot(look, 0., 0., GROUND_CELL, false);
        let faces = section(s, &palette.looks[look], slot);
        ground += faces.triangles.len();
        draw(look, &palette.looks[look], faces);
    }
    drop(sections);

    // The placements within their range, by mesh, materials, reach and mirroring.
    let course = Course::new(line);
    let mut groups = BTreeMap::<(Arc<str>, Vec<usize>, u64, bool), Group>::new();
    let mut single = Vec::new();
    let near = crate::parallel(&meshes, |m| {
        let Some(shape) = shapes.get(&m.mesh) else { return Vec::new() };
        let reached = m.places.iter().filter_map(|at| {
            let size = shape.side * scale(at);
            let mut reach = size * PROP_REACH;
            if m.cull > 0. {
                reach = reach.min(m.cull / 100. / REACH);
            }
            let reach = prop_range(reach);
            let near = course.off(world(point(at, shape.middle))) - size;
            (near <= reach * REACH).then_some((reach, near, *at))
        });
        reached.collect::<Vec<_>>()
    });
    for (m, near) in meshes.iter().zip(near) {
        let Some(shape) = shapes.get(&m.mesh) else { continue };
        let own = |i: usize| m.materials.get(i).and_then(Option::as_ref).map(|o| palette.look(Some(o), m.level));
        let looks: Vec<usize> = (0..shape.mesh.materials.len())
            .map(|i| own(i).unwrap_or_else(|| palette.look(shape.mesh.materials[i].as_ref(), 0)))
            .collect();
        if looks.first().is_some_and(|look| palette.looks[*look].person) {
            out.people.extend(near.iter().map(|(.., at)| figure(Role::Spectator, at)));
            continue;
        }
        // Water is drawn where it stands (`Material::water`).
        let water = looks.iter().any(|look| palette.looks[*look].water);
        for (reach, near, at) in near {
            let mirrored = determinant(&at) < 0.;
            let group = |places, bend| Group {
                shape: shape.clone(),
                looks: looks.clone(),
                reach,
                near,
                scale: scale(&at),
                mirrored,
                places,
                bend,
            };
            if m.bend.is_some() || water {
                single.push(group(vec![at], m.bend.clone()));
                continue;
            }
            let key = (m.mesh.clone(), looks.clone(), reach as u64, mirrored);
            let group = groups.entry(key).or_insert_with(|| group(Vec::new(), None));
            group.near = group.near.min(near);
            group.scale = group.scale.max(scale(&at));
            group.places.push(at);
        }
    }
    drop(meshes);
    let mut instanced = Instanced::default();
    for group in groups.into_values().chain(single) {
        control.check()?;
        for (at, from, to) in spans(&group, &palette) {
            let level = &group.shape.mesh.levels[at];
            let mut models = Vec::new();
            for section in &level.sections {
                let own = group.looks.get(section.material).copied().unwrap_or(NONE);
                let one = match &group.places[..] {
                    [place] => Some((place, group.bend.as_ref())),
                    _ => None,
                };
                let slot = palette.slot(own, from, to, 0., one.is_none());
                let look = &palette.looks[own];
                let faces = placed(&group.shape, level, section, look, group.mirrored, one, slot);
                if one.is_some() {
                    draw(own, look, faces);
                } else {
                    models.push(instanced.models.len());
                    instanced.models.push(Model { triangles: faces.triangles, material: slot });
                }
            }
            if !models.is_empty() {
                instanced.placed.push(Placed { models, matrices: group.places.iter().map(xform).collect() });
            }
        }
    }
    let Faces { mut triangles, corners } = mixed;
    out.drawn.append(&mut triangles);
    out.drawn.rotate_right(corners.len());
    (out.layer, out.instanced) = (corners, instanced);
    // The components are read side by side: their order is no order.
    let key = |f: &Figure| f.position.map(f64::to_bits);
    out.people.sort_by_key(key);
    out.people.dedup_by_key(|f| key(f));
    control.say(&format!("{} people", out.people.len()));
    control.say(&format!(
        "{ground} ground triangles, {} mixed in all, {} of single props, {} instanced models in {} placements, {} materials",
        out.layer.len(),
        out.drawn.len() - ground,
        out.instanced.models.len(),
        out.instanced.placed.iter().map(|p| p.matrices.len()).sum::<usize>(),
        palette.materials.len()
    ));
    out.materials = palette.finish(content, &spread, control)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terrains_mask_lies_on_the_games_plan() {
        // A mod's tile of 128 m whose corner is at (-4264, 3632) m: its mask is cut there, 0.3125 across and 0.625 down.
        let mut m = crate::material::Material::default();
        for name in ["Material1Color", "Material2Color", "MasksA (T2d)"] {
            m.textures.insert(name.into(), "/Game/T".into());
        }
        m.numbers.insert("TileSize(meters) (S)".into(), 128.);
        let uv = mapped(Look::of(&m).mapping, [[0.; 2]; 2], world([-426_400., 363_200., 0.]));
        assert_eq!(uv.map(|v| v.rem_euclid(1.)), [0.3125, 0.625]);
    }

    #[test]
    fn a_placed_model_is_the_baked_triangles() {
        let level = Level {
            sections: vec![mesh::Section { material: 0, first: 0, triangles: 1 }],
            positions: vec![[0., 0., 0.], [100., 0., 0.], [0., 200., 50.]],
            normals: vec![[0., 0., 1.]; 3],
            indices: vec![0, 1, 2],
            ..Level::default()
        };
        let shape =
            Shape::new(StaticMesh { levels: vec![level.clone()], materials: vec![None], sizes: Default::default() });
        let look = Look::of(&crate::material::Material::default());
        let m = crate::frame::transform([500., -300., 20.], [10., 70., -20.], [1., 2., 0.5]);
        let baked = placed(&shape, &level, &level.sections[0], &look, false, Some((&m, None)), 0).triangles;
        let model = placed(&shape, &level, &level.sections[0], &look, false, None, 0).triangles;
        let x = xform(&m);
        for (a, b) in baked[0].pos.iter().zip(model[0].pos) {
            // The model in the mesh's axes, x, height, y.
            let q = [b[0], b[2], b[1]];
            let on = |j: usize| (0..3).map(|i| q[i] * f64::from(x[i * 4 + j])).sum::<f64>() + f64::from(x[12 + j]);
            assert!((on(0) - a[0]).abs() < 1e-4 && (on(1) - a[2]).abs() < 1e-4 && (on(2) - a[1]).abs() < 1e-4);
        }
    }
}
