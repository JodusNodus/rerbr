//! The engine's part of the car.

use super::celsius;
use crate::parts::parts;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Engine {
    /// rad/s.
    pub speed: f32,
    /// It runs: the dash's engine lamps and SimHub's ignition.
    pub runs: bool,
    /// 0 to 1.
    pub throttle: f32,
    /// The speed it idles at, and the one under which it does not run (its voice stops), rpm.
    pub idle_rpm: f32,
    pub min_rpm: f32,
    /// How strongly the starter turns it, 0 (not at all) to 1.
    pub starter: f32,
    /// How badly it misfires, 0 to 1, and which of its cylinders fire.
    pub misfire: f32,
    pub cylinders: [bool; 4],
    /// The turbo's shaft speed, rad/s in the 1.02 engine's scale, and the charge's pressure over the air's.
    pub turbo_speed: f32,
    pub boost: f32,
    /// The charge's pressure as the boost gauge reads it, Pa; 0 without a turbo.
    pub boost_pressure: f32,
    /// The flow through the blow-off valve, in the 1.02 engine's units.
    pub blow_off: f32,
    /// The anti-lag burns fuel in the exhaust to keep the turbo turning.
    pub anti_lag: bool,
    /// The steam out of a broken cooler, whole from 1.
    pub steam: f32,
    /// The coolant's temperature in the engine and in the radiator, and the engine's own (our car's is its oil's), K.
    pub coolant: f32,
    pub radiator: f32,
    pub temperature: f32,
    /// NGP's car has none.
    pub oil: Option<Oil>,
    /// What damage leaves of it, 1 whole: under 0.8 lights the engine's lamp.
    pub health: f32,
}

/// The oil as a gauge reads it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Oil {
    /// K.
    pub temperature: f32,
    /// Bar over the air.
    pub pressure: f32,
}

impl Engine {
    /// The water gauge's, °C.
    pub fn water(&self) -> f32 {
        celsius(self.coolant)
    }
}

impl Default for Engine {
    fn default() -> Engine {
        Engine {
            speed: 0.0,
            runs: false,
            throttle: 0.0,
            idle_rpm: 0.0,
            min_rpm: 500.0,
            starter: 0.0,
            misfire: 0.0,
            cylinders: [true; 4],
            turbo_speed: 0.0,
            boost: 0.0,
            boost_pressure: 0.0,
            blow_off: 0.0,
            anti_lag: false,
            steam: 0.0,
            coolant: super::KELVIN,
            radiator: super::KELVIN,
            temperature: super::KELVIN,
            oil: None,
            health: 1.0,
        }
    }
}

parts! {
    Engine {
        speed, runs, throttle, idle_rpm, min_rpm, starter, misfire, cylinders, turbo_speed, boost, boost_pressure, blow_off,
        anti_lag, steam, coolant, radiator, temperature, oil, health,
    }
    Oil { temperature, pressure }
}
