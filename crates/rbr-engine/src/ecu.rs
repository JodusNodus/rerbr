//! The control unit: idle, overrun fuel cut, the rev limiter's firing events, the shift cut, anti-lag, launch control
//! and the electronic throttle.
//!
//! What the settings follow, beside each number: Link's G4+ help and forum (akao.co.uk/manuals, forums.linkecu.com),
//! MoTeC's, Link's and Haltech's as taught by High Performance Academy (hpacademy.com, HPA below), EPA's maps
//! ([`crate::engine`]) and the logs of rally cars.

use crate::gas;
use libm::{exp, sqrt};

/// Spark torque ratio η_ign = max(0, 1 − 2.8e-4·Δθ²), Δθ degrees from MBT (MIT 2.61: 1 % at 5–7°; quadratic, US
/// 6363317). Within ±15° engines fit 2.4 to 3.3e-4 (Guzzella & Onder, fig. 2.34); at 5, 10, 15 and 20° Heywood 1988,
/// fig. 15-3b, reads 0.990, 0.973, 0.945 and 0.917, and this gives 0.993, 0.972, 0.937 and 0.888. Past 20°, where
/// anti-lag and the launch limiter run, nothing tests it.
pub const SPARK_C: f64 = 2.8e-4;
pub fn spark_efficiency(retard: f64) -> f64 {
    (1.0 - SPARK_C * retard * retard).max(0.0)
}

/// Idle: 27° base retard, a torque reserve with η_ign about 0.8 (an MPC idle's spark-efficiency setpoint 0.75,
/// arXiv 2012.02859; idle control uses at most about 30 % of the reserve, US 7418943), the spark free 10° earlier and
/// 15° later (MoTeC idle setup).
pub const IDLE_RETARD: f64 = 27.0;
pub const IDLE_ADVANCE_ROOM: f64 = 10.0;
pub const IDLE_RETARD_ROOM: f64 = 15.0;
/// The idle loops' bandwidths, Hz (inferred).
pub const IDLE_AIR_HZ: f64 = 0.5;
pub const IDLE_SPARK_HZ: f64 = 3.0;
/// The idle air's ceiling, the plate's area at 10 % position (Haltech's DBW idle maximum starts at about 10 %,
/// hpacademy.com webinar 138). At 7 % the Escort Cosworth, Delta HF and Celica ST185 idle on the ceiling.
pub const IDLE_AIR_MAX_LIFT: f64 = 0.10;
/// The idle loops run with the pedal closed below idle + 800 rpm (the overrun cut's band, inferred).
pub const IDLE_BAND: f64 = 800.0;
/// The idle air loop integrates below idle + 100 rpm; above, a positive integral only bleeds to 0 (inferred: no
/// wind-down while the overrun air decays, no held wind-up after a clutch's bite).
pub const IDLE_INTEGRATE: f64 = 100.0;
/// Anti-stall: the idle air's reach above its feed-forward, whole down to idle − `ANTI_STALL_FULL` rpm, none at
/// `ANTI_STALL_ZERO` of idle, linear between. Link's adds opening from 150 rpm under the target (HPA Link idle), and a
/// GT86 dragged 277 rpm under idle still opens its plate past idle's (`libxrk-toyota-86-fuji-2025`). That the reach
/// fades lower is inferred: an engine dragged far under idle is loaded, not dipping, and a real one stalls. The 300 rpm
/// and the half are guesses.
pub const ANTI_STALL_FULL: f64 = 300.0;
pub const ANTI_STALL_ZERO: f64 = 0.5;
pub fn anti_stall(rpm: f64, idle: f64) -> f64 {
    let (hi, lo) = (idle - ANTI_STALL_FULL, ANTI_STALL_ZERO * idle);
    if hi <= lo {
        return 1.0;
    }
    ((rpm - lo) / (hi - lo)).clamp(0.0, 1.0)
}
/// Overrun fuel cut: pedal under 0.02 above idle + 800 rpm, resumed below idle + 300 rpm or on the pedal (guesses: a
/// GT86 cuts at about idle + 1200 to 1450, not at + 835, and resumes under + 300, `libxrk-toyota-86-fuji-2025`; tuners
/// cut from + 600 to 1000, msextra.com; ECUs call the pedal closed under 0.005 to 0.01, Link and MoTeC).
pub const PEDAL_CLOSED: f64 = 0.02;
pub const DFCO_ON: f64 = 800.0;
pub const DFCO_OFF: f64 = 300.0;
/// The overrun air: with the fuel cut the manifold holds 0.2·p_a, set to match the 17–26 kPa of engines on the overrun
/// (EPA's fuel-cut points), sized at 3000 rpm and opened in proportion to the cylinders' flow at other speeds, so the
/// hold is the same at every speed.
pub const OVERRUN_P: f64 = 0.2;
pub const OVERRUN_RPM: f64 = 3000.0;
/// The overrun air's decay once the cut ends, s: a dashpot's or idle valve's hand-over to the idle loop (inferred).
pub const OVERRUN_TAU: f64 = 0.5;
/// The idle loop's least air over idle with the fuel on: what holds 0.1·p_a at any speed, as the overrun air does.
/// The level is a guess, under every sample's idle need: a GT86 never goes under 0.21 there
/// (`libxrk-toyota-86-fuji-2025`), road engines' lowest fired loads are 9.2–34 kPa (EPA) and race ECUs hold a throttle
/// aim minimum (MoTeC FK8R).
pub const IDLE_FLOOR_P: f64 = 0.1;
/// Rev limiter, Link's convention: ignition cut 0 → 100 % over the 200 rpm below the limit, fuel cut from 100 rpm above
/// it (Link G4+ control range 200 rpm, settling 100–150 rpm under the limit, hard cut +50 to +200; hpacademy.com
/// webinars 084 and 171), so RPMLimit is the cap, as NGP and the class rules read it.
pub const LIMITER_RANGE: f64 = 200.0;
pub const LIMITER_FUEL: f64 = 100.0;
/// No combustion below this speed, rpm. A guess under the speeds a starter turns an engine at, 200-300 r/min
/// (`subaru-2002-impreza-sti-service-manual-supplement`), where World Rally engines catch at 290-400.
pub const FIRE_RPM: f64 = 150.0;
/// Launch control, once armed on cars whose class ran anti-lag: with the pedal over `START_PEDAL` the limiter sits at
/// `START_RPM` of the rev limit. While it cuts, the fired events retard by `ALS_RETARD`, so a standing start builds boost
/// on the line. Link's launch control limits the engine to a launch rpm for stationary starts, retards the ignition while
/// active (their examples trim -30 to -35°) and adds fuel (Link G4+ launch control). The two numbers are guesses: a crew
/// chooses its revs by the grip, ours has the one. The pedal: Rally2 manuals ask for full throttle, 94 % of World Rally
/// starts off snow are over 0.9, and on snow crews hold about 0.65 (WRC telemetry). The limit, which holds the engine up to
/// 4 % lower: those crews wait at 0.72-0.79 of their top engine speed. Manuals offer, of 7500 rpm, 0.80-0.90 on tarmac and
/// 0.73-0.87 on gravel (`scribd-citroen-c3-rally2-user-guide-e`), or from slippery ground to good grip 0.67-0.93
/// (`scribd-skoda-fabia-r5-user-manual-2017`) and 0.73-0.99 (`scribd-skoda-fabia-r5-evo-user-manual`).
pub const START_PEDAL: f64 = 0.9;
pub const START_RPM: f64 = 0.78;
/// The start is made at this speed (m/s) and launch control stays for `START_HOLD` (s) more: 10 km/h and one second, a rule
/// of the FIA's by the manuals of the Fabia R5 (`scribd-skoda-fabia-r5-user-manual-2017`, p. 37) and R5 evo
/// (`scribd-skoda-fabia-r5-evo-user-manual`, p. 51). Link's trim goes sooner, once a non-driven wheel turns.
const START_SPEED: f64 = 10.0 / 3.6;
const START_HOLD: f64 = 1.0;

/// The anti-lag map, a guess. Keep full air on a partial lift. On pickup, release the extra opening and cuts first, then
/// the spark limit as the driver asks for more load: Link blends cut and spark over a short pedal range too, on another
/// map (forums.linkecu.com, topic 30814). Over `ALS_REARM` of the pedal arms it; it then runs for at most `ALS_TIMEOUT`,
/// where Link's lasts 5 s typically (hpacademy.com). A C3 R5's log from a tarmac test road, read off a plot
/// (`feup-2020-citroen-c3-r5-dynamics`), holds the plate at 33 to 38° off the pedal, 0.15 to 0.20 of its area, with 1.2
/// to 1.5 bar of boost before it, and takes 35 to 39° off the timing. Tuners take 25 to 50° off and cut up to about 40 %
/// of the fuel (`link-retard-table`, `hpa-als-forum`). What it is worth: a Fiesta Rally3's engine on the dyno gives 276
/// N·m with it and 206 without, two seconds into a cycle that opens the throttle fast from 3000 rpm (Urbański, thesis,
/// Silesian University of Technology 2024, table 27). How it lets go: World Rally Cars show no burst as the pedal leaves
/// its stop. With the throttle at 8, 14, 25, 43, 70 and 98 % on the way up they pull 0.03, 0.03, 0.11, 0.25, 0.47 and 0.93
/// of the full pedal's (655 pickups on 17 rallies, WRC telemetry at 10 Hz).
const ALS_AIR_END: f64 = 0.12;
const ALS_SPARK_FADE: f64 = 0.20;
pub const ALS_ARM: f64 = 0.45;
pub const ALS_LIFT: f64 = 0.1;
pub const ALS_REARM: f64 = 0.3;
pub const ALS_TIMEOUT: f64 = 3.0;
pub const ALS_AREA: f64 = 0.165;
pub const ALS_RETARD: f64 = 60.0;
pub const ALS_TRIM: f64 = 0.2;
pub const ALS_CUT: f64 = 0.3;
pub const ALS_BOOST: f64 = 1.2e5;
pub const ALS_BURN: f64 = 0.6;
/// Settings of ours: the timer's last seconds, which go in the same order even if the driver holds the pedal still, and
/// the time the map takes to come in and go, s.
const ALS_RUNOUT: f64 = 0.5;
pub const ALS_FADE: f64 = 0.1;

/// What launch control is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Launch {
    #[default]
    Off,
    /// Waiting for full pedal on the line.
    Armed,
    /// The launch limiter is selected, even while the engine is still climbing to it.
    Active,
}

/// Launch control for one standing start.
#[derive(Clone, Copy, Debug, Default)]
pub struct LaunchControl {
    pub mode: Launch,
    /// How long the start has been made, s.
    made: Option<f64>,
}

impl LaunchControl {
    pub(crate) fn armed() -> Self {
        Self { mode: Launch::Armed, made: None }
    }

    /// A lift lets the driver try again until the start is made, which ends it whatever the pedal does. That a spinning
    /// wheel's rim counts as the car's speed is inferred: such a car reads its speed at a wheel.
    pub(crate) fn step(&mut self, pedal: f64, wheels: [f64; 4], body: f64, dt: f64) -> bool {
        if self.mode == Launch::Off {
            return false;
        }
        self.made = match self.made {
            Some(since) => Some(since + dt),
            None => wheels.iter().chain([&body]).any(|v| v.abs() >= START_SPEED).then_some(0.0),
        };
        self.mode = if self.made.is_some_and(|since| since >= START_HOLD) {
            Launch::Off
        } else if pedal > START_PEDAL {
            Launch::Active
        } else {
            Launch::Armed
        };
        self.mode == Launch::Active
    }
}

/// The electronic throttle: 30 ms first order, 40 ms full travel (guess: ours reaches 63 % of a step in 31 ms, 90 % in
/// 70; a road turbo engine's takes 45 to 70 and 60 to 150, 10 to 20 of it dead time, Andersson 2017).
const ETB_TAU: f64 = 0.03;
const ETB_TRAVEL: f64 = 0.04;

/// The electronic throttle's position after `dt` towards `target`.
pub fn etb(position: f64, target: f64, dt: f64) -> f64 {
    let step = (target - position) * (1.0 - exp(-dt / ETB_TAU));
    (position + step.clamp(-dt / ETB_TRAVEL, dt / ETB_TRAVEL)).clamp(0.0, 1.0)
}

/// A race DBW's pedal table, the plate's aim: the pedal itself to 20 %, two thirds of its slope from there to 60 % of
/// the plate at 80 % of the pedal, the rest of the plate over the last fifth. Fitted through the model's steady torque
/// to the 2017-21 World Rally Cars' pedal map, whose share of the range from the shut to the open throttle is 0.31 /
/// 0.49 / 0.67 / 0.81 / 0.92 at 30 to 70 % (the WRC's telemetry on 17 rallies over 4000 rpm, by `harness/rally_wot.py
/// pedal`, its throttle channel taken as the pedal); a plate that follows the pedal gives 0.49 / 0.71 / 0.86 / 0.96 /
/// 0.99. Its low speeds are a guess: the telemetry has 32,457 samples under 4000 rpm in 393 drives, but only 14 lie
/// between a stage's first and last full pull. A C3 R5's stage map holds the plate at 34 to 38° up to 45 % pedal, partly
/// its anti-lag's doing, and has it fully open from about 84 % (`feup-2020-citroen-c3-r5-dynamics`): one car in one mode.
pub fn dbw_plate(pedal: f64) -> f64 {
    if pedal <= 0.2 {
        pedal
    } else if pedal <= 0.8 {
        0.2 + (pedal - 0.2) * 2.0 / 3.0
    } else {
        0.6 + (pedal - 0.8) * 2.0
    }
}

/// The firing events: a phase accumulator over steps and deterministic error diffusion of the cut share.
#[derive(Clone, Copy, Debug, Default)]
pub struct Events {
    phase: f64,
    error: f64,
    /// The fired share of the last step that had events.
    pub fired: f64,
}

impl Events {
    pub fn new() -> Self {
        Self { phase: 0.0, error: 0.0, fired: 1.0 }
    }

    /// Advances by `events` firing events (fractional), each cut with the share `cut`, and gives the fired share of
    /// this step's events (the last step's without one).
    pub fn step(&mut self, events: f64, cut: f64) -> f64 {
        self.phase += events.clamp(0.0, 64.0);
        let (mut total, mut fired) = (0u32, 0u32);
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            total += 1;
            self.error += cut;
            if self.error >= 0.5 {
                self.error -= 1.0;
            } else {
                fired += 1;
            }
        }
        if total > 0 {
            self.fired = f64::from(fired) / f64::from(total);
        }
        self.fired
    }
}

/// Time available for anti-lag and the minimum spark retard for a sudden return to power.
#[derive(Clone, Copy, Debug, Default)]
pub struct AntiLag {
    left: f64,
    recent_air: f64,
    fade: f64,
}

/// Extra air and the ignition control of the charge already in the engine can end at different times.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AntiLagControl {
    pub air: f64,
    spark: f64,
    fade: f64,
}

impl AntiLag {
    pub(crate) fn step(&mut self, pedal: f64, rpm: f64, rpm_limit: f64, dt: f64) -> AntiLagControl {
        if pedal > ALS_REARM {
            self.left = ALS_TIMEOUT;
        }
        let mut air = 0.0;
        if rpm > ALS_ARM * rpm_limit && pedal < ALS_AIR_END && self.left > 0.0 {
            let time = self.left / ALS_RUNOUT;
            air = ((ALS_AIR_END - pedal) / (ALS_AIR_END - ALS_LIFT)).min(time).clamp(0.0, 1.0);
            self.left -= dt;
        }
        // Only a recent air request can leave surplus charge. Merely lifting to a normal part load
        // must not change its steady torque. After a full kick allow one runout interval for the pipe
        // to empty and a second to release any remaining charge limit.
        self.recent_air = (self.recent_air - dt / ALS_RUNOUT).max(2.0 * air);
        let spark = ((ALS_REARM - pedal) / (ALS_REARM - ALS_SPARK_FADE)).min(self.recent_air).clamp(0.0, 1.0);
        self.fade = (self.fade - dt / ALS_FADE).max(air);
        AntiLagControl { air, spark, fade: self.fade }
    }
}

impl AntiLagControl {
    /// Estimate the driver's demand from the maximum flow through the normal opening at ambient pressure.
    /// The extra charge in the manifold still reaches the cylinders. Retard the spark to give up its work
    /// until the driver asks for boost. This flow reference is a guess, independent of the stored boost.
    pub fn retard(self, normal: f64, bypass: f64, cda: f64, p_a: f64, t_a: f64, cylinder_flow: f64) -> f64 {
        let minimum = ALS_RETARD * self.fade;
        if self.spark == 0.0 || cylinder_flow <= 0.0 {
            return minimum;
        }
        let normal_cda = cda * (gas::plate_area(normal) + bypass);
        let flow = gas::orifice(normal_cda, p_a, gas::PI_CHOKED * p_a, t_a);
        let demand = (1.0 - self.air) * flow;
        let excess = (1.0 - demand / cylinder_flow).max(0.0);
        // Invert spark_efficiency so the same retard also sets the exhaust's heat input.
        minimum.max(sqrt(self.spark * excess / SPARK_C))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_diffusion_cuts_its_share() {
        let mut e = Events::new();
        let (mut fired, mut n) = (0.0, 0);
        for _ in 0..1000 {
            fired += e.step(1.0, 0.3);
            n += 1;
        }
        assert!((fired / f64::from(n) - 0.7).abs() < 0.01);
        assert_eq!(Events::new().step(0.4, 1.0), 1.0);
    }

    #[test]
    fn the_spark_curve_loses_one_percent_at_six_degrees() {
        assert!((spark_efficiency(6.0) - 0.99).abs() < 0.001);
        assert_eq!(spark_efficiency(60.0), 0.0);
    }
}
