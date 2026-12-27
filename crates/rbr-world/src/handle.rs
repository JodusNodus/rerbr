//! The world handle: a booted stage's world as the physical car reads it, without a runner. A car-less
//! boot's handle holds the image clone, the entity table and the world's definitions (the stage words stay
//! in the image); a handle taken from a held typed state (`Runner::world_handle` in `rbr-physics`) also
//! holds clones of its stage, stage blocks and collision solver state. Queries never write.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::Mutex;

use rerbr_car_contract::{BrakeWallHit, CarPose, GroundHit, SurfaceRead, WorldQuery};

use crate::collision::layout::{load_col_grid, ColGrid, CollisionView};
use crate::entities::layout::{Body, Entities, Kind};
use crate::mem::Mem;
use crate::stage::typed::{Stage, StageView};
use crate::store::defs::{Blocks, PhysicsDef, WorldDefs};

/// The booted stage as a handle: its image (a clone sharing the boot image's bytes), its entity table and
/// definitions, and where held, its typed stage, stage blocks and collision solver state. The probe tree's
/// subtree bounds are built by the first ground query and kept (shared by the handle's clones).
#[derive(Clone)]
pub struct WorldHandle {
    /// The stage image the queries read (words the typed stage does not hold read here).
    pub mem: Mem,
    pub entities: Entities,
    pub defs: WorldDefs,
    /// The held stage blocks, where the boot held them (a with-car boot's typed state).
    pub stage_blocks: Option<Arc<Blocks>>,
    /// The typed stage, where held.
    pub stage: Option<Stage>,
    /// The held collision solver state, where held.
    pub solver: Option<crate::collision::layout::SolverState>,
    /// Where the stage puts the car: its start location as a position (x, z, y + 0.5; z up) and orientation
    /// (about z). A car-less boot's handle holds it; a held state's has none (the car's pose stands there).
    pub start: Option<([f32; 3], [f32; 4])>,
    /// The stage's drive line (`CDriveLine`'s address in the image).
    pub drive_line: u32,
    /// The car's pose after its boot step, where the snapshot came from a held state (its car's, as the
    /// runner reads between steps); a car-less boot's handle has none.
    pub car_pose: Option<CarPose>,
    /// The stage's water map, where the boot has one: ground hits on its roads take its wetness and
    /// standing-water depth, and a tag's read at such a hit mixes its family's entries there.
    pub water: Option<Arc<rerbr_water::Field>>,
    /// The pointer globals captured at the boot's handover, where the boot handed over (a held state's
    /// handle): the queries' exe-view reads take the singletons from it, as the runner's held reads do
    /// (`Runner::with_held`'s scope); `None` reads the image's words.
    pub singletons: Option<crate::exe_view::Singletons>,
    /// The probe tree's subtree bounds (`TreeBounds`), built by the first ground query and kept for the stage.
    ground_bounds: Arc<Mutex<Option<Arc<crate::collision::mesh::TreeBounds>>>>,
}

impl WorldHandle {
    /// A car-less boot's handle over `mem`: no typed stage or solver held, the start and drive line given.
    pub fn image(mem: Mem, entities: Entities, defs: WorldDefs, start: ([f32; 3], [f32; 4]), drive_line: u32) -> Self {
        WorldHandle {
            mem,
            entities,
            defs,
            stage_blocks: None,
            stage: None,
            solver: None,
            start: Some(start),
            drive_line,
            car_pose: None,
            water: None,
            singletons: None,
            ground_bounds: Arc::new(Mutex::new(None)),
        }
    }

    /// The stage's probe tree bounds, `build`t on the first call.
    pub fn ground_bounds(
        &self,
        build: impl FnOnce() -> crate::collision::mesh::TreeBounds,
    ) -> Arc<crate::collision::mesh::TreeBounds> {
        let mut bounds = self.ground_bounds.lock().expect("the ground bounds lock");
        bounds.get_or_insert_with(|| Arc::new(build())).clone()
    }

    /// The physics definition, where one is held.
    pub fn physics_def(&self) -> Option<PhysicsDef> {
        self.defs.physics_def()
    }

    /// The physics step's maximum time step.
    pub fn max_time_step(&self) -> f32 {
        self.defs.max_time_step()
    }

    /// The start pose (at rest), where the handle holds the start.
    pub fn start_pose(&self) -> Option<CarPose> {
        self.start.map(|(position, orientation)| CarPose { position, orientation, velocity: [0.0; 3] })
    }

    /// `CDriveLine::Sample` (0x50b180) on the stage's drive line at `distance`: its xyz (the typed stage's
    /// line where held, else the image's).
    pub fn drive_line_point(&self, distance: f32) -> [f32; 3] {
        let _scope = crate::exe_view::Scope::new(self.singletons);
        if let Some(stage) = &self.stage {
            let view = StageView::new(Some(stage), &self.mem).with_drive_line(self.drive_line).typed_only();
            let p = crate::drive_line::sample(&view, self.drive_line, distance);
            [p.x, p.y, p.z]
        } else {
            let p = crate::drive_line::sample(&self.mem, self.drive_line, distance);
            [p.x, p.y, p.z]
        }
    }

    /// The stage's solids with a collision grid, other than the car's own: the static scenery (trees, rocks,
    /// walls, posts) and the props, at their boot poses (their grids from the held stage blocks where held,
    /// else the image).
    pub fn scenery(&self) -> Vec<SceneryObject> {
        let _scope = crate::exe_view::Scope::new(self.singletons);
        objects(&self.entities, &self.defs, |grid| {
            self.stage_blocks.as_ref().map_or_else(
                || Some(self.mem.read(grid, ColGrid::SIZE)),
                |b| b.slice(grid, ColGrid::SIZE).map(<[u8]>::to_vec),
            )
        })
    }
}

/// One solid of the stage with a collision grid, as the boot placed it: its pose, its inverse mass (0 for a fixed
/// object), and its grid's vertices in the solid's frame (at most the grid's 30).
#[derive(Clone, Debug, PartialEq)]
pub struct SceneryObject {
    pub position: [f32; 3],
    /// Orientation quaternion `[x, y, z, w]`, the solid's frame to the world.
    pub orientation: [f32; 4],
    pub inverse_mass: f32,
    /// The definition's inverse inertia diagonal in the solid's frame (`vecLocalInverseInertiaDiagonal`).
    pub inverse_inertia: [f32; 3],
    /// The definition's sleep settings: whether it may sleep, the delay (s) and the linear (m/s) and angular
    /// (rad/s) speeds under which it counts down.
    pub sleep: Option<[f32; 3]>,
    /// The solid's animation handle (`CSolid+0x30`, the picture's SCN1 key for an interactive object).
    pub handle: u32,
    /// The grid's address (an id per collision mesh; placements of one mesh share it).
    pub grid: u32,
    pub vertices: Vec<[f32; 3]>,
    /// The grid's flags (`MeshGrid::flags`: 4 a sphere, 8 a box shape record).
    pub flags: u8,
    /// The grid's material byte.
    pub material: u8,
}

/// The solids of `e` with a collision grid, their grids' bytes from `grid_bytes` and their definitions from the
/// generated table.
fn objects<B: AsRef<[u8]>>(
    e: &crate::entities::layout::Entities,
    defs: &WorldDefs,
    grid_bytes: impl Fn(u32) -> Option<B>,
) -> Vec<SceneryObject> {
    use crate::entities::layout::Solid;

    e.ids()
        .filter(|&id| e.kind(id) == Kind::Body(Body::Solid))
        .filter_map(|id| {
            let solid = e.solid(id)?;
            let grid = e.grid(id);
            if grid == 0 {
                return None;
            }
            let mut bytes = Mem::new();
            bytes.map(grid, grid_bytes(grid)?.as_ref());
            let data = load_col_grid(&bytes, grid);
            let n = usize::from(data.vertex_count).min(data.vertices.len());
            if n == 0 {
                return None;
            }
            let p = solid.get(Solid::position);
            let def = table_def(defs, e.definition(id));
            Some(SceneryObject {
                position: [p[0], p[1], p[2]],
                orientation: solid.get(Solid::orientation),
                inverse_mass: def.inverse_mass,
                inverse_inertia: def.inverse_inertia,
                sleep: def.sleep(),
                // The key the entity table holds at `CSolid+0x30`.
                handle: e.key(id),
                grid,
                vertices: data.vertices[..n].iter().map(|v| [v.x, v.y, v.z]).collect(),
                flags: data.flags,
                material: data.material,
            })
        })
        .collect()
}

/// The generated definition (`rbr_formats::world`) of the solid definition at `at`: the held solid definitions are
/// the registry's `Solid` entries in its order, which is `prime.lsp`'s, but for `GROUND`, whose entry `physics.lsp`'s
/// `Ground` replaces.
fn table_def(defs: &WorldDefs, at: u32) -> rbr_formats::world::SolidDef {
    let position = defs.solid_position(at).expect("the solid's definition is held");
    *rbr_formats::world::solids()
        .get(1 + position)
        .unwrap_or_else(|| panic!("solid definition {position} is no scenery solid of prime.lsp"))
}

/// The stage of a [`WorldHandle`] as a [`WorldQuery`] (contract item 2): the ground query on the held collision
/// state where the handle holds it, else on the image with the handle's entity table, and the material read from
/// the generated table of NGP's materials (`rbr_formats::world`).
///
/// A query context, built once and reused across calls: it holds one clone of the handle's image (re-taken only
/// when that clone no longer shares its bytes with the handle's image: a replaced image, or a byte-map image,
/// whose clones never share). Queries write nothing; a step between queries is seen through the shared bytes.
/// Not re-entrant: a query running inside another query on the same world panics.
pub struct StageWorld<'a> {
    world: &'a WorldHandle,
    mem: RefCell<Option<Mem>>,
}

impl<'a> StageWorld<'a> {
    /// The stage of `world` as a queryable world, its image clone taken on the first query.
    pub fn new(world: &'a WorldHandle) -> Self {
        StageWorld { world, mem: RefCell::new(None) }
    }

    /// Runs `read` on the collision view of the held solver state where the handle holds it, else of the image
    /// with the handle's entity table: the view, the typed stage (none where the image holds it) and the physics
    /// definition.
    fn query<R>(&self, read: impl FnOnce(&mut CollisionView, Option<&Stage>, Option<PhysicsDef>) -> R) -> R {
        let _scope = crate::exe_view::Scope::new(self.world.singletons);
        let mut mem = self.image();
        match (&self.world.solver, &self.world.stage_blocks) {
            (Some(solver), Some(blocks)) => {
                let mut view =
                    solver.view(&mut mem).with_entities(Some(&self.world.entities)).with_stage_blocks(Some(blocks));
                read(&mut view, self.world.stage.as_ref(), self.world.physics_def())
            }
            _ => {
                let mut view = CollisionView::image(&mut mem).with_entities(Some(&self.world.entities));
                read(&mut view, None, self.world.physics_def())
            }
        }
    }

    /// The held image clone, refreshed when it no longer shares its bytes with the handle's image.
    fn image(&self) -> std::cell::RefMut<'_, Mem> {
        let mut slot = self.mem.borrow_mut();
        if !slot.as_ref().is_some_and(|mem| mem.shares(&self.world.mem)) {
            *slot = Some(self.world.mem.clone());
        }
        std::cell::RefMut::map(slot, |slot| slot.as_mut().expect("the image clone was just taken"))
    }
}

impl WorldQuery for StageWorld<'_> {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        self.query(|view, stage, _| {
            let bounds = self.world.ground_bounds(|| view.ground_bounds());
            view.ground_hit(stage, &bounds, from, dir, len).map(with_table_surface)
        })
        .map(|hit| with_water(hit, self.world.water.as_deref()))
    }

    fn ground_triangles(&self, low: [f32; 3], high: [f32; 3], out: &mut Vec<[[f32; 3]; 3]>) {
        self.query(|view, _, _| {
            let bounds = self.world.ground_bounds(|| view.ground_bounds());
            view.ground_triangles(&bounds, low, high, out)
        })
    }

    fn brake_wall(&self, at: [f32; 2]) -> Option<BrakeWallHit> {
        self.query(|view, _, def| view.brake_wall_hit(def, at))
    }

    fn brake_wall_crossed(&self, from: [f32; 3], ends: &[[f32; 3]]) -> bool {
        self.query(|view, _, _| view.brake_wall_crossed(from, ends))
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        surface_read(tag)
    }

    fn surface_at(&self, tag: u32, hit: &GroundHit) -> SurfaceRead {
        let water = hit.water_depth.and(self.world.water.as_ref()).and_then(|f| water_at(f, hit.point));
        match water {
            Some(w) => surface_in_water(tag, w.wetness),
            None => surface_read(tag),
        }
    }

    fn bump(&self, hit: &GroundHit) -> f32 {
        road_bump(hit.surface_tags, hit.surface_blend, hit.point)
    }
}

/// NGP's bumps at `point` of the stage on the material `tags`, the second's share `blend`, m over the mesh: a sine of the
/// stage's x and one of its y per material, each of the material's own height and length (`rbr_physics::wheel::tag_blend`,
/// where NGP's wheel adds them to its ground).
pub fn road_bump(tags: [u32; 2], blend: f32, point: [f32; 3]) -> f32 {
    let of = |tag: u32| {
        let (height, length) = rbr_formats::world::material(tag).bumps();
        if length == 0.0 {
            return 0.0;
        }
        let sine = |at: f32| libm::sin(std::f64::consts::TAU * f64::from(at) / f64::from(length)) as f32;
        height * (sine(point[0]) + sine(point[1]))
    };
    of(tags[0]) * (1.0 - blend) + of(tags[1]) * blend
}

/// The water map's water at `point` (physics frame).
fn water_at(field: &rerbr_water::Field, point: [f32; 3]) -> Option<rerbr_water::Water> {
    field.sample(point[0], point[1], point[2])
}

/// Material `tag`'s read where the water map gives the wetness `wetness`: a road tag's friction and wetness are its
/// family's entries mixed at the wetness (`rerbr_water::Family::at`, as NGP's wheel takes them, `blend_tags_wet`), its
/// class its own; any other tag's read is its own.
fn surface_in_water(tag: u32, wetness: f32) -> SurfaceRead {
    let Some(family) = rerbr_water::family(tag) else {
        return surface_read(tag);
    };
    let mix = family.at(wetness).map(|(id, w)| (surface_read(id), w));
    let mixed = |read: fn(&SurfaceRead) -> f32| read(&mix[0].0) * mix[0].1 + read(&mix[1].0) * mix[1].1;
    SurfaceRead {
        friction_static: mixed(|r| r.friction_static),
        friction_kinetic: mixed(|r| r.friction_kinetic),
        wetness: mixed(|r| r.wetness),
        ..surface_read(tag)
    }
}

/// A ground hit on a water map: its wetness from its tags read at the map's water ([`surface_in_water`]) and the
/// standing water's depth. A hit off the map's roads, or without a map, is unchanged.
fn with_water(mut hit: GroundHit, field: Option<&rerbr_water::Field>) -> GroundHit {
    let Some(water) = field.and_then(|f| water_at(f, hit.point)) else {
        return hit;
    };
    let [first, second] = hit.surface_tags.map(|tag| surface_in_water(tag, water.wetness).wetness);
    hit.wetness = first * (1.0 - hit.surface_blend) + second * hit.surface_blend;
    hit.water_depth = Some(water.depth);
    hit
}

/// Material `tag`'s read from the generated table (`rbr_formats::world`).
fn surface_read(tag: u32) -> SurfaceRead {
    let m = rbr_formats::world::material(tag);
    SurfaceRead {
        class: m.class,
        friction_static: m.friction_static(),
        friction_kinetic: m.friction_kinetic(),
        wetness: m.water_factor(),
        soil_depth: m.soil_thickness(),
        resistance: if SNOWBANKS.contains(&tag) { SNOWBANK_RESISTANCE } else { 0.0 },
    }
}

/// `Snowwall` and `Snowwall_Bottom`, the snow ploughed off the road and its foot.
const SNOWBANKS: [u32; 2] = [62, 88];
/// What a snowbank costs a rolling wheel over road snow's coefficient, per newton of load: a leading tyre in 37.5 cm of snow
/// 0.174, 0.05-0.08 in 18-22 cm (CRREL Report 95-7, Table 3; density 0.22). The bank's depth under the mesh is unknown, so
/// near the deep one's (G). NGP's own value there is 12 to 31 times its road snow's.
const SNOWBANK_RESISTANCE: f32 = 0.15;

/// A ground hit's wetness and soil depth: the blend of its two tags' table entries by the hit's weight, as the probe
/// blends the manager's (`CollisionView::ground_hit`).
fn with_table_surface(mut hit: GroundHit) -> GroundHit {
    use rbr_formats::world::{material, Material};
    let blended = |read: fn(&Material) -> f32| {
        let first = read(material(hit.surface_tags[0]));
        let second = read(material(hit.surface_tags[1]));
        first * (1.0 - hit.surface_blend) + second * hit.surface_blend
    };
    hit.wetness = blended(Material::water_factor);
    hit.soil_depth = blended(Material::soil_thickness);
    hit
}

#[cfg(test)]
mod tests {
    use super::*;
    use rerbr_water::{Cell, Field, Setting, Tile, TILE};

    /// A map of one tile of road at height 0 from the origin, every cell at `wetness` and `depth_um` deep.
    fn field(wetness: f32, depth_um: u16) -> Field {
        let cell = Cell { depth_um, wetness: (wetness * 65535.0) as u16, relief_um: 0, flags: Cell::ROAD };
        let tile = Tile { origin: [0, 0], cells: vec![cell; TILE * TILE], heights: vec![0.0; TILE * TILE] };
        Field::new(Setting::of_mat_words("normal", "wet").unwrap(), vec![tile])
    }

    #[test]
    fn a_hit_on_the_map_s_road_takes_its_wetness_and_water_and_off_it_keeps_its_own() {
        let tag = (0..256).find(|&t| rerbr_water::family(t).is_some()).unwrap();
        let hit = GroundHit {
            point: [5.0, 5.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            surface_tags: [tag; 2],
            surface_blend: 0.0,
            wetness: 0.5,
            soil_depth: 0.0,
            water_depth: None,
        };
        let (dry, soaked) = (with_water(hit, Some(&field(0.0, 0))), with_water(hit, Some(&field(1.0, 3000))));
        assert!(dry.wetness < soaked.wetness, "{} {}", dry.wetness, soaked.wetness);
        assert_eq!(dry.water_depth, Some(0.0));
        assert!((soaked.water_depth.unwrap() - 0.003).abs() < 1e-6);
        let off = GroundHit { point: [-5.0, -5.0, 0.0], ..hit };
        assert_eq!(with_water(off, Some(&field(1.0, 3000))), off);
        assert_eq!(with_water(hit, None), hit);
        assert_ne!(surface_in_water(tag, 1.0), surface_in_water(tag, 0.0));
    }
}
