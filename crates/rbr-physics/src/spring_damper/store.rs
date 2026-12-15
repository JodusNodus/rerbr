//! The spring-damper's store (`crate::store`): the damper kernels' blocks, which live in the engine's and the
//! tyre's objects ([`DamperBlocks`]), implemented in `layout.rs` on every word store. The struts' own load and
//! store groups were a trait with one implementor (`StrutView`); they are inherent methods on it now (`layout.rs`).

use super::{
    BlendTerms, ClampParameters, ForceTerms, HeatAccumulator, HeatCapacity, Relaxation, UpdateTerms, WeightedValue,
};
use crate::store::Raw;

/// The damper kernels' blocks (in the engine's and the tyre's objects). Every word store has them, at their addresses
/// (`layout.rs`): a typed store's view routes the words it holds.
pub trait DamperBlocks: Raw {
    fn load_update_terms(&self, at: u32) -> UpdateTerms;
    fn store_update_terms(&mut self, at: u32, terms: UpdateTerms);
    fn load_blend_terms(&self, at: u32) -> BlendTerms;
    fn store_blend_terms(&mut self, at: u32, value: BlendTerms);
    fn load_relaxation(&self, at: u32) -> Relaxation;
    fn store_relaxation(&mut self, at: u32, value: Relaxation);
    fn load_force_terms(&self, at: u32) -> ForceTerms;
    fn store_force_terms(&mut self, at: u32, value: ForceTerms);
    fn load_heat_capacity(&self, at: u32) -> HeatCapacity;
    fn load_heat_accumulator(&self, at: u32) -> HeatAccumulator;
    fn store_heat_accumulator(&mut self, at: u32, value: HeatAccumulator);
    fn load_clamp_parameters(&self, at: u32) -> ClampParameters;
    fn load_weighted(&self, at: u32) -> WeightedValue;
    fn store_weighted(&mut self, at: u32, value: WeightedValue);
}
