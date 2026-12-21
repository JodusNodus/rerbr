//! The definitions a step reads, held read only (`notes/physics.md` "Store seam"). They are constant after the boot's
//! `ngp_init`: nothing in a step, and nothing between steps (setup adoption, a respawn, a restart) writes them; a
//! restart restores them with the snapshot. The boot captures each where its last writer finishes it: the bodies'
//! solid definitions after the physics files' walk ([`Blocks::add_solid_def`]), the car's and the physics
//! definition after `ngp_init` ([`Defs::capture`]); `UpdateMrr` reads the capture after setup adoption
//! (`store::typed::AdoptedDefs`). They hold:
//!
//! - no raw copy of a definition: every word a step reads is a named field of a decoded definition below (the physics
//!   definition's tail, the solids', the car's, the wheels', the mounted and hinged bodies', the struts', the tyres',
//!   the VCU's, the drive's and the engine's), found by the definition's address;
//!   each is [`checked`] against the image under the `poison` feature where a typed subsystem lifts it.
//!
//! The words a step writes inside a definition (the wheel definitions' frames `+0x880..+0x900`, the tyre setups'
//! by-load tables `+0x204..+0x284`) are typed state of their owners (the wheels', the tyres'), retired from the
//! image; their boot values are not read by a step. With the `poison` feature
//! the step watches the definition objects' bytes ([`Defs::guarded`], [`Defs::watched`], `Mem::watch_writes`): a write into them during a step
//! fails the run.

use std::ops::Range;

use crate::engine_driveline::layout::{DriveDefinition, EngineDefinition};
use crate::mem::Mem;
use crate::ngp::layout::address::CarTuning;
use crate::spring_damper::layout as strut;
use crate::spring_damper::Definition;
use crate::tyre::layout::TyreDef;
use crate::vcu::layout as vcu;
use crate::wheel::layout as wheel;

/// The car's definition's size, and the wheel definition's with where its strut definition and tyre setup lie in it.
const CAR_DEF_BYTES: u32 = 0x44E0;
const WHEEL_DEF_BYTES: u32 = 0x980;
const WHEEL_STRUT: u32 = 0x450;
const WHEEL_TYRE: u32 = 0x56C;

/// A held definition and its address.
#[derive(Clone, Debug, PartialEq)]
pub struct Held<T> {
    pub at: u32,
    pub def: T,
}

/// One held object's bytes, read once.
#[derive(Clone, Debug, PartialEq)]
struct Block {
    at: u32,
    name: &'static str,
    bytes: Box<[u8]>,
}

impl Block {
    fn end(&self) -> u32 {
        self.at + self.bytes.len() as u32
    }
}

/// Read-only objects a step reads by address, held off the image (see the module doc; the stage's collision
/// data is held in one too, `crate::stage::blocks`). A read that starts inside a block but runs past its end
/// is an error, never a fall to the image.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blocks(Vec<Block>);

/// The definition objects' blocks ([the module doc](self)).
pub type DefBlocks = Blocks;

impl Blocks {
    /// Reads the `len` bytes at `at` (once; not at 0). A range that overlaps blocks already held merges with them into
    /// one block (the bytes read again whole), so no two blocks overlap; the merged block keeps the first's name
    /// unless the new range spans it whole.
    pub fn add(&mut self, mem: &Mem, at: u32, len: u32, name: &'static str) {
        self.merge(at, len, name, false, |lo, hi, _| mem.read(lo, (hi - lo) as usize));
    }

    /// Holds `bytes` at `at`, built as values: [`Blocks::add`] without the read (the bytes of blocks it merges with
    /// kept where `bytes` does not cover them).
    pub fn insert(&mut self, at: u32, bytes: &[u8], name: &'static str) {
        self.merge(at, bytes.len() as u32, name, true, |lo, hi, merged| {
            let mut out = vec![0; (hi - lo) as usize];
            for b in merged {
                out[(b.at - lo) as usize..(b.end() - lo) as usize].copy_from_slice(&b.bytes);
            }
            out[(at - lo) as usize..(at - lo) as usize + bytes.len()].copy_from_slice(bytes);
            out
        });
    }

    /// Holds `at..at + len` with the bytes `bytes(lo, hi, merged)` gives for the range it spans once merged with the
    /// blocks it overlaps (`merged`); a range held already as one block is read again only when `overwrite`.
    fn merge(
        &mut self,
        at: u32,
        len: u32,
        name: &'static str,
        overwrite: bool,
        bytes: impl FnOnce(u32, u32, &[Block]) -> Vec<u8>,
    ) {
        if at == 0 || len == 0 {
            return;
        }
        let (mut lo, mut hi) = (at, at + len);
        let first = self.0.partition_point(|b| b.end() <= lo);
        let mut last = first;
        while self.0.get(last).is_some_and(|b| b.at < hi) {
            lo = lo.min(self.0[last].at);
            hi = hi.max(self.0[last].end());
            last += 1;
        }
        let spans = (lo, hi) == (at, at + len);
        let name = self.0.get(first).filter(|_| last > first && !spans).map_or(name, |b| b.name);
        if !overwrite && last == first + 1 && (lo, hi) == (self.0[first].at, self.0[first].end()) {
            return;
        }
        let bytes = bytes(lo, hi, &self.0[first..last]).into();
        self.0.splice(first..last, [Block { at: lo, name, bytes }]);
    }

    /// The `len` bytes at `at` where one block holds them whole; `None` where no block starts at or before
    /// `at`; an error where a read starts inside a block and runs past its end.
    #[inline]
    pub fn slice(&self, at: u32, len: usize) -> Option<&[u8]> {
        let k = self.0.partition_point(|b| b.end() <= at);
        let b = self.0.get(k).filter(|b| b.at <= at)?;
        let end = at.checked_add(len as u32).expect("a held read wraps");
        assert!(end <= b.end(), "{at:#x}..{end:#x} runs past the held block at {:#x} (+{:#x})", b.at, b.bytes.len());
        let o = (at - b.at) as usize;
        Some(&b.bytes[o..o + len])
    }

    /// Whether one block holds the whole range `at..at+len` (a partial overlap panics in [`Blocks::slice`]
    /// terms: this is `slice(..).is_some()` with the same error).
    #[inline]
    pub fn owns(&self, at: u32, len: usize) -> bool {
        self.slice(at, len).is_some()
    }

    /// The solid definition (`CSolid::CDef`) at `def`: a body's, a car's or a wheel's at the start of its own, within
    /// its allocation's `len` bytes (a car body's `CCarBody::CDef` is shorter).
    pub fn add_solid_def(&mut self, mem: &Mem, def: u32, len: u32) {
        self.add(mem, def, crate::rigid_body::layout::DEF_SIZE.min(len), "solid def");
    }

    /// Each block's address, name and bytes, in address order (the boot digest hashes them: `store::digest`).
    pub(crate) fn chunks(&self) -> impl Iterator<Item = (u32, &'static str, &[u8])> + '_ {
        self.0.iter().map(|b| (b.at, b.name, &b.bytes[..]))
    }

    /// The name of the block holding `at`.
    pub fn name_at(&self, at: u32) -> Option<&'static str> {
        let k = self.0.partition_point(|b| b.end() <= at);
        self.0.get(k).filter(|b| b.at <= at).map(|b| b.name)
    }

    /// The ranges the blocks stand for, named.
    pub fn watched(&self) -> impl Iterator<Item = (Range<u32>, String)> + '_ {
        self.0.iter().map(|b| (b.at..b.end(), format!("{} {:#x}", b.name, b.at)))
    }

    /// The word at `at`, where a block holds it.
    #[inline]
    pub fn get(&self, at: u32) -> Option<u32> {
        let k = self.0.partition_point(|b| b.end() <= at);
        let b = self.0.get(k).filter(|b| b.at <= at && at + 4 <= b.end())?;
        let o = (at - b.at) as usize;
        Some(u32::from_le_bytes(b.bytes[o..o + 4].try_into().expect("a word")))
    }

    /// The word at `at`: an error where no block holds it.
    #[inline]
    pub fn word(&self, at: u32) -> u32 {
        self.get(at).unwrap_or_else(|| panic!("{at:#x} is no held definition word"))
    }

    /// [`DefBlocks::word`] as a float.
    #[inline]
    pub fn float(&self, at: u32) -> f32 {
        f32::from_bits(self.word(at))
    }
}

/// Up to one definition of a kind per wheel slot: the slot's, unless an earlier slot holds it.
/// The tyre setup bytes the developer's tyre image keeps ([`Defs::tyre_setup_bytes`]).
pub const TYRE_SETUP_BYTES: u32 = 0x400;

pub type PerWheel<T> = [Option<Held<T>>; 4];

/// The definitions of a car's struts and tyres, each once, and its VCU's, its drive's and its engine's, with the
/// raw words of every definition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Defs {
    /// The byte ranges of the boot's definition objects, named: what a step must not write ([`Defs::watched`]).
    pub guarded: Vec<(Range<u32>, String)>,
    /// Each wheel's tyre setup bytes as the boot leaves them, for the developer's tyre image alone
    /// (`step::read::tyre_image_spans`): no step reads them.
    pub tyre_setup_bytes: Vec<(u32, Box<[u8]>)>,
    /// Every body's solid definition (`CSolid::CDef`: the registry's, the car's and each wheel's, which head their
    /// own definitions), decoded, by address (many bodies share one).
    pub solids: Vec<Held<crate::rigid_body::layout::Def>>,
    /// The car's definition words a step reads.
    pub car: Option<Held<crate::car_body::layout::CarDef>>,
    /// Each wheel's definition words, once per definition.
    pub wheels: Vec<Held<wheel::WheelDef>>,
    /// The mounted bodies' definitions, decoded at the boot's end (beside the hinged ones').
    pub mounted: Vec<Held<crate::physics_core::layout::MountedDef>>,
    pub struts: PerWheel<Definition>,
    pub tyres: PerWheel<TyreDef>,
    pub vcu: Option<Held<vcu::Def>>,
    pub drive: Option<Held<DriveDefinition>>,
    /// The engine's definition (the words its ports read, served at their addresses by the engine's view).
    pub engine: Option<Held<EngineDefinition>>,
    /// The hinged bodies' definitions, decoded at the boot's end (after `UpdateMrr`'s refresh built their
    /// frames, `entities::layout::capture_defs`); empty in the boot's staging capture, whose refresh reads
    /// the words it has just built from the store.
    pub hinges: Vec<Held<crate::entities::layout::HingeDef>>,
    /// NGP's per-car `.data` words, constant after the boot's `ngp_init` (`None` without NGP).
    pub ngp: Option<CarTuning>,
    /// The physics definition's tail words (`MaxTimeStep`, gravity, flags, debug and log flags, the
    /// velocity clamps), lifted at the capture (`None` where the boot image holds no keeper).
    pub physics: Option<Held<crate::physics_core::layout::PhysicsDef>>,
}

fn find<T>(list: &PerWheel<T>, at: u32) -> Option<&T> {
    list.iter().flatten().find(|held| held.at == at).map(|held| &held.def)
}

/// Lifts the definition at `at` into slot `k` of `list` unless an earlier slot holds it (or `at` is 0).
fn add<T>(list: &mut PerWheel<T>, k: usize, at: u32, lift: impl FnOnce(u32) -> T) {
    if at != 0 && find(list, at).is_none() {
        list[k] = Some(Held { at, def: lift(at) });
    }
}

impl Defs {
    /// The definitions of the boot's car `car` (its wheels', their struts' and tyres', its own, its VCU's, its
    /// drive's and its engine's, found by the typed captures of their pointers), the physics definition's and NGP's
    /// per-car words, as their last writers leave them, with the blocks captured before them (`blocks`: the bodies'
    /// solid definitions, which a car's or wheel's own block takes in): the car's from `img` (NGP's init,
    /// [`Defs::build_image`]), the bodies' and the physics definition's from the walk's records (`records`, the
    /// boot store's view), the physics object's pointer from `mem` and NGP's words from `mem` and `written`.
    pub fn capture(
        mem: &Mem,
        records: &Mem,
        img: &Mem,
        written: &crate::ngp::layout::car_init::Written,
        car: &crate::store::typed::CarTyped,
        mut blocks: DefBlocks,
    ) -> Self {
        let mut defs = Defs::default();
        // The bodies' solid definitions the boot captured (before the car's and the wheels' spans merge into them),
        // decoded at their last writer.
        for (at, name, _) in blocks.chunks() {
            if name == "solid def" {
                defs.solids.push(Held { at, def: crate::rigid_body::layout::Def::lift(records, at) });
            }
        }
        let solid = |defs: &mut Defs, at: u32| {
            if at != 0 && defs.solid(at).is_none() {
                defs.solids.push(Held { at, def: crate::rigid_body::layout::Def::lift(img, at) });
            }
        };
        solid(&mut defs, car.own.def);
        defs.car = Some(Held { at: car.own.def, def: crate::car_body::layout::CarDef::lift(img, car.own.def) });
        let struts = car.struts.borrow();
        for k in 0..4 {
            let Some(pointers) = car.wheels.pointers[k] else { continue };
            let def = pointers.def;
            let strut_def = struts.images[k].expect("a boot wheel's strut").definition;
            let tyre_def = pointers.tyre_def;
            assert!(
                def == 0 || (strut_def == def + WHEEL_STRUT && tyre_def == def + WHEEL_TYRE),
                "a wheel's strut definition and tyre setup lie in its definition"
            );
            // Without its frames (`DEF_FRAMES`): their home is the wheels' (`CarWheels::frames`), which `UpdateMrr`
            // writes.
            solid(&mut defs, def);
            if def != 0 && defs.wheels.iter().all(|held| held.at != def) {
                defs.wheels.push(Held { at: def, def: wheel::WheelDef::lift(img, def) });
            }
            blocks.add(records, def, wheel::DEF_FRAMES.start, "wheel def");
            blocks.add(records, def + wheel::DEF_FRAMES.end, WHEEL_DEF_BYTES - wheel::DEF_FRAMES.end, "wheel def");
            add(&mut defs.struts, k, strut_def, |def| strut::lift_definition(img, def));
            add(&mut defs.tyres, k, tyre_def, |def| TyreDef::lift(img, def));
            defs.tyre_setup_bytes.push((
                tyre_def,
                (tyre_def..tyre_def + TYRE_SETUP_BYTES)
                    .step_by(4)
                    .flat_map(|at| img.try_read(at, 4).map_or([0; 4], |b| b.try_into().expect("a word")))
                    .collect(),
            ));
        }
        blocks.add(records, car.own.def, CAR_DEF_BYTES, "car def");
        // Through the physics global where the image has it (a synthetic image may not map it).
        let image_word = |at: u32| mem.try_read(at, 4).map(|w| u32::from_le_bytes(w.try_into().expect("a word")));
        // The physics object and its keeper are the handover's capture (`exe_view::Singletons`); the lift only
        // follows them to the keeper's block.
        let world = image_word(crate::physics_core::layout::PHYSICS_GLOBAL).unwrap_or(0);
        let keeper = image_word(world + 0x24).unwrap_or(0);
        defs.physics =
            crate::physics_core::layout::PhysicsDef::lift(records, keeper).map(|def| Held { at: keeper, def });
        let unit = car.vcu.image.def;
        defs.vcu = (unit != 0).then(|| Held { at: unit, def: vcu::def(img, unit) });
        let drive = car.drive.image.def;
        // The step flags as the physics definition's record holds them.
        let flags =
            defs.physics.as_ref().map_or_else(|| crate::physics_core::layout::def_flags(mem), |held| held.def.flags);
        if drive != 0 {
            defs.drive = Some(Held { at: drive, def: DriveDefinition::lift(img, drive, flags) });
        }
        let engine = car.engine.image.def;
        defs.engine = (engine != 0).then(|| Held { at: engine, def: EngineDefinition::lift(img, engine) });
        if engine != 0 {
            let span = crate::engine_driveline::layout::ENGINE_DEF_BYTES;
            blocks.add(records, engine + span.start, span.end - span.start, "engine def");
        }
        defs.guarded = blocks.watched().collect();
        defs.ngp = CarTuning::read(mem, written);
        defs
    }

    /// The definitions of a world without a car: the bodies' solid definitions the boot captured (`blocks`, decoded
    /// from `records`) and the physics definition's tail, which the stage's queries and scenery read.
    pub fn world(mem: &Mem, records: &Mem, blocks: DefBlocks) -> Self {
        let mut defs = Defs::default();
        for (at, name, _) in blocks.chunks() {
            if name == "solid def" {
                defs.solids.push(Held { at, def: crate::rigid_body::layout::Def::lift(records, at) });
            }
        }
        let image_word = |at: u32| mem.try_read(at, 4).map(|w| u32::from_le_bytes(w.try_into().expect("a word")));
        let world = image_word(crate::physics_core::layout::PHYSICS_GLOBAL).unwrap_or(0);
        let keeper = image_word(world + 0x24).unwrap_or(0);
        defs.physics =
            crate::physics_core::layout::PhysicsDef::lift(records, keeper).map(|def| Held { at: keeper, def });
        defs
    }

    /// The memory holding only the car's definitions (its car definition, each wheel's, and the engine's blend tables)
    /// as the boot's store has them: what setup adoption's last writer and NGP's init mutate, and the capture lifts
    /// from; nothing else of the image is in it.
    /// `records` is the boot store's view (`BootStore::view`): the walk's records.
    pub fn build_image(records: &Mem, car: &crate::store::typed::CarTyped) -> Mem {
        let mem = records;
        let mut img = Mem::new();
        let mut map = |at: u32, len: u32| {
            if at != 0 && img.try_read(at, 1).is_none() {
                img.map(at, &mem.read(at, len as usize));
            }
        };
        map(car.own.def, CAR_DEF_BYTES);
        for pointers in car.wheels.pointers.iter().flatten() {
            map(pointers.def, WHEEL_DEF_BYTES);
        }
        // The engine's blend tables' record arrays and sub-tables, walked by their pointers.
        let engine = car.engine.image.def;
        for off in [crate::engine_driveline::layout::BOOST_TABLE, crate::engine_driveline::layout::BAND_TABLE] {
            let word = |at: u32| mem.try_read(at, 4).map(|w| u32::from_le_bytes(w.try_into().expect("a word")));
            let (Some(count), Some(records)) = (word(engine + off), word(engine + off + 4)) else { continue };
            if count == 0 || count > 4096 || records == 0 || mem.try_read(records, count as usize * 0xC).is_none() {
                continue;
            }
            map(records, count * 0xC);
            for k in 0..count {
                let row = records + 0xC * k;
                let (Some(n), Some(base)) = (word(row + 4), word(row + 8)) else { continue };
                if n != 0 && n <= 4096 && base != 0 && mem.try_read(base, n as usize * 0xC).is_some() {
                    map(base, n * 0xC);
                }
            }
        }
        img
    }

    /// The physics definition's `MaxTimeStep` (the keeper's `+0x1608c`), the step `CTimeKeeper::Check` divides by and
    /// the game's clock steps.
    pub fn max_time_step(&self) -> f32 {
        self.physics().max_time_step
    }

    /// The physics definition's decoded tail, where the capture lifted it (`None` on a synthetic image).
    #[inline]
    pub fn physics_def(&self) -> Option<crate::physics_core::layout::PhysicsDef> {
        self.physics.as_ref().map(|held| held.def)
    }

    /// The physics definition's decoded tail words, where the capture lifted them.
    #[inline]
    pub fn physics(&self) -> &crate::physics_core::layout::PhysicsDef {
        &self.physics.as_ref().expect("the physics definition's tail is held").def
    }

    /// NGP's per-car words: only NGP's hooks ask.
    #[inline]
    pub fn ngp(&self) -> &CarTuning {
        self.ngp.as_ref().expect("hooked only with NGP")
    }

    /// The car's definition at `at`: an error where it is not the held car's.
    #[inline]
    pub fn car(&self, at: u32) -> crate::car_body::layout::CarDef {
        self.car
            .as_ref()
            .filter(|held| held.at == at)
            .map(|held| held.def)
            .unwrap_or_else(|| panic!("{at:#x} is no held car definition"))
    }

    /// The wheel definition at `at`: an error where it is not a held wheel's.
    #[inline]
    pub fn wheel(&self, at: u32) -> wheel::WheelDef {
        self.wheels
            .iter()
            .find(|held| held.at == at)
            .map(|held| held.def)
            .unwrap_or_else(|| panic!("{at:#x} is no held wheel definition"))
    }

    /// Decodes the definitions of the mounted bodies `entities` holds (each body's `+0x34` word), beside the hinged ones'.
    pub fn lift_mounted(&mut self, mem: &Mem, entities: &crate::entities::layout::Entities) {
        use crate::entities::layout::{Body, Kind};
        for id in entities.ids() {
            if entities.kind(id) != Kind::Body(Body::Mounted) {
                continue;
            }
            let def = entities.word(mem, entities.address(id) + 0x34);
            if def != 0 && self.mounted.iter().all(|held| held.at != def) {
                self.mounted.push(Held { at: def, def: crate::physics_core::layout::MountedDef::lift(mem, def) });
            }
        }
    }

    /// The mounted definition at `at`; a step reads only the held ones.
    #[inline]
    pub fn mounted(&self, at: u32) -> &crate::physics_core::layout::MountedDef {
        self.mounted
            .iter()
            .find(|held| held.at == at)
            .map(|held| &held.def)
            .unwrap_or_else(|| panic!("{at:#x} is no held mounted definition"))
    }

    /// The solid definition at `at`, if held.
    #[inline]
    pub fn solid(&self, at: u32) -> Option<&crate::rigid_body::layout::Def> {
        self.solids.iter().find(|held| held.at == at).map(|held| &held.def)
    }

    /// The position of the solid definition at `at` among the held ones, in the registry's order.
    pub fn solid_position(&self, at: u32) -> Option<usize> {
        self.solids.iter().position(|held| held.at == at)
    }

    /// The strut definition at `at`, if held.
    #[inline]
    pub fn strut(&self, at: u32) -> Option<&Definition> {
        find(&self.struts, at)
    }

    /// The tyre setup at `at`, if held.
    #[inline]
    pub fn tyre(&self, at: u32) -> Option<&TyreDef> {
        find(&self.tyres, at)
    }

    /// The hinged definition at `at`, if held.
    #[inline]
    pub fn hinge(&self, at: u32) -> Option<&crate::entities::layout::HingeDef> {
        self.hinges.iter().find(|held| held.at == at).map(|held| &held.def)
    }

    /// The VCU's definition at `at`, if held.
    #[inline]
    pub fn vcu(&self, at: u32) -> Option<&vcu::Def> {
        self.vcu.as_ref().filter(|held| held.at == at).map(|held| &held.def)
    }

    /// The drive's definition at `at`, if held.
    #[inline]
    pub fn drive(&self, at: u32) -> Option<&DriveDefinition> {
        self.drive.as_ref().filter(|held| held.at == at).map(|held| &held.def)
    }

    /// The engine's definition at `at`, if held.
    #[inline]
    pub fn engine(&self, at: u32) -> Option<&EngineDefinition> {
        self.engine.as_ref().filter(|held| held.at == at).map(|held| &held.def)
    }

    /// The tyre setups' by-load tables a step scales (`+0x204..+0x284` of each held setup), named: retired
    /// from the image, held in the tyres' definitions.
    pub fn tyre_scaled_owned(&self) -> Vec<(Range<u32>, String)> {
        self.tyres
            .iter()
            .flatten()
            .map(|held| {
                (
                    held.at + crate::tyre::layout::SCALED_TABLES.start
                        ..held.at + crate::tyre::layout::SCALED_TABLES.end,
                    format!("tyre scaled tables {:#x}", held.at),
                )
            })
            .collect()
    }

    /// The byte ranges the held definitions stand for, named: what a step must not write.
    pub fn watched(&self) -> Vec<(Range<u32>, String)> {
        let mut out = self.guarded.clone();
        out.extend(self.physics.iter().map(|held| {
            let tail = crate::physics_core::layout::PHYSICS_TAIL;
            (held.at + tail.start..held.at + tail.end, "physics def tail".to_string())
        }));
        out.extend(self.ngp.iter().flat_map(|t| &t.watched).map(|&a| (a..a + 4, format!("ngp word {a:#x}"))));
        out
    }
}

/// `typed`, a held definition's answer; with the `poison` feature checked against the image's (`image`) during the
/// boot (after its handover the image holds no definition).
#[inline(always)]
pub fn checked<T: PartialEq + std::fmt::Debug>(typed: T, _image: impl FnOnce() -> T) -> T {
    #[cfg(feature = "poison")]
    if !crate::exe_view::handed_over() {
        let image = _image();
        assert_eq!(typed, image, "a typed definition's answer differs from the image's");
    }
    typed
}
