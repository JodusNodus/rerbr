//! The cabin round the driver (`crate::cabin`'s switch, ours): the panels throw every sound back from all sides within
//! milliseconds, so above a few hundred Hz the two ears hardly hear it in the same phase. The mix stood in the middle of
//! the head; here each ear's phases turn at notes of its own, and every note keeps its level in both (`notes/sound.md`
//! "Rally cabin").

use super::struck::Biquad;
use super::voices::Gain;

/// Where the phases turn: the first note, Hz, with one an octave up from each, how far the ears' notes are apart, as a
/// ratio, and how sharp they are. 13 stereo cabins have the two sides alike by 0.98 0.95 0.81 0.67 0.64 0.61 0.55 in the
/// octaves from 125 Hz, these by 1.00 1.00 0.87 0.66 0.69 0.66 0.64; both ears together lose 3.3 dB at most.
const FROM: f32 = 700.0;
const NOTES: usize = 5;
const APART: f32 = 1.15;
const SHARP: f32 = 3.0;
/// How fast it comes and goes with the camera, seconds.
const FOLLOW: f32 = 0.03;

#[derive(Debug, Clone)]
pub(super) struct Around {
    ears: [[Biquad; NOTES]; 2],
    k: f32,
    /// 1 in the car.
    pub inside: Gain,
}

impl Around {
    pub(super) fn new(rate: u32) -> Around {
        let rate = rate as f32;
        // The ears take turns with the higher note.
        let ear = |ear: usize| {
            std::array::from_fn(|k| {
                let apart = if (k + ear).is_multiple_of(2) { 1.0 } else { APART };
                Biquad::all_pass(rate, FROM * (1 << k) as f32 * apart, SHARP)
            })
        };
        Around { ears: [ear(0), ear(1)], k: 1.0 - (-1.0 / (FOLLOW * rate)).exp(), inside: Gain::default() }
    }

    pub(super) fn run(&mut self, out: &mut [[f32; 2]]) {
        if self.inside.target == 0.0 && self.inside.now < 1e-4 {
            return;
        }
        for frame in out {
            let inside = self.inside.next(self.k);
            for (ear, s) in self.ears.iter_mut().zip(frame) {
                let turned = ear.iter_mut().fold(*s, |s, note| note.run(s));
                *s += (turned - *s) * inside;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// A tone of `hz` in the car: how alike the ears hear it, and how loud each does.
    fn heard(hz: f32) -> (f32, [f32; 2]) {
        let mut around = Around::new(RATE);
        around.inside = Gain { now: 1.0, target: 1.0 };
        let mut out: Vec<[f32; 2]> =
            (0..RATE).map(|i| [(i as f32 / RATE as f32 * hz * std::f32::consts::TAU).sin(); 2]).collect();
        around.run(&mut out);
        let mean = |f: fn(&[f32; 2]) -> f32| out[4100..].iter().map(f).sum::<f32>() / 40_000.0;
        let loud = [mean(|f| f[0] * f[0]), mean(|f| f[1] * f[1])].map(f32::sqrt);
        (mean(|f| f[0] * f[1]) / (loud[0] * loud[1]), loud.map(|l| l * std::f32::consts::SQRT_2))
    }

    #[test]
    fn the_ears_part_above_the_low_notes_and_keep_every_note() {
        let alike =
            |from: usize, to: usize| (from..to).map(|k| heard(41.0 * k as f32).0).sum::<f32>() / (to - from) as f32;
        let (low, high) = (alike(2, 7), alike(36, 72));
        assert!(low > 0.95 && (0.5..0.8).contains(&high), "{low} {high}");
        for hz in [90.0, 310.0, 640.0, 750.0, 1210.0, 3170.0] {
            let [left, right] = heard(hz).1;
            assert!((left - 1.0).abs() < 0.01 && (right - 1.0).abs() < 0.01, "{hz} Hz: {left} {right}");
        }
    }

    #[test]
    fn outside_the_car_nothing_changes() {
        let mut out = vec![[0.3, -0.2]; 512];
        Around::new(RATE).run(&mut out);
        assert!(out.iter().all(|f| *f == [0.3, -0.2]));
    }
}
