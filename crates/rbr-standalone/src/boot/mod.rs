//! `--boot`: the memory image the step starts from, built from the retail files and the exe's `.data`/`.rdata`,
//! with no snapshot. The load's objects are made by the load ports
//! (`rbr_physics::load`, `stage`, `physics_core`, `car_body`, `entities`) in the game's order, their blocks from the
//! boot's own allocator, zero-filled (decisions O2 and O4). Only the physics' and the gameplay's signal connections are
//! made (O1): the constructors' own links.
//!
//! The order: the exe's sections; the application's state word and the signal manager on it; the game flow's words;
//! the physics definition and the definition registry from the physics files; the car's setups; the physics object
//! (its state, scratch, time keeper and event pool) and the `.data` words the step reads; the ground; the stage world
//! (`.col`, `.trk`, `.mat`); the damage host; the car's collision grids; the car's placements (the car, its wheels and
//! bodies, by their factories); the fence (`.fnc`); the stack. Then `CCar::UpdateA720` runs on the runner, as the
//! setup's emit runs it in the game: the setups' adoption on the image ([`adopt_setups`]), the typed state built and
//! held ([`hold_for_mrr`]), `UpdateMrr` on it ([`update_mrr`]); then [`ngp_init`].
//!
//! The race is a [`Race`] its caller fills, its weather from `rbr_gameplay::weather` (the `.mat` table's words and the
//! wet meshes). The car placements' handles are LocoMotion's numbering of the car's and the flip spectators' nodes
//! ([`crate::handles`]).

use std::cell::Cell;
use std::collections::HashMap;
use std::io::Read;
use std::rc::Rc;

use crate::StageData;
use rbr_formats::data::Data;
use rbr_formats::lsp::{self, Node};
use rbr_formats::{car_pack, cars, fnc, lbs, markers, prime_lsp, rbz, sgc, stage_files, trk, world};
use rbr_gameplay::car_damage::CarriedDamage;
use rbr_gameplay::flow::FlowMode;
use rbr_gameplay::race_clock::AssistSettings;
use rbr_gameplay::race_options::{self, ChampionshipOptions, RaceOptions};
use rbr_gameplay::timing::TimeKeeper;
use rbr_gameplay::weather::Weather;
use rbr_physics::car_body::{self, damage};
use rbr_physics::collision::layout as collision;
use rbr_physics::entities;
use rbr_physics::load::{self, car_grids, layout as load_layout, Registry};
use rbr_physics::math::trig;
use rbr_physics::mem::{Mem, Pages};
use rbr_physics::physics_core::layout as physics;
use rbr_physics::physics_core::layout::construct::Heap as _;
use rbr_physics::physics_core::layout::physics_object::def_new_physics;
use rbr_physics::stage::layout as stage;
use rbr_physics::step::runner::Runner;
use rbr_physics::{
    ngp::layout::{car_init, runtime},
    stage::layout::{collision_copies, stage_init},
};
use rbr_school::{Bank, Lesson, SchoolRun};
use rbr_session::{Course, EndRule, LapRules};

use crate::handles;

mod hosts;

use hosts::{BootHeap, BuildHeap, CarMeshes, Files, NoCalls, PhysicsCalls, Profiler, StageCalls, HEAP_BASE};

/// NGP.dll's base in the reference runs; its `.data` (`0x10171000..0x10178000` at the file base) starts zeroed.
const NGP: car_init::Data = car_init::Data { base: runtime::BASE };
const NGP_DATA: (u32, usize) = (0x1017_1000, 0x7000);

/// A car placement's `CSigStuff` as the car load emits it (0x46b160, the same for every car): the part's registry name,
/// the section map name its handle is looked up by (the car body has none: handle 0), its collision grid, its flags
/// (1 wake, 2 parent of the next ones, 4 the last child) and its last word.
pub(crate) struct CarPart {
    name: &'static str,
    pub(crate) node: Option<&'static str>,
    grid: u32,
    flags: u32,
    tail: u32,
}

const fn part(name: &'static str, node: Option<&'static str>, grid: u32, flags: u32, tail: u32) -> CarPart {
    CarPart { name, node, grid, flags, tail }
}

/// The car load's placements in its order: the car (`"parent"`), the wheels, the bodies, the car body.
pub(crate) const CAR_PARTS: [CarPart; 13] = [
    part("CAR_ROOT", Some("parent"), 1, 3, 1),
    part("CAR_WHEEL_LF", Some("e_wheel_lf"), 0, 1, 0x101),
    part("CAR_WHEEL_RF", Some("e_wheel_rf"), 0, 1, 0x101),
    part("CAR_WHEEL_LB", Some("e_wheel_lb"), 0, 1, 0x101),
    part("CAR_WHEEL_RB", Some("e_wheel_rb"), 0, 1, 0x101),
    part("CAR_DOOR_L", Some("e_door_l"), 2, 0, 0x101),
    part("CAR_DOOR_R", Some("e_door_r"), 3, 0, 0x101),
    part("CAR_BONNET", Some("e_bonnet"), 4, 0, 0x101),
    part("CAR_EXHAUSTPIPE", Some("e_exhaust"), 5, 0, 0x101),
    part("CAR_BUMPER_F", Some("e_bumper_f"), 6, 0, 0x101),
    part("CAR_BUMPER_B", Some("e_bumper_b"), 7, 0, 0x101),
    part("CAR_WING", Some("e_wing"), 8, 0, 0x101),
    part("CAR_BODY", None, 0, 5, 0x101),
];

/// The air's temperature where none is given, °C: a mild stage day.
pub const AIR_TEMP: f32 = 20.0;
/// The road's over the air's where none is given, °C.
pub const ROAD_OVER_AIR: f32 = rerbr_tyre_model::tread::ROAD_OVER_AIR as f32;
/// What the physical car's tyres start at where nothing is given, °C (user decision 2026-12-23): the WRC's limit, heating
/// devices above 35 °C are prohibited (2026 WRC Sporting Regulations, art. 13.1.3).
pub const TYRE_TEMP: f32 = 35.0;
/// What they start at in a rally school lesson, °C: preheated, as the launcher's 60 °C, so the lessons' times stay as
/// easy to make as on tyres in their working window (user decision 2026-12-24).
pub const SCHOOL_TYRE_TEMP: f32 = 60.0;

/// The race the boot loads (lead decision 3a: a typed race configuration its caller fills, from a drive's `.auto` or
/// the launcher): `IRBRGame::StartGame`'s map, car and tyre, and the settings the game takes from its menus.
#[derive(Clone, Debug)]
pub struct Race {
    /// `StartGame`'s map: its flip spectators load before the car (`handles::objects_before_car`). A BTB stage's is the
    /// retail map whose characters it shows (`--btb`).
    pub map: u32,
    /// The `[CarNN]` of `Cars/Cars.ini`.
    pub car: u32,
    /// `StartGame`'s tyre (`TyreType04`, 0x566250's index): 0-2 tarmac, 3-5 gravel, 6 snow.
    pub tyre: u32,
    /// The physical car's air and road temperatures (`--air-temp`, `--road-temp`) and what its tyres start at
    /// (`--tyre-temp`), °C.
    pub air_temp: f32,
    pub road_temp: f32,
    pub tyre_temp: f32,
    /// The shares of the physical car's treads worn off at the start (`--tyre-wear`; LF, RF, LR, RR): a championship's
    /// stages since the last service, 0 new.
    pub tyre_wear: [f32; 4],
    /// The menu's race options: the damage level, the driver aids and the weather preset (`rbr_gameplay::race_options`).
    pub options: RaceOptions,
    /// The surface of the map's car files (`E14_4a1330`, [`surface`]); a community stage's own (`rsf::Surface`).
    pub surface: &'static str,
    /// `CWeatherDaemon`'s state after `StartGame`: the `.mat` entry's words (`E11_TyreCond`, 0x46f6c0) and the wet
    /// meshes.
    pub weather: Weather,
    /// The game flow's mode word (`[0x165fa90]`, `rbr_gameplay::flow::FlowMode`).
    pub flow_mode: u32,
    /// A championship stage's options (flow mode 3): the season's skill and damage level. None outside one.
    pub championship: Option<ChampionshipOptions>,
    /// A rally school lesson (flow mode 7): the flow's `+0xca4`. None outside the school.
    pub lesson: Option<Lesson>,
    /// A circuit session (`--laps`, `notes/session.md`): how it ends. None outside one.
    pub laps: Option<EndRule>,
    /// `QueryPerformanceFrequency` (Wine's in the reference runs).
    pub frequency: u64,
    /// NGP's `physics.rbz` (with its cars in their slots): the physics files come from it, parsed with NGP's keys.
    pub ngp_physics: std::path::PathBuf,
    /// An NGP car pack read in place of the slot's physics folder: what RSF copies to `Physics/<dir>/` before the
    /// game loads the slot, which is `car` (`car_pack::SLOT`). Its model comes through `Data::with_car`.
    pub car_source: Option<CarSource>,
    /// The player's NGP setup file's root group (`%sSetups/<name>.lsp`, `rbr_gameplay::setup`), walked on the setup after
    /// the default file as the game's loader layers it; none for the default setup.
    pub setup: Option<Vec<Node>>,
    /// The physical car's setup (`--setup FILE.json`: a patch over the car's core and variant).
    pub spec_setup: Option<rbr_car_spec::car::Setup>,
    /// The damage a championship carries into this stage (`rbr_gameplay::car_damage`); none for a fresh car.
    pub damage: Option<CarriedDamage>,
    /// A championship stage: the player's false starts so far in the rally (the jump-start penalty's index).
    pub false_starts: u8,
    /// NGP's `ForceFeedbackSensitivity<Surface>` percentages for gravel, tarmac and snow (100 leaves the car's).
    pub ffb_sensitivity: [i32; 3],
    /// NGP's `headGasketDurability` (1, its default, leaves the stall roll as 1.02's; `runtime::head_gasket`).
    pub head_gasket_durability: i32,
    /// Whether the boot keeps the tyre lab's footprint spans for `--tyre-image` (`Runner::keep_tyre_image`): a
    /// capture, no game setting.
    pub keep_tyre_image: bool,
    /// Whether the boot builds the stage's water map (`rerbr_water`, `notes/water.md`): ours, for the physical car,
    /// which reads it. A dry road builds none.
    pub water_map: bool,
    /// The physical car's set of tyres, `tyre` a kind of it (`Profile::tyres`).
    pub tyre_set: rerbr_tyre_model::catalogue::Set,
}

/// An added car: its pack, its spec and the tyres it runs on. The walk reads the pack's own files; the physical car
/// takes the spec, which is the pack's import. A car that comes from a spec (`--car-spec --car-model`) has no
/// pack: `pack` is `None`, `name` is the spec's car name and the walk's files are made from the spec
/// (`rbr_ngp_car::init_nodes`). A retail slot car has no source: the walk reads its physics folder.
#[derive(Clone, Debug)]
pub struct CarSource {
    pub pack: Option<car_pack::Pack>,
    /// The car's folder name (a pack's, without `.zip`; a spec car's, its `Car::name`).
    pub name: String,
    /// The folder of its `Physics/<brand>/tyres.lsp` (`car_pack::Resolved::tyre_brand`).
    pub tyre_brand: &'static str,
    /// The car's spec; NGP's boot of a car with no pack needs its `ngp` namespace.
    pub car: rbr_car_spec::car::Car,
}

impl Race {
    /// Whether the car's physics has its model's origin: a pack's and a retail car's do, as the game draws and collides
    /// the model there. A car of our own spec has the spec's (our Golf's is 11 cm lower than its model's).
    pub fn at_model_origin(&self) -> bool {
        self.car_source.as_ref().is_none_or(|source| source.pack.is_some())
    }

    /// How high the car model's origin is over its spec's on our physical car, m. A pack's and a retail car's specs have the
    /// model's own, as the game draws and collides the model there. The other specs (ours, and imports) have theirs on
    /// the ground at the ride the car is modelled at, and their models the ground at `ground_z` (`docs/cars.md`).
    pub fn model_origin(&self) -> f32 {
        match &self.car_source {
            Some(source) if source.car.source != Some(rbr_car_spec::car::Source::Ngp) => {
                -rbr_ngp_car::geometry::Params::default().ground_z as f32
            }
            _ => 0.0,
        }
    }

    /// A quick race of `map` and `car` on `tyre` in `weather` under the physics archive `ngp_physics`, with the default
    /// options (aids 0/1/0/1, damage level 1, damage selection 1) and flow mode 1 (the weather's state 2).
    pub fn quick_race(map: u32, car: u32, tyre: u32, weather: Weather, ngp_physics: std::path::PathBuf) -> Race {
        Race {
            map,
            car,
            tyre,
            air_temp: AIR_TEMP,
            road_temp: AIR_TEMP + ROAD_OVER_AIR,
            tyre_temp: TYRE_TEMP,
            tyre_wear: [0.0; 4],
            surface: surface(map),
            options: RaceOptions::default(),
            weather,
            flow_mode: FlowMode::QUICK_RALLY.value(),
            championship: None,
            lesson: None,
            laps: None,
            frequency: 10_000_000,
            setup: None,
            spec_setup: None,
            ngp_physics,
            car_source: None,
            damage: None,
            false_starts: 0,
            ffb_sensitivity: [100; 3],
            head_gasket_durability: 1,
            keep_tyre_image: false,
            water_map: false,
            tyre_set: Default::default(),
        }
    }

    /// The race as a championship stage: flow mode 3 with the season's options.
    pub fn in_championship(self, options: ChampionshipOptions) -> Race {
        Race { flow_mode: FlowMode::CHAMPIONSHIP.value(), championship: Some(options), ..self }
    }

    /// The race as a rally school lesson: flow mode 7 on the lesson's map with the lesson's tyre, in the race's car
    /// (the lesson's is car 5, [`Race::school_setup`]).
    pub fn in_school(self, lesson: Lesson) -> Race {
        let map = lesson.map();
        Race {
            map,
            tyre: lesson.tyre(),
            surface: surface(map),
            flow_mode: FlowMode::SCHOOL.value(),
            lesson: Some(lesson),
            ..self
        }
    }

    /// The penalty settings the race flow takes: the flow mode, the season's skill (+0x8e84) and the quick race's
    /// damage level (`0x1660850`).
    pub fn assist_settings(&self) -> AssistSettings {
        let skill = self.championship.map_or(0, |c| c.skill.word());
        AssistSettings {
            mode: self.flow_mode,
            rally_level: skill,
            level: self.options.damage.word(),
            false_starts: self.false_starts,
        }
    }

    /// The lesson's setup `LoadSchool` (0x48df80) parses over the car's default, in the lesson's own car (retail
    /// car 5). Ours: another car keeps its own default, which the school's setups are not made for.
    pub fn school_setup(&self) -> Option<&'static str> {
        let lesson_car = self.car == rbr_school::lesson::CAR && self.car_source.is_none();
        self.lesson.filter(|_| lesson_car).map(Lesson::setup_file)
    }

    /// A lesson's drive: the bank `Load020` (0x479020) builds from the stage's `Driveline` replay stream (a fresh
    /// bank's `InitState` and `ReadStream`, in mode 7), with the `.dls`'s table-7 string block for the speech.
    /// The pair codes' block base is left 0: only the speech reads them, as offsets into `strings`.
    pub fn school(&self, replay: &rbr_formats::dls::DlsReplayStream, strings: &[u8]) -> Option<SchoolRun> {
        let bank = Bank::from_stream(&Bank::fresh(), replay, 0);
        self.lesson.map(|lesson| SchoolRun::new(lesson, bank, strings.to_vec()))
    }

    /// A circuit session's rules (`--laps`) on the stage's course; none outside one, and an error for a stage that is
    /// not a circuit.
    pub fn circuit(&self, stage: &StageData) -> Result<Option<LapRules>, String> {
        let Some(rule) = self.laps else { return Ok(None) };
        let course = Course::load(&stage.markers, &stage.track);
        LapRules::new(&course, rule).map(Some).ok_or_else(|| {
            "--laps needs a circuit: a stage whose drive line is marked closed (`circuit = 1` in a BTB track.ini)"
                .into()
        })
    }

    /// The level `InitQuickRaceDamageHandler` (0x567640) gives the car in this flow mode.
    pub fn damage_level(&self) -> u32 {
        let championship = self.championship.unwrap_or_default().damage;
        race_options::damage_level(FlowMode(self.flow_mode), self.options.damage, championship).word()
    }

    /// Where `archive` (a data path) is read from: NGP's `physics.rbz` in its place.
    fn archive(&self, data: &Data, archive: &str) -> Result<std::path::PathBuf, String> {
        if archive == "Root/physics.rbz" {
            return Ok(self.ngp_physics.clone());
        }
        data.resolve(archive).ok_or(format!("{archive}: not found"))
    }
}

/// The surface of `map` (`E14_4a1330`, 0x4a1330): the suffix of the car's surface, setup and options files.
pub fn surface(map: u32) -> &'static str {
    match map {
        10..=18 => "snow",
        0x29..=0x31 | 0x49 | 0x55 | 0x56 | 0x5e => "tarmac",
        _ => "gravel",
    }
}

/// The tyre the reference drives start `map`'s surface on (their `.auto` tyre: 0 tarmac, 4 gravel, 6 snow).
pub fn default_tyre(surface: &str) -> u32 {
    match surface {
        "tarmac" => 0,
        "snow" => 6,
        _ => 4,
    }
}

/// `g_carNames` (0x7c18d4): each car's physics folder (`"Physics/t_coroll/"`).
const CAR_PHYSICS_DIRS: u32 = 0x007C_18D4;

/// The interactive objects' handles start here (`HedgeHog3D`'s numbering of the `(1, 6)` objects' instances).
pub const INTERACTIVE_HANDLE_BASE: u32 = 40000;

/// The stage's interactive objects' handles by `.trk` interactive id: the instances of the `.lbs`'s `(1, 6)` objects
/// numbered from 40000 in file order, each instance's first word its id (checked against tanner-corolla's 35 keys).
fn interactive_handles(lbs: &lbs::Lbs) -> HashMap<u32, u32> {
    lbs.chunks
        .iter()
        .filter_map(|c| match c {
            lbs::Chunk::Interactive(i) => Some(i),
            _ => None,
        })
        .flat_map(|i| i.objects.iter().flat_map(|o| o.visibility.iter().map(|v| v.unknown)))
        .zip(INTERACTIVE_HANDLE_BASE..)
        .collect()
}

/// The drive line's block (`CreateDriveLine`'s) for the `.trk`'s drive line: the original's, or larger for a line
/// over its 10000 entries (ours).
fn drive_line_size(track: &trk::TrkFile) -> u32 {
    let count = track.chunks.iter().filter_map(|c| match &c.payload {
        trk::ChunkPayload::DriveLine(d) => Some(d.records.len() as u32),
        _ => None,
    });
    rbr_physics::engine_driveline::layout::block_size(count.max().unwrap_or(0))
}

/// The car's start pose (0x46b160): the `.lbs` start location's `(x, z, y + 0.5)` (z up), turned about z by
/// `pi - yaw`, the quaternion `(0, 0, sin, cos)` of the half angle from the x87's `fsin` and `fcos`.
fn start_pose(start: &lbs::StartLocation) -> ([f32; 3], [f32; 4]) {
    let [x, y, z] = start.position;
    let half = (std::f32::consts::PI - start.rotation[1]) * 0.5;
    let at = trig::X87Ext80::from_f32(half);
    ([x, z, y + 0.5], [0.0, 0.0, trig::fsin(at).to_f32(), trig::fcos(at).to_f32()])
}

/// The car's files: its physics folder (the exe's table), the map's surface, the tyre brand (`LoadTyreBrand`, 0x48df00:
/// Pirelli for cars 5 and 7, a car pack's own) and the model (`Cars/Cars.ini`).
pub(crate) struct CarFiles {
    /// The car's physics folder (`Physics/t_coroll/`).
    dir: String,
    physics: [(&'static str, String); 4],
    setup: String,
    /// A lesson's setup (`Lesson::setup_file`), read after `setup`. `LoadSchool` (0x48df80) parses it alone; under NGP
    /// ours lays it over the car's default, which holds the NGP keys the 1.02 file lacks (`Features_NGP`, the speed
    /// maps): unverified against an NGP school run.
    school_setup: Option<&'static str>,
    options: [String; 2],
    model: String,
}

/// The folder of the tyres the car runs on (`Physics/<brand>/tyres.lsp`): a car pack's own, else the game's by slot.
fn tyre_brand(race: &Race) -> &'static str {
    match &race.car_source {
        Some(car) => car.tyre_brand,
        None if matches!(race.car, 5 | 7) => "pirelli",
        None => "michelin",
    }
}

/// The car's model file (`Cars/Cars.ini`'s slot of the race's car, where a pack or spec car's is put).
fn car_model(data: &Data, race: &Race) -> Result<String, String> {
    let ini = String::from_utf8_lossy(&read(data, "Cars/Cars.ini")?).into_owned();
    data.car_slots(cars::parse(&ini).map_err(|e| e.to_string())?)
        .into_iter()
        .find(|c| c.index == race.car as usize)
        .map(|c| c.file_name)
        .ok_or(format!("Cars.ini: no [Car{:02}]", race.car))
}

/// The bytes of the car's model file ([`car_model`]).
pub(crate) fn car_model_bytes(data: &Data, race: &Race) -> Result<Vec<u8>, String> {
    read(data, &car_model(data, race)?)
}

/// The files of NGP's `physics.rbz` that are no car's own and every car reads: the shared physics and its tyres.
pub(crate) fn shared_physics_files(race: &Race) -> [String; 2] {
    ["Physics/physics.lsp".into(), format!("Physics/{}/tyres.lsp", tyre_brand(race))]
}

/// The physics folder of the retail slot `car` in NGP's `physics.rbz` (`Physics/s_i2003/`, the exe's table).
pub(crate) fn retail_dir(car: u32) -> Result<String, String> {
    if car > 7 {
        return Err(format!("car {car}: not a retail car"));
    }
    rbr_formats::exe_data::u32(CAR_PHYSICS_DIRS + 4 * car)
        .and_then(rbr_formats::exe_data::c_str)
        .ok_or_else(|| "the exe's car folder is not text".into())
}

pub(crate) fn car_files(data: &Data, race: &Race) -> Result<CarFiles, String> {
    let dir = retail_dir(race.car)?;
    let surface = race.surface;
    let brand = tyre_brand(race);
    let model = car_model(data, race)?;
    Ok(CarFiles {
        physics: [
            ("Root/misc.rbz", "Misc/prime.lsp".into()),
            ("Root/physics.rbz", "Physics/physics.lsp".into()),
            ("Root/physics.rbz", format!("{dir}common.lsp")),
            ("Root/physics.rbz", format!("{dir}{surface}.lsp")),
        ],
        setup: format!("{dir}setups/d_{surface}.lsp"),
        school_setup: race.school_setup(),
        options: [format!("Physics/{brand}/tyres.lsp"), format!("{dir}r_{surface}.lsp")],
        model,
        dir,
    })
}

/// `CPC_Application` (`[0x7eac48]`, 0x1bd0 bytes) and its state word, which every signal selects its lists by.
const APPLICATION: u32 = 0x007E_AC48;
const APPLICATION_SIZE: u32 = 0x1BD0;
const APP_STATE: u32 = 0x728;
/// The signal manager's pointer (`g_signalManager`).
const SIGNALS: u32 = 0x0089_3600;
/// The game's flow object (`[0x165fa90]`): its mode word (+0) and the host `damage_select` reads (+0xc98, whose first
/// half-word is 0 in the reference run, so it reads the damage selection global).
const FLOW: u32 = 0x0165_FA90;
const FLOW_SIZE: u32 = 0xCB0;
const FLOW_HOST: u32 = 0xC98;
/// The flow's lesson word (`E59Extra::M5657b0`, 0x5657b0), which mode 7's tests read (`E60_566690`, 0x566690).
const FLOW_LESSON: u32 = 0xCA4;
/// The game's `CCompleteCarSetup` and `CCompleteCarSetupOptions` (NGP's `0x10011cb0` and `0x10013cd0` read them).
const COMPLETE_SETUP: u32 = 0x007E_CD00;
const SETUP_OPTIONS: u32 = 0x007E_CD04;
/// The time card's block (`CTimeKeeper::Init`'s).
const CARD_SIZE: u32 = 0x1E0;
/// The track state (its `.mat` image word at +0x148).
const TRACK_STATE_SIZE: u32 = 0x150;
/// Free memory for the original's temporaries (the placements, `SyncGrid`'s vertices, the fire mesh's descriptor).
const SCRATCH: u32 = 0x0030_0000;
const SCRATCH_SIZE: u32 = 0x1_0000;
const PLACEMENT_SIZE: u32 = 0x64;
/// A car placement's fields: the orientation, the extent, the grid, the registry index, the sort key, the flags, the
/// hook (the car's damage handler), the word 0xf, the position again (`x`, `z - 0.5`, `y`) and the last word.
const PLACEMENT_ORIENTATION: u32 = 0x10;
const PLACEMENT_EXTENT: u32 = 0x20;
const PLACEMENT_GRID: u32 = 0x34;
const PLACEMENT_INDEX: u32 = 0x38;
const PLACEMENT_OBJECT: u32 = 0x3C;
const PLACEMENT_HANDLE: u32 = 0x40;
const PLACEMENT_FLAGS: u32 = 0x44;
const PLACEMENT_HOOK: u32 = 0x48;
const PLACEMENT_F: u32 = 0x50;
const PLACEMENT_POSITION: u32 = 0x54;
const PLACEMENT_TAIL: u32 = 0x60;
/// The damage host's slots (0x10 into it, `DAMAGE_OPS_SIZE` apart).
const DAMAGE_SLOTS: u32 = 0x10;
/// The stack: the control payload at its bottom, `StepForward`'s return slot near its top.
const STACK_LO: u32 = 0x0010_0000;
const STACK_HI: u32 = 0x0020_0000;
const STEP_SLOT: u32 = STACK_HI - 0x1000;

/// The built image and where the step starts.
pub struct Image {
    pub mem: Mem,
    /// Whether the game mode starts the engine off (`engine_driveline::layout::starts_off`: a school lesson's).
    pub engine_starts_off: bool,
    /// The definition store the boot heap's definitions, setups and options are in, until the boot's end freezes it.
    pub store: std::sync::Arc<rbr_physics::store::boot_store::BootStore>,
    /// The pages of the boot's memory (base, size): its store's blocks and the build blocks ([`regions`]).
    pub regions: Vec<(u32, u32)>,
    /// The physics object `StepForward` steps and its return slot.
    pub physics: u32,
    pub slot: u32,
    /// The car and the block `UpdateA720` takes.
    pub car: u32,
    pub seed: u32,
    /// The car's setup block (adoption and the boot inputs still address it; the options block is addressed
    /// only by the game's pointer word, its values decoded below).
    pub setup: u32,
    /// The setup and options decoded from their blocks after the files' walks, with the race's selections
    /// applied (setup adoption still copies the image blocks).
    pub complete_setup: rbr_physics::load::CompleteSetup,
    pub setup_options: rbr_physics::load::SetupOptions,
    /// NGP.dll's `.data`.
    pub ngp: car_init::Data,
    /// The block for NGP's idle table (`car_init::IDLE_TABLE_SIZE` bytes), which its init builds.
    pub idle_table: u32,
    /// NGP's copies of the tyre definitions as the car loaded them.
    pub tyre_copies: car_init::TyreCopies,
    /// NGP's engine words as the DLL's load leaves them (`car_init::speed_ring`), which its init completes.
    pub ngp_engine: rbr_physics::ngp::layout::address::NgpEngine,
    /// The bodies' solid definitions, captured after the physics files' walk.
    pub solid_defs: rbr_physics::store::defs::Blocks,
    /// The stage's collision data, captured after the stage load (`.col`, trk and material writers).
    pub stage_blocks: rbr_physics::store::defs::Blocks,
    /// `DRIVE_LINE`'s word, as the trk load leaves it.
    pub drive_line: u32,
    /// The race's [`Race::ffb_sensitivity`], for NGP's init.
    pub ffb_sensitivity: [i32; 3],
    /// What the boot built, for the report.
    pub built: Vec<(&'static str, u64)>,
    /// The handles of the detachable car parts (`rbr_recording::detach::PARTS`): each part's animation object, with its index.
    pub detach: Vec<(u32, u32)>,
    /// The stage's start location as the car's pose (`start_pose`: x, z, y + 0.5, then the quaternion, z up).
    pub start: ([f32; 3], [f32; 4]),
    /// The stage's typed tables (drive line and material table) built directly from the stage files.
    pub stage: std::sync::Arc<rbr_physics::stage::typed::Stage>,
    /// The physics core's typed state built directly at boot.
    pub core: rbr_physics::physics_core::layout::Core,
    /// The `.col` image's address and size, as placed from the stage file.
    /// The entities and collision cells constructed while loading this world.
    pub entities: rbr_physics::entities::layout::Entities,
    pub collision: rbr_physics::collision::layout::SolverState,
    /// The rest of the world (the fences, the time keeper, the replay stand-in, the handover's values).
    pub world: rbr_physics::store::typed::BootWorld,
    /// The stage's water map where the race asked for one ([`Race::water_map`]) on a damp or wet road.
    pub water: Option<std::sync::Arc<rerbr_water::Field>>,
}

/// The collision meshes the car loader emits from the model file `model` (`bytes`): the body (id 1), then the parts.
fn car_collision_meshes(model: &str, bytes: &[u8]) -> Result<Vec<car_grids::CarMesh>, String> {
    let bodies: Vec<sgc::Collision> = sgc::parse(bytes)
        .map_err(|e| format!("{model}: {e:?}"))?
        .into_iter()
        .filter_map(|e| match e {
            sgc::Element::Collision(c) => Some(c),
            _ => None,
        })
        .collect();
    car_grids::car_meshes(&bodies).ok_or(format!("{model}: no car meshes"))
}

/// The car's collision body and its wheels as the model has them, both in the physics body's frame (x left, y back, z
/// up: the model's `(x, y, z)` as `(x, z, y)`, the car loader's own swap of the collision meshes).
pub(crate) struct ModelBody {
    /// The vertices of `c_e_body`, the mesh NGP builds its body grid from.
    pub vertices: Vec<[f32; 3]>,
    /// The model's four tyre nodes at rest (`sgc::wheel_nodes`), wheels 0 to 3.
    pub wheels: [[f32; 3]; 4],
    /// The body's zone maps: the mesh with its samples and the two byte maps the damage probe reads
    /// (`rerbr_car_damage::zones`).
    pub zones: rerbr_car_damage::ZoneMap,
}

pub(crate) fn car_model_body(data: &Data, race: &Race) -> Result<ModelBody, String> {
    let model = car_model(data, race)?;
    let bytes = read(data, &model)?;
    let body = car_collision_meshes(&model, &bytes)?
        .into_iter()
        .find(|m| m.id == 1)
        .ok_or(format!("{model}: no collision body"))?;
    let map = |m: car_grids::SampleMap| (m.size, m.data.unwrap_or_default());
    let zones = rerbr_car_damage::ZoneMap {
        vertices: body.vertices.clone(),
        faces: body.faces,
        samples: body.samples.unwrap_or_default(),
        map_a: map(body.map_a),
        map_b: map(body.map_b),
    };
    let vertices = body.vertices;
    let elements = sgc::parse(&bytes).map_err(|e| format!("{model}: {e:?}"))?;
    let nodes =
        sgc::wheel_nodes(&elements, &sgc::chained_worlds(&elements)).ok_or(format!("{model}: no wheel nodes"))?;
    Ok(ModelBody { vertices, wheels: nodes.rest.map(|[x, y, z]| [x, z, y]), zones })
}

fn read(data: &Data, path: &str) -> Result<Vec<u8>, String> {
    data.read(path).ok_or(format!("{path}: not found"))
}

/// A car file's root items by its name in the car's folder (`common.lsp`, `setups/d_gravel.lsp`).
pub(crate) type CarFile<'a> = Box<dyn Fn(&str) -> Result<Vec<Node>, String> + 'a>;

/// The car's files: the pack's own, or the retail slot's in NGP's `physics.rbz`; a car with no pack has them made from
/// its spec (`rbr_ngp_car::init_nodes`).
fn car_file<'a>(data: &'a Data, race: &'a Race, files: &'a CarFiles) -> Result<CarFile<'a>, String> {
    let Some(source) = &race.car_source else {
        return Ok(Box::new(|rest| archive_root(data, race, "Root/physics.rbz", &format!("{}{rest}", files.dir))));
    };
    if let Some(pack) = &source.pack {
        return Ok(Box::new(|rest| root_items(rest, &pack.read(rest)?)));
    }
    let trees = rbr_ngp_car::init_nodes(&source.car, race.surface).map_err(|e| format!("{}: {e}", source.name))?;
    Ok(Box::new(move |rest| {
        let tree = trees.get(&rest.to_ascii_lowercase()).ok_or(format!("the car's spec builds no {rest}"))?;
        Ok(load::root(tree).ok_or(format!("{rest}: no root group"))?.to_vec())
    }))
}

/// The root items of a physics file's `bytes`.
fn root_items(name: &str, bytes: &[u8]) -> Result<Vec<Node>, String> {
    let file = lsp::parse(&String::from_utf8_lossy(bytes)).map_err(|e| format!("{name}: {e:?}"))?;
    Ok(load::root(&file).ok_or(format!("{name}: no root group"))?.to_vec())
}

/// The root items of the physics file `name`: a car file (under the car's folder) from `car`, `prime.lsp` from its
/// embedded table, the rest from `archive`.
fn lsp_root(
    data: &Data,
    race: &Race,
    files: &CarFiles,
    car: &CarFile,
    archive: &str,
    name: &str,
) -> Result<Vec<Node>, String> {
    if let Some(rest) = name.strip_prefix(&files.dir) {
        return car(rest);
    }
    archive_root(data, race, archive, name)
}

/// The root items of the world's physics file `name`: `prime.lsp` from its embedded table, the rest from `archive`.
fn archive_root(data: &Data, race: &Race, archive: &str, name: &str) -> Result<Vec<Node>, String> {
    // `prime.lsp` is embedded-only (`rbr_formats::prime_lsp`): the built-in table, never the retail file.
    if name == "Misc/prime.lsp" {
        return Ok(load::root(&rbr_formats::prime_lsp::nodes()).ok_or(format!("{name}: no root group"))?.to_vec());
    }
    root_items(name, &archive_bytes(data, race, archive, name)?)
}

/// The bytes of the file `name` in the game's `archive` ([`Race::archive`]).
pub(crate) fn archive_bytes(data: &Data, race: &Race, archive: &str, name: &str) -> Result<Vec<u8>, String> {
    let path = race.archive(data, archive)?;
    let mut zip = rbz::open(&path).map_err(|e| format!("{archive}: {e}"))?;
    let mut bytes = Vec::new();
    rbz::by_name_in(&path, &mut zip, name)
        .map_err(|e| format!("{archive}/{name}: {e}"))?
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{archive}/{name}: {e}"))?;
    Ok(bytes)
}

/// The car placement `part` at `at` (its handle, the registry index `index`, the damage handler `hook`), as the car
/// load emits it: the car's at the start pose, the parts' at the origin with no rotation.
fn store_car_placement(
    mem: &mut Mem,
    at: u32,
    pose: &([f32; 3], [f32; 4]),
    part: &CarPart,
    handle: u32,
    index: u32,
    hook: u32,
) {
    mem.map(at, &[0; PLACEMENT_SIZE as usize]);
    let root = std::ptr::eq(part, &CAR_PARTS[0]);
    let (position, orientation) = pose;
    if root {
        for (k, &x) in position.iter().enumerate() {
            mem.set_f32(at + 4 * k as u32, x);
        }
    }
    let orientation = if root { *orientation } else { [0.0, 0.0, 0.0, 1.0] };
    for (k, &x) in orientation.iter().enumerate() {
        mem.set_f32(at + PLACEMENT_ORIENTATION + 4 * k as u32, x);
    }
    for k in 0..3 {
        mem.set_f32(at + PLACEMENT_EXTENT + 4 * k, 1.0);
    }
    mem.set_u32(at + PLACEMENT_GRID, part.grid);
    mem.set_u32(at + PLACEMENT_INDEX, index);
    mem.set_u32(at + PLACEMENT_OBJECT, 0);
    mem.set_u32(at + PLACEMENT_HANDLE, handle);
    mem.set_u32(at + PLACEMENT_FLAGS, part.flags);
    mem.set_u32(at + PLACEMENT_HOOK, hook);
    mem.set_u32(at + PLACEMENT_F, 0xf);
    let [x, y, z] = *position;
    for (k, v) in [x, z - 0.5, y].into_iter().enumerate() {
        mem.set_f32(at + PLACEMENT_POSITION + 4 * k as u32, v);
    }
    mem.set_u32(at + PLACEMENT_TAIL, part.tail);
}

/// Ends the boot's stack (the build's control payload, `UpdateMrr`'s frames): its block is cut from the store, not
/// retired, and the step's stack is the pages' (zero from the build's end).
pub fn cut_stack(image: &Image) {
    image.store.cut(STACK_LO, STACK_HI - STACK_LO);
}

/// The pages the store's blocks and the build blocks `built` lie in (the boot's memory, where a pointer the
/// recording holds elsewhere is relocated; the held stage blocks are cut from build blocks): runs of 4 KiB pages.
fn regions(store: &rbr_physics::store::boot_store::BootStore, built: &[std::ops::Range<u32>]) -> Vec<(u32, u32)> {
    const PAGE: u32 = 0x1000;
    let blocks = store.ranges().into_iter().map(|(r, _)| r);
    let mut runs: Vec<_> =
        blocks.chain(built.iter().cloned()).map(|r| r.start & !(PAGE - 1)..r.end.next_multiple_of(PAGE)).collect();
    runs.sort_unstable_by_key(|r| r.start);
    let mut out: Vec<std::ops::Range<u32>> = Vec::new();
    for r in runs {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out.into_iter().map(|r| (r.start, r.end - r.start)).collect()
}

/// What the files' walk makes: its records, the registry, the physics definition, the complete setup and the
/// options.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Walked {
    pub records: rbr_physics::store::records::Records,
    pub registry: Registry,
    pub def: u32,
    pub complete: u32,
    pub options: u32,
}

/// The physics files' walk (prime, `physics.lsp`, the car's common and surface files), then the setup's (the car's
/// default, the school's, the player's) and the options' (the tyre brand's `tyres.lsp`, the car's options), as the
/// game's loader runs them, into the walk's own records at the boot heap's next addresses (`next`). The car's files
/// come from `car` ([`car_file`]).
pub(crate) fn walk(
    data: &Data,
    race: &Race,
    car_files: &CarFiles,
    car: &CarFile,
    next: &Rc<Cell<u32>>,
) -> Result<Walked, String> {
    let mut records = rbr_physics::store::records::Records::default();
    let mut files = Files(next.clone());
    let mut registry = Registry::default();
    let def = load::new_physics_def(&mut records, &mut files);
    for (archive, file) in &car_files.physics {
        let root = lsp_root(data, race, car_files, car, archive, file)?;
        load::physics_file(&mut records, &mut files, &mut registry, def, &root)
            .map_err(|e| format!("{file}: {e:?}"))?;
    }
    let complete = files.alloc(&mut records, load_layout::COMPLETE_SETUP_SIZE);
    let options = files.alloc(&mut records, load_layout::SETUP_OPTIONS_SIZE);
    load::construct_complete_setup(&mut records, complete);
    load::construct_setup_options(&mut records, options);
    let root = lsp_root(data, race, car_files, car, "Root/physics.rbz", &car_files.setup)?;
    load::setup_file(&mut records, &mut files, complete, &root).map_err(|e| format!("{}: {e:?}", car_files.setup))?;
    if let Some(file) = car_files.school_setup {
        let root = lsp_root(data, race, car_files, car, "Root/physics.rbz", file)?;
        load::setup_file(&mut records, &mut files, complete, &root).map_err(|e| format!("{file}: {e:?}"))?;
    }
    if let Some(root) = &race.setup {
        load::setup_file(&mut records, &mut files, complete, root).map_err(|e| format!("the player's setup: {e:?}"))?;
    }
    for file in &car_files.options {
        let root = lsp_root(data, race, car_files, car, "Root/physics.rbz", file)?;
        load::options_file(&mut records, &mut files, options, &root).map_err(|e| format!("{file}: {e:?}"))?;
    }
    Ok(Walked { records, registry, def, complete, options })
}

/// The world's physics files' walk alone (prime and `physics.lsp`: the physics definition and the registry's
/// definitions), for a boot without a car: no setup, no options, and no game file: the embedded trees
/// (`rbr_formats::prime_lsp::nodes`, `rbr_formats::world::nodes`).
fn walk_world(next: &Rc<Cell<u32>>) -> Result<Walked, String> {
    let mut records = rbr_physics::store::records::Records::default();
    let mut files = Files(next.clone());
    let mut registry = Registry::default();
    let def = load::new_physics_def(&mut records, &mut files);
    for (file, tree) in [("Misc/prime.lsp", prime_lsp::nodes()), ("Physics/physics.lsp", world::nodes())] {
        let root = load::root(&tree).ok_or(format!("{file}: no root group"))?;
        load::physics_file(&mut records, &mut files, &mut registry, def, root).map_err(|e| format!("{file}: {e:?}"))?;
    }
    Ok(Walked { records, registry, def, complete: 0, options: 0 })
}

/// The image for `race` on `stage_name`, the application in state `app_state`.
pub fn build(data: &Data, stage_name: &str, app_state: u32, race: &Race) -> Result<Image, String> {
    build_with(data, stage_name, app_state, race, true)
}

/// The image of the stage alone, without a car (ours, `--physics physical`): the world's files and the stage's, none
/// of the car's (its files, damage host, meshes, placements, NGP's runtime and car objects). The car fields of the
/// [`Image`] are empty; [`Image::start`] is the stage's start location.
pub fn build_world(data: &Data, stage_name: &str, app_state: u32, race: &Race) -> Result<Image, String> {
    build_with(data, stage_name, app_state, race, false)
}

fn build_with(data: &Data, stage_name: &str, app_state: u32, race: &Race, with_car: bool) -> Result<Image, String> {
    if !stage_files::name(stage_name).eq_ignore_ascii_case(&race.weather.stage()) {
        return Err(format!("the race's weather loads {}, not {stage_name}", race.weather.stage()));
    }
    // The game thread loads at PC=24 (`notes/ngp.md`, "x87 precision"), NGP's race steps on its own thread aside.
    rbr_physics::fpu::set_precision(rbr_physics::fpu::Precision::Pc24);
    let pages = Pages::default();
    // The boot's memory is routed to its store (`store::boot_store`) from the lowest fixed-address block (the
    // stack) to the highest's end (NGP's `.data`): the store is the route's only memory, its blocks and held stage
    // blocks. The fixed-address blocks (the stack, the build's scratch, the exe's `.data` with the car's grids, NGP's
    // image) are registered up front, the heap's as they are allocated.
    let store = std::sync::Arc::<rbr_physics::store::boot_store::BootStore>::default();
    let bank = rbr_physics::collision::layout::col_grid_at(0);
    let mut mem =
        Mem::with_pages_around(pages.clone(), STACK_LO..NGP.at(NGP_DATA.0) + NGP_DATA.1 as u32, store.clone());
    let mut built = Vec::new();

    let ngp_tables = if with_car { Some(rbr_formats::ngp::load(data)?) } else { None };

    // The exe's `.data` (its initial globals and fixed objects, `exe_data`'s runs over zeros) as fixed-address store
    // blocks, the car's grids' (ids 0 to 9, below the stage's, which the car's meshes are built in, setup adoption
    // moves and `Typed::at_boot` decodes) its own; the stage's grids and statics are held over it
    // (`BootStore::hold_over`). Its `.rdata` is the store's read only from the exe's data (`exe_view::read_rdata`).
    // The standalone never maps executable instructions.
    let (exe_data, exe_size) = rbr_formats::exe_data::SECTIONS[1];
    let grids = rbr_physics::collision::layout::col_grid_at(10);
    // The boot's stack (the control payload at its bottom, the frames `UpdateMrr` runs in; `cut_stack` ends it) and
    // the original's temporaries (below the exe's sections).
    store.add(STACK_LO, STACK_HI - STACK_LO);
    store.add(SCRATCH, SCRATCH_SIZE);
    store.add(exe_data, bank - exe_data);
    store.add(bank, grids - bank);
    store.add(grids, exe_data + exe_size - grids);
    for &(at, words) in rbr_formats::exe_data::RUNS.iter().filter(|(at, _)| *at >= exe_data) {
        mem.map(at, &words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>());
    }
    rbr_physics::mem::exe_reads::start();
    // NGP's image: its `.rdata` and its `.data`, fixed-address blocks above the heap (with NGP's car alone).
    if let Some(tables) = &ngp_tables {
        let ngp_rdata = NGP.at(tables.rdata.address);
        store.add(ngp_rdata, tables.rdata.bytes.len() as u32);
        mem.map(ngp_rdata, &tables.rdata.bytes);
        store.add(NGP.at(NGP_DATA.0), NGP_DATA.1 as u32);
    }
    let heap =
        BootHeap { mem: mem.clone(), next: Rc::new(Cell::new(HEAP_BASE)), store: store.clone(), built: Rc::default() };

    // The application's state word and the signal manager on it (`CPC_Application`'s constructor).
    let app = heap.take_built(APPLICATION_SIZE);
    mem.set_u32(APPLICATION, app);
    mem.set_u32(app + APP_STATE, app_state);
    let signals = heap.take_built(load_layout::SIGNAL_COUNT * load_layout::SIGNAL_SIZE);
    load_layout::construct_signal_manager(&mut mem, signals, app + APP_STATE);
    mem.set_u32(SIGNALS, signals);

    // The game flow's words the step reads.
    let flow = heap.take_built(FLOW_SIZE);
    mem.set_u32(flow, race.flow_mode);
    let flow_host = heap.take_built(0x10);
    mem.set_u32(flow + FLOW_HOST, flow_host);
    if let Some(lesson) = race.lesson {
        mem.set_u32(flow + FLOW_LESSON, lesson.index());
    }
    mem.set_u32(FLOW, flow);
    // The menu settings the loads read (`E66MenuSettings`): the damage selection the step reads, and the others.
    for (at, word) in race.options.globals() {
        mem.set_u32(at, word);
    }
    if let Some(championship) = &race.championship {
        for (at, word) in championship.globals() {
            mem.set_u32(at, word);
        }
    }

    // The physics definition and the registry's definitions, from the physics files, then the car's setups (the
    // owners, their files): the walk's records (`store::records`), taken into the boot store after it.
    let files = if with_car { Some(car_files(data, race)?) } else { None };
    let car = files.as_ref().map(|files| car_file(data, race, files)).transpose()?;
    let Walked { records, registry, def, complete, options } = match (&files, &car) {
        (Some(files), Some(car)) => walk(data, race, files, car, &heap.next)?,
        _ => walk_world(&heap.next)?,
    };
    built.push(("registry entries", registry.entries().len() as u64));
    store.absorb(records);
    // The records decoded: the bodies' solid definitions (the car's and the wheels' are captured whole after NGP's
    // init), the setup and the options.
    let records = store.view();
    let mut solid_defs = rbr_physics::store::defs::Blocks::default();
    for entry in registry.entries() {
        if matches!(entry.factory.as_str(), "Solid" | "HingedBody" | "MountedBody" | "CarBody") {
            solid_defs.add_solid_def(&records, entry.def, store.len_at(entry.def));
        }
    }
    let (complete_setup, setup_options) = if with_car {
        mem.set_u32(COMPLETE_SETUP, complete);
        mem.set_u32(SETUP_OPTIONS, options);
        let setups = load::setups(complete);
        let mut complete_setup = load::CompleteSetup::lift(&records, complete);
        let setup_options = load::SetupOptions::lift(&records, options);
        let gear_selection = load::select_gear_rows(&complete_setup, &setup_options);
        load::store_gear_selection(&mut mem, complete, options, &gear_selection);
        complete_setup.drive.gear_rows = gear_selection.rows;
        load::store_tyre_type(&mut mem, &setups, options, race.tyre);
        for wheel in &mut complete_setup.wheels {
            wheel.tyre_type = race.tyre;
        }
        load::store_top_mounts(&mut mem, &setups, options, &complete_setup);
        for (wheel, wheel_options) in complete_setup.wheels.iter_mut().zip(&setup_options.wheels) {
            wheel.top_mount_position = load::select_top_mount(wheel, wheel_options);
        }
        let [auto_gears, gear_guard, neutral_lock, clutch_help] = race.options.aids.words();
        let aids = load::DriverAids { auto_gears, gear_guard, neutral_lock, clutch_help };
        complete_setup.vcu.aids = [aids.auto_gears, aids.gear_guard, aids.neutral_lock, aids.clutch_help];
        load::set_driver_aids(&mut mem, &setups, &aids);
        (complete_setup, setup_options)
    } else {
        Default::default()
    };

    // The physics object (`E46_InitPhysics`'s `CDef::Vf4c`), its event pool, and the `.data` words the step reads.
    let dls =
        markers::parse(&stage_files::read(data, stage_name, "dls")?).map_err(|e| format!("{stage_name}.dls: {e:?}"))?;
    let mut calls =
        PhysicsCalls { heap: BuildHeap(heap.clone()), keeper: TimeKeeper::load(&dls), prefilled: false, timer: None };
    let physics_at = def_new_physics(&mut mem, &mut calls, def);
    assert!(calls.prefilled, "CPhysics::CPhysics prefills the event pool");
    let timer = calls.timer;
    collision::prefill_pool(&mut mem);
    physics::set_def_global(&mut mem, def);
    physics::set_physics_global(&mut mem, physics_at);
    physics::store_frequency(&mut mem, race.frequency);
    load::enter_frame_sample(&mut mem, &mut Profiler);
    load::store_statics(&mut mem);
    let system = mem.u32(stage::COLLISION_SYSTEM);
    stage::collision_system_ctor(&mut mem, system);
    let replay = load::new_replay_stand_in(&mut mem, &mut BuildHeap(heap.clone()));

    // The ground, filed in the physics state's wall list (`CState::RegWall`).
    let ground_def = registry.def("Ground", "GROUND").ok_or("the files make no ground definition")?;
    let ground = entities::layout::ground_make(&mut mem, ground_def, 0, 0, &mut BuildHeap(heap.clone()), &mut NoCalls);
    let state = physics::state_of(&mem, physics_at);
    physics::push_item(&mut mem, physics::entity_list(state, false, false, true), ground);
    use entities::layout::{BootEntity, Entities, EntitySeed, HeldWorld, World};
    // The entities in constructor order: the stage world's (in build blocks) and the car's (in the pages).
    let mut entity_members = vec![(BootEntity::world(ground, World::Ground, 0x81, 0, HeldWorld::Ground), true)];

    // The stage world: the cell grid an earlier `E45_MD60` built (no wall yet), the `.col`, the `.trk` (the drive line,
    // the meshes and their placements) and the `.mat`.
    let track =
        trk::parse(&stage_files::read(data, stage_name, "trk")?).map_err(|e| format!("{stage_name}.trk: {e:?}"))?;
    let drive_line = heap.take_built(drive_line_size(&track));
    mem.set_u32(stage::DRIVE_LINE, drive_line);
    let mesh_capacity: usize = track
        .chunks
        .iter()
        .map(|c| match &c.payload {
            trk::ChunkPayload::CollisionMeshes(m) => m.meshes.len(),
            _ => 0,
        })
        .sum();
    let mesh_capacity = mesh_capacity as u32;
    let track_state = heap.take_built(TRACK_STATE_SIZE);
    let mesh_list = heap.take_built(4 * mesh_capacity);
    let col = stage_files::read(data, stage_name, "col")?;
    let mat = stage_files::read(data, stage_name, "mat")?;
    let lbs_bytes = stage_files::read(data, stage_name, "lbs")?;
    let lbs = lbs::parse(&lbs_bytes).map_err(|e| format!("{stage_name}.lbs: {e:?}"))?;
    let start = lbs
        .chunks
        .iter()
        .find_map(|c| match c {
            lbs::Chunk::StartLocation(s) => Some(*s),
            _ => None,
        })
        .ok_or(format!("{stage_name}.lbs: no start location"))?;
    let mut calls = StageCalls {
        heap: BuildHeap(heap.clone()),
        registry: registry.clone(),
        handles: interactive_handles(&lbs),
        keyed: 0,
        placements: 0,
        scratch: 0,
        mesh_list,
        mesh_capacity,
        meshes: 0,
        failed: None,
        wet: race.weather.wet_meshes(),
        entities: Vec::new(),
        cells: None,
    };
    stage::build_cell_grid(&mut mem, &mut calls);
    let col_image = heap.reserve(col.len() as u32);
    stage::load_col(&mut mem, &mut calls, col_image, &col).map_err(|e| format!("{stage_name}.col: {e:?}"))?;
    let typed_line = stage::load_trk(&mut mem, &mut calls, &track);
    if let Some(k) = calls.failed {
        return Err(format!("{stage_name}: stage placement {k} is not ported"));
    }
    built.push(("stage placements", calls.placements as u64));
    built.push(("interactive handles", calls.keyed as u64));
    built.push(("stage meshes", u64::from(calls.meshes)));
    entity_members.extend(calls.entities.drain(..).map(|e| (e, true)));
    let cells = calls.cells.take().expect("the stage constructed the cell grid");
    let mat_image = heap.take_built(mat.len() as u32);
    let (wear, wetness) = race.weather.mat_words();
    let typed_materials =
        stage::load_materials(&mut mem, track_state, mat_image, &mat, wear.as_bytes(), wetness.as_bytes());
    let water = match rerbr_water::Setting::of_mat_words(wear, wetness) {
        Some(setting) if race.water_map => Some(water_map(stage_name, &col, &mat, &track, setting)?),
        _ => None,
    };
    let drive_line = mem.u32(car_body::layout::DRIVE_LINE);
    let typed_stage = std::sync::Arc::new(rbr_physics::stage::typed::Stage {
        line: typed_line,
        materials: typed_materials.map(|m| (stage::MATERIAL_TABLE, m)),
        col: Some((col_image, col.len() as u32)),
    });

    let pose = start_pose(&start);
    // The car: its damage host, collision meshes and placements (`E46_Notify67d0` on each `CSigStuff` the car loader
    // emits), none without one.
    let (mut car, mut detach, mut tyre_copies, mut damage_at) = (0, Vec::new(), car_init::TyreCopies::default(), 0);
    if let Some(files) = &files {
        // The damage host (`E60Flow::M569270`): its slots reset, then the car's handler (slot 0) as the car load leaves it
        // before `UpdateA720` (whose `UpdateMrr` runs the handler's `Slot4`).
        let damage_host = heap.take_built(car_body::layout::DAMAGE_HOST_SIZE);
        car_body::layout::construct_damage_host(&mut mem, damage_host);
        let slot = |k: u32| damage_host + DAMAGE_SLOTS + car_body::layout::DAMAGE_OPS_SIZE * k;
        for k in 0..4 {
            damage::reset_damage(&mut car_body::layout::ResetPorts, &mut mem, slot(k));
        }
        match &race.damage {
            None => {
                for _ in 0..2 {
                    damage::reset_damage(&mut car_body::layout::ResetPorts, &mut mem, slot(0));
                }
            }
            // A championship stage after the first: the slot keeps the damage of the stage before
            // (`InitQuickRaceDamageHandler` 0x567640 does not reset it in mode 3), the words `CopyFrom` carries.
            Some(carried) => {
                for (at, word) in carried.words() {
                    mem.set_u32(slot(0) + at, word);
                }
            }
        }
        // `InitQuickRaceDamageHandler` (0x567640): `Set3FB0` with the flow mode's damage level (`0x1660850` in a quick
        // race, the championship's `0x1660c70` in mode 3).
        damage::set_level(&mut mem, slot(0), race.damage_level());

        // The car's collision grids: the car loader's meshes (grids 1-8, their names HedgeHog3D's, here a block at the
        // same offsets from a base) and `E02FireCollisionMesh`'s (grid 9).
        let model = &files.model;
        let model_bytes = read(data, model)?;
        let meshes = car_collision_meshes(model, &model_bytes)?;
        let names = load_layout::CAR_MESH_NAMES;
        let (low, high) = names.iter().fold((u32::MAX, 0), |(lo, hi), &(_, at)| (lo.min(at), hi.max(at)));
        let hh_base = heap.take_built(high - low + 0x20) - low;
        for (name, at) in names {
            mem.map(hh_base + at, &[name.as_bytes(), &[0]].concat());
        }
        load::emit_car_meshes(&mut mem, &mut CarMeshes { heap: heap.clone(), store: store.clone() }, hh_base, &meshes);
        load::emit_animation_object_mesh(&mut mem, SCRATCH);
        built.push(("car collision meshes", meshes.len() as u64 + 1));

        // The car's placements (`E46_Notify67d0` on each `CSigStuff` the car loader emits).
        // The cell grid's link blocks the car's filing makes are the grid's, in build blocks.
        let (mut factory_heap, mut cell_heap) = (BuildHeap(heap.clone()), BuildHeap(heap.clone()));
        let mut parts = load_layout::CarParts {
            registry: &registry,
            factory: load_layout::Factories(&mut factory_heap),
            heap: &mut cell_heap,
            sync_scratch: SCRATCH + 0x1000,
        };
        let nodes = handles::CarNodes::new(&model_bytes).map_err(|e| format!("{model}: {e}"))?;
        let before = handles::objects_before_car(data, &mem, race.map)?;
        for (k, part) in CAR_PARTS.iter().enumerate() {
            let at = SCRATCH + 0x80 * k as u32;
            let handle = match part.node {
                Some(node) => nodes.handle(&mem, node, race.tyre, before).map_err(|e| format!("{model}: {e}"))?,
                None => 0,
            };
            let index = registry.index(part.name).ok_or(format!("{}: not in the registry", part.name))?;
            if let Some(part) = part.node.and_then(rbr_recording::detach::part_index) {
                detach.push((handle, part));
            }
            store_car_placement(&mut mem, at, &pose, part, handle, index, slot(0));
            physics::notify_placement(&mut mem, &mut parts, at)
                .map_err(|_| format!("the car placement {} is not ported", part.name))?;
            if k == 0 {
                car = mem.u32(at + PLACEMENT_OBJECT);
            }
            entity_members.push((BootEntity::body(mem.u32(at + PLACEMENT_OBJECT), if k == 0 { 0 } else { car }), true));
        }
        built.push(("car placements", CAR_PARTS.len() as u64));
        damage_at = slot(0);
        tyre_copies = car_init::copy_tyre_defs(&mem, car);
    }
    let (shape, shape_bytes) = load::mesh_params();
    store.hold_over(shape, &shape_bytes, "grid shape");

    // The fence (`CFenceHandler::Read` on the stage's `.fnc`): its groups and their dummy objects, filed in the cells.
    let fence =
        fnc::parse(&stage_files::read(data, stage_name, "fnc")?).map_err(|e| format!("{stage_name}.fnc: {e}"))?;
    let (fence_members, fences) = stage::load_fence(&mut mem, &mut BuildHeap(heap.clone()), &fence);
    entity_members.extend(fence_members.into_iter().map(|e| (e, true)));
    built.push(("fence posts", fence.groups.iter().map(|g| g.posts.len() as u64).sum()));
    let seed = heap.take_built(load_layout::SEED_SIZE);
    if with_car {
        load_layout::store_seed(&mut mem, seed, complete);
    }
    if race.flow_mode == FlowMode::CHAMPIONSHIP.value() {
        // The season daemon's block (up to its skill word, +0x8e84), unbuilt and unread (the skill is
        // `Singletons::season_skill`): reserved so a championship's later boot addresses stay the original's.
        heap.reserve(0x8E84 + 4);
    }

    // NGP's runtime (its collision system copies), its heap objects (the speed ring as the DLL's load makes it, the
    // idle table's block): with NGP's car alone.
    let (ngp_engine, idle_table) = if with_car {
        let copies = [(); 3].map(|_| heap.reserve(stage::SYSTEM_SIZE));
        for (at, bytes) in copies.into_iter().zip(collision_copies(&mem, copies)) {
            store.hold(at, &bytes, "NGP collision system copy");
        }
        mem.set_ngp_runtime(runtime::Runtime::new(copies, race.head_gasket_durability));
        (
            car_init::speed_ring(&mut mem, NGP, heap.take_built(car_init::SPEED_RING_SIZE)),
            heap.take_built(car_init::IDLE_TABLE_SIZE),
        )
    } else {
        Default::default()
    };
    let stage_blocks = store.held();
    // The boot's end decodes the stage world from its build blocks alone (the store's view); the car from the image.
    let view = store.view();
    let seeds: Vec<_> =
        entity_members.iter().map(|(e, built)| EntitySeed::decode(if *built { &view } else { &mem }, e)).collect();
    let typed_entities = Entities::new_at_boot(&mem, car, state, &seeds);
    cells.finish_boot(&view);
    let links = collision::cell_links::CellLinks::new_at_boot(&view, &cells, &typed_entities, &seeds);
    use rbr_physics::step::timekeeper::layout::TimeKeeperOwn;
    let typed_core = physics::Core::decode(&view, physics_at, state);
    let damage_select = race.options.globals().into_iter().find(|&(at, _)| at == car_body::layout::DAMAGE_SELECT);
    let singletons = rbr_physics::exe_view::Singletons {
        signal_manager: signals,
        telemetry: replay,
        cell_grid: cells.grid(),
        physics: physics_at,
        physics_state: view.u32(physics_at + rbr_physics::exe_view::PHYSICS_STATE_AT),
        keeper: view.u32(physics_at + rbr_physics::exe_view::KEEPER_AT),
        step_scratch: view.u32(physics_at + rbr_physics::exe_view::STEP_SCRATCH_AT),
        physics_def: def,
        car,
        flow,
        damage_select: damage_select.expect("the menu globals set the damage selection").1,
        manager_wall: typed_entities.wall().unwrap_or(0),
        season_skill: race.championship.map_or(0, |c| c.skill.word()),
    };
    let handover = rbr_physics::store::typed::Handover {
        singletons,
        app_state,
        const_words: vec![
            (flow, race.flow_mode, "flow state"),
            (flow + FLOW_HOST, flow_host, "flow host"),
            (flow_host, 0, "flow host tag"),
        ],
    };
    let world = rbr_physics::store::typed::BootWorld {
        fences,
        time_keeper: timer.map(|(keeper, card)| TimeKeeperOwn::decode(&view, keeper, card)),
        replay_at: replay,
        replay_state: view.u32(replay + load_layout::REPLAY_STATE),
        handover,
        damage_at,
        damage_carried: race.damage.as_ref().map(|carried| carried.words().collect()),
        damage_level: race.damage_level(),
    };
    let typed_collision = collision::SolverState::new_at_boot(
        &view,
        collision::CollisionImage::of_scratch(singletons.step_scratch).solver,
        cells,
        links,
    );
    // The exe's static data the step reads from its file (`exe_view::static_word`): the build left it as the file holds it.
    rbr_physics::exe_view::check_static_data(&mem);

    // The step's stack, in the pages: the route covers it until the boot's end (`Runner::end_boot`).
    rbr_physics::mem::Backend::write(&pages, STACK_LO, &vec![0; (STACK_HI - STACK_LO) as usize]);
    built.push(("boot heap bytes", u64::from(heap.next.get() - HEAP_BASE)));
    let regions = regions(&store, &heap.built.borrow());
    Ok(Image {
        engine_starts_off: rbr_physics::engine_driveline::layout::starts_off(
            race.flow_mode,
            race.lesson.map_or(0, |lesson| lesson.index()),
        ),
        regions,
        mem,
        store,
        physics: physics_at,
        slot: STEP_SLOT,
        car,
        seed,
        setup: complete,
        complete_setup,
        setup_options,
        ngp: NGP,
        idle_table,
        tyre_copies,
        ngp_engine,
        solid_defs,
        stage_blocks,
        drive_line,
        ffb_sensitivity: race.ffb_sensitivity,
        built,
        detach,
        start: pose,
        stage: typed_stage,
        core: typed_core,
        entities: typed_entities,
        collision: typed_collision,
        world,
        water,
    })
}

/// The stage's water map in `setting` from its `.col` and `.mat`, along the drive line of `track`, under its trees
/// (`rerbr_water::build`).
fn water_map(
    stage_name: &str,
    col: &[u8],
    mat: &[u8],
    track: &trk::TrkFile,
    setting: rerbr_water::Setting,
) -> Result<std::sync::Arc<rerbr_water::Field>, String> {
    use rbr_formats::{col, mat};
    let started = std::time::Instant::now();
    let col = col::parse(col).map_err(|e| format!("{stage_name}.col: {e:?}"))?;
    let mat = mat::parse(mat).map_err(|e| format!("{stage_name}.mat: {e:?}"))?;
    let field = rerbr_water::build(&col, &mat, Some(track), setting);
    eprintln!(
        "water map: {stage_name} {:?} {:?}, {} tiles in {:.2?}",
        setting.level,
        setting.wear,
        field.tiles().len(),
        started.elapsed()
    );
    Ok(std::sync::Arc::new(field))
}

/// `CCar::UpdateA720(seed)` on the boot's car, as the setup's emit runs it, from below the step's
/// slot: the setups into the definitions and the car, and the bodies' first frames (`UpdateMrr`).
/// `CCar::UpdateA720` (its frame below the boot's slot) up to its last call: the setups into the definitions, on the
/// image.
pub fn adopt_setups(runner: &Runner, image: &Image) {
    runner.adopt_setups(image.slot - 0x100, image.car, image.seed);
}

/// The typed state `UpdateMrr` runs on, held by `runner` ([`Runner::hold_for_boot`]): the build's world, the car's
/// state from its inputs after setup adoption ([`read_boot_inputs`]) and the definitions as adoption leaves them.
pub fn hold_for_mrr(runner: &Runner, image: &Image) {
    let mem = runner.image();
    let car = rbr_physics::store::typed::CarBoot::new(&read_boot_inputs(&image.store.view(), image));
    // NGP's per-car words in the captured definitions are addressed from its base.
    let _ngp = rbr_physics::ngp::layout::address::Scope::new(image.ngp.base);
    let typed = rbr_physics::store::typed::Typed::at_boot(
        mem,
        &image.store.view(),
        image.car,
        image.stage.clone(),
        image.core.clone(),
        image.collision.clone(),
        image.entities.clone(),
        car,
        image.solid_defs.clone(),
        std::sync::Arc::new(image.stage_blocks.clone()),
        image.drive_line,
        image.world.clone(),
    );
    runner.hold_for_boot(typed);
}

/// `UpdateA720`'s last call, `CCar::UpdateMrr`, in its frame, on the typed state [`hold_for_mrr`] held.
pub fn update_mrr(runner: &Runner, image: &Image) {
    runner.update_mrr(image.slot - 0x100, image.car);
}

/// What the car systems' constructors read, once, after setup adoption and before NGP changes the definitions: the
/// car's objects and definitions as `view` (the boot store's) holds them, and the game mode's engine start.
pub fn read_boot_inputs(view: &Mem, image: &Image) -> rbr_physics::store::typed::CarInputs {
    let setups = load::setups(image.setup);
    let tyres = setups.wheels.map(|w| w.tyre);
    rbr_physics::store::typed::CarInputs::read(view, image.car, setups.vcu, tyres, image.engine_starts_off)
}

/// NGP's per-car init (`car_init::init`) and stage init as the race starts, after `UpdateA720`, on the boot's typed
/// state (`typed`, the definitions `UpdateMrr` ran on dropped first): the last writers of the definitions, which are captured
/// here, and of NGP's step-written words.
pub fn ngp_init(
    mem: &mut Mem,
    image: &Image,
    typed: &mut rbr_physics::store::typed::Typed,
) -> rbr_physics::store::typed::Initialized {
    typed.drop_mrr_defs();
    // The car's definitions alone, which NGP's init mutates and the capture lifts.
    let records = image.store.view();
    let mut img = rbr_physics::store::defs::Defs::build_image(&records, &typed.car);
    let car = car_init::Car {
        car: image.car,
        setup: image.complete_setup.clone(),
        options: image.setup_options.clone(),
        idle_table: image.idle_table,
        tyre_copies: image.tyre_copies.clone(),
        ffb_sensitivity: image.ffb_sensitivity,
    };
    let tables = rbr_formats::ngp::current().expect("boot loaded NGP data");
    let mut ngp_engine = image.ngp_engine.clone();
    let mut words = car_init::Written::default();
    let air = car_init::init(mem, &mut img, image.ngp, &mut words, car, tables, typed, &mut ngp_engine);
    // The replay manager is the boot's stand-in (`load::new_replay_stand_in`, its first words only): NGP's copy of
    // the timestep into the manager (+0x18b908) would land in whatever block lies there (a stage block's word on
    // track-12_O), so the init runs with no manager.
    let replay = mem.u32(physics::TELEMETRY_GLOBAL);
    mem.set_u32(physics::TELEMETRY_GLOBAL, 0);
    let (manager, entries) = stage_init(mem, physics::def_global(mem), tables);
    mem.set_u32(physics::TELEMETRY_GLOBAL, replay);
    // The material manager's entries leave the physics definition's store block for the stage blocks.
    image.store.cut(manager, entries.len() as u32);
    image.store.hold(manager, &entries, "material manager");
    let mut stage_blocks = image.stage_blocks.clone();
    stage_blocks.insert(manager, &entries, "material manager");
    // NGP's per-car words are addressed from its base.
    let _ngp = rbr_physics::ngp::layout::address::Scope::new(image.ngp.base);
    let defs =
        rbr_physics::store::defs::Defs::capture(mem, &records, &img, &words, &typed.car, image.solid_defs.clone());
    rbr_physics::store::typed::Initialized {
        defs,
        air,
        ngp_engine,
        stage_blocks: std::sync::Arc::new(stage_blocks),
        drive_line: image.drive_line,
        setup: image.complete_setup.clone(),
        setup_options: image.setup_options.clone(),
        store: image.store.clone(),
    }
}

/// The stage of a boot without a car as the runner holds it: the entities and the definitions the queries read.
#[cfg(test)]
mod tests {
    use super::*;
    use rbr_physics::store::typed::CarBoot;

    struct BootInputs {
        mem: Mem,
        owned: Vec<(std::ops::Range<u32>, String)>,
        writable: bool,
    }

    impl rbr_physics::mem::Backend for BootInputs {
        fn read(&self, at: u32, out: &mut [u8]) -> bool {
            for (range, name) in &self.owned {
                assert!(at + out.len() as u32 <= range.start || at >= range.end, "boot reads {name} at {at:#x}");
            }
            out.copy_from_slice(&self.mem.read(at, out.len()));
            true
        }

        fn write(&self, at: u32, bytes: &[u8]) {
            assert!(self.writable, "boot constructor writes its inputs");
            for (range, name) in &self.owned {
                assert!(at + bytes.len() as u32 <= range.start || at >= range.end, "boot writes {name} at {at:#x}");
            }
            let mut mem = self.mem.clone();
            mem.map(at, bytes);
        }
    }

    fn race(car: u32, car_source: Option<CarSource>) -> Race {
        let weather =
            Weather { map: 54, row: None, letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0, wear: 0 };
        Race { car_source, ..Race::quick_race(54, car, 4, weather, "ngp".into()) }
    }

    /// Where two walks' records first differ: the record and the offset, or the registry.
    fn first_difference(a: &Walked, b: &Walked) -> Option<String> {
        if (a.def, a.complete, a.options) != (b.def, b.complete, b.options) {
            return Some(format!(
                "owners {:#x?} against {:#x?}",
                (a.def, a.complete, a.options),
                (b.def, b.complete, b.options)
            ));
        }
        if a.registry != b.registry {
            return Some("the registry".into());
        }
        let (ra, rb): (Vec<_>, Vec<_>) = (a.records.ranges().collect(), b.records.ranges().collect());
        if ra != rb {
            return Some(format!("{} records against {}", ra.len(), rb.len()));
        }
        ra.iter().find_map(|r| {
            let (x, y) = (a.records.block(r.start), b.records.block(r.start));
            let k = x.iter().zip(y).position(|(p, q)| p != q)?;
            Some(format!("record {:#x}+{:#x}: {:#x} against {:#x}", r.start, k, x[k], y[k]))
        })
    }

    /// The walk of a car made from its spec (a car with no pack: AC's, the Golf) is the walk of its files, byte for byte
    /// with the same registry, where both exist: every retail slot (`rbr_ngp_car::import_retail`) and every pack in
    /// `RBR_RSF`'s `rsfdata/cars` (its import), on the three surfaces.
    #[test]
    fn the_walk_from_the_spec_is_the_walk_from_the_files() {
        let (Some(data), Some(archive)) = (Data::from_env(), std::env::var_os("RBR_NGP_PHYSICS")) else {
            eprintln!("skipping: RBR_DATA or RBR_NGP_PHYSICS not set");
            return;
        };
        // The walk alone, without the boot that loads NGP's key names.
        rbr_formats::ngp::load(&data).unwrap();
        let archive = std::path::PathBuf::from(archive);
        let packs: Vec<car_pack::Pack> = std::env::var_os("RBR_RSF")
            .map(|rsf| std::path::PathBuf::from(rsf).join("rsfdata/cars"))
            .and_then(|dir| std::fs::read_dir(dir).ok())
            .map(|list| {
                let mut paths: Vec<_> = list.filter_map(|e| Some(e.ok()?.path())).collect();
                paths.sort();
                paths.iter().filter_map(|p| car_pack::Pack::open(p).ok()).collect()
            })
            .unwrap_or_default();
        let from_files = |race: &Race| {
            let files = car_files(&data, race)?;
            let car = car_file(&data, race, &files)?;
            walk(&data, race, &files, &car, &Rc::new(Cell::new(HEAP_BASE)))
        };
        // The same car with no pack: its files are made from its spec.
        let from_spec = |race: &Race| {
            let car = match &race.car_source {
                Some(source) => source.car.clone(),
                None => rbr_ngp_car::import_retail(&archive, &retail_dir(race.car)?)?,
            };
            let source = CarSource { pack: None, name: car.name.clone(), tyre_brand: tyre_brand(race), car };
            from_files(&Race { car_source: Some(source), ..race.clone() })
        };
        // The compare tells two cars apart.
        let slot = |car| {
            let weather =
                Weather { map: 54, row: None, letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0, wear: 0 };
            from_spec(&Race::quick_race(54, car, 4, weather, archive.clone())).unwrap()
        };
        assert!(first_difference(&slot(0), &slot(1)).is_some(), "slots 0 and 1 walk alike");
        let (mut failed, mut proven, mut skipped) = (Vec::new(), 0, Vec::new());
        for (map, surface) in [(0x29, "tarmac"), (54, "gravel"), (10, "snow")] {
            let weather =
                Weather { map, row: None, letter: 0, cloud: 0, cloud_letter: 0, preset: 0, wetness: 0, wear: 0 };
            let base = Race::quick_race(map, 0, default_tyre(surface), weather, archive.clone());
            let mut check = |what: String, race: Race| match (from_files(&race), from_spec(&race)) {
                (Ok(a), Ok(b)) => match first_difference(&a, &b) {
                    None => proven += 1,
                    Some(d) => failed.push(format!("{what} {surface}: {d}")),
                },
                (Err(e), _) => skipped.push(format!("{what} {surface}: the files' walk: {e}")),
                (_, Err(e)) => failed.push(format!("{what} {surface}: the spec's walk: {e}")),
            };
            for car in 0..8 {
                check(format!("slot {car}"), Race { car, ..base.clone() });
            }
            for pack in &packs {
                let name = crate::race::pack_name(pack);
                let car = crate::race::pack_source(pack.clone(), "pirelli")
                    .unwrap_or_else(|e| panic!("{name}: the import: {e}"));
                check(name, Race { car: car_pack::SLOT, car_source: Some(car), ..base.clone() });
            }
        }
        eprintln!("{proven} walks equal; {} skipped (the files themselves do not walk):", skipped.len());
        for s in &skipped {
            eprintln!("  {s}");
        }
        assert!(failed.is_empty(), "{} differ:\n{}", failed.len(), failed.join("\n"));
        assert!(proven >= 24, "only {proven} walks compared");
    }

    #[test]
    fn the_tyre_brand_is_the_slots_for_a_retail_car_and_the_packs_for_an_rsf_car() {
        assert_eq!(
            [0, 3, 5, 6, 7].map(|car| tyre_brand(&race(car, None))),
            ["michelin", "michelin", "pirelli", "michelin", "pirelli"]
        );
        let pack = |tyre_brand| {
            Some(CarSource {
                pack: Some(car_pack::Pack::Dir("p".into())),
                name: "p".into(),
                tyre_brand,
                car: Default::default(),
            })
        };
        assert_eq!(tyre_brand(&race(car_pack::SLOT, pack("michelin"))), "michelin");
        assert_eq!(tyre_brand(&race(0, pack("pirelli"))), "pirelli");
    }

    #[test]
    fn the_car_state_reads_no_owned_word_with_fresh_and_carried_damage() {
        let (Some(data), Some(archive)) = (Data::from_env(), std::env::var_os("RBR_NGP_PHYSICS")) else {
            eprintln!("skipping: RBR_DATA or RBR_NGP_PHYSICS not set");
            return;
        };
        crate::physics::on_big_stack(|| {
            let weather = rbr_gameplay::weather::quick_race(
                &rbr_gameplay::weather::Season::load(),
                54,
                rbr_gameplay::weather::Preset::Good,
                Default::default(),
            )
            .unwrap();
            for (car, level, tyre) in [2, 4, 5, 6].into_iter().flat_map(|car| {
                race_options::DamageLevel::ALL
                    .into_iter()
                    .flat_map(move |level| (0..7).map(move |tyre| (car, level, tyre)))
            }) {
                for carried in [false, true] {
                    let mut race = Race::quick_race(54, car, tyre, weather, archive.clone().into());
                    race.options.damage = level;
                    if carried {
                        let mut damage = CarriedDamage::default();
                        for k in 0..4 {
                            damage.set(car_body::layout::handler::wheel_pair(0, k) + 4, (k as f32 * 0.25).to_bits());
                            let wheel = car_body::layout::handler::wheel(0, k);
                            for (offset, value) in [
                                (0, (k + 1) as f32 * 0.1),
                                (4, (k + 1) as f32 * 0.05),
                                (8, k as f32 * 0.2),
                                (0x10, (k as f32 - 1.5) * 0.25),
                            ] {
                                damage.set(wheel + offset, value.to_bits());
                            }
                            for sector in 0..8 {
                                damage.set(
                                    car_body::layout::handler::wheel_floats(0, k) + 4 * sector,
                                    ((k * 8 + sector) as f32 / 32.0).to_bits(),
                                );
                            }
                        }
                        race.damage = Some(damage);
                    }
                    let state = rbr_gameplay::stage::Stage::quick_race(54, car).load_ready().state();
                    let image = build(&data, &weather.stage(), state.value(), &race).unwrap();
                    let mut runner = Runner::new(image.mem.clone());
                    runner.ngp_base = image.ngp.base;
                    adopt_setups(&runner, &image);
                    let boot = CarBoot::new(&read_boot_inputs(runner.image(), &image));
                    let inputs = Mem::with_backend(std::sync::Arc::new(BootInputs {
                        mem: runner.image().clone(),
                        owned: boot.owned(),
                        writable: false,
                    }));
                    assert_eq!(CarBoot::new(&read_boot_inputs(&inputs, &image)), boot);
                    hold_for_mrr(&runner, &image);
                    update_mrr(&runner, &image);
                    let mut typed = runner.take_boot_typed();
                    let mut inputs = Mem::with_backend(std::sync::Arc::new(BootInputs {
                        mem: runner.image().clone(),
                        owned: typed.car.owned(),
                        writable: true,
                    }));
                    let init = ngp_init(&mut inputs, &image, &mut typed);
                    cut_stack(&image);
                    typed.finish_boot(runner.image(), init);
                }
            }
        })
        .unwrap();
    }
}
