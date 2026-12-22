//! Entity layer: the entity frames and matrices, the ground and the hinged-body sims. The ports (`frame`, `ground`,
//! the `hinge_*` modules and the rest) take and return typed values; `layout` is the only code that reads or writes the
//! game memory (offsets and stores), as `vcu::layout` is for the VCU. The plan and the batch status are in
//! `entities/README.md` (git 9c28c0b8).

pub mod carry;
pub mod collide;
pub mod def;
pub mod dummy;
pub mod exclusion;
pub mod frame;
pub mod ground;
pub mod hinge_advance;
pub mod hinge_axes;
pub mod hinge_car_transform;
pub mod hinge_detach;
pub mod hinge_frame_walks;
pub mod hinge_impulse;
pub mod hinge_limits;
pub mod hinge_offset;
pub mod hinge_pivot;
pub mod hinge_pose;
pub mod hinge_refresh;
pub mod hinge_signals;
pub mod hinge_slip;
pub mod hinge_solve;
pub mod hinge_step;
pub mod hinge_stops;
pub mod layout;
pub use rbr_world::entities::material_table;
pub mod slots;
pub mod store;
pub mod transform;
pub mod tree;
pub mod walk;
