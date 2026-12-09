//! The engine state's raw words for NGP's UDP telemetry: the speed, the coolant
//! temperatures and the threshold, from the store that holds the engine's state.

use crate::engine_driveline::store::EngineStore;

/// The engine state's speed (`+0x188`, rad/s).
const SPEED: u32 = 0x188;
/// The radiator's coolant (`+0x20`, K) and the engine's (`+0x28`, K).
const RADIATOR_COOLANT: u32 = 0x20;
const ENGINE_COOLANT: u32 = 0x28;
/// The engine's temperature (`+0x23c`, `EngineState::threshold_value`).
const ENGINE_TEMPERATURE: u32 = 0x23c;

/// The engine state's raw figures in the image's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineTelemetry {
    pub speed: f32,
    pub radiator_coolant: f32,
    pub engine_coolant: f32,
    pub engine_temperature: f32,
}

/// The engine state's figures at `state` (the engine's `+8`).
pub fn engine_telemetry<S: EngineStore>(store: &S, state: u32) -> EngineTelemetry {
    EngineTelemetry {
        speed: store.f32(state + SPEED),
        radiator_coolant: store.f32(state + RADIATOR_COOLANT),
        engine_coolant: store.f32(state + ENGINE_COOLANT),
        engine_temperature: store.f32(state + ENGINE_TEMPERATURE),
    }
}
