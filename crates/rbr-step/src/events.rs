//! The physics' typed event list: one plain enum the emits hand to the host, instead of a call by address.
//! Payloads are values (numbers, small structs, or the byte record a presentation consumer already takes),
//! never addresses into the image.

use crate::runner::PARTICLE_EVENT_BYTES;

/// A physics signal handed to the host, named by what happened, not by the original's class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The car's sweep crossed a brake-wall edge, or is inside an emitting wall: the rally school's `Checkpoint`
    /// inputs. (`CSigCarBrakeWallPenetration`, emit 0x4e4490.)
    BrakeWall { inside: bool, crossed: bool },
    /// The contact list step's damping event, for the particles. (`CSolid::Emit`, emit 0x52be70.)
    Damping([u8; PARTICLE_EVENT_BYTES]),
}
