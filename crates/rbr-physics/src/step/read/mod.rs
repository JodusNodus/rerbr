//! The read API for code outside the physics: functions on `&Runner` that return plain values and structs, with no
//! addresses, `Mem` or offsets in their signatures. A value comes from the typed state the runner holds across steps
//! where that holds it, else from the image through the owning subsystem's `layout` readers in `rbr-physics`
//! ([`State`]).

use crate::car_body::layout::{engine_at, wheel_list_at, CarView};
use crate::engine_driveline::layout::{DriveObjects, DriveState, EngineObjects, EngineView};
use crate::mem::Mem;
use crate::spring_damper::strut::Strut;
use crate::step::runner::Runner;
use crate::store::typed::Typed;
use crate::tyre::layout::{frame_of, Frame};
use crate::wheel::layout::{WheelView, STRUT, TYRE_SCRATCH};

mod car;
mod car_record;
mod engine;
mod ffb;
mod picture;
mod pose;
mod scenery;
mod tyre;
mod tyre_probe;
mod world;

pub use car::*;
pub use car_record::*;
pub use engine::*;
pub use ffb::*;
pub use picture::*;
pub use pose::*;
pub use scenery::*;
pub use tyre::*;
pub use tyre_probe::*;
pub use world::*;

/// What a reader between steps reads: the car, the typed state the runner holds across steps (`None` only on a runner
/// with no boot handover, the raw-image tests) and the constant blocks for what the typed state does not hold (the
/// definitions and headers the handover captured, `store::const_blocks`; a read outside them panics). Its methods
/// answer from the typed state where it holds the value, else from the constant blocks.
pub(crate) struct State<'a> {
    pub consts: Mem,
    pub held: Option<&'a Typed>,
    pub car: u32,
}

/// Runs `read` on the runner's state between steps, without lowering the typed state into the image.
pub(crate) fn state<T>(runner: &Runner, read: impl FnOnce(&mut State) -> T) -> T {
    let consts = runner.unheld_image().clone();
    let car = runner.car();
    runner.with_held(|held| read(&mut State { consts, held, car }))
}

impl State<'_> {
    /// The car's wheel at index `k`, 0 for a wheel not built: the held slots while held, else the image's.
    pub fn wheel(&self, k: u32) -> u32 {
        let at = wheel_list_at(self.car, k);
        self.held.and_then(|t| t.entities.read(at)).unwrap_or_else(|| self.consts.u32(at))
    }

    /// The car's wheels by index.
    pub fn wheels(&self) -> [u32; 4] {
        std::array::from_fn(|k| self.wheel(k as u32))
    }

    /// Runs `read` on the car's store (its own words, its wheels', the definitions, the core and the solids) with the
    /// car's address.
    pub fn car<'s, T>(&'s mut self, read: impl FnOnce(&CarView<'s>, u32) -> T) -> T {
        let held = self.held;
        let view = CarView::new(&mut self.consts, held.map(|t| &t.car.own), held.map(|t| &t.car.wheels))
            .with_defs(held.map(|t| &t.defs))
            .with_core(held.map(|t| &t.core))
            .with_entities(held.map(|t| &t.entities))
            .with_damage(held.map(|t| &t.damage_options))
            .with_time_keeper(held.and_then(|t| t.time_keeper.as_ref()))
            .with_link_targets(held.map(|t| &t.link_targets))
            .with_damage_handler(held.and_then(|t| t.damage_handler.as_ref()));
        read(&view, self.car)
    }

    /// The wheels' store.
    pub fn wheel_view(&mut self) -> WheelView<'_> {
        let held = self.held;
        WheelView::new(&mut self.consts, held.map(|t| &t.car.wheels))
            .with_damage_handler(held.and_then(|t| t.damage_handler.as_ref()))
    }

    /// The float of a solid at the address `at`.
    pub fn solid_f32(&self, at: u32) -> f32 {
        self.held.and_then(|t| t.entities.read(at)).map_or_else(|| self.consts.f32(at), f32::from_bits)
    }

    /// The tyre of `wheel`: its state, scratch and setup.
    pub fn tyre(&self, wheel: u32) -> Frame {
        let scratch = wheel + TYRE_SCRATCH;
        self.held
            .and_then(|t| {
                let tyres = t.car.tyres.borrow();
                tyres.id_of(scratch).map(|id| {
                    let setup = tyres.images[id.0].and_then(|image| t.defs.tyre(image.def)).map(|def| def.setup());
                    tyres.frame(
                        &self.consts,
                        id,
                        t.car.wheels.read(wheel, crate::wheel::layout::slot::wheel_angle),
                        setup,
                    )
                })
            })
            .unwrap_or_else(|| frame_of(&self.consts, scratch))
    }

    /// The type of `wheel`'s tyre (`TyreDef::tyre_type`).
    pub fn tyre_type(&self, wheel: u32) -> Option<u32> {
        let held = self.held?;
        let tyres = held.car.tyres.borrow();
        let image = tyres.images[tyres.id_of(wheel + TYRE_SCRATCH)?.0]?;
        Some(held.defs.tyre(image.def)?.tyre_type)
    }

    /// The strut of `wheel`, from the held state.
    pub fn strut(&self, wheel: u32) -> Strut {
        let controller = wheel + STRUT;
        let struts = self.car_held().car.struts.borrow();
        struts.id_of(controller).and_then(|id| struts.struts.0[id.0]).expect("a held strut of the car")
    }

    /// The car's drive state.
    pub fn drive(&mut self) -> DriveState {
        let held = self.held.expect("the car's drive is read from the held state");
        held.car.drive.view(&mut self.consts, &held.damage_options).state()
    }

    /// The held state the car's constant pointers come from.
    fn car_held(&self) -> &Typed {
        self.held.expect("the car's pointers are read from the held state")
    }

    /// Whether the tyre of `wheel` is built: its captured pointers are all set.
    pub fn tyre_built(&self, wheel: u32) -> bool {
        let scratch = wheel + TYRE_SCRATCH;
        let tyres = self.car_held().car.tyres.borrow();
        tyres.images.iter().flatten().find(|i| i.scratch == scratch).is_some_and(|image| image.is_built())
    }

    /// The car's drive objects.
    pub fn drive_objects(&self) -> DriveObjects {
        self.car_held().car.drive.image.objects()
    }

    /// The car's engine objects.
    pub fn engine_objects(&self) -> EngineObjects {
        self.car_held().car.engine.image.objects()
    }

    /// The car's engine, read by `held` on the held engine's store or by `image` on the image (both get the engine's
    /// address: the readers are generic over the store).
    pub fn engine<'s, T>(
        &'s mut self,
        held: impl FnOnce(&EngineView<'s>, u32) -> T,
        image: impl FnOnce(&Mem, u32) -> T,
    ) -> T {
        let engine = engine_at(self.car);
        match self.held.filter(|t| t.car.engine.is(engine)) {
            Some(t) => held(
                &t.car
                    .engine
                    .view(&mut self.consts)
                    .with_defs(Some(&t.defs))
                    .with_damage(Some(&t.damage_options))
                    .with_damage_handler(t.damage_handler.as_ref()),
                engine,
            ),
            None => image(&self.consts, engine),
        }
    }
}
