//! The physics' typed event list: one plain enum the emits hand to the host, instead of a call by address.
//! Payloads are values (numbers, small structs, or the byte record a presentation consumer already takes),
//! never addresses into the image.

use crate::runner::{PARTICLE_EVENT_BYTES, TYRE_PARTICLES_BYTES};
use rbr_physics::mem::Mem;
use rbr_physics::spring_damper::DamperSignal;

/// A physics signal handed to the host, named by what happened, not by the original's class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The car's sweep crossed an emitting brake wall's edge, or (not `crossed`) is inside one: the rally school's
    /// `Checkpoint` inputs. (`CSigCarBrakeWallPenetration`, emit 0x4e4490.)
    BrakeWall { crossed: bool },
    /// The contact list step's damping event, for the particles. (`CSolid::Emit`, emit 0x52be70.)
    Damping([u8; PARTICLE_EVENT_BYTES]),
    /// A tyre's particle payload, for the live viewer's particles. (`CSigTireParticles`, emit 0x53d0d0.)
    TyreParticles([u8; TYRE_PARTICLES_BYTES]),
    /// The car retired, with the race flow's code. (`CSigRetireCar`, emit 0x4e8770.)
    Retire { code: u32 },
    /// Outside assistance, with the HUD's code. (`CSigOutsideAssistance`, emit 0x4e89b0.)
    OutsideAssistance { code: u32 },
    /// The car stands still, with the timekeeper count and the probe's code. (`CSigCarStandStill`, emit 0x4e88f0.)
    StandStill { count: u32, kind: u32 },
    /// A car problem, with the probe's word. (`CSigCarProblem`, emit 0x4e8a70.)
    CarProblem { kind: u32 },
    /// A car-damage hit, for the particles. (`CSigCarDamage`, emit 0x4ef1d0.)
    CarDamage([u8; PARTICLE_EVENT_BYTES]),
    /// The engine caught fire. (`CSigEngineFire`, emit 0x4ef290.)
    EngineFire,
    /// A damage-speech code, for the co-driver. (`CSigCarDamageSpeech`, emit 0x4ae0d0.)
    Speech { code: u32 },
    /// A strut's damper payload from the wheel frame finish. (`DamperSignal::Emit`, 0x52de60.)
    Damper { strut: u32, signal: DamperSignal },
}

impl Event {
    /// The brake-wall event of a penetration's flags word: none unless the wall emits (bit 2); bit 1 says the sweep
    /// crossed the wall's edge.
    pub(crate) fn brake_wall(flags: u32) -> Option<Event> {
        (flags & 4 != 0).then_some(Event::BrakeWall { crossed: flags & 2 != 0 })
    }
}

/// The `N` bytes at `at`: an event's byte record, copied out of the frame that built it.
pub(crate) fn payload<const N: usize>(mem: &Mem, at: u32) -> [u8; N] {
    std::array::from_fn(|k| mem.u8(at + k as u32))
}
