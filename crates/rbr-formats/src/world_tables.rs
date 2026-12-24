//! The world values of NGP's `Physics/physics.lsp` with NGP.dll's stage table applied: every material's words, the
//! scenery solids' definitions, gravity and the time step, the road surfaces, and the file's world part as tokens,
//! so the physical car's world, the stage boot and the sound need no `physics.rbz`, no NGP.dll and no retail disc
//! (`world`, the readers).
//!
//! Small functional game data, committed as a generated table (run `python3 -I -B scripts/gen-world-tables.py
//! --write` from the repo root to regenerate); do not edit.

use crate::world::{Material, SolidDef, Tok::{self, *}};

/// The physics definition's gravity (`vecGravity`), m/s², z up.
pub const GRAVITY: [f32; 3] = [0.0, 0.0, -9.81];
/// The step's longest time step (`MaxTimeStep`), s: 1/720.
pub const MAX_TIME_STEP: f32 = 0.0013888889;

/// The surfaces (material ids) that are road, sorted: NGP.dll's list (0x10171280). A wheel on any other is off
/// the road (the sound's rattles).
pub const ROAD_SURFACES: &[u32] = &[1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15, 17, 18, 19, 21, 22, 23, 33, 34, 35, 37, 38, 39, 41, 42, 43, 45, 46, 47, 49, 50, 51, 53, 54, 55, 65, 66, 67, 69, 70, 71, 73, 74, 75, 77, 78, 79, 81, 82, 83, 85, 86, 87, 89, 90, 91, 92, 93, 94, 101, 102, 103, 116, 117, 118, 119, 153, 154, 155, 157, 161, 162, 163, 177, 178, 179, 181, 182, 183, 185, 186, 187, 189, 190, 191, 193, 194, 195, 197, 198, 199, 254];

/// The scenery solids' definitions in registry order (`prime_lsp::SCENERY`), as the walk makes them.
pub const SOLIDS: &[SolidDef] = &[
    SolidDef { name: "GROUND", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "GENERIC", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "METAL_POST", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "TREE_TRUNK", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "HOUSE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "CONCRETE_PIG", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "WOODEN_FENCE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "METAL_FENCE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "WIRE_FENCE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "CRASHED_CAR", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "STREET_CAR", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "VAN", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "TRUCK", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "STREET_SIGN", inverse_mass: 0.1, inverse_inertia: [0.5, 0.5, 0.5], sleepable: 1, sleep: [0.75, 0.5, 1.0], very_soft: 1 },
    SolidDef { name: "PIG_AND_METAL_FENCE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "DUG_IN_METAL_FENCE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "BUSH", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "THICK_BUSH", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "BRANCH", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "SNOWBANK", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "HIGH_GRASS", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "BANNER_FENCE", inverse_mass: 0.01, inverse_inertia: [0.01, 0.01, 0.01], sleepable: 1, sleep: [1.0, 2.0, 6.0], very_soft: 0 },
    SolidDef { name: "MESH_FENCE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "WATERPUDDLE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "PIG", inverse_mass: 0.000333, inverse_inertia: [0.00125, 0.00125, 0.00125], sleepable: 1, sleep: [1.0, 2.0, 9.0], very_soft: 0 },
    SolidDef { name: "TRAFFIC_CONE", inverse_mass: 0.2, inverse_inertia: [1.0, 1.0, 1.5], sleepable: 1, sleep: [0.75, 0.5, 1.0], very_soft: 1 },
    SolidDef { name: "ROCK", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "GRILL_FENCE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "LOG", inverse_mass: 0.03, inverse_inertia: [0.075, 0.075, 0.075], sleepable: 1, sleep: [0.5, 2.0, 6.0], very_soft: 0 },
    SolidDef { name: "TYRE", inverse_mass: 0.0, inverse_inertia: [0.0, 0.0, 0.0], sleepable: 0, sleep: [0.0, 0.0, 0.0], very_soft: 0 },
    SolidDef { name: "LOG_POLE", inverse_mass: 0.001, inverse_inertia: [0.01, 0.01, 0.01], sleepable: 1, sleep: [1.0, 2.0, 6.0], very_soft: 0 },
    SolidDef { name: "WOODEN_FENCE_BAR", inverse_mass: 0.003, inverse_inertia: [0.003, 0.003, 0.003], sleepable: 1, sleep: [0.5, 2.0, 6.0], very_soft: 0 },
    SolidDef { name: "WOODEN_FENCE_POLE", inverse_mass: 0.0005, inverse_inertia: [0.002, 0.002, 0.002], sleepable: 1, sleep: [1.0, 2.0, 3.0], very_soft: 0 },
];

/// The material manager's 256 entries by material id, after NGP.dll's stage table: the words the world reads
/// and the ones it carries. An id the file does not define is all zero (flags 0, so it reads as the first).
#[allow(clippy::approx_constant)] // a real that is nearly pi/6 is a friction angle, not the constant
pub static MATERIALS: [Material; 256] = [
    Material { name: "Undefined", reals: [0.0, 0.0, 0.0, 0.95, 0.87875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.5, 0.0, 0.1, 0.8, 0.3, 0.05, 0.02], class: 0, flags: 5 }, // 0
    Material { name: "Gravel_Fine_Deeper_Dry", reals: [-0.016667, 0.0, 0.0, 0.8725, 0.7329, 0.811425, 0.630477, 0.00000025, 1300.0, 0.0, 0.025, 0.004167, 0.8, 0.0, 0.07, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 1
    Material { name: "Gravel_Fine_Deeper_Damp", reals: [-0.016667, 0.5, 0.0, 0.807063, 0.661791, 0.750568, 0.569306, 0.00000025, 1400.0, 0.0, 0.025, 0.004167, 0.8, 0.25, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 2
    Material { name: "Gravel_Fine_Deeper_Wet", reals: [-0.016667, 1.0, 0.0, 0.741625, 0.5933, 0.689711, 0.510386, 0.00000027, 1500.0, 0.0, 0.025, 0.004167, 0.8, 1.0, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 3
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 4
    Material { name: "Gravel_Medium_Deeper_Dry", reals: [-0.016667, 0.0, 0.0, 0.8675, 0.7287, 0.806775, 0.626864, 0.00000025, 1000.0, 0.0, 0.025, 0.004167, 0.6, 0.0, 0.07, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 5
    Material { name: "Gravel_Medium_Deeper_Damp", reals: [-0.016667, 0.5, 0.0, 0.802438, 0.657999, 0.746267, 0.566043, 0.00000025, 1100.0, 0.0, 0.025, 0.004167, 0.6, 0.25, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 6
    Material { name: "Gravel_Medium_Deeper_Wet", reals: [-0.016667, 1.0, 0.0, 0.733125, 0.5865, 0.681806, 0.504537, 0.0000003, 1200.0, 0.0, 0.025, 0.004167, 0.6, 1.0, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 7
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 8
    Material { name: "Gravel_Fine_Deep_Dry", reals: [-0.011667, 0.0, 0.0, 0.885, 0.7434, 0.8319, 0.646386, 0.0000002, 1300.0, 0.0, 0.0175, 0.002917, 0.8, 0.0, 0.065, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 9
    Material { name: "Gravel_Fine_Deep_Damp", reals: [-0.011667, 0.5, 0.0, 0.818625, 0.671273, 0.769508, 0.583671, 0.0000002, 1400.0, 0.0, 0.0175, 0.002917, 0.8, 0.25, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 10
    Material { name: "Gravel_Fine_Deep_Wet", reals: [-0.011667, 1.0, 0.0, 0.75225, 0.6018, 0.707115, 0.523265, 0.00000023, 1500.0, 0.0, 0.0175, 0.002917, 0.8, 1.0, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 11
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 12
    Material { name: "Gravel_Medium_Deep_Dry", reals: [-0.011667, 0.0, 0.0, 0.88, 0.7392, 0.8272, 0.642734, 0.0000002, 1000.0, 0.0, 0.0175, 0.002917, 0.6, 0.0, 0.065, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 13
    Material { name: "Gravel_Medium_Deep_Damp", reals: [-0.011667, 0.5, 0.0, 0.814, 0.66748, 0.76516, 0.580374, 0.0000002, 1100.0, 0.0, 0.0175, 0.002917, 0.6, 0.25, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 14
    Material { name: "Gravel_Medium_Deep_Wet", reals: [-0.011667, 1.0, 0.0, 0.74375, 0.595, 0.699125, 0.517353, 0.00000025, 1200.0, 0.0, 0.0175, 0.002917, 0.6, 1.0, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 15
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 16
    Material { name: "Gravel_Fine_Shallow_Dry", reals: [-0.006, 0.0, 0.0, 0.9, 0.756, 0.855, 0.664335, 0.0000002, 1300.0, 0.0, 0.009, 0.0015, 0.8, 0.0, 0.06, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 17
    Material { name: "Gravel_Fine_Shallow_Damp", reals: [-0.006, 0.5, 0.0, 0.8325, 0.68265, 0.790875, 0.599879, 0.0000002, 1400.0, 0.0, 0.009, 0.0015, 0.8, 0.25, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 18
    Material { name: "Gravel_Fine_Shallow_Wet", reals: [-0.006, 1.0, 0.0, 0.765, 0.612, 0.72675, 0.537795, 0.00000019, 1500.0, 0.0, 0.009, 0.0015, 0.8, 1.0, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 19
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 20
    Material { name: "Gravel_Medium_Shallow_Dry", reals: [-0.006, 0.0, 0.0, 0.895, 0.7518, 0.85025, 0.660644, 0.00000015, 1000.0, 0.0, 0.009, 0.0015, 0.6, 0.0, 0.06, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 21
    Material { name: "Gravel_Medium_Shallow_Damp", reals: [-0.006, 0.5, 0.0, 0.827875, 0.678858, 0.786481, 0.596546, 0.0000002, 1100.0, 0.0, 0.009, 0.0015, 0.6, 0.25, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 22
    Material { name: "Gravel_Medium_Shallow_Wet", reals: [-0.006, 1.0, 0.0, 0.7565, 0.6052, 0.718675, 0.53182, 0.00000019, 1200.0, 0.0, 0.009, 0.0015, 0.6, 1.0, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 23
    Material { name: "Spret_Bush_Small", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 24
    Material { name: "Spret_Bush_Medium", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 25
    Material { name: "Spret_Bush_Large", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 26
    Material { name: "Lov_Bush_Small", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 27
    Material { name: "Lov_Bush_Medium", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 28
    Material { name: "Lov_Bush_Large", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 29
    Material { name: "Tree_Small", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 30
    Material { name: "Tree_Medium", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 31
    Material { name: "Tree_Large", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 32
    Material { name: "Gravel_Coarse_Deeper_Dry", reals: [-0.02, 0.0, 0.0, 0.865, 0.7266, 0.80445, 0.625058, 0.00000025, 900.0, 0.0, 0.03, 0.005, 0.4, 0.0, 0.07, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 33
    Material { name: "Gravel_Coarse_Deeper_Damp", reals: [-0.02, 0.5, 0.0, 0.800125, 0.656102, 0.744116, 0.564412, 0.00000025, 1000.0, 0.0, 0.03, 0.005, 0.4, 0.25, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 34
    Material { name: "Gravel_Coarse_Deeper_Wet", reals: [-0.02, 1.0, 0.0, 0.737375, 0.5899, 0.685759, 0.507461, 0.0000003, 1100.0, 0.0, 0.03, 0.005, 0.4, 1.0, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 35
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 36
    Material { name: "Tarmac_Fine_Clean_Dry", reals: [0.0, 0.0, 0.0, 1.3, 1.04, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.75, 0.0, 0.04, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 37
    Material { name: "Tarmac_Fine_Clean_Damp", reals: [0.0, 0.5, 0.0, 1.2025, 0.943963, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.725, 0.25, 0.04, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 38
    Material { name: "Tarmac_Fine_Clean_Wet", reals: [0.0, 1.0, 0.0, 1.105, 0.85085, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.7, 1.0, 0.04, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 39
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 40
    Material { name: "Gravel_Coarse_Deep_Dry", reals: [-0.015, 0.0, 0.0, 0.8775, 0.7371, 0.82485, 0.640908, 0.0000002, 900.0, 0.0, 0.0225, 0.00375, 0.4, 0.0, 0.065, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 41
    Material { name: "Gravel_Coarse_Deep_Damp", reals: [-0.015, 0.5, 0.0, 0.811688, 0.665584, 0.762986, 0.578725, 0.0000002, 1000.0, 0.0, 0.0225, 0.00375, 0.4, 0.25, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 42
    Material { name: "Gravel_Coarse_Deep_Wet", reals: [-0.015, 1.0, 0.0, 0.748, 0.5984, 0.70312, 0.520309, 0.00000025, 1100.0, 0.0, 0.0225, 0.00375, 0.4, 1.0, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 43
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 44
    Material { name: "Tarmac_Fine_Sprinkled_Dry", reals: [0.0, 0.0, 0.0, 1.2675, 1.014, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.75, 0.0, 0.04, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 45
    Material { name: "Tarmac_Fine_Sprinkled_Damp", reals: [0.0, 0.5, 0.0, 1.172438, 0.920363, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.725, 0.25, 0.04, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 46
    Material { name: "Tarmac_Fine_Sprinkled_Wet", reals: [0.0, 1.0, 0.0, 1.077375, 0.829579, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.7, 1.0, 0.04, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 47
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 48
    Material { name: "Gravel_Coarse_Shallow_Dry", reals: [-0.01, 0.0, 0.0, 0.8925, 0.7497, 0.847875, 0.658799, 0.00000015, 900.0, 0.0, 0.015, 0.0025, 0.4, 0.0, 0.06, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 49
    Material { name: "Gravel_Coarse_Shallow_Damp", reals: [-0.01, 0.5, 0.0, 0.825563, 0.676961, 0.784284, 0.59488, 0.00000017, 1000.0, 0.0, 0.015, 0.0025, 0.4, 0.25, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 50
    Material { name: "Gravel_Coarse_Shallow_Wet", reals: [-0.01, 1.0, 0.0, 0.76075, 0.6086, 0.722713, 0.534807, 0.00000019, 1100.0, 0.0, 0.015, 0.0025, 0.4, 1.0, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 51
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 52
    Material { name: "Tarmac_Fine_Covered_Dry", reals: [0.0, 0.0, 0.0, 1.235, 0.988, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.75, 0.0, 0.04, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 53
    Material { name: "Tarmac_Fine_Covered_Damp", reals: [0.0, 0.5, 0.0, 1.142375, 0.896764, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.725, 0.25, 0.04, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 54
    Material { name: "Tarmac_Fine_Covered_Wet", reals: [0.0, 1.0, 0.0, 1.04975, 0.808308, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.7, 1.0, 0.04, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 55
    Material { name: "Rock_Small", reals: [-0.015, 0.0, 0.0, 0.795, 0.67575, 0.75525, 0.577766, 0.0000003, 1000.0, 0.0, 0.02, 0.005, 0.4, 0.0, 0.16, 1.0, 1.0, 10000.0, 500000.0], class: 4, flags: 13 }, // 56
    Material { name: "Rock_Medium", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.02], class: 0, flags: 5 }, // 57
    Material { name: "Rock_Large", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.8, 0.3, 0.05, 0.02], class: 0, flags: 5 }, // 58
    Material { name: "Trunk_Small", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 59
    Material { name: "Trunk_Medium", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 60
    Material { name: "Trunk_Large", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 61
    Material { name: "Snowwall", reals: [-0.0285, 1.0, 0.0, 0.87, 0.87, 0.8265, 0.8265, 0.0, 22000.0, 0.0, 0.03, 0.0003, 1.0, 1.0, 2.5, 0.9, 0.3, 0.05, 0.02], class: 3, flags: 5 }, // 62
    Material { name: "Metal_Pole", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9, 0.3, 0.05, 0.01], class: 0, flags: 5 }, // 63
    Material { name: "Metal_Barrier", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 64
    Material { name: "Tarmac_Medium_Clean_Dry", reals: [0.0, 0.0, 0.0, 1.275, 1.02, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0008, 0.55, 0.0, 0.05, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 65
    Material { name: "Tarmac_Medium_Clean_Damp", reals: [0.0, 0.5, 0.0, 1.179375, 0.925809, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0008, 0.525, 0.25, 0.05, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 66
    Material { name: "Tarmac_Medium_Clean_Wet", reals: [0.0, 1.0, 0.0, 1.08375, 0.834488, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0008, 0.5, 1.0, 0.05, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 67
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 68
    Material { name: "Tarmac_Coarse_Clean_Dry", reals: [0.0, 0.0, 0.0, 1.25, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.35, 0.0, 0.06, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 69
    Material { name: "Tarmac_Coarse_Clean_Damp", reals: [0.0, 0.5, 0.0, 1.15625, 0.907656, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.325, 0.25, 0.06, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 70
    Material { name: "Tarmac_Coarse_Clean_Wet", reals: [0.0, 1.0, 0.0, 1.0625, 0.818125, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.3, 1.0, 0.06, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 71
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 72
    Material { name: "Tarmac_Medium_Sprinkled_Dry", reals: [0.0, 0.0, 0.0, 1.243125, 0.9945, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0008, 0.55, 0.0, 0.05, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 73
    Material { name: "Tarmac_Medium_Sprinkled_Damp", reals: [0.0, 0.5, 0.0, 1.149891, 0.902664, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0008, 0.525, 0.25, 0.05, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 74
    Material { name: "Tarmac_Medium_Sprinkled_Wet", reals: [0.0, 1.0, 0.0, 1.056656, 0.813625, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0008, 0.5, 1.0, 0.05, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 75
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 76
    Material { name: "Tarmac_Coarse_Sprinkled_Dry", reals: [0.0, 0.0, 0.0, 1.21875, 0.975, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.35, 0.0, 0.06, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 77
    Material { name: "Tarmac_Coarse_Sprinkled_Damp", reals: [0.0, 0.5, 0.0, 1.127344, 0.884965, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.325, 0.25, 0.06, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 78
    Material { name: "Tarmac_Coarse_Sprinkled_Wet", reals: [0.0, 1.0, 0.0, 1.035938, 0.797672, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.3, 1.0, 0.06, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 79
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 80
    Material { name: "Tarmac_Medium_Covered_Dry", reals: [0.0, 0.0, 0.0, 1.21125, 0.969, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0008, 0.55, 0.0, 0.05, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 81
    Material { name: "Tarmac_Medium_Covered_Damp", reals: [0.0, 0.5, 0.0, 1.120406, 0.879519, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0008, 0.525, 0.25, 0.05, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 82
    Material { name: "Tarmac_Medium_Covered_Wet", reals: [0.0, 1.0, 0.0, 1.029562, 0.792763, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0008, 0.5, 1.0, 0.05, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 83
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 84
    Material { name: "Tarmac_Coarse_Covered_Dry", reals: [0.0, 0.0, 0.0, 1.1875, 0.95, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.35, 0.0, 0.06, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 85
    Material { name: "Tarmac_Coarse_Covered_Damp", reals: [0.0, 0.5, 0.0, 1.098438, 0.862273, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.325, 0.25, 0.06, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 86
    Material { name: "Tarmac_Coarse_Covered_Wet", reals: [0.0, 1.0, 0.0, 1.009375, 0.777219, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.001, 0.3, 1.0, 0.06, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 87
    Material { name: "Snowwall_Bottom", reals: [-0.0285, 1.0, 0.0, 0.87, 0.87, 0.8265, 0.8265, 0.0000002, 22000.0, 0.0, 0.03, 0.0003, 1.0, 1.0, 1.25, 0.9, 0.3, 0.05, 0.02], class: 3, flags: 5 }, // 88
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.8, 0.64, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.003, 0.35, 0.0, 0.075, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 89
    Material { name: "", reals: [0.0, 0.5, 0.0, 0.74, 0.5809, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.003, 0.35, 0.25, 0.075, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 90
    Material { name: "", reals: [0.0, 1.0, 0.0, 0.68, 0.5236, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.003, 0.35, 1.0, 0.075, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 91
    Material { name: "", reals: [0.0, 0.0, 0.0, 1.0, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.003, 0.35, 0.0, 0.075, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 92
    Material { name: "", reals: [0.0, 0.5, 0.0, 0.775, 0.608375, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.003, 0.35, 0.25, 0.075, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 93
    Material { name: "", reals: [0.0, 1.0, 0.0, 0.7, 0.539, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.003, 0.35, 1.0, 0.075, 0.5, 0.2, 0.05, 0.02], class: 2, flags: 5 }, // 94
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 95
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 96
    Material { name: "Grass_Hard_Dry", reals: [-0.016, 0.0, 0.0, 0.65, 0.56875, 0.6175, 0.486281, 0.0000003, 2000.0, 0.0, 0.02, 0.004, 1.0, 0.0, 0.06, 1.0, 0.3, 0.05, 0.02], class: 5, flags: 5 }, // 97
    Material { name: "Grass_Hard_Damp", reals: [-0.016, 0.5, 0.0, 0.60125, 0.526094, 0.571188, 0.44981, 0.0000004, 2100.0, 0.0, 0.02, 0.004, 1.0, 0.25, 0.065, 1.0, 0.4, 0.05, 0.02], class: 5, flags: 5 }, // 98
    Material { name: "Grass_Hard_Wet", reals: [-0.016, 1.0, 0.0, 0.5525, 0.483437, 0.524875, 0.413339, 0.0000005, 2200.0, 0.0, 0.02, 0.004, 1.0, 1.0, 0.07, 1.2, 0.4, 0.05, 0.02], class: 5, flags: 5 }, // 99
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 100
    Material { name: "SnowOnGravel_Shallow", reals: [-0.01235, 1.0, 0.0, 0.86, 0.7525, 0.817, 0.679131, 0.00000015, 1100.0, 0.0, 0.013, 0.00013, 1.0, 1.0, 0.08, 0.9, 0.3, 0.05, 0.02], class: 3, flags: 5 }, // 101
    Material { name: "SnowOnGravel_Medium", reals: [-0.019, 1.0, 0.0, 0.85, 0.74375, 0.799, 0.664169, 0.00000018, 1300.0, 0.0, 0.02, 0.0002, 1.0, 1.0, 0.09, 0.9, 0.3, 0.05, 0.02], class: 3, flags: 5 }, // 102
    Material { name: "SnowOnGravel_Deep", reals: [-0.0285, 1.0, 0.0, 0.84, 0.735, 0.7812, 0.649372, 0.0000002, 1500.0, 0.0, 0.03, 0.0003, 1.0, 1.0, 0.1, 0.9, 0.3, 0.05, 0.02], class: 3, flags: 5 }, // 103
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 104
    Material { name: "Grass_Medium_Dry", reals: [-0.02, 0.0, 0.0, 0.675, 0.590625, 0.6345, 0.499669, 0.0000005, 2000.0, 0.0, 0.025, 0.005, 0.8, 0.0, 0.06, 0.9, 0.5, 0.05, 0.02], class: 5, flags: 5 }, // 105
    Material { name: "Grass_Medium_Damp", reals: [-0.02, 0.5, 0.0, 0.624375, 0.546328, 0.586913, 0.462194, 0.00000055, 2100.0, 0.0, 0.025, 0.005, 0.8, 0.25, 0.065, 1.2, 0.4, 0.05, 0.02], class: 5, flags: 5 }, // 106
    Material { name: "Grass_Medium_Wet", reals: [-0.02, 1.0, 0.0, 0.57375, 0.502031, 0.539325, 0.424718, 0.0000007, 2200.0, 0.0, 0.025, 0.005, 0.8, 1.0, 0.07, 1.2, 0.4, 0.05, 0.02], class: 5, flags: 5 }, // 107
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 108
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 109
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 110
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 111
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 112
    Material { name: "Grass_Soft_Dry", reals: [-0.024, 0.0, 0.0, 0.7, 0.6125, 0.651, 0.512663, 0.0000005, 2000.0, 0.0, 0.03, 0.006, 0.6, 0.0, 0.06, 0.9, 0.5, 0.05, 0.02], class: 5, flags: 5 }, // 113
    Material { name: "Grass_Soft_Damp", reals: [-0.024, 0.5, 0.0, 0.6475, 0.566563, 0.602175, 0.474213, 0.0000007, 2100.0, 0.0, 0.03, 0.006, 0.6, 0.25, 0.065, 1.2, 0.2, 0.05, 0.02], class: 5, flags: 5 }, // 114
    Material { name: "Grass_Soft_Wet", reals: [-0.024, 1.0, 0.0, 0.595, 0.520625, 0.55335, 0.435763, 0.0000008, 2200.0, 0.0, 0.03, 0.006, 0.6, 1.0, 0.07, 1.2, 0.2, 0.05, 0.02], class: 5, flags: 5 }, // 115
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.1, 0.095, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.75, 0.0, 0.02, 0.5, 0.2, 0.05, 0.02], class: 5, flags: 5 }, // 116
    Material { name: "SnowOnIce_Shallow", reals: [-0.01235, 1.0, 0.0, 0.91, 0.79625, 0.8645, 0.718616, 0.00000015, 800.0, 0.0, 0.013, 0.00013, 1.0, 1.0, 0.08, 0.8, 0.3, 0.05, 0.02], class: 3, flags: 5 }, // 117
    Material { name: "SnowOnIce_Medium", reals: [-0.019, 1.0, 0.0, 0.89, 0.77875, 0.8366, 0.695424, 0.00000018, 1000.0, 0.0, 0.02, 0.0002, 1.0, 1.0, 0.09, 0.8, 0.3, 0.05, 0.02], class: 3, flags: 5 }, // 118
    Material { name: "SnowOnIce_Deep", reals: [-0.0285, 1.0, 0.0, 0.87, 0.76125, 0.8091, 0.672564, 0.0000002, 1200.0, 0.0, 0.03, 0.0003, 1.0, 1.0, 0.1, 0.8, 0.3, 0.05, 0.02], class: 3, flags: 5 }, // 119
    Material { name: "Tree_Stump", reals: [-0.015, 0.0, 0.0, 0.795, 0.67575, 0.75525, 0.577766, 0.0000003, 1000.0, 0.0, 0.02, 0.005, 0.4, 0.0, 0.16, 1.5, 1.5, 15000.0, 600000.0], class: 4, flags: 13 }, // 120
    Material { name: "Bendable_Tree", reals: [-0.015, 0.0, 0.0, 0.795, 0.67575, 0.75525, 0.577766, 0.0000003, 1000.0, 0.0, 0.02, 0.005, 0.4, 0.0, 0.16, 5.0, 5.0, 1000.0, 200000.0], class: 4, flags: 13 }, // 121
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 122
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 123
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 124
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 125
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 126
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 127
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 128
    Material { name: "Rough_Rough_Dry", reals: [-0.0225, 0.0, 0.0, 0.65, 0.56875, 0.6175, 0.486281, 0.0000004, 700.0, 0.0, 0.03, 0.0075, 1.0, 0.0, 0.12, 1.2, 0.4, 0.05, 0.02], class: 0, flags: 5 }, // 129
    Material { name: "Rough_Rough_Wet", reals: [-0.0225, 1.0, 0.0, 0.5525, 0.483437, 0.524875, 0.404154, 0.0000004, 800.0, 0.0, 0.03, 0.0075, 1.0, 1.0, 0.13, 1.2, 0.4, 0.05, 0.02], class: 0, flags: 5 }, // 130
    Material { name: "", reals: [-0.0225, 0.5, 0.0, 0.60125, 0.526094, 0.571188, 0.444812, 0.0000004, 750.0, 0.0, 0.03, 0.0075, 1.0, 0.25, 0.125, 1.2, 0.4, 0.05, 0.02], class: 0, flags: 5 }, // 131
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 132
    Material { name: "Dirt_Hard_Dry", reals: [-0.00675, 0.0, 0.0, 0.84, 0.714, 0.798, 0.61047, 0.0000002, 1200.0, 0.0, 0.009, 0.00225, 0.6, 0.0, 0.06, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 133
    Material { name: "Dirt_Hard_Damp", reals: [-0.009, 0.5, 0.0, 0.777, 0.66045, 0.73815, 0.55841, 0.0000002, 1300.0, 0.0, 0.012, 0.003, 0.6, 0.25, 0.065, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 134
    Material { name: "Dirt_Hard_Wet", reals: [-0.01125, 1.0, 0.0, 0.714, 0.6069, 0.6783, 0.507368, 0.0000002, 1400.0, 0.0, 0.015, 0.00375, 0.6, 1.0, 0.07, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 135
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 136
    Material { name: "Rough_VeryRough_Dry", reals: [-0.0225, 0.0, 0.0, 0.7, 0.6125, 0.651, 0.512663, 0.0000002, 750.0, 0.0, 0.03, 0.0075, 0.75, 0.0, 0.14, 1.2, 0.4, 0.05, 0.02], class: 0, flags: 5 }, // 137
    Material { name: "Rough_VeryRough_Wet", reals: [-0.0225, 1.0, 0.0, 0.595, 0.520625, 0.55335, 0.42608, 0.0000002, 850.0, 0.0, 0.03, 0.0075, 0.75, 1.0, 0.15, 1.2, 0.4, 0.05, 0.02], class: 0, flags: 5 }, // 138
    Material { name: "", reals: [-0.0225, 0.5, 0.0, 0.6475, 0.566563, 0.602175, 0.468944, 0.0000002, 800.0, 0.0, 0.03, 0.0075, 0.75, 0.25, 0.145, 1.2, 0.4, 0.05, 0.02], class: 0, flags: 5 }, // 139
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 140
    Material { name: "Dirt_Medium_Dry", reals: [-0.01125, 0.0, 0.0, 0.8, 0.68, 0.752, 0.57528, 0.00000025, 1100.0, 0.0, 0.015, 0.00375, 0.5, 0.0, 0.06, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 141
    Material { name: "Dirt_Medium_Damp", reals: [-0.01125, 0.5, 0.0, 0.74, 0.629, 0.6956, 0.526221, 0.00000025, 1200.0, 0.0, 0.015, 0.00375, 0.5, 0.25, 0.065, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 142
    Material { name: "Dirt_Medium_Wet", reals: [-0.01125, 1.0, 0.0, 0.68, 0.578, 0.6392, 0.478122, 0.00000025, 1300.0, 0.0, 0.015, 0.00375, 0.5, 1.0, 0.07, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 143
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 144
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 145
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 146
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 147
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 148
    Material { name: "Dirt_Soft_Dry", reals: [-0.015, 0.0, 0.0, 0.76, 0.646, 0.7068, 0.540702, 0.0000003, 1000.0, 0.0, 0.02, 0.005, 0.4, 0.0, 0.06, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 149
    Material { name: "Dirt_Soft_Damp", reals: [-0.015, 0.5, 0.0, 0.703, 0.59755, 0.65379, 0.494592, 0.0000003, 1100.0, 0.0, 0.02, 0.005, 0.4, 0.25, 0.065, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 150
    Material { name: "Dirt_Soft_Wet", reals: [-0.015, 1.0, 0.0, 0.646, 0.5491, 0.60078, 0.449383, 0.0000003, 1200.0, 0.0, 0.02, 0.005, 0.4, 1.0, 0.07, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 151
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 152
    Material { name: "Gravel_Fine_Shallow_Dry_Clone", reals: [-0.006, 0.0, 0.0, 0.8875, 0.7455, 0.843125, 0.655108, 0.0000002, 1600.0, 0.0, 0.009, 0.0015, 0.7, 0.0, 0.06, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 153
    Material { name: "Gravel_Fine_Shallow_Damp_Clone", reals: [-0.006, 0.5, 0.0, 0.820938, 0.673169, 0.779891, 0.591547, 0.0000002, 1700.0, 0.0, 0.009, 0.0015, 0.7, 0.25, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 154
    Material { name: "Gravel_Fine_Shallow_Wet_Clone", reals: [-0.006, 1.0, 0.0, 0.754375, 0.6035, 0.716656, 0.530326, 0.0000002, 1800.0, 0.0, 0.009, 0.0015, 0.7, 1.0, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 155
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 156
    Material { name: "Water_Surface", reals: [0.0, 1.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 1 }, // 157
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 158
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 159
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 160
    Material { name: "Dirt_Hard_Dry_Clone", reals: [-0.00675, 0.0, 0.0, 0.84, 0.714, 0.798, 0.61047, 0.0000002, 1250.0, 0.0, 0.009, 0.00225, 0.55, 0.0, 0.06, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 161
    Material { name: "Dirt_Hard_Damp_Clone", reals: [-0.01125, 0.5, 0.0, 0.777, 0.66045, 0.73815, 0.55841, 0.0000002, 1350.0, 0.0, 0.015, 0.00375, 0.55, 0.25, 0.065, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 162
    Material { name: "Dirt_Hard_Wet_Clone", reals: [-0.01125, 1.0, 0.0, 0.714, 0.6069, 0.6783, 0.507368, 0.0000002, 1450.0, 0.0, 0.015, 0.00375, 0.55, 1.0, 0.07, 1.2, 0.4, 0.05, 0.02], class: 4, flags: 5 }, // 163
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 164
    Material { name: "Very_Sparse_Bush", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 1 }, // 165
    Material { name: "Sparse_Bush", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 1 }, // 166
    Material { name: "Dense_Bush", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 1 }, // 167
    Material { name: "Very_Dense_Bush", reals: [0.0, 0.0, 0.0, 0.73, 0.63875, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 1 }, // 168
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 169
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 170
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 171
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 172
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 173
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 174
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 175
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 176
    Material { name: "US2_Gravel_Fine_Shallow_Dry", reals: [-0.006, 0.0, 0.0, 0.8975, 0.7539, 0.852625, 0.66249, 0.0000002, 1250.0, 0.0, 0.009, 0.0015, 0.8, 0.0, 0.06, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 177
    Material { name: "US2_Gravel_Fine_Shallow_Damp", reals: [-0.006, 0.5, 0.0, 0.830188, 0.680754, 0.788678, 0.598212, 0.0000002, 1350.0, 0.0, 0.009, 0.0015, 0.8, 0.25, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 178
    Material { name: "US2_Gravel_Fine_Shallow_Wet", reals: [-0.006, 1.0, 0.0, 0.762875, 0.6103, 0.724731, 0.536301, 0.00000019, 1450.0, 0.0, 0.009, 0.0015, 0.8, 1.0, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 179
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 180
    Material { name: "BR2_Gravel_Coarse_Shallow_Dry", reals: [-0.01, 0.0, 0.0, 0.89, 0.7476, 0.8455, 0.656954, 0.00000015, 950.0, 0.0, 0.015, 0.0025, 0.4, 0.0, 0.06, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 181
    Material { name: "BR2_Gravel_Coarse_Shallow_Damp", reals: [-0.01, 0.5, 0.0, 0.82325, 0.675065, 0.782088, 0.593213, 0.00000017, 1050.0, 0.0, 0.015, 0.0025, 0.4, 0.25, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 182
    Material { name: "BR2_Gravel_Coarse_Shallow_Wet", reals: [-0.01, 1.0, 0.0, 0.758625, 0.6069, 0.720694, 0.533313, 0.00000019, 1150.0, 0.0, 0.015, 0.0025, 0.4, 1.0, 0.06, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 183
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 184
    Material { name: "US2_Gravel_Fine_Deep_Dry", reals: [-0.011667, 0.0, 0.0, 0.8825, 0.7413, 0.82955, 0.64456, 0.0000002, 1250.0, 0.0, 0.0175, 0.002917, 0.8, 0.0, 0.065, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 185
    Material { name: "US2_Gravel_Fine_Deep_Damp", reals: [-0.011667, 0.5, 0.0, 0.816313, 0.669376, 0.767334, 0.582023, 0.0000002, 1350.0, 0.0, 0.0175, 0.002917, 0.8, 0.25, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 186
    Material { name: "US2_Gravel_Fine_Deep_Wet", reals: [-0.011667, 1.0, 0.0, 0.750125, 0.6001, 0.705117, 0.521787, 0.00000023, 1450.0, 0.0, 0.0175, 0.002917, 0.8, 1.0, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 187
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 188
    Material { name: "BR2_Gravel_Coarse_Deep_Dry", reals: [-0.015, 0.0, 0.0, 0.875, 0.735, 0.8225, 0.639083, 0.0000002, 950.0, 0.0, 0.0225, 0.00375, 0.4, 0.0, 0.065, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 189
    Material { name: "BR2_Gravel_Coarse_Deep_Damp", reals: [-0.015, 0.5, 0.0, 0.809375, 0.663688, 0.760813, 0.577076, 0.0000002, 1050.0, 0.0, 0.0225, 0.00375, 0.4, 0.25, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 190
    Material { name: "BR2_Gravel_Coarse_Deep_Wet", reals: [-0.015, 1.0, 0.0, 0.745875, 0.5967, 0.701122, 0.518831, 0.00000025, 1150.0, 0.0, 0.0225, 0.00375, 0.4, 1.0, 0.065, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 191
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 192
    Material { name: "US2_Gravel_Fine_Deeper_Dry", reals: [-0.016667, 0.0, 0.0, 0.87, 0.7308, 0.8091, 0.628671, 0.00000025, 1250.0, 0.0, 0.025, 0.004167, 0.8, 0.0, 0.07, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 193
    Material { name: "US2_Gravel_Fine_Deeper_Damp", reals: [-0.016667, 0.5, 0.0, 0.80475, 0.659895, 0.748418, 0.567675, 0.00000025, 1350.0, 0.0, 0.025, 0.004167, 0.8, 0.25, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 194
    Material { name: "US2_Gravel_Fine_Deeper_Wet", reals: [-0.016667, 1.0, 0.0, 0.7395, 0.5916, 0.687735, 0.508924, 0.00000027, 1450.0, 0.0, 0.025, 0.004167, 0.8, 1.0, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 195
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 196
    Material { name: "BR2_Gravel_Coarse_Deeper_Dry", reals: [-0.02, 0.0, 0.0, 0.8625, 0.7245, 0.802125, 0.623251, 0.00000025, 950.0, 0.0, 0.03, 0.005, 0.4, 0.0, 0.07, 0.8, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 197
    Material { name: "BR2_Gravel_Coarse_Deeper_Damp", reals: [-0.02, 0.5, 0.0, 0.797813, 0.654206, 0.741966, 0.562781, 0.00000025, 1050.0, 0.0, 0.03, 0.005, 0.4, 0.25, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 198
    Material { name: "BR2_Gravel_Coarse_Deeper_Wet", reals: [-0.02, 1.0, 0.0, 0.73525, 0.5882, 0.683783, 0.505999, 0.0000003, 1150.0, 0.0, 0.03, 0.005, 0.4, 1.0, 0.07, 0.9, 0.3, 0.05, 0.02], class: 1, flags: 5 }, // 199
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 200
    Material { name: "Bendable_01_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 4500.0, 200000.0], class: 4, flags: 13 }, // 201
    Material { name: "Bendable_02_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 9000.0, 200000.0], class: 4, flags: 13 }, // 202
    Material { name: "Bendable_03_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 13500.0, 200000.0], class: 4, flags: 13 }, // 203
    Material { name: "Bendable_04_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 18000.0, 200000.0], class: 4, flags: 13 }, // 204
    Material { name: "Bendable_05_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 22500.0, 200000.0], class: 4, flags: 13 }, // 205
    Material { name: "Bendable_06_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 27000.0, 200000.0], class: 4, flags: 13 }, // 206
    Material { name: "Bendable_07_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 31500.0, 200000.0], class: 4, flags: 13 }, // 207
    Material { name: "Bendable_08_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 36000.0, 200000.0], class: 4, flags: 13 }, // 208
    Material { name: "Bendable_09_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 40500.0, 200000.0], class: 4, flags: 13 }, // 209
    Material { name: "Bendable_10_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 45000.0, 200000.0], class: 4, flags: 13 }, // 210
    Material { name: "Bendable_11_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 49500.0, 200000.0], class: 4, flags: 13 }, // 211
    Material { name: "Bendable_12_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 54000.0, 200000.0], class: 4, flags: 13 }, // 212
    Material { name: "Bendable_13_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 58500.0, 200000.0], class: 4, flags: 13 }, // 213
    Material { name: "Bendable_14_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 63000.0, 200000.0], class: 4, flags: 13 }, // 214
    Material { name: "Bendable_15_NGP", reals: [0.0, 0.0, 0.0, 0.3, 0.225, 0.24, 0.18, 0.0000002, 1000.0, 0.0, 0.01, 0.0025, 0.4, 0.0, 0.1, 5.0, 5.0, 67500.0, 200000.0], class: 4, flags: 13 }, // 215
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 216
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 217
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 218
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 219
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 220
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 221
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 222
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 223
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 224
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 225
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 226
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 227
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 228
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 229
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 230
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 231
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 232
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 233
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 234
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 235
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 236
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 237
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 238
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 239
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 240
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 241
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 242
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 243
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 244
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 245
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 246
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 247
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 248
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 249
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 250
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 251
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 252
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 0 }, // 253
    Material { name: "", reals: [0.0, 0.0, 0.0, 0.3, 0.24, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0005, 0.75, 0.0, 0.02, 0.5, 0.2, 0.05, 0.02], class: 5, flags: 5 }, // 254
    Material { name: "Spectator", reals: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], class: 0, flags: 1 }, // 255
];

/// The material manager's key names for an entry's reals, by index (`None`: no key names it).
pub const REAL_KEYS: [Option<&str>; 19] = [
    Some("SolidGroundOffset"),
    None,
    None,
    Some("myStatic"),
    Some("myKinetic"),
    Some("myStaticSoil"),
    Some("myKineticSoil"),
    Some("SinkFactor"),
    Some("SoilDensity"),
    None,
    Some("SoilThickness"),
    Some("BumpAmplitude"),
    Some("BumpFrequency"),
    Some("WaterFactor"),
    Some("RollingResistance"),
    Some("CollMyHigh"),
    Some("CollMyLow"),
    Some("eHigh"),
    Some("eLow"),
];

/// The bit names of a material's `Flags`.
pub const FLAG_NAMES: &[&str] = &["VALID", "SOFT", "HARD", "BENDABLE"];

/// The world's part of `physics.lsp` as tokens: the root group's keys and values in the file's order, with the
/// material manager's entries (`M`) built from [`MATERIALS`].
pub(crate) const TOKENS: &[Tok] = &[
    Q("PhysicsEngine"),
    A("DefManager"), O, O, Q("Ground"), O, Q("GROUND"), A("Width"), A("32768"), A("Height"), A("32768"), A("Top"), A("-16384"), A("Left"), A("-16384"), C, C, O, Q("Solid"), O, Q("GENERIC"), A("iCollisionMesh"), A("3"), C, C, O, Q("Solid"), O, Q("TRAFFIC_CONE"), A("InverseMass"), A("0.2"), A("vecLocalInverseInertiaDiagonal"), A("1.0"), A("1.0"), A("1.5"), A("VerySoft"), A("1"), A("Sleepable"), A("1"), A("SleepDelay"), A("0.75"), A("LinearSleepVelocity"), A("0.5"), A("AngularSleepVelocity"), A("1.0"), C, C, O, Q("Solid"), O, Q("PIG"), A("InverseMass"), A("0.000333"), A("vecLocalInverseInertiaDiagonal"), A("0.00125"), A("0.00125"), A("0.00125"), A("Sleepable"), A("1"), A("SleepDelay"), A("1.0"), A("LinearSleepVelocity"), A("2.0"), A("AngularSleepVelocity"), A("9.0"), C, C, O, Q("Solid"), O, Q("STREET_SIGN"), A("InverseMass"), A("0.1"), A("vecLocalInverseInertiaDiagonal"), A("0.5"), A("0.5"), A("0.5"), A("VerySoft"), A("1"), A("Sleepable"), A("1"), A("SleepDelay"), A("0.75"), A("LinearSleepVelocity"), A("0.5"), A("AngularSleepVelocity"), A("1.0"), C, C, O, Q("Solid"), O, Q("BANNER_FENCE"), A("InverseMass"), A("0.01"), A("vecLocalInverseInertiaDiagonal"), A("0.01"), A("0.01"), A("0.01"), A("Sleepable"), A("1"), A("SleepDelay"), A("1.0"), A("LinearSleepVelocity"), A("2.0"), A("AngularSleepVelocity"), A("6.0"), C, C, O, Q("Solid"), O, Q("LOG"), A("InverseMass"), A("0.03"), A("vecLocalInverseInertiaDiagonal"), A("0.075"), A("0.075"), A("0.075"), A("Sleepable"), A("1"), A("SleepDelay"), A("0.5"), A("LinearSleepVelocity"), A("2.0"), A("AngularSleepVelocity"), A("6.0"), C, C, O, Q("Solid"), O, Q("LOG_POLE"), A("InverseMass"), A("0.001"), A("vecLocalInverseInertiaDiagonal"), A("0.01"), A("0.01"), A("0.01"), A("Sleepable"), A("1"), A("SleepDelay"), A("1.0"), A("LinearSleepVelocity"), A("2.0"), A("AngularSleepVelocity"), A("6.0"), C, C, O, Q("Solid"), O, Q("WOODEN_FENCE_BAR"), A("InverseMass"), A("0.003"), A("vecLocalInverseInertiaDiagonal"), A("0.003"), A("0.003"), A("0.003"), A("Sleepable"), A("1"), A("SleepDelay"), A("0.5"), A("LinearSleepVelocity"), A("2.0"), A("AngularSleepVelocity"), A("6.0"), C, C, O, Q("Solid"), O, Q("WOODEN_FENCE_POLE"), A("InverseMass"), A("0.0005"), A("vecLocalInverseInertiaDiagonal"), A("0.002"), A("0.002"), A("0.002"), A("Sleepable"), A("1"), A("SleepDelay"), A("1.0"), A("LinearSleepVelocity"), A("2.0"), A("AngularSleepVelocity"), A("3.0"), C, C, O, Q("Car"), O, Q("CAR_ROOT"), A("ForceFeedbackSensitivity_NGP"), A("100.0"), A("DangerousAcceleration"), A("1000000.0"), A("SubTics"), A("1"), A("Drive"), O, Q("Drive"), C, A("LightSystem"), O, Q("LightSystem"), A("BrakeLight0"), A("1"), A("BrakeLight1"), A("1"), A("LowBeam0"), A("1"), A("LowBeam1"), A("1"), A("HighBeam0"), A("1"), A("HighBeam1"), A("1"), A("ReverseLight0"), A("1"), A("ReverseLight1"), A("1"), A("RearLight0"), A("1"), A("RearLight1"), A("1"), C, A("ControlUnit"), O, Q("ControlUnit"), C, A("iCollisionMesh"), A("1"), C, C, C,
    A("MaxTimeStep"), A("0.0013888889"),
    A("MinTimeDelta"), A("0.0002"),
    A("BrakeWallBuffer"), A("2.0"),
    A("BrakeWallFactor"), A("2.0"),
    A("BrakeWallDamping"), A("2.0"),
    A("ForceMaterial"), A("9"),
    A("vecGravity"), A("0"), A("0"), A("-9.81"),
    A("PhysicsRevision_NGP"), A("778"),
    A("Flags"), A("+FACE_COLL"), A("+EDGE_COLL"), A("+FACE_PENETR"), A("+EDGE_PENETR"), A("+CHECK_COLL"), A("+CHECK_PENETR"), A("+GROUND_COLL"), A("+REJECT_BAD_MESHES"), A("+BLOCK_MAP_CULLING"), A("+BLOCK_MAP_CULLING_FIX"), A("-SETI"), A("+SIGCG"), A("+TYRE_REACTION"), A("+STUFF_ROTATION"), A("+COLLISIONSOLVER_TEST"), A("+SUB_STEPPING"), A("+BLOCKMAP_NEW_GETBLOCK"), A("+ENABLE_SINGLESTEPPING"), A("+INTERNAL_SINGLESTEP"), A("+CHECK_WHEEL_COLL"), A("-FORCE_MATERIAL"), A("+ENABLE_DAMAGE"),
    A("DbgFlags"), A("-RENDER_TRINODE_COLLISION"), A("-RENDER_FORCES"), A("-RENDER_COLLISION_MESHES"), A("-INVALID_MATERIAL_ALERT"), A("-RENDER_SUSPENSION_GEOMETRY"), A("-RENDER_CAR_COG"), A("-RENDER_GG_DIAG"), A("-RENDER_MATERIAL"), A("-RENDER_ENGINE_PRESSURES"), A("-RENDER_ENGINE_TORQUE"), A("-RENDER_TURBO"), A("-RENDER_DIFF_INFO"), A("-RENDER_SUSPENSION_TRAVEL"), A("+RENDER_PENETRATION_EVENTS"), A("+RENDER_COLLISION_EVENTS"), A("-RENDER_COLLSOLVER_INFO"), A("-RENDER_ENGINE_COND"), A("-RENDER_DRIVE_COND"), A("-RENDER_CAR_COND"), A("-RENDER_DRIVE_COND"), A("-RENDER_BRAKEWALL_DATA"), A("-RENDER_TYRE_THERMO"), A("-RENDER_HINGED_BODY"), A("-RENDER_DAMAGE_INFO"), A("-RENDER_LINEMESH_ZONECHECK"), A("-RENDER_EDGE_ZONECHECK"),
    A("LogFlags"), A("-COLLISIONMESH"), A("-SEGMENT"), A("-CHECK_SEGMENT"), A("-SIRAP"), A("-STUFF"), A("-TRINODE_TRACKING"), A("-CHECK_INTERSECTION"), A("-COLLISIONEVENT"), A("-COLLISIONSOLVER"),
    A("CollisionSolver"), O, Q("collision solver"), A("Restitution"), A("0.10000"), A("HyperRestitution"), A("0.000000"), A("MinInvEffRedMass"), A("0.000010"), A("nSteps"), A("2"), C,
    A("MaterialManager"), O, Q("surface types"), M, C,
];
