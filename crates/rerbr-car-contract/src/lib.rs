//! The world–car contract (ours): the plain values a car and the world exchange, in SI units, in the game's frame as
//! [`CarPose`] is: z up, the car drives along body `-Y` (not ISO 8855; a spec's ISO car frame converts at a car's
//! build). [`CarPhysics`] is what the world steps and reads, [`WorldQuery`] what a car asks of the world. A car built
//! on it needs no crate of the world's, and a test's world needs no stage ([`worlds`]).

pub mod control;
pub mod pose;
pub mod traits;
pub mod worlds;

pub use control::CarControl;
pub use pose::{CarPose, WheelPose};
pub use traits::{
    BodyRead, BrakeWallHit, Bump, CarPhysics, CollisionBox, DriveRead, GroundHit, Patch, SteerRead, SurfaceRead,
    WheelDisc, WheelObstacle, WheelRead, WorldQuery,
};
