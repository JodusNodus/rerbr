//! The world–car contract (ours, `notes/physical-car.md`): the plain values a car and the world exchange —
//! `CarControl`, `CarPose`, `WheelPose` — in SI units, ISO 8855 world frame as `CarPose` is. The `CarPhysics` and
//! `WorldQuery` traits arrive with slice 1, with their first implementer.

pub mod control;
pub mod pose;

pub use control::CarControl;
pub use pose::{CarPose, WheelPose};
