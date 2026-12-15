//! The typed storage a step holds (B2, `notes/physics.md` "Store seam"): [`Typed`], the car's typed subsystems
//! ([`CarTyped`]), the physics core's (one per world, lifted and lowered with the car's) and the stage they run on. The car's are lifted from the image together and lowered together. The
//! struts and the tyres are borrowed by each of their runs (their runs do not nest); the VCU's state is in a cell and
//! the drive's and the engine's are borrowed per access, since their runs call each other through the host; the wheels'
//! fields and the car's own are borrowed one at a time, since their runs nest. The stage is lifted once per loaded stage
//! and never lowered (a step only reads it).

use std::cell::RefCell;
use std::ops::Range;
use std::sync::Arc;

use crate::car_body::layout::CarOwn;
use crate::collision::layout::CarCollision;
use crate::engine_driveline::layout::{CarDrive, CarEngine, DamageOptions};
use crate::entities::layout::{Entities, Fences};
use crate::mem::Mem;
use crate::ngp::layout::address::{NgpAir, NgpEngine};
use crate::physics_core::layout::Core;
use crate::spring_damper::layout::CarStruts;
use crate::stage::typed::Stage;
use crate::store::defs::Blocks;
use crate::store::defs::Defs;
use crate::tyre::layout::CarTyres;
use crate::vcu::layout::CarVcu;
use crate::wheel::layout::CarWheels;

/// What a step holds in typed storage: the car's state, the entity world, the physics core's, the stage's and the
/// definitions the car's subsystems read (lifted with the car's, read only: `defs`).
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    pub car: CarTyped,
    pub core: Core,
    pub stage: Arc<Stage>,
    pub defs: Defs,
    /// Every entity in the world, with the solid's held words where it is one: one search answers the lists and the
    /// solids alike. Every push, unlink, refile and walk, and every reader of a solid's words at its address, runs
    /// on it.
    pub entities: Entities,
    /// NGP's `.data` words a step writes (the atmosphere and the drag factor), as `ngp_init` leaves them and retired
    /// from the image: a step reads and writes them here only.
    pub air: NgpAir,
    /// NGP's engine-runtime words (starter held, modes, speed ring, idle table), beside the air.
    pub ngp_engine: RefCell<NgpEngine>,
    /// `DRIVE_LINE`'s word: the stage's drive line the boot writes and a step only reads (the boot's capture; a
    /// lifted frame reads it from the image).
    pub drive_line: u32,
    /// The material table's address (`MATERIAL_TABLE`): the stage load builds the table at that fixed
    /// address, lifted once beside `drive_line`; its contents are the typed stage's.
    pub sample_table: u32,
    /// The stage's collision data a step reads (the `.col` image, the grid bank, the material entries),
    /// lifted once after the stage load and read only: a step reads it here only (the bank grids' hit bytes
    /// are its one mutable part, held there).
    pub stage_blocks: Arc<Blocks>,
    /// The fence cloth a step keeps (each built group's base and segment flags), cloned by value with
    /// the rest of the typed state.
    pub fences: RefCell<Fences>,
    /// The engine option block's typed home (the damage handler's engine block): both writers' words,
    /// cloned by value with the rest of the typed state.
    pub damage_options: RefCell<DamageOptions>,
    /// The stage's time keeper and its card, lifted from the image once after the stage load
    /// builds them: a step reads and writes them here only.
    pub time_keeper: Option<crate::step::timekeeper::layout::TimeKeeperOwn>,
    /// The hinge link targets' two words by address, registered at attach (and lifted for the
    /// boot-attached bodies): the side objects `detach` clears and `Vf6cx` tests, held here only.
    pub link_targets: LinkTargets,
    /// The car's damage handler object, lifted from the boot image: the damage ports' words by
    /// address live here only.
    pub damage_handler: Option<crate::car_body::layout::DamageHandlerOwn>,
    /// The car and wheel spans' bytes as the boot left them (the frame record's base, immutable): the frame
    /// record is these with every typed home's words laid over, never the live image.
    pub frame_boot: Arc<[u8]>,
}

/// What the boot's `ngp_init` finishes, for [`Typed::from_boot`]: the car's boot state it updated, the definitions
/// captured at their last writers (`Defs::capture`) and NGP's step-written words as its writers built them.
#[derive(Debug)]
pub struct Initialized {
    pub car: CarBoot,
    pub defs: Defs,
    pub air: NgpAir,
    pub ngp_engine: NgpEngine,
    /// The stage's collision data and drive line word, captured where the stage load finishes them.
    pub stage_blocks: Arc<Blocks>,
    pub drive_line: u32,
}

/// The hinge link targets held by address: each target's two words, by their own addresses.
pub type LinkTargets = RefCell<std::collections::HashMap<u32, u32>>;

/// Every body's address in `entities` (the definitions a step reads are theirs and the car's).
fn body_addresses(entities: &Entities) -> Vec<u32> {
    entities
        .ids()
        .filter(|&id| matches!(entities.kind(id), crate::entities::layout::Kind::Body(_)))
        .map(|id| entities.address(id))
        .collect()
}

impl Typed {
    /// The car at `car`'s, its entities', the physics core's and the definitions' typed state, lifted from the image, on
    /// `stage`.
    pub fn lift(mem: &Mem, car: u32, stage: Arc<Stage>) -> Self {
        let car_typed = CarTyped::lift(mem, car);
        // The bodies filed in the collision cells, whether or not a state list holds them: the detectors pair them.
        let grid = car_typed.collision.links.bodies(mem);
        let entities = Entities::lift(mem, car, &grid);
        car_typed.collision.links.bind_entities(mem, &entities);
        let defs = Defs::lift(mem, car, &body_addresses(&entities));
        let stage_blocks = Arc::new(crate::stage::blocks::lift(mem, stage.col));
        let damage_base = car_typed.engine.image.options;
        let drive_damage_base = car_typed.drive.image.damage;
        let mut typed = Typed {
            car: car_typed,
            core: Core::lift(mem),
            stage,
            defs,
            entities,
            // A construction frame runs before `ngp_init` writes NGP's words: it holds none.
            air: NgpAir::default(),
            ngp_engine: RefCell::new(NgpEngine::default()),
            drive_line: mem.u32(crate::car_body::layout::DRIVE_LINE),
            sample_table: crate::stage::layout::MATERIAL_TABLE,
            stage_blocks,
            fences: RefCell::new(Fences::default()),
            damage_options: RefCell::new(DamageOptions::lift(mem, damage_base, drive_damage_base)),
            time_keeper: crate::step::timekeeper::layout::TimeKeeperOwn::lift(mem),
            link_targets: RefCell::new(std::collections::HashMap::new()),
            damage_handler: None,
            frame_boot: crate::step::runner::frame_bytes(mem).into(),
        };
        typed.register_boot_link_targets(mem);
        typed.lift_damage_handler(mem, car);
        typed
    }

    /// Builds [`Typed`] from the world constructed at boot and what `ngp_init` finished (`init`: the car's
    /// [`CarBoot`] state, the definitions captured at their last writers, NGP's step-written words).
    pub fn from_boot(
        mem: &Mem,
        car: u32,
        stage: Arc<Stage>,
        core: Core,
        collision: CarCollision,
        entities: Entities,
        init: Initialized,
    ) -> Self {
        let Initialized { car: boot, defs, air, ngp_engine, stage_blocks, drive_line } = init;
        boot.wheels.sync_blend_ops(mem);
        boot.own.sync_boot_words(mem);
        boot.engine.sync_record_words(mem);
        core.sync_boot_words(mem);
        let car_typed = CarTyped::from_boot(collision, boot);
        let damage_base = car_typed.engine.image.options;
        let drive_damage_base = car_typed.drive.image.damage;
        let mut typed = Typed {
            car: car_typed,
            core,
            stage,
            defs,
            entities,
            air,
            ngp_engine: RefCell::new(ngp_engine),
            drive_line,
            sample_table: crate::stage::layout::MATERIAL_TABLE,
            stage_blocks,
            fences: RefCell::new(Fences::default()),
            damage_options: RefCell::new(DamageOptions::lift(mem, damage_base, drive_damage_base)),
            time_keeper: crate::step::timekeeper::layout::TimeKeeperOwn::lift(mem),
            link_targets: RefCell::new(std::collections::HashMap::new()),
            damage_handler: None,
            frame_boot: crate::step::runner::frame_bytes(mem).into(),
        };
        typed.register_boot_link_targets(mem);
        typed.lift_damage_handler(mem, car);
        typed
    }

    /// Lifts the car's damage handler object without the words every other home holds inside it (the
    /// damage options, the tyres' wear, the struts' fade, ...): one home per word.
    fn lift_damage_handler(&mut self, mem: &Mem, car: u32) {
        debug_assert!(self.damage_handler.is_none());
        let elsewhere = self.retired().into_iter().map(|(range, _)| range).collect();
        self.damage_handler = crate::car_body::layout::DamageHandlerOwn::lift(mem, car, elsewhere);
    }

    /// Registers the hinge link targets of the car's boot-attached hinged bodies (their link word
    /// and the target's two words from the boot image).
    fn register_boot_link_targets(&self, mem: &Mem) {
        for i in 0..4 {
            if let Some(id) = self.entities.hinged_slot(i) {
                // The link word from the image: the entities were lifted before the boot attaches
                // wrote it (their typed copies are stale), and the boot image is finished here.
                let body = self.entities.address(id);
                self.register_link_target(mem.u32(body + 0x650), mem);
            }
        }
    }

    /// Registers the hinge link target at `at` (at attach, and at the lift for the boot-attached bodies): its two
    /// words are held here only from then on, taken from the damage handler where it held them (a target inside
    /// the handler), else from the image.
    pub fn register_link_target(&self, at: u32, mem: &Mem) {
        if at != 0 {
            let mut targets = self.link_targets.borrow_mut();
            for word in [at, at + 4] {
                let value = self.damage_handler.as_ref().and_then(|h| h.release(word)).unwrap_or_else(|| mem.u32(word));
                targets.insert(word, value);
            }
        }
    }

    /// The registered link target's word at `at`, where registered.
    pub fn link_target_word(&self, at: u32) -> Option<u32> {
        self.link_targets.borrow().get(&at).copied()
    }

    /// Stores the registered link target's word at `at`; false where no target registers there.
    pub fn set_link_target_word(&self, at: u32, value: u32) -> bool {
        match self.link_targets.borrow_mut().get_mut(&at) {
            Some(word) => {
                *word = value;
                true
            }
            None => false,
        }
    }

    /// Like [`Typed::lower`], with the struts', the drive's, the engine's and the car's own words too: at boot
    /// construction only, where the image is still being built frame by frame (`Runner::construct`'s scoped frames) and
    /// later frames read the words earlier ones wrote there. Never after retirement.
    pub fn lower_boot(&self, mem: &mut Mem) {
        self.car.lower_boot(mem, &self.entities);
        self.core.lower(mem);
        self.entities.lower_boot(mem);
    }

    /// The byte ranges retired from the image, named: a retired subsystem's typed state is never lowered
    /// ([`Typed::lower`]) and, under the `poison` feature, its image words stay poisoned permanently from the
    /// end of boot (any image access panics, between steps too).
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        let mut retired = self.car.retired();
        retired.extend(self.core.owned());
        retired.extend(self.entities.owned());
        retired.extend(self.air.retired());
        retired.extend(self.ngp_engine.borrow().retired());
        retired.extend(self.damage_options.borrow().retired());
        if let Some(keeper) = &self.time_keeper {
            retired.extend(keeper.owned());
        }
        for at in self.link_targets.borrow().keys() {
            retired.push((*at..*at + 4, "hinge link target".to_string()));
        }
        if let Some(handler) = &self.damage_handler {
            retired.extend(handler.owned());
        }
        retired.push((
            crate::car_body::layout::DRIVE_LINE..crate::car_body::layout::DRIVE_LINE + 4,
            "drive line pointer".to_string(),
        ));
        retired.push((0x007C_BB00..0x007C_BB04, "identity node pointer".to_string()));
        if self.entities.identity_at() != 0 {
            let at = self.entities.identity_at();
            retired.push((at..at + 0x10, "identity node".to_string()));
        }
        // The typed stage's own ranges name the table once it is loaded.
        let table = self.sample_table..self.sample_table + 0x808;
        if !retired.iter().any(|(r, _)| *r == table) {
            retired.push((table, "material table".to_string()));
        }
        // Wheel 0's transfer slot, held on the drive's typed state outside every table (wheel 1's
        // slot is a terms word, already retired with the state).
        let slot = self.car.drive.image.state - 0x98;
        retired.push((slot..slot + 4, "transfer slot".to_string()));
        // The words a step writes inside the definitions: the wheel definitions' frames and the tyre setups'
        // by-load tables, held by their owners (`CarWheels::frames`, the held `TyreDef`s), not by `Defs`.
        retired.extend(self.car.wheels.def_frames_owned());
        retired.extend(self.defs.tyre_scaled_owned());
        retired.extend(self.stage_blocks.watched());
        retired
    }

    /// Every owned byte range, named: the car's, the core's and the stage's.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut owned = self.car.owned();
        owned.extend(self.core.owned());
        owned.extend(self.entities.owned());
        owned.extend(self.stage.owned());
        owned.extend(self.air.retired());
        owned.extend(self.ngp_engine.borrow().retired());
        owned.extend(self.damage_options.borrow().retired());
        owned.push((
            crate::car_body::layout::DRIVE_LINE..crate::car_body::layout::DRIVE_LINE + 4,
            "drive line pointer".to_string(),
        ));
        owned.push((0x007C_BB00..0x007C_BB04, "identity node pointer".to_string()));
        // The typed stage's own ranges name the table once it is loaded.
        let table = self.sample_table..self.sample_table + 0x808;
        if !owned.iter().any(|(r, _)| *r == table) {
            owned.push((table, "material table".to_string()));
        }
        owned.extend(self.car.wheels.def_frames_owned());
        owned.extend(self.defs.tyre_scaled_owned());
        owned.extend(self.stage_blocks.watched());
        owned
    }

    /// The car's store over this state and `mem`: the step's car, its wheels and its solids typed, the rest the image's.
    pub fn car_view<'a>(&'a self, mem: &'a mut Mem) -> crate::car_body::layout::CarView<'a> {
        crate::car_body::layout::CarView::new(mem, Some(&self.car.own), Some(&self.car.wheels))
            .with_defs(Some(&self.defs))
            .with_core(Some(&self.core))
            .with_entities(Some(&self.entities))
            .with_damage(Some(&self.damage_options))
            .with_time_keeper(self.time_keeper.as_ref())
            .with_link_targets(Some(&self.link_targets))
            .with_damage_handler(self.damage_handler.as_ref())
    }

    /// The byte ranges a step must not write, named: the held definitions' and the stage blocks'.
    pub fn watched(&self) -> Vec<(Range<u32>, String)> {
        let mut watched = self.defs.watched();
        watched.extend(self.stage_blocks.watched());
        watched
    }

    /// The check behind the frame record being [`Typed::frame_boot`] under the typed words (the `poison` feature): no
    /// step wrote an image word of the car or wheel spans that no typed home holds. `record` is the frame record
    /// built, `live` the image: a word no home holds is the boot's in the record, so it is the boot's in the image.
    #[cfg(feature = "poison")]
    pub fn assert_frame_unwritten(&self, live: &Mem, record: &[u8], car: u32, wheels: &[u32]) {
        let held: std::collections::HashSet<u32> = self
            .car
            .image_words(car)
            .into_iter()
            .chain([car].into_iter().chain(wheels.iter().copied()).flat_map(|b| self.entities.image_words_at(b)))
            .map(|(at, _)| at)
            .collect();
        let car_len = crate::step::runner::CAR_BYTES;
        let spans = [(car, 0)]
            .into_iter()
            .chain(wheels.iter().enumerate().map(|(k, &w)| (w, car_len + k * rbr_recording::WHEEL_BYTES)));
        for (k, (base, at_record)) in spans.enumerate() {
            let len = if k == 0 { car_len } else { rbr_recording::WHEEL_BYTES };
            if base == 0 {
                continue;
            }
            for off in (0..len as u32).step_by(4).filter(|off| !held.contains(&(base + off))) {
                let word = live.u32(base + off);
                let at = at_record + off as usize;
                assert_eq!(
                    record[at..at + 4],
                    word.to_le_bytes(),
                    "a step wrote the image word {:#x} ({}) that no typed home holds",
                    base + off,
                    crate::step::runner::word_name(at / 4)
                );
            }
        }
    }
}

/// Car state built directly from boot inputs and updated by NGP's per-car init.
#[derive(Clone, Debug, PartialEq)]
pub struct CarBoot {
    pub struts: CarStruts,
    pub vcu: CarVcu,
    pub drive: CarDrive,
    pub engine: CarEngine,
    pub tyres: CarTyres,
    pub wheels: CarWheels,
    pub own: CarOwn,
}

/// Everything the car's boot constructors read from the boot image, gathered once ([`CarInputs::read`]): object
/// pointers, definition values and setup values. [`CarBoot::new`] builds the car's typed state from it alone.
#[derive(Clone, Debug)]
pub struct CarInputs {
    pub car: u32,
    pub struts: crate::spring_damper::layout::StrutsInputs,
    pub vcu: crate::vcu::layout::VcuInputs,
    pub drive: crate::engine_driveline::layout::DriveInputs,
    pub engine: crate::engine_driveline::layout::EngineImage,
    pub engine_roll: [u32; 4],
    pub tyres: crate::tyre::layout::TyresInputs,
    pub wheels: crate::wheel::layout::WheelsInputs,
    pub own_def: u32,
}

impl CarInputs {
    /// Reads the car at `car`'s inputs from the boot image, its VCU setup at `vcu_setup` and its four tyre setups at
    /// `tyre_setups`.
    pub fn read(mem: &Mem, car: u32, vcu_setup: u32, tyre_setups: [u32; 4]) -> Self {
        CarInputs {
            car,
            struts: crate::spring_damper::layout::StrutsInputs::read(mem, car),
            vcu: crate::vcu::layout::VcuInputs::read(mem, car, vcu_setup),
            drive: crate::engine_driveline::layout::DriveInputs::read(mem, car),
            engine: crate::engine_driveline::layout::EngineImage::of(mem, crate::car_body::layout::engine_at(car)),
            engine_roll: crate::engine_driveline::layout::roll_table_at_start(),
            tyres: crate::tyre::layout::TyresInputs::read(mem, car, tyre_setups),
            wheels: crate::wheel::layout::WheelsInputs::read(mem, car),
            own_def: CarOwn::definition_of(mem, car),
        }
    }
}

impl CarBoot {
    /// The constructors' state from `inputs`, with the race's damage level and carried damage words.
    pub fn new(inputs: &CarInputs, damage_level: u32, damage_word: impl Fn(u32) -> u32 + Copy) -> Self {
        Self {
            struts: CarStruts::new_at_boot(&inputs.struts, damage_level, damage_word),
            vcu: CarVcu::new_at_boot(&inputs.vcu),
            drive: CarDrive::new_at_boot(inputs.car, &inputs.drive),
            engine: CarEngine::new_at_boot(inputs.engine, inputs.engine_roll),
            tyres: CarTyres::new_at_boot(&inputs.tyres, damage_word),
            wheels: CarWheels::new_at_boot(&inputs.wheels, damage_word),
            own: CarOwn::new_at_boot(inputs.car, inputs.own_def),
        }
    }

    /// The image path kept for callers that lift an existing simulation.
    fn lift(mem: &Mem, car: u32) -> Self {
        Self {
            struts: CarStruts::lift(mem, car),
            vcu: CarVcu::lift(mem, car),
            drive: CarDrive::lift(mem, car),
            engine: CarEngine::lift(mem, car),
            tyres: CarTyres::lift(mem, car),
            wheels: CarWheels::lift(mem, car),
            own: CarOwn::lift(mem, car),
        }
    }

    /// Every changing car word the direct boot constructors own.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        self.struts
            .owned()
            .into_iter()
            .chain(self.vcu.owned())
            .chain(self.drive.owned())
            .chain(self.engine.owned())
            .chain(self.tyres.owned())
            .chain(self.wheels.owned())
            .chain(self.own.owned())
            .collect()
    }
}

/// The typed state of the car at one address.
#[derive(Clone, Debug, PartialEq)]
pub struct CarTyped {
    pub struts: RefCell<CarStruts>,
    pub vcu: CarVcu,
    pub drive: CarDrive,
    pub engine: CarEngine,
    pub tyres: RefCell<CarTyres>,
    pub wheels: CarWheels,
    pub own: CarOwn,
    pub collision: CarCollision,
}

impl CarTyped {
    /// The car at `car`'s typed state, lifted from the image.
    pub fn lift(mem: &Mem, car: u32) -> Self {
        Self::lift_with_collision(mem, car, CarCollision::lift(mem))
    }

    /// Like [`CarTyped::lift`], using a pre-built [`CarCollision`].
    pub fn lift_with_collision(mem: &Mem, car: u32, collision: CarCollision) -> Self {
        let boot = CarBoot::lift(mem, car);
        Self::from_boot(collision, boot)
    }

    /// Uses boot's directly constructed car subsystems.
    pub fn from_boot(collision: CarCollision, boot: CarBoot) -> Self {
        CarTyped {
            struts: RefCell::new(boot.struts),
            vcu: boot.vcu,
            drive: boot.drive,
            engine: boot.engine,
            tyres: RefCell::new(boot.tyres),
            wheels: boot.wheels,
            own: boot.own,
            collision,
        }
    }

    /// The retired words the boot reads back (all but the VCU's and the tyres'), at
    /// boot construction only (see [`Typed::lower_boot`]).
    pub fn lower_boot(&self, mem: &mut Mem, entities: &Entities) {
        self.struts.borrow().lower_boot(mem);
        self.drive.lower(mem);
        self.engine.lower(mem);
        self.own.lower(mem);
        self.wheels.lower(mem);
        self.collision.lower_boot(mem, entities);
    }

    /// The byte ranges retired from the image, named: every subsystem's owned words (the collision's the boot's). Their
    /// typed copies are the only copy and, under `poison`, their image words panic on any access from the end of
    /// boot. Two documented exceptions read or write them behind the gate: the frame record's span read
    /// (`Runner::frame_record_image`) and the tyre lab's footprint capture (`tyre_probe_image`).
    pub fn retired(&self) -> Vec<(Range<u32>, String)> {
        let mut retired = self.struts.borrow().owned();
        retired.extend(self.vcu.owned());
        retired.extend(self.drive.owned());
        retired.extend(self.engine.owned());
        retired.extend(self.engine.record_owned());
        retired.extend(self.tyres.borrow().owned());
        retired.extend(self.own.owned());
        retired.extend(self.own.synced_owned());
        retired.extend(self.wheels.owned());
        retired.extend(self.wheels.blend_owned());
        retired.extend(self.collision.retired());
        retired
    }

    /// The setup pointer (`+0x34`) of the car or of one of its wheels at `body`, as read at boot.
    pub fn body_def(&self, body: u32) -> Option<u32> {
        if body == self.own.at {
            return Some(self.own.def);
        }
        self.wheels.pointers_of(body).map(|p| p.def)
    }

    /// Every retired subsystem's owned words at their image addresses, for the frame record's lay-over
    /// (`step::read::frame_bytes`; the VCU, drive, engine and own state where theirs are the car's at `car`).
    pub fn image_words(&self, car: u32) -> Vec<(u32, u32)> {
        use crate::car_body::layout::{drive_at, engine_at, scratch_at};
        let mut words = self.struts.borrow().image_words();
        words.extend(self.wheels.image_words());
        if self.vcu.is(scratch_at(car)) {
            words.extend(self.vcu.image_words());
        }
        words.extend(self.tyres.borrow().state_image_words());
        if self.drive.is(drive_at(car)) {
            words.extend(self.drive.image_words());
        }
        if self.engine.is(engine_at(car)) {
            words.extend(self.engine.image_words());
        }
        if self.own.at == car {
            words.extend(self.own.image_words());
        }
        words.extend(self.collision.image_words());
        words
    }

    /// Every owned byte range, named.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut owned = self.struts.borrow().owned();
        owned.extend(self.vcu.owned());
        owned.extend(self.drive.owned());
        owned.extend(self.engine.owned());
        owned.extend(self.tyres.borrow().owned());
        owned.extend(self.wheels.owned());
        owned.extend(self.own.owned());
        owned.extend(self.collision.owned());
        owned
    }
}
