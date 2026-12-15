//! The tweak store (`crate::store`): the words the NTweak walk and the dirty-marking read and write. `Mem` implements it in
//! `layout/mod.rs`. The tweak value bodies are [`crate::store::Real`] and its siblings.

use crate::store::Raw;

pub trait TweakStore: Raw {
    /// The word at `at`: a member's value, as the walk sees it before its own stores.
    fn word(&self, at: u32) -> u32;
    /// The table word of the member at `at`, by which the walk tells the type of a member the key tables do not.
    fn vtable(&self, at: u32) -> u32;
    /// The dirty flag of the tweak header at `at`.
    fn store_dirty(&mut self, at: u32, value: u32);
}
