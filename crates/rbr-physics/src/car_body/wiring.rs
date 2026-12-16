//! The car's wiring to its damage object, which it keeps as its damage handler. The damage object's first method runs
//! first, then the attaches on the drive, the engine and the light system (their argument is the address of that
//! part's damage state inside the damage object), then the three lists of bodies (each entry: the wheels get an
//! attach with their damage and a refresh; a non-null hinged or mounted body gets its two calls). Then the control
//! update runs on a local neutral block (every word zero but the gear word, which is left as it was), and
//! the car-init emit takes the pair (the car, its sort key). The order is the original's.

use super::layout::{self, handler, wiring as callee, CarView};
use crate::car_body::store::CarStore;
use crate::rigid_body::layout::SolidWords;

/// The calls the wiring makes out of its own body, and its store.
pub trait WiringCalls {
    /// Runs `run` on the car's store (`CarView` over the typed state the boot holds), for the wiring's own reads and
    /// writes between its calls.
    fn with_store<T>(&mut self, run: impl FnOnce(&mut CarView) -> T) -> T;
    /// The car's damage handler word (`+0x9f4`) takes `damage`.
    fn set_handler(&mut self, car: u32, damage: u32);
    /// A call out of the body: `callee` on `object`, with the words `args` (the callee's arguments, first one first). The
    /// callee's return is not used.
    fn call(&mut self, callee: u32, object: u32, args: &[u32]);
    /// The control update on `car` with the neutral payload: every word zero but the gear word (`block + 0x18`), which
    /// stays what the frame holds, `block` being the local block's address in the original's frame.
    fn apply_control(&mut self, car: u32, block: u32);
    /// The car-init emit on `emitter` with the pair (the car, its sort key), passed by pointer.
    fn emit(&mut self, emitter: u32, pair: [u32; 2]);
}

/// Wires `car` to its damage object. `block` is the local block the control update takes as its payload (32 bytes, a
/// local of the original's).
pub fn wire_damage(calls: &mut impl WiringCalls, car: u32, block: u32) {
    let damage = calls.with_store(|m| m.word(layout::damage_source_at(car)));
    calls.set_handler(car, damage);
    let first = calls.with_store(|m| layout::virtual_target(m, damage, callee::DAMAGE_FIRST_SLOT));
    calls.call(first, damage, &[]);
    calls.call(callee::DRIVE_ATTACH, layout::drive_at(car), &[damage + handler::DRIVE]);
    calls.call(callee::ENGINE_ATTACH, layout::engine_at(car), &[damage + handler::ENGINE]);
    calls.call(callee::LIGHTS_ATTACH, layout::light_system_at(car), &[damage + handler::LIGHTS]);
    let wheels = calls.with_store(|m| m.wheel_pointers(car));
    for (i, wheel) in wheels.into_iter().enumerate() {
        let i = i as u32;
        let attach = [handler::wheel(damage, i), handler::wheel_pair(damage, i), handler::wheel_floats(damage, i)];
        calls.call(callee::WHEEL_ATTACH, wheel, &attach);
        calls.call(callee::WHEEL_REFRESH, wheel, &[]);
    }
    for i in 0..4 {
        let hinged = calls.with_store(|m| m.hinged_body(car, i));
        if hinged != 0 {
            calls.call(callee::HINGED_ATTACH, hinged, &[handler::hinged(damage, i)]);
            calls.call(callee::HINGED_FRAME_SETUP, hinged, &[]);
        }
    }
    for i in 0..4 {
        let mounted = calls.with_store(|m| m.mounted_body(car, i));
        if mounted != 0 {
            calls.call(callee::MOUNTED_ATTACH, mounted, &[handler::mounted(damage, i)]);
            calls.call(callee::MOUNTED_REFRESH, mounted, &[]);
        }
    }
    calls.call(callee::DRIVE_HOOK, layout::drive_at(car), &[]);
    calls.apply_control(car, block);
    let (emitter, key) = calls.with_store(|m| (layout::signal_at(m, layout::CAR_INIT_EMITTER_AT), m.sort_key(car)));
    calls.emit(emitter, [car, key]);
}
