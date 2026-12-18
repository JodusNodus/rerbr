//! The physical car's damage (ours): the game's damage state and impact rules on values, with no memory image.
//!
//! What the game does when the car hits something (`notes/physics.md` "Damage", `notes/physical-damage.md`): the
//! car's collision probe names the part of the body the contact is on ([`zones`]), the contact's size is the impact
//! ([`force`]: the collision solver's normal impulse; the penalty contacts' force x 0.08), and `E36DamageOps::Slot1` raises that zone's damage and runs the part tables with the level's
//! threshold times the impact ([`rules`]). The state is the words the game carries from stage to stage
//! ([`DamageState`], lossless to and from `rbr_gameplay::car_damage::CarriedDamage`), so everything that reads the game's
//! damage (the HUD, the dents, the sounds, the service park, the saves) reads this.
//!
//! The impact's size is [`force`]'s definition; [`collision`] applies it, [`impact`] the penalty contacts' scaled one.

// The rules compare as the original does (ordered: a NaN fails `a > b`, and the clamps keep a NaN), so the negated
// compares and the explicit double tests stay as the port has them.
#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::double_comparisons, clippy::manual_clamp)]

pub mod force;
pub mod puncture;
pub mod rules;
pub mod state;
pub mod tables;
pub mod wheel;
pub mod zones;

pub use rules::{collision, impact, Hit, Outcome, Tuning};
pub use state::{DamageState, Level};
pub use wheel::{Limits, WheelLoad};
pub use zones::ZoneMap;
