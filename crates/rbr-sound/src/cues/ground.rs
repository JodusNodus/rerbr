//! The ground's extras: the tyres in mud ([`Extra::Mud`]).
//!
//! Each wheel on the ground adds its share in mud (`Context::mud`: wet dirt under it, as the renderer's ground
//! reads the surface) times its speed over [`MUD_SPEED`] m/s; the shares add up by power, two wheels fully in mud
//! being the whole loop, and the pitch rises with the car's speed.

use crate::extras::Extra;
use crate::tyre;
use crate::voice::Command;

use super::{play, ramp, Step};

const MUD_SPEED: [f32; 2] = [1.0, 15.0];
const MUD_GAIN: f32 = 0.8;
const MUD_PITCH: [f32; 2] = [0.85, 1.2];
const MUD_PITCH_TOP: f32 = 25.0;

pub fn step(at: &Step, out: &mut Vec<Command>) {
    let power: f32 = (0..4)
        .filter_map(|w| {
            let (speed, _) = tyre::contact(&at.sound.tyres[w])?;
            Some((at.context.mud[w].clamp(0.0, 1.0) * ramp(MUD_SPEED, speed.abs())).powi(2))
        })
        .sum();
    let pitch = MUD_PITCH[0] + (MUD_PITCH[1] - MUD_PITCH[0]) * (at.sound.speed.abs() / MUD_PITCH_TOP).min(1.0);
    out.push(play(Extra::Mud, MUD_GAIN * (power / 2.0).sqrt().min(1.0), pitch));
}

#[cfg(test)]
mod tests {
    use rbr_recording::sound::Sound;

    use super::super::tests::{gain, step as at};
    use super::*;
    use crate::context::Context;
    use crate::world::Scene;

    fn mud(mud: [f32; 4], speed: f32, contact: u32) -> f32 {
        let mut sound = Sound { speed, ..Sound::default() };
        for block in &mut sound.tyres {
            (block[0x17], block[9]) = (contact, speed.to_bits());
        }
        let context = Context { mud, ..Context::default() };
        let mut out = Vec::new();
        step(&at(&sound, &Scene::default(), &context), &mut out);
        gain(&out, Extra::Mud).unwrap()
    }

    #[test]
    fn mud_sounds_under_moving_wheels_on_the_ground() {
        assert_eq!(mud([0.0; 4], 20.0, 1), 0.0);
        assert_eq!(mud([1.0; 4], 0.0, 1), 0.0);
        assert_eq!(mud([1.0; 4], 20.0, 0), 0.0, "in the air");
        assert_eq!(mud([1.0; 4], 20.0, 1), MUD_GAIN);
        let two = mud([1.0, 1.0, 0.0, 0.0], 20.0, 1);
        let one = mud([1.0, 0.0, 0.0, 0.0], 20.0, 1);
        assert!(two == MUD_GAIN && one < two && one > 0.5 * two);
    }
}
