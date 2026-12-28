//! The body's force accumulation and point-velocity write, over the physics core's store.

use super::layout::AccumHost;
use super::math::gravity_force;
use super::store::CoreStore;

/// Accumulates the forces on the body at `body`: the hook when the log flag 0x4000 is set (of the physics definition's
/// word or the physics object's), the base, and, when the body's inverse mass is not 0, the gravity walked through the
/// body and scaled into the force. `temp` is the original's scratch: the gravity copy and the walk's output are values
/// (the output's slot names it). Returns None before any call when the gravity pointer is the null sentinel.
pub fn accumulate_forces<S: CoreStore>(store: &mut S, host: &mut impl AccumHost, body: u32, temp: u32) -> Option<()> {
    store.gravity_point()?;
    if store.accumulate_hook() {
        host.hook(body);
    }
    host.base(body);
    if store.inverse_mass(body) == 0.0 {
        return Some(());
    }
    let gravity = store.gravity();
    let out = store.accumulate_out(temp);
    let point = host.point(body, out);
    let walked = host.walk(gravity, point, out);
    if let Some(force) = gravity_force(walked, store.inverse_mass(body)) {
        host.accumulate(body, force);
    }
    Some(())
}
