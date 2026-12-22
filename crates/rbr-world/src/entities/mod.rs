//! The entity world: the entity table and its kinds, the held solids, and the material table — the
//! stage's entities as values, lifted once at the boot. The entity stepping (the hinge sims, the
//! walks) stays in `rbr-physics`, which re-exports these types from its `entities` module.

pub mod frame;
pub mod ground;
pub mod layout;
pub mod material_table;
pub mod walk;
