//! The dash record (`DSH1`) a live stepping process writes with each frame (`rbr_recording::live`): what the game's HUD
//! takes from the car besides HUD2 (`rbr_render::hud`). The HUD's `CSigCarSensorData` receiver (`0x573cc0`) copies the
//! warning-lamp values from the payload `CCar::Sample9800` (`0x4e9800`) packs; the HUD's `+0x20` is the car's distance
//! along the driveline; its `CSigCarStandStill` (`0x5735b0`) and `CSigCarProblem` (`0x573740`) receivers pick the
//! message. Payload, little-endian:
//!
//! ```text
//! f32 distance    the car's driveline distance, m (E12_SampleX of CCar +0x17c; NaN: off the driveline)
//! f32 start       the start key's distance, m (NaN: none)
//! f32 finish      the finish key's distance, m (NaN: none)
//! f32 water       sensor p[5]: the water temperature, degrees C (CEngine::SimE970)
//! f32 brakes      sensor p[11]: the E39 block's count (CCar +0x620, +0x80)
//! f32 engine      sensor p[10]: the engine's option block +0x58 (CEngine::Get48_58; 0 without the block)
//! f32 battery     sensor p[12]: the E39 block's scale (+0x8c) times 12, V
//! f32 boost       sensor p[3]: CEngine::SimEE60, the turbo pressure, Pa (0 without a turbo)
//! u32 flags       bit 0: the engine runs (sensor p[14], CEngine::SimE980); bit 1: a CSigCarStandStill this step;
//!                 bit 2: a CSigCarProblem this step; bit 3: the car goes the wrong way (the HUD's M579590 test,
//!                 `rbr_gameplay::driveline::wrong_way`); bits 8-15: the rally false starts for the warning banner
//!                 (HUD +0x148, `AssistSettings::false_start_warning`; 0 none)
//! u32 still[2]    the last CSigCarStandStill payload of the step: its count and its kind (0 when none)
//! u32 problem     the last CSigCarProblem payload's first word (0 when none)
//! u32 splits      the split keys' count, then their distances (f32 each)
//! u32 callouts    the PCN1 record's callout count, then each callout's key distance (f32), in PCN1's order
//! optional, the tail (a reader takes its absence as no start clock and no stack):
//! f32 clock       the start clock's time of day, s after midnight (`rbr_gameplay::weather::start_clock`; NaN: none)
//! u32 stack       the pace stack's key count (`rbr_gameplay::markers::pace_stack`), then for each: u32 tag,
//!                 u32 word1, f32 distance, f32 x, y, z (the key's driveline point, physics frame; NaN: none)
//! optional after the tail (a reader takes its absence as a car that has no oil values, NGP's):
//! f32 oil         the oil's temperature, degrees C
//! f32 pressure    the oil's pressure, bar over the air
//! ```
//!
//! Ours: the game's HUD reads the signals, not a record.

use crate::live::{flags, put, put_floats, Fields, Record};
use crate::splits::{option, value};

/// The flag bits.
const ENGINE_RUNS: u32 = 1;
const STILL: u32 = 2;
const PROBLEM: u32 = 4;
const WRONG_WAY: u32 = 8;
const FALSE_STARTS_SHIFT: u32 = 8;

/// One dash record.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dash {
    pub distance: Option<f32>,
    pub start: Option<f32>,
    pub finish: Option<f32>,
    pub water: f32,
    pub brakes: f32,
    pub engine: f32,
    pub battery: f32,
    pub boost: f32,
    pub engine_runs: bool,
    /// The step's `CSigCarStandStill` payload: its count and its kind.
    pub still: Option<[u32; 2]>,
    /// The step's `CSigCarProblem` kind.
    pub problem: Option<u32>,
    pub splits: Vec<f32>,
    /// The key distance of each of the step's pace-note callouts, in PCN1's order.
    pub callouts: Vec<f32>,
    /// The car goes the wrong way (the HUD's test, before its 2 s wait).
    pub wrong_way: bool,
    /// The rally false starts the warning banner names (0 none).
    pub false_starts: u8,
    /// The start clock's time of day, s after midnight.
    pub clock: Option<f32>,
    /// The pace stack's keys: the symbol key behind the car, when there is one, then the next ones.
    pub stack: Vec<StackKey>,
    pub oil: Option<Oil>,
}

/// The engine oil as a gauge reads it; NGP's car has none.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Oil {
    /// Degrees C.
    pub temperature: f32,
    /// Bar over the air.
    pub pressure: f32,
}

/// A key of the pace stack.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StackKey {
    pub tag: u32,
    pub word1: u32,
    pub distance: f32,
    /// The key's point on the driveline, physics frame (z up).
    pub position: Option<[f32; 3]>,
}

impl Record for Dash {
    const TAG: [u8; 4] = *b"DSH1";

    fn write(&self, out: &mut Vec<u8>) {
        put_floats(out, [value(self.distance), value(self.start), value(self.finish)]);
        put_floats(out, [self.water, self.brakes, self.engine, self.battery, self.boost]);
        let flags = flags([
            (self.engine_runs, ENGINE_RUNS),
            (self.still.is_some(), STILL),
            (self.problem.is_some(), PROBLEM),
            (self.wrong_way, WRONG_WAY),
        ]);
        let still = self.still.unwrap_or_default();
        let flags = flags | u32::from(self.false_starts) << FALSE_STARTS_SHIFT;
        put(out, [flags, still[0], still[1], self.problem.unwrap_or(0)]);
        for list in [&self.splits, &self.callouts] {
            put(out, [list.len() as u32]);
            put_floats(out, list.iter().copied());
        }
        if self.clock.is_some() || !self.stack.is_empty() || self.oil.is_some() {
            put(out, [value(self.clock).to_bits(), self.stack.len() as u32]);
            for key in &self.stack {
                put(out, [key.tag, key.word1, key.distance.to_bits()]);
                put_floats(out, key.position.unwrap_or([f32::NAN; 3]));
            }
        }
        if let Some(oil) = self.oil {
            put_floats(out, [oil.temperature, oil.pressure]);
        }
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        let [distance, start, finish] = payload.f32s()?.map(option);
        let [water, brakes, engine, battery, boost] = payload.f32s()?;
        let [flags, count, kind, problem] = payload.u32s()?;
        let mut dash = Dash {
            distance,
            start,
            finish,
            water,
            brakes,
            engine,
            battery,
            boost,
            engine_runs: flags & ENGINE_RUNS != 0,
            still: (flags & STILL != 0).then_some([count, kind]),
            problem: (flags & PROBLEM != 0).then_some(problem),
            splits: payload.list(Fields::f32)?,
            callouts: payload.list(Fields::f32)?,
            wrong_way: flags & WRONG_WAY != 0,
            false_starts: (flags >> FALSE_STARTS_SHIFT) as u8,
            ..Dash::default()
        };
        if !payload.is_empty() {
            dash.clock = option(payload.f32()?);
            dash.stack = payload.list(|key| {
                let ([tag, word1], distance, at) = (key.u32s()?, key.f32()?, key.f32s::<3>()?);
                Some(StackKey { tag, word1, distance, position: (!at[0].is_nan()).then_some(at) })
            })?;
        }
        if !payload.is_empty() {
            let [temperature, pressure] = payload.f32s()?;
            dash.oil = Some(Oil { temperature, pressure });
        }
        Some(dash)
    }
}

/// The dash's inputs (DSH1) after the step: the driveline parameter, the
/// car's motion for the wrong-way test, the water, brake, engine, battery,
/// boost and running words, and the oil's where the physics has it.
pub struct DashState {
    pub parameter: f32,
    pub motion: crate::pose::CarMotion,
    pub water: f32,
    pub brakes: u32,
    pub engine: f32,
    pub battery: f32,
    pub boost: f32,
    pub engine_runs: bool,
    pub oil: Option<Oil>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{from_payload, tests::round_trip};

    #[test]
    fn a_record_round_trips() {
        let dash = Dash {
            distance: Some(1234.5),
            start: Some(20.0),
            finish: None,
            water: 86.8,
            brakes: 1.0,
            engine: 1.0,
            battery: 12.0,
            boost: 150_000.0,
            engine_runs: true,
            still: Some([6, 3]),
            problem: None,
            splits: vec![3000.0, 6000.0],
            callouts: vec![1300.0],
            wrong_way: true,
            false_starts: 2,
            clock: None,
            stack: Vec::new(),
            oil: None,
        };
        let head = 4 * 12;
        assert_eq!(round_trip(&dash).len(), head + 4 + 8 + 4 + 4);
        let key = StackKey { tag: 3, word1: 0, distance: 1400.0, position: Some([1.0, 2.0, 3.0]) };
        let tailed =
            Dash { clock: Some(29_700.0), stack: vec![key, StackKey { position: None, ..key }], ..dash.clone() };
        assert_eq!(round_trip(&tailed).len(), head + 4 + 8 + 4 + 4 + 8 + 2 * 24);
        // The oil after the tail: eight bytes more, with the stack or with no clock and no stack at all.
        let oil = Some(Oil { temperature: 96.5, pressure: 4.7 });
        for (oiled, tail) in [(Dash { oil, ..tailed }, 8 + 2 * 24), (Dash { oil, ..dash }, 8)] {
            let bytes = round_trip(&oiled);
            assert_eq!(bytes.len(), head + 4 + 8 + 4 + 4 + tail + 8);
            assert!(from_payload::<Dash>(&bytes[..bytes.len() - 4]).is_err());
            assert_eq!(from_payload(&bytes[..bytes.len() - 8]), Ok(Dash { oil: None, ..oiled }));
        }
        let empty = round_trip(&Dash::default());
        assert_eq!(from_payload::<Dash>(&empty).unwrap().distance, None);
    }
}
