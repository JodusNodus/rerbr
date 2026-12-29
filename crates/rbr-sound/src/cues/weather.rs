//! The weather's and the roadside's extras: the air around the cabin, the rain outside, thunder and the woods.
//!
//! - The cabin's air ([`Extra::CabinWind`], heard in the car): over 1.02's wind voice (`world::cabin_wind`, the
//!   low rush through the cabin low-pass) the hiss at the seals, rising over [`WIND_KMH`] km/h.
//! - The rain outside ([`Extra::OutsideRain`], silent in the car, where `world::cabin_rain` plays): with rain
//!   falling, by the square root of its amount (drops add up by power), over 1.02's synthesised stream.
//! - Thunder ([`Extra::Thunder`]): in heavy rain only ([`THUNDER_RAIN`]), the first after [`THUNDER_FIRST`] s and
//!   then every [`THUNDER_EVERY`] s, each at its own level and side, from the cue's own seeded numbers.
//! - The woods ([`Extra::Forest`]): the bed of birds and air where the roadside is wooded (`Context::woods`),
//!   followed over [`WOODS_TIME`] s; silent in rain or snow, by night and in winter (`Context::birdless`). Birds do
//!   not sing on beside a rally car at speed: with it within [`HUSH_NEAR`] of the camera and over [`HUSH_SPEED`] the
//!   bed falls to [`HUSHED`].

use crate::engine::Rng;
use crate::extras::Extra;
use crate::voice::Command;

use super::{distance, follow, play, ramp, Step};

const WIND_KMH: [f32; 2] = [30.0, 160.0];
const WIND_GAIN: f32 = 0.8;
const WIND_PITCH: [f32; 2] = [0.9, 1.15];
const RAIN_GAIN: f32 = 0.5;
const THUNDER_RAIN: f32 = 100.0;
const THUNDER_FIRST: [f32; 2] = [15.0, 45.0];
const THUNDER_EVERY: [f32; 2] = [30.0, 90.0];
const THUNDER_GAIN: [f32; 2] = [0.4, 1.0];
const THUNDER_SIDE: f32 = 0.6;
const WOODS_TIME: f32 = 2.0;
const WOODS_GAIN: f32 = 0.7;
/// The car hushes the woods over these m/s, wholly within the first of these metres from the camera and not at all past
/// the second; what is left of them (12 dB down).
const HUSH_NEAR: [f32; 2] = [15.0, 80.0];
const HUSH_SPEED: [f32; 2] = [3.0, 20.0];
const HUSHED: f32 = 0.25;

/// The weather cues' state between steps.
#[derive(Debug, Clone)]
pub struct Weather {
    rng: Rng,
    /// Seconds to the next thunder; `None` before the first is drawn.
    thunder: Option<f32>,
    woods: f32,
}

impl Default for Weather {
    fn default() -> Weather {
        Weather { rng: Rng::new(0x7d0e), thunder: None, woods: 0.0 }
    }
}

impl Weather {
    /// A draw from 0 to 1.
    fn draw(&mut self) -> f32 {
        self.rng.rand() as f32 / 32767.0
    }

    pub fn step(&mut self, at: &Step, out: &mut Vec<Command>) {
        let wind = ramp(WIND_KMH, at.car.speed.abs() * 3.6);
        let pitch = WIND_PITCH[0] + (WIND_PITCH[1] - WIND_PITCH[0]) * wind;
        out.push(play(Extra::CabinWind, WIND_GAIN * wind, pitch));

        out.push(play(Extra::OutsideRain, RAIN_GAIN * (at.sky.rain * 0.01).clamp(0.0, 1.0).sqrt(), 1.0));

        if at.sky.rain >= THUNDER_RAIN {
            let span = |[from, to]: [f32; 2], x: f32| from + (to - from) * x;
            let left = match self.thunder {
                Some(left) => left - at.dt,
                None => span(THUNDER_FIRST, self.draw()),
            };
            self.thunder = Some(if left > 0.0 {
                left
            } else {
                let (gain, side) = (span(THUNDER_GAIN, self.draw()), (self.draw() * 2.0 - 1.0) * THUNDER_SIDE);
                out.push(Command::Extra { extra: Extra::Thunder, gain, pitch: 1.0, pan: side });
                span(THUNDER_EVERY, self.draw())
            });
        }

        let near = 1.0 - ramp(HUSH_NEAR, distance(at.scene.listener, at.scene.car));
        let hush = 1.0 - (1.0 - HUSHED) * near * ramp(HUSH_SPEED, at.car.speed.abs());
        let silent = at.context.birdless || at.sky.precipitation > 0.0;
        let woods = if silent { 0.0 } else { at.context.woods.clamp(0.0, 1.0) * hush };
        self.woods = follow(self.woods, woods, at.dt, WOODS_TIME);
        let woods = if self.woods < 1e-3 { 0.0 } else { self.woods };
        out.push(play(Extra::Forest, WOODS_GAIN * woods, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use rbr_recording::car::CarState;

    use super::super::tests::{gain, step};
    use super::*;
    use crate::context::Context;
    use crate::world::{Scene, Sky};

    fn run(weather: &mut Weather, speed: f32, sky: Sky, woods: f32, dt: f32) -> Vec<Command> {
        let (state, scene) = (CarState { speed, ..CarState::default() }, Scene::default());
        let context = Context { woods, ..Context::default() };
        let mut out = Vec::new();
        weather.step(&Step { sky, dt, ..step(&state, &scene, &context) }, &mut out);
        out
    }

    #[test]
    fn the_cabin_air_rises_with_speed() {
        let wind =
            |kmh: f32| gain(&run(&mut Weather::default(), kmh / 3.6, Sky::default(), 0.0, 0.01), Extra::CabinWind);
        assert_eq!(wind(20.0), Some(0.0));
        assert!(wind(100.0).unwrap() > 0.0 && wind(100.0) < wind(150.0));
        assert_eq!(wind(200.0), Some(WIND_GAIN));
    }

    #[test]
    fn rain_falls_outside_and_thunder_comes_in_heavy_rain_only() {
        let sky = |amount| Sky { cloud: 3, rain: amount, precipitation: amount };
        let thunders = |amount| {
            let mut weather = Weather::default();
            (0..3000).filter(|_| gain(&run(&mut weather, 0.0, sky(amount), 0.0, 0.1), Extra::Thunder).is_some()).count()
        };
        // Five minutes: none in light rain, one every 30 to 90 s in heavy rain.
        assert_eq!(thunders(50.0), 0);
        assert!((3..=10).contains(&thunders(100.0)), "{}", thunders(100.0));
        assert_eq!(thunders(100.0), thunders(100.0), "the same every run");
        let rain =
            |amount| gain(&run(&mut Weather::default(), 0.0, sky(amount), 0.0, 0.01), Extra::OutsideRain).unwrap();
        assert!(rain(0.0) == 0.0 && rain(50.0) > 0.0 && rain(50.0) < rain(100.0) && rain(100.0) == RAIN_GAIN);
    }

    #[test]
    fn the_woods_sing_in_dry_weather() {
        let woods = |sky| {
            let mut weather = Weather::default();
            (0..2000).map(|_| gain(&run(&mut weather, 0.0, sky, 1.0, 0.01), Extra::Forest).unwrap()).last().unwrap()
        };
        assert!(woods(Sky::default()) > 0.99 * WOODS_GAIN);
        assert_eq!(woods(Sky { cloud: 2, rain: 0.0, precipitation: 50.0 }), 0.0, "snow");
        let night = Context { woods: 1.0, birdless: true, ..Context::default() };
        let (state, scene, mut out) = (CarState::default(), Scene::default(), Vec::new());
        Weather::default().step(&Step { dt: 10.0, ..step(&state, &scene, &night) }, &mut out);
        assert_eq!(gain(&out, Extra::Forest), Some(0.0), "night");
    }

    #[test]
    fn a_car_at_speed_hushes_the_woods_about_it() {
        let woods = |speed, away| {
            let scene = Scene { car: [away, 0.0, 0.0], ..Scene::default() };
            let (state, context) =
                (CarState { speed, ..CarState::default() }, Context { woods: 1.0, ..Context::default() });
            let mut weather = Weather::default();
            let mut out = Vec::new();
            (0..2000).for_each(|_| weather.step(&Step { dt: 0.01, ..step(&state, &scene, &context) }, &mut out));
            gain(&out[out.len() - 3..], Extra::Forest).unwrap()
        };
        assert!(woods(0.0, 6.0) > 0.99 * WOODS_GAIN && woods(30.0, 100.0) > 0.99 * WOODS_GAIN);
        assert!((woods(30.0, 6.0) / WOODS_GAIN - HUSHED).abs() < 0.01);
    }
}
