//! Driver aids (ours): the clutch help and the automatic gears a player's settings turn on, as a control layer in
//! front of the car. They change the [`CarControl`] the car is given and nothing inside it: the clutch, the shifts and
//! the stall are the driveline's own, the same with the aids off. A car stepped without an [`Aids`] is the bare car
//! the closeness tests and the autopilot drive.
//!
//! Every number here is the car's own (its idle and peak-torque speeds, its race shift points, its ratios) or a
//! labelled guess; none is another simulator's.
//!
//! - **Clutch help.** The aid holds the clutch pedal, as a foot would: the clutch is open at idle (so the engine idles
//!   in gear against held wheels, or stopped at a light, and cannot stall), takes up as the engine rises from idle to
//!   its peak-torque speed (a launch slips the clutch while the engine climbs to where it pulls), and locks once the
//!   gearbox input turns nearly as fast as the crank and fast enough to carry it over idle. It opens again as the
//!   wheels slow under idle. The player's own pedal still presses over it (the larger pedal wins), so a driver who
//!   has a clutch can still declutch; the aid never releases what the player holds in. A stalled engine stays
//!   stalled under the aid until the ignition or a push start ([`crate::driveline`]).
//!   During a shift the driveline's own phases open the clutch whatever the pedal is, so the aid adds nothing there.
//! - **Automatic gears.** The aid asks for first from neutral at a standstill, for the next gear at the car's race
//!   shift point and for the one below when the engine falls under a speed it pulls poorly at and the car is slow enough
//!   for that gear (locked wheels stop the engine, not the car); it implies the clutch help (a car with no gear pedal
//!   has no clutch pedal either). A gear key the player presses goes through and keeps the aid quiet for
//!   [`REQUEST_DWELL`]. It leaves neutral-to-reverse, reverse and the top gear alone.

use rerbr_car_contract::{CarControl, CarPhysics, DriveRead};

use crate::driveline::pedal_for_fraction;
use crate::Car;

/// Gear flag bits of [`CarControl::flags`]: up, down, select.
const GEAR_UP: u32 = 0x01;
const GEAR_REQUEST: u32 = 0x07;

/// What the player's settings ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub clutch_help: bool,
    pub auto_gears: bool,
}

impl Settings {
    /// Whether any aid is on.
    pub fn any(&self) -> bool {
        self.clutch_help || self.auto_gears
    }
}

/// The least time between two gear requests of the automatic gears, s: a shift takes up to 0.40 s in the slowest
/// gearbox (`defaults::shift_phases`), and the dwell keeps the next decision for after the drive is back. A guess:
/// World Rally crews leave 0.3-0.4 s between two downshifts at the quickest, 0.8-1.1 s in the median
/// (`wrc-2022-rally1-telemetry`).
pub const REQUEST_DWELL: f32 = 0.5;
/// The speed under which the car counts as standing, m/s: the automatic gears take first from neutral there. A setting
/// of ours, a third of a walking pace: neutral in a car that rolls faster is the player's.
pub const STANDSTILL: f32 = 0.5;
/// How fast the clutch may take up, per second, as a share of its capacity: the foot's release, so a spike in the
/// target (a blipped throttle) does not snap the drive in. The clutch opens at once, a simplification. A full release
/// in 0.2 s is a guess between two race cars' pedals after an upshift: 0.05 s (`revs-hd122pw0365`) and 0.3-0.4 s
/// (`revs-tt103jr6546`), the force from 90 to 10 %.
pub const TAKE_UP_RATE: f32 = 5.0;
/// The share of the engine speed the gearbox input must reach for the aid to lock the clutch, `[from, to]` of the
/// crank's: slip under 30 % starts the take-up, under 5 % locks it. A setting of ours.
const LOCK_SLIP: [f32; 2] = [0.7, 0.95];
/// The gearbox input speeds, as shares of idle, between which the lock fades in: under the first the wheels cannot
/// hold the engine over idle, so the clutch stays open; from the second they can. A guess round other games' clutch
/// helps: NGP's fades in over 0.85-0.95 of idle, rFactor 2's works a little under idle (`rf2-engine-ini`).
const LOCK_INPUT: [f32; 2] = [0.7, 1.0];
/// An engine this close to its rev limit (as a share of it) is shifted up whatever the gear's race shift point is: a
/// model whose speed stops short of the point (a limiter that cuts before it) would sit in the gear. A guess: a
/// limiter starts to cut about 200 rpm under its limit, 0.973 of 7500 (`hpa-084-limiter`), and World Rally crews shift
/// at 0.89-0.93 of their top engine speed, one time in ten over 0.96-0.98 (`wrc-2022-rally1-telemetry`).
const UPSHIFT_AT_LIMIT: f32 = 0.97;
/// A downshift waits for the engine to fall under this share of the speed of peak torque (and never under 1.3 idle):
/// well under the peak the engine pulls poorly and the next gear down is wanted. A guess, and a low one beside rally
/// crews: the Polo R WRCs, whose torque peaks at 5000 rpm, change down at 4600 in the median, 0.92 of it, and one time
/// in ten under 3200 (`wrc-2016-telemetry`).
const DOWNSHIFT_OF_PEAK: f32 = 0.6;
/// A downshift point is held under this share of the speed the engine lands at after the upshift out of the gear
/// below, so the pair cannot hunt (the lower gear's shift point is above where a downshift would land). A guess: World
/// Rally crews change down at 0.72-0.86 of that speed in the median, and out of third to fifth on the throttle at
/// 0.92-0.99 of it (WRC telemetry of 2016, 2022 and 2023).
const DOWNSHIFT_OF_LANDING: f32 = 0.9;

/// The aids' state over one car.
#[derive(Clone, Copy, Debug)]
pub struct Aids {
    settings: Settings,
    /// The share of the clutch's capacity the aid holds, 0 open to 1 in.
    engagement: f32,
    /// Seconds since a gear request, the player's or the aid's.
    since_request: f32,
}

impl Aids {
    pub fn new(settings: Settings) -> Aids {
        Aids { settings, engagement: 0.0, since_request: REQUEST_DWELL }
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// Back to the start: the clutch open, the dwell run out (a placement, a restart).
    pub fn reset(&mut self) {
        *self = Aids::new(self.settings);
    }

    /// The control the car takes for the player's `control` this step of `dt` seconds.
    pub fn control(&mut self, dt: f32, control: CarControl, car: &Car) -> CarControl {
        if !self.settings.any() {
            return control;
        }
        let drive = car.drive();
        let mut out = control;
        if self.settings.auto_gears {
            self.since_request += dt;
            if control.flags & GEAR_REQUEST != 0 {
                self.since_request = 0.0;
            } else if self.since_request >= REQUEST_DWELL {
                let speed = CarPhysics::pose(car).speed();
                if let Some(flag) = self.gear_request(&drive, speed, car) {
                    out.flags |= flag;
                    self.since_request = 0.0;
                }
            }
        }
        // The clutch: a car in neutral takes its gear with the clutch open, so the take-up starts from there.
        let target = if drive.gear == 0 {
            0.0
        } else {
            take_up(drive.engine_speed, car.gearbox_input_speed(), car.idle_speed(), car.peak_torque_speed())
        };
        let step = TAKE_UP_RATE * dt;
        self.engagement = if target < self.engagement { target } else { (self.engagement + step).min(target) };
        let pedal = if self.engagement < 0.001 { 1.0 } else { pedal_for_fraction(self.engagement) };
        out.clutch = out.clutch.max(pedal);
        out
    }

    /// The gear flag the automatic gears ask for now, if one.
    fn gear_request(&self, drive: &DriveRead, speed: f32, car: &Car) -> Option<u32> {
        auto_gear(
            &AutoGearCar {
                top: car.top_gear(),
                limit: drive.rev_limit,
                idle: car.idle_speed(),
                peak: car.peak_torque_speed(),
                up_at: |gear| car.shift_rpm(gear),
                ratio: |gear| car.gear_ratio(gear),
                road: |gear| car.gearbox_input_at(gear, speed),
            },
            drive.gear,
            drive.engine_speed,
            speed,
        )
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The share of the clutch's capacity the help asks for, from the engine speed `engine`, the gearbox input speed
/// `input` (what the wheels turn it at in the gear), the car's `idle` and its speed of peak torque `peak` (rad/s): the
/// larger of the engine's take-up (nothing at idle, all at the peak-torque speed) and the lock of an input that has
/// caught up with the crank, which only holds with the input fast enough to carry the engine over idle.
pub fn take_up(engine: f32, input: f32, idle: f32, peak: f32) -> f32 {
    let peak = peak.max(1.5 * idle);
    let by_engine = smooth((engine - idle) / (peak - idle));
    let caught_up = if engine > 0.0 { (input / engine).clamp(0.0, 1.0) } else { 0.0 };
    let fast_enough = smooth((input - LOCK_INPUT[0] * idle) / ((LOCK_INPUT[1] - LOCK_INPUT[0]) * idle));
    let locked = smooth((caught_up - LOCK_SLIP[0]) / (LOCK_SLIP[1] - LOCK_SLIP[0])) * fast_enough;
    by_engine.max(locked)
}

/// What the automatic gears read of the car.
struct AutoGearCar<U: Fn(i32) -> f32, R: Fn(i32) -> f32, V: Fn(i32) -> f32> {
    top: i32,
    /// The rev limit, rad/s.
    limit: f32,
    idle: f32,
    peak: f32,
    /// The race shift point out of a gear, rad/s.
    up_at: U,
    /// The signed total ratio of a gear.
    ratio: R,
    /// The speed a gear turns the crank at with the wheels rolling free at the car's road speed, rad/s.
    road: V,
}

/// The gear flag the automatic gears ask for in `gear` at the engine speed `engine` (rad/s) and the car's `speed`
/// (m/s): up out of neutral at a standstill and at the gear's race shift point, down under the downshift point
/// ([`downshift_point`]) where the road's speed would not have the gear below shifted straight up again; none in reverse.
fn auto_gear<U: Fn(i32) -> f32, R: Fn(i32) -> f32, V: Fn(i32) -> f32>(
    car: &AutoGearCar<U, R, V>,
    gear: i32,
    engine: f32,
    speed: f32,
) -> Option<u32> {
    let up_from = |gear| (car.up_at)(gear).min(UPSHIFT_AT_LIMIT * car.limit);
    match gear {
        0 if speed < STANDSTILL => Some(GEAR_UP),
        g if g >= 1 && g < car.top && engine >= up_from(g) => Some(GEAR_UP),
        g if g > 1 && engine < downshift_point(car, g) && (car.road)(g - 1) < up_from(g - 1) => Some(0x02),
        _ => None,
    }
}

/// The engine speed under which the automatic gears downshift out of `gear` (above first), rad/s: a share of the
/// speed of peak torque, held under the speed the upshift from the gear below lands the engine at.
fn downshift_point<U: Fn(i32) -> f32, R: Fn(i32) -> f32, V: Fn(i32) -> f32>(
    car: &AutoGearCar<U, R, V>,
    gear: i32,
) -> f32 {
    let landing = (car.up_at)(gear - 1) * (car.ratio)(gear) / (car.ratio)(gear - 1);
    (DOWNSHIFT_OF_PEAK * car.peak).max(1.3 * car.idle).min(DOWNSHIFT_OF_LANDING * landing)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: f32 = 105.0;
    const PEAK: f32 = 420.0;

    #[test]
    fn the_clutch_is_open_at_idle_and_takes_up_by_the_engine_speed_to_the_peak() {
        assert_eq!(take_up(IDLE, 0.0, IDLE, PEAK), 0.0, "idle, wheels held");
        assert_eq!(take_up(0.5 * IDLE, 0.0, IDLE, PEAK), 0.0, "under idle");
        let mid = take_up(0.5 * (IDLE + PEAK), 0.0, IDLE, PEAK);
        assert!((mid - 0.5).abs() < 1e-6, "halfway {mid}");
        assert_eq!(take_up(PEAK, 0.0, IDLE, PEAK), 1.0, "at the peak");
        assert_eq!(take_up(2.0 * PEAK, 0.0, IDLE, PEAK), 1.0, "over it");
        let rising: Vec<f32> =
            (0..=20).map(|k| take_up(IDLE + k as f32 * (PEAK - IDLE) / 20.0, 0.0, IDLE, PEAK)).collect();
        assert!(rising.windows(2).all(|w| w[1] >= w[0]), "monotone {rising:?}");
    }

    #[test]
    fn an_input_that_caught_up_locks_the_clutch_only_fast_enough_to_hold_the_engine_over_idle() {
        // Engine and input together at 1.2 idle: locked, there is nothing to slip.
        assert!(take_up(1.2 * IDLE, 1.2 * IDLE, IDLE, PEAK) > 0.99);
        // Together at 0.6 idle (the wheels slowing under it): open, the engine must not be dragged to a stall.
        assert_eq!(take_up(0.6 * IDLE, 0.6 * IDLE, IDLE, PEAK), 0.0);
        // The engine well ahead of the input at a launch: only the engine's take-up.
        let slipping = take_up(2.0 * IDLE, 0.3 * IDLE, IDLE, PEAK);
        assert!((slipping - take_up(2.0 * IDLE, 0.0, IDLE, PEAK)).abs() < 1e-6, "{slipping}");
        // A peak speed under 1.5 idle (a flat curve) still gives the take-up a span.
        assert!(take_up(1.2 * IDLE, 0.0, IDLE, 1.1 * IDLE) < 1.0);
    }

    const RATIOS: [f32; 7] = [0.0, 4.0, 2.6, 1.9, 1.5, 1.2, 1.0];

    /// The road turning the driven wheels at `wheels` rad/s.
    fn car(top: i32, wheels: f32) -> AutoGearCar<impl Fn(i32) -> f32, impl Fn(i32) -> f32, impl Fn(i32) -> f32> {
        // The race shift points at 700 rad/s, the limit's for the top gear.
        AutoGearCar {
            top,
            limit: 800.0,
            idle: IDLE,
            peak: PEAK,
            up_at: move |gear| if gear >= top { 760.0 } else { 700.0 },
            ratio: |gear| RATIOS[gear as usize],
            road: move |gear| RATIOS[gear as usize] * wheels,
        }
    }

    #[test]
    fn the_automatic_gears_take_first_at_a_standstill_and_the_next_gear_at_the_shift_point() {
        let c = car(6, 50.0);
        assert_eq!(auto_gear(&c, 0, IDLE, 0.0), Some(GEAR_UP), "neutral at a standstill");
        assert_eq!(auto_gear(&c, 0, IDLE, 3.0), None, "neutral while rolling is the player's");
        assert_eq!(auto_gear(&c, -1, IDLE, 0.0), None, "reverse is the player's");
        assert_eq!(auto_gear(&c, 1, 650.0, 10.0), None);
        assert_eq!(auto_gear(&c, 1, 700.0, 10.0), Some(GEAR_UP));
        assert_eq!(auto_gear(&c, 6, 800.0, 60.0), None, "no gear above the top");
        // A shift point the engine does not reach (the limiter cuts under it) is not waited for.
        let c = AutoGearCar {
            top: 6,
            limit: 800.0,
            idle: IDLE,
            peak: PEAK,
            up_at: |_| 799.0,
            ratio: |_| 1.0,
            road: |_| 0.0,
        };
        assert_eq!(auto_gear(&c, 2, 777.0, 40.0), Some(GEAR_UP), "97 % of the limit");
        assert_eq!(auto_gear(&c, 2, 770.0, 40.0), None);
    }

    #[test]
    fn the_automatic_gears_downshift_under_a_point_the_upshift_cannot_land_below() {
        let c = car(6, 50.0);
        for gear in 2..=6 {
            let point = downshift_point(&c, gear);
            let landing = 700.0 * (c.ratio)(gear) / (c.ratio)(gear - 1);
            assert!(point < landing, "gear {gear}: down at {point}, an upshift lands at {landing}: they would hunt");
            assert!(point > 0.0, "gear {gear}: {point}");
            // After the downshift the engine is under the lower gear's shift point: no upshift at once.
            let after = point * (c.ratio)(gear - 1) / (c.ratio)(gear);
            assert!(after < 700.0, "gear {gear}: the downshift lands at {after}");
        }
        let point = downshift_point(&c, 3);
        assert_eq!(auto_gear(&c, 3, point - 1.0, 20.0), Some(0x02));
        assert_eq!(auto_gear(&c, 3, point + 1.0, 20.0), None);
        assert_eq!(auto_gear(&c, 1, 0.0, 0.0), None, "first has no gear below");
    }

    #[test]
    fn locked_wheels_do_not_shift_down_a_gear_the_road_would_shift_up_again() {
        // The engine at idle behind an opened clutch, the road at 260 rad/s of the wheels: second's 700 rad/s is at 269.
        assert_eq!(auto_gear(&car(6, 260.0), 3, IDLE, 80.0), Some(0x02), "second takes this speed");
        assert_eq!(auto_gear(&car(6, 260.0), 2, IDLE, 80.0), None, "first does not");
        assert_eq!(auto_gear(&car(6, 280.0), 3, IDLE, 86.0), None, "nor second a little faster");
    }
}
