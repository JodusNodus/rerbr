//! The read API for code outside the physics: functions on `&Runner` that return plain values and structs, with no
//! addresses, `Mem` or offsets in their signatures. A value comes from the typed state the runner holds across steps
//! where that holds it, else from the image through the owning subsystem's `layout` readers in `rbr-physics`
//! ([`State`]).

use crate::car_body::layout::{drive_at, engine_at, wheel_list_at, CarView};
use crate::engine_driveline::layout::{DriveObjects, DriveState, EngineObjects, EngineView};
use crate::mem::Mem;
use crate::spring_damper::layout::StrutImage;
use crate::spring_damper::strut::Strut;
use crate::step::runner::{Runner, CAR_PTR};
use crate::store::typed::Typed;
use crate::tyre::layout::{frame_of, Frame};
use crate::wheel::layout::{WheelView, STRUT, TYRE_SCRATCH};

mod car;
mod engine;
mod ffb;
mod picture;
mod pose;
mod scenery;
mod telemetry;
mod tyre;
mod tyre_probe;
mod world;

pub use car::*;
pub use engine::*;
pub use ffb::*;
pub use picture::*;
pub use pose::*;
pub use scenery::*;
pub use telemetry::*;
pub use tyre::*;
pub use tyre_probe::*;
pub use world::*;

/// What a reader between steps reads: the car, the typed state the runner holds across steps (`None` before the first
/// step and after a writer between steps) and the image for everything the typed state does not hold (pointers,
/// headers, definitions; every word while nothing is held). Its methods answer from the typed state where it holds
/// the value, else from the image.
pub(crate) struct State<'a> {
    pub mem: Mem,
    pub held: Option<&'a Typed>,
    pub car: u32,
}

/// Runs `read` on the runner's state between steps, without lowering the typed state into the image.
pub(crate) fn state<T>(runner: &Runner, read: impl FnOnce(&mut State) -> T) -> T {
    let mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    runner.with_held(|held| read(&mut State { mem, held, car }))
}

impl State<'_> {
    /// The car's wheel at index `k`, 0 for a wheel not built: the held slots while held, else the image's.
    pub fn wheel(&self, k: u32) -> u32 {
        let at = wheel_list_at(self.car, k);
        self.held.and_then(|t| t.entities.read(at)).unwrap_or_else(|| self.mem.u32(at))
    }

    /// The car's wheels by index.
    pub fn wheels(&self) -> [u32; 4] {
        std::array::from_fn(|k| self.wheel(k as u32))
    }

    /// Runs `read` on the car's store (its own words, its wheels', the definitions, the core and the solids) with the
    /// car's address.
    pub fn car<'s, T>(&'s mut self, read: impl FnOnce(&CarView<'s>, u32) -> T) -> T {
        let held = self.held;
        let view = CarView::new(&mut self.mem, held.map(|t| &t.car.own), held.map(|t| &t.car.wheels))
            .with_defs(held.map(|t| &t.defs))
            .with_core(held.map(|t| &t.core))
            .with_entities(held.map(|t| &t.entities));
        read(&view, self.car)
    }

    /// The wheels' store.
    pub fn wheel_view(&mut self) -> WheelView<'_> {
        let held = self.held;
        WheelView::new(&mut self.mem, held.map(|t| &t.car.wheels))
    }

    /// The float of a solid at the address `at`.
    pub fn solid_f32(&self, at: u32) -> f32 {
        self.held.and_then(|t| t.entities.read(at)).map_or_else(|| self.mem.f32(at), f32::from_bits)
    }

    /// The tyre of `wheel`: its state, scratch and setup.
    pub fn tyre(&self, wheel: u32) -> Frame {
        let scratch = wheel + TYRE_SCRATCH;
        self.held
            .and_then(|t| {
                let tyres = t.car.tyres.borrow();
                tyres.id_of(scratch).map(|id| {
                    tyres.frame(&self.mem, id, t.car.wheels.read(wheel, crate::wheel::layout::slot::wheel_angle))
                })
            })
            .unwrap_or_else(|| frame_of(&self.mem, scratch))
    }

    /// The strut of `wheel`.
    pub fn strut(&self, wheel: u32) -> Strut {
        let controller = wheel + STRUT;
        self.held
            .and_then(|t| {
                let struts = t.car.struts.borrow();
                struts.id_of(controller).and_then(|id| struts.struts.0[id.0])
            })
            .unwrap_or_else(|| StrutImage::of(&self.mem, controller).lift(&self.mem))
    }

    /// The car's drive state.
    pub fn drive(&mut self) -> DriveState {
        let drive = drive_at(self.car);
        match self.held.filter(|t| t.car.drive.is(drive)) {
            Some(t) => t.car.drive.view(&mut self.mem).state(),
            None => DriveState::load(&self.mem, self.drive_objects().state),
        }
    }

    /// Whether the tyre of `wheel` is built: the held tyre's captured pointers, else the image's.
    pub fn tyre_built(&self, wheel: u32) -> bool {
        let scratch = wheel + TYRE_SCRATCH;
        match self
            .held
            .and_then(|t| t.car.tyres.borrow().images.iter().flatten().find(|i| i.scratch == scratch).copied())
        {
            Some(image) => image.is_built(),
            None => crate::tyre::layout::is_built(&self.mem, scratch),
        }
    }

    /// The car's drive objects: the held drive's captured pointers, else the image's.
    pub fn drive_objects(&self) -> DriveObjects {
        let drive = drive_at(self.car);
        match self.held.filter(|t| t.car.drive.is(drive)) {
            Some(t) => t.car.drive.image.objects(),
            None => DriveObjects::at(&self.mem, drive),
        }
    }

    /// The car's engine objects: the held engine's captured pointers, else the image's.
    pub fn engine_objects(&self) -> EngineObjects {
        let engine = engine_at(self.car);
        match self.held.filter(|t| t.car.engine.is(engine)) {
            Some(t) => t.car.engine.image.objects(),
            None => EngineObjects::at(&self.mem, engine),
        }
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
            Some(t) => held(&t.car.engine.view(&mut self.mem).with_defs(Some(&t.defs)), engine),
            None => image(&self.mem, engine),
        }
    }
}
