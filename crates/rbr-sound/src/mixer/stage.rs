//! The stage (ours): the car's sounds each at their place on it ([`crate::places`]) instead of all at the car's side, as
//! 1.02 has them. A place has one mono bus, which every voice there adds to, so
//! the cost does not grow with the voices. For speakers a bus goes left and right by its side ([`balance`]); for
//! headphones through the filters a head and its ears put on a sound from its direction, which tell front from back
//! and above from below too. The filters are a dummy head's (SADIE II's KU 100, `sounds/CREDITS.md`), built by
//! `scripts/make-hrtf.py`.

use rbr_lang::t;
use std::sync::Arc;

use super::voices::{balance, interpolate};
use crate::places::{Places, Source, CAR};

/// What the player listens on. The headphones' filters stand for the head between the ears; from speakers both ears hear
/// both sides and the player's own head does it, so they would do it twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Listening {
    #[default]
    Speakers,
    Headphones,
}

impl Listening {
    pub const ALL: [Listening; 2] = [Listening::Speakers, Listening::Headphones];

    /// As the player reads it.
    pub fn label(self) -> &'static str {
        match self {
            Listening::Speakers => t!("sound.speakers"),
            Listening::Headphones => t!("sound.headphones"),
        }
    }

    /// The word of `--spatial` and the launcher's settings.
    pub fn name(self) -> &'static str {
        match self {
            Listening::Speakers => "speakers",
            Listening::Headphones => "headphones",
        }
    }

    pub fn parse(value: &str) -> Option<Listening> {
        Listening::ALL.into_iter().find(|l| l.name() == value)
    }
}

static HEAD: &[u8] = include_bytes!("../../sounds/hrtf/sadie-ku100.bin");

/// How much nearer (as a cosine) another direction must be before a bus changes to its filters, so one between two
/// does not flutter.
const CLOSER: f32 = 0.001;

/// A direction's filters: the left ear's and the right's.
type Ears = [Vec<f32>; 2];

/// The head's filters by direction (right, up, forward; unit), at the output's rate.
#[derive(Debug)]
struct Head {
    toward: Vec<[f32; 3]>,
    ears: Vec<Ears>,
    taps: usize,
}

impl Head {
    fn load(bytes: &[u8], rate: u32) -> Head {
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
        assert_eq!(&bytes[..4], b"HRIR", "the head's filters");
        let (own, taps, count, scale) = (word(4), word(8) as usize, word(12) as usize, f32::from_bits(word(16)));
        // At another rate each filter is resampled, its samples' sum (the gain) kept.
        let step = f64::from(own) / f64::from(rate);
        let out = (taps as f64 / step).ceil() as usize;
        let (mut toward, mut ears) = (Vec::with_capacity(count), Vec::with_capacity(count));
        for row in bytes[20..].chunks_exact(12 + 4 * taps) {
            toward
                .push(std::array::from_fn(|i| f32::from_le_bytes(row[4 * i..4 * i + 4].try_into().expect("4 bytes"))));
            let ear = |k: usize| -> Vec<f32> {
                let samples = &row[12 + 2 * taps * k..12 + 2 * taps * (k + 1)];
                let own: Vec<f32> =
                    samples.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) * scale).collect();
                if step == 1.0 {
                    return own;
                }
                (0..out).map(|i| interpolate(&own, false, i as f64 * step, step) * step as f32).collect()
            };
            ears.push([ear(0), ear(1)]);
        }
        assert_eq!(toward.len(), count, "the head's directions");
        Head { toward, ears, taps: if step == 1.0 { taps } else { out } }
    }

    /// The direction nearest `at`, `now` unless another is [`CLOSER`].
    fn nearest(&self, at: [f32; 3], now: usize) -> usize {
        let near = |k: usize| (0..3).map(|i| self.toward[k][i] * at[i]).sum::<f32>();
        let best = (0..self.toward.len()).max_by(|&a, &b| near(a).total_cmp(&near(b))).unwrap_or(now);
        if near(best) > near(now) + CLOSER {
            best
        } else {
            now
        }
    }
}

/// A place's bus.
#[derive(Debug, Clone, Default)]
struct Bus {
    /// The block's input after the last `taps - 1` samples of the blocks before it.
    input: Vec<f32>,
    /// This block has any, and the samples since one had.
    fed: bool,
    idle: usize,
    /// The speakers' gains and the head's direction at the end of the last block.
    side: [f32; 2],
    direction: usize,
}

/// The places' buses and how they are heard.
#[derive(Debug, Clone)]
pub(crate) struct Stage {
    /// The head's filters; `None` for speakers.
    head: Option<Arc<Head>>,
    pub(super) places: Places,
    buses: [Bus; Source::COUNT],
    /// Where a muted layer's voices go ([`super::Mixer::solo`]).
    unheard: Vec<f32>,
    /// One ear's block through the filters before a change and after it.
    filtered: [Vec<f32>; 2],
    /// The buses have been placed: until then their first place is taken at once.
    placed: bool,
}

impl Stage {
    pub(crate) fn new(listening: Listening, rate: u32) -> Stage {
        let head = (listening == Listening::Headphones).then(|| Arc::new(Head::load(HEAD, rate)));
        let mut buses: [Bus; Source::COUNT] = Default::default();
        let before = head.as_ref().map_or(0, |h| h.taps - 1);
        buses.iter_mut().for_each(|b| (b.input, b.idle) = (vec![0.0; before], usize::MAX));
        Stage { head, places: CAR, buses, unheard: Vec::new(), filtered: Default::default(), placed: false }
    }

    pub(crate) fn place(&mut self, places: Places) {
        self.places = places;
    }

    /// The bus of `source` for a block of `len` samples, to add into; one nobody hears unless `heard`.
    pub(crate) fn input(&mut self, source: Source, heard: bool, len: usize) -> &mut [f32] {
        if !heard {
            self.unheard.clear();
            self.unheard.resize(len, 0.0);
            return &mut self.unheard;
        }
        let before = self.before();
        let bus = &mut self.buses[source.index()];
        bus.input.resize(before + len, 0.0);
        bus.fed = true;
        &mut bus.input[before..]
    }

    /// The samples a bus keeps from the blocks before.
    fn before(&self) -> usize {
        self.head.as_ref().map_or(0, |h| h.taps - 1)
    }

    /// Whether it plays to headphones, through the head's filters.
    pub(crate) fn on_head(&self) -> bool {
        self.head.is_some()
    }

    /// Adds the buses' block to `out` and empties them.
    pub(crate) fn render(&mut self, out: &mut [[f32; 2]]) {
        let (len, before) = (out.len(), self.before());
        for (bus, at) in self.buses.iter_mut().zip(self.places) {
            if !bus.fed && bus.idle >= before {
                // Silent, the filters' tail too: it moves unheard.
                (bus.side, bus.direction) = heard(self.head.as_deref(), at, bus.direction);
                continue;
            }
            bus.input.resize(before + len, 0.0);
            let was = (bus.side, bus.direction);
            let now = heard(self.head.as_deref(), at, bus.direction);
            let was = if self.placed { was } else { now };
            let ramp = 1.0 / len.max(1) as f32;
            match &self.head {
                None => {
                    for (i, (frame, s)) in out.iter_mut().zip(&bus.input).enumerate() {
                        let k = i as f32 * ramp;
                        for (ear, (was, now)) in frame.iter_mut().zip(was.0.iter().zip(now.0)) {
                            *ear += s * (was + (now - was) * k);
                        }
                    }
                }
                Some(head) => {
                    for ear in 0..2 {
                        let [new, old] = &mut self.filtered;
                        filter(&bus.input, &head.ears[now.1][ear], new, len);
                        if was.1 == now.1 {
                            out.iter_mut().zip(new).for_each(|(frame, s)| frame[ear] += *s);
                        } else {
                            // The direction moved: over from the old filter to the new within the block.
                            filter(&bus.input, &head.ears[was.1][ear], old, len);
                            for (i, (frame, (new, old))) in out.iter_mut().zip(new.iter().zip(old)).enumerate() {
                                frame[ear] += *old + (new - *old) * (i as f32 * ramp);
                            }
                        }
                    }
                }
            }
            (bus.side, bus.direction) = now;
            bus.input.copy_within(len.., 0);
            bus.input.truncate(before);
            bus.idle = if std::mem::take(&mut bus.fed) { 0 } else { bus.idle.saturating_add(len) };
        }
        self.placed = true;
    }
}

/// How a place `at` metres from the listener is heard: the speakers' gains, by its side as [`crate::world::pan`] has
/// it, and the head's direction, from the last one `now`.
fn heard(head: Option<&Head>, at: [f32; 3], now: usize) -> ([f32; 2], usize) {
    let far = at.iter().map(|v| v * v).sum::<f32>().sqrt();
    let side = balance((at[0] / far.max(2.0)).clamp(-1.0, 1.0));
    let direction = match head {
        Some(head) if far > 1e-3 => head.nearest(at.map(|v| v / far), now),
        _ => now,
    };
    (side, direction)
}

/// `input`'s last `len` samples through the filter `taps` (the samples before them its past), into `out`. A tap at a
/// time over the whole block, which the compiler turns into vector code.
fn filter(input: &[f32], taps: &[f32], out: &mut Vec<f32>, len: usize) {
    out.clear();
    out.resize(len, 0.0);
    let first = input.len() - len;
    for (k, &h) in taps.iter().enumerate() {
        for (o, x) in out.iter_mut().zip(&input[first - k..]) {
            *o += h * x;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// A stage with every source `at`.
    fn stage(listening: Listening, rate: u32, at: [f32; 3]) -> Stage {
        let mut stage = Stage::new(listening, rate);
        stage.place([at; Source::COUNT]);
        stage
    }

    /// Noise of `len` samples (xorshift), the same each time.
    fn noise(len: usize) -> Vec<f32> {
        let mut x = 0x2545_f491u32;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        (0..len).map(|_| next()).collect()
    }

    /// `input` played on a source `at`, in blocks of `block`.
    fn play(listening: Listening, rate: u32, at: [f32; 3], input: &[f32], block: usize) -> Vec<[f32; 2]> {
        let mut stage = stage(listening, rate, at);
        let mut out = vec![[0.0; 2]; input.len()];
        for (out, input) in out.chunks_mut(block).zip(input.chunks(block)) {
            stage.input(Source::Impact, true, input.len()).iter_mut().zip(input).for_each(|(b, s)| *b += s);
            stage.render(out);
        }
        out
    }

    fn power(out: &[[f32; 2]]) -> [f32; 2] {
        [0, 1].map(|ear| out.iter().map(|f| f[ear] * f[ear]).sum::<f32>())
    }

    #[test]
    fn speakers_play_a_place_on_its_side() {
        let out = play(Listening::Speakers, RATE, [-1.0, 0.0, 0.0], &[1.0; 64], 16);
        assert!(out.iter().all(|f| *f == [1.0, 0.5]), "{:?}", out[0]);
    }

    #[test]
    fn a_head_hears_the_near_ear_first_and_louder_at_any_rate() {
        for rate in [44_100, 48_000, 96_000] {
            let mut click = vec![0.0; 600];
            click[0] = 1.0;
            let left = play(Listening::Headphones, rate, [-1.0, 0.0, 0.0], &click, 200);
            let [l, r] = power(&left);
            assert!(l > 3.0 * r, "{rate}: {l} {r}");
            // The far ear hears it 0.7 to 0.9 ms later, where the two ears' sounds match best (the measurement's own
            // 0.81 ms; its first arrival is too smeared round the head to time).
            let alike = |late: usize| left.iter().zip(&left[late..]).map(|(l, r)| l[0] * r[1]).sum::<f32>();
            let late = (0..100).max_by(|&a, &b| alike(a).total_cmp(&alike(b))).unwrap() as f32 / rate as f32 * 1000.0;
            assert!((0.7..0.9).contains(&late), "{rate}: {late} ms");
            // The gain does not change with the rate: a steady level comes out at the same one.
            let steady = play(Listening::Headphones, rate, [0.0, 0.0, 1.0], &vec![1.0; 600], 200)[599];
            let own = play(Listening::Headphones, RATE, [0.0, 0.0, 1.0], &vec![1.0; 600], 200)[599];
            assert!((steady[0] - own[0]).abs() < 0.05 * own[0].abs().max(0.1), "{rate}: {steady:?} {own:?}");
        }
    }

    #[test]
    fn a_head_tells_above_from_below_and_front_from_back() {
        let input = noise(9600);
        let heard = |at| play(Listening::Headphones, RATE, at, &input, 480);
        // How far two places' sounds are from each other, of their power.
        let apart = |a: [f32; 3], b: [f32; 3]| {
            let (a, b) = (heard(a), heard(b));
            let gone: Vec<[f32; 2]> = a.iter().zip(&b).map(|(a, b)| [a[0] - b[0], a[1] - b[1]]).collect();
            power(&gone)[0] / power(&a)[0]
        };
        assert!(apart([0.0, 1.0, 0.0], [0.0, -1.0, 0.0]) > 0.3);
        assert!(apart([0.0, 0.0, 1.0], [0.0, 0.0, -1.0]) > 0.3);
    }

    #[test]
    fn blocks_of_any_size_play_the_same_and_a_quiet_bus_rings_out() {
        let input = noise(2048);
        let at = [0.6, -0.5, 0.6];
        let (whole, parts) =
            (play(Listening::Headphones, RATE, at, &input, 2048), play(Listening::Headphones, RATE, at, &input, 32));
        assert!(whole.iter().zip(&parts).all(|(a, b)| (0..2).all(|i| (a[i] - b[i]).abs() < 1e-4)));
        // After its last input the filters' tail still comes, then nothing.
        for (block, tail) in [(32, 4), (512, 1)] {
            let mut stage = stage(Listening::Headphones, RATE, at);
            stage.input(Source::Roof, true, block).fill(1.0);
            let levels: Vec<f32> = (0..tail + 4)
                .map(|_| {
                    let mut out = vec![[0.0; 2]; block];
                    stage.render(&mut out);
                    power(&out)[0]
                })
                .collect();
            assert!(levels[1..=tail].iter().all(|&p| p > 0.0), "{block}: {levels:?}");
            assert!(levels[tail + 1..].iter().all(|&p| p == 0.0), "{block}: {levels:?}");
        }
    }

    #[test]
    fn a_moving_place_does_not_click() {
        // A steady tone turned once round the head in a second: no step between samples past the tone's own.
        let tone: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.03).sin()).collect();
        let mut stage = Stage::new(Listening::Headphones, RATE);
        let mut out = vec![[0.0f32; 2]; tone.len()];
        for (k, (out, tone)) in out.chunks_mut(480).zip(tone.chunks(480)).enumerate() {
            let turn = k as f32 / 100.0 * std::f32::consts::TAU;
            stage.place([[turn.sin(), 0.0, turn.cos()]; Source::COUNT]);
            stage.input(Source::Engine, true, 480).copy_from_slice(tone);
            stage.render(out);
        }
        let step = out[600..].windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0f32, f32::max);
        assert!(step < 0.1, "{step}");
    }
}
