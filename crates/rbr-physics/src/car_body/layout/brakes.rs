//! The car's brake pressures and disc words for NGP's UDP telemetry.

use crate::mem::Mem;

/// `CCar` +0x520 and +0x530: the footbrake and handbrake pressures.
const FOOTBRAKE_PRESSURE: u32 = 0x520;
const HANDBRAKE_PRESSURE: u32 = 0x530;
/// Each wheel's brake disc words in the car (`CCar` +0xb90 +0x48 + 200 i):
/// the friction layer's and the core's temperatures, microkelvin, and the
/// pad's wear counter.
const BRAKE_LAYER_TEMPERATURE: u32 = 0xc54;
const BRAKE_TEMPERATURE: u32 = 0xc64;
const BRAKE_WEAR: u32 = 0xc9c;
const BRAKE_STRIDE: u32 = 0xc8;

/// The brake pressures in the image's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrakePressures {
    pub foot: f32,
    pub hand: f32,
}

/// The brake pressures of `car`.
pub fn brake_pressures(mem: &Mem, car: u32) -> BrakePressures {
    BrakePressures { foot: mem.f32(car + FOOTBRAKE_PRESSURE), hand: mem.f32(car + HANDBRAKE_PRESSURE) }
}

/// A wheel's brake disc words in the image's units (microkelvin, counter).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrakeDisc {
    pub layer: u32,
    pub temperature: u32,
    pub wear: u32,
}

/// Wheel `i`'s brake disc words.
pub fn brake_disc(mem: &Mem, car: u32, i: u32) -> BrakeDisc {
    BrakeDisc {
        layer: mem.u32(car + BRAKE_LAYER_TEMPERATURE + BRAKE_STRIDE * i),
        temperature: mem.u32(car + BRAKE_TEMPERATURE + BRAKE_STRIDE * i),
        wear: mem.u32(car + BRAKE_WEAR + BRAKE_STRIDE * i),
    }
}
