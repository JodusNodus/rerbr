//! The engine's definition (`CEngine::CDef`, the engine's `+4`) as a step reads it, held read only with the step's
//! definitions (`store::defs`): [`EngineDefinition`], every word the engine's ports read but the exhaust table's, at
//! their offsets, which the engine's view (`EngineView::with_defs`) serves at their addresses. The ports read the
//! scalars as named records ([`TurboDef`], [`InletDef`], [`HeatDef`] and the single words) and the tables at the
//! offsets named here. A word's name is its NGP tweak key (`data/ngp-lsp-keys.md`: a key's member is a `CReal` whose
//! value is at member + 0xc) where it has one, else named by use.
//!
//! Held with the words: the exhaust table (256 rows of eight words from `+0x1fc`, lifted once at the boot's
//! capture) and the turbo's two blend tables (the heap blocks behind `+0xa0` and `+0xa8`, lifted with them).
//!
//! The step's engine entries take this definition and read their words and tables from it; the free `turbo`
//! remains for the unheld readers (the dash's boost gauge on an unheld image).

use std::ops::Range;

use super::tables::{BlendKnot, CurveKnot};
use crate::engine_driveline::sim::BlendRec;
use crate::mem::Mem;
use crate::spring_damper::{ClampParameters, HeatCapacity};
use crate::store::Raw;

/// The bytes of the definition the ports read: from the turbo's inertia (`+0x18`) to the friction threshold's end.
pub const ENGINE_DEF_BYTES: Range<u32> = 0x18..0x2870;

/// The knots of a curve.
pub const CURVE_KNOTS: usize = 16;
/// The bytes between two knots of a curve (a `CRealPair`: the key's `CReal` value at +0xc, the value's at +0x1c).
const KNOT_STRIDE: u32 = 0x20;
/// The bytes between two cylinders' words (the phase and the oil gallery's three).
const CYLINDER_STRIDE: u32 = 0x40;

// The turbo's: `TurboInertia_NGP`, the blow-off's `TurboMinBlowOffPressure_NGP`, `TurboMaxBlowOffPressure_NGP` and
// `TurboBlowOffCoefficient_NGP`, `TurboWasteGateCoefficient_NGP`, the two blend tables' counts and record pointers
// (named by use), `TurboLinearFrictionFactor_NGP`, `TurboSquareFrictionFactor_NGP`, `TurboMaxOilFlowPressure_NGP` and
// `TurboMinOilFlowPressure_NGP` (`EngineDef`'s fifth stage).
const TURBO_INERTIA: u32 = 0x18;
const MIN_BLOW_OFF_PRESSURE: u32 = 0x48;
const MAX_BLOW_OFF_PRESSURE: u32 = 0x58;
const BLOW_OFF_COEFFICIENT: u32 = 0x68;
const WASTE_GATE_COEFFICIENT: u32 = 0x98;
pub const BOOST_TABLE: u32 = 0x9c;
pub const BAND_TABLE: u32 = 0xa4;
const LINEAR_FRICTION: u32 = 0xb8;
const SQUARE_FRICTION: u32 = 0xc8;
const OIL_FLOW_PRESSURES: u32 = 0xd8;
/// Per cylinder (`CYLINDER_STRIDE` apart): its crank phase in crank ticks (named by use; 0, 0x40, 0x80, 0xc0 at
/// construction) and its oil gallery's `MaxOilGalleryFlowPressure_xx_NGP`, `MinOilGalleryFlowPressure_xx_NGP` and
/// `MinOilFlowRatePercentage_xx_NGP` (`EngineDef`'s stages, `LoadDef`'s denominators).
const CYLINDER_PHASE: u32 = 0x108;
const CYLINDERS: u32 = 4;
/// The exhaust table's first row (`SimEC40`'s rows, eight words 0x20 bytes apart), on the image.
pub const EXHAUST_ROWS: u32 = 0x1fc;
// The torque curve's scales and coefficients (`SimED70`, `EngineDef`; names not known).
const TORQUE_SCALES: u32 = 0x21dc;
const TORQUE_B: u32 = 0x21fc;
const TORQUE_A: u32 = 0x2214;
const TORQUE_C: u32 = 0x222c;
// The volumetric efficiency over the engine speed (`VE00..VE15`; NGP's `Tq_xx_RPM_NGP` and `Tq_xx_NGP`) and the
// turbine's back pressure over it (`TurboTurbineBackPressure_xx_AV_NGP` and `_xx_NGP`).
pub const VE_CURVE: u32 = 0x2244;
pub const BACK_PRESSURE_CURVE: u32 = 0x2444;
// `CylinderVolume_NGP`, the intake flow table (named by use), the cylinder count (named by use),
// `InletPipeAirFlowCoefficient_NGP`, `InletPipeArea_NGP`, `Turbo` (`EngineType_NGP`, whose bit 0 NGP's car init
// leaves), `IdleSpeedThrottle_NGP`, `TurboHosingDamageLossCoefficient_NGP`.
const CYLINDER_VOLUME: u32 = 0x2650;
pub const FLOW_TABLE: u32 = 0x2654;
pub const FLOW_TABLE_LEN: usize = 17;
const CYLINDER_COUNT: u32 = 0x2698;
const INLET_FLOW_COEFFICIENT: u32 = 0x26b8;
const INLET_AREA: u32 = 0x26d8;
const TURBO: u32 = 0x26f8;
const IDLE_SPEED_THROTTLE: u32 = 0x2708;
const HOSING_LOSS: u32 = 0x2718;
// The cooling's: the engine's heat capacity (mass, specific heat; NGP's car init copies `EngineMass_NGP` into the
// mass), `EngineHeatTransferCoefficient_NGP`, `EngineCoolantDuctArea_NGP`, the coolant's heat block (the heat scale
// word and the clamp parameters), `EngineCoolantHeatStateMassUpperBound_NGP`, `ThermostatOpeningTemperature_NGP`,
// `WaterPumpMassFlowRate_NGP`, the radiator's `RadiatorCoolantHeatStateMassUpperBound_NGP`,
// `RadiatorCoolantMassLowerBound_NGP`, `RadiatorCoolantMassUpperBound_NGP`, `RadiatorArea_NGP`,
// `BaseAirCooling_NGP`, `VelocityAirCooling_NGP`, and the axis the airflow is taken along (named by use).
pub const ENGINE_HEAT_CAPACITY: u32 = 0x271c;
const HEAT_TRANSFER: u32 = 0x2734;
const COOLANT_DUCT_AREA: u32 = 0x2744;
pub const COOLANT_HEAT: u32 = 0x2748;
const COOLANT_MASS_MAX: u32 = 0x2764;
const THERMOSTAT_OPENING: u32 = 0x2774;
const WATER_PUMP_FLOW: u32 = 0x2784;
const RADIATOR_HEAT_MASS_MAX: u32 = 0x279c;
const RADIATOR_MASS_MIN: u32 = 0x27ac;
const RADIATOR_MASS_MAX: u32 = 0x27bc;
const RADIATOR_AREA: u32 = 0x27cc;
const BASE_AIR_COOLING: u32 = 0x27dc;
const VELOCITY_AIR_COOLING: u32 = 0x27ec;
const AIRFLOW_AXIS: u32 = 0x2800;
// The oil's `OilCapacity_NGP` and `OilPumpOutput_NGP` (`EngineDef`'s abs scale), `TorqueCut_NGP` (NGP's engine
// wrapper's scale in the shift cooldown), the friction's `CylinderOilFrictionTorqueCoefficient_NGP`,
// `HighTemperatureFrictionLossTorqueCoefficient_NGP` and `FrictionLossTemperatureThreshold_NGP` (`LoadDef`'s).
const OIL_CAPACITY: u32 = 0x281c;
const OIL_PUMP_OUTPUT: u32 = 0x282c;
const TORQUE_CUT: u32 = 0x283c;
const FRICTION: u32 = 0x284c;

/// The held words' runs: offset and length in words, the curves' knots and the cylinders' words added by [`offsets`].
const RUNS: &[(u32, u32)] = &[
    (TURBO_INERTIA, 1),
    (MIN_BLOW_OFF_PRESSURE, 1),
    (MAX_BLOW_OFF_PRESSURE, 1),
    (BLOW_OFF_COEFFICIENT, 1),
    (WASTE_GATE_COEFFICIENT, 1),
    (BOOST_TABLE, 2),
    (BAND_TABLE, 2),
    (LINEAR_FRICTION, 1),
    (SQUARE_FRICTION, 1),
    (OIL_FLOW_PRESSURES, 1),
    (OIL_FLOW_PRESSURES + 0x10, 1),
    (TORQUE_SCALES, 3),
    (TORQUE_B, 3),
    (TORQUE_A, 3),
    (TORQUE_C, 3),
    (CYLINDER_VOLUME, 1),
    (FLOW_TABLE, FLOW_TABLE_LEN as u32),
    (CYLINDER_COUNT, 1),
    (INLET_FLOW_COEFFICIENT, 1),
    (INLET_AREA, 1),
    (TURBO, 1),
    (IDLE_SPEED_THROTTLE, 1),
    (HOSING_LOSS, 1),
    (ENGINE_HEAT_CAPACITY, 2),
    (HEAT_TRANSFER, 1),
    (COOLANT_DUCT_AREA, 1),
    (COOLANT_HEAT, 4),
    (COOLANT_MASS_MAX, 1),
    (THERMOSTAT_OPENING, 1),
    (WATER_PUMP_FLOW, 1),
    (RADIATOR_HEAT_MASS_MAX, 1),
    (RADIATOR_MASS_MIN, 1),
    (RADIATOR_MASS_MAX, 1),
    (RADIATOR_AREA, 1),
    (BASE_AIR_COOLING, 1),
    (VELOCITY_AIR_COOLING, 1),
    (AIRFLOW_AXIS, 3),
    (OIL_CAPACITY, 1),
    (OIL_PUMP_OUTPUT, 1),
    (TORQUE_CUT, 1),
    (FRICTION, 1),
    (FRICTION + 0x10, 1),
    (FRICTION + 0x20, 1),
];

/// The words of the definition's span ([`ENGINE_DEF_BYTES`] from 0).
const SPAN_WORDS: usize = (ENGINE_DEF_BYTES.end / 4) as usize;
/// The count of the held words.
const HELD: usize = offsets().1;
/// Each held word's offset, in slot order.
const OFFSETS: [u32; HELD] = {
    let (all, n) = offsets();
    let mut out = [0; HELD];
    let mut k = 0;
    while k < n {
        out[k] = all[k];
        k += 1;
    }
    out
};
/// Each word's slot in the held words, by offset / 4 (`u16::MAX`: not held).
const SLOTS: [u16; SPAN_WORDS] = {
    let mut slots = [u16::MAX; SPAN_WORDS];
    let mut k = 0;
    while k < HELD {
        let w = (OFFSETS[k] / 4) as usize;
        assert!(slots[w] == u16::MAX, "a word held twice");
        slots[w] = k as u16;
        k += 1;
    }
    slots
};

/// The held words' offsets (the runs, the cylinders' words, the curves' knots) and their count.
const fn offsets() -> ([u32; SPAN_WORDS], usize) {
    let mut out = [0; SPAN_WORDS];
    let mut n = 0;
    let mut r = 0;
    while r < RUNS.len() {
        let (at, len) = RUNS[r];
        let mut k = 0;
        while k < len {
            out[n] = at + 4 * k;
            n += 1;
            k += 1;
        }
        r += 1;
    }
    let mut c = 0;
    while c < CYLINDERS {
        let mut k = 0;
        while k < 4 {
            out[n] = CYLINDER_PHASE + CYLINDER_STRIDE * c + 0x10 * k;
            n += 1;
            k += 1;
        }
        c += 1;
    }
    let curves = [VE_CURVE, BACK_PRESSURE_CURVE];
    let mut v = 0;
    while v < curves.len() {
        let mut k = 0;
        while k < CURVE_KNOTS as u32 {
            out[n] = curves[v] + KNOT_STRIDE * k + 0xc;
            out[n + 1] = curves[v] + KNOT_STRIDE * k + 0x1c;
            n += 2;
            k += 1;
        }
        v += 1;
    }
    (out, n)
}

/// The number of rows of the exhaust table.
pub const EXHAUST_ROWS_COUNT: usize = 256;

/// The words of an engine's definition a step reads, as the image held them at the boot's capture: one per held
/// offset, the exhaust table's rows and the turbo's two blend tables decoded.
#[derive(Clone, PartialEq)]
pub struct EngineDefinition {
    words: [u32; HELD],
    exhaust: Box<[[f32; 8]; EXHAUST_ROWS_COUNT]>,
    boost_table: Vec<BlendKnot>,
    band_table: Vec<BlendKnot>,
}

impl std::fmt::Debug for EngineDefinition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "EngineDefinition({HELD} words)")
    }
}

impl EngineDefinition {
    /// The definition at `def`, from the image (the boot's capture: the words, the exhaust rows and the turbo's
    /// blend tables behind their counts and record pointers).
    pub fn lift(mem: &Mem, def: u32) -> Self {
        let blend = |at: u32| -> Vec<BlendKnot> {
            let (Some(count), Some(records)) = (mem.try_read(at, 4), mem.try_read(at + 4, 4)) else {
                return Vec::new();
            };
            let count = u32::from_le_bytes(count.try_into().expect("a word"));
            let records_at = u32::from_le_bytes(records.try_into().expect("a word"));
            if count == 0 || count > 4096 || records_at == 0 || mem.try_read(records_at, count as usize * 0xC).is_none()
            {
                return Vec::new();
            }
            (0..count)
                .map(|k| {
                    let row = records_at + 0xC * k;
                    let n = mem.u32(row + 4) as usize;
                    let base = mem.u32(row + 8);
                    let records = (n <= 4096 && base != 0 && mem.try_read(base, n * 0xC).is_some())
                        .then(|| {
                            (0..n as u32)
                                .map(|j| BlendRec {
                                    key: mem.f32(base + 0xC * j),
                                    y1: mem.f32(base + 0xC * j + 4),
                                    y2: mem.f32(base + 0xC * j + 8),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    BlendKnot { key: mem.f32(row), records }
                })
                .collect()
        };
        EngineDefinition {
            words: OFFSETS.map(|off| mem.u32(def + off)),
            exhaust: Box::new(std::array::from_fn(|i| mem.f32s(def + EXHAUST_ROWS + 0x20 * i as u32))),
            boost_table: blend(def + BOOST_TABLE),
            band_table: blend(def + BAND_TABLE),
        }
    }

    /// The held word at `offset` from the definition's start: an error where none is held.
    #[inline]
    fn held(&self, offset: u32) -> u32 {
        self.word(offset).unwrap_or_else(|| panic!("engine def +{offset:#x} is not held"))
    }

    fn held_f32(&self, offset: u32) -> f32 {
        f32::from_bits(self.held(offset))
    }

    /// Whether the engine is turbocharged.
    pub fn turbo(&self) -> bool {
        self.held(TURBO) != 0
    }

    /// The count of the cylinders.
    pub fn cylinder_count(&self) -> u32 {
        self.held(CYLINDER_COUNT)
    }

    /// Cylinder `k`'s crank phase (a `k` past the held cylinders panics, as an unheld word would).
    pub fn cylinder_phase(&self, k: u32) -> u32 {
        self.held(CYLINDER_PHASE + CYLINDER_STRIDE * k)
    }

    /// The pedal's floor in the cosine response.
    pub fn idle_speed_throttle(&self) -> f32 {
        self.held_f32(IDLE_SPEED_THROTTLE)
    }

    /// The oil capacity.
    pub fn oil_capacity(&self) -> f32 {
        self.held_f32(OIL_CAPACITY)
    }

    /// NGP's torque cut during the shift cooldown.
    pub fn torque_cut(&self) -> f32 {
        self.held_f32(TORQUE_CUT)
    }

    /// Row `i` of the exhaust table (the crank's keys, 0..256).
    pub fn exhaust_row(&self, i: u32) -> [f32; 8] {
        self.exhaust[i as usize]
    }

    /// The `CURVE_KNOTS` knots of the curve at `base` (a definition offset: [`VE_CURVE`], [`BACK_PRESSURE_CURVE`]).
    pub fn curve_knots(&self, base: u32) -> Vec<CurveKnot> {
        (0..CURVE_KNOTS as u32)
            .map(|k| CurveKnot {
                key: self.held_f32(base + 0x20 * k + 0x0c),
                value: self.held_f32(base + 0x20 * k + 0x1c),
            })
            .collect()
    }

    /// The intake flow table's floats.
    pub fn flow_table(&self) -> Vec<f32> {
        (0..FLOW_TABLE_LEN as u32).map(|k| self.held_f32(FLOW_TABLE + 4 * k)).collect()
    }

    /// The turbo's first blend table (the boost table at [`BOOST_TABLE`]).
    pub fn boost_table(&self) -> &[BlendKnot] {
        &self.boost_table
    }

    /// The turbo's second blend table (the band table at [`BAND_TABLE`]).
    pub fn band_table(&self) -> &[BlendKnot] {
        &self.band_table
    }

    /// The turbo's words the turbo step reads.
    pub fn turbo_def(&self) -> TurboDef {
        let f = |off: u32| self.held_f32(off);
        TurboDef {
            inertia: f(TURBO_INERTIA),
            min_blow_off_pressure: f(MIN_BLOW_OFF_PRESSURE),
            max_blow_off_pressure: f(MAX_BLOW_OFF_PRESSURE),
            blow_off_coefficient: f(BLOW_OFF_COEFFICIENT),
            waste_gate_coefficient: f(WASTE_GATE_COEFFICIENT),
            linear_friction: f(LINEAR_FRICTION),
            square_friction: f(SQUARE_FRICTION),
            hosing_loss: f(HOSING_LOSS),
        }
    }

    /// The inlet's words the intake reset reads.
    pub fn inlet_def(&self) -> InletDef {
        InletDef {
            turbo: self.turbo(),
            cylinder_volume: self.held_f32(CYLINDER_VOLUME),
            inlet_flow_coefficient: self.held_f32(INLET_FLOW_COEFFICIENT),
            inlet_area: self.held_f32(INLET_AREA),
        }
    }

    /// The cooling's words the heat and overheat steps read, with the heat capacity pair, the coolant heat
    /// scale word and the clamp parameters (`COOLANT_HEAT`'s four words).
    pub fn heat_def(&self) -> HeatDef {
        let f = |off: u32| self.held_f32(off);
        HeatDef {
            heat_transfer: f(HEAT_TRANSFER),
            coolant_duct_area: f(COOLANT_DUCT_AREA),
            coolant_mass_max: f(COOLANT_MASS_MAX),
            thermostat_opening: f(THERMOSTAT_OPENING),
            water_pump_flow: f(WATER_PUMP_FLOW),
            radiator_heat_mass_max: f(RADIATOR_HEAT_MASS_MAX),
            radiator_mass_min: f(RADIATOR_MASS_MIN),
            radiator_mass_max: f(RADIATOR_MASS_MAX),
            radiator_area: f(RADIATOR_AREA),
            base_air_cooling: f(BASE_AIR_COOLING),
            velocity_air_cooling: f(VELOCITY_AIR_COOLING),
            airflow_axis: [f(AIRFLOW_AXIS + 4), f(AIRFLOW_AXIS + 8), f(AIRFLOW_AXIS)],
            capacity: HeatCapacity { mass: f(ENGINE_HEAT_CAPACITY), specific_heat: f(ENGINE_HEAT_CAPACITY + 4) },
            coolant_heat_scale: f(COOLANT_HEAT),
            clamp_parameters: ClampParameters {
                transfer_scale: f(COOLANT_HEAT),
                transfer_divisor: f(COOLANT_HEAT + 4),
                reserved: f(COOLANT_HEAT + 8),
                maximum_value: f(COOLANT_HEAT + 12),
            },
        }
    }

    /// The definition's fields `SimE660` reads (the load denominators and the threshold term).
    pub fn load_def(&self) -> crate::engine_driveline::layout::engine_objects::LoadDef {
        let f = |off: u32| self.held_f32(off);
        crate::engine_driveline::layout::engine_objects::LoadDef {
            load_den: [f(0x138), f(0x178), f(0x1b8), f(0x1f8)],
            load_span: f(0x284c),
            threshold_slope: f(0x285c),
            threshold: f(0x286c),
        }
    }

    /// The definition's fields the torque, abs-rpm and compliance kernels read.
    pub fn engine_def(&self) -> crate::engine_driveline::layout::engine_objects::EngineDef {
        let f = |off: u32| self.held_f32(off);
        crate::engine_driveline::layout::engine_objects::EngineDef {
            abs_scale: f(OIL_PUMP_OUTPUT),
            stage_low: [f(0x118), f(0x158), f(0x198), f(0x1d8)],
            stage_high: [f(0x128), f(0x168), f(0x1a8), f(0x1e8)],
            extra_stage_low: f(0xd8),
            extra_stage_high: f(0xe8),
            enable: self.held(0x26f8),
            torque_a: [f(0x2214), f(0x2218), f(0x221c)],
            torque_a_scale: f(0x21e0),
            torque_b: [f(0x21fc), f(0x2200), f(0x2204)],
            torque_b_scale: f(0x21dc),
            torque_c: [f(0x222c), f(0x2230), f(0x2234)],
            torque_c_scale: f(0x21e4),
        }
    }

    /// The word at `offset` from the definition's start (aligned), where it holds it.
    #[inline(always)]
    pub fn word(&self, offset: u32) -> Option<u32> {
        let slot = *SLOTS.get((offset / 4) as usize)?;
        self.words.get(usize::from(slot)).copied()
    }

    /// Every held word against the image's at `def`: the bytes compared, or the first that differs.
    pub fn differential(&self, mem: &Mem, def: u32) -> Result<usize, String> {
        for (&off, &word) in OFFSETS.iter().zip(&self.words) {
            if word != mem.u32(def + off) {
                return Err(format!("engine def at {def:#010x}: +{off:#x} differs from the image's"));
            }
        }
        Ok(4 * HELD)
    }
}

/// Whether the engine of the definition at `def` is turbocharged.
pub fn turbo<S: Raw>(mem: &S, def: u32) -> bool {
    mem.u32(def + TURBO) != 0
}

/// The turbo's words the turbo step reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TurboDef {
    pub inertia: f32,
    pub min_blow_off_pressure: f32,
    pub max_blow_off_pressure: f32,
    pub blow_off_coefficient: f32,
    pub waste_gate_coefficient: f32,
    pub linear_friction: f32,
    pub square_friction: f32,
    pub hosing_loss: f32,
}

/// The inlet's words the intake reset reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InletDef {
    pub turbo: bool,
    pub cylinder_volume: f32,
    pub inlet_flow_coefficient: f32,
    pub inlet_area: f32,
}

/// The cooling's words the heat and overheat steps read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeatDef {
    pub heat_transfer: f32,
    pub coolant_duct_area: f32,
    pub coolant_mass_max: f32,
    /// K.
    pub thermostat_opening: f32,
    pub water_pump_flow: f32,
    pub radiator_heat_mass_max: f32,
    pub radiator_mass_min: f32,
    pub radiator_mass_max: f32,
    pub radiator_area: f32,
    pub base_air_cooling: f32,
    pub velocity_air_cooling: f32,
    /// The axis's words in the order the airflow term takes them (`+0x2804`, `+0x2808`, `+0x2800`).
    pub airflow_axis: [f32; 3],
    /// The engine heat capacity pair (`ENGINE_HEAT_CAPACITY`).
    pub capacity: HeatCapacity,
    /// The coolant heat block's scale word (`COOLANT_HEAT`).
    pub coolant_heat_scale: f32,
    /// The coolant heat block's clamp parameters (`COOLANT_HEAT`'s four words).
    pub clamp_parameters: ClampParameters,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_held_words_are_the_images_and_nothing_else() {
        let mut mem = Mem::new();
        let def = 0x4000;
        let bytes: Vec<u8> = (0..0x2880u32).map(|k| (k as u8).wrapping_mul(31) ^ 0x5a).collect();
        mem.map(def, &bytes);
        let held = EngineDefinition::lift(&mem, def);
        let mut count = 0;
        for off in (0..0x2880).step_by(4) {
            if let Some(word) = held.word(off) {
                assert!(ENGINE_DEF_BYTES.contains(&off), "+{off:#x}");
                assert_eq!(word, mem.u32(def + off), "+{off:#x}");
                count += 1;
            }
        }
        assert_eq!(count, HELD);
        assert_eq!(held.differential(&mem, def), Ok(4 * HELD));
        // A curve holds its knots' key and value, not their headers; the exhaust rows are held as rows, not words.
        assert_eq!(held.exhaust_row(3), mem.f32s(def + EXHAUST_ROWS + 0x60));
        assert!(held.word(VE_CURVE + 0xc).is_some() && held.word(BACK_PRESSURE_CURVE + 0x1fc).is_some());
        assert_eq!(held.word(VE_CURVE + 0x10), None);
        assert_eq!(held.word(EXHAUST_ROWS + 0x20 * 7), None);
        assert!(held.word(TURBO).is_some() && held.word(FRICTION + 0x20).is_some());
        mem.set_u32(def + TURBO, 1);
        assert!(held.differential(&mem, def).is_err());
    }
}
