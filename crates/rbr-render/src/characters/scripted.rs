//! The scripted events' pure parts (`notes/gameplay.md` "Scripted events"): the outside assistance's call and the bird
//! strike's host calls. [`super::Characters`] runs the bird strike on the stage's `run_birdstrike` items; the rescue
//! helicopter's dust is [`crate::rescue::dust`].
//!
//! - **Outside assistance.** `CCar::Assist8DF0` (0x4e8df0) emits `CSigOutsideAssistance` with a code. The frames carry
//!   no signal, so [`Assist::emitted`] reads the emit from the car block: `Assist8DF0` arms the countdown +0x15e4 with
//!   0.5 s (30 s on its no-emit path), sets the flip flag +0x9f0 and the override +0x1670 = 4.0. What the player sees of
//!   it is ours ([`crate::recovery`]), not the game's five car-flip spectators and mode-13 camera.
//! - **Bird strike.** `run_birdstrike.lua` calls `app:PlaceCharacterAtCar(a, b, c)` and `app:Birdstrike()`
//!   ([`HostCall`]).

use glam::Vec3;

/// `Assist8DF0`'s countdown on the emitting path (`0x3f000000`).
const ASSIST_COUNTDOWN: f32 = 0.5;

/// The car words `Assist8DF0` writes, from a frame's car block.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Assist {
    /// The put-back countdown, +0x15e4.
    pub countdown: f32,
    /// The flip flag, +0x9f0: the car had partial contact for more than 1 s.
    pub flipped: bool,
    /// `m_tOverride`, +0x1670.
    pub override_time: f32,
}

impl Assist {
    pub const COUNTDOWN: usize = 0x15e4;
    pub const FLIPPED: usize = 0x9f0;
    pub const OVERRIDE: usize = 0x1670;

    /// Reads the words from a car block (`None` when it is too short).
    pub fn read(car: &[u8]) -> Option<Assist> {
        Some(Assist {
            countdown: rbr_recording::read_f32(car, Self::COUNTDOWN)?,
            flipped: rbr_recording::read_u32(car, Self::FLIPPED)? != 0,
            override_time: rbr_recording::read_f32(car, Self::OVERRIDE)?,
        })
    }

    /// The code of the `CSigOutsideAssistance` the frames between `before` and `self` emitted: the countdown was
    /// armed again (it only falls otherwise) with the emitting path's 0.5 s. The code is 1 with the flip flag, else
    /// `3 - Test1670()`: 2 with the override positive, else 3.
    pub fn emitted(self, before: Assist) -> Option<u32> {
        if !(self.countdown > before.countdown && self.countdown <= ASSIST_COUNTDOWN) {
            return None;
        }
        Some(if self.flipped {
            1
        } else if self.override_time > 0.0 {
            2
        } else {
            3
        })
    }
}

/// A character's turn about the vertical from the driveline's direction (physics axes, z up): `acos(-x)` of the
/// horizontal unit direction, negated when its `y` is positive (the car-flip handler's, 0x43d550; the sign test is our
/// reading of it).
pub fn heading(direction: [f32; 3]) -> f32 {
    let horizontal = Vec3::new(direction[0], direction[1], 0.0).normalize_or(Vec3::X);
    let mut angle = (-horizontal.x).clamp(-1.0, 1.0).acos();
    if horizontal.y > 0.0 {
        angle = -angle;
    }
    angle
}

/// A run script's call to the host (`CPC_Application`'s Lua bindings).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HostCall {
    /// `app:PlaceCharacterAtCar(a, b, c)` (0x4481e0): all false drops the character's pair; else the pair is kept and
    /// `E02AnimUpdate` moves it each frame (`c`: to the bird-strike point).
    PlaceAtCar { translate: bool, rotate: bool, strike: bool },
    /// `app:Birdstrike()` (0x4481f0): `CSigBirdstrike` at the strike point.
    Birdstrike,
}

/// A scripted event for the sound and particle systems.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// The outside assistance was called ([`crate::recovery`]), with its code.
    RecoveryCalled(u32),
    /// A recovery's car landed on its wheels at this stage point.
    RecoveryLanded(Vec3),
    /// The rescue helicopter was called, landing at this stage point ([`crate::rescue`]).
    RescueCalled(Vec3),
    /// `CSigBirdstrike` at this stage point (`CCollisionSnd::OnBirdstrike` plays `birdhit.wav`).
    Birdstrike(Vec3),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn assist(countdown: f32, flipped: bool) -> Assist {
        Assist { countdown, flipped, override_time: 4.0 }
    }

    #[test]
    fn the_emit_is_the_countdown_armed_with_half_a_second() {
        let idle = Assist::default();
        // drive-rcv-help-corolla-34, post 1957: on its side.
        assert_eq!(assist(0.493, true).emitted(idle), Some(1));
        // drive-rcv-stuck-206-64, post 2700.
        assert_eq!(assist(0.493, false).emitted(idle), Some(2));
        assert_eq!(Assist { override_time: 0.0, ..assist(0.5, false) }.emitted(idle), Some(3));
        // The countdown falling, and the no-emit path's 30 s.
        assert_eq!(assist(0.486, true).emitted(assist(0.493, true)), None);
        assert_eq!(assist(29.99, false).emitted(idle), None);
        assert_eq!(idle.emitted(idle), None);
    }

    #[test]
    fn the_heading_turns_from_the_drivelines_direction() {
        assert!((heading([-1.0, 0.0, 0.3])).abs() < 1e-6);
        assert!((heading([1.0, 0.0, 0.0]) - PI).abs() < 1e-6);
        assert!((heading([0.0, 1.0, 0.0]) + PI / 2.0).abs() < 1e-6);
        assert!((heading([0.0, -1.0, 0.0]) - PI / 2.0).abs() < 1e-6);
    }
}
