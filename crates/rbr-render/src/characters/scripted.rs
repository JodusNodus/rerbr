//! The scripted events' pure parts (`notes/gameplay.md` "Scripted events"): the outside assistance's call and the bird
//! strike's host calls. [`super::Characters`] runs the bird strike on the stage's `run_birdstrike` items; the rescue
//! helicopter's dust is [`crate::rescue::dust`].
//!
//! - **Outside assistance.** `CCar::Assist8DF0` (0x4e8df0) emits `CSigOutsideAssistance` with a code. The frames carry
//!   no signal, so [`emitted`] reads the emit from the car's [`Assist`]: `Assist8DF0` arms the countdown with 0.5 s (30 s
//!   on its no-emit path), sets the flip flag and holds the controls for 4 s. What the player sees of
//!   it is ours ([`crate::recovery`]), not the game's five car-flip spectators and mode-13 camera.
//! - **Bird strike.** `run_birdstrike.lua` calls `app:PlaceCharacterAtCar(a, b, c)` and `app:Birdstrike()`
//!   ([`HostCall`]).

use glam::Vec3;
use rbr_recording::car::Assist;

/// `Assist8DF0`'s countdown on the emitting path (`0x3f000000`).
const ASSIST_COUNTDOWN: f32 = 0.5;

/// The code of the `CSigOutsideAssistance` the frames between `before` and `now` emitted: the countdown was armed again
/// (it only falls otherwise) with the emitting path's 0.5 s. The code is 1 with the flip flag, else `3 - Test1670()`: 2
/// with the controls held, else 3.
pub fn emitted(before: Assist, now: Assist) -> Option<u32> {
    if !(now.countdown > before.countdown && now.countdown <= ASSIST_COUNTDOWN) {
        return None;
    }
    Some(if now.flipped {
        1
    } else if now.held > 0.0 {
        2
    } else {
        3
    })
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
        Assist { countdown, flipped, held: 4.0 }
    }

    #[test]
    fn the_emit_is_the_countdown_armed_with_half_a_second() {
        let idle = Assist::default();
        // drive-rcv-help-corolla-34, post 1957: on its side.
        assert_eq!(emitted(idle, assist(0.493, true)), Some(1));
        // drive-rcv-stuck-206-64, post 2700.
        assert_eq!(emitted(idle, assist(0.493, false)), Some(2));
        assert_eq!(emitted(idle, Assist { held: 0.0, ..assist(0.5, false) }), Some(3));
        // The countdown falling, and the no-emit path's 30 s.
        assert_eq!(emitted(assist(0.493, true), assist(0.486, true)), None);
        assert_eq!(emitted(idle, assist(29.99, false)), None);
        assert_eq!(emitted(idle, idle), None);
    }

    #[test]
    fn the_heading_turns_from_the_drivelines_direction() {
        assert!((heading([-1.0, 0.0, 0.3])).abs() < 1e-6);
        assert!((heading([1.0, 0.0, 0.0]) - PI).abs() < 1e-6);
        assert!((heading([0.0, 1.0, 0.0]) + PI / 2.0).abs() < 1e-6);
        assert!((heading([0.0, -1.0, 0.0]) - PI / 2.0).abs() < 1e-6);
    }
}
