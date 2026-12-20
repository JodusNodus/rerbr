//! The pad manoeuvres (ours): open-loop handling schedules on a flat pad, moved from `rbr-standalone`'s
//! autopilot (`autopilot/pad.rs`, whose driver now calls this crate) so the closeness tests step both
//! cars through the same schedules over the world–car contract.
//!
//! The car holds its start heading on the pad and a speed controller brings it to the entry speed (full
//! throttle through the gears, then a PI on the throttle, brake only far over), shifting up at the race
//! controller's shift point; once the speed has held for `CALM` s with no shift the gear is fixed. The
//! circle manoeuvres then steer into the circle (`ENTRY` s ramp, `SETTLE` s with the speed controller
//! on), and the inputs go open loop from the run's start, on a fixed schedule: the steering as the exact
//! float the payload carries (the 8-bit steering of the controller steps 0.008, which at 0.1 g/s is a
//! step every half second), the throttle held at the speed controller's mean over the second before.
//! Steering is a fraction of full lock, positive to the left (counter-clockwise: the payload's steering
//! is its negative). The trace's `since` column counts the seconds from the start of the run.
//!
//! `catch` closes the loop: the sine dwell's steering to the end of its dwell, which leaves the car
//! turning, and from there a driver who steers into the slide he saw his reaction time before.
//!
//! Step counts are the 1.02 steps of 7 ms scaled by `per` (the physics steps per 1.02 step), exactly as
//! the autopilot scaled them, so an autopilot run through this crate is the run it was before the move.

use std::collections::VecDeque;

use rerbr_car_contract::CarPose;

/// The speed controller: throttle per m/s of error, per m/s of error and second, and the pedal over `OVER`.
const KP: f32 = 0.4;
const KI: f32 = 0.2;
const OVER: f32 = 1.5;
/// The speed holds within `HOLD` m/s for `CALM` s (no shift in them) before the run, and the throttle's mean is over
/// `MEAN` s.
const HOLD: f32 = 0.3;
const CALM: f32 = 2.0;
const MEAN: f32 = 1.0;
/// The heading hold's steering per rad of heading error, and its limit.
const HEADING_GAIN: f32 = 1.5;
const HEADING_LIMIT: f32 = 0.2;
/// The circle manoeuvres' steering ramp into the circle and the seconds on it before the run.
const ENTRY: f32 = 1.5;
const SETTLE: f32 = 5.0;
/// The 1.02 steps (7 ms) between gear pulses while accelerating.
const SHIFT_GAP: u32 = 60;
/// The step steer's ramp, and the throttle's and the brake's on the circle manoeuvres, s.
const STEP_RAMP: f32 = 0.15;
const PEDAL_RAMP: f32 = 0.1;
/// The sine dwell's frequency (Hz) and dwell (s).
const SINE_HZ: f32 = 0.7;
const DWELL: f32 = 0.5;
/// The run's length after its start, s: the metrics look 4 s past the pedal and 1.75 s past the sine dwell's end.
const RUN: f32 = 4.5;
/// Full lock as the payload holds it (the largest 8-bit steering, 127 of 127.5: the step takes no more).
const LOCK: f32 = 127.0 / 127.5;
/// The continuous sine steer's run, s.
const SINE_RUN: f32 = 8.0;
/// The ramp steer's longest run, s.
const RAMP_RUN: f32 = 60.0;
/// The shift points (engine speed, rad/s) the approach shifts at: up at the lower of `SHIFT_UP` and
/// `UP_LIMIT` of the rev limit, down under `SHIFT_DOWN`. First gear and the top gear in the contract's
/// gear numbers (0 neutral, 1 first), the autopilot's HUD numbers (2 and 7) less one.
const SHIFT_UP: f32 = 680.0;
const SHIFT_DOWN: f32 = 380.0;
const UP_LIMIT: f32 = 0.93;
const FIRST: i32 = 1;
const TOP_GEAR: i32 = 6;
/// A standing start revs to `LAUNCH` of the rev limit in neutral before it selects first; the revs have
/// peaked when they set no new maximum for `PEAK_TIME` s while standing at full throttle.
const LAUNCH: f32 = 0.6;
const PEAK_TIME: f32 = 0.1;
/// `catch`: the driver takes the steering at the end of the sine's dwell, for `CATCH_RUN` s. He turns the front
/// wheels `COUNTER` of lock per rad towards where the car is going, no faster than `CATCH_RATE` of lock
/// per s, and steers for no heading. He acts on the slide he saw `REACTION` s before, unless the
/// manoeuvre gives his reaction time, carried forward by that time at the rate he saw over `SEEN_RATE` s
/// (the lead of McRuer's crossover model).
const CATCH_FROM: f32 = 0.75 / SINE_HZ + DWELL;
const CATCH_RUN: f32 = 6.0;
const COUNTER: f32 = 1.0;
const CATCH_RATE: f32 = 3.0;
const REACTION: f32 = 0.2;
const SEEN_RATE: f32 = 0.05;
/// The speed under which the car's direction of travel has no meaning, m/s.
const MOVING: f32 = 1.0;
/// One 1.02 step, s: step counts here are 1.02's, scaled by `per`.
const STEP_102: f32 = 0.007;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    RampSteer,
    StepSteer,
    SineDwell,
    /// A continuous sine of `EXTRA` Hz (default 1) for `SINE_RUN` s, the throttle held (measurement tooling: `ffb`).
    SineSteer,
    LiftInTurn,
    BrakeInTurn,
    PowerInTurn,
    Catch,
}

/// `--manoeuvre KIND,KMH,AMP[,EXTRA]`: the kind (`ramp-steer`, `step-steer`, `sine-dwell`, `lift-in-turn`,
/// `brake-in-turn`, `power-in-turn`, `catch`), the entry speed (km/h), the steering (fraction of full
/// lock: the ramp's rate per second for `ramp-steer`; the circle's steering for the `-in-turn` kinds) and
/// `EXTRA`: the brake pedal of `brake-in-turn` (0-1), the lock `ramp-steer` ends at (default 1), the
/// driver's reaction time of `catch` (s, 0-1, default 0.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manoeuvre {
    pub kind: Kind,
    /// m/s.
    pub speed: f32,
    pub amp: f32,
    pub extra: f32,
}

impl std::str::FromStr for Manoeuvre {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let bad = || format!("--manoeuvre {s}: want KIND,KMH,AMP[,EXTRA]");
        let mut parts = s.split(',');
        let kind = match parts.next().ok_or_else(bad)? {
            "ramp-steer" => Kind::RampSteer,
            "step-steer" => Kind::StepSteer,
            "sine-dwell" => Kind::SineDwell,
            "sine-steer" => Kind::SineSteer,
            "lift-in-turn" => Kind::LiftInTurn,
            "brake-in-turn" => Kind::BrakeInTurn,
            "power-in-turn" => Kind::PowerInTurn,
            "catch" => Kind::Catch,
            _ => return Err(bad()),
        };
        let numbers: Vec<f32> = parts.map(|x| x.parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
        match numbers[..] {
            [kmh, amp] | [kmh, amp, _] if kmh > 0.0 && amp > 0.0 => {
                let extra = numbers.get(2).copied();
                if kind == Kind::BrakeInTurn && !extra.is_some_and(|p| p > 0.0 && p <= 1.0) {
                    return Err(format!("--manoeuvre {s}: brake-in-turn wants a pedal, 0-1, as EXTRA"));
                }
                if kind == Kind::Catch && !extra.is_none_or(|t| (0.0..=1.0).contains(&t)) {
                    return Err(format!("--manoeuvre {s}: catch wants a reaction time, 0-1 s, as EXTRA"));
                }
                let default = if kind == Kind::Catch { REACTION } else { 1.0 };
                Ok(Manoeuvre { kind, speed: kmh / 3.6, amp, extra: extra.unwrap_or(default) })
            }
            _ => Err(bad()),
        }
    }
}

impl Kind {
    /// Whether the run starts on a steady circle.
    fn circle(self) -> bool {
        matches!(self, Kind::LiftInTurn | Kind::BrakeInTurn | Kind::PowerInTurn)
    }
}

/// What a pad control reads after a step: the pose, the contract gear (0 neutral, 1 first) and the
/// drive's engine speed (rad/s). The autopilot's `Sense` maps to this (its HUD gear less one).
#[derive(Clone, Copy, Debug)]
pub struct PadSense {
    pub pose: CarPose,
    pub gear: i32,
    pub engine: f32,
}

/// One pad manoeuvre control: pedals 0..1 unquantized, the payload steering (positive right, the exact
/// float) and the gear-pulse flags. The autopilot quantizes the pedals to u8 as it did before the move;
/// the closeness runner quantizes them the same way (the payload the autopilot's runs carried).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadControl {
    pub throttle: f32,
    pub brake: f32,
    pub steering: f32,
    pub flags: u32,
}

/// Where the manoeuvre is: the approach on the start heading, the circle's entry (seconds in), the run (seconds in).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Approach,
    Entry(f32),
    Run(f32),
}

/// The manoeuvre's state.
#[derive(Clone, Debug)]
pub struct Pad {
    man: Manoeuvre,
    phase: Phase,
    /// The heading held (rad), taken at the first control.
    heading: Option<f32>,
    /// The speed controller's integral, the throttle's mean over `MEAN` s, and the seconds speed has held.
    integral: f32,
    mean: f32,
    calm: f32,
    /// The throttle held through the run, and the steering of the last control (payload value).
    held: f32,
    steering: f32,
    /// `catch`: the direction of travel from the nose (rad, positive left) over the driver's reaction time and
    /// `SEEN_RATE`, the oldest first.
    seen: VecDeque<f32>,
    done: bool,
    /// The step of the last gear pulse, and the standing start's highest engine speed and the step it was set on.
    shifted: u32,
    launch_peak: f32,
    launch_peak_at: u32,
}

impl Pad {
    pub fn new(man: Manoeuvre) -> Self {
        Pad {
            man,
            phase: Phase::Approach,
            heading: None,
            integral: 0.3,
            mean: 0.0,
            calm: 0.0,
            held: 0.0,
            steering: 0.0,
            seen: VecDeque::new(),
            done: false,
            shifted: 0,
            launch_peak: 0.0,
            launch_peak_at: 0,
        }
    }

    /// The manoeuvre this pad runs.
    pub fn manoeuvre(&self) -> Manoeuvre {
        self.man
    }

    /// The seconds since the run's start, else `None`.
    pub fn since(&self) -> Option<f32> {
        match self.phase {
            Phase::Run(t) => Some(t),
            _ => None,
        }
    }

    /// The steering (payload value, positive right) of the last control.
    pub fn steering(&self) -> f32 {
        self.steering
    }

    /// Whether the manoeuvre has run its length.
    pub fn done(&self) -> bool {
        self.done
    }

    /// The steering (positive left) at `t` s into the run, and the run's length.
    fn steer(&self, t: f32) -> (f32, f32) {
        let a = self.man.amp;
        match self.man.kind {
            Kind::RampSteer => {
                ((a * t).min(self.man.extra.min(1.0)), (self.man.extra.min(1.0) / a + 1.0).min(RAMP_RUN))
            }
            Kind::StepSteer => (a * (t / STEP_RAMP).min(1.0), RUN),
            Kind::SineSteer => (a * (std::f32::consts::TAU * self.man.extra * t).sin(), SINE_RUN),
            Kind::SineDwell | Kind::Catch => {
                let period = 1.0 / SINE_HZ;
                let phase = if t < 0.75 * period {
                    t
                } else if t < 0.75 * period + DWELL {
                    0.75 * period
                } else {
                    (t - DWELL).min(period)
                };
                let sine = 1.0 / SINE_HZ + DWELL + 1.75 + 0.5;
                let length = if self.man.kind == Kind::Catch { CATCH_FROM + CATCH_RUN } else { sine };
                (a * (std::f32::consts::TAU * SINE_HZ * phase).sin(), length)
            }
            _ => (a, RUN),
        }
    }

    /// A gear pulse when the requested number of simulation steps has passed.
    fn shift(&mut self, step: u32, gap: u32, flags: u32) -> u32 {
        if step < self.shifted + gap {
            return 0;
        }
        self.shifted = step;
        flags
    }

    /// Keep the autopilot's original integer subdivision of the 1.02 clock.
    pub fn control(&mut self, step: u32, per: u32, limit: f32, sense: &PadSense) -> PadControl {
        self.control_dt(step, STEP_102 / per.max(1) as f32, limit, sense)
    }

    /// Comparison runs integrate the pedal ramps, PI loop and elapsed time on the car's actual clock.
    pub(crate) fn control_dt(&mut self, step: u32, dt: f32, limit: f32, sense: &PadSense) -> PadControl {
        let steps = |n: u32| (n as f32 * STEP_102 / dt).round() as u32;
        let gap = steps(SHIFT_GAP);
        let speed = sense.pose.speed();
        let f = sense.pose.forward();
        let yaw = f[1].atan2(f[0]);
        let heading = *self.heading.get_or_insert(yaw);
        let error = self.man.speed - speed;
        // The speed controller.
        self.integral = (self.integral + KI * error * dt).clamp(0.0, 1.0);
        let demand = (KP * error + self.integral).clamp(0.0, 1.0);
        let (mut throttle, mut brake) = (demand, if error < -OVER { (-0.15 * (error + OVER)).min(0.8) } else { 0.0 });
        self.mean += (throttle - self.mean) * (dt / MEAN).min(1.0);
        let mut flags = 0u32;
        // Positive left, as the schedules are: a target to the left (counter-clockwise) steers left.
        let mut steer = (wrap(heading - yaw) * HEADING_GAIN).clamp(-HEADING_LIMIT, HEADING_LIMIT);
        let kind = self.man.kind;
        match self.phase {
            Phase::Approach | Phase::Entry(_) => {
                let up = SHIFT_UP.min(UP_LIMIT * limit);
                let frozen = self.calm >= CALM || !matches!(self.phase, Phase::Approach);
                if !frozen {
                    // A standing start, as the plain driver's: first once the revs pass `LAUNCH` of the limit or
                    // set no new maximum for `PEAK_TIME` (the experimental engine's start limiter sits under it).
                    if sense.gear < FIRST && throttle > 0.0 && sense.engine > self.launch_peak {
                        (self.launch_peak, self.launch_peak_at) = (sense.engine, step);
                    }
                    let peaked = sense.engine > LAUNCH * limit
                        || (self.launch_peak > 0.0
                            && step >= self.launch_peak_at + steps((PEAK_TIME / STEP_102) as u32));
                    if (sense.gear < FIRST && peaked)
                        || (sense.gear >= FIRST && sense.gear < TOP_GEAR && sense.engine > up)
                    {
                        flags = self.shift(step, gap, 0x01);
                    } else if sense.gear > FIRST && sense.engine < SHIFT_DOWN {
                        flags = self.shift(step, gap, 0x02);
                    }
                }
                let shifted = flags != 0 || step < self.shifted + gap;
                let held = error.abs() < HOLD && sense.gear >= FIRST && !shifted;
                self.calm = if held { self.calm + dt } else { 0.0 };
                match self.phase {
                    Phase::Approach if self.calm >= CALM => {
                        self.held = self.mean;
                        self.phase = if kind.circle() { Phase::Entry(0.0) } else { Phase::Run(0.0) };
                        eprintln!("autopilot: step {step}: {kind:?} at {speed:.2} m/s in gear {}", sense.gear);
                    }
                    Phase::Entry(t) => {
                        steer = self.man.amp * (t / ENTRY).min(1.0);
                        if t >= ENTRY + SETTLE {
                            self.held = self.mean;
                            self.phase = Phase::Run(0.0);
                            eprintln!(
                                "autopilot: step {step}: {kind:?} on the circle at {speed:.2} m/s, throttle {:.3}",
                                self.held
                            );
                        } else {
                            self.phase = Phase::Entry(t + dt);
                        }
                    }
                    _ => {}
                }
            }
            Phase::Run(t) => {
                let (s, length) = self.steer(t);
                steer = s;
                let ramp = (t / PEDAL_RAMP).min(1.0);
                match kind {
                    Kind::RampSteer => {}
                    Kind::StepSteer | Kind::SineSteer => (throttle, brake) = (self.held, 0.0),
                    Kind::SineDwell | Kind::Catch => (throttle, brake) = (0.0, 0.0),
                    Kind::LiftInTurn => (throttle, brake) = (self.held * (1.0 - ramp), 0.0),
                    Kind::BrakeInTurn => (throttle, brake) = (self.held * (1.0 - ramp), self.man.extra * ramp),
                    Kind::PowerInTurn => (throttle, brake) = (self.held + (1.0 - self.held) * ramp, 0.0),
                }
                if kind == Kind::Catch {
                    let v = sense.pose.velocity;
                    let travel = if speed > MOVING { wrap(v[1].atan2(v[0]) - yaw) } else { 0.0 };
                    let (delay, window) = ((self.man.extra / dt).round() as usize, (SEEN_RATE / dt).round() as usize);
                    self.seen.push_back(travel);
                    if self.seen.len() > delay + window + 1 {
                        self.seen.pop_front();
                    }
                    if t >= CATCH_FROM {
                        let want = (foreseen(&self.seen, delay) * COUNTER).clamp(-LOCK, LOCK);
                        let last = -self.steering;
                        steer = last + (want - last).clamp(-CATCH_RATE * dt, CATCH_RATE * dt);
                    }
                }
                self.done = t >= length;
                self.phase = Phase::Run(t + dt);
            }
        }
        // The exact float (positive left; the payload's is negative left), clamped to the lock.
        self.steering = -steer.clamp(-LOCK, LOCK);
        PadControl { throttle, brake, steering: self.steering, flags }
    }
}

fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

/// The slide (rad) the `catch`'s driver steers on: the one he saw `delay` steps ago, carried forward those steps at
/// its rate over the samples before it.
fn foreseen(seen: &VecDeque<f32>, delay: usize) -> f32 {
    let then = seen.len().saturating_sub(delay + 1);
    seen[then] + wrap(seen[then] - seen[0]) * delay as f32 / then.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catch_s_driver_foresees_a_steady_rate() {
        let seen: VecDeque<f32> = (0..6).map(|i| 0.01 * i as f32).collect();
        assert!((foreseen(&seen, 3) - seen[5]).abs() < 1e-6, "three steps late, two of rate");
        assert_eq!(foreseen(&seen, 0), seen[5], "no reaction time");
        assert_eq!(foreseen(&VecDeque::from([0.2]), 3), 0.2, "nothing seen before");
    }

    #[test]
    fn a_manoeuvre_parses_as_before() {
        let m: Manoeuvre = "brake-in-turn,80,0.2,0.4".parse().unwrap();
        assert_eq!((m.kind, m.speed, m.amp, m.extra), (Kind::BrakeInTurn, 80.0 / 3.6, 0.2, 0.4));
        let m: Manoeuvre = "catch,80,0.75".parse().unwrap();
        assert_eq!((m.kind, m.amp, m.extra), (Kind::Catch, 0.75, REACTION));
        assert!("brake-in-turn,80,0.2".parse::<Manoeuvre>().is_err());
        let m: Manoeuvre = "sine-steer,80,0.15,2".parse().unwrap();
        assert_eq!((m.kind, m.amp, m.extra), (Kind::SineSteer, 0.15, 2.0));
    }

    fn sense(speed: f32, gear: i32, engine: f32) -> PadSense {
        // Facing +Y (the pad), moving at `speed`.
        PadSense {
            pose: CarPose { position: [0.0, 0.0, 0.0], orientation: [0.0, 0.0, 1.0, 0.0], velocity: [0.0, speed, 0.0] },
            gear,
            engine,
        }
    }

    #[test]
    fn pad_seconds_follow_the_actual_step_at_720_hz_and_fractional_subdivisions() {
        for hz in [720, 400] {
            let mut pad = Pad::new("step-steer,20,0.2".parse().unwrap());
            pad.phase = Phase::Run(0.);
            for step in 0..hz {
                pad.control_dt(step, 1. / hz as f32, 700., &sense(20. / 3.6, 2, 400.));
            }
            assert!((pad.since().unwrap() - 1.).abs() < 1e-5);
        }
    }

    #[test]
    fn a_step_steer_approach_reaches_its_run_at_the_entry_speed() {
        let man: Manoeuvre = "step-steer,20,0.2".parse().unwrap();
        let mut pad = Pad::new(man);
        // A fake car at a constant 20 km/h in second gear: the speed holds, the gear is frozen, and
        // after CALM s the run starts; then the held throttle and the ramped steering follow.
        for step in 100_000..200_000 {
            let _ = pad.control(step, 5, 700.0, &sense(20.0 / 3.6, 2, 400.0));
            if pad.since().is_some() {
                break;
            }
        }
        assert!(pad.since().is_some(), "never entered the run");
        // The next control is the run's: its throttle is the held mean.
        let last = pad.control(200_001, 5, 700.0, &sense(20.0 / 3.6, 2, 400.0));
        assert!((last.throttle - pad.held).abs() < 0.001, "run throttle is the held mean: {}", last.throttle);
        assert!((pad.steering()).abs() < 0.2, "approach steering is the heading hold");
    }
}
