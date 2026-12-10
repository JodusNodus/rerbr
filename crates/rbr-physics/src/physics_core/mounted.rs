//! The mounted body's velocity pull and position step, over the physics core's store. The calls into the
//! host run through the layout's frames, whose words the walks use.

use super::accumulate::point_velocity_at;
use super::layout::mounted_calls::{PullFrame, StepFrame};
use super::layout::{MountedPullHost, MountedStepHost};
use super::math::{mounted_step, mounted_velocity, Vec3, Vec4};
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
    host.world_compose(frame.compose_sp(), owner, mount, frame.composed());
    point_velocity_at(store, owner, frame.composed(), frame.term());
    store.copy_key_gravity(key, frame.gravity());
    let gravity = Vec4::load(store, frame.gravity());
    let term = Vec4::load(store, frame.term());
    Vec3 { x: term.x - gravity.x, y: term.y - gravity.y, z: term.z - gravity.z }.store(store, frame.term());
    host.walk(frame.walk_sp(), frame.term(), owner, frame.walked());
    let position = store.mounted_position(body);
    let point = store.mount_point(store.mounted_car(body));
    let w = host.gap_lane().map_or_else(|| store.f32(frame.gap_w()), f32::from_bits);
    let gap = Vec4 { x: position.x - point.x, y: position.y - point.y, z: position.z - point.z, w };
    Vec3 { x: gap.x, y: gap.y, z: gap.z }.store(store, frame.gap());
    let velocity = mounted_velocity(Vec4::load(store, frame.walked()), gap, store.mounted_linear(body));
    store.set_mount_velocity(body, velocity);
    Some(store.mount_velocity_at(body))
}

/// The mounted body's position step on the body `body`, through the layout's step frame. A body without an owner
/// runs the solid body's step. Else the velocity and the position step (`math::mounted_step`), and the payloads are
/// built in the frame: on the first step only, the body event, then the state.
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
        let sig = frame.event();
        store.set_u32(sig.second_word(), store.mounted_key(body));
        store.set_u32(sig.first_word(), 1);
        store.copy_mounted_rotation(body, sig.rotation());
        store.copy_mounted_position(body, sig.position());
        store.copy_vec4(sig.rotation(), sig.rotation_copy());
        store.copy_vec4(sig.position(), sig.position_copy());
        host.emit_event(frame.emit_sp(), store.body_event_signal(), sig.first_word());
        store.set_mounted_event_sent(body, 1);
    }
    let sig = frame.state();
    store.set_u32(sig.first_word(), store.mounted_key(body));
    store.copy_mounted_rotation(body, sig.rotation());
    store.copy_mounted_position(body, sig.position());
    host.emit_state(frame.emit_sp(), store.body_state_signal(), sig.first_word())
}
