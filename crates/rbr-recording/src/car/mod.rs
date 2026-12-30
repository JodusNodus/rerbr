//! The car after a frame ([`CarState`], `CAR1`): the one description of it that everything outside the physics reads.
//! Each physics fills it in one place, the physical car from its own state (`rbr-standalone` `physics/physical/state.rs`),
//! NGP's from its memory's words (`rbr_physics::step::read::car_record`); the picture, the HUD, the dials, the wheel's
//! lights, the H-shifter, the sound, SimHub and the UDP telemetry only read it, and never know which car it was. A new
//! value is a field here and a line in each physics.
//!
//! Units are SI: m, s, rad, N, Pa, K ([`celsius`] for a gauge). Wheels are front left, front right, rear left, rear right.
//! What is not the car has its own records: the race's clock ([`crate::race`]), the course ([`crate::course`]), what
//! happened in the frame ([`crate::signals`], [`crate::particles`]), the force on the wheel ([`crate::ffb`]).

mod body;
mod driveline;
mod engine;
mod wheel;

pub use body::{Assist, Body, Motion};
pub use driveline::{Driveline, Gears, Ratios, ShiftPoints, GEARS, SHIFT_GEARS};
pub use engine::{Engine, Oil};
pub use wheel::{Brake, Contact, Sector, Strut, Tyre, TyreMax, Wheel, SECTORS};

use crate::damage::ZONES;
use crate::parts::{part_record, parts, Part};
use crate::WHEELS;

/// 0 °C, K.
pub const KELVIN: f32 = 273.15;
/// The battery's voltage over the sensor's scale (`CarSensorData` +0x30 is the scale times 12, 0x7316bc).
pub const BATTERY_SCALE: f32 = 12.0;

/// °C of a temperature in K.
pub fn celsius(kelvin: f32) -> f32 {
    kelvin - KELVIN
}

/// The default is a healthy car standing in the air, its engine off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarState {
    /// The car's speed, m/s.
    pub speed: f32,
    pub body: Body,
    pub motion: Motion,
    pub engine: Engine,
    pub driveline: Driveline,
    pub wheels: [Wheel; WHEELS],
    /// How far the driver brakes and pulls the handbrake, 0 to 1.
    pub brake: f32,
    pub handbrake: f32,
    pub brakes: Brakes,
    /// The electrical system's voltage, V.
    pub battery: f32,
    /// How far its bodywork's worst part is gone, 0 whole to 1 lost.
    pub bodywork: f32,
    /// The dents of the damage's zones, 0 to 1, which the drawn body bends by.
    pub dents: [f32; ZONES],
    /// What the engine is doing at the start line, independent of the race clock.
    pub launch: Launch,
}

/// Launch control as reported by the engine. Active means the launch limiter is selected, even between cuts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Launch {
    /// NGP and older records do not report the control unit’s state.
    #[default]
    Unreported,
    Off,
    Armed,
    Active,
}

// Optional last word of CAR1. NGP and older records end at the dents.
impl Part for Launch {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Unreported => (),
            Self::Off => 0u32.put(out),
            Self::Armed => 1u32.put(out),
            Self::Active => 2u32.put(out),
        }
    }

    fn take(from: &mut crate::live::Fields) -> Option<Self> {
        if from.is_empty() {
            return Some(Self::Unreported);
        }
        match from.u32()? {
            0 => Some(Self::Off),
            1 => Some(Self::Armed),
            2 => Some(Self::Active),
            _ => None,
        }
    }
}

/// The brakes' lines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brakes {
    /// How many work: the lamp lights at 0.
    pub working: u32,
    /// The pedal's and the lever's pressure, as NGP's telemetry has them; 0 on our car, which keeps none per pedal.
    pub foot: f32,
    pub hand: f32,
}

impl Default for Brakes {
    fn default() -> Brakes {
        Brakes { working: 1, foot: 0.0, hand: 0.0 }
    }
}

impl Default for CarState {
    fn default() -> CarState {
        CarState {
            speed: 0.0,
            body: Body::default(),
            motion: Motion::default(),
            engine: Engine::default(),
            driveline: Driveline::default(),
            wheels: Default::default(),
            brake: 0.0,
            handbrake: 0.0,
            brakes: Brakes::default(),
            battery: BATTERY_SCALE,
            bodywork: 0.0,
            dents: [0.0; ZONES],
            launch: Launch::Unreported,
        }
    }
}

parts! {
    CarState {
        speed, body, motion, engine, driveline, wheels, brake, handbrake, brakes, battery, bodywork, dents, launch,
    }
    Brakes { working, foot, hand }
}
part_record!(CarState, b"CAR1");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;

    #[test]
    fn a_start_indicator_does_not_shift_the_existing_car_fields() {
        let mut car = CarState::default();
        car.dents[ZONES - 1] = 0.5;
        let old = round_trip(&car);
        for launch in [Launch::Off, Launch::Armed, Launch::Active] {
            car.launch = launch;
            assert!(round_trip(&car).starts_with(&old));
        }
    }

    #[test]
    fn a_car_round_trips_on_the_ground_and_in_the_air() {
        let mut car = CarState { battery: 13.8, ..CarState::default() };
        car.body.root = Some([0.0, 1.2, -0.3]);
        car.driveline.gear = -1;
        car.engine.oil = Some(Oil { temperature: 370.0, pressure: 4.5 });
        car.engine.cylinders = [true, false, false, true];
        car.wheels[1].contact = Some(Contact { surfaces: [3, 40], slide: 1.5, ..Contact::default() });
        car.wheels[2].tyre.sectors[7] = Sector { temperature: 350.0, wear: 0.25 };
        car.dents[63] = 0.5;
        let ground = round_trip(&car).len();
        car.wheels[1].contact = None;
        assert!(round_trip(&car).len() < ground);
    }
}
