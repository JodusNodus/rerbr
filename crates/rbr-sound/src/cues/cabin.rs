//! The cabin's extras: the cockpit rattling, the cage and the dashboard shaken by the road
//! ([`Extra::CabinRattle`], heard in the car only).
//!
//! The level follows the speed ([`SPEED`]) and how rough the road is: the four struts' mean speed (`Sound::
//! strut_velocity`, m/s), followed at once on a rise and falling with [`RELEASE`], from [`ROUGH`]'s first (a smooth
//! road; the loop at [`SMOOTH`] of its level) to its second. Measured in the car at speed (the ReRBR standalone
//! renders of the v6 gravel 206, the v6 tarmac Impreza and the arctic snow drive): 0.05 to 0.10 m/s on tarmac and
//! snow, 0.10 to 0.15 on gravel, 0.2 to 0.3 over bumps and landings.

use crate::extras::Extra;
use crate::voice::Command;

use super::{follow, play, ramp, struts, Step};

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

/// The rattle's state between steps.
#[derive(Debug, Clone, Default)]
pub struct Cabin {
    rough: f32,
}

impl Cabin {
    pub fn step(&mut self, at: &Step, out: &mut Vec<Command>) {
        let now = struts(at.sound);
        self.rough = if now < self.rough { follow(self.rough, 0.0, at.dt, RELEASE) } else { now };
        let speed = at.sound.speed.abs();
        let rough = SMOOTH + (1.0 - SMOOTH) * ramp(ROUGH, self.rough);
        let pitch = PITCH[0] + (PITCH[1] - PITCH[0]) * (speed / PITCH_TOP).clamp(0.0, 1.0);
        out.push(play(Extra::CabinRattle, GAIN * ramp(SPEED, speed) * rough, pitch));
    }
}

#[cfg(test)]
mod tests {
    use rbr_recording::sound::{Sound, Wheel};

    use super::super::tests::{gain, step};
    use super::*;
    use crate::context::Context;
    use crate::world::Scene;

    fn rattle(cabin: &mut Cabin, speed: f32, strut: f32, dt: f32) -> f32 {
        let sound =
            Sound { speed, wheels: [Wheel { strut_velocity: strut, ..Wheel::default() }; 4], ..Sound::default() };
        let mut out = Vec::new();
        cabin.step(&Step { dt, ..step(&sound, &Scene::default(), &Context::default()) }, &mut out);
        gain(&out, Extra::CabinRattle).unwrap()
    }

    #[test]
    fn it_rattles_by_speed_and_roughness() {
        let mut cabin = Cabin::default();
        assert_eq!(rattle(&mut cabin, 0.0, 0.3, 0.01), 0.0);
        let rough = rattle(&mut cabin, 20.0, 0.3, 0.01);
        assert!((rough - GAIN).abs() < 1e-6);
        // A smooth road: the roughness falls to it, the loop to its smooth share.
        let smooth = (0..500).map(|_| rattle(&mut cabin, 20.0, 0.0, 0.01)).last().unwrap();
        assert!((smooth - GAIN * SMOOTH).abs() < 1e-3, "{smooth}");
        let slow = rattle(&mut cabin, 11.0, 0.0, 0.01);
        assert!(slow > 0.0 && slow < smooth);
    }

    #[test]
    fn one_bump_falls_away() {
        let mut cabin = Cabin::default();
        let bump = rattle(&mut cabin, 20.0, 0.3, 0.01);
        let after = rattle(&mut cabin, 20.0, 0.0, RELEASE);
        assert!(after < bump && after > GAIN * SMOOTH);
    }
}
