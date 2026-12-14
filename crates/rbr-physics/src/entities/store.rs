//! The entities' store (`crate::store`): the layout's load and store groups. `Mem` implements it in `layout/`.

use super::frame::EntityFrame;
use super::ground::Contact;
use super::hinge_limits::{HingeState, LimitSpring, RotationBlock};
use super::hinge_offset::OffsetInput;
use super::hinge_pivot::{Pivot, PivotInput};
use super::hinge_pose::{PoseHandles, PoseState};
use super::hinge_refresh::{RefreshHandles, RefreshState};
use super::hinge_slip::SlipInput;
use super::hinge_solve::{EntryTerms, SolveTerms};
use super::hinge_stops::Limits;
use super::layout::EntityId;
use super::transform::Transform;
use super::walk::Node;
use crate::math::vec::Vec3;
use crate::store::defs::DefBlocks;
use crate::store::Raw;

/// What the hinge advance reads of the body before it advances the hinge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdvanceInput {
    /// The solve's angular acceleration.
    pub solved: f32,
    pub rate: f32,
    pub angle: f32,
}

/// The state payload the hinge advance emits: the body's key, orientation and position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatePayload {
    pub key: u32,
    pub orientation: [f32; 4],
    pub position: [f32; 4],
}

/// What the material table's indexed lookup finds at `index` (`layout::sample_indexed` samples the slot).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotLookup {
    /// No table.
    NoTable,
    OutOfRange,
    /// The slot's address.
    At(u32),
}

/// The hinged body.
pub trait HingeStore: Raw {
    // The hinged body, as an id.
    /// The body's address, for the calls that still take one (frames, walks, vtable/compose calls).
    fn body_address(&self, body: EntityId) -> u32;
    /// The link pointer and the definition pointer.
    fn hinge_link(&self, body: EntityId) -> u32;
    fn hinge_definition(&self, body: EntityId) -> u32;
    /// Whether the link is set (the solve returns at once then), and whether the body has an owner car.
    fn hinge_linked(&self, body: EntityId) -> bool;
    fn hinge_owned(&self, body: EntityId) -> bool;

    fn load_hinge_limits(&self, def: u32) -> [LimitSpring; 2];
    fn load_hinge_state(&self, body: EntityId) -> HingeState;
    fn body_limits(&self, body: EntityId) -> [LimitSpring; 2];
    fn store_limit_positions(&mut self, body: EntityId, values: [f32; 2]);
    fn hinge_angle(&self, body: EntityId) -> f32;
    fn store_rotation_block(&mut self, body: EntityId, block: &RotationBlock);

    fn slip_input(&self, body: EntityId) -> SlipInput;
    /// The car state's speed word (named by use: the slip term squares it; `state` is the state object, from
    /// `slip_input`).
    fn car_speed(&self, state: u32) -> f32;
    fn pivot_input(&self, body: EntityId) -> PivotInput;
    fn store_pivot(&mut self, body: EntityId, pivot: &Pivot);
    /// The definition's settle vector when its gate is set, else 0.
    fn settle_axis(&self, body: EntityId) -> u32;
    fn solve_entry_terms(&self, body: EntityId) -> EntryTerms;
    fn solve_terms(&self, body: EntityId) -> SolveTerms;
    fn store_solved(&mut self, body: EntityId, value: f32);
    fn offset_input(&self, body: EntityId) -> OffsetInput;
    fn hinge_refresh_state(&self, body: EntityId) -> RefreshState;
    fn store_hinge_refresh_state(&mut self, body: EntityId, state: &RefreshState);
    fn refresh_handles(&self, body: EntityId, offset_result: u32) -> RefreshHandles;
    fn pose_handles(&self, body: EntityId) -> PoseHandles;
    fn pose_state(&self, body: EntityId) -> PoseState;
    fn store_pose_state(&mut self, body: EntityId, state: &PoseState);

    /// The end stops' inputs, and the stores of the window taken and of the reflected rate.
    fn limit_inputs(&self, body: EntityId) -> Limits;
    fn store_limit_window(&mut self, body: EntityId, window: [u32; 3]);
    fn store_limit_rate(&mut self, body: EntityId, rate: f32);

    /// The hinge advance's inputs and stores.
    fn advance_input(&self, body: EntityId) -> AdvanceInput;
    fn store_rate(&mut self, body: EntityId, rate: f32);
    fn store_angle(&mut self, body: EntityId, angle: f32);
    /// The definition's axis vector, which the rate scales.
    fn rate_axis(&self, body: EntityId) -> u32;
    /// Clears the body's linear velocity.
    fn clear_linear_velocity(&mut self, body: EntityId);
    fn state_payload(&self, body: EntityId) -> StatePayload;
    /// Writes the payload at `sig`: the key, then the orientation, then the position (which overwrites
    /// the orientation's first lane).
    fn store_state_payload(&mut self, sig: u32, payload: &StatePayload);
    /// The state signal the body emits on.
    fn state_signal(&self) -> u32;
}

/// The entity layer: the walker marks, the ground probe's record, nodes, frames, transforms, the dummy object, the
/// exclusion sets and the car's body slots.
pub trait EntityStore: Raw {
    /// The root identity object and its walker count.
    fn identity(&self) -> u32;
    fn walker_count(&self, walker: u32) -> u32;
    /// The walker's stores into walker mark `mark` (0 or 1): the walker, then its serial.
    fn store_walker(&mut self, this: u32, mark: u32, walker: u32);
    fn store_serial(&mut self, this: u32, mark: u32, serial: u32);
    /// Clears the force and then the torque accumulator. Returns the torque accumulator's address.
    fn clear_accumulators(&mut self, this: u32) -> u32;

    /// The collision systems of the ground probe and of the entity collisions.
    fn probe_host(&self) -> u32;
    /// The record the ground probe fills on a hit, after the vector copy: the second vector, the point, two cleared words,
    /// the depth and the owner.
    fn store_probe_contact(&mut self, record: u32, contact: &Contact);
    /// The first pass's edge count of the contact grid.
    fn grid_count(&self, grid: u32) -> u32;

    fn load_node(&self, at: u32) -> Node;
    fn store_pair(&mut self, node: u32, first: u32, second: u32) -> u32;
    fn load_entity_frame(&self, at: u32) -> EntityFrame;
    fn load_transform(&self, at: u32) -> Transform;
    /// The entity's query slot target.
    fn query_slot_target(&self, entity: u32) -> u32;

    /// The flags object and its flag byte.
    fn entity_flags(&self, defs: &DefBlocks) -> (u32, u8);
    /// The dummy's box centre and half extents.
    fn dummy_extents(&self, this: u32) -> (Vec3, Vec3);
    /// The dummy's span group, span segment and post segment.
    fn dummy_group(&self, this: u32) -> u32;
    fn dummy_span(&self, this: u32) -> u32;
    fn dummy_post(&self, this: u32) -> u32;
    /// Sets the hit flag of the segment at `segment`.
    fn mark_segment_hit(&mut self, segment: u32);
    /// Four floats at `at`, and their store.
    fn vec4(&self, at: u32) -> [f32; 4];
    fn store_vec4(&mut self, at: u32, value: [f32; 4]);
    fn store_vec3(&mut self, at: u32, value: Vec3);

    /// The entity's exclusion set (the array's address, 0 for none) and its store. The array holds `[count, members...]`.
    fn exclusion_set(&self, entity: u32) -> u32;
    fn store_exclusion_set(&mut self, entity: u32, set: u32);
    fn exclusion_count(&self, set: u32) -> u32;
    fn store_exclusion_count(&mut self, set: u32, count: u32);
    fn exclusion_member(&self, set: u32, index: u32) -> u32;
    fn store_exclusion_member(&mut self, set: u32, index: u32, member: u32);
}
