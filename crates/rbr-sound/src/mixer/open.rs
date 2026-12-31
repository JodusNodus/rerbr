//! The car from outside, in the open air (`crate::cabin`, ours): 1.02 plays the engine at its full level out to
//! 40 m and cuts the tyres there, so a car hardly comes or goes. Here its level follows the distance, the air takes the
//! top off, and the stones it throws land where it was, so they still fall beside the camera when it has gone
//! (`notes/sound.md` "Rally cabin").

use super::cabin::{rolled, scrub_power, size, thrown, Hiss, NONE};
use super::struck::{level, Metal, Noise, Struck, VARIED};
use super::studs::Studs;
use super::voices::Gain;
use crate::cabin::{Step, Wheel};

/// The car is at its full level this near, m (the chase camera's distance); past it its level falls by [`FALL`] of the
/// distance: as a point in the open falls by 1, less for the ground and the trees that throw it back.
pub(super) const NEAR: f32 = 7.0;
const FALL: f32 = 0.8;
/// The road under the car by ground, dB in the mix per band as the cabin's. In the recordings beside a road
/// (`~/rerbr-dev/references/trackside`, `exhaust.py`) the engine hides nearly all of it: gravel alone adds a rumble.
/// How far tarmac lies under the engine is a guess, 5 dB under studs.
const TARMAC: [f32; 5] = [NONE, -42.0, -37.0, -40.0, NONE];
const LOOSE: [f32; 5] = [NONE, -30.0, -35.0, -40.0, NONE];
const SNOW: [f32; 5] = [NONE, -33.0, -34.0, NONE, NONE];
/// One wheel's studs on tarmac at 28 m/s, dB, a guess: about 10 dB under the car as it passes. And where their top falls off, Hz.
const STUDS: f32 = -36.0;
const STUDS_TOP: f32 = 10_000.0;
/// The air's low-pass is this many Hz, over the distance in m.
const AIR: f32 = 4.0e5;
/// Outside no body stands between the engine and the ear: what it has over [`BARE_FROM`] Hz is raised by this much of itself, as our
/// loops have a cabin's top.
const BARE: f32 = 1.0;
const BARE_FROM: f32 = 3500.0;

pub(super) fn gain(distance: f32) -> f32 {
    (NEAR / distance.max(NEAR)).powf(FALL)
}

/// The ground a stone lands on.
const GROUND: Metal = Metal {
    rings: [
        (900.0, 0.01, 0.35),
        (1900.0, 0.007, 0.7),
        (3800.0, 0.005, 1.0),
        (7000.0, 0.004, 0.9),
        (11_000.0, 0.003, 0.5),
    ],
    q: 1.0,
    click: (4500.0, 0.8),
    top: 12_000.0,
    varied: VARIED,
};
/// The peak of the smallest stone's landing [`NEAR`] the camera, dB, and the seconds they fly.
const LANDS: f32 = -35.5;
const FLIGHT: f32 = 0.45;
/// A step, seconds, and the jump in the distance over one, m, that is a cut to another camera.
const STEP: f32 = 0.007;
const CUT: f32 = 5.0;

#[derive(Debug, Clone)]
pub(super) struct Open {
    rate: f32,
    distance: f32,
    /// The stones in the air, and the sum of the gains they land with.
    stones: f32,
    loud: f32,
    /// Until the next lands, in stones.
    wait: f32,
    noise: Noise,
    ground: [Struck; 2],
    road: Hiss,
    studs: [Studs; 4],
    /// The tyres' own level, by the distance and the player's volume.
    tyres: Gain,
    /// The air's filter for the tyres and for the engine, `None` before their first sample: the camera cuts to
    /// the outside in the middle of a sound, and a filter that starts at nothing there clicks.
    air: [Option<[f32; 2]>; 2],
    /// The engine under [`BARE_FROM`], likewise.
    bare: Option<[f32; 2]>,
}

impl Open {
    pub(super) fn new(rate: u32) -> Open {
        let rate = rate as f32;
        Open {
            rate,
            distance: NEAR,
            stones: 0.0,
            loud: 0.0,
            wait: 1.0,
            noise: Noise(0x4d2a_91c3),
            ground: [0x1b56_c4e9, 0x68e3_1da4].map(|seed| Struck::new(rate, &GROUND, seed)),
            road: Hiss::new(rate, 0x2f6d_80b3),
            studs: [0, 1, 2, 3].map(|k| Studs::new(rate, STUDS_TOP, 0x77e1_0b2f + 4409 * k)),
            tyres: Gain::default(),
            air: Default::default(),
            bare: None,
        }
    }

    /// The car `distance` m from the camera, the tyres at the player's `volume`.
    pub(super) fn step(&mut self, step: &Step, distance: f32, volume: f32) {
        if (distance - self.distance).abs() > CUT {
            (self.stones, self.loud) = (0.0, 0.0);
        }
        self.distance = distance;
        // Ice falls into the snow without a sound.
        let more = step.wheels.iter().map(|w| thrown(&Wheel { snow: 0.0, ..*w })).sum::<f32>() * STEP;
        self.stones += more;
        self.loud += more * gain(distance) * volume;
        for (band, to) in self.road.gains.iter_mut().enumerate() {
            let [tarmac, loose, snow] = [TARMAC, LOOSE, SNOW].map(|road| level(road[band]).powi(2));
            let ground = |w: &Wheel| (1.0 - w.loose - w.snow).max(0.0) * tarmac + w.loose * loose + w.snow * snow;
            let power = |w: &Wheel| ground(w) * rolled(w, band).powi(2) + scrub_power(w, band);
            to.target = (step.wheels.iter().map(power).sum::<f32>() / 4.0).sqrt();
        }
        self.studs.iter_mut().zip(&step.wheels).for_each(|(studs, wheel)| studs.aim(wheel, STUDS));
        self.tyres.target = gain(distance) * volume;
    }

    /// Adds the road and the studs to the tyres' `layer`.
    pub(super) fn roll(&mut self, layer: &mut [[f32; 2]]) {
        let [k, patch] = Hiss::rates(self.rate);
        for frame in layer {
            let studs: f32 = self.studs.iter_mut().map(|studs| studs.next(k)).sum();
            let rolls = (self.road.next(k, patch) + studs) * self.tyres.next(k);
            *frame = frame.map(|s| s + rolls);
        }
    }

    /// Gives the engine's `layer` the top a cabin keeps from it.
    pub(super) fn bare(&mut self, layer: &mut [[f32; 2]]) {
        let k = 1.0 - (-std::f32::consts::TAU * BARE_FROM / self.rate).exp();
        let Some(&first) = layer.first() else { return };
        let bare = self.bare.get_or_insert(first);
        for frame in layer {
            for (low, s) in bare.iter_mut().zip(frame) {
                *low += (*s - *low) * k;
                *s += (*s - *low) * BARE;
            }
        }
    }

    /// Takes the top off a layer of the car (0 the tyres, 1 the engine).
    pub(super) fn air(&mut self, of: usize, layer: &mut [[f32; 2]]) {
        let k = 1.0 - (-std::f32::consts::TAU * AIR / self.distance.max(1.0) / self.rate).exp();
        let Some(&first) = layer.first() else { return };
        let low = self.air[of].get_or_insert(first);
        for frame in layer {
            for (low, s) in low.iter_mut().zip(frame) {
                *low += (*s - *low) * k;
                *s = *low;
            }
        }
    }

    /// Adds the stones landing.
    pub(super) fn add(&mut self, out: &mut [[f32; 2]]) {
        for frame in out {
            self.wait -= self.stones / FLIGHT / self.rate;
            if self.wait <= 0.0 {
                self.wait = -self.noise.share().ln();
                let loud = self.loud / self.stones.max(1.0);
                let side = usize::from(self.noise.next() > 0.0);
                self.ground[side].hit(level(LANDS) * loud * size(&mut self.noise), 0.0);
                self.stones = (self.stones - 1.0).max(0.0);
                self.loud = (self.loud - loud).max(0.0);
            }
            let [left, right] = [self.ground[0].next(), self.ground[1].next()];
            // Each side is heard a little in the other ear.
            frame[0] += left + 0.4 * right;
            frame[1] += right + 0.4 * left;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    fn power(open: &mut Open, seconds: f32) -> f32 {
        let mut out = vec![[0.0; 2]; (RATE as f32 * seconds) as usize];
        open.add(&mut out);
        out.iter().map(|f| f[0].powi(2) + f[1].powi(2)).sum::<f32>() / out.len() as f32
    }

    #[test]
    fn a_car_falls_off_by_its_distance_past_the_chase_camera() {
        assert_eq!((gain(2.0), gain(NEAR)), (1.0, 1.0));
        let db = |d: f32| 20.0 * gain(d).log10();
        assert!((-17.5..-15.5).contains(&db(75.0)), "{}", db(75.0));
    }

    /// A cut to an outside camera in the middle of a loud wave leaves its first sample where it was.
    #[test]
    fn a_cut_outside_does_not_click() {
        let mut open = Open::new(RATE);
        let mut layer = vec![[0.5; 2]; 64];
        open.bare(&mut layer);
        open.air(1, &mut layer);
        assert!(layer.iter().all(|frame| frame.iter().all(|s| (s - 0.5).abs() < 1e-3)), "{:?}", &layer[..4]);
    }

    /// Stones thrown beside the camera land after the car has left; those thrown far off are not heard.
    #[test]
    fn stones_land_where_they_were_thrown() {
        let wheel = Wheel { speed: 25.0, loose: 1.0, ..Wheel::default() };
        let step = Step { speed: 25.0, wheels: [wheel; 4], ..Step::default() };
        let thrown_at = |from: f32| {
            let mut open = Open::new(RATE);
            (0..140).for_each(|k| open.step(&step, from + 0.17 * k as f32, 1.0));
            open
        };
        let mut open = thrown_at(NEAR);
        let near = power(&mut open, 0.3);
        assert!(near > 0.0);
        // They run out.
        power(&mut open, 5.0);
        assert!(power(&mut open, 0.3) < near / 100.0);
        assert!(power(&mut thrown_at(200.0), 0.3) < near / 20.0);
    }

    /// Every ground and the studs are heard outside, quieter far off, gravel over tarmac.
    #[test]
    fn the_road_is_heard_from_beside_it() {
        let rolls = |wheel: Wheel, distance: f32| {
            let mut open = Open::new(RATE);
            open.step(&Step { wheels: [wheel; 4], ..Step::default() }, distance, 1.0);
            let mut layer = vec![[0.0; 2]; RATE as usize];
            open.roll(&mut layer);
            layer.iter().map(|f| f[0].powi(2)).sum::<f32>() / layer.len() as f32
        };
        let tarmac = Wheel { speed: 25.0, ..Wheel::default() };
        let gravel = Wheel { loose: 1.0, ..tarmac };
        for wheel in [tarmac, gravel, Wheel { snow: 1.0, ..tarmac }] {
            assert!(rolls(wheel, NEAR) > 10.0 * rolls(wheel, 75.0) && rolls(wheel, 75.0) > 0.0);
        }
        let sliding = |wheel| rolls(Wheel { scrub: 1.0, ..wheel }, NEAR);
        assert!(sliding(gravel) > 2.0 * rolls(gravel, NEAR));
        assert_eq!(sliding(tarmac), rolls(tarmac, NEAR));
        assert!(rolls(gravel, NEAR) > 2.0 * rolls(tarmac, NEAR));
        assert!(rolls(Wheel { studs: 1.0, ..tarmac }, NEAR) > 2.0 * rolls(tarmac, NEAR));
        assert_eq!(rolls(Wheel::default(), NEAR), 0.0);
    }

    #[test]
    fn outside_the_engine_has_its_top() {
        let raised = |hz: f32| {
            let mut layer: Vec<[f32; 2]> =
                (0..4410).map(|i| [(i as f32 * std::f32::consts::TAU * hz / RATE as f32).sin(); 2]).collect();
            Open::new(RATE).bare(&mut layer);
            10.0 * (layer[441..].iter().map(|f| f[0].powi(2)).sum::<f32>() / 3969.0 * 2.0).log10()
        };
        let [low, middle, top] = [500.0, 4000.0, 8000.0].map(raised);
        assert!(low < 0.5 && (3.0..5.0).contains(&middle) && (4.0..6.1).contains(&top), "{low} {middle} {top}");
    }

    #[test]
    fn the_air_takes_the_top_off_far_away() {
        let kept = |distance: f32| {
            let mut open = Open::new(RATE);
            open.step(&Step::default(), distance, 1.0);
            let mut layer: Vec<[f32; 2]> =
                (0..4410).map(|i| [(i as f32 * std::f32::consts::TAU * 8000.0 / RATE as f32).sin(); 2]).collect();
            open.air(1, &mut layer);
            layer[441..].iter().map(|f| f[0].powi(2)).sum::<f32>() / 3969.0 * 2.0
        };
        assert!(kept(7.0) > 0.8 && kept(75.0) < 0.45, "{} {}", kept(7.0), kept(75.0));
    }
}
