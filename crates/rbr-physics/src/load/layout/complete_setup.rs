//! `CCompleteCarSetup` and `CCompleteCarSetupOptions`: their members, constructors, files, the seed block and the
//! selections and copies `CCar::UpdateA720` makes from them.

use rbr_formats::lsp::Node;
use rbr_formats::lsp_keys::Class;

use crate::engine_driveline::layout as drive;
use crate::load::DriverAids;
use crate::mem::Mem;
use crate::ntweak::{self, ApplyHost, Unsupported};
use crate::store::records::Words;
use crate::{car_body, spring_damper, tyre, vcu, wheel};

/// `CCompleteCarSetup`'s vtable (0x72ed24) and its members: the car, drive, engine and control unit setups, then the
/// wheels', spring dampers' and tyres' setups (first one, stride), in `CCompleteCarSetup::CCompleteCarSetup`'s order.
const COMPLETE_SETUP_VTABLE: u32 = 0x0072_ED24;
const CAR_SETUP: u32 = 0xC;
const DRIVE_SETUP: u32 = 0x48;
const ENGINE_SETUP: u32 = 0x684;
const VCU_SETUP: u32 = 0x6A0;
const WHEEL_SETUPS: (u32, u32) = (0x1210, 0x70);
const SPRING_SETUPS: (u32, u32) = (0x13D0, 0x9C);
const TYRE_SETUPS: (u32, u32) = (0x1640, 0x30);
/// `CCompleteCarSetupOptions`'s vtable (0x72ecac) and its members, in its constructor's order: the car, drive, control
/// unit and engine options, then the spring dampers', tyres' and wheels' options and the seven tyre types (first one,
/// stride).
const SETUP_OPTIONS_VTABLE: u32 = 0x0072_ECAC;
const CAR_OPTIONS: u32 = 0x10;
const DRIVE_OPTIONS: u32 = 0x220;
const VCU_OPTIONS: u32 = 0x12DC;
const ENGINE_OPTIONS: u32 = 0x13A8;
const SPRING_OPTIONS: (u32, u32) = (0x13E4, 0x18C);
const TYRE_OPTIONS: (u32, u32) = (0x1A14, 0x3C);
const WHEEL_OPTIONS: (u32, u32) = (0x1B10, 0x320);
const TYRE_TYPES: (u32, u32) = (0x2790, 0x6AC);
/// `tyres.lsp`'s tyre types, `TyreType00` to `TyreType06`.
const TYRE_TYPE_COUNT: u32 = 7;

/// The `n`-th object of an array member (first one, stride) of the owner at `owner`.
fn nth(owner: u32, (first, stride): (u32, u32), n: u32) -> u32 {
    owner + first + n * stride
}

/// `CCompleteCarSetup::CCompleteCarSetup` (0x47f770) on the owner at `at`: an unnamed tweak, its vtable, then its
/// setups.
pub fn construct_complete_setup<W: Words + ?Sized>(mem: &mut W, at: u32) {
    ntweak::construct_base(mem, at, 0);
    mem.set_u32(at, COMPLETE_SETUP_VTABLE);
    car_body::layout::construct_setup(mem, at + CAR_SETUP);
    drive::construct_drive_setup(mem, at + DRIVE_SETUP);
    drive::construct_engine_setup(mem, at + ENGINE_SETUP);
    vcu::layout::construct_setup(mem, at + VCU_SETUP);
    for n in 0..4 {
        wheel::layout::setup_ctor(mem, nth(at, WHEEL_SETUPS, n));
    }
    for n in 0..4 {
        spring_damper::layout::construct_setup(mem, nth(at, SPRING_SETUPS, n));
    }
    for n in 0..4 {
        tyre::layout::construct_setup(mem, nth(at, TYRE_SETUPS, n));
    }
}

/// `CCompleteCarSetupOptions::CCompleteCarSetupOptions` (0x47f0f0) on the owner at `at`: an unnamed tweak, its vtable,
/// then its options and tyre types.
pub fn construct_setup_options<W: Words + ?Sized>(mem: &mut W, at: u32) {
    ntweak::construct_base(mem, at, 0);
    mem.set_u32(at, SETUP_OPTIONS_VTABLE);
    car_body::layout::construct_options(mem, at + CAR_OPTIONS);
    drive::construct_drive_options(mem, at + DRIVE_OPTIONS);
    vcu::layout::construct_options(mem, at + VCU_OPTIONS);
    drive::construct_engine_options(mem, at + ENGINE_OPTIONS);
    for n in 0..4 {
        spring_damper::layout::construct_options(mem, nth(at, SPRING_OPTIONS, n));
    }
    for n in 0..4 {
        tyre::layout::construct_options(mem, nth(at, TYRE_OPTIONS, n));
    }
    for n in 0..4 {
        wheel::layout::construct_options(mem, nth(at, WHEEL_OPTIONS, n));
    }
    for n in 0..TYRE_TYPE_COUNT {
        tyre::layout::construct_tyre_type(mem, nth(at, TYRE_TYPES, n));
    }
}

/// A setup file's root group (`setups/d_gravel.lsp`, ...) walked on `CCompleteCarSetup` at `complete`, as
/// `E16SaveHost::ParseSetup` (0x48d940) hands it to the owner's `Parse`.
pub fn setup_file<W: Words + ?Sized>(
    mem: &mut W,
    host: &mut impl ApplyHost<W>,
    complete: u32,
    root: &[Node],
) -> Result<(), Unsupported> {
    ntweak::apply(mem, host, complete, Class::CompleteCarSetup, root)
}

/// An options file's root group (`r_gravel.lsp`, ..., and `tyres.lsp`, `E16_LoadTyres` 0x48d9f0) walked on
/// `CCompleteCarSetupOptions` at `options`, as the loader hands it to the owner's `Parse`.
pub fn options_file<W: Words + ?Sized>(
    mem: &mut W,
    host: &mut impl ApplyHost<W>,
    options: u32,
    root: &[Node],
) -> Result<(), Unsupported> {
    ntweak::apply(mem, host, options, Class::CompleteCarSetupOptions, root)
}

/// One wheel's setup objects in `CCompleteCarSetup`: `Wheel..`, `SpringDamper..` and `Tyre..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WheelSetup {
    pub wheel: u32,
    pub spring: u32,
    pub tyre: u32,
}

/// The setup objects of `CCompleteCarSetup` at `complete` the car copies: its `Car`, `Drive` and `VehicleControlUnit`
/// setups and the wheels' (in [`crate::load::POSITIONS`] order).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setups {
    pub car: u32,
    pub drive: u32,
    pub vcu: u32,
    pub wheels: [WheelSetup; 4],
}

/// The setup objects of `CCompleteCarSetup` at `complete`.
pub fn setups(complete: u32) -> Setups {
    Setups {
        car: complete + CAR_SETUP,
        drive: complete + DRIVE_SETUP,
        vcu: complete + VCU_SETUP,
        wheels: std::array::from_fn(|n| WheelSetup {
            wheel: nth(complete, WHEEL_SETUPS, n as u32),
            spring: nth(complete, SPRING_SETUPS, n as u32),
            tyre: nth(complete, TYRE_SETUPS, n as u32),
        }),
    }
}

/// The block `CCar::UpdateA720` (0x4ea720) takes (`car_body::layout::Seed`), as the setup's emit (0x48e620) builds it on
/// its stack from `CCompleteCarSetup` at `complete`: a zero word, the car, drive, engine and control unit setups, then
/// the wheels', spring dampers' and tyres' setups in [`crate::load::POSITIONS`] order.
pub fn store_seed(mem: &mut Mem, at: u32, complete: u32) {
    let s = setups(complete);
    let words = [0, s.car, s.drive, complete + ENGINE_SETUP, s.vcu]
        .into_iter()
        .chain(s.wheels.iter().map(|w| w.wheel))
        .chain(s.wheels.iter().map(|w| w.spring))
        .chain(s.wheels.iter().map(|w| w.tyre));
    for (k, word) in words.enumerate() {
        mem.set_u32(at + 4 * k as u32, word);
    }
}

/// The size of [`store_seed`]'s block.
pub const SEED_SIZE: u32 = 0x44;

/// The size of `CCompleteCarSetup` (up to its last member's end) and of `CCompleteCarSetupOptions`.
pub const COMPLETE_SETUP_SIZE: u32 = 0x1700;
pub const SETUP_OPTIONS_SIZE: u32 = TYRE_TYPES.0 + TYRE_TYPE_COUNT * TYRE_TYPES.1;

/// A tweak range's two read bounds: a real triple's `Min` value word and the `Max` (0x10 later); the `Step` is
/// read only where a field names it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Range<T> {
    pub min: T,
    pub max: T,
}

/// One gear row's values (`E13Mixed50`, 0x50 bytes): the ratio real, the pinion's and gear's teeth (integers), and the
/// torque range. The row's tweak headers stay on the image (setup adoption copies them into the definition); the
/// values are what the selections and NGP's init read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GearRow {
    pub ratio: f32,
    pub pinion: i32,
    pub gear: i32,
    pub torque_min: f32,
    pub torque_max: f32,
}

/// One axle's drive-setup reals NGP's spring init reads (`0x10059960`): the bump and rebound setups and the bump
/// stop's position and dampings, in the 24 reals after the gear ids.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxleSetup {
    pub bump: f32,
    pub rebound: f32,
    pub stop: f32,
    pub stop_bump: f32,
    pub stop_rebound: f32,
}

/// `CDrive::CSetup`'s decoded values: the gear rows the gears page selects (twelve: ten gears, the final drive and
/// the drop gear), their ids in the drive options, the axles' spring setups, the brake pressures and the handbrake.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DriveSetup {
    pub gear_rows: [GearRow; 12],
    pub gear_ids: [u32; 10],
    pub final_drive_id: u32,
    pub drop_gear_id: u32,
    pub axles: [AxleSetup; 2],
    pub front_brake_pressure: f32,
    pub rear_brake_pressure: f32,
    pub handbrake: f32,
}

/// `CVehicleControlUnit::CSetup`'s decoded values NGP's VCU init reads, and the driver aids the settings code stores.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VcuSetup {
    /// `AutoGears`, `GearGuard`, `NeutralLock`, `ClutchHelp`.
    pub aids: [u32; 4],
    pub center_diff_handbrake_release: f32,
    pub left_foot_brake_threshold: f32,
}

/// One wheel position's decoded setup values: its `CWheel::CSetup`'s top-mount slot and selected position, and its
/// `CTyre::CSetup`'s tyre type (the race's index; the image word stays the pointer adoption dereferences).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelSetupValues {
    pub top_mount_slot: f32,
    pub top_mount_position: [f32; 4],
    pub tyre_type: u32,
}

/// `CCompleteCarSetup` decoded: only the fields a reader after the walk takes (the selections below, NGP's
/// `car_init`, and setup adoption when it leaves the image in slice C2; adoption still copies the image block).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompleteSetup {
    pub drive: DriveSetup,
    pub vcu: VcuSetup,
    pub wheels: [WheelSetupValues; 4],
}

/// `CCar::CSetupOptions`'s decoded ranges NGP's init clamps the car's definition by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarSetupOptions {
    pub steering_lock: Range<f32>,
    pub front_roll_bar: Range<f32>,
    pub rear_roll_bar: Range<f32>,
}

/// `CDrive::CSetupOptions`'s decoded values: the gear rows and their count, NGP's features word and torque split,
/// the tyre cooling factors, the differentials' torque and map-lock ranges, the brake pressure ranges and the bump
/// stop ranges (NGP's keys in place of the stock brake ones, `data/ngp-lsp-keys.md`).
#[derive(Clone, Debug, PartialEq)]
pub struct DriveSetupOptions {
    pub gears: [GearRow; 37],
    pub gear_count: u32,
    /// `Features_NGP` (the stock `Gear3OptionsMin`): ORed into the drive definition's flags word.
    pub features: u32,
    /// `TorqueSplit_NGP`, a percentage.
    pub torque_split_pct: u32,
    pub front_tyre_cooling: u32,
    pub rear_tyre_cooling: u32,
    pub tyre_heat_flow: u32,
    /// Centre, front, rear map-lock percentages.
    pub diff_lock_pct: [Range<u32>; 3],
    pub bump_stop_stiffness: Range<f32>,
    pub bump_stop_stiffness_step: f32,
    pub bump_stop_damping: Range<f32>,
    pub bump_stop_damping_step: f32,
    /// Centre, front, rear.
    pub diff_torque: [Range<f32>; 3],
    pub front_brake_pressure: Range<f32>,
    pub rear_brake_pressure: Range<f32>,
}

impl Default for DriveSetupOptions {
    fn default() -> DriveSetupOptions {
        DriveSetupOptions {
            gears: [GearRow::default(); 37],
            gear_count: 0,
            features: 0,
            torque_split_pct: 0,
            front_tyre_cooling: 0,
            rear_tyre_cooling: 0,
            tyre_heat_flow: 0,
            diff_lock_pct: [Range::default(); 3],
            bump_stop_stiffness: Range::default(),
            bump_stop_stiffness_step: 0.0,
            bump_stop_damping: Range::default(),
            bump_stop_damping_step: 0.0,
            diff_torque: [Range::default(); 3],
            front_brake_pressure: Range::default(),
            rear_brake_pressure: Range::default(),
        }
    }
}

/// `CVehicleControlUnit::CSetupOptions`'s decoded ranges.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VcuSetupOptions {
    pub diff_map_lock: Range<f32>,
    pub center_diff_handbrake_release: Range<f32>,
    pub left_foot_brake_threshold: Range<f32>,
}

/// `CEngine::CSetupOptions`'s decoded words (NGP's renamed unsigned triple).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineSetupOptions {
    pub idle_rpm: u32,
    pub max_torque: u32,
    /// A percentage.
    pub brake_coefficient: u32,
}

/// `CSpringDamper::CSetupOptions`'s decoded ranges, one wheel's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpringSetupOptions {
    pub spring_length: Range<f32>,
    pub spring_stiffness: Range<f32>,
    pub helper_spring_length: Range<f32>,
    pub helper_spring_stiffness: Range<f32>,
    pub damp_bump: Range<f32>,
    pub damp_rebound: Range<f32>,
    pub damp_bump_hi_speed: Range<f32>,
    pub damp_speed_brake: Range<f32>,
}

/// `CTyre::CSetupOptions`'s decoded pressure range, one wheel's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TyreSetupOptions {
    pub pressure: Range<f32>,
}

/// `CWheel::CSetupOptions`'s decoded values, one wheel's: its ranges and its eight top-mount vectors (the value
/// lanes of `vecTopMount00`..).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelSetupOptions {
    pub steering_rod: Range<f32>,
    pub wheel_axis_inclination: Range<f32>,
    pub platform_height: Range<f32>,
    pub top_mounts: [[f32; 4]; 8],
}

/// `CCompleteCarSetupOptions` decoded: only the fields a reader after the walk takes (NGP's `car_init`, the
/// selections below, and presentation through [`EngineSetupOptions`]'s idle rpm). The seven tyre types stay on the
/// image: adoption dereferences the selected one there, and no decoded reader takes their values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetupOptions {
    pub car: CarSetupOptions,
    pub drive: DriveSetupOptions,
    pub vcu: VcuSetupOptions,
    pub engine: EngineSetupOptions,
    pub springs: [SpringSetupOptions; 4],
    pub tyres: [TyreSetupOptions; 4],
    pub wheels: [WheelSetupOptions; 4],
}

/// A tweak's value word, 0xc past its object.
const VALUE: u32 = 0xC;

fn float(mem: &Mem, at: u32) -> f32 {
    mem.f32(at)
}

fn vec4(mem: &Mem, at: u32) -> [f32; 4] {
    std::array::from_fn(|k| mem.f32(at + 4 * k as u32))
}

/// The range whose `Min` value word is at `value` (its `Max` 0x10 later).
fn range(mem: &Mem, value: u32) -> Range<f32> {
    Range { min: float(mem, value), max: float(mem, value + 0x10) }
}

fn percent_range(mem: &Mem, value: u32) -> Range<u32> {
    Range { min: mem.u32(value), max: mem.u32(value + 0x10) }
}

/// The gear row at `row` (its first tweak's object): ratio, pinion, gear and torque range values.
fn gear_row(mem: &Mem, row: u32) -> GearRow {
    GearRow {
        ratio: float(mem, row + VALUE),
        pinion: mem.u32(row + 0x10 + VALUE) as i32,
        gear: mem.u32(row + 0x20 + VALUE) as i32,
        torque_min: float(mem, row + 0x30 + VALUE),
        torque_max: float(mem, row + 0x40 + VALUE),
    }
}

impl CompleteSetup {
    /// The setup at `at` as the files' walk (`setup_file`) leaves it, before the selections below replace the
    /// gear rows, top mounts, tyre types and aids.
    pub fn lift(mem: &Mem, at: u32) -> CompleteSetup {
        let drive = at + DRIVE_SETUP;
        let reals = |k: u32| float(mem, drive + 0x4BC + 0x10 * k + VALUE);
        let axle = |bump: u32, rebound: u32, stop: u32, stop_bump: u32, stop_rebound: u32| AxleSetup {
            bump: reals(bump),
            rebound: reals(rebound),
            stop: reals(stop),
            stop_bump: reals(stop_bump),
            stop_rebound: reals(stop_rebound),
        };
        let vcu = at + VCU_SETUP;
        CompleteSetup {
            drive: DriveSetup {
                gear_rows: std::array::from_fn(|k| gear_row(mem, drive + 0x3C + 0x50 * k as u32)),
                gear_ids: std::array::from_fn(|k| mem.u32(drive + 0x3FC + 0x10 * k as u32 + VALUE)),
                final_drive_id: mem.u32(drive + 0x49C + VALUE),
                drop_gear_id: mem.u32(drive + 0x4AC + VALUE),
                axles: [axle(0, 1, 4, 5, 6), axle(2, 3, 7, 8, 9)],
                front_brake_pressure: reals(10),
                handbrake: reals(11),
                rear_brake_pressure: reals(21),
            },
            vcu: VcuSetup {
                aids: std::array::from_fn(|k| mem.u32(vcu + VALUE + 0x10 * k as u32 + VALUE)),
                center_diff_handbrake_release: float(mem, vcu + 0x4C + VALUE),
                left_foot_brake_threshold: float(mem, vcu + 0x5C + VALUE),
            },
            wheels: std::array::from_fn(|k| {
                let wheel = nth(at, WHEEL_SETUPS, k as u32);
                WheelSetupValues {
                    top_mount_slot: float(mem, wheel + 0x18),
                    top_mount_position: vec4(mem, wheel + 0x30),
                    tyre_type: mem.u32(nth(at, TYRE_SETUPS, k as u32) + 0x2C),
                }
            }),
        }
    }
}

impl SetupOptions {
    /// The options at `at` as the files' walks (`options_file`) leave them, before the gear rows are normalized.
    pub fn lift(mem: &Mem, at: u32) -> SetupOptions {
        let drive = at + DRIVE_OPTIONS;
        let range_at = |object: u32| range(mem, drive + object + VALUE);
        let word_at = |object: u32| mem.u32(drive + object + VALUE);
        let vcu = at + VCU_OPTIONS;
        let engine = at + ENGINE_OPTIONS;
        SetupOptions {
            car: {
                let car = at + CAR_OPTIONS;
                CarSetupOptions {
                    steering_lock: range(mem, car + 0xC + VALUE),
                    front_roll_bar: range(mem, car + 0x3C + VALUE),
                    rear_roll_bar: range(mem, car + 0x6C + VALUE),
                }
            },
            drive: DriveSetupOptions {
                gears: std::array::from_fn(|k| gear_row(mem, drive + 0xC + 0x50 * k as u32)),
                gear_count: mem.u32(drive + 0xB9C + VALUE),
                features: word_at(0xC0C),
                torque_split_pct: word_at(0xC1C),
                front_tyre_cooling: word_at(0xC2C),
                rear_tyre_cooling: word_at(0xC3C),
                tyre_heat_flow: word_at(0xC4C),
                diff_lock_pct: [
                    percent_range(mem, drive + 0xBAC + VALUE),
                    percent_range(mem, drive + 0xBCC + VALUE),
                    percent_range(mem, drive + 0xBEC + VALUE),
                ],
                bump_stop_stiffness: range_at(0xE7C),
                bump_stop_stiffness_step: float(mem, drive + 0xE9C + VALUE),
                bump_stop_damping: range_at(0xEAC),
                bump_stop_damping_step: float(mem, drive + 0xECC + VALUE),
                diff_torque: [range_at(0xD2C), range_at(0xD5C), range_at(0xD8C)],
                front_brake_pressure: range_at(0xF0C),
                rear_brake_pressure: range_at(0x108C),
            },
            vcu: VcuSetupOptions {
                diff_map_lock: range(mem, vcu + 0xC + VALUE),
                center_diff_handbrake_release: range(mem, vcu + 0x6C + VALUE),
                left_foot_brake_threshold: range(mem, vcu + 0x9C + VALUE),
            },
            engine: EngineSetupOptions {
                idle_rpm: mem.u32(engine + 0xC + VALUE),
                max_torque: mem.u32(engine + 0x1C + VALUE),
                brake_coefficient: mem.u32(engine + 0x2C + VALUE),
            },
            springs: std::array::from_fn(|k| {
                let spring = nth(at, SPRING_OPTIONS, k as u32);
                let at_range = |object: u32| range(mem, spring + object + VALUE);
                SpringSetupOptions {
                    spring_length: at_range(0xC),
                    spring_stiffness: at_range(0x3C),
                    helper_spring_length: at_range(0x6C),
                    helper_spring_stiffness: at_range(0x9C),
                    damp_bump: at_range(0xCC),
                    damp_rebound: at_range(0xFC),
                    damp_bump_hi_speed: at_range(0x12C),
                    damp_speed_brake: at_range(0x15C),
                }
            }),
            tyres: std::array::from_fn(|k| TyreSetupOptions {
                pressure: range(mem, nth(at, TYRE_OPTIONS, k as u32) + 0xC + VALUE),
            }),
            wheels: std::array::from_fn(|k| {
                let wheel = nth(at, WHEEL_OPTIONS, k as u32);
                let at_range = |object: u32| range(mem, wheel + object + VALUE);
                WheelSetupOptions {
                    steering_rod: at_range(0x120),
                    wheel_axis_inclination: at_range(0x150),
                    platform_height: at_range(0x180),
                    top_mounts: std::array::from_fn(|slot| vec4(mem, wheel + 0x20 + 0x20 * slot as u32 + 0x10)),
                }
            }),
        }
    }
}

/// The drive options of `CCompleteCarSetupOptions` at `options`.
pub fn drive_options(options: u32) -> u32 {
    options + DRIVE_OPTIONS
}

/// The tyre type `n` (`TyreType00` to `06`) of `CCompleteCarSetupOptions` at `options`.
pub fn tyre_type(options: u32, n: u32) -> u32 {
    nth(options, TYRE_TYPES, n)
}

/// The rows `E53SetupRows::Normalize` (0x546f70) recomputes: each of the drive options' first 32 gear rows' ratio
/// from its teeth ([`crate::engine_driveline::drive::gear_ratio`]).
pub fn normalized_gear_ratios(options: &SetupOptions) -> [f32; 32] {
    std::array::from_fn(|k| {
        let row = &options.drive.gears[k];
        crate::engine_driveline::drive::gear_ratio(row.gear, row.pinion)
    })
}

/// The gears page's `CCarSettingsManager::NormalizeSetup` (0x547300) as values: the normalized ratios, and the
/// setup's twelve gear rows after they take the options' rows their ids name (a selected row's ratio is its
/// normalized one when its id is among the first 32). The brakes page's `vf48` (0x5487d0) is not run: NGP patches
/// it to return at once, as the setup's members there are NGP's own keys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearSelection {
    pub normalized_ratios: [f32; 32],
    pub rows: [GearRow; 12],
    /// The twelve rows' ids in the drive options: ten gears, the final drive, the drop gear.
    pub ids: [u32; 12],
    pub gear_count: u32,
}

pub fn select_gear_rows(setup: &CompleteSetup, options: &SetupOptions) -> GearSelection {
    let normalized_ratios = normalized_gear_ratios(options);
    let mut ids = [0u32; 12];
    ids[..10].copy_from_slice(&setup.drive.gear_ids);
    ids[10] = setup.drive.final_drive_id;
    ids[11] = setup.drive.drop_gear_id;
    let selected = |id: u32| -> GearRow {
        let mut row = *options.drive.gears.get(id as usize).expect("a gear row id in the drive options");
        if id < 32 {
            row.ratio = normalized_ratios[id as usize];
        }
        row
    };
    let gear_count = options.drive.gear_count;
    let mut rows = setup.drive.gear_rows;
    for k in 0..usize::try_from(gear_count).unwrap_or(usize::MAX).min(10) {
        rows[k] = selected(ids[k]);
    }
    rows[10] = selected(ids[10]);
    rows[11] = selected(ids[11]);
    GearSelection { normalized_ratios, rows, ids, gear_count }
}

/// [`select_gear_rows`]'s result on the image blocks at `complete` and `options`: the options' first 32 ratios
/// normalized (marked dirty), then each selected row copied whole over the setup's (setup adoption copies its
/// tweak headers into the definition, so the copy is whole, as the original's).
pub fn store_gear_selection(mem: &mut Mem, complete: u32, options: u32, selection: &GearSelection) {
    let (setup, drive_options) = (complete + DRIVE_SETUP, options + DRIVE_OPTIONS);
    for (k, ratio) in selection.normalized_ratios.into_iter().enumerate() {
        let row = drive_options + 0xC + 0x50 * k as u32;
        ntweak::set_dirty(mem, row);
        mem.set_f32(row + VALUE, ratio);
    }
    let copy_row = |mem: &mut Mem, id: u32, to: u32| {
        mem.copy(to, drive_options + 0xC + id.wrapping_mul(0x50), 0x50);
    };
    for k in 0..selection.gear_count {
        copy_row(mem, selection.ids[k as usize], setup + 0x3C + 0x50 * k);
    }
    copy_row(mem, selection.ids[10], setup + 0x35C);
    copy_row(mem, selection.ids[11], setup + 0x3AC);
}

/// The top-mount index a wheel setup's `TopMountSlot` names (truncated, as the geometry pages read it).
pub fn top_mount_index(slot: f32) -> u32 {
    crate::fpu::trunc_i32(f64::from(slot)) as u32
}

/// The top mount the geometry pages apply before the race (`vf48` 0x548a50/0x548c60): the wheel options' vector
/// its setup's slot names, as values.
pub fn select_top_mount(setup: &WheelSetupValues, options: &WheelSetupOptions) -> [f32; 4] {
    options.top_mounts[top_mount_index(setup.top_mount_slot) as usize]
}

/// The wheels' top mounts of [`select_top_mount`] on the image blocks at `complete` and `options`: each setup's
/// vector tweak becomes a whole copy of the named options tweak (adoption reads its value lanes).
pub fn store_top_mounts(mem: &mut Mem, setups: &Setups, options: u32, setup: &CompleteSetup) {
    for (n, w) in setups.wheels.iter().enumerate() {
        wheel::layout::store_top_mount(
            mem,
            w.wheel,
            nth(options, WHEEL_OPTIONS, n as u32),
            top_mount_index(setup.wheels[n].top_mount_slot),
        );
    }
}

/// The tyre type `index`'s offset in `CCompleteCarSetupOptions` (`TyreType00`..): the pool the setup's emit
/// points each tyre setup at.
pub fn tyre_type_offset(index: u32) -> u32 {
    nth(0, TYRE_TYPES, index)
}

/// The player's driver aids into the control unit's setup, as the settings code stores them (`vcu::layout::set_driver_aids`).
pub fn set_driver_aids(mem: &mut Mem, setups: &Setups, aids: &DriverAids) {
    let words = [aids.auto_gears, aids.gear_guard, aids.neutral_lock, aids.clutch_help];
    vcu::layout::set_driver_aids(mem, setups.vcu, words);
}

/// The car's setups into its definition at `def`, as `CCar::UpdateA720` (0x4ea720) does them on the car: the drive
/// setup (`CDrive::M8770`), the control unit's knot maps (the definition's part of `CScratchSim::CopyDef`), then the car
/// setup's words.
pub fn copy_car_setups(mem: &mut Mem, def: u32, setups: &Setups) {
    drive::drive_setup_into_def(mem, def + car_body::layout::DEF_DRIVE, setups.drive);
    vcu::layout::copy_maps(mem, def + car_body::layout::DEF_VCU, setups.vcu);
    car_body::layout::copy_setup(mem, def, setups.car);
}

/// The setup's emit (0x48e620) on the image block: every tyre setup gets a pointer to the tyre type `index` in
/// the options at `options` (its index from 0x566250; [`CompleteSetup`] holds the index).
pub fn store_tyre_type(mem: &mut Mem, setups: &Setups, options: u32, index: u32) {
    let tyre_type = options + tyre_type_offset(index);
    for setup in &setups.wheels {
        tyre::layout::set_setup_type(mem, setup.tyre, tyre_type);
    }
}

/// The wheel loop of `CCar::UpdateA720` (0x4ea720, all of it `car_body::apply_seed`, which needs the car): each wheel
/// copies its setup into its definitions (`E51Wheel::CopyCF30`, with the ports of its three calls and the CRT's sine
/// and cosine).
pub fn copy_setups(mem: &mut Mem, wheels: [u32; 4], setups: &Setups) {
    for (wheel, setup) in wheels.into_iter().zip(&setups.wheels) {
        wheel::layout::apply_setup(
            &mut wheel::layout::Ported,
            &mut wheel::axes::X87Trig,
            mem,
            wheel,
            setup.wheel,
            setup.spring,
            setup.tyre,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::POSITIONS;
    use rbr_formats::lsp_keys::key_offset;

    #[test]
    fn the_members_are_where_the_key_tables_put_them() {
        let setup = |key: &str| key_offset(Class::CompleteCarSetup, key).unwrap();
        let option = |key: &str| key_offset(Class::CompleteCarSetupOptions, key).unwrap();
        let s = setups(0);
        assert_eq!([s.car, s.drive, s.vcu], [setup("Car"), setup("Drive"), setup("VehicleControlUnit")]);
        assert_eq!(ENGINE_SETUP, setup("Engine"));
        for (n, position) in POSITIONS.iter().enumerate() {
            let w = s.wheels[n];
            assert_eq!(w.wheel, setup(&format!("Wheel{position}")));
            assert_eq!(w.spring, setup(&format!("SpringDamper{position}")));
            assert_eq!(w.tyre, setup(&format!("Tyre{position}")));
            let n = n as u32;
            assert_eq!(nth(0, SPRING_OPTIONS, n), option(&format!("SpringDamperOptions{position}")));
            assert_eq!(nth(0, TYRE_OPTIONS, n), option(&format!("TyreOptions{position}")));
            assert_eq!(nth(0, WHEEL_OPTIONS, n), option(&format!("WheelOptions{position}")));
        }
        assert_eq!(
            [CAR_OPTIONS, DRIVE_OPTIONS, VCU_OPTIONS, ENGINE_OPTIONS],
            ["CarOptions", "DriveOptions", "ControlOptions", "EngineOptions"].map(option)
        );
        for n in 0..TYRE_TYPE_COUNT {
            assert_eq!(tyre_type(0, n), option(&format!("TyreType{n:02}")));
        }
    }

    #[test]
    fn lift_reads_the_walked_values_at_their_offsets() {
        let mut mem = Mem::new();
        let (complete, options) = (0x1_0000, 0x4_0000);
        mem.map(complete, &vec![0; COMPLETE_SETUP_SIZE as usize]);
        mem.map(options, &vec![0; SETUP_OPTIONS_SIZE as usize]);
        let set = |mem: &mut Mem, base: u32, at: u32, word: u32| mem.set_u32(base + at, word);
        let set_f = |mem: &mut Mem, base: u32, at: u32, value: f32| mem.set_f32(base + at, value);
        // Options: engine triple, a car range, a gear row's teeth, a wheel top mount.
        set(&mut mem, options, 0x13C0, 900);
        set(&mut mem, options, 0x13D0, 300);
        set(&mut mem, options, 0x13E0, 25);
        set_f(&mut mem, options, 0x28, 0.25);
        set_f(&mut mem, options, 0x38, 0.75);
        set(&mut mem, options, 0x220 + 0xC + 0x10 + VALUE, 12);
        set(&mut mem, options, 0x220 + 0xC + 0x20 + VALUE, 36);
        set_f(&mut mem, options, 0x1B10 + 0x20 + 0x10, 1.5);
        set_f(&mut mem, options, 0x1B10 + 0x20 + 0x14, 2.5);
        // Setup: gear ids, brake pressures and handbrake reals, an aid, a top-mount slot and a tyre type.
        set(&mut mem, complete, DRIVE_SETUP + 0x3FC + VALUE, 4);
        set_f(&mut mem, complete, 0x5B0, 0.4);
        set_f(&mut mem, complete, 0x5C0, 0.3);
        set_f(&mut mem, complete, 0x660, 0.6);
        set(&mut mem, complete, VCU_SETUP + VALUE + VALUE, 1);
        set_f(&mut mem, complete, WHEEL_SETUPS.0 + 0x18, 2.0);
        set(&mut mem, complete, TYRE_SETUPS.0 + 0x2C, 0x1234);
        let setup = CompleteSetup::lift(&mem, complete);
        let options = SetupOptions::lift(&mem, options);
        assert_eq!(
            (options.engine.idle_rpm, options.engine.max_torque, options.engine.brake_coefficient),
            (900, 300, 25)
        );
        assert_eq!((options.car.steering_lock.min, options.car.steering_lock.max), (0.25, 0.75));
        assert_eq!((options.drive.gears[0].pinion, options.drive.gears[0].gear), (12, 36));
        assert_eq!((options.wheels[0].top_mounts[0][0], options.wheels[0].top_mounts[0][1]), (1.5, 2.5));
        assert_eq!(setup.drive.gear_ids[0], 4);
        assert_eq!(
            (setup.drive.front_brake_pressure, setup.drive.handbrake, setup.drive.rear_brake_pressure),
            (0.4, 0.3, 0.6)
        );
        assert_eq!(setup.vcu.aids[0], 1);
        assert_eq!((setup.wheels[0].top_mount_slot, setup.wheels[0].tyre_type), (2.0, 0x1234));
    }
}
