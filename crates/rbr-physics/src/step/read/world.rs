use std::cell::RefCell;

use crate::collision::layout::CollisionView;
use crate::mem::Mem;
use crate::step::runner::Runner;
use rerbr_car_contract::{BrakeWallHit, GroundHit, SurfaceRead, WorldQuery};

/// The stage as a [`WorldQuery`] (contract item 2): the ground query on the typed collision state
/// (`CollisionView::ground_hit` over the unheld image, the held collision state where the runner holds it) and
/// the material read from the generated table of NGP's materials (`rbr_formats::world`), the values NGP's wheel blends
/// (the stage boot's material manager holds the same words, `tests/world_tables.rs` in `rbr-standalone`).
///
/// A query context, built once and reused across calls and steps: it holds one clone of the runner's unheld
/// image (re-taken only when that clone no longer shares its bytes with the runner's image: a replaced image, or
/// a byte-map image, whose clones never share). Queries write nothing; a step between queries is seen through the
/// shared bytes and the held state read at query time, so one context serves a whole drive (building one per step costs only
/// the clone check). Not re-entrant: a query running inside another query on the same world panics.
pub struct StageWorld<'a> {
    runner: &'a Runner,
    mem: RefCell<Option<Mem>>,
}

impl<'a> StageWorld<'a> {
    /// The stage of `runner` as a queryable world, its image clone taken on the first query.
    pub fn new(runner: &'a Runner) -> Self {
        StageWorld { runner, mem: RefCell::new(None) }
    }

    /// Runs `read` on the collision view of the held typed state, else of the stage a car-less boot holds
    /// ([`Runner::set_world`]), else of the image alone: the view, the typed stage (none where the image holds it)
    /// and the physics definition.
    fn query<R>(
        &self,
        read: impl FnOnce(
            &mut CollisionView,
            Option<&crate::stage::typed::Stage>,
            Option<crate::physics_core::layout::PhysicsDef>,
        ) -> R,
    ) -> R {
        let mut mem = self.image();
        self.runner.with_held(|held| match (held, self.runner.world()) {
            (Some(t), _) => {
                let mut view = t
                    .car
                    .collision
                    .view(&mut mem)
                    .with_entities(Some(&t.entities))
                    .with_stage_blocks(Some(&t.stage_blocks));
                read(&mut view, Some(&t.stage), t.defs.physics_def())
            }
            (None, Some(w)) => {
                let mut view = CollisionView::image(&mut mem).with_entities(Some(&w.entities));
                read(&mut view, None, w.defs.physics_def())
            }
            (None, None) => read(&mut CollisionView::image(&mut mem), None, None),
        })
    }

    /// The held image clone, refreshed when it no longer shares its bytes with the runner's image.
    fn image(&self) -> std::cell::RefMut<'_, Mem> {
        let mut slot = self.mem.borrow_mut();
        if !slot.as_ref().is_some_and(|mem| mem.shares(self.runner.unheld_image())) {
            *slot = Some(self.runner.unheld_image().clone());
        }
        std::cell::RefMut::map(slot, |slot| slot.as_mut().expect("the image clone was just taken"))
    }
}

impl WorldQuery for StageWorld<'_> {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        self.query(|view, stage, _| {
            let bounds = self.runner.ground_bounds(|| view.ground_bounds());
            view.ground_hit(stage, &bounds, from, dir, len).map(with_table_surface)
        })
        .map(|hit| with_water(hit, self.runner.water().as_deref()))
    }

    fn ground_triangles(&self, low: [f32; 3], high: [f32; 3], out: &mut Vec<[[f32; 3]; 3]>) {
        self.query(|view, _, _| {
            let bounds = self.runner.ground_bounds(|| view.ground_bounds());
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
        let water = hit.water_depth.and(self.runner.water()).and_then(|f| water_at(&f, hit.point));
        match water {
            Some(w) => surface_in_water(tag, w.wetness),
            None => surface_read(tag),
        }
    }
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
        class: surface_read(tag).class,
        friction_static: mixed(|r| r.friction_static),
        friction_kinetic: mixed(|r| r.friction_kinetic),
        wetness: mixed(|r| r.wetness),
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

/// Material `tag`'s read from the generated table (`rbr_formats::world`), the words the stage boot's material manager
/// holds after NGP's stage table: the world needs no `physics.rbz` and no NGP.dll for them.
fn surface_read(tag: u32) -> SurfaceRead {
    let m = rbr_formats::world::material(tag);
    SurfaceRead {
        class: m.class,
        friction_static: m.friction_static(),
        friction_kinetic: m.friction_kinetic(),
        wetness: m.water_factor(),
    }
}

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

/// The time keeper after the step, for the autopilot's finish check.
pub fn time_keeper(runner: &Runner) -> rbr_gameplay::timing::TimeKeeper {
    runner.with_held(|held| {
        held.expect("a booted run holds its typed state")
            .time_keeper
            .as_ref()
            .expect("a booted run holds its time keeper")
            .load_keeper()
    })
}

/// The physics clock after the step: the held core's.
pub fn clock(runner: &Runner) -> f64 {
    runner.with_held(|held| held.expect("a booted run holds its typed state").core.clock())
}

/// The load budget: NGP's when the image holds its runtime, else 1.02's.
pub fn load_substeps(runner: &Runner) -> u32 {
    match runner.unheld_image().ngp_runtime() {
        Some(_) => rbr_gameplay::stage::NGP_LOAD_SUBSTEPS,
        None => rbr_gameplay::stage::LOAD_SUBSTEPS,
    }
}

/// The physics step's maximum time step, for the new game's clock.
pub fn max_time_step(runner: &Runner) -> f32 {
    runner.with_held(|held| match (held, runner.world()) {
        (Some(t), _) => t.defs.max_time_step(),
        (None, Some(w)) => w.defs.max_time_step(),
        (None, None) => panic!("the physics definition is held"),
    })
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
        let (dry, soaked) =
            (with_water(hit.clone(), Some(&field(0.0, 0))), with_water(hit.clone(), Some(&field(1.0, 3000))));
        assert!(dry.wetness < soaked.wetness, "{} {}", dry.wetness, soaked.wetness);
        assert_eq!(dry.water_depth, Some(0.0));
        assert!((soaked.water_depth.unwrap() - 0.003).abs() < 1e-6);
        let off = GroundHit { point: [-5.0, -5.0, 0.0], ..hit.clone() };
        assert_eq!(with_water(off.clone(), Some(&field(1.0, 3000))), off);
        assert_eq!(with_water(hit.clone(), None), hit);
        assert_ne!(surface_in_water(tag, 1.0), surface_in_water(tag, 0.0));
    }
}
