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
        .map(|hit| with_water(hit, self.runner.models.water().as_deref()))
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
        let water = hit.water_depth.and(self.runner.models.water()).and_then(|f| water_at(&f, hit.point));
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

/// FNV-1a 64-bit hash of the held typed state's named words (`solids` and `lists` hashed directly over their word
/// arrays, car subsystems and core hashed over their Debug representation), independent of image-memory layout.
/// Returns `None` when no typed state is held. The boot digest's steps (`--boot-digest`); the constant blocks are left
/// out (see [`typed_and_const_hash`]).
pub fn typed_state_hash(runner: &Runner) -> Option<u64> {
    Some(fold(typed_state_sections(runner)?.into_iter().filter(|&(name, _)| name != "consts")))
}

/// [`typed_state_hash`] with the constant blocks' section: every word a step or presentation reads after the
/// handover. Used by `RBR_TYPED_HASH`.
pub fn typed_and_const_hash(runner: &Runner) -> Option<u64> {
    Some(fold(typed_state_sections(runner)?.into_iter()))
}

fn fold(sections: impl Iterator<Item = (&'static str, u64)>) -> u64 {
    sections.fold(0xcbf2_9ce4_8422_2325u64, |h, (_, s)| (h ^ s).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Per-subsystem typed-state hashes for `RBR_TYPED_HASH` and diagnosing a differing step in `RBR_TYPED_HASH_AT`.
pub fn typed_state_sections(runner: &Runner) -> Option<Vec<(&'static str, u64)>> {
    use std::fmt::{Debug, Write};
    fn hash_debug(v: &impl Debug) -> u64 {
        struct Fnv(u64);
        impl Write for Fnv {
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                for &b in s.as_bytes() {
                    self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
                }
                Ok(())
            }
        }
        let mut h = Fnv(0xcbf2_9ce4_8422_2325);
        let _ = write!(h, "{v:?}");
        h.0
    }
    // The constant blocks never change after the handover; hashed with the typed state, they cover every word a step
    // or presentation reads.
    let consts = runner.const_blocks().map(|c| {
        c.chunks().fold(0xcbf2_9ce4_8422_2325u64, |h, (at, name, bytes)| {
            let h = (h ^ hash_debug(&(at, name))).wrapping_mul(0x0000_0100_0000_01b3);
            bytes.iter().fold(h, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
        })
    });
    runner.with_held(|held| {
        let t = held?;
        Some(vec![
            ("struts", hash_debug(&*t.car.struts.borrow())),
            ("vcu", hash_debug(&t.car.vcu)),
            ("drive", hash_debug(&t.car.drive)),
            ("engine", hash_debug(&t.car.engine)),
            ("tyres", hash_debug(&*t.car.tyres.borrow())),
            ("wheels", hash_debug(&t.car.wheels)),
            ("car_own", hash_debug(&t.car.own)),
            ("collision", {
                // The typed rows hashed field by field with the bank grids' hit bytes sorted by grid
                // address: hash_debug over the whole `CollisionTyped` would hop on that map's iteration
                // order, which differs between processes (the boot digest's collision section, `store::digest`).
                let typed = t.car.collision.typed.borrow();
                let mut h = hash_debug(&(
                    typed.contact_count,
                    typed.offset_count,
                    &typed.contact_rows,
                    &typed.offset_rows,
                    &typed.pool,
                    &typed.events,
                    &typed.lists,
                    &typed.car_grids,
                    &typed.leaves,
                ));
                let mut hits: Vec<_> = typed.bank_hits.iter().map(|(&at, &b)| (at, b)).collect();
                hits.sort_unstable_by_key(|&(at, _)| at);
                h = (h ^ hash_debug(&hits)).wrapping_mul(0x0000_0100_0000_01b3);
                h = (h ^ t.car.collision.cells.words_hash()).wrapping_mul(0x0000_0100_0000_01b3);
                (h ^ t.car.collision.links.words_hash()).wrapping_mul(0x0000_0100_0000_01b3)
            }),
            ("core", hash_debug(&t.core)),
            ("entities", t.entities.words_hash()),
            ("consts", consts.unwrap_or(0)),
        ])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_road_reads_its_family_at_the_map_s_wetness_and_other_ground_its_own() {
        let tags = 0..rbr_formats::world::TAGS;
        let road = tags.clone().find_map(rerbr_water::family).expect("a road family");
        let [dry, damp, wet] = road.ids.map(surface_read);
        // Any of the three records reads its family's record at the wetness, whole at each record's factor.
        for tag in road.ids {
            assert_eq!(surface_in_water(tag, 0.0).friction_static, dry.friction_static);
            assert_eq!(surface_in_water(tag, road.water[1]).friction_kinetic, damp.friction_kinetic);
            assert_eq!(surface_in_water(tag, 1.0).wetness, wet.wetness);
            assert_eq!(surface_in_water(tag, 0.5).class, surface_read(tag).class);
        }
        let between = surface_in_water(road.ids[2], (road.water[0] + road.water[1]) / 2.0);
        let mid = (dry.friction_static + damp.friction_static) / 2.0;
        assert!((between.friction_static - mid).abs() < 1e-5, "{} against {mid}", between.friction_static);
        let other = tags.clone().find(|&t| rerbr_water::family(t).is_none()).expect("a tag that is not a road");
        assert_eq!(surface_in_water(other, 1.0), surface_read(other));
    }
}
