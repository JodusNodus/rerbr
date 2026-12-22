//! The storage seam of the physics (Phase B, `notes/physics.md` "Store seam").
//!
//! Each subsystem declares a store trait naming its layout's `load_*`/`store_*` groups, where it has more
//! than one store; [`Mem`] implements them with the layout bodies (the Mem store), but for the typed
//! subsystems (the struts, the VCU, the tyres), whose stores are views over their typed state
//! ([`typed::CarTyped`]) — those three views take their sequences concretely, with inherent methods (their
//! traits had one implementor); the sequence functions are generic over a trait where there is one.
//!
//! [`Raw`] is the word access every store has: on [`Mem`] it is the inherent accessors, elsewhere the inner image's.
//! A sequence function reaches what its subsystem's trait does not name yet (the caller's out pointers, another
//! subsystem's words) through it.
//!
//! [`object!`](crate::object) tables an object's fields once (`layout.rs`): it generates the typed struct, a [`Field`]
//! per field (the Mem accessor), and the [`Object`] impl with `lift`, `lower` and the owned byte ranges the round-trip
//! test and the twin run use.

pub use rbr_world::store::{boot_store, const_blocks, records};
pub mod defs;
pub mod typed;
pub use rbr_world::store::{check_table, first_difference, word_fields, Field, FieldInfo, Object, Real, Tabled, Value};

pub use rbr_world::store::Raw;
