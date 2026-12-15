//! The exhaust pops and bangs of `CCarSound::M6a0` (0x4b06a0, the `EngineNoise` handler, read in the disassembly) from
//! the misfire word `p[4]`, and the engine fire (`CCarSound::OnEngineFire` 0x4ae3a0, `Md1c0` 0x4ad1c0). Pure.
//! rbr-recomp `notes/sound.md` 5.3 and 5.4.
//!
//! Each step with a misfire output: a pop (`Mf280` 0x4af280, `CAR::EXHAUST`), above 0.9 a bang (`Mf3f0` 0x4af3f0,
//! `CAR::BANGS`), and above 0.75 a pop run starts unless one runs: one of four tables at 0x7c3808 (`rand() & 3`) of
//! `CARn::EXHAUSTNEW` pops (`Mf180` 0x4af180) with the gap before the next in samples at 44100 Hz, played by the frame
//! update (0x4b0940). A rising engine speed ends the run. Each kind has one voice: a new pop stops the last.
//!
//! Ours: a turbo car's anti-lag ([`AntiLag`]), one short burst of pops with now and then a bang each time the throttle
//! is lifted at speed, as the misfire word gives only now and then. Under an engine model (ReRBR experimental physics)
//! the misfire word says while the model's anti-lag runs ([`MODEL_ANTI_LAG`]); from the first such word on, the burst
//! plays each time that starts, and only then, so a car has one source of pops.

use rbr_recording::sound::{Sound, MODEL_ANTI_LAG};

use crate::engine::Rng;
use crate::voice::{Command, Repeat, Shot};

/// The anti-lag (ours), on a car whose turbo turns: armed once the throttle is past [`ARM`], it fires when the throttle
/// falls to [`LIFT`] above [`ALS_RPM`], for one burst; the throttle back past [`REAPPLY`] or the engine under
/// [`END_RPM`] ends it. One pop in [`EXHAUST_ONE_IN`] is from the exhaust bank and one in [`BANG_ONE_IN`] a bang.
const ARM: f32 = 0.6;
const LIFT: f32 = 0.15;
const REAPPLY: f32 = 0.3;
const ALS_RPM: f32 = 3500.0;
const END_RPM: f32 = 2500.0;
const EXHAUST_ONE_IN: u32 = 6;
const BANG_ONE_IN: u32 = 16;
/// The burst, on a lift as while an engine model's anti-lag runs: a random length in `BURST` s (real rally anti-lag
/// pops for a median 0.5 s per lift), its pops a random gap in `GAP` apart. Real gaps run 0.045-0.3 s (10th to 90th
/// percentile; onsets in two videos, a Polo GTI R5 from the roadside and a Hyundai i20 Rally2 on board;
/// `notes/sound.md`); ours are sparser, for listening comfort (user, 2026-11-07). The lift's own burst was denser and
/// quieter (0.35-0.9 s of pops 0.03-0.12 s apart at 0.45) until 2026-12-07 (user: too much crackling, the cracks not
/// loud enough).
const BURST: (f32, f32) = (0.3, 0.7);
const GAP: (f32, f32) = (0.1, 0.35);
/// The pops' pitch spread, and their gain against the misfire pops'. 2.5 matched real bangs' level over the rest of
/// the sound (about 10 dB in the chase view, 7-8 in the car; `notes/sound.md`) but was too much to listen to (user,
/// 2026-11-07).
const ALS_PITCH: (f32, f32) = (0.9, 1.1);
const ALS_GAIN: f32 = 1.6;

/// The anti-lag's state.
#[derive(Debug, Clone)]
struct AntiLag {
    armed: bool,
    /// An engine model's anti-lag ran at the last step.
    running: bool,
    /// The burst's seconds left, and the seconds to its next pop.
    left: f32,
    wait: f32,
    rng: Rng,
}

impl Default for AntiLag {
    fn default() -> Self {
        AntiLag { armed: false, running: false, left: 0.0, wait: 0.0, rng: Rng::new(0xa15) }
    }
}

impl AntiLag {
    /// A number in `range` (15-bit steps).
    fn uniform(&mut self, (lo, hi): (f32, f32)) -> f32 {
        lo + (hi - lo) * self.rng.rand() as f32 / 32767.0
    }

    /// The step's shots at `throttle` (0-1) and `rpm` over `dt` seconds, from banks of `counts` (`CAR::EXHAUST`,
    /// `CARn::EXHAUSTNEW`, `CAR::BANGS`) at `gains` (exhaust pop, pop, bang). `turbo` is whether the car's turbo
    /// turns: without one a lift is quiet. `model` is whether an engine model's anti-lag runs, once one has run: then
    /// it alone starts and ends the pops.
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        throttle: f32,
        rpm: f32,
        turbo: bool,
        dt: f32,
        model: Option<bool>,
        counts: [usize; 3],
        gains: [f32; 3],
    ) -> Vec<Command> {
        // A start pops at once, for one burst.
        let start = match model {
            Some(running) => {
                // The model's anti-lag ending ends it.
                if !running {
                    self.left = 0.0;
                }
                let start = running && !self.running;
                self.running = running;
                start
            }
            None => {
                if throttle >= ARM {
                    self.armed = true;
                }
                if throttle > REAPPLY || rpm < END_RPM {
                    self.left = 0.0;
                }
                let start = self.armed && turbo && throttle <= LIFT && rpm >= ALS_RPM;
                self.armed &= !start;
                start
            }
        };
        if start {
            self.left = self.uniform(BURST);
            self.wait = 0.0;
        }
        let mut out = Vec::new();
        if self.left <= 0.0 {
            return out;
        }
        self.left -= dt;
        self.wait -= dt;
        if self.wait > 0.0 {
            return out;
        }
        self.wait = self.uniform(GAP);
        let [exhaust, new, bangs] = counts;
        let pick = self.rng.rand();
        let (shot, gain) = if pick.is_multiple_of(BANG_ONE_IN) && bangs > 0 {
            (Shot::Bang(self.rng.rand() as usize % bangs), gains[2])
        } else if pick.is_multiple_of(EXHAUST_ONE_IN) && exhaust > 0 {
            (Shot::ExhaustPop(self.rng.rand() as usize % exhaust), gains[0])
        } else if new > 0 {
            (Shot::Pop(self.rng.rand() as usize % new), gains[1])
        } else {
            return out;
        };
        let pitch = self.uniform(ALS_PITCH);
        out.push(Command::Effect { shot, gain: gain * ALS_GAIN, pitch, repeat: Repeat::Overlap });
        out
    }
}

/// The misfire levels: a pop on any non-zero output, from the bank's fifth sample up above 0.8 (0x72f610); a bang
/// above 0.9 (0x795e90); a run above 0.75 (0x72f448). The pop's pitch is `p4 * 0.5 + 0.75`.
const POP_HIGH: f32 = 0.8;
const POP_HIGH_FROM: usize = 4;
const BANG: f32 = 0.9;
const RUN: f32 = 0.75;
/// rpm per rad/s (0x7319a4); the clamp is the engine voice's (`crate::engine::MAX_RPM`, and the low rpm
/// NGP reads from NGP.dll: the same instructions).
const RPM_PER_RAD: f32 = 9.549_296;
/// The run's clock: samples per second (0x731cdc, negated) at a speed of 1 (`+0x4194c`).
const RUN_RATE: f32 = 44100.0;
/// The four runs (0x7318e4, 0x731914, 0x731944, 0x731974): each entry the pop's sample and the gap after it; the
/// entry with a gap of 0 ends the run unplayed.
const RUNS: [[(u8, u16); 12]; 4] = [
    [
        (0, 904),
        (5, 932),
        (2, 1032),
        (1, 2379),
        (2, 1632),
        (3, 1729),
        (4, 1489),
        (5, 617),
        (6, 770),
        (7, 1800),
        (8, 2930),
        (9, 0),
    ],
    [
        (10, 904),
        (9, 1032),
        (8, 2379),
        (7, 932),
        (6, 2930),
        (5, 1632),
        (4, 1729),
        (3, 1489),
        (2, 617),
        (1, 770),
        (0, 1800),
        (9, 0),
    ],
    [
        (7, 1800),
        (2, 1632),
        (0, 904),
        (2, 1032),
        (5, 932),
        (1, 2379),
        (3, 1729),
        (8, 2930),
        (4, 1489),
        (5, 617),
        (6, 770),
        (9, 0),
    ],
    [
        (10, 904),
        (9, 932),
        (8, 1032),
        (7, 2379),
        (6, 1632),
        (5, 1729),
        (4, 1489),
        (3, 617),
        (2, 770),
        (1, 1800),
        (0, 2930),
        (5, 0),
    ],
];
/// The engine-fire call (`CSigCarDamageSpeech` 6: `sus_broke` in 1.02's table at 0x7c37e0).
pub const FIRE_CALL: u32 = 6;

/// A pop run playing: its table, the next entry and the samples left before it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    table: usize,
    next: usize,
    wait: i32,
}

/// The exhaust's state between steps.
#[derive(Debug, Clone, Default)]
pub struct Exhaust {
    /// `SOUNDDEF::EXHAUSTPOP` volume times the `ExhaustPop`, `Pop` and `Bang` amps; the `Enginefire` amp.
    pub exhaust_pop_gain: f32,
    pub pop_gain: f32,
    pub bang_gain: f32,
    pub fire_gain: f32,
    /// The banks' sizes: `CAR::EXHAUST`, `CARn::EXHAUSTNEW`, `CAR::BANGS`.
    pub counts: [usize; 3],
    run: Option<Run>,
    /// The last engine speed target, rpm (`+0x41750`, an int).
    rpm: i32,
    anti_lag: AntiLag,
    /// An engine model's anti-lag has run ([`MODEL_ANTI_LAG`]).
    model: bool,
    /// The last step played an anti-lag pop of the model's: an FMOD bank's backfire plays it ([`crate::fmod`]).
    pub model_pop: bool,
}

impl Exhaust {
    pub fn new(gains: [f32; 4], counts: [usize; 3]) -> Exhaust {
        let [exhaust_pop_gain, pop_gain, bang_gain, fire_gain] = gains;
        Exhaust { exhaust_pop_gain, pop_gain, bang_gain, fire_gain, counts, ..Exhaust::default() }
    }

    /// The commands and damage-call codes of one step of `dt` seconds; `rand` stands for the original's `rand()`.
    pub fn step(
        &mut self,
        sound: &Sound,
        min_rpm: f32,
        dt: f32,
        mut rand: impl FnMut() -> u32,
    ) -> (Vec<Command>, Vec<u32>) {
        let mut out = Vec::new();
        let [exhaust, new, bangs] = self.counts;
        let mut misfire = sound.engine_f32(4);
        let model_anti_lag = misfire >= MODEL_ANTI_LAG;
        if model_anti_lag {
            // No misfire: the model's anti-lag, whose pops alone play while it runs, so a misfire's pop run ends.
            (self.model, self.run, misfire) = (true, None, 0.0);
        }
        if misfire != 0.0 && exhaust > 0 {
            let index = if misfire > POP_HIGH && exhaust > POP_HIGH_FROM {
                rand() as usize % (exhaust - POP_HIGH_FROM) + POP_HIGH_FROM
            } else {
                rand() as usize % exhaust
            };
            out.push(Command::Effect {
                shot: Shot::ExhaustPop(index),
                gain: self.exhaust_pop_gain,
                pitch: misfire * 0.5 + RUN,
                repeat: Repeat::Restart,
            });
        }
        if misfire > BANG && bangs > 0 {
            let shot = Shot::Bang(rand() as usize % bangs);
            out.push(Command::Effect { shot, gain: self.bang_gain, pitch: 1.0, repeat: Repeat::Restart });
        }
        if misfire > RUN && self.run.is_none() {
            self.run = Some(Run { table: (rand() & 3) as usize, next: 0, wait: 0 });
        }
        let rpm = (sound.engine_f32(0) * RPM_PER_RAD).clamp(min_rpm, crate::engine::MAX_RPM);
        if rpm > self.rpm as f32 {
            self.run = None;
        }
        self.rpm = rpm as i32;
        let gains = [self.exhaust_pop_gain, self.pop_gain, self.bang_gain];
        let model = self.model.then_some(model_anti_lag);
        let turbo = sound.engine_f32(2) > 0.0;
        let anti_lag = self.anti_lag.step(sound.engine_f32(1), rpm, turbo, dt, model, self.counts, gains);
        self.model_pop = model_anti_lag && !anti_lag.is_empty();
        out.extend(anti_lag);
        // The frame update (0x4b0940): at most one pop a frame.
        if let Some(run) = &mut self.run {
            run.wait += (dt * -RUN_RATE) as i32;
            if run.wait <= 0 {
                let (kind, gap) = RUNS[run.table][run.next];
                run.wait = i32::from(gap);
                if new > 0 {
                    let shot = Shot::Pop(usize::from(kind) % new);
                    out.push(Command::Effect { shot, gain: self.pop_gain, pitch: 1.0, repeat: Repeat::Restart });
                }
                run.next += 1;
                if RUNS[run.table][run.next].1 == 0 {
                    self.run = None;
                }
            }
        }
        let mut calls = Vec::new();
        if sound.fires > 0 {
            calls.push(FIRE_CALL);
            out.push(Command::Effect { shot: Shot::Fire, gain: self.fire_gain, pitch: 1.0, repeat: Repeat::IfIdle });
        }
        (out, calls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN_RPM: f32 = 500.0;

    fn sound(rad_s: f32, misfire: f32) -> Sound {
        let mut sound = Sound::default();
        sound.engine[0] = rad_s.to_bits();
        sound.engine[4] = misfire.to_bits();
        sound
    }

    fn shots(out: &[Command]) -> Vec<(Shot, f32)> {
        out.iter()
            .filter_map(|c| match *c {
                Command::Effect { shot, pitch, .. } => Some((shot, pitch)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_misfire_pops_bangs_and_starts_a_run_that_plays_on_a_falling_engine() {
        let mut e = Exhaust::new([1.0; 4], [11, 11, 6]);
        // A run started while the engine speeds up ends at once.
        assert_eq!(shots(&e.step(&sound(500.0, 0.8), MIN_RPM, 0.01, || 1).0).len(), 1);
        // 0.95 with the engine slowing: a pop from the fifth sample up at pitch 1.225, a bang, and run 1 (rand & 3),
        // whose first pop plays at once.
        let (out, _) = e.step(&sound(490.0, 0.95), MIN_RPM, 0.01, || 1);
        assert_eq!(shots(&out), [(Shot::ExhaustPop(5), 1.225), (Shot::Bang(1), 1.0), (Shot::Pop(10), 1.0)]);
        // The engine slows on: the run goes on, its next pop 904 samples (2.05 steps) later.
        let pops: Vec<_> =
            (0..4).map(|k| shots(&e.step(&sound(480.0 - k as f32, 0.0), MIN_RPM, 0.01, || 1).0)).collect();
        assert_eq!(pops.iter().map(Vec::len).collect::<Vec<_>>(), [0, 0, 1, 0]);
        assert_eq!(pops[2][0].0, Shot::Pop(9));
        // A steady engine ends it: the target with its fraction is above the last target, kept as an int.
        assert!((0..100).all(|_| shots(&e.step(&sound(450.0, 0.0), MIN_RPM, 0.01, || 1).0).is_empty()));
    }

    #[test]
    fn a_lift_at_speed_crackles_until_the_throttle_comes_back() {
        let mut e = Exhaust::new([1.0; 4], [11, 11, 6]);
        let at = |throttle: f32, rpm: f32| {
            let mut s = sound(rpm / RPM_PER_RAD, 0.0);
            s.engine[1] = throttle.to_bits();
            s.engine[2] = 1.0f32.to_bits();
            s
        };
        let pops = |e: &mut Exhaust, s: &Sound, steps: usize| {
            (0..steps).map(|_| shots(&e.step(s, MIN_RPM, 0.007, || 0).0).len()).sum::<usize>()
        };
        // Not armed yet: a closed throttle at speed is quiet.
        assert_eq!(pops(&mut e, &at(0.0, 6000.0), 50), 0);
        assert_eq!(pops(&mut e, &at(1.0, 6000.0), 10), 0);
        // The lift: one burst, popping at once, then [`GAP`] apart within [`BURST`].
        let n = pops(&mut e, &at(0.0, 6000.0), 200);
        assert!((1..=8).contains(&n), "{n}");
        // Once over, it waits for the next lift; the throttle back cuts a burst short.
        assert_eq!(pops(&mut e, &at(0.0, 6000.0), 50), 0);
        pops(&mut e, &at(1.0, 6000.0), 10);
        assert!(pops(&mut e, &at(0.0, 6000.0), 5) > 0);
        assert_eq!(pops(&mut e, &at(1.0, 6000.0), 50), 0);
        // Low in the rev range a lift does nothing, nor does one without a turbo.
        assert_eq!(pops(&mut e, &at(0.0, 3000.0), 50), 0);
        let mut no_turbo = at(1.0, 6000.0);
        no_turbo.engine[2] = 0;
        pops(&mut e, &no_turbo, 10);
        no_turbo.engine[1] = 0;
        assert_eq!(pops(&mut e, &no_turbo, 200), 0);
    }

    #[test]
    fn an_engine_model_s_anti_lag_alone_pops_once_it_has_run() {
        let mut e = Exhaust::new([1.0; 4], [11, 11, 6]);
        let at = |throttle: f32, misfire: f32| {
            let mut s = sound(6000.0 / RPM_PER_RAD, misfire);
            s.engine[1] = throttle.to_bits();
            s
        };
        let run = |e: &mut Exhaust, s: &Sound, steps: usize| {
            let out: Vec<_> = (0..steps).map(|_| (shots(&e.step(s, MIN_RPM, 0.007, || 0).0), e.model_pop)).collect();
            (out.iter().map(|(o, _)| o.len()).sum::<usize>(), out.iter().filter(|(_, p)| *p).count())
        };
        // The model's word: one burst, popping at once, then [`GAP`] apart within [`BURST`] (1 to 8 pops
        // over 2 s of anti-lag), all of them the model's, with no misfire pop, bang or run from the word itself.
        run(&mut e, &at(1.0, 0.0), 10);
        let (n, model) = run(&mut e, &at(0.0, MODEL_ANTI_LAG), 286);
        assert!((1..=8).contains(&n) && model == n, "{n} {model}");
        // Its next start is a new burst.
        run(&mut e, &at(1.0, 0.0), 10);
        let (n, model) = run(&mut e, &at(0.0, MODEL_ANTI_LAG), 286);
        assert!((1..=8).contains(&n) && model == n, "{n} {model}");
        // It stops when the model's anti-lag does, and a lift no longer crackles on its own.
        assert_eq!(run(&mut e, &at(0.0, 0.0), 50), (0, 0));
        run(&mut e, &at(1.0, 0.0), 10);
        assert_eq!(run(&mut e, &at(0.0, 0.0), 200), (0, 0));
        // A misfire still pops as before.
        assert_eq!(run(&mut e, &at(0.0, 0.5), 1), (1, 0));
    }

    #[test]
    fn a_fire_calls_6_and_burns() {
        let mut e = Exhaust::new([1.0; 4], [11, 11, 6]);
        let (out, calls) = e.step(&Sound { fires: 1, ..Sound::default() }, MIN_RPM, 0.01, || 0);
        assert_eq!(calls, [FIRE_CALL]);
        assert_eq!(shots(&out), [(Shot::Fire, 1.0)]);
    }
}
