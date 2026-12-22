//! The stage's physics world from its retail files, as the load builds it (step 5 of the load path,
//! `notes/rust-plan.md` milestone L):
//! - the `.col` image, read whole and relocated in place (the relocation itself is
//!   `rbr_formats::col::relocate`), the collision system's vertex slots and tree root, the brake wall its root
//!   names, the cell grid ([`crate::physics_core::layout::detect_calls::build_cell_grid`]) and the root's water
//!   meshes;
//! - the `.mat` image and the material table (`entities::material_table::MaterialTable`);
//! - the `.trk` file: the drive line (kind 0x14 records as drive-line entries) and the collision meshes
//!   (kind 0x16): a descriptor per mesh, the collision grid of each static one
//!   ([`crate::collision::layout::collision_mesh_factory`]), and the placements ([`Placement`]), which the physics turns
//!   into objects;
//! - the placements' objects: per placement an object of the registry entry its object type names, placed (pose,
//!   extent, grid cell, collision grid, rotation and bounds), filed with the physics state and put to sleep.
//!
//! The pure parts (the placements, the drive-line entries, the typed stage) live in `rbr-world`'s
//! `stage` module and are re-exported here; [`layout`] runs the load on game memory in load order.

pub mod layout;

pub use rbr_world::stage::{
    blocks, drive_line_entries, material, placement, store, typed, wall_corners, wants_handle, water_box, water_centre,
    ColRoot, MaterialMap, MeshList, Placement, Xy,
};
