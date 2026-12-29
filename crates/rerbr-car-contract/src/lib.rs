//! The world–car contract (ours, `notes/physical-car.md`): the plain values a car and the world exchange —
//! `CarControl`, `CarPose`, `WheelPose` — in SI units, in the game's frame as [`CarPose`] is: z up, the car
//! drives along body `-Y` (not ISO 8855; a spec's ISO car frame converts at a car's build).
//! [`CarPhysics`] and [`WorldQuery`] are slice 1's traits, with their read types ([`WheelRead`],
//! [`DriveRead`], [`SteerRead`], [`BodyRead`], [`GroundHit`], [`SurfaceRead`]); the world's contact response
//! and the collision shape arrive with contract item 5.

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
