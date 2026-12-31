//! An idling engine hunts (`super`): seven real ones wander by 0.8 to 3.5 % (the standard deviation) over a second or
//! two (`~/rerbr-dev/references/onboards`, `hunt.py`), where our engine model idles to the digit. What is heard only;
//! the needle and the physics keep their speed.

use rbr_recording::car::CarState;
use std::f32::consts::TAU;

/// How far it wanders: each of [`RATES`]' three waves, for 1 % of the engine's speed in all.
const HUNT: f32 = 0.008;
const RATES: [f32; 3] = [0.29, 0.47, 0.83];
/// It idles with the throttle under this, at up to the first of these times its idle speed; past the second it is driven.
const CLOSED: f32 = 0.05;
const IDLES: [f32; 2] = [1.3, 1.8];

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Idle {
    time: f32,
    /// How much of the wander is in, eased over [`EASE`] seconds.
    share: f32,
}

const EASE: f32 = 0.3;

impl Idle {
    /// `sound`, a step of `dt` seconds on, with the engine as it is heard; it idles at `idle_rpm`.
    pub(crate) fn step(&mut self, car: &CarState, idle_rpm: f32, dt: f32) -> CarState {
        let speed = car.engine.speed;
        let over = speed * 60.0 / TAU / idle_rpm;
        let idles = if car.engine.throttle < CLOSED { (IDLES[1] - over) / (IDLES[1] - IDLES[0]) } else { 0.0 };
        self.share += (idles.clamp(0.0, 1.0) - self.share) * (dt / EASE).min(1.0);
        self.time += dt;
        let wander: f32 = RATES.iter().map(|hz| (TAU * hz * self.time).sin()).sum();
        let mut heard = *car;
        heard.engine.speed = speed * (1.0 + HUNT * self.share * wander);
        heard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wander(rpm: f32, throttle: f32) -> f32 {
        let (mut idle, mut car) = (Idle::default(), CarState::default());
        (car.engine.speed, car.engine.throttle) = (rpm * TAU / 60.0, throttle);
        let heard: Vec<f32> =
            (0..6000).map(|_| idle.step(&car, 1000.0, 0.007).engine.speed * 60.0 / TAU / rpm - 1.0).collect();
        (heard.iter().map(|h| h * h).sum::<f32>() / heard.len() as f32).sqrt()
    }

    #[test]
    fn an_idling_engine_hunts_and_a_driven_one_does_not() {
        assert!((0.008..0.012).contains(&wander(1200.0, 0.0)), "{}", wander(1200.0, 0.0));
        assert!(wander(1200.0, 0.5) < 1e-5 && wander(3000.0, 0.0) < 1e-5);
    }

    #[test]
    fn a_stopped_engine_stays_stopped() {
        assert_eq!(Idle::default().step(&CarState::default(), 1000.0, 0.007).engine.speed, 0.0);
    }
}
