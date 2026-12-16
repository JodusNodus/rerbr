//! The drive's definition (`CDrive::CDef`, the drive's `+4`) as a step reads it, held read only with the step's
//! definitions (`store::defs`): [`DriveDefinition`], the accessors' fields ([`DriveDef`]: the brake scale and the gear
//! count the VCU reads too), the gear ratios, the locks' maximum torques, the workers' fields ([`WorkerDef`], with the
//! physics definition's gear guard bit) and the gear bands. The image readers are here too: the per-call path reads
//! them.

use std::ops::Range;

use super::curve::{brake_block_at, curve_row_at, BrakeBlock, CurveRow, CurveTables};
use super::drive_objects::DriveDef;
use super::worker::{GearBand, WorkerDef};
use crate::mem::Mem;
use crate::vcu::layout::{GearRatios, GEARS};

const DEF_LOCK_MAX_TORQUE: u32 = 0x58;
const DEF_BRAKE_SCALE: u32 = 0x620;
const DEF_LOWER_RATIO: u32 = 0x644;
const DEF_GEAR_COUNT: u32 = 0x654;
const DEF_TYPE_WORD: u32 = 0x640;
const DEF_ENGINE_INERTIA: u32 = 0x664;
const DEF_GEARBOX_INERTIA_IN: u32 = 0x674;
const DEF_RATIO: u32 = 0x694;
const DEF_GEAR_WORD: u32 = 0x6a4;
const DEF_WORD_9D4: u32 = 0x9d4;
/// The gears whose band the typed definition holds (a gear past them reads the image, as the original's index does).
const BANDS: usize = GEARS;
/// The bytes of the definition the readers read, from the first axle's direction to the gear trim's reach.
pub const DRIVE_DEF_BYTES: Range<u32> = 0x18..0xA88;

/// The gear count at `def` (the VCU's gear setter clamps to it).
pub fn gear_count_at(mem: &Mem, def: u32) -> u32 {
    mem.u32(def + DEF_GEAR_COUNT)
}

/// The per-gear ratios at `def`.
pub fn gear_ratios_at(mem: &Mem, def: u32) -> GearRatios {
    GearRatios {
        lower_ratio: std::array::from_fn(|g| mem.f32(def + DEF_LOWER_RATIO + 0x50 * g as u32)),
        ratio: std::array::from_fn(|g| mem.f32(def + DEF_RATIO + 0x50 * g as u32)),
    }
}

/// The three locks' maximum torques at `def`.
pub fn lock_max_torque_at(mem: &Mem, def: u32) -> [f32; 3] {
    std::array::from_fn(|ch| mem.f32(def + DEF_LOCK_MAX_TORQUE + 0x60 * ch as u32))
}

/// The brake scale at `def`.
pub fn brake_scale_at(mem: &Mem, def: u32) -> f32 {
    mem.f32(def + DEF_BRAKE_SCALE)
}

/// A drive's definition as a step reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveDefinition {
    pub accessors: DriveDef,
    pub ratios: GearRatios,
    pub lock_max_torque: [f32; 3],
    pub worker: WorkerDef,
    pub bands: [GearBand; BANDS],
    pub tables: DriveTables,
}

/// The drive definition's brake blocks (`+0x12c`, `0xf0` apart), curve rows (`+0x4ec`) and tables, the type word
/// (`+0x640`) and the axles' block and pack indices the drive wrapper checks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveTables {
    /// The drive's type word (`+0x640`): `diff_types` and `drive_type` unpack it.
    pub type_word: u32,
    /// Each wheel's pack index (`+0x158 + 0xf0 k`).
    pub pack_index: [u32; 4],
    /// The axles' block indices (`+0x28`, `+0x38` of each `0x60`-byte axle record).
    pub axle_blocks: [[u32; 2]; 3],
    /// The engine's and the gearbox input side's inertia (`+0x664`, `+0x674`).
    pub engine_inertia: f32,
    pub gearbox_inertia_in: f32,
    pub brakes: [BrakeBlock; 4],
    /// The word `0x10` past each gear's ratio (`+0x6a4 + 0x50 g`) and the `+0x9d4` word: the sound record's drivetrain
    /// words 1 and 3, read by the presentation.
    pub gear_words: [u32; GEARS],
    pub word_9d4: u32,
    pub rows: [CurveRow; ROWS],
    pub curve: CurveTables,
}

/// The curve rows lifted (the brake blocks' row indices pick one).
pub const ROWS: usize = 4;

impl DriveTables {
    fn lift(mem: &Mem, def: u32) -> Self {
        DriveTables {
            type_word: mem.u32(def + DEF_TYPE_WORD),
            pack_index: std::array::from_fn(|k| mem.u32(def + 0x158 + 0xf0 * k as u32)),
            axle_blocks: std::array::from_fn(|g| [0x28, 0x38].map(|o| mem.u32(def + 0x60 * g as u32 + o))),
            engine_inertia: mem.f32(def + DEF_ENGINE_INERTIA),
            gearbox_inertia_in: mem.f32(def + DEF_GEARBOX_INERTIA_IN),
            brakes: std::array::from_fn(|k| BrakeBlock::lift(mem, brake_block_at(def, k as u32))),
            gear_words: std::array::from_fn(|g| mem.u32(def + DEF_GEAR_WORD + 0x50 * g as u32)),
            word_9d4: mem.u32(def + DEF_WORD_9D4),
            rows: std::array::from_fn(|i| CurveRow::lift(mem, curve_row_at(def, i as u32))),
            curve: CurveTables::lift(mem, def),
        }
    }

    /// The brake block at `at` of the definition at `def`.
    pub fn brake(&self, def: u32, at: u32) -> &BrakeBlock {
        let k = at.wrapping_sub(brake_block_at(def, 0)) / 0xf0;
        assert!(k < 4 && brake_block_at(def, k) == at, "{at:#x} is no brake block of the drive definition at {def:#x}");
        &self.brakes[k as usize]
    }

    /// Whether axle `g`'s blocks and packs are in range (`drive_wrapper`'s check).
    pub fn axle_fits(&self, g: usize) -> bool {
        self.axle_blocks[g].iter().all(|&k| k < 4 && self.pack_index[k as usize] <= 2)
    }
}

impl DriveDefinition {
    /// The definition at `def` in `mem`, with the physics definition's flags `flags`.
    pub fn lift(mem: &Mem, def: u32, flags: u32) -> Self {
        DriveDefinition {
            accessors: DriveDef::load(mem, def),
            ratios: gear_ratios_at(mem, def),
            lock_max_torque: lock_max_torque_at(mem, def),
            worker: WorkerDef::load_with(mem, def, flags),
            bands: std::array::from_fn(|g| GearBand::load(mem, def, g as u32)),
            tables: DriveTables::lift(mem, def),
        }
    }

    /// The band of `gear`, if held.
    pub fn band(&self, gear: u32) -> Option<GearBand> {
        self.bands.get(gear as usize).copied()
    }

    /// Every answer against the image's at `def`: the bytes compared, or the first that differs.
    pub fn differential(&self, mem: &Mem, def: u32) -> Result<usize, String> {
        if *self != Self::lift(mem, def, crate::physics_core::layout::def_flags(mem)) {
            return Err(format!("drive def at {def:#010x}: the typed definition differs from the image's"));
        }
        Ok(std::mem::size_of::<Self>())
    }
}
