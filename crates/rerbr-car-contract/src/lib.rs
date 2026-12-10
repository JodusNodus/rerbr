//! The world–car contract (ours, `notes/physical-car.md`): the plain values a car and the world exchange —
//! `CarControl`, `CarPose`, `WheelPose` — in SI units, ISO 8855 world frame as `CarPose` is.
//! [`CarPhysics`] and [`WorldQuery`] are slice 1's traits, with their read types ([`WheelRead`],
//! [`DriveRead`], [`SteerRead`], [`BodyRead`], [`GroundHit`], [`SurfaceRead`]); the world's contact response
//! and the collision shape arrive with contract item 5.

pub mod control;
pub mod pose;
pub mod traits;

pub use control::CarControl;
pub use pose::{CarPose, WheelPose};
pub use traits::{BodyRead, CarPhysics, DriveRead, GroundHit, SteerRead, SurfaceRead, WheelRead, WorldQuery};
