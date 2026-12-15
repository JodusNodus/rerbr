//! The car's own extras: the handbrake lever, the brakes' squeal and the radiator fan.
//!
//! - The lever ([`Extra::Handbrake`]): once each time the handbrake control passes [`PULL`], armed again under
//!   [`LET_GO`]. The lever alone: the tyres' skid is the tyre model's.
//! - The squeal ([`Extra::BrakeSqueal`]): race pads squeal on a light pedal at walking pace. By the brake pedal over
//!   [`SQUEAL_PEDAL`], rising over [`SQUEAL_RISE`] m/s and gone by [`SQUEAL_FALL`] m/s, followed over
//!   [`SQUEAL_TIME`] s so a stab at the pedal is no chirp.
//! - The fan ([`Extra::CoolingFan`]): after a drive (the car has passed [`FAN_DRIVEN`] m/s) it comes on
//!   [`FAN_WAIT`] s into a standstill and goes off above [`FAN_OFF`] m/s, where the air cools the radiator again.

use crate::extras::Extra;
use crate::voice::Command;

use super::{follow, play, ramp, Step};

const PULL: f32 = 0.5;
const LET_GO: f32 = 0.2;
const HANDBRAKE_GAIN: f32 = 0.7;
const SQUEAL_PEDAL: [f32; 2] = [0.05, 0.4];
const SQUEAL_RISE: [f32; 2] = [0.3, 1.5];
const SQUEAL_FALL: [f32; 2] = [5.0, 10.0];
const SQUEAL_TIME: f32 = 0.15;
const SQUEAL_GAIN: f32 = 0.3;
const FAN_DRIVEN: f32 = 15.0;
const FAN_WAIT: f32 = 3.0;
const FAN_OFF: f32 = 8.0;
const FAN_STILL: f32 = 0.5;
const FAN_TIME: f32 = 1.0;
const FAN_GAIN: f32 = 0.8;

/// The car cues' state between steps.
#[derive(Debug, Clone, Default)]
pub struct Car {
    pulled: bool,
    squeal: f32,
    driven: bool,
    still: f32,
    fan_on: bool,
    fan: f32,
}

impl Car {
    pub fn step(&mut self, at: &Step, out: &mut Vec<Command>) {
        let controls = at.context.controls;
        let speed = at.sound.speed.abs();
        if !self.pulled && controls.handbrake > PULL {
            out.push(play(Extra::Handbrake, HANDBRAKE_GAIN, 1.0));
        }
        self.pulled = controls.handbrake > if self.pulled { LET_GO } else { PULL };

        let squeal = ramp(SQUEAL_PEDAL, controls.brake) * ramp(SQUEAL_RISE, speed) * (1.0 - ramp(SQUEAL_FALL, speed));
        self.squeal = follow(self.squeal, squeal, at.dt, SQUEAL_TIME);
        let squeal = if self.squeal < 1e-3 { 0.0 } else { self.squeal };
        out.push(play(Extra::BrakeSqueal, SQUEAL_GAIN * squeal, 0.95 + 0.1 * ramp(SQUEAL_FALL, speed)));

        self.driven |= speed > FAN_DRIVEN;
        self.still = if speed < FAN_STILL { self.still + at.dt } else { 0.0 };
        self.fan_on = if self.fan_on { speed < FAN_OFF } else { self.driven && self.still > FAN_WAIT };
        self.fan = follow(self.fan, f32::from(u8::from(self.fan_on)), at.dt, FAN_TIME);
        let fan = if self.fan < 1e-3 { 0.0 } else { self.fan };
        out.push(play(Extra::CoolingFan, FAN_GAIN * fan, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use rbr_recording::sound::Sound;

    use super::super::tests::{gain, step};
    use super::*;
    use crate::context::{Context, Controls};
    use crate::world::Scene;

    fn run(car: &mut Car, speed: f32, controls: Controls, steps: usize) -> Vec<Command> {
        let (sound, scene) = (Sound { speed, ..Sound::default() }, Scene::default());
        let context = Context { controls, ..Context::default() };
        let mut out = Vec::new();
        for _ in 0..steps {
            out.clear();
            car.step(&step(&sound, &scene, &context), &mut out);
        }
        out
    }

    #[test]
    fn the_lever_clicks_once_a_pull() {
        let mut car = Car::default();
        let pull = Controls { handbrake: 1.0, ..Controls::default() };
        assert!(gain(&run(&mut car, 20.0, pull, 1), Extra::Handbrake).is_some());
        assert!(gain(&run(&mut car, 20.0, pull, 50), Extra::Handbrake).is_none(), "held");
        let half = Controls { handbrake: 0.3, ..Controls::default() };
        assert!(gain(&run(&mut car, 20.0, half, 1), Extra::Handbrake).is_none());
        assert!(gain(&run(&mut car, 20.0, pull, 1), Extra::Handbrake).is_none(), "not let go yet");
        run(&mut car, 20.0, Controls::default(), 1);
        assert!(gain(&run(&mut car, 20.0, pull, 1), Extra::Handbrake).is_some());
    }

    #[test]
    fn the_brakes_squeal_at_walking_pace_only() {
        let brake = Controls { brake: 0.5, ..Controls::default() };
        let squeal = |speed, controls| gain(&run(&mut Car::default(), speed, controls, 300), Extra::BrakeSqueal);
        assert!(squeal(3.0, brake).unwrap() > 0.9 * SQUEAL_GAIN);
        assert_eq!(squeal(3.0, Controls::default()), Some(0.0));
        assert_eq!(squeal(30.0, brake), Some(0.0));
        assert_eq!(squeal(0.0, brake), Some(0.0));
    }

    #[test]
    fn the_fan_comes_on_at_a_stop_after_a_drive() {
        let mut car = Car::default();
        let none = Controls::default();
        assert_eq!(gain(&run(&mut car, 0.0, none, 1000), Extra::CoolingFan), Some(0.0), "not driven yet");
        run(&mut car, 30.0, none, 10);
        assert_eq!(gain(&run(&mut car, 0.0, none, 200), Extra::CoolingFan), Some(0.0), "2 s into the stop");
        assert!(gain(&run(&mut car, 0.0, none, 600), Extra::CoolingFan).unwrap() > 0.9 * FAN_GAIN);
        assert!(gain(&run(&mut car, 5.0, none, 10), Extra::CoolingFan).unwrap() > 0.5 * FAN_GAIN, "pulling away");
        assert_eq!(gain(&run(&mut car, 20.0, none, 1000), Extra::CoolingFan), Some(0.0));
    }
}
