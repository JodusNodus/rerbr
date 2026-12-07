//! Ours: the cockpit rattling, the cage and the dashboard shaken by the road (`Loop::CabinRattle`; 1.02 has no such
//! sound). Heard in the car only, from our set's loop (`data::CarBank::cabin_rattle`; the retail bank has none, so
//! nothing is commanded and the mix stays as it was). Pure: one gain and pitch a step.
//!
//! The level follows the speed ([`SPEED`]) and how rough the road is: the four struts' mean speed (`Sound::
//! strut_velocity`, m/s), followed at once on a rise and falling with [`RELEASE`], from [`ROUGH`]'s first (a smooth
//! road; the loop at [`SMOOTH`] of its level) to its second. Measured in the car at speed (the ReRBR standalone
//! renders of the v6 gravel 206, the v6 tarmac Impreza and the arctic snow drive): 0.05 to 0.10 m/s on tarmac and
//! snow, 0.10 to 0.15 on gravel, 0.2 to 0.3 over bumps and landings.

use rbr_recording::sound::Sound;

use crate::voice::{Command, Loop};

/// The loop's gain at full speed on the roughest road: about 12 dB under an in-car mix.
const GAIN: f32 = 0.35;
/// The speed range, m/s (7 to 72 km/h), over which the rattle rises.
const SPEED: [f32; 2] = [2.0, 20.0];
/// The struts' mean speed, m/s, from a smooth road to the roughest.
const ROUGH: [f32; 2] = [0.04, 0.25];
/// The loop's share on a smooth road.
const SMOOTH: f32 = 0.3;
/// The roughness falls with this time constant, s, so one bump is not a burst.
const RELEASE: f32 = 0.3;
/// The pitch, from the first at standstill to the second at [`PITCH_TOP`] m/s.
const PITCH: [f32; 2] = [0.9, 1.1];
const PITCH_TOP: f32 = 30.0;

fn ramp([from, to]: [f32; 2], x: f32) -> f32 {
    ((x - from) / (to - from)).clamp(0.0, 1.0)
}

/// The rattle's state between steps.
#[derive(Debug, Clone, Default)]
pub struct Rattle {
    /// Whether the bank has the loop: without it nothing is commanded.
    on: bool,
    rough: f32,
}

impl Rattle {
    pub fn new(on: bool) -> Rattle {
        Rattle { on, rough: 0.0 }
    }

    /// The loop's command for a step of `dt` seconds, `inside` with the camera in the car.
    pub fn step(&mut self, sound: &Sound, inside: bool, dt: f32) -> Option<Command> {
        if !self.on {
            return None;
        }
        let struts = sound.strut_velocity.iter().map(|v| v.abs()).sum::<f32>() / 4.0;
        self.rough = if struts.is_nan() || struts < self.rough { self.rough * (-dt / RELEASE).exp() } else { struts };
        let speed = sound.speed.abs();
        let rough = SMOOTH + (1.0 - SMOOTH) * ramp(ROUGH, self.rough);
        let gain = if inside { GAIN * ramp(SPEED, speed) * rough } else { 0.0 };
        let pitch = PITCH[0] + (PITCH[1] - PITCH[0]) * (speed / PITCH_TOP).clamp(0.0, 1.0);
        Some(Command::Loop { voice: Loop::CabinRattle, gain, pitch })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain(c: Option<Command>) -> f32 {
        match c {
            Some(Command::Loop { voice: Loop::CabinRattle, gain, .. }) => gain,
            other => panic!("{other:?}"),
        }
    }

    fn at(speed: f32, strut: f32) -> Sound {
        Sound { speed, strut_velocity: [strut; 4], ..Sound::default() }
    }

    #[test]
    fn without_the_loop_nothing_is_commanded() {
        assert_eq!(Rattle::new(false).step(&at(20.0, 0.3), true, 0.01), None);
    }

    #[test]
    fn it_rattles_in_the_car_by_speed_and_roughness() {
        let mut r = Rattle::new(true);
        assert_eq!(gain(r.step(&at(0.0, 0.3), true, 0.01)), 0.0);
        assert_eq!(gain(r.step(&at(20.0, 0.3), false, 0.01)), 0.0);
        let rough = gain(r.step(&at(20.0, 0.3), true, 0.01));
        assert!((rough - GAIN).abs() < 1e-6);
        // A smooth road: the roughness falls to it, the loop to its smooth share.
        let mut smooth = 0.0;
        for _ in 0..500 {
            smooth = gain(r.step(&at(20.0, 0.0), true, 0.01));
        }
        assert!((smooth - GAIN * SMOOTH).abs() < 1e-3, "{smooth}");
        let slow = gain(r.step(&at(11.0, 0.0), true, 0.01));
        assert!(slow > 0.0 && slow < smooth);
    }

    #[test]
    fn one_bump_falls_away() {
        let mut r = Rattle::new(true);
        let bump = gain(r.step(&at(20.0, 0.3), true, 0.01));
        let after = gain(r.step(&at(20.0, 0.0), true, RELEASE));
        assert!(after < bump && after > GAIN * SMOOTH);
    }
}
