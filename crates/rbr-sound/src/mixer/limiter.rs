//! The mix's output limiter (ours): a look-ahead peak limiter that turns the whole mix down smoothly before a peak
//! instead of bending each sample past a knee, so a loud moment gets quieter without the distortion of a clipper.

use std::collections::VecDeque;

/// The most the output reaches, and the look-ahead, seconds.
const CEILING: f32 = 0.8;
const LOOK_AHEAD: f32 = 0.002;
/// Seconds to let go after one peak, which hides so short a dip, and after a loud while. With one release of 0.12 s for
/// both, each big stone took the engine and the road down with it, as a camera's microphone does.
const RELEASE: [f32; 2] = [0.015, 0.15];
/// The seconds of peaks that make a while: then it holds, as following them one by one would grate.
const LASTING: f32 = 0.08;

#[derive(Debug, Clone)]
pub(crate) struct Limiter {
    /// The frames not yet out, and the gain each one needs, as a rising run of (frame index, gain) whose front is
    /// the least within the look-ahead.
    delay: VecDeque<[f32; 2]>,
    least: VecDeque<(u64, f32)>,
    at: u64,
    /// The gain for the peaks one by one, and for the last while.
    now: f32,
    lately: f32,
    attack: f32,
    release: [f32; 2],
    lasting: f32,
}

impl Limiter {
    pub(crate) fn new(rate: u32) -> Limiter {
        let ahead = ((LOOK_AHEAD * rate as f32) as usize).max(1);
        let k = |seconds: f32| 1.0 - (-1.0 / (seconds * rate as f32)).exp();
        Limiter {
            delay: VecDeque::from(vec![[0.0; 2]; ahead]),
            least: VecDeque::new(),
            at: 0,
            now: 1.0,
            lately: 1.0,
            // Most of the way down within the look-ahead.
            attack: 1.0 - (-4.0 / ahead as f32).exp(),
            release: RELEASE.map(k),
            lasting: k(LASTING),
        }
    }

    /// The gain it is at (1 untouched).
    #[cfg(test)]
    pub(crate) fn gain(&self) -> f32 {
        self.now.min(self.lately)
    }

    /// Limits `out` in place, the look-ahead behind.
    pub(crate) fn run(&mut self, out: &mut [[f32; 2]]) {
        let ahead = self.delay.len() as u64;
        for frame in out {
            let peak = frame[0].abs().max(frame[1].abs());
            let need = if peak > CEILING { CEILING / peak } else { 1.0 };
            while self.least.back().is_some_and(|&(_, g)| g >= need) {
                self.least.pop_back();
            }
            self.least.push_back((self.at, need));
            while self.least.front().is_some_and(|&(i, _)| i + ahead < self.at) {
                self.least.pop_front();
            }
            self.at += 1;
            let target = self.least.front().map_or(1.0, |&(_, g)| g);
            self.now += (target - self.now) * if target < self.now { self.attack } else { self.release[0] };
            let k = if self.now < self.lately { self.lasting } else { self.release[1] };
            self.lately += (self.now - self.lately) * k;
            let gain = self.now.min(self.lately);
            self.delay.push_back(*frame);
            let late = self.delay.pop_front().unwrap_or_default();
            *frame = late.map(|s| s * gain);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_input_passes_late_and_untouched() {
        let mut l = Limiter::new(1000);
        let mut out = [[0.5, -0.25], [0.0; 2], [0.0; 2], [0.0; 2]];
        l.run(&mut out);
        assert_eq!(out[2], [0.5, -0.25]);
        assert_eq!(l.gain(), 1.0);
    }

    /// One hit ducks what plays under it for a moment only; a loud while is held down evenly.
    #[test]
    fn one_peak_lets_go_at_once_and_a_loud_while_does_not_pump() {
        let rate = 44100;
        let run = |peaks: &dyn Fn(usize) -> bool| {
            let mut l = Limiter::new(rate);
            (0..rate as usize)
                .map(|i| {
                    l.run(&mut [[if peaks(i) { 3.2 } else { 0.1 }; 2]]);
                    l.gain()
                })
                .collect::<Vec<f32>>()
        };
        let one = run(&|i| (10_000..10_040).contains(&i));
        let (least, after) = (one.iter().fold(1.0f32, |a, &g| a.min(g)), one[10_040 + 2205]);
        assert!(least < 0.3 && after > 0.8, "{least} {after}");
        // A peak every 20 ms: half a second in, the gain stays down between them.
        let many = run(&|i| i % 882 < 40);
        let late = &many[22_050..];
        let (low, high) = late.iter().fold((1.0f32, 0.0f32), |(l, h), &g| (l.min(g), h.max(g)));
        assert!(low < 0.3 && high < 0.6, "{low} {high}");
    }

    #[test]
    fn a_loud_burst_is_turned_down_smoothly_and_recovers() {
        let rate = 44100;
        let mut l = Limiter::new(rate);
        let mut out: Vec<[f32; 2]> =
            (0..rate as usize).map(|i| if (4410..8820).contains(&i) { [2.0, -2.0] } else { [0.5; 2] }).collect();
        l.run(&mut out);
        let peak = out.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
        assert!(peak < CEILING * 1.05, "{peak}");
        // No step bigger than the burst's own edge would give at the ceiling.
        let jump = out.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
        assert!(jump < 1.3, "{jump}");
        assert!((out[rate as usize - 1][0] - 0.5).abs() < 0.01);
    }
}
