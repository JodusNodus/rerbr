//! A flat tyre in the cabin's sound (ours, `notes/sound.md` "A flat tyre"). In the recordings
//! (`~/rerbr-dev/references/flats`) a car on a flat tyre sounds as a whole one while the tyre holds together. Once it
//! has come apart, its rags beat the road with every turn of the wheel, and on loose ground the bare rim ploughs. Pure.

use rbr_recording::car;
use rbr_recording::WHEELS;

use crate::cabin::Wheel;
use crate::cues::ramp;

/// The share of its air a tyre has lost when running on it takes it apart, and the metres that starts and ends at.
const LIMP: f32 = 0.8;
const APART: [f32; 2] = [1000.0, 3000.0];
/// The load on a rim that sounds the most, N (the sparks').
pub(crate) const FULL_LOAD: f32 = 2000.0;

/// How far each wheel has run on a tyre without air, m.
#[derive(Debug, Clone, Default)]
pub(crate) struct Flats([f32; WHEELS]);

impl Flats {
    /// Gives the cabin's `wheels` of a step of `dt` seconds what is left of the `car`'s tyres.
    pub(crate) fn step(&mut self, car: &[car::Wheel; WHEELS], wheels: &mut [Wheel; WHEELS], dt: f32) {
        for ((run, flat), wheel) in self.0.iter_mut().zip(car).zip(wheels) {
            *run = if flat.air_lost > LIMP { *run + wheel.speed * dt } else { 0.0 };
            wheel.torn = ramp(APART, *run);
            wheel.rim = wheel.torn * ramp([0.0, FULL_LOAD], flat.rim_load);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tyre_comes_apart_as_it_runs_without_air() {
        let mut flats = Flats::default();
        let mut run = |lost, seconds| {
            let mut wheels = [Wheel { speed: 20.0, ..Wheel::default() }; WHEELS];
            let mut car = [car::Wheel::default(); WHEELS];
            (car[1].air_lost, car[1].rim_load) = (lost, FULL_LOAD / 2.0);
            flats.step(&car, &mut wheels, seconds);
            assert_eq!((wheels[0].torn, wheels[0].rim), (0.0, 0.0), "a whole tyre");
            (wheels[1].torn, wheels[1].rim)
        };
        assert_eq!(run(0.5, 500.0), (0.0, 0.0), "air left");
        assert_eq!(run(1.0, 50.0), (0.0, 0.0), "the first kilometre");
        assert_eq!(run(1.0, 50.0), (0.5, 0.25));
        assert_eq!(run(1.0, 500.0), (1.0, 0.5));
        assert_eq!(run(0.0, 1.0), (0.0, 0.0), "a new tyre");
    }
}
