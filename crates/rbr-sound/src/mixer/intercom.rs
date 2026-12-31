//! The co-driver over the helmets' intercom (ours, an option): only the band it carries. In ten onboards with the
//! intercom wired in (`~/rerbr-dev/references/onboards`, `voice.py`) the voices lose 20 to 40 dB under 250 Hz and as
//! much over 5 kHz and are not squashed: loud and quiet words are as far apart as in our recordings, so nothing else is
//! done to them.

use super::struck::Biquad;

/// Where the microphone starts to hear and where the line ends, Hz.
const FROM: f32 = 630.0;
const TO: f32 = 4500.0;
/// The two low-passes' resonances: together a fourth-order Butterworth.
const STEEP: [f32; 2] = [0.541, 1.307];
/// Brings the voice back to the loudness it had.
const MAKE_UP: f32 = 1.5;

#[derive(Debug, Clone)]
pub(crate) struct Intercom {
    rate: f32,
    bands: [Biquad; 3],
}

impl Intercom {
    pub(crate) fn new(rate: u32) -> Intercom {
        let rate = rate as f32;
        let [a, b] = STEEP.map(|q| Biquad::low_pass(rate, TO, q));
        Intercom { rate, bands: [Biquad::high_pass(rate, FROM, std::f32::consts::FRAC_1_SQRT_2), a, b] }
    }

    /// The next word starts from silence.
    pub(super) fn rest(&mut self) {
        *self = Intercom::new(self.rate as u32);
    }

    /// Sends the voice in `layer` over the line, the same in both ears.
    pub(super) fn run(&mut self, layer: &mut [[f32; 2]]) {
        for frame in layer {
            let voice = 0.5 * (frame[0] + frame[1]) * MAKE_UP;
            *frame = [self.bands.iter_mut().fold(voice, |x, band| band.run(x)); 2];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a tone at `hz` comes out as, dB.
    fn level(hz: f32) -> f32 {
        let mut line = Intercom::new(48_000);
        let mut tone: Vec<[f32; 2]> =
            (0..48_000).map(|i| [(std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin(); 2]).collect();
        line.run(&mut tone);
        let power = tone[24_000..].iter().map(|f| f[0] * f[0]).sum::<f32>() / 24_000.0;
        10.0 * (2.0 * power).log10()
    }

    #[test]
    fn the_line_carries_only_the_voices_middle() {
        let middle = level(1500.0);
        assert!((2.5..4.5).contains(&middle), "{middle}");
        assert!(level(200.0) < middle - 18.0);
        assert!(level(125.0) < middle - 26.0);
        assert!(level(3150.0) > middle - 1.5);
        assert!(level(6300.0) < middle - 11.0);
        assert!(level(9000.0) < middle - 23.0);
    }
}
