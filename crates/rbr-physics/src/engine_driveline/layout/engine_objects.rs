//! `CEngine`'s objects: its definition, state, option block and tuning words.

use super::drive_objects::Lane;
use crate::car_body::atmosphere::Atmosphere;
use crate::store::Raw;

/// `CEngine`'s object pointers (rbr-recomp `notes/physics/engine-driveline.md` 2).
pub(super) const ENGINE_DEF_PTR: u32 = 0x04;
pub(super) const ENGINE_STATE_PTR: u32 = 0x08;
pub(super) const ENGINE_OPTIONS_PTR: u32 = 0x48;

/// The three objects a `CEngine` points at: the definition (`this+4`), the state (`this+8`) and the option block
/// (`this+0x48`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineObjects {
    pub def: u32,
    pub state: u32,
    pub options: u32,
}

impl EngineObjects {
    pub fn at<S: Raw>(mem: &S, engine: u32) -> Self {
        EngineObjects {
            def: mem.u32(engine + ENGINE_DEF_PTR),
            state: mem.u32(engine + ENGINE_STATE_PTR),
            options: mem.u32(engine + ENGINE_OPTIONS_PTR),
        }
    }
}

/// The engine stage's air and tuning words, which NGP repoints at its `.data` (rbr-recomp `notes/ngp.md`, "Engine"): the air
/// at the car's height (`car_body::atmosphere`, updated before every engine step) and per-car words it rescales at load.
/// 1.02's air words: 293.14, 101300, 1.2040719, 1/101300, 116495 and 100000.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineTuning {
    pub air: Atmosphere,
    /// `Sim7D30`'s second load band around the curve value, below and above: 10000 (`0x72f420`) and 20000
    /// (`0x73b824`); NGP's `10171ac4` and `10171ac8`.
    pub band: [f32; 2],
    /// `SimE470`'s rev gate: the floor rpm 500 (`0x731cd4`), the start rpm 3500 (`0x73b700`) and the scale 1/4500
    /// (`0x731cfc`); NGP's `10171aa8`, `10171aac` and `10171ab0`.
    pub rev_gate: [f32; 3],
    /// `Sim80D0`'s misfire speed gate, 80 (`0x73a1b0`); NGP's `10171ab8`.
    pub misfire_speed: f32,
    /// `Sim80D0`'s misfire heat, 2215000 (`0x73cab4`); NGP's `10171ac0`.
    pub misfire_heat: f32,
    /// `SimECF0`'s stall guard speed, 40 rad/s (`0x73089c`); NGP's `10171abc`.
    pub stall_speed: f32,
}

/// `CEngine::CDef` members (rbr-recomp `notes/physics/renames/engine-driveline.csv`).
const ENGINE_DEF_ABS_SCALE: u32 = 0x282c;

/// The engine definition's fields the ported kernels read (`CEngine::CDef`, `this+4`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineDef {
    /// Scale of the absolute rpm term (`Sim410`), `+0x282c`.
    pub abs_scale: f32,
    /// Low and high ends of the four compliance stages (`SimE9F0`): `+0x118`/`+0x128`, `+0x158`/`+0x168`,
    /// `+0x198`/`+0x1a8`, `+0x1d8`/`+0x1e8`.
    pub stage_low: [f32; 4],
    pub stage_high: [f32; 4],
    /// The fifth stage, used when `enable` (`+0x26f8`) is set: `+0xd8` (low) and `+0xe8` (high).
    pub extra_stage_low: f32,
    pub extra_stage_high: f32,
    pub enable: u32,
    /// Torque curve coefficients (`SimED70`, names not known): `+0x221c`, `+0x2218`, `+0x2214` with the scale
    /// `+0x21e0`; `+0x2204`, `+0x2200`, `+0x21fc` with `+0x21dc`; `+0x2234`, `+0x2230`, `+0x222c` with `+0x21e4`.
    pub torque_a: [f32; 3],
    pub torque_a_scale: f32,
    pub torque_b: [f32; 3],
    pub torque_b_scale: f32,
    pub torque_c: [f32; 3],
    pub torque_c_scale: f32,
}

/// The definition's fields `SimE660` reads past the 0x2830 bytes the other kernels read (names ours): the four load
/// denominators (`+0x138`, `+0x178`, `+0x1b8`, `+0x1f8`), the span of each load term (`+0x284c`), the threshold
/// term's slope (`+0x285c`) and the threshold (`+0x286c`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoadDef {
    pub load_den: [f32; 4],
    pub load_span: f32,
    pub threshold_slope: f32,
    pub threshold: f32,
}

impl LoadDef {
    /// The record at `at`, word by word from `mem`.
    pub fn load<R: Raw>(mem: &R, at: u32) -> Self {
        let f = |off: u32| mem.f32(at + off);
        LoadDef {
            load_den: [f(0x138), f(0x178), f(0x1b8), f(0x1f8)],
            load_span: f(0x284c),
            threshold_slope: f(0x285c),
            threshold: f(0x286c),
        }
    }
}

impl EngineDef {
    /// The record at `at`, word by word from `mem`.
    pub fn load<R: Raw>(mem: &R, at: u32) -> Self {
        let f = |off: u32| mem.f32(at + off);
        EngineDef {
            abs_scale: f(ENGINE_DEF_ABS_SCALE),
            stage_low: [f(0x118), f(0x158), f(0x198), f(0x1d8)],
            stage_high: [f(0x128), f(0x168), f(0x1a8), f(0x1e8)],
            extra_stage_low: f(0xd8),
            extra_stage_high: f(0xe8),
            enable: mem.u32(at + 0x26f8),
            torque_a: [f(0x2214), f(0x2218), f(0x221c)],
            torque_a_scale: f(0x21e0),
            torque_b: [f(0x21fc), f(0x2200), f(0x2204)],
            torque_b_scale: f(0x21dc),
            torque_c: [f(0x222c), f(0x2230), f(0x2234)],
            torque_c_scale: f(0x21e4),
        }
    }
}

/// `CEngine`'s own pedal: the `CReal` header at +0x14 (its value at +0x20).
pub(super) const ENGINE_PEDAL: u32 = 0x14;

/// The engine object's own fields (`CEngine`'s `this`, not its objects): the pedal (`+0x14` is its `CReal` header, dirty at
/// `+0x1c`, the value at `+0x20`) and the misfire level (`+0x194`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineOwn {
    pub pedal: Lane,
    pub misfire_level: f32,
}

impl EngineOwn {
    pub fn load<S: Raw>(mem: &S, engine: u32) -> Self {
        EngineOwn { pedal: Lane::load(mem, engine + ENGINE_PEDAL), misfire_level: mem.f32(engine + 0x194) }
    }

    pub fn store<S: Raw>(&self, mem: &mut S, engine: u32) {
        self.pedal.store(mem, engine + ENGINE_PEDAL);
        mem.set_f32(engine + 0x194, self.misfire_level);
    }
}

/// `CEngine::CState` members (rbr-recomp `notes/physics/renames/engine-driveline.csv`). A `CReal`'s dirty word is named
/// on its own; `ENGINE_STATE_SMOOTHED` is a `Lane` header (its value at +0xc).
pub(super) const ENGINE_STATE_CRANK_ANGLE: u32 = 0x178;
pub(super) const ENGINE_STATE_CRANK_COUNT: u32 = 0x17c;
pub(super) const ENGINE_STATE_CRANK_COUNT_PREV: u32 = 0x180;
pub(super) const ENGINE_STATE_ENGINE_SPEED: u32 = 0x188;
pub(super) const ENGINE_STATE_TORQUE_ACCUM: u32 = 0x238;
pub(super) const ENGINE_STATE_ABS_VALUE_DIRTY: u32 = 0x248;
pub(super) const ENGINE_STATE_ABS_VALUE: u32 = 0x24c;
pub(super) const ENGINE_STATE_SCALED_VALUE_DIRTY: u32 = 0x258;
pub(super) const ENGINE_STATE_SCALED_VALUE: u32 = 0x25c;
pub(super) const ENGINE_STATE_COMPLIANCE_DIRTY: u32 = 0x268;
pub(super) const ENGINE_STATE_COMPLIANCE_INVERSE: u32 = 0x26c;
pub(super) const ENGINE_STATE_SMOOTHED: u32 = 0x1e4;

/// The engine state (`CEngine::CState`, `this+8`): the fields the ported kernels read or write. The values are
/// carried for every kernel, so `load` and `store` cover the same bytes (0x274).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineState {
    /// Crank angle, rad, wrapped at 4 pi (`+0x178`).
    pub crank_angle: f32,
    /// Crank position, ticks of 256 per 4 pi (`+0x17c`), and the previous one (`+0x180`).
    pub crank_count: u32,
    pub crank_count_prev: u32,
    /// Misfire state (`+0x10`, `+0x14`, `+0x18`, and the output at `+0x3c`). The meanings are not known.
    pub misfire_rate: f32,
    pub misfire_time: f32,
    pub misfire_count: f32,
    pub misfire_out: f32,
    /// Series compliance (`SimE9F0`): the four stage values (`+0xb8`, `+0xf0`, `+0x128`, `+0x160`), the fifth at
    /// `+0x80`, and the combined value (`+0x26c`, a `CReal` whose dirty flag is at `+0x268`).
    pub stage: [f32; 4],
    pub extra_stage: f32,
    pub compliance_dirty: u32,
    pub compliance_inverse: f32,
    /// Engine speed, rad/s (`+0x188`).
    pub speed: f32,
    /// The absolute rpm value (`+0x24c`, dirty `+0x248`).
    pub abs_value_dirty: u32,
    pub abs_value: f32,
    /// Scaled compliance (`Sim4A0`, not ported yet): `+0x25c` (dirty `+0x258`).
    pub scaled_value_dirty: u32,
    pub scaled_value: f32,
    /// The rate `+0x184` (its sign picks the torque sign). The four loads (`+0xbc`, `+0xf4`, `+0x12c`, `+0x164`) are
    /// each divided by a definition denominator in `SimE660`; `threshold_value` (`+0x23c`) is compared with the
    /// definition's threshold. The torque (`+0x270`) and its accumulation (`+0x238`) are written there. The names
    /// are ours.
    pub signed_rate: f32,
    pub load_a: f32,
    pub load_b: f32,
    pub load_c: f32,
    pub load_d: f32,
    pub threshold_value: f32,
    pub torque_accum: f32,
    pub torque: f32,
    /// Slot `i` (`SimD870`, `i < 4`): `+0x94 + 0x38 * i` (`slot_a`) and `+0xac + 0x38 * i` (`slot_b`). The names
    /// are ours.
    pub slot_a: [f32; 4],
    pub slot_b: [f32; 4],
    /// The smoothed damper value (`SimE060`, a CReal at `+0x1e4`: dirty `+0x1ec`, value `+0x1f0`).
    pub smoothed: Lane,
    /// The solved damper value (`SimE1F0`, a CReal at `+0x1f4`: dirty `+0x1fc`, value `+0x200`).
    pub solved: Lane,
}

impl EngineState {
    pub fn load<S: Raw>(mem: &S, at: u32) -> Self {
        let f = |off: u32| mem.f32(at + off);
        let u = |off: u32| mem.u32(at + off);
        EngineState {
            crank_angle: f(ENGINE_STATE_CRANK_ANGLE),
            crank_count: u(ENGINE_STATE_CRANK_COUNT),
            crank_count_prev: u(ENGINE_STATE_CRANK_COUNT_PREV),
            misfire_rate: f(0x10),
            misfire_time: f(0x14),
            misfire_count: f(0x18),
            misfire_out: f(0x3c),
            stage: [f(0xb8), f(0xf0), f(0x128), f(0x160)],
            extra_stage: f(0x80),
            compliance_dirty: u(ENGINE_STATE_COMPLIANCE_DIRTY),
            compliance_inverse: f(ENGINE_STATE_COMPLIANCE_INVERSE),
            speed: f(ENGINE_STATE_ENGINE_SPEED),
            abs_value_dirty: u(ENGINE_STATE_ABS_VALUE_DIRTY),
            abs_value: f(ENGINE_STATE_ABS_VALUE),
            scaled_value_dirty: u(ENGINE_STATE_SCALED_VALUE_DIRTY),
            scaled_value: f(ENGINE_STATE_SCALED_VALUE),
            signed_rate: f(0x184),
            load_a: f(0xbc),
            load_b: f(0xf4),
            load_c: f(0x12c),
            load_d: f(0x164),
            threshold_value: f(0x23c),
            torque_accum: f(ENGINE_STATE_TORQUE_ACCUM),
            torque: f(0x270),
            slot_a: std::array::from_fn(|i| f(0x94 + 0x38 * i as u32)),
            slot_b: std::array::from_fn(|i| f(0xac + 0x38 * i as u32)),
            smoothed: Lane::load(mem, at + ENGINE_STATE_SMOOTHED),
            solved: Lane::load(mem, at + 0x1f4),
        }
    }

    /// Writes every field back (the ones a kernel did not change keep their bytes).
    pub fn store<S: Raw>(&self, mem: &mut S, at: u32) {
        // One word writer for the record's fields, as `load`'s reader (the lanes store through their own).
        let state = self;
        let w = |mem: &mut S, off: u32, word: u32| mem.set_u32(at + off, word);
        w(mem, ENGINE_STATE_CRANK_ANGLE, state.crank_angle.to_bits());
        w(mem, ENGINE_STATE_CRANK_COUNT, state.crank_count);
        w(mem, ENGINE_STATE_CRANK_COUNT_PREV, state.crank_count_prev);
        w(mem, 0x10, state.misfire_rate.to_bits());
        w(mem, 0x14, state.misfire_time.to_bits());
        w(mem, 0x18, state.misfire_count.to_bits());
        w(mem, 0x3c, state.misfire_out.to_bits());
        for (off, v) in [0xb8, 0xf0, 0x128, 0x160].into_iter().zip(state.stage) {
            w(mem, off, v.to_bits());
        }
        w(mem, 0x80, state.extra_stage.to_bits());
        w(mem, ENGINE_STATE_COMPLIANCE_DIRTY, state.compliance_dirty);
        w(mem, ENGINE_STATE_COMPLIANCE_INVERSE, state.compliance_inverse.to_bits());
        w(mem, ENGINE_STATE_ENGINE_SPEED, state.speed.to_bits());
        w(mem, ENGINE_STATE_ABS_VALUE_DIRTY, state.abs_value_dirty);
        w(mem, ENGINE_STATE_ABS_VALUE, state.abs_value.to_bits());
        w(mem, ENGINE_STATE_SCALED_VALUE_DIRTY, state.scaled_value_dirty);
        w(mem, ENGINE_STATE_SCALED_VALUE, state.scaled_value.to_bits());
        w(mem, 0x184, state.signed_rate.to_bits());
        w(mem, 0xbc, state.load_a.to_bits());
        w(mem, 0xf4, state.load_b.to_bits());
        w(mem, 0x12c, state.load_c.to_bits());
        w(mem, 0x164, state.load_d.to_bits());
        w(mem, 0x23c, state.threshold_value.to_bits());
        w(mem, ENGINE_STATE_TORQUE_ACCUM, state.torque_accum.to_bits());
        w(mem, 0x270, state.torque.to_bits());
        for i in 0..4 {
            w(mem, 0x94 + 0x38 * i as u32, state.slot_a[i].to_bits());
            w(mem, 0xac + 0x38 * i as u32, state.slot_b[i].to_bits());
        }
        state.smoothed.store(mem, at + ENGINE_STATE_SMOOTHED);
        state.solved.store(mem, at + 0x1f4);
    }
}

/// The engine's option block (`this+0x48`): the damage handler's engine block at `+0x3aac` (rbr-recomp
/// `notes/physics/damage.md` 1a; `reset_engine_damage` resets it, `fuel_air_terms` lowers `first_gate`). `first_gate`
/// (`+0x58`) enables the absolute rpm term (`Sim410`) and is the first stall gate (`SimECF0`), whose second is
/// `second_gate` (`+0x5c`). `stall_terms` (`+0x8`, `+0x18`, `+0x28`, `+0x38`) count in `SimECF0`; `stage_t` (`+0xc`, `+0x1c`, `+0x2c`, `+0x3c`) and `fifth_t` (`+0x70`) are the stage fractions
/// of `SimE9F0`; `rev_gate` (`+0x74`) gates `SimE470`. The meanings beyond the uses are not known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineOptions {
    pub first_gate: f32,
    pub second_gate: f32,
    pub stall_terms: [f32; 4],
    pub stage_t: [f32; 4],
    pub fifth_t: f32,
    pub rev_gate: u32,
    /// Four option words that `SimE660` scales by 400 (`+0x14`, `+0x24`, `+0x34`, `+0x44`); their meaning is not known.
    pub load_terms: [f32; 4],
    /// The roll gate of `SimD870` (`+0x4`): zero returns no pointer. The roll works on the stall terms
    /// (`stall_terms[i]`, the words at `+0x8 + 0x10 * i`).
    pub roll_gate: u32,
}

impl EngineOptions {
    pub fn load<S: Raw>(mem: &S, at: u32) -> Self {
        let f = |off: u32| mem.f32(at + off);
        let u = |off: u32| mem.u32(at + off);
        EngineOptions {
            first_gate: f(0x58),
            second_gate: f(0x5c),
            stall_terms: [f(0x8), f(0x18), f(0x28), f(0x38)],
            stage_t: [f(0xc), f(0x1c), f(0x2c), f(0x3c)],
            fifth_t: f(0x70),
            rev_gate: u(0x74),
            load_terms: [f(0x14), f(0x24), f(0x34), f(0x44)],
            roll_gate: u(0x4),
        }
    }

    /// Writes the words `SimD870` changes (the stall terms); the rest of the block keeps its bytes.
    pub fn store_stall_terms<S: Raw>(&self, mem: &mut S, at: u32) {
        for (i, v) in self.stall_terms.iter().enumerate() {
            mem.set_f32(at + 0x8 + 0x10 * i as u32, *v);
        }
    }
}
