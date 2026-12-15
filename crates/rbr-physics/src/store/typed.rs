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
    /// The replay stand-in's address (the telemetry global's word) and its state word (`+0x10`, idle = 3 as
    /// the boot's stand-in leaves it; the standalone has no replay): `UpdateSeed` tests it each step.
    pub replay_at: u32,
    pub replay_state: u32,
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

/// What the boot's `ngp_init` finishes, for [`Typed::finish_boot`]: the definitions captured at their last writers
/// (`Defs::capture`) and NGP's step-written words as its writers built them.
#[derive(Debug)]
pub struct Initialized {
    pub defs: Defs,
    pub air: NgpAir,
    pub ngp_engine: NgpEngine,
    /// The stage's collision data and drive line word, captured where the stage load finishes them, with the
    /// material manager's entries where NGP's stage init finishes them.
    pub stage_blocks: Arc<Blocks>,
    pub drive_line: u32,
}

/// The definitions as setup adoption leaves them (`Defs::capture` after `adopt_setups`), for `UpdateMrr` alone: the
/// held typed state's until NGP's init captures the final ones ([`Typed::drop_adopted_defs`]); the two captures never
/// live together. S5 replaces it with one mutable boot store, which setup adoption and NGP's init write and the boot's
/// end freezes.
#[derive(Debug)]
pub struct AdoptedDefs(pub Defs);

/// The hinge link targets held by address: each target's two words, by their own addresses.
pub type LinkTargets = RefCell<std::collections::HashMap<u32, u32>>;

impl Typed {
    /// The typed state the boot holds for `UpdateMrr` (`Runner::hold_for_boot`): the world the build constructed
    /// (`core`, `collision`, `entities`), the car's state after setup adoption (`car`) and the definitions as
    /// adoption leaves them (`adopted`), the stage's geometry blocks and drive line as the stage load captured them
    /// (`stage_blocks`, `drive_line`: the material manager's entries are [`Typed::finish_boot`]'s). The damage handler is the car's damage source as the build left it; the
    /// homes inside it (the damage options, the struts' fade pairs, the tyres' wear, the hinge link targets) take
    /// their words from it at `UpdateMrr`'s attaches. NGP's words are [`Typed::finish_boot`]'s.
    #[allow(clippy::too_many_arguments)]
    pub fn at_boot(
        mem: &Mem,
        car: u32,
        stage: Arc<Stage>,
        core: Core,
        collision: CarCollision,
        entities: Entities,
        boot: CarBoot,
        adopted: AdoptedDefs,
        stage_blocks: Arc<Blocks>,
        drive_line: u32,
    ) -> Self {
        boot.wheels.sync_blend_ops(mem);
        boot.own.sync_boot_words(mem);
        boot.engine.sync_record_words(mem);
        core.sync_boot_words(mem);
        let mut typed = Typed {
            car: CarTyped::from_boot(collision, boot),
            core,
            stage,
            defs: adopted.0,
            entities,
            air: NgpAir::default(),
            ngp_engine: RefCell::new(NgpEngine::default()),
            drive_line,
            sample_table: crate::stage::layout::MATERIAL_TABLE,
            stage_blocks,
            fences: RefCell::new(Fences::default()),
            damage_options: RefCell::new(DamageOptions::default()),
            time_keeper: crate::step::timekeeper::layout::TimeKeeperOwn::lift(mem),
            replay_at: mem.u32(crate::physics_core::layout::TELEMETRY_GLOBAL),
            replay_state: {
                let at = mem.u32(crate::physics_core::layout::TELEMETRY_GLOBAL);
                if at != 0 {
                    mem.u32(at + 0x10)
                } else {
                    0
                }
            },
            link_targets: RefCell::new(std::collections::HashMap::new()),
            damage_handler: None,
            frame_boot: crate::step::runner::frame_bytes(mem).into(),
        };
        if let Some(wall) = typed.entities.wall() {
            typed.car.collision.hold_wall_leaves(wall);
        }
        // The car's grids as setup adoption leaves them (its hinged grids' vertices moved on the image):
        // their capture is here, at the adopted state, not at the build's lift.
        typed.car.collision.lift_car_grids(mem);
        let base = typed.entities.word(mem, crate::car_body::layout::damage_source_at(car));
        let elsewhere = typed.retired().into_iter().map(|(range, _)| range).collect();
        typed.damage_handler = crate::car_body::layout::DamageHandlerOwn::at(mem, base, elsewhere);
        typed
    }

    /// The definitions `UpdateMrr` ran on ([`AdoptedDefs`]), dropped before NGP's init captures the final ones.
    pub fn drop_adopted_defs(&mut self) {
        self.defs = Defs::default();
    }

    /// The boot's typed state finished by NGP's init (`init`: the definitions captured at their last writers and
    /// NGP's step-written words), checked against the image's copies of the pointers `UpdateMrr` set.
    pub fn finish_boot(mut self, mem: &Mem, init: Initialized) -> Self {
        let Initialized { defs, air, ngp_engine, stage_blocks, drive_line } = init;
        self.stage_blocks = stage_blocks;
        self.drive_line = drive_line;
        // The frame record's base after `ngp_init`'s span words (the copy `UpdateMrr` ran on is older).
        self.frame_boot = crate::step::runner::frame_bytes(mem).into();
        self.defs = defs;
        self.air = air;
        self.ngp_engine = RefCell::new(ngp_engine);
        self.assert_pointers(mem);
        self
    }

    /// Every pointer capture `UpdateMrr`'s attaches set equals its image copy (`step::car_body::attach`).
    fn assert_pointers(&self, mem: &Mem) {
        let car = &self.car;
        assert_eq!(
            car.own.damage_handler(),
            mem.u32(car.own.at + crate::car_body::layout::DAMAGE_HANDLER),
            "car damage handler"
        );
        assert_eq!(
            car.drive.image,
            crate::engine_driveline::layout::DriveImage::of(mem, car.drive.image.drive),
            "drive pointers"
        );
        assert_eq!(
            car.engine.image,
            crate::engine_driveline::layout::EngineImage::of(mem, car.engine.image.engine),
            "engine pointers"
        );
        for (k, image) in car.struts.borrow().images.iter().enumerate() {
            if let Some(image) = image {
                assert_eq!(
                    *image,
                    crate::spring_damper::layout::StrutImage::of(mem, image.controller),
                    "wheel{k} strut pointers"
                );
            }
        }
        for (k, image) in car.tyres.borrow().images.iter().enumerate() {
            if let Some(image) = image {
                assert_eq!(*image, crate::tyre::layout::TyreImage::of(mem, image.scratch), "wheel{k} tyre pointers");
            }
        }
        for (k, (wheel, pointers)) in car.wheels.wheels.iter().zip(&car.wheels.pointers).enumerate() {
            if let (Some((at, _)), Some(pointers)) = (wheel, pointers) {
                assert_eq!(*pointers, crate::wheel::layout::WheelPointers::of(mem, *at), "wheel{k} pointers");
            }
        }
    }

    /// Registers the hinge link target at `at` (`UpdateMrr`'s hinged attach): its two words, inside the damage
    /// handler, are held here only from then on.
    pub fn register_link_target(&self, at: u32) {
        let handler = self.damage_handler.as_ref().expect("the boot holds the damage handler");
        let words = handler.release_range(at..at + 8);
        let mut targets = self.link_targets.borrow_mut();
        targets.insert(at, words[0]);
        targets.insert(at + 4, words[1]);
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
        if self.replay_at != 0 {
            retired.push((self.replay_at + 0x10..self.replay_at + 0x14, "replay state".to_string()));
        }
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
        retired.extend(self.fences.borrow().retired());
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
        if self.replay_at != 0 {
            owned.push((self.replay_at + 0x10..self.replay_at + 0x14, "replay state".to_string()));
        }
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
    /// The constructors' state from `inputs`, after setup adoption: `UpdateMrr` runs on it next.
    pub fn new(inputs: &CarInputs) -> Self {
        Self {
            struts: CarStruts::new_at_boot(&inputs.struts),
            vcu: CarVcu::new_at_boot(&inputs.vcu),
            drive: CarDrive::new_at_boot(inputs.car, &inputs.drive),
            engine: CarEngine::new_at_boot(inputs.engine, inputs.engine_roll),
            tyres: CarTyres::new_at_boot(&inputs.tyres),
            wheels: CarWheels::new_at_boot(&inputs.wheels),
            own: CarOwn::new_at_boot(inputs.car, inputs.own_def),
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
