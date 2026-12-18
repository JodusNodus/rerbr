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
        let mut mem = self.image();
        self.runner.with_held(|held| {
            let mut view = match held {
                Some(t) => t
                    .car
                    .collision
                    .view(&mut mem)
                    .with_entities(Some(&t.entities))
                    .with_stage_blocks(Some(&t.stage_blocks)),
                None => CollisionView::image(&mut mem),
            };
            let bounds = self.runner.ground_bounds(|| view.ground_bounds());
            view.ground_hit(held, &bounds, from, dir, len).map(with_table_surface)
        })
    }

    fn ground_triangles(&self, low: [f32; 3], high: [f32; 3], out: &mut Vec<[[f32; 3]; 3]>) {
        let mut mem = self.image();
        self.runner.with_held(|held| {
            let mut view = match held {
                Some(t) => t
                    .car
                    .collision
                    .view(&mut mem)
                    .with_entities(Some(&t.entities))
                    .with_stage_blocks(Some(&t.stage_blocks)),
                None => CollisionView::image(&mut mem),
            };
            let bounds = self.runner.ground_bounds(|| view.ground_bounds());
            view.ground_triangles(&bounds, low, high, out)
        })
    }

    fn brake_wall(&self, at: [f32; 2]) -> Option<BrakeWallHit> {
        let mut mem = self.image();
        self.runner.with_held(|held| {
            let view = match held {
                Some(t) => t
                    .car
                    .collision
                    .view(&mut mem)
                    .with_entities(Some(&t.entities))
                    .with_stage_blocks(Some(&t.stage_blocks)),
                None => CollisionView::image(&mut mem),
            };
            view.brake_wall_hit(held, at)
        })
    }

    fn brake_wall_crossed(&self, from: [f32; 3], ends: &[[f32; 3]]) -> bool {
        let mut mem = self.image();
        self.runner.with_held(|held| {
            let view = match held {
                Some(t) => t
                    .car
                    .collision
                    .view(&mut mem)
                    .with_entities(Some(&t.entities))
                    .with_stage_blocks(Some(&t.stage_blocks)),
                None => CollisionView::image(&mut mem),
            };
            view.brake_wall_crossed(from, ends)
        })
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        surface_read(tag)
    }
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
    runner.with_held(|held| held.expect("the physics definition is held").defs.max_time_step())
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
