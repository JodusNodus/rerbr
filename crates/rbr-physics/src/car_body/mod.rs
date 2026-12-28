//! Car body: the car's step, its controls, its roll bars, wall friction, drag, damage and lights, and the typed views
//! (`layout`) of the car's memory. The original decides the operation order and the NaN behaviour.

pub mod accessors;
pub mod assist;
pub mod atmosphere;
pub mod body;
pub mod body_grid;
pub mod control;
pub mod controls;
pub mod damage;
pub mod damage_functors;
pub mod damage_ops;
pub mod downforce;
pub mod drag;
pub mod edge;
pub use rbr_world::ffb_curve;
pub mod forces;
pub mod forward;
pub mod layout;
pub mod light;
pub use rbr_world::store::links;
pub mod probe;
pub mod retire;
pub mod roll_bars;
pub mod scratch_dispatch;
pub mod setup;
pub mod steering_ffb;
pub mod step;
pub mod store;
pub mod transform;
pub mod wall_friction;
pub mod wheel;
pub mod wiring;
pub mod world_placement;
