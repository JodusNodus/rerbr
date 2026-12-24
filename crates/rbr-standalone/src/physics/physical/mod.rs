//! Our physical car in the game (`--physics physical`, `notes/physical-car.md`; the live drive's plan is
//! `notes/physical-live-plan.md`): the stage boots as today and stays the world — `StageWorld` ground and surfaces
//! for the car, the typed `DriveLine` for its progress — while the car is `rerbr-car-physics`' (built by
//! `build::build_physical_car` from the chosen car's spec core), placed at the pose the boot gave NGP's
//! car and stepped through the contract. NGP's car stays where the boot left it, parked and never stepped (no
//! contacts between the cars exist yet). The body's contacts with the stage are the world's ([`super::contacts`]),
//! resolved after each car step once [`Physical::with_contacts`] gave them the scenery.
//!
//! One concern a file:
//! - `build`: the car the race drives, its build, the body hull fitted from the car model;
//! - `place`: the drive line, the start pose, the ground under a placement, the pose at the centre of gravity;
//! - `car`: [`Physical`], the car with what the game reads beside the contract (its progress, its step, contacts,
//!   walls, outside assistance and placement);
//! - `damage`: the damage the body's impacts do (phase 1, no effect on the physics: the state, zones and outputs);
//! - `ffb`: its force feedback (the front tyres' torque and the road's texture);
//! - `payload`: everything presentation needs, made from the contract's reads in the record formats (the frame's car
//!   and wheel blocks, HUD, gearbox, shift points, FMOD block, sound words, dash, damage emits); nothing is written
//!   into NGP's image;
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

#[cfg(test)]
pub use build::fit_body_hull;
pub use build::{aids, build, drivable, race_car, race_damage, use_body_hull};
pub use car::{car_control, Physical, STEP};
pub use damage::Damage;
#[cfg(test)]
pub use damage::Zones;
pub use game::{PhysicalStep, Standing};
pub use place::{drive_line, start_pose};
pub use rest::Rest;

pub use super::contacts::scenery;
pub(crate) use build::build_physical_car;
