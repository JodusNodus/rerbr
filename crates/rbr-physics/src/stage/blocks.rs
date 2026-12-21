//! The stage's collision data a step reads, held read only off the image (see `crate::store::defs` for the
//! block store): the `.col` image whole (its in-image pointers stay valid at their image addresses), the
//! collision-grid bank's populated grids from id 10, the collision meshes' face rows and shape records, NGP's
//! three copies of the collision system, the brake wall's root node, and the material manager's entries; and the
//! car's grids' arrays (below id 10: their face rows, shape records and sample arrays; their inline spans are the
//! collision state's typed home, `CollisionTyped::car_grids`). Constant after the boot's stage load. The one
//! mutable part of a held grid — its two hit bytes (`+0x688`), which the event builder takes and the edge tests
//! leave — is not held here: it is typed state beside the car grids' hit bytes (`CollisionTyped::bank_hits`), so a
//! `Typed` snapshot clones it by value like every other held word. (A mesh object's own list at `+0x1014`, which
//! the original's queries collect into, is a value in the port: the walk returns its leaves.)
//!
//! The boot builds the stage's blocks as values where the stage load makes them and holds them in its store
//! (`store::boot_store::BootStore::hold`, which its memory reads them from): the `.col` image relocated
//! (`stage::layout::load_col`), the meshes' rows, shapes and grids (`load_collision_meshes`, a dynamic placement's
//! grid through `NotifyHost::store_grid`), the wall's root node (`set_wall`), the system copies
//! (`collision_copies`); NGP's stage init builds the material manager's entries (`stage_init`). The car's grids'
//! arrays are held where the car's meshes are emitted (`load::emit_car_meshes` with the boot's `CarMeshHeap`: the
//! faces, the samples and the sample maps, each its own length), the animation objects' shape record from the exe's
//! constants (`load::mesh_params`).
