//! Our physical car in the game (`--physics physical`; `docs/physical-reference.md` "In the game"): the stage is booted
//! alone, without NGP's car, and is the world, `StageWorld` ground and surfaces for the car and the typed `DriveLine`
//! for its progress. The car is `rerbr-car-physics`' (built by `build::build_physical_car` from the chosen car's spec
//! core), placed at the stage's start and stepped through the contract. The body's contacts with the stage are the
//! world's ([`super::contacts`]), resolved after each car step once [`Physical::with_contacts`] gave them the scenery.
//!
//! One concern a file:
//! - `build`: the car the race drives, its build, the body hull fitted from the car model;
//! - `place`: the drive line, the start pose, the ground under a placement, the pose at the centre of gravity;
//! - `car`: [`Physical`], the car with what the game reads beside the contract (its progress, its step, contacts,
//!   walls, outside assistance and placement);
//! - `damage`: the damage the body's impacts and the wheels' loads do, its zones, and its effects on the car;
//! - `ffb`: its force feedback (the front tyres' torque);
//! - `state`: the car as everything outside the physics reads it ([`rbr_recording::car::CarState`]);
//! - `payload`: what it tells the game beside that: the damage emits, the rims on the ground, the wheel's force, the poll's
//!   words;
//! - `seat`: the driver's torso and head as the car throws them about, for the in-car views and the crew;
//! - `game`: [`PhysicalStep`], the gameplay loop's `PhysicsStep` over [`Physical`], one car step per game step at
//!   the game's step.

mod build;
mod car;
mod damage;
mod doors;
mod ffb;
mod game;
mod payload;
mod place;
mod rest;
mod seat;
mod state;

pub use build::{aids, drivable, fitted, race_car, use_body_hull};
#[cfg(test)]
pub use build::{build, fit_body_hull};
pub use car::{car_control, Physical, STEP};
pub use damage::Damage;
#[cfg(test)]
pub use damage::Zones;
pub use game::{PhysicalStep, Standing};
pub use place::{drive_line, start_pose};
pub use rest::Rest;

pub use super::contacts::scenery;
pub(crate) use build::build_physical_car;
