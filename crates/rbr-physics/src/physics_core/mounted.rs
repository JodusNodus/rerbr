//! The mounted body's velocity pull and position step, over the physics core's store. The pull's temporaries are
//! values; the layout's frames place the host calls and name the walk's output.

use super::layout::mounted_calls::{PullFrame, StepFrame};
use super::layout::{MountedPullHost, MountedStepHost};
use super::math::{mounted_step, mounted_velocity, point_velocity, Vec4};
use super::store::CoreStore;
use crate::entities::layout::EntityId;

/// The mounted body's velocity pull on the body `body`, through the layout's pull frame: the mount point composed
/// into the owner's frame, its velocity term less the physics definition's gravity (`vecGravity`), the gravity's copy,
/// the walk's output and the gap between the body and its mount point. Then the mount-point velocity
/// (`math::mounted_velocity`). A body without an owner runs the solid body's pull. Returns the velocity's address, None
/// before any call when the definition's gravity key is the null sentinel.
pub fn mounted_pull<S: CoreStore>(
    store: &mut S,
    host: &mut impl MountedPullHost,
    body: EntityId,
    frame: u32,
) -> Option<u32> {
    let frame = PullFrame::new(frame);
    let owner = store.mounted_owner(body);
    if owner == 0 {
        return Some(host.solid_pull(store.mounted_address(body)));
    }
    let key = store.gravity_key();
    if key == 0 {
        return None;
    }
    let mount = store.mount_point_at(store.mounted_car(body));
    let composed = host.world_compose(owner, mount, frame.composed());
    let [x, y, z] = point_velocity(&store.body_motion(owner), composed);
    // The definition's gravity (`vecGravity`, the key's value); the term's fourth lane is a frame word the original
    // does not write: the residue (notes/physics.md "Residue rule"), as is the gap's.
    let gravity = store.gravity();
    let residue = f32::from_bits(crate::step::RESIDUE);
    let term = Vec4 { x: x - gravity.x, y: y - gravity.y, z: z - gravity.z, w: residue };
    let walked = host.walk(term, owner, frame.walked());
    let position = store.mounted_position(body);
    let point = store.mount_point(store.mounted_car(body));
    let gap = Vec4 { x: position.x - point.x, y: position.y - point.y, z: position.z - point.z, w: residue };
    let velocity = mounted_velocity(walked, gap, store.mounted_linear(body));
    store.set_mount_velocity(body, velocity);
    Some(store.mount_velocity_at(body))
}

/// The mounted body's position step on the body `body`, through the layout's step frame. A body without an owner
/// runs the solid body's step. Else the velocity and the position step (`math::mounted_step`), then the emits: on the
/// first step only, the body event, then the state. Their payloads (the key, the position and the rotation) are not
/// built: the emits have no reader.
pub fn mounted_position_step<S: CoreStore>(
    store: &mut S,
    host: &mut impl MountedStepHost,
    body: EntityId,
    dt: f32,
    frame: u32,
) -> u32 {
    let frame = StepFrame::new(frame);
    if store.mounted_owner(body) == 0 {
        return host.solid_position_step(store.mounted_address(body), dt);
    }
    let mount = store.mount_point(store.mounted_car(body));
    let step =
        mounted_step(store.mounted_linear(body), store.mount_velocity(body), store.mounted_position(body), mount, dt);
    store.set_mounted_linear(body, step.linear);
    store.set_mounted_position(body, step.position);
    if store.mounted_event_sent(body) == 0 {
        host.emit_event(frame.emit_sp(), store.body_event_signal());
        store.set_mounted_event_sent(body, 1);
    }
    host.emit_state(frame.emit_sp(), store.body_state_signal())
}
