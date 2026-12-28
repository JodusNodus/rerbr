//! ReRBR's own description of a car: what the car physically **is**, in SI units, with no physics engine's names or
//! limits. [`car`] is the description and its file, readable JSON with a version; [`parts`] its suspension geometry,
//! differentials and setup parameters; [`derive`] the rules for values a source does not give. A source (an NGP pack, a
//! car of ours) becomes a [`car::Car`]; an adapter turns that into what a physics runs.
pub mod car;
pub mod derive;
#[cfg(feature = "fixture")]
pub mod fixture;
pub mod parts;

pub use car::{Downforce, Layout};
pub use parts::{Hardpoints, Point, Strut, TrackRod, UpperArm};
